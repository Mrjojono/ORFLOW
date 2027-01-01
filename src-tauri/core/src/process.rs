//! External commands: started, streamed, and stopped with everything they started.

use crate::engine::{parse_cost_from_stderr, NodeStatus};
use crate::text;
use crate::work::{self, Progress, Tool};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, watch};

/// Output kept per step and handed to the next ones.
const MAX_CAPTURE: usize = 102_400;
/// Time left to a program to finish cleanly before it is killed.
const GRACE: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct Outcome {
    pub status: NodeStatus,
    pub exit_code: Option<i32>,
    pub cost_usd: Option<f64>,
    pub tokens: Option<Tokens>,
    /// The same for each model, when it is told.
    pub models: Vec<Used>,
    /// What it gives besides its output, as `{output.step.name}`.
    pub results: BTreeMap<String, String>,
    pub output: String,
    /// Claude conversation, to continue it in a later step.
    pub session_id: Option<String>,
    /// Trying again would change nothing.
    pub is_final: bool,
}

/// What a model read and wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    pub input: i64,
    pub output: i64,
}

/// What one model did, and cost if it is known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Used {
    /// Empty: it was not recorded.
    pub model: String,
    pub cost_usd: Option<f64>,
    pub tokens: Tokens,
}

/// What a command tells while it runs.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Line(String),
    Progress(Progress),
}

impl std::ops::AddAssign for Tokens {
    fn add_assign(&mut self, other: Self) {
        self.input += other.input;
        self.output += other.output;
    }
}

impl Outcome {
    pub fn new(status: NodeStatus, output: impl Into<String>) -> Self {
        let exit_code = match status {
            NodeStatus::Success | NodeStatus::Skipped => Some(0),
            NodeStatus::Failed => Some(1),
            _ => None,
        };
        Self {
            status,
            exit_code,
            cost_usd: None,
            tokens: None,
            models: Vec::new(),
            results: BTreeMap::new(),
            output: output.into(),
            session_id: None,
            is_final: false,
        }
    }
}

/// Resolves when the run is cancelled, immediately if it already is.
pub async fn cancelled(cancel: &watch::Receiver<bool>) {
    let mut cancel = cancel.clone();
    // An error means the run no longer exists: same thing.
    let _ = cancel.wait_for(|c| *c).await.is_ok();
}

// --- Process trees ---

/// Commands being executed, to stop them if the app quits.
static RUNNING: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

fn running() -> std::sync::MutexGuard<'static, BTreeSet<u32>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// A command and everything it started. Dropping it before `release` kills them all.
struct Tree(u32);

impl Tree {
    fn new(pid: u32) -> Self {
        running().insert(pid);
        Self(pid)
    }

    /// The command ended by itself. What it left in the background was meant to stay.
    fn release(self) {
        running().remove(&self.0);
        std::mem::forget(self);
    }

    async fn stop(self, child: &mut Child) {
        ask_to_stop(self.0);
        let ended = tokio::time::timeout(GRACE, async {
            let _ = child.wait().await;
            while is_alive(self.0) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        });
        if ended.await.is_ok() {
            self.release();
        } else {
            drop(self);
            let _ = child.wait().await;
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        kill(self.0);
        running().remove(&self.0);
    }
}

/// Stop every command still running. Called when the app quits.
pub fn stop_all() {
    let pids: Vec<u32> = running().iter().copied().collect();
    pids.iter().for_each(|pid| ask_to_stop(*pid));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(1) && pids.iter().any(|pid| is_alive(*pid)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    pids.into_iter().filter(|pid| is_alive(*pid)).for_each(kill);
}

/// In the environment of each command, and so of all it starts: which step it works for.
pub const MARK: &str = "AGENTFLOW_STEP";

pub fn mark(run_id: &str, step: &str) -> String {
    format!("{}:{}", run_id, step)
}

/// Stop what these steps left behind when the app was killed, before they run again.
/// Returns how many processes there were. Only done where the environment can be read.
#[cfg(target_os = "linux")]
pub fn stop_left_over(marks: &std::collections::HashSet<String>) -> usize {
    let start = Instant::now();
    let found = marked(marks);
    let mut left = found.clone();
    let mut signal = libc::SIGTERM;
    while !left.is_empty() && start.elapsed() < GRACE * 2 {
        for pid in &left {
            // SAFETY: plain system call. `pid` comes from /proc, never 0 or negative.
            unsafe { libc::kill(*pid, signal) };
        }
        std::thread::sleep(Duration::from_millis(50));
        signal = if start.elapsed() < GRACE { 0 } else { libc::SIGKILL };
        left = marked(marks);
    }
    found.len()
}
#[cfg(target_os = "linux")]
fn marked(marks: &std::collections::HashSet<String>) -> Vec<i32> {
    let is_marked = |pid: &i32| {
        let environment = std::fs::read(format!("/proc/{}/environ", pid)).unwrap_or_default();
        environment.split(|b| *b == 0).any(|entry| {
            let entry = String::from_utf8_lossy(entry);
            entry.split_once('=').is_some_and(|(name, value)| name == MARK && marks.contains(value))
        })
    };
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let pids = all.filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok());
    pids.filter(|pid| *pid != std::process::id() as i32).filter(is_marked).collect()
}
#[cfg(not(target_os = "linux"))]
pub fn stop_left_over(_marks: &std::collections::HashSet<String>) -> usize {
    0
}

// Each command leads its own process group, which its children join.
#[cfg(unix)]
fn signal(pid: u32, signal: i32) -> bool {
    // SAFETY: plain system call. `pid` is a group we created, never 0 or 1.
    unsafe { libc::killpg(pid as i32, signal) == 0 }
}
#[cfg(unix)]
fn ask_to_stop(pid: u32) {
    signal(pid, libc::SIGTERM);
}
#[cfg(unix)]
fn is_alive(pid: u32) -> bool {
    signal(pid, 0)
}
#[cfg(unix)]
fn kill(pid: u32) {
    signal(pid, libc::SIGKILL);
}

// Windows has no polite way to stop a console program: the whole tree is ended at once.
#[cfg(windows)]
fn ask_to_stop(pid: u32) {
    kill(pid);
}
#[cfg(windows)]
fn is_alive(_pid: u32) -> bool {
    false
}
#[cfg(windows)]
fn kill(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

// --- Output ---

#[derive(Default)]
struct Capture {
    stdout: String,
    stderr: Vec<String>,
    stderr_size: usize,
    /// Claude's final answer, better than the text gathered along the way.
    answer: Option<String>,
    cost_usd: Option<f64>,
    tokens: Option<Tokens>,
    models: Vec<Used>,
    session_id: Option<String>,
    reported_error: bool,
    cut: bool,
    /// Messages whose tokens were counted: each one comes in several parts.
    counted: HashSet<String>,
    /// What they add up to, for a conversation that is cut short.
    read: i64,
}

impl Capture {
    /// Keep a line of output, up to the limit.
    fn keep(&mut self, line: &str) {
        let room = MAX_CAPTURE.saturating_sub(self.stdout.len());
        if !self.stdout.is_empty() && room > 0 {
            self.stdout.push('\n');
        }
        let kept = text::head(line, room);
        self.cut |= kept.len() < line.len();
        self.stdout.push_str(kept);
    }

    fn keep_stderr(&mut self, line: &str) {
        if self.stderr_size < MAX_CAPTURE {
            self.stderr_size += line.len() + 1;
            self.stderr.push(line.to_string());
        }
    }

    /// Read one `stream-json` event of the Claude CLI. Returns what to show.
    fn claude_event(&mut self, line: &str) -> Vec<Said> {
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
                    self.read += tokens;
                    shown.extend((tokens > 0).then_some(Said::Progress(Progress::Read { tokens })));
                }
                for item in parts() {
                    match item["type"].as_str() {
                        Some("text") => {
                            let text = item["text"].as_str().unwrap_or_default();
                            shown.extend(text.lines().filter(|l| !l.is_empty()).map(|l| Said::Line(l.to_string())));
                            // What an agent of Claude says is for Claude, not for the next step.
                            if parent.is_none() {
                                self.keep(text);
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
                self.answer = event["result"].as_str().map(str::to_string);
                self.cost_usd = event["total_cost_usd"].as_f64();
                self.models = used_by_model(&event["modelUsage"]);
                self.tokens = total(&self.models).or_else(|| {
                    let usage = &event["usage"];
                    usage["output_tokens"].as_i64().map(|output| Tokens { input: tokens_read(usage), output })
                });
                self.session_id = event["session_id"].as_str().map(str::to_string);
                self.reported_error = event["is_error"].as_bool().unwrap_or(false);
                if self.reported_error {
                    let detail = self.answer.as_deref().or(event["subtype"].as_str()).unwrap_or("no detail");
                    shown.push(Said::Line(format!("Claude reported an error: {}", detail)));
                }
            }
            _ => {}
        }
        shown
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

/// Call `on_line` for each line. Bytes that are not valid text are replaced, not fatal:
/// a reader that stops would block the command.
async fn read_lines(source: impl AsyncRead + Unpin, mut on_line: impl FnMut(&str)) {
    let mut reader = BufReader::new(source);
    let mut bytes = Vec::new();
    while matches!(reader.read_until(b'\n', &mut bytes).await, Ok(n) if n > 0) {
        while matches!(bytes.last(), Some(b'\n' | b'\r')) {
            bytes.pop();
        }
        on_line(&String::from_utf8_lossy(&bytes));
        bytes.clear();
    }
}

/// Run a command to its end, its time limit or the cancellation, whichever comes first.
///
/// `input` is what the command reads. A text given this way has no size limit, cannot be
/// taken for an option, and does not appear in the list of processes.
pub async fn run(
    mut command: Command,
    input: Option<String>,
    claude: bool,
    limit: Option<Duration>,
    cancel: &watch::Receiver<bool>,
    log: impl Fn(Vec<Said>) + Send + Sync + 'static,
) -> Outcome {
    // No input: a program that asks a question must fail, not wait for nobody.
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            let message = format!("Could not start the command: {}", e);
            log(vec![Said::Line(message.clone())]);
            return Outcome { exit_code: None, ..Outcome::new(NodeStatus::Failed, message) };
        }
    };
    let pid = child.id().expect("a process that was just started has an id");
    let tree = Tree::new(pid);
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        // A command may end without reading everything: not an error.
        tokio::spawn(async move { stdin.write_all(input.as_bytes()).await });
    }

    let capture = Arc::new(Mutex::new(Capture::default()));
    let lock = |c: &Arc<Mutex<Capture>>| -> Capture {
        std::mem::take(&mut *c.lock().unwrap_or_else(|e| e.into_inner()))
    };
    let log = Arc::new(log);
    let (lines, mut to_show) = mpsc::unbounded_channel::<Said>();

    if let Some(stdout) = child.stdout.take() {
        let (lines, capture) = (lines.clone(), capture.clone());
        tokio::spawn(read_lines(stdout, move |line| {
            let mut capture = capture.lock().unwrap_or_else(|e| e.into_inner());
            if claude {
                capture.claude_event(line).into_iter().for_each(|l| drop(lines.send(l)));
            } else {
                capture.keep(line);
                let _ = lines.send(Said::Line(line.to_string()));
            }
        }));
    }
    if let Some(stderr) = child.stderr.take() {
        let capture = capture.clone();
        tokio::spawn(read_lines(stderr, move |line| {
            capture.lock().unwrap_or_else(|e| e.into_inner()).keep_stderr(line);
            let _ = lines.send(Said::Line(format!("[stderr] {}", line)));
        }));
    } else {
        drop(lines);
    }
    // Shows lines in small batches. Ends when both readers have reached the end.
    let shown = log.clone();
    let mut display = tokio::spawn(async move {
        while let Some(first) = to_show.recv().await {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let mut batch = vec![first];
            while let Ok(line) = to_show.try_recv() {
                batch.push(line);
            }
            shown(batch);
        }
    });

    let time_is_up = async {
        match limit {
            Some(limit) => tokio::time::sleep(limit).await,
            None => std::future::pending().await,
        }
    };
    let ended = tokio::select! {
        exit = child.wait() => Some(exit),
        _ = time_is_up => None,
        _ = cancelled(cancel) => None,
    };
    let Some(exit) = ended else {
        tree.stop(&mut child).await;
        let _ = tokio::time::timeout(Duration::from_millis(500), &mut display).await;
        let stopped = *cancel.borrow() || cancel.has_changed().is_err();
        let (status, message) = if stopped {
            (NodeStatus::Cancelled, "Cancelled: the command was stopped".to_string())
        } else {
            let secs = limit.unwrap_or_default().as_secs_f64();
            (NodeStatus::Failed, format!("Timeout after {:.0}s: the command was stopped", secs))
        };
        log(vec![Said::Line(message)]);
        let done = lock(&capture);
        // It was paid for, even if its cost is not known.
        let tokens = (done.read > 0).then_some(Tokens { input: done.read, output: 0 });
        return Outcome { exit_code: None, tokens, ..Outcome::new(status, done.stdout) };
    };

    // The end of the output can arrive after the end of the command. If a process left in
    // the background still holds it open, do not wait for that one.
    if tokio::time::timeout(Duration::from_millis(500), &mut display).await.is_err() && !is_alive(pid) {
        let _ = tokio::time::timeout(Duration::from_secs(10), &mut display).await;
    }
    tree.release();

    let done = lock(&capture);
    if done.cut {
        log(vec![Said::Line(format!("Only the first {} KB of this output are passed to the next steps", MAX_CAPTURE / 1024))]);
    }
    let code = match exit {
        Ok(exit) => exit.code(),
        Err(e) => {
            log(vec![Said::Line(format!("Process error: {}", e))]);
            None
        }
    };
    let status = if code == Some(0) && !done.reported_error { NodeStatus::Success } else { NodeStatus::Failed };
    Outcome {
        status,
        exit_code: code,
        cost_usd: if claude { done.cost_usd.or_else(|| parse_cost_from_stderr(&done.stderr)) } else { None },
        tokens: done.tokens,
        models: done.models,
        session_id: done.session_id,
        ..Outcome::new(NodeStatus::Success, done.answer.unwrap_or(done.stdout))
    }
}

/// The same on every system: the commands are this very program, started again with a part to play.
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    const PART: &str = "AGENTFLOW_TEST_PART";
    const FILE: &str = "AGENTFLOW_TEST_FILE";

    fn actor(part: &str, file: &Path) -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "process::tests::actor_of_the_other_tests", "--nocapture"]).env(PART, part).env(FILE, file);
        command
    }

    /// Does nothing in a normal run of the tests.
    #[test]
    fn actor_of_the_other_tests() {
        let Ok(part) = std::env::var(PART) else { return };
        let file = PathBuf::from(std::env::var(FILE).unwrap());
        match part.as_str() {
            // Shows that it is alive. Ends by itself if a test fails to stop it.
            "ticker" => {
                for tick in 0..300 {
                    std::fs::write(&file, tick.to_string()).unwrap();
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            "parent" => drop(actor("ticker", &file).status()),
            "grandparent" => drop(actor("parent", &file).status()),
            "talker" => {
                println!("said: {}", std::io::read_to_string(std::io::stdin()).unwrap());
                eprintln!("a warning");
                std::process::exit(3);
            }
            // The app: it quits while a command is running.
            "app" => runtime().block_on(async {
                let (_cancel, cancelled) = watch::channel(false);
                let started = file.clone();
                tokio::spawn(async move { run(actor("grandparent", &file).into(), None, false, None, &cancelled, |_| {}).await });
                ticks(&started).await;
                stop_all();
                std::process::exit(0);
            }),
            other => panic!("unknown part {}", other),
        }
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    struct TempFile(PathBuf);
    impl TempFile {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("agentflow-process-{}", uuid::Uuid::new_v4())))
        }
    }
    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// Wait for the first sign of life.
    async fn ticks(file: &Path) {
        for _ in 0..600 {
            if file.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the command never started");
    }

    async fn is_ticking(file: &Path) -> bool {
        let before = std::fs::read(file).unwrap();
        tokio::time::sleep(Duration::from_millis(600)).await;
        std::fs::read(file).unwrap() != before
    }

    #[tokio::test]
    async fn cancelling_stops_the_children_of_the_children() {
        let file = TempFile::new();
        let (cancel, cancelled) = watch::channel(false);
        let command = actor("grandparent", &file.0).into();
        let running = tokio::spawn(async move { run(command, None, false, None, &cancelled, |_| {}).await });
        ticks(&file.0).await;
        assert!(is_ticking(&file.0).await);
        cancel.send(true).unwrap();
        assert_eq!(running.await.unwrap().status, NodeStatus::Cancelled);
        assert!(!is_ticking(&file.0).await);
    }

    #[tokio::test]
    async fn a_time_limit_stops_the_children_too() {
        let file = TempFile::new();
        let (_cancel, cancelled) = watch::channel(false);
        let limit = Some(Duration::from_secs(3));
        let outcome = run(actor("grandparent", &file.0).into(), None, false, limit, &cancelled, |_| {}).await;
        assert_eq!((outcome.status, outcome.exit_code), (NodeStatus::Failed, None));
        assert!(file.0.exists(), "the command had no time to start");
        assert!(!is_ticking(&file.0).await);
    }

    #[tokio::test]
    async fn quitting_stops_everything() {
        let file = TempFile::new();
        let mut app = Command::from(actor("app", &file.0));
        assert!(app.stdout(Stdio::null()).status().await.unwrap().success());
        assert!(!is_ticking(&file.0).await);
    }

    #[tokio::test]
    async fn a_command_reads_its_input_and_gives_its_result() {
        let file = TempFile::new();
        let (_cancel, cancelled) = watch::channel(false);
        let shown = Arc::new(Mutex::new(Vec::new()));
        let log = shown.clone();
        let outcome = run(actor("talker", &file.0).into(), Some("été 🚀".into()), false, None, &cancelled, move |lines| {
            log.lock().unwrap().extend(lines);
        });
        let outcome = outcome.await;
        assert_eq!((outcome.status, outcome.exit_code), (NodeStatus::Failed, Some(3)));
        assert!(outcome.output.contains("said: été 🚀"), "{}", outcome.output);
        assert!(shown.lock().unwrap().iter().any(|l| *l == Said::Line("[stderr] a warning".into())));
    }
}
