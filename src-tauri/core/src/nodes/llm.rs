//! Asks a model directly, without Claude Code: it only sees the text it is given, and cannot
//! touch the project.

use super::{check_result_name, choice, Boxed, Field, Input, Manifest, NodeKind};
use crate::work::Progress;
use crate::brief::Share;
use crate::engine::NodeStatus;
use crate::models;
use crate::pipelines::PipelineNode;
use crate::process::{cancelled, Outcome, Tokens, Used};
use crate::secrets;
use crate::step::Step;
use anthropic::error::RequestError;
use anthropic::types::beta::messages::{
    BetaContentBlock, BetaEffortLevel, BetaFallbacksParam, BetaIterationsUsageItem, BetaJsonOutputFormat, BetaMessage, BetaMessageParam,
    BetaOutputConfig, BetaStopDetails, BetaStopReason, MessageCreateParams,
};
use anthropic::{CallError, Client, ClientBuilder};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const FALLBACK: &str = "server-side-fallback-2026-07-01";
/// Longest answer, thinking included.
const MAX_TOKENS: i64 = 32_000;

pub struct Llm(Manifest);

/// A part of the answer.
#[derive(Debug, Deserialize)]
struct Part {
    name: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    about: String,
}

fn parts(node: &PipelineNode) -> Result<Vec<Part>, String> {
    let Some(list) = node.config.get("answer").filter(|v| !v.is_null()) else { return Ok(Vec::new()) };
    let parts: Vec<Part> = serde_json::from_value(list.clone()).map_err(|e| format!("the parts of its answer cannot be read: {}", e))?;
    for (i, part) in parts.iter().enumerate() {
        check_result_name(&part.name)?;
        if parts[..i].iter().any(|p| p.name == part.name) {
            return Err(format!("two parts of its answer are called '{}'", part.name));
        }
    }
    Ok(parts)
}

fn schema(parts: &[Part]) -> Value {
    let property = |part: &Part| {
        let mut property = match part.kind.as_str() {
            "number" => json!({"type": "number"}),
            "boolean" => json!({"type": "boolean"}),
            "list" => json!({"type": "array", "items": {"type": "string"}}),
            _ => json!({"type": "string"}),
        };
        if !part.about.trim().is_empty() {
            property["description"] = part.about.trim().into();
        }
        (part.name.clone(), property)
    };
    let names: Vec<&String> = parts.iter().map(|p| &p.name).collect();
    let properties: serde_json::Map<_, _> = parts.iter().map(property).collect();
    json!({"type": "object", "properties": properties, "required": names, "additionalProperties": false})
}

impl NodeKind for Llm {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn check(&self, node: &PipelineNode, _: &str) -> Result<(), String> {
        let system = node.config.get("system").and_then(Value::as_str).unwrap_or_default();
        if !secrets::used_in(&node.instructions).is_empty() || !secrets::used_in(system).is_empty() {
            return Err("a secret cannot be given to a model".into());
        }
        parts(node).map(drop)
    }

    fn task(&self, step: &Step) -> String {
        // Its role is one of its settings, which are compared apart
        let about = step.brief(Share::Instructions).ok().and_then(|(brief, share)| brief.for_model(share));
        told(step).map_or_else(|e| e, |(_, prompt)| format!("{}{}", prompt, about.unwrap_or_default()))
    }

    fn run<'a>(&'a self, step: &'a Step) -> Boxed<'a, Outcome> {
        Box::pin(async {
            let prepared = client(step).and_then(|client| Ok((client, parts(&step.node)?, told(step)?)));
            let (client, parts, told) = match prepared {
                Ok(prepared) => prepared,
                Err(e) => return step.refuse(e),
            };
            let time_is_up = async {
                match step.limit() {
                    Some(limit) => tokio::time::sleep(limit).await,
                    None => std::future::pending().await,
                }
            };
            let log = |line: &str| step.log(line);
            tokio::select! {
                outcome = ask(&client, request(step, &parts, told), &parts, &log) => outcome,
                _ = time_is_up => {
                    step.log("The time allowed to this step is over");
                    failed("The time allowed to this step is over".into())
                }
                _ = cancelled(&step.cancel) => Outcome::new(NodeStatus::Cancelled, "Cancelled"),
            }
        })
    }
}

fn failed(why: String) -> Outcome {
    Outcome { exit_code: None, ..Outcome::new(NodeStatus::Failed, why) }
}

fn client(step: &Step) -> Result<Client, String> {
    let mut builder = ClientBuilder::from_env();
    if let Some(name) = step.setting("key").filter(|k| !k.is_empty()) {
        builder = builder.api_key(step.run.secrets.get(&name)?.trim());
    }
    builder.build().map_err(|e| format!("The Claude API cannot be used: {}", e))
}

/// The role of the model with the instructions of the project, and the question with its
/// documents: it cannot open them.
fn told(step: &Step) -> Result<(Option<String>, String), String> {
    let (brief, share) = step.brief(Share::Instructions)?;
    let role = step.setting("system").filter(|s| !s.trim().is_empty());
    let system: Vec<String> = role.into_iter().chain(brief.for_model(share)).collect();
    let documents = brief.whole_documents(step.project_path(), share)?;
    Ok(((!system.is_empty()).then(|| system.join("\n\n")), format!("{}{}", documents, step.prompt())))
}

fn request(step: &Step, parts: &[Part], (system, prompt): (Option<String>, String)) -> MessageCreateParams {
    if let Some(given) = step.brief(Share::Instructions).ok().and_then(|(brief, share)| brief.summary(share)) {
        step.log(given);
    }
    let chosen = step.model().unwrap_or_default();
    let model = models::full_name(chosen.trim());
    let longest = step.setting("max_tokens").and_then(|n| n.parse().ok()).unwrap_or(MAX_TOKENS);
    let mut request = MessageCreateParams::new(model, [BetaMessageParam::user(prompt)], longest);
    if let Some(system) = system {
        request = request.system(system);
    }
    let mut output = BetaOutputConfig::new();
    output = match step.setting("effort").as_deref() {
        Some("low") => output.effort(BetaEffortLevel::Low),
        Some("medium") => output.effort(BetaEffortLevel::Medium),
        Some("high") => output.effort(BetaEffortLevel::High),
        Some("xhigh") => output.effort(BetaEffortLevel::XHigh),
        Some("max") => output.effort(BetaEffortLevel::Max),
        _ => output,
    };
    if !parts.is_empty() {
        output = output.format(BetaJsonOutputFormat::new(schema(parts)));
    }
    if models::has_fallback(model) {
        request = request.add_beta(FALLBACK).fallbacks(BetaFallbacksParam::Default);
    }
    step.log(format!("Asking {}…", model));
    step.progress(vec![Progress::Model { name: model.to_string() }]);
    request.output_config(output)
}

async fn ask(client: &Client, request: MessageCreateParams, parts: &[Part], log: &(dyn Fn(&str) + Sync)) -> Outcome {
    let mut stream = match client.beta().messages().create_stream(request).accumulate().await {
        Ok(stream) => stream,
        Err(e) => return explain(e, log),
    };
    // Shown line by line, as it is written
    let mut line = String::new();
    loop {
        match stream.try_next().await {
            Ok(Some(event)) => {
                line.push_str(event.text_delta().unwrap_or_default());
                while let Some((done, rest)) = line.split_once('\n') {
                    if !done.is_empty() {
                        log(done);
                    }
                    line = rest.to_string();
                }
            }
            Ok(None) => break,
            Err(e) => {
                let why = format!("The answer was cut short: {}", e);
                log(&why);
                // What was written so far is paid for.
                let spent = stream.message_so_far().map(spent).unwrap_or_default();
                return Outcome { cost_usd: spent.0, tokens: spent.1, models: spent.2, ..failed(why) };
            }
        }
    }
    if !line.is_empty() {
        log(&line);
    }
    match stream.final_message().await {
        Ok(message) => read(&message, parts, log),
        Err(e) => {
            let why = format!("The answer was cut short: {}", e);
            log(&why);
            failed(why)
        }
    }
}

fn explain(e: CallError, log: &dyn Fn(&str)) -> Outcome {
    let is_final = !e.is_retryable();
    let why = match &e {
        CallError::Request(RequestError::MissingCredentials { .. }) => {
            "No access to the Claude API. Save a key in the secrets of this project and choose it in this step, or sign in on this computer with: ant auth login".to_string()
        }
        e => format!("The Claude API refused or did not answer: {}", e),
    };
    log(&why);
    Outcome { is_final, ..failed(why) }
}

/// A model that declines before it wrote anything is paid for some reasons only, see
/// https://platform.claude.com/docs/en/build-with-claude/refusals-and-fallback/pricing
fn is_paid(output: i64, declined: Option<Option<String>>) -> bool {
    match declined {
        None => true,
        Some(why) => output > 0 || matches!(why.as_deref(), Some("bio" | "frontier_llm" | "reasoning_extraction")),
    }
}

/// What this answer costs and used, with the models that declined first.
fn spent(message: &BetaMessage) -> (Option<f64>, Option<Tokens>, Vec<Used>) {
    let refused = match &message.stop_details {
        Some(BetaStopDetails::Refusal(details)) => Some(details.category.as_ref().map(|c| c.to_string())),
        _ => (message.stop_reason == Some(BetaStopReason::Refusal)).then_some(None),
    };
    let mut declined = message.content.iter().filter_map(|block| match block {
        BetaContentBlock::Fallback(block) => Some(block.trigger.category.as_ref().map(|c| c.to_string())),
        _ => None,
    });
    let own = message.model.to_string();
    let mut attempts = Vec::new();
    let entries = message.usage.iterations.as_deref().unwrap_or_default();
    for (i, entry) in entries.iter().enumerate() {
        let is_last = i + 1 == entries.len();
        let (model, input, output) = match entry {
            BetaIterationsUsageItem::Message(e) => (e.model.as_ref().map_or(own.clone(), |m| m.to_string()), e.input_tokens, e.output_tokens),
            BetaIterationsUsageItem::FallbackMessage(e) => (e.model.to_string(), e.input_tokens, e.output_tokens),
            _ => continue,
        };
        // The answer of the last one is the one returned: those before it declined.
        let why = if is_last { refused.clone() } else { Some(declined.next().flatten()) };
        attempts.push((model, Tokens { input, output }, why));
    }
    if attempts.is_empty() {
        attempts.push((own, Tokens { input: message.usage.input_tokens, output: message.usage.output_tokens }, refused));
    }
    let mut tokens = Tokens::default();
    let mut cost = Some(0.0);
    let mut models = Vec::new();
    for (model, used, why) in attempts {
        tokens += used;
        let own = if is_paid(used.output, why) { models::cost(&model, used) } else { Some(0.0) };
        // One unknown price makes the total unknown.
        cost = cost.zip(own).map(|(a, b)| a + b);
        models::add(&mut models, Used { model, cost_usd: own, tokens: used });
    }
    (cost, Some(tokens), models)
}

fn read(message: &BetaMessage, parts: &[Part], log: &dyn Fn(&str)) -> Outcome {
    let (cost_usd, tokens, models) = spent(message);
    if let Some(Tokens { input, output }) = tokens {
        log(&format!("{} tokens read, {} written, by {}", input, output, message.model));
    }
    if cost_usd.is_none() {
        log("The price of this model is not known: its cost is not counted, nor held to the budget");
    }
    let stop = |why: String, is_final: bool| {
        log(&why);
        Outcome { is_final, cost_usd, tokens, models: models.clone(), ..failed(why) }
    };
    match &message.stop_reason {
        Some(BetaStopReason::EndTurn | BetaStopReason::StopSequence) => {}
        Some(BetaStopReason::Refusal) => {
            let explanation = match &message.stop_details {
                Some(BetaStopDetails::Refusal(details)) => details.explanation.clone(),
                _ => None,
            };
            return stop(format!("The model declined this request. {}", explanation.unwrap_or_default()).trim().to_string(), true);
        }
        Some(BetaStopReason::MaxTokens) => {
            return stop("The answer was cut: it is longer than this step allows. Raise its longest answer.".into(), true);
        }
        Some(BetaStopReason::SchemaEnforcementFailed) => {
            return stop("The model did not give its answer in the parts asked for. Trying again can work.".into(), false);
        }
        other => {
            let why = other.as_ref().map_or("no reason given".to_string(), |r| r.to_string());
            return stop(format!("The model stopped before the end: {}", why), false);
        }
    }
    let text = message.text().trim().to_string();
    let mut results = BTreeMap::new();
    if !parts.is_empty() {
        let answer: Value = serde_json::from_str(&text).unwrap_or_default();
        for part in parts {
            let value = match answer.get(&part.name) {
                Some(Value::String(text)) => text.clone(),
                Some(value) => value.to_string(),
                None => return stop(format!("'{}' is missing from the answer", part.name), false),
            };
            results.insert(part.name.clone(), value);
        }
    }
    Outcome { cost_usd, tokens, models: models.clone(), results, exit_code: None, ..Outcome::new(NodeStatus::Success, text) }
}

pub fn llm() -> Llm {
    Llm(Manifest {
        label: "LLM",
        friendly_label: "Ask Claude",
        description: "Ask a model, without access to the project",
        friendly_description: "Sort, summarise or extract from a text",
        icon: "message",
        ai: true,
        retries: true,
        fields: vec![
            Field { required: true, placeholder: "e.g., Is this message a bug or a question? {output.previous-step}", ..Field::new("instructions", "What do you ask?", Input::Text) },
            Field { help: "Each part becomes a result that the next steps can use. None: a free text.", ..Field::new("config.answer", "Parts of the answer", Input::Shape {
                types: vec![choice("", "Text"), choice("number", "Number"), choice("boolean", "Yes or no"), choice("list", "List of texts")],
            }) },
            Field { help: "Haiku is the fastest, Opus the most capable", ..Field::new("model", "Model", Input::Model) },
            Field { help: "Billed by the Claude API, apart from a claude.ai plan. None: the key or the sign-in of this computer.", ..Field::new("config.key", "Key of the Claude API", Input::Secret) },
            Field { advanced: true, help: "With the documents, their whole text is sent, and paid for, each time", ..Field::new("config.project", "What it is told about the project", Input::Choice {
                options: vec![choice("", "Instructions only"), choice("all", "Instructions and documents"), choice("none", "Nothing")],
            }) },
            Field { help: "Skips this step when its instructions are the same as last time", ..Field::new("cache", "Reuse the result if nothing changed", Input::Switch) },
            Field { advanced: true, placeholder: "e.g., You sort the messages of a support team.", ..Field::new("config.system", "Role of the model", Input::Text) },
            Field { advanced: true, help: "How much it thinks before it answers. More is better, slower and more expensive.", ..Field::new("config.effort", "Effort", Input::Choice {
                options: vec![
                    choice("", "The usual one"), choice("low", "Low"), choice("medium", "Medium"), choice("high", "High"),
                    choice("xhigh", "Very high"), choice("max", "Maximum"),
                ],
            }) },
            Field { advanced: true, placeholder: "32000", help: "In tokens, thinking included", ..Field::new("config.max_tokens", "Longest answer", Input::Number { min: 1.0, max: 64_000.0 }) },
        ],
        how_to_use: "Ask a model one question, without tools or access to files: to sort, summarise or extract. Put the question in \"instructions\", with the text to work on ({output.node-1}). \"config\": {\"answer\": [{\"name\": \"kind\", \"about\": \"bug or question\"}, {\"name\": \"urgent\", \"type\": \"boolean\"}]} gives {output.<this node>.kind} and {output.<this node>.urgent}; types are number, boolean, list, or none for a text.",
        ..Manifest::new("llm")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anthropic::transport::mock::MockHttpClient;
    use std::sync::Mutex;

    /// Asks a server that streams this answer. Returns what was sent, the outcome and the log.
    async fn answered(parts: &[Part], blocks: &[&str], end: Value) -> (Value, Outcome, String) {
        let mock = MockHttpClient::new();
        let start = json!({"type": "message_start", "message": {"id": "m", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
            "content": [], "stop_reason": null, "stop_sequence": null, "usage": {"input_tokens": 1000, "output_tokens": 1}}});
        let mut events = vec![("message_start", start)];
        for (i, text) in blocks.iter().enumerate() {
            events.push(("content_block_start", json!({"type": "content_block_start", "index": i, "content_block": {"type": "text", "text": ""}})));
            for piece in text.split_inclusive(' ') {
                events.push(("content_block_delta", json!({"type": "content_block_delta", "index": i, "delta": {"type": "text_delta", "text": piece}})));
            }
            events.push(("content_block_stop", json!({"type": "content_block_stop", "index": i})));
        }
        events.push(("message_delta", end));
        events.push(("message_stop", json!({"type": "message_stop"})));
        mock.push_events(events);
        let client = Client::builder().api_key("test-key").http_client(mock.clone()).build().unwrap();
        let mut request = MessageCreateParams::new(models::USUAL, [BetaMessageParam::user("Hi")], 100).add_beta(FALLBACK).fallbacks(BetaFallbacksParam::Default);
        if !parts.is_empty() {
            request = request.output_config(BetaOutputConfig::new().format(BetaJsonOutputFormat::new(schema(parts))));
        }
        let said = Mutex::new(Vec::new());
        let outcome = ask(&client, request, parts, &|line: &str| said.lock().unwrap().push(line.to_string())).await;
        let sent = mock.requests();
        let sent = serde_json::from_slice(&sent[0].body).unwrap();
        (sent, outcome, said.into_inner().unwrap().join("\n"))
    }

    fn end(reason: &str, output: i64) -> Value {
        json!({"type": "message_delta", "delta": {"stop_reason": reason, "stop_sequence": null}, "usage": {"input_tokens": 1000, "output_tokens": output}})
    }

    fn part(name: &str, kind: &str) -> Part {
        Part { name: name.into(), kind: kind.into(), about: String::new() }
    }

    #[tokio::test]
    async fn an_answer_is_shown_line_by_line_and_paid_for() {
        let (sent, outcome, log) = answered(&[], &["First line\nand the second"], end("end_turn", 500)).await;
        assert_eq!((outcome.status, outcome.output.as_str()), (NodeStatus::Success, "First line\nand the second"));
        assert!(log.starts_with("First line\nand the second\n1000 tokens read, 500 written"), "{log}");
        assert_eq!(outcome.tokens, Some(Tokens { input: 1000, output: 500 }));
        assert!((outcome.cost_usd.unwrap() - 0.014).abs() < 1e-9);
        assert_eq!((&sent["model"], &sent["fallbacks"], &sent["stream"]), (&json!("claude-opus-5-6"), &json!("default"), &json!(true)));
    }

    #[tokio::test]
    async fn parts_of_the_answer_become_results() {
        let parts = [part("kind", ""), part("urgent", "boolean"), part("tags", "list")];
        let (sent, outcome, _) = answered(&parts, &[r#"{"kind": "a bug", "urgent": true, "tags": ["ui", "été"]}"#], end("end_turn", 9)).await;
        let found: Vec<_> = outcome.results.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(found, [("kind", "a bug"), ("tags", r#"["ui","été"]"#), ("urgent", "true")]);
        let format = &sent["output_config"]["format"];
        assert_eq!((&format["type"], &format["schema"]["additionalProperties"]), (&json!("json_schema"), &json!(false)));
        assert_eq!(format["schema"]["required"], json!(["kind", "urgent", "tags"]));
        let (_, outcome, _) = answered(&parts, &[r#"{"kind": "a bug"}"#], end("end_turn", 9)).await;
        assert_eq!((outcome.status, outcome.output.contains("'urgent' is missing")), (NodeStatus::Failed, true));
    }

    #[tokio::test]
    async fn an_answer_that_is_not_whole_is_a_failure() {
        for (reason, says, is_final) in [
            ("max_tokens", "was cut", true), ("schema_enforcement_failed", "Trying again", false), ("refusal", "declined", true),
            ("something_new", "something_new", false),
        ] {
            let (_, outcome, log) = answered(&[], &["Half of"], end(reason, 5)).await;
            assert_eq!((outcome.status, outcome.is_final), (NodeStatus::Failed, is_final), "{reason}");
            assert!(outcome.output.contains(says) && log.contains(says), "{reason}: {}", outcome.output);
            assert!(outcome.cost_usd.unwrap() > 0.0 && !outcome.output.contains("Half"), "{reason}");
        }
    }

    #[tokio::test]
    async fn every_model_that_worked_is_paid() {
        let usage = |first: i64| {
            let mut end = end("end_turn", 100);
            end["usage"]["iterations"] = json!([
                {"type": "message", "model": "claude-opus-5-6", "input_tokens": 1000, "output_tokens": first, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0},
                {"type": "fallback_message", "model": "claude-opus-4-8", "input_tokens": 1000, "output_tokens": 100, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0},
            ]);
            end
        };
        let (_, outcome, _) = answered(&[], &["Yes"], usage(0)).await;
        assert!((outcome.cost_usd.unwrap() - 0.0075).abs() < 1e-9, "{:?}", outcome.cost_usd);
        let (_, outcome, _) = answered(&[], &["Yes"], usage(50)).await;
        assert!((outcome.cost_usd.unwrap() - 0.0125).abs() < 1e-9, "{:?}", outcome.cost_usd);
        assert_eq!(outcome.tokens, Some(Tokens { input: 2000, output: 150 }));
        let shares: Vec<_> = outcome.models.iter().map(|u| (u.model.as_str(), u.tokens.output)).collect();
        assert_eq!(shares, [("claude-opus-5-6", 50), ("claude-opus-4-8", 100)]);
        assert!((outcome.models.iter().filter_map(|u| u.cost_usd).sum::<f64>() - 0.0125).abs() < 1e-9);
    }

    #[tokio::test]
    async fn a_refused_key_is_not_tried_again() {
        let mock = MockHttpClient::new();
        mock.push_json(401, r#"{"type": "error", "error": {"type": "authentication_error", "message": "invalid key"}}"#);
        let client = Client::builder().api_key("test-key").http_client(mock).build().unwrap();
        let outcome = ask(&client, MessageCreateParams::new(models::USUAL, [BetaMessageParam::user("Hi")], 100), &[], &|_| {}).await;
        assert!(outcome.is_final && outcome.output.contains("invalid key") && !outcome.output.contains("test-key"), "{}", outcome.output);
    }
}
