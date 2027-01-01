//! What happens during a run, in order, in a file of its own. The interface shows it as it
//! comes, and can build it again from the file: after a reload, or long after the end.

use crate::engine::Events;
use crate::work::{Progress, Work};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A program that never stops writing must not fill the disk.
const MAX_FILE: u64 = 200 * 1024 * 1024;
/// Lines of a step given back to the interface: as many as it keeps.
const MAX_LINES: usize = 2000;

pub struct Journal {
    events: Arc<dyn Events>,
    out: Mutex<Out>,
}

struct Out {
    /// Number of the last event. Each run counts its own.
    seq: u64,
    file: Option<File>,
    size: u64,
}

pub fn path(folder: &Path, run_id: &str) -> PathBuf {
    folder.join(format!("{}.jsonl", run_id))
}

impl Journal {
    /// Without a file, events are only shown.
    pub fn new(events: Arc<dyn Events>, file: Option<&Path>) -> Self {
        let file = file.and_then(|path| {
            let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
            let opened = folder.and_then(|_| OpenOptions::new().create(true).append(true).open(path));
            opened.map_err(|e| log::error!("The log of this run will not be kept: {}: {}", path.display(), e)).ok()
        });
        Self { events, out: Mutex::new(Out { seq: 0, file, size: 0 }) }
    }

    /// Number, keep and show an event. What it says must already be hidden from secrets.
    pub fn send(&self, name: &str, mut payload: Value) {
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        out.seq += 1;
        payload["seq"] = out.seq.into();
        if let Some(entry) = entry(name, &payload) {
            out.write(entry);
        }
        self.events.send(name, payload);
    }

    /// Number of the last event sent.
    pub fn position(&self) -> u64 {
        self.out.lock().unwrap_or_else(|e| e.into_inner()).seq
    }
}

impl Out {
    fn write(&mut self, mut entry: Value) {
        let Some(file) = &mut self.file else { return };
        entry["seq"] = self.seq.into();
        entry["at"] = chrono::Utc::now().to_rfc3339().into();
        let mut line = entry.to_string();
        line.push('\n');
        self.size += line.len() as u64;
        // In one go, and never held back: the app may stop at any moment.
        let written = file.write_all(line.as_bytes());
        if let Err(e) = &written {
            log::error!("The log of a run is cut short: {}", e);
        }
        if self.size > MAX_FILE {
            let _ = file.write_all(b"{\"event\":\"cut\"}\n");
            log::warn!("The log of a run is larger than {} MB: the rest is not kept", MAX_FILE >> 20);
        }
        if written.is_err() || self.size > MAX_FILE {
            self.file = None;
        }
    }
}

/// What is worth keeping. Results are in the database.
fn entry(name: &str, payload: &Value) -> Option<Value> {
    let result = &payload["node_result"];
    match name {
        "node-log" => Some(json!({ "event": "log", "node_id": payload["node_id"], "lines": [payload["line"]] })),
        "node-log-batch" => Some(json!({ "event": "log", "node_id": payload["node_id"], "lines": payload["lines"] })),
        "agent-update" => Some(json!({ "event": "agent", "node_id": payload["node_id"], "progress": payload["progress"] })),
        "run-update-delta" if result.is_object() => Some(json!({
            "event": "step", "node_id": result["node_id"], "name": result["node_name"], "status": result["status"],
            "started_at": result["started_at"],
        })),
        "run-update" => Some(json!({ "event": "run", "status": payload["status"] })),
        "approval-requested" => Some(json!({
            "event": "question", "node_id": payload["node_id"], "reason": payload["reason"], "command": payload["command"],
        })),
        _ => None,
    }
}

/// What a journal says.
#[derive(Default)]
pub struct Told {
    /// The last lines of each step.
    pub logs: HashMap<String, VecDeque<String>>,
    /// What each AI step did.
    pub agents: HashMap<String, Work>,
    /// Steps that started and did not end: name and start.
    pub unfinished: HashMap<String, (String, Option<String>)>,
}

/// Read a journal, up to event number `until`.
pub fn read(path: &Path, until: u64) -> Told {
    let mut told = Told::default();
    let Ok(file) = File::open(path) else { return told };
    // The last line may be incomplete, if the app stopped while writing it.
    let lines = BufReader::new(file).split(b'\n').map_while(Result::ok);
    for entry in lines.filter_map(|line| serde_json::from_slice::<Value>(&line).ok()) {
        if entry["seq"].as_u64().is_some_and(|seq| seq > until) {
            break;
        }
        let Some(node) = entry["node_id"].as_str() else { continue };
        match entry["event"].as_str() {
            Some("log") => {
                let kept = told.logs.entry(node.into()).or_default();
                kept.extend(entry["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)));
                kept.drain(..kept.len().saturating_sub(MAX_LINES));
            }
            Some("agent") => {
                let work = told.agents.entry(node.into()).or_default();
                let progress = entry["progress"].as_array().into_iter().flatten();
                // One that only a newer version knows is left out.
                progress.filter_map(|p| serde_json::from_value::<Progress>(p.clone()).ok()).for_each(|p| work.add(p));
            }
            Some("step") if entry["status"] == "Running" => {
                let text = |key: &str| entry[key].as_str().map(String::from);
                told.unfinished.insert(node.into(), (text("name").unwrap_or_default(), text("started_at")));
            }
            Some("step") => {
                told.unfinished.remove(node);
                if let Some(work) = told.agents.get_mut(node) {
                    work.close();
                }
            }
            _ => {}
        }
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Seen(Mutex<Vec<u64>>);
    impl Events for Seen {
        fn send(&self, _: &str, payload: Value) {
            self.0.lock().unwrap().push(payload["seq"].as_u64().unwrap());
        }
    }

    #[test]
    fn what_was_sent_can_be_read_again() {
        let folder = std::env::temp_dir().join(format!("agentflow-journal-{}", uuid::Uuid::new_v4()));
        let file = path(&folder, "run-1");
        let seen = Arc::new(Seen(Mutex::default()));
        let journal = Journal::new(seen.clone(), Some(&file));
        let step = |id: &str, status: &str| json!({ "node_result": { "node_id": id, "node_name": id, "status": status } });
        journal.send("run-update-delta", step("a", "Running"));
        for i in 0..MAX_LINES + 5 {
            journal.send("node-log", json!({ "node_id": "a", "line": format!("é {}", i) }));
        }
        journal.send("run-update-delta", step("a", "Success"));
        journal.send("run-update-delta", step("b", "Running"));
        journal.send("node-log-batch", json!({ "node_id": "b", "lines": ["1", "2"] }));
        let end = journal.position();
        journal.send("node-log-batch", json!({ "node_id": "b", "lines": ["later"] }));
        // As if the app had stopped in the middle of a line
        std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{\"event\":\"lo").unwrap();

        let told = read(&file, end);
        assert_eq!((told.logs["a"].len(), told.logs["a"][0].as_str()), (MAX_LINES, "é 5"));
        assert_eq!(told.logs["b"], ["1", "2"]);
        assert_eq!(told.unfinished.keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(read(&file, u64::MAX).logs["b"].len(), 3);
        assert_eq!(*seen.0.lock().unwrap(), (1..=end + 1).collect::<Vec<_>>());
        drop(journal); // Windows does not delete a file that is open
        std::fs::remove_dir_all(folder).unwrap();
    }
}
