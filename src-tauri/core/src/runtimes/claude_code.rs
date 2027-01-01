//! Claude Code, the program of Anthropic.

use super::{Runtime, SignIn, Work};
use crate::engine::parse_cost_from_stderr;
use crate::policy::Policy;
use crate::process::{Reader, Said, Tokens, Told, Used};
use crate::work::{self, Progress, Tool};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use tokio::process::Command;

pub struct ClaudeCode;

impl Runtime for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn program(&self) -> &'static str {
        "claude"
    }

    fn how_to_install(&self) -> &'static str {
        "npm install -g @anthropic-ai/claude-code"
    }

    fn how_to_sign_in(&self) -> &'static str {
        "claude auth login"
    }

    fn command(&self, program: &str, work: &Work, policy: &Policy) -> Command {
        let mut command = Command::new(program);
        if let Some(agent) = work.agent {
            command.arg("--agent").arg(agent);
        }
        if let Some(model) = work.model {
            command.arg("--model").arg(model);
        }
        if let Some(session) = work.session {
            // By its id, never "the latest one": that could be the user's own conversation.
            // A copy, so that two steps can start from the same point.
            command.args(["--resume", session, "--fork-session"]);
        }
        command.args(["--print", "--output-format", "stream-json", "--verbose"]);
        command.args(policy.claude_args());
        command
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(Events::default())
    }

    fn tools(&self, project_path: &str) -> HashSet<String> {
        mcp_servers(project_path)
    }

    fn sign_in_question(&self) -> &'static [&'static str] {
        &["auth", "status", "--json"]
    }

    fn sign_in(&self, answer: &str) -> SignIn {
        // The answer also holds the address and the organization of the user: not read.
        let answer: serde_json::Value = serde_json::from_str(answer).unwrap_or_default();
        match answer["loggedIn"].as_bool() {
            Some(true) => SignIn::Yes,
            Some(false) => SignIn::No,
            None => SignIn::Unknown,
        }
    }
}

#[derive(Default)]
struct Events {
    /// Messages whose tokens were counted: each one comes in several parts.
    counted: HashSet<String>,
}

impl Reader for Events {
    /// One `stream-json` event.
    fn line(&mut self, line: &str, told: &mut Told) -> Vec<Said> {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            return vec![];
        };
        let mut shown = Vec::new();
        let now = || chrono::Utc::now().to_rfc3339();
        let parts = || event["message"]["content"].as_array().into_iter().flatten();
        // Set when it comes from an agent that Claude started itself.
        let parent = event["parent_tool_use_id"].as_str().map(str::to_string);
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" => {
                let model = event["model"].as_str().map(|name| Progress::Model { name: name.into() });
                shown.extend(model.map(Said::Progress));
            }
            Some("system") if event["subtype"] == "api_retry" => {
                let why = event["error"].as_str().unwrap_or("no answer").replace('_', " ");
                let wait = event["retry_delay_ms"].as_f64().unwrap_or(0.0) / 1000.0;
                shown.push(Said::Line(format!("Claude API: {}, trying again in {:.0}s ({}/{})", why, wait, event["attempt"], event["max_retries"])));
            }
            Some("assistant") => {
                if event["message"]["id"].as_str().is_none_or(|id| self.counted.insert(id.into())) {
                    let tokens = tokens_read(&event["message"]["usage"]);
                    told.read += tokens;
                    shown.extend((tokens > 0).then_some(Said::Progress(Progress::Read { tokens })));
                }
                for item in parts() {
                    match item["type"].as_str() {
                        Some("text") => {
                            let text = item["text"].as_str().unwrap_or_default();
                            shown.extend(text.lines().filter(|l| !l.is_empty()).map(|l| Said::Line(l.to_string())));
                            // What an agent of Claude says is for Claude, not for the next step.
                            if parent.is_none() {
                                told.keep(text);
                            }
                        }
                        Some("tool_use") => {
                            let tool = Tool {
                                id: item["id"].as_str().unwrap_or_default().into(),
                                name: item["name"].as_str().unwrap_or("unknown").into(),
                                target: work::target(&item["input"]),
                                parent: parent.clone(),
                                started_at: now(),
                                finished_at: None,
                                failed: false,
                            };
                            shown.push(Said::Progress(Progress::Tool { tool }));
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                let results = parts().filter(|item| item["type"] == "tool_result");
                shown.extend(results.filter_map(|item| {
                    let failed = item["is_error"].as_bool().unwrap_or(false);
                    Some(Said::Progress(Progress::Done { id: item["tool_use_id"].as_str()?.into(), at: now(), failed }))
                }));
            }
            Some("result") => {
                told.answer = event["result"].as_str().map(str::to_string);
                told.cost_usd = event["total_cost_usd"].as_f64();
                told.models = used_by_model(&event["modelUsage"]);
                told.tokens = total(&told.models).or_else(|| {
                    let usage = &event["usage"];
                    usage["output_tokens"].as_i64().map(|output| Tokens { input: tokens_read(usage), output })
                });
                told.session_id = event["session_id"].as_str().map(str::to_string);
                told.failed = event["is_error"].as_bool().unwrap_or(false);
                if told.failed {
                    let detail = told.answer.as_deref().or(event["subtype"].as_str()).unwrap_or("no detail");
                    shown.push(Said::Line(format!("Claude reported an error: {}", detail)));
                }
            }
            _ => {}
        }
        shown
    }

    fn cost_in(&self, messages: &[String]) -> Option<f64> {
        parse_cost_from_stderr(messages)
    }
}

/// What the model read for one answer, whatever its price.
fn tokens_read(usage: &serde_json::Value) -> i64 {
    let read = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"];
    read.iter().filter_map(|name| usage[name].as_i64()).sum()
}

/// The same for a whole conversation: `usage` leaves out the agents that Claude started.
fn used_by_model(models: &serde_json::Value) -> Vec<Used> {
    let used = models.as_object().into_iter().flatten().map(|(model, usage)| {
        let count = |name: &str| usage[name].as_i64().unwrap_or(0);
        let input = count("inputTokens") + count("cacheReadInputTokens") + count("cacheCreationInputTokens");
        Used { model: model.clone(), cost_usd: usage["costUSD"].as_f64(), tokens: Tokens { input, output: count("outputTokens") } }
    });
    used.collect()
}

fn total(models: &[Used]) -> Option<Tokens> {
    let mut total = Tokens::default();
    models.iter().for_each(|used| total += used.tokens);
    (total != Tokens::default()).then_some(total)
}

#[derive(Debug, Deserialize)]
struct McpConfig {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: HashMap<String, serde_json::Value>,
}

fn mcp_servers(project_path: &str) -> HashSet<String> {
    let mut tools = HashSet::new();

    // Read global ~/.claude/mcp.json
    if let Ok(home) = std::env::var("HOME") {
        let global_path = std::path::Path::new(&home).join(".claude").join("mcp.json");
        if let Ok(content) = std::fs::read_to_string(&global_path) {
            if let Ok(config) = serde_json::from_str::<McpConfig>(&content) {
                tools.extend(config.mcp_servers.keys().cloned());
            }
        }
    }

    // Read project-level .mcp.json
    let project_mcp = std::path::Path::new(project_path).join(".mcp.json");
    if let Ok(content) = std::fs::read_to_string(&project_mcp) {
        if let Ok(config) = serde_json::from_str::<McpConfig>(&content) {
            tools.extend(config.mcp_servers.keys().cloned());
        }
    }

    tools
}
