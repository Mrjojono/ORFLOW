//! What an AI step does while it works: its task, the tools it uses, what it has read.

use crate::text;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Tools shown for a step. All of them are in the journal.
const MAX_TOOLS: usize = 100;
/// Longest description of what a tool is used on.
const MAX_TARGET: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub agent: Option<String>,
    /// The one that answers, as soon as it is known.
    pub model: Option<String>,
    pub task: String,
    /// The last ones, oldest first.
    pub tools: Vec<Tool>,
    /// All of them.
    pub tool_count: u32,
    /// Tokens read so far. Those written are only known at the end.
    pub read: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    /// A file, a command, an address…
    pub target: String,
    /// The tool that started the agent that uses this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub started_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
    #[serde(default)]
    pub failed: bool,
}

/// One thing that happened. The journal keeps these, and the rest is built from them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Progress {
    Task { agent: Option<String>, model: Option<String>, task: String },
    Model { name: String },
    Read { tokens: i64 },
    Tool { tool: Tool },
    Done { id: String, at: String, failed: bool },
}

impl Work {
    pub fn add(&mut self, progress: Progress) {
        match progress {
            // Another attempt, or another turn of a loop: what was done before still counts.
            Progress::Task { agent, model, task } => {
                self.agent = agent;
                self.model = model.or(self.model.take());
                self.task = task;
                self.close();
            }
            Progress::Model { name } => self.model = Some(name),
            Progress::Read { tokens } => self.read += tokens,
            Progress::Tool { tool } => {
                self.tool_count += 1;
                self.tools.push(tool);
                if self.tools.len() > MAX_TOOLS {
                    self.tools.remove(0);
                }
            }
            Progress::Done { id, at, failed } => {
                if let Some(tool) = self.tools.iter_mut().rev().find(|t| t.id == id) {
                    tool.finished_at = Some(at);
                    tool.failed = failed;
                }
            }
        }
    }

    /// Nothing is in progress any more: a program that was stopped does not say how its tools ended.
    pub fn close(&mut self) {
        for tool in self.tools.iter_mut().filter(|t| t.finished_at.is_none()) {
            tool.finished_at = Some(tool.started_at.clone());
        }
    }
}

/// What a tool is used on, in a few words. Each tool has its own settings: the first that says
/// something is taken, the best known first.
pub fn target(input: &Value) -> String {
    const KEYS: &[&str] = &[
        "file_path", "notebook_path", "command", "pattern", "url", "query", "description", "skill", "path", "prompt",
    ];
    let doing = || {
        let todos = input["todos"].as_array()?;
        todos.iter().find(|t| t["status"] == "in_progress")?["content"].as_str()
    };
    let known = KEYS.iter().find_map(|key| input[key].as_str());
    let any = || input.as_object()?.values().find_map(Value::as_str);
    let text = known.or_else(doing).or_else(any).unwrap_or_default();
    let line = text.trim().lines().next().unwrap_or_default();
    text::head(line, MAX_TARGET).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(id: &str) -> Progress {
        let tool = Tool {
            id: id.into(), name: "Read".into(), target: "a".into(), parent: None, started_at: "1".into(), finished_at: None, failed: false,
        };
        Progress::Tool { tool }
    }

    #[test]
    fn a_tool_says_what_it_is_used_on() {
        for (input, expected) in [
            (json!({"offset": 3, "file_path": "src/a.ts"}), "src/a.ts"),
            (json!({"description": "Run the tests", "command": "npm test\necho done"}), "npm test"),
            (json!({"path": "src", "pattern": "TODO"}), "TODO"),
            (json!({"todos": [{"content": "one", "status": "completed"}, {"content": "two", "status": "in_progress"}]}), "two"),
            (json!({"issue": "AB-12", "limit": 3}), "AB-12"),
            (json!({"limit": 3}), ""),
            (json!(null), ""),
        ] {
            assert_eq!(target(&input), expected, "{}", input);
        }
    }

    #[test]
    fn the_last_tools_are_kept_and_all_are_counted() {
        let mut work = Work::default();
        for i in 0..MAX_TOOLS + 5 {
            work.add(tool(&i.to_string()));
        }
        work.add(Progress::Done { id: "104".into(), at: "2".into(), failed: true });
        work.add(Progress::Done { id: "0".into(), at: "2".into(), failed: true }); // no longer kept
        assert_eq!((work.tools.len(), work.tool_count, work.tools[0].id.as_str()), (MAX_TOOLS, 105, "5"));
        let last = work.tools.last().unwrap();
        assert_eq!((last.finished_at.as_deref(), last.failed), (Some("2"), true));
    }

    #[test]
    fn another_attempt_adds_to_the_first() {
        let mut work = Work::default();
        let task = |model: Option<&str>| Progress::Task { agent: None, model: model.map(String::from), task: "do".into() };
        work.add(task(None));
        work.add(Progress::Model { name: "claude-opus-5-6".into() });
        work.add(tool("a"));
        work.add(Progress::Read { tokens: 10 });
        work.add(task(None));
        work.add(Progress::Read { tokens: 5 });
        assert_eq!((work.read, work.tool_count, work.model.as_deref()), (15, 1, Some("claude-opus-5-6")));
        assert!(work.tools[0].finished_at.is_some(), "the first attempt is over, and its tools too");
    }
}
