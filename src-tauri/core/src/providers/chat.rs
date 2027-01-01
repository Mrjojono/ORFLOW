//! The protocol of OpenAI, which Ollama, LM Studio, Mistral, OpenRouter and others speak too:
//! `GET <address>/models` and `POST <address>/chat/completions`.

use super::Access;
use crate::process::Tokens;
use crate::text;
use reqwest::{header, redirect, Client, RequestBuilder, Response, StatusCode};
use serde_json::{json, Value};
use std::time::Duration;

/// Longest answer that is read.
const MAX_ANSWER: usize = 8 * 1024 * 1024;

pub struct Question<'a> {
    pub model: &'a str,
    pub system: Option<String>,
    pub prompt: String,
    /// In tokens. None: what the service allows.
    pub longest: Option<i64>,
    /// What a structured answer has to look like.
    pub schema: Option<Value>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub text: String,
    /// None: the service does not say.
    pub tokens: Option<Tokens>,
    /// Why it stopped, as the service says it.
    pub end: String,
}

#[derive(Debug)]
pub struct Failure {
    pub why: String,
    /// Asking again would change nothing.
    pub is_final: bool,
}

fn client() -> Result<Client, String> {
    let agent = concat!("AgentFlow/", env!("CARGO_PKG_VERSION"));
    // Not followed: the next server must not receive the key, nor the question.
    let builder = Client::builder().user_agent(agent).connect_timeout(Duration::from_secs(20)).redirect(redirect::Policy::none());
    builder.build().map_err(|e| format!("The request cannot be prepared: {}", e))
}

impl Access {
    fn signed(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    /// A server can repeat the key it received.
    fn hide(&self, text: &str) -> String {
        match &self.key {
            Some(key) => text.replace(key.as_str(), "•••••"),
            None => text.to_string(),
        }
    }

    fn unreachable(&self, e: reqwest::Error) -> Failure {
        let e = e.without_url();
        let mut cause: &dyn std::error::Error = &e;
        while let Some(deeper) = cause.source() {
            cause = deeper;
        }
        let what = if e.is_connect() { "cannot be reached. Is it started?" } else { "did not answer:" };
        Failure { why: format!("{} {} ({})", self.name, what, cause), is_final: false }
    }

    async fn refusal(&self, answer: Response) -> Failure {
        let status = answer.status();
        let body = text_of(answer).await.unwrap_or_default();
        let told = serde_json::from_str::<Value>(&body).ok().and_then(|json| {
            let error = &json["error"];
            [&error["message"], error, &json["message"], &json["detail"]].into_iter().find_map(|t| t.as_str().map(str::to_string))
        });
        let told = self.hide(text::head(told.as_deref().unwrap_or(&body).trim(), 500));
        let what = match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN if self.key.is_none() => "asks for a key".to_string(),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => "refused the key".to_string(),
            StatusCode::NOT_FOUND => "does not know this model, or its address is not right: most end with /v1".to_string(),
            StatusCode::TOO_MANY_REQUESTS => "was asked too much, or its credit is used up".to_string(),
            s if s.is_redirection() => "sends to another address: use that one".to_string(),
            s => format!("refused: {}", s),
        };
        let is_final = !status.is_server_error() && !matches!(status, StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS);
        let why = if told.is_empty() { format!("{} {}", self.name, what) } else { format!("{} {}. It says: {}", self.name, what, told) };
        Failure { why, is_final }
    }
}

async fn text_of(mut answer: Response) -> Result<String, reqwest::Error> {
    let mut bytes = Vec::new();
    while let Some(chunk) = answer.chunk().await? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_ANSWER {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Names of the models it has, in order.
pub async fn models(access: &Access, patience: Duration) -> Result<Vec<String>, String> {
    let request = access.signed(client()?.get(format!("{}/models", access.address))).timeout(patience);
    let answer = request.send().await.map_err(|e| access.unreachable(e).why)?;
    if !answer.status().is_success() {
        return Err(access.refusal(answer).await.why);
    }
    let body = text_of(answer).await.map_err(|e| access.unreachable(e).why)?;
    let json: Value = serde_json::from_str(&body).unwrap_or_default();
    let list = json["data"].as_array().ok_or_else(|| format!("{} answers, but not with a list of models. Most addresses end with /v1", access.name))?;
    let mut names: Vec<String> = list.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// Ask, and show the answer line by line as it is written.
pub async fn ask(access: &Access, question: Question<'_>, log: &(dyn Fn(&str) + Sync)) -> Result<Answer, Failure> {
    let broken = |why: String| Failure { why, is_final: false };
    let mut messages = Vec::new();
    let mut system = question.system;
    if let Some(schema) = &question.schema {
        // Some services ignore `response_format`.
        let asked = format!("Answer only with a JSON object that follows this schema:\n{}", schema);
        system = Some(system.map_or(asked.clone(), |s| format!("{}\n\n{}", s, asked)));
    }
    if let Some(system) = system {
        messages.push(json!({"role": "system", "content": system}));
    }
    messages.push(json!({"role": "user", "content": question.prompt}));
    let mut body = json!({"model": question.model, "messages": messages, "stream": true, "stream_options": {"include_usage": true}});
    if let Some(longest) = question.longest {
        body["max_tokens"] = longest.into();
    }
    if let Some(schema) = question.schema {
        body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": "answer", "strict": true, "schema": schema}});
    }
    let client = client().map_err(|why| Failure { why, is_final: true })?;
    let request = access.signed(client.post(format!("{}/chat/completions", access.address)));
    let request = request.header(header::CONTENT_TYPE, "application/json").body(body.to_string());
    let mut reply = request.send().await.map_err(|e| access.unreachable(e))?;
    if !reply.status().is_success() {
        return Err(access.refusal(reply).await);
    }
    let kind = reply.headers().get(header::CONTENT_TYPE).and_then(|k| k.to_str().ok()).unwrap_or_default();
    let mut answer = Answer::default();
    if kind.starts_with("application/json") {
        // It does not write little by little
        let body = text_of(reply).await.map_err(|e| access.unreachable(e))?;
        let json = serde_json::from_str(&body).map_err(|_| broken(format!("The answer of {} cannot be read", access.name)))?;
        answer.take(&json, "message").map_err(|why| broken(access.hide(&why)))?;
        answer.text.lines().filter(|l| !l.is_empty()).for_each(log);
        return Ok(answer);
    }
    let (mut bytes, mut shown, mut size) = (Vec::new(), 0, 0);
    let mut is_over = false;
    while !is_over {
        let chunk = reply.chunk().await.map_err(|e| broken(format!("The answer was cut short. {}", access.unreachable(e).why)))?;
        // The last line may have no end
        let Some(chunk) = chunk.or_else(|| (!bytes.is_empty()).then(|| b"\n".as_slice().into())) else { break };
        size += chunk.len();
        if size > MAX_ANSWER {
            return Err(Failure { why: format!("The answer is larger than {} MB", MAX_ANSWER / 1024 / 1024), is_final: true });
        }
        bytes.extend_from_slice(&chunk);
        while let Some(end) = bytes.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = bytes.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else { continue };
            if data == "[DONE]" {
                is_over = true;
                break;
            }
            let Ok(event) = serde_json::from_str(data) else { continue };
            answer.take(&event, "delta").map_err(|why| broken(access.hide(&why)))?;
            while let Some(end) = answer.text[shown..].find('\n') {
                let line = &answer.text[shown..shown + end];
                if !line.is_empty() {
                    log(line);
                }
                shown += end + 1;
            }
        }
    }
    if !answer.text[shown..].is_empty() {
        log(&answer.text[shown..]);
    }
    if answer.end.is_empty() && !is_over {
        return Err(broken(format!("The answer of {} was cut short", access.name)));
    }
    Ok(answer)
}

impl Answer {
    /// Add what an event, or a whole answer, holds.
    fn take(&mut self, event: &Value, part: &str) -> Result<(), String> {
        if let Some(error) = event.get("error").filter(|e| !e.is_null()) {
            let why = error["message"].as_str().or(error.as_str()).unwrap_or("no reason given");
            return Err(format!("The answer was cut short: {}", text::head(why, 500)));
        }
        let choice = &event["choices"][0];
        self.text.push_str(choice[part]["content"].as_str().unwrap_or_default());
        if let Some(end) = choice["finish_reason"].as_str() {
            self.end = end.to_string();
        }
        let usage = &event["usage"];
        if let (Some(input), Some(output)) = (usage["prompt_tokens"].as_i64(), usage["completion_tokens"].as_i64()) {
            self.tokens = Some(Tokens { input, output });
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A server on this computer that gives these answers, in order. Returns its address and
    /// what it receives.
    pub async fn server(answers: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let got = Arc::new(Mutex::new(Vec::new()));
        let heard = got.clone();
        tokio::spawn(async move {
            for answer in answers {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|n| n.trim().parse().ok()));
                    if n == 0 || body.len() >= length.unwrap_or(0) {
                        break;
                    }
                }
                heard.lock().unwrap().push(String::from_utf8_lossy(&request).to_string());
                // In two parts, cut in the middle of a character when there is one
                let cut = answer.find('é').map_or(answer.len() / 2, |i| i + 1);
                let (a, b) = answer.as_bytes().split_at(cut);
                socket.write_all(a).await.unwrap();
                socket.flush().await.unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
                let _ = socket.write_all(b).await;
            }
        });
        (address, got)
    }

    pub fn reply(status: &str, kind: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    pub fn stream(pieces: &[&str], end: &str) -> String {
        let mut events: Vec<Value> = pieces.iter().map(|p| json!({"choices": [{"delta": {"content": p}, "finish_reason": null}]})).collect();
        events.push(json!({"choices": [{"delta": {}, "finish_reason": end}]}));
        events.push(json!({"choices": [], "usage": {"prompt_tokens": 12, "completion_tokens": 5}}));
        let body: String = events.iter().map(|e| format!("data: {e}\n\n")).collect();
        reply("200 OK", "text/event-stream", &(body + "data: [DONE]\n\n"))
    }

    fn access(address: String, key: Option<&str>) -> Access {
        Access { name: "Local".into(), address, key: key.map(Into::into) }
    }

    fn question() -> Question<'static> {
        Question { model: "m", system: None, prompt: "Hi".into(), longest: None, schema: None }
    }

    #[tokio::test]
    async fn an_answer_is_read_as_it_is_written() {
        let (address, got) = server(vec![stream(&["Un ét", "é\nchaud"], "stop")]).await;
        let said = Mutex::new(Vec::new());
        let asked = Question { system: Some("Be kind".into()), longest: Some(9), schema: Some(json!({"type": "object"})), ..question() };
        let answer = ask(&access(address, Some("sk-123456")), asked, &|l: &str| said.lock().unwrap().push(l.to_string())).await.unwrap();
        assert_eq!(answer, Answer { text: "Un été\nchaud".into(), tokens: Some(Tokens { input: 12, output: 5 }), end: "stop".into() });
        assert_eq!(*said.lock().unwrap(), ["Un été", "chaud"]);
        let sent = got.lock().unwrap()[0].clone();
        let (head, body) = sent.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /v1/chat/completions ") && head.to_lowercase().contains("authorization: bearer sk-123456"), "{head}");
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!((&body["model"], &body["max_tokens"], &body["messages"][1]["content"]), (&json!("m"), &json!(9), &json!("Hi")));
        assert!(body["messages"][0]["content"].as_str().unwrap().starts_with("Be kind\n\nAnswer only with a JSON"));
        assert_eq!(body["response_format"]["json_schema"]["schema"], json!({"type": "object"}));
    }

    #[tokio::test]
    async fn an_answer_given_at_once_is_read_too() {
        let whole = json!({"choices": [{"message": {"content": "Yes"}, "finish_reason": "stop"}]}).to_string();
        let (address, _) = server(vec![reply("200 OK", "application/json", &whole)]).await;
        let answer = ask(&access(address, None), question(), &|_: &str| {}).await.unwrap();
        assert_eq!((answer.text.as_str(), answer.tokens), ("Yes", None));
    }

    #[tokio::test]
    async fn a_failure_says_what_to_do_and_hides_the_key() {
        let error = json!({"error": {"message": "bad key sk-123456"}}).to_string();
        for (status, says, is_final) in [
            ("401 Unauthorized", "Local refused the key. It says: bad key •••••", true),
            ("404 Not Found", "most end with /v1", true),
            ("429 Too Many Requests", "asked too much", false),
            ("503 Service Unavailable", "503", false),
            ("302 Found", "sends to another address", true),
        ] {
            let (address, _) = server(vec![reply(status, "application/json", &error)]).await;
            let failure = ask(&access(address, Some("sk-123456")), question(), &|_: &str| {}).await.unwrap_err();
            assert!(failure.why.contains(says) && !failure.why.contains("sk-123456"), "{}", failure.why);
            assert_eq!(failure.is_final, is_final, "{status}");
        }
        let failure = ask(&access("http://127.0.0.1:1/v1".into(), None), question(), &|_: &str| {}).await.unwrap_err();
        assert!(failure.why.contains("Is it started?") && !failure.is_final, "{}", failure.why);
    }

    #[tokio::test]
    async fn an_answer_cut_short_is_a_failure() {
        let half = "data: {\"choices\": [{\"delta\": {\"content\": \"Ye\"}}]}\n\n";
        let error = "data: {\"error\": {\"message\": \"out of memory\"}}\n\n";
        for (body, says) in [(half, "cut short"), (error, "out of memory")] {
            let (address, _) = server(vec![reply("200 OK", "text/event-stream", body)]).await;
            let failure = ask(&access(address, None), question(), &|_: &str| {}).await.unwrap_err();
            assert!(failure.why.contains(says) && !failure.is_final, "{}", failure.why);
        }
    }

    #[tokio::test]
    async fn models_are_listed() {
        let list = json!({"data": [{"id": "qwen3:8b"}, {"id": "llama3.2"}]}).to_string();
        let (address, got) = server(vec![reply("200 OK", "application/json", &list), reply("200 OK", "text/html", "<p>Hello</p>")]).await;
        let local = access(address, None);
        assert_eq!(models(&local, Duration::from_secs(5)).await.unwrap(), ["llama3.2", "qwen3:8b"]);
        assert!(got.lock().unwrap()[0].starts_with("GET /v1/models ") && !got.lock().unwrap()[0].to_lowercase().contains("authorization"));
        assert!(models(&local, Duration::from_secs(5)).await.unwrap_err().contains("not with a list of models"));
    }
}
