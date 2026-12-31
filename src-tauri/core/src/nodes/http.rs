//! Calls an address: an API, a webhook.

use super::{check_result_name, choice, pairs, Boxed, Field, Input, Manifest, NodeKind};
use crate::engine::NodeStatus;
use crate::pipelines::PipelineNode;
use crate::policy::Action;
use crate::process::{cancelled, Outcome};
use crate::projects;
use crate::shell::Reference;
use crate::step::Step;
use crate::text::{self, percent_encode};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::{redirect, Client, Method, StatusCode, Url};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// An answer is kept whole or not at all: half of a JSON is of no use.
const MAX_ANSWER: usize = 1024 * 1024;
/// When the step has no limit of its own.
const PATIENCE: Duration = Duration::from_secs(300);
const MAX_REDIRECTS: usize = 10;
const STATUS: &str = "status";

pub struct Http(Manifest);

impl NodeKind for Http {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        let text = |key: &str| node.config.get(key).and_then(Value::as_str).unwrap_or_default();
        if text("url").trim().is_empty() {
            return Err("it has no address".into());
        }
        if has_body(text("method")) && text("body_type").is_empty() {
            read_json(text("body"))?;
        }
        for (auth, key) in [("bearer", "token"), ("basic", "password")] {
            if text("auth") == auth && text(key).is_empty() {
                return Err(format!("no secret is chosen for its {}", key));
            }
        }
        for (name, _) in pairs(node, "headers")? {
            HeaderName::from_bytes(name.as_bytes()).map_err(|_| format!("'{}' cannot be the name of a header", name))?;
        }
        for (name, _) in pairs(node, "pick")? {
            check_result_name(&name)?;
            if name == STATUS {
                return Err(format!("'{}' is already the name of a result", STATUS));
            }
        }
        Ok(())
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let request = match Request::new(step) {
                Ok(request) => request,
                Err(e) => return step.refuse(e),
            };
            if let Err(refused) = request.permit(step).await {
                return refused;
            }
            let limit = step.limit().unwrap_or(PATIENCE);
            tokio::select! {
                outcome = request.send(step) => outcome,
                _ = tokio::time::sleep(limit) => {
                    let why = format!("No answer after {:.0}s", limit.as_secs_f64());
                    step.log(&why);
                    failed(why)
                }
                _ = cancelled(&step.run.cancel) => Outcome::new(NodeStatus::Cancelled, "Cancelled"),
            }
        })
    }
}

fn failed(why: String) -> Outcome {
    Outcome { exit_code: None, ..Outcome::new(NodeStatus::Failed, why) }
}

fn has_body(method: &str) -> bool {
    matches!(method, "POST" | "PUT" | "PATCH" | "DELETE")
}

enum Auth {
    None,
    Token(String),
    Password(String, String),
}

struct Request {
    method: Method,
    url: Url,
    auth: Auth,
    headers: HeaderMap,
    body: Option<String>,
    /// It carries a secret.
    secret: bool,
    /// A previous step, or an input, chose the server.
    guided: bool,
}

/// The text of a setting, before anything is put in place.
fn written<'a>(step: &'a Step, key: &str) -> &'a str {
    step.node.config.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn is_secret(reference: &Reference) -> bool {
    reference.var.starts_with("AF_SECRET_")
}

impl Request {
    fn new(step: &Step) -> Result<Self, String> {
        let method = Some(written(step, "method")).filter(|m| !m.is_empty()).unwrap_or("GET");
        let mut secret = false;
        let mut guided = false;

        let address = step.place(written(step, "url").trim(), |found, before| {
            let in_server = !before.split_once("://").is_some_and(|(_, rest)| rest.contains(['/', '?', '#']));
            if is_secret(found) {
                secret = true;
                return if in_server { Err("A secret cannot choose the server".into()) } else { Ok(percent_encode(&found.value)) };
            }
            if !found.is_data {
                return Ok(found.value.clone());
            }
            if in_server {
                guided = true;
                return Ok(found.value.trim().to_string());
            }
            if matches!(found.value.as_str(), "." | "..") {
                return Err(format!("{} would change the path of the address", found.text));
            }
            Ok(percent_encode(&found.value))
        })?;
        let url = Url::parse(&address).ok().filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
        let url = url.ok_or("The address must start with https:// or http://, then the name of a server")?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err("Use the authentication of this step instead of a password in the address".into());
        }

        let body = match has_body(method).then(|| written(step, "body")).filter(|b| !b.trim().is_empty()) {
            None => None,
            Some(body) => {
                let (kind, body) = match written(step, "body_type") {
                    "text" => ("text/plain; charset=utf-8", step.place(body, |found, _| {
                        secret |= is_secret(found);
                        Ok(found.value.clone())
                    })?),
                    "form" => ("application/x-www-form-urlencoded", step.place(body.trim(), |found, _| {
                        secret |= is_secret(found);
                        Ok(if found.is_data || is_secret(found) { percent_encode(&found.value) } else { found.value.clone() })
                    })?),
                    _ => {
                        let mut json = read_json(body)?;
                        fill(&mut json, &mut |text| {
                            step.place(text, |found, _| {
                                secret |= is_secret(found);
                                Ok(found.value.clone())
                            })
                        })?;
                        ("application/json", json.to_string())
                    }
                };
                Some((kind, body))
            }
        };

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/*;q=0.9, */*;q=0.5"));
        if let Some((kind, _)) = body {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
        }
        let kept = |key: &str| step.run.secrets.get(written(step, key)).map(|value| value.trim().to_string());
        let auth = match written(step, "auth") {
            "bearer" => Auth::Token(kept("token")?),
            "basic" => Auth::Password(step.resolve(written(step, "user"))?, kept("password")?),
            _ => Auth::None,
        };
        secret |= !matches!(auth, Auth::None);
        for (name, value) in pairs(&step.node, "headers")? {
            let mut carries = false;
            let value = step.place(&value, |found, _| {
                carries |= is_secret(found);
                Ok(found.value.clone())
            })?;
            let mut value = HeaderValue::from_str(value.trim()).map_err(|_| format!("The value of the header '{}' cannot be sent", name))?;
            value.set_sensitive(carries);
            secret |= carries;
            let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| format!("'{}' cannot be the name of a header", name))?;
            headers.insert(name, value);
        }
        let method = Method::from_bytes(method.as_bytes()).map_err(|_| "Unknown method")?;
        Ok(Self { method, url, auth, headers, body: body.map(|(_, body)| body), secret, guided })
    }

    /// The rules of the project apply to `POST https://…` as they do to a command.
    async fn permit(&self, step: &Step) -> Result<(), Outcome> {
        let policy = projects::policy(step.project_path()).map_err(|e| step.refuse(e))?;
        let (mut action, mut why) = policy.check(&format!("{} '{}'", self.method, self.url.as_str().replace('\'', "%27")));
        if action == Action::Allow && self.guided {
            action = Action::Ask;
            let what = if self.secret { "sends a secret to" } else { "calls" };
            why = format!("{} a server chosen by a previous step or an input", what);
        }
        let mut what = format!("{} {}", self.method, self.url);
        if let Some(body) = &self.body {
            what.push_str(&format!("\n\n{}", body));
        }
        step.permit(action, why, &what).await
    }

    async fn send(self, step: &Step) -> Outcome {
        let server = self.url.host_str().unwrap_or_default().trim_matches(['[', ']']);
        let is_local = server == "localhost" || server.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
        if self.secret && self.url.scheme() == "http" && !is_local {
            step.log("Warning: this secret is sent without encryption. Use https:// if the server allows it.");
        }
        step.log(format!("{} {}", self.method, self.url));
        let client = match client(self.secret) {
            Ok(client) => client,
            Err(e) => return step.refuse(format!("The request cannot be prepared: {}", e)),
        };
        let started = Instant::now();
        let mut request = client.request(self.method, self.url).headers(self.headers);
        request = match self.auth {
            Auth::None => request,
            Auth::Token(token) => request.bearer_auth(token),
            Auth::Password(user, password) => request.basic_auth(user, Some(password)),
        };
        if let Some(body) = self.body {
            request = request.body(body);
        }
        let mut answer = match request.send().await {
            Ok(answer) => answer,
            Err(e) => {
                let why = explain(e);
                step.log(&why);
                return failed(why);
            }
        };
        let status = answer.status();
        let mut bytes = Vec::new();
        loop {
            match answer.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() <= MAX_ANSWER => bytes.extend_from_slice(&chunk),
                Ok(Some(_)) => {
                    return step.refuse(format!("{}: the answer is larger than {} MB", status, MAX_ANSWER / 1024 / 1024));
                }
                Ok(None) => break,
                Err(e) => {
                    let why = format!("The answer was cut short. {}", explain(e));
                    step.log(&why);
                    return failed(why);
                }
            }
        }
        step.log(format!("{}, {} bytes, {} ms", status, bytes.len(), started.elapsed().as_millis()));
        if bytes.contains(&0) {
            return step.refuse("The answer is not a text");
        }
        let body = String::from_utf8_lossy(&bytes).trim_end().to_string();
        step.log(text::head(&body, 2000));
        read(step, status, body)
    }
}

/// What the answer means for the pipeline.
fn read(step: &Step, status: StatusCode, body: String) -> Outcome {
    let mut results = BTreeMap::from([(STATUS.to_string(), status.as_u16().to_string())]);
    let goes_on = step.node.config.get("any_status").and_then(Value::as_bool).unwrap_or_default();
    if !status.is_success() && !goes_on {
        // Asking the same thing again changes nothing, except when the server is busy.
        let is_final = status.is_client_error()
            && !matches!(status, StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_EARLY | StatusCode::TOO_MANY_REQUESTS);
        let output = if body.is_empty() { status.to_string() } else { format!("{}\n{}", status, body) };
        return Outcome { is_final, results, ..failed(output) };
    }
    let wanted = pairs(&step.node, "pick").unwrap_or_default();
    if !wanted.is_empty() && status.is_success() {
        let json: Value = match serde_json::from_str(&body) {
            Ok(json) => json,
            Err(_) => return step.refuse("The answer is not JSON: nothing can be taken from it"),
        };
        for (name, path) in wanted {
            match pick(&json, &path) {
                Some(value) => results.insert(name, value),
                None => return step.refuse(format!("There is no '{}' in the answer", path)),
            };
        }
    }
    Outcome { exit_code: None, results, ..Outcome::new(NodeStatus::Success, body) }
}

fn client(secret: bool) -> reqwest::Result<Client> {
    let follow = redirect::Policy::custom(move |attempt| {
        let first = attempt.previous().first();
        let elsewhere = first.is_some_and(|first| first.origin() != attempt.url().origin());
        if secret && elsewhere {
            // The library only removes the usual headers: a key can be in any of them.
            attempt.error("the server sends to another one, which must not receive the secret of this step")
        } else if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error("the server sends from one address to another without end")
        } else {
            attempt.follow()
        }
    });
    let agent = concat!("AgentFlow/", env!("CARGO_PKG_VERSION"));
    Client::builder().user_agent(agent).connect_timeout(Duration::from_secs(30)).redirect(follow).build()
}

/// Without the address, which may hold a secret.
fn explain(e: reqwest::Error) -> String {
    let what = if e.is_connect() {
        "The server cannot be reached"
    } else if e.is_redirect() {
        "The redirection was not followed"
    } else {
        "The request failed"
    };
    let e = e.without_url();
    let mut cause: &dyn std::error::Error = &e;
    while let Some(deeper) = cause.source() {
        cause = deeper;
    }
    format!("{}: {}", what, cause)
}

/// A part of a JSON: `items.0.name`, or `items[0].name`.
fn pick(json: &Value, path: &str) -> Option<String> {
    let path = path.trim().replace('[', ".").replace(']', "");
    let found = path.split('.').filter(|p| !p.is_empty()).try_fold(json, |at, part| match at {
        Value::Array(list) => list.get(part.parse::<usize>().ok()?),
        other => other.get(part),
    })?;
    Some(match found {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

// --- JSON written by the author, with data in it ---

/// Marks what stands for a whole value: it cannot be typed.
const WHOLE: char = '\u{1}';

/// Read it before data is put in place: whatever the data contains, it stays at its place.
fn read_json(source: &str) -> Result<Value, String> {
    if source.trim().is_empty() {
        return Ok(Value::Null);
    }
    let mut marked = String::new();
    let mut rest = source;
    let mut in_text = false;
    while let Some(c) = rest.chars().next() {
        if !in_text {
            if let Some(name) = mention(rest) {
                marked.push_str(&Value::from(format!("{}{}", WHOLE, name)).to_string());
                rest = &rest[name.len()..];
                continue;
            }
        }
        let size = match c {
            '\\' if in_text => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            _ => c.len_utf8(),
        };
        in_text ^= c == '"';
        marked.push_str(&rest[..size]);
        rest = &rest[size..];
    }
    serde_json::from_str(&marked).map_err(|e| format!("its JSON is not valid: {}", e))
}

/// `{output.step}`, `$NAME` or `${NAME}` at the start of this text, which is outside of quotes.
fn mention(text: &str) -> Option<&str> {
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let (open, inside) = match text.strip_prefix('$') {
        Some(rest) => (1 + rest.starts_with('{') as usize, rest.strip_prefix('{').unwrap_or(rest)),
        None => (1, text.strip_prefix('{')?),
    };
    let size = inside.find(|c| !is_name(c)).unwrap_or(inside.len());
    if size == 0 {
        return None;
    }
    let closed = !text.starts_with("$") || open == 2;
    if closed && !inside[size..].starts_with('}') {
        return None;
    }
    Some(&text[..open + size + closed as usize])
}

fn fill(json: &mut Value, put: &mut impl FnMut(&str) -> Result<String, String>) -> Result<(), String> {
    match json {
        Value::String(text) => {
            if let Some(name) = text.strip_prefix(WHOLE) {
                let found = put(name)?;
                *json = match found.trim() {
                    "" => Value::Null,
                    found => serde_json::from_str(found)
                        .map_err(|_| format!("{} is not a number, a list or another JSON value: put it in quotes to send it as a text", name))?,
                };
            } else {
                *text = put(text)?;
            }
        }
        Value::Array(list) => list.iter_mut().try_for_each(|v| fill(v, put))?,
        Value::Object(map) => map.values_mut().try_for_each(|v| fill(v, put))?,
        _ => {}
    }
    Ok(())
}

pub fn http() -> Http {
    const BODY: &[&str] = &["POST", "PUT", "PATCH", "DELETE"];
    Http(Manifest {
        label: "HTTP Request",
        friendly_label: "Call a Service",
        description: "Call an API or a webhook",
        friendly_description: "Send or read data on the web",
        icon: "globe",
        retries: true,
        results: &[STATUS],
        fields: vec![
            Field { plain: true, ..Field::new("config.method", "Method", Input::Choice {
                options: vec![
                    choice("", "GET"),
                    choice("POST", "POST"),
                    choice("PUT", "PUT"),
                    choice("PATCH", "PATCH"),
                    choice("DELETE", "DELETE"),
                    choice("HEAD", "HEAD"),
                ],
            }) },
            Field { required: true, plain: true, placeholder: "https://api.example.com/items/{output.previous-step}", help: "Results placed after the server are encoded: they cannot change the rest of the address.", ..Field::new("config.url", "Address", Input::Line) },
            Field::new("config.auth", "Authentication", Input::Choice {
                options: vec![choice("", "None"), choice("bearer", "Token (Bearer)"), choice("basic", "User and password")],
            }),
            Field { required: true, only: Some(("config.auth", &["bearer"])), ..Field::new("config.token", "Token", Input::Secret) },
            Field { required: true, only: Some(("config.auth", &["basic"])), ..Field::new("config.user", "User", Input::Line) },
            Field { required: true, only: Some(("config.auth", &["basic"])), ..Field::new("config.password", "Password", Input::Secret) },
            Field { only: Some(("config.method", BODY)), ..Field::new("config.body_type", "What is sent", Input::Choice {
                options: vec![choice("", "JSON"), choice("form", "Form"), choice("text", "Text")],
            }) },
            Field { only: Some(("config.method", BODY)), placeholder: "{\"title\": \"{output.previous-step}\"}", help: "In JSON, write a result in quotes for a text, without quotes for a number or a list.", ..Field::new("config.body", "Content", Input::Code) },
            Field { help: "For a key: ${secret.NAME}", ..Field::new("config.headers", "Headers", Input::Pairs { gives: false }) },
            Field { help: "Name a part of a JSON answer to use it in the next steps: items.0.id", ..Field::new("config.pick", "Take from the answer", Input::Pairs { gives: true }) },
            Field { advanced: true, help: "Otherwise, 404 or 500 makes the step fail. Its status is a result.", ..Field::new("config.any_status", "Go on whatever the status", Input::Switch) },
        ],
        how_to_use: "Call an API. \"config\": {\"method\": \"POST\", \"url\": \"https://…\", \"body\": \"{\\\"text\\\": \\\"{output.node-1}\\\"}\", \"headers\": {\"Name\": \"value\"}, \"pick\": {\"id\": \"items.0.id\"}}. Then {output.<this node>} is the answer, {output.<this node>.status} its status and {output.<this node>.id} a part of it. Never write a key: use ${secret.NAME}.",
        ..Manifest::new("http")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn filled(source: &str, value: &str) -> Result<Value, String> {
        let mut json = read_json(source)?;
        fill(&mut json, &mut |text| Ok(text.replace("{output.a}", value).replace("$N", value)))?;
        Ok(json)
    }

    #[test]
    fn data_stays_at_its_place_in_json() {
        assert_eq!(filled(r#"{"t": "say {output.a}"}"#, "\"}, \"admin\": \"\n").unwrap(), json!({"t": "say \"}, \"admin\": \"\n"}));
        assert_eq!(filled(r#"{"n": {output.a}, "l": [$N]}"#, "12").unwrap(), json!({"n": 12, "l": [12]}));
        assert_eq!(filled("{output.a}", r#"{"x": [1]}"#).unwrap(), json!({"x": [1]}));
        assert_eq!(filled(r#"{"n": {output.a}}"#, "").unwrap(), json!({"n": null}));
        assert!(filled(r#"{"n": {output.a}}"#, r#"1, "admin": true"#).unwrap_err().contains("put it in quotes"));
        assert!(filled(r#"{"n": }"#, "").unwrap_err().contains("not valid"));
        assert_eq!(filled(r#"{"a": "\\", "b": "\"$N"}"#, "x").unwrap(), json!({"a": "\\", "b": "\"x"}));
    }

    #[test]
    fn parts_of_an_answer_are_found() {
        let json = serde_json::json!({"items": [{"id": 7, "name": "été", "none": null}], "ok": true});
        let get = |path| pick(&json, path);
        assert_eq!(get("items.0.name").as_deref(), Some("été"));
        assert_eq!(get("items[0].id").as_deref(), Some("7"));
        assert_eq!(get("items.0.none").as_deref(), Some(""));
        assert_eq!((get("items.1.id"), get("nothing"), get("ok.x")), (None, None, None));
    }
}
