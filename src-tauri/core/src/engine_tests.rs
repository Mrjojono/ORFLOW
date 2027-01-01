//! End-to-end tests of the execution engine: real loop, real processes, fake Claude CLI.
//!
//! Every test asserts the behaviour we WANT. Tests of bugs listed in `docs/audit/` carry
//! `#[should_panic(expected = "BUG <id>")]`: they pass while the bug exists and start
//! failing once it is fixed. Fixing a bug therefore means deleting that attribute.

use super::*;
use crate::how::{Cause, Extent, Part};
use crate::pipelines::{save_pipeline, Pipeline, PipelineEdge, PipelineNode, Position};
use crate::triggers::Triggers;
use std::path::PathBuf;
use std::time::Duration;

fn node(id: &str, ty: &str, ins: &str) -> PipelineNode {
    PipelineNode {
        id: id.into(), name: id.into(), node_type: ty.into(), instructions: ins.into(),
        agent: None, inputs: vec![], outputs: vec![], retry: None, timeout: None,
        children: None, pipeline_ref: None, requires_tools: vec![], model: None, cache: false,
        loop_separator: None, max_iterations: None, loop_timeout: None, loop_model: None, config: Default::default(), sample: None,
        position: Position { x: 0.0, y: 0.0 },
    }
}
fn edge(f: &str, t: &str, c: Option<&str>) -> PipelineEdge {
    PipelineEdge { id: format!("{f}-{t}"), from: f.into(), to: t.into(), condition: c.map(|s| s.into()), ..Default::default() }
}
fn pipe(nodes: Vec<PipelineNode>, edges: Vec<PipelineEdge>) -> Pipeline {
    Pipeline { id: None, format: 2, name: "main".into(), description: "".into(), version: "1".into(), variables: HashMap::new(),
        nodes, edges, shared_session: false, default_model: None, max_cost_usd: None, returns: Default::default() }
}
/// Fresh directory, unique to this process and test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("agentflow-tests-{}", std::process::id())).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn allow(dir: &std::path::Path, policy: crate::policy::Policy) {
    crate::projects::open_for_tests(dir.to_str().unwrap(), true, policy);
}
struct Silent;
impl Events for Silent {
    fn send(&self, _: &str, _: serde_json::Value) {}
}
struct Env { dir: PathBuf, pool: SqlitePool, run: ActiveRunHandle }
impl Env {
    fn engine(&self) -> Engine {
        Engine::new(self.pool.clone(), Arc::new(Silent), Some(self.dir.join("runs")))
    }
}
async fn env(name: &str) -> Env {
    let dir = temp_dir(name);
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1)
        .connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display())).await.unwrap();
    crate::migrations::run(&pool, &dir).await.unwrap();
    allow(&dir, crate::policy::Policy::default());
    Env { dir, pool, run: Arc::new(Mutex::new(None)) }
}
/// Runs `p` as run `id`, reusing the steps of run `resumed`.
async fn go(e: &Env, id: &str, p: &Pipeline, cli: &str, resumed: Option<&str>) -> String {
    go_with(e, id, p, cli, resumed, HashMap::new(), &[]).await
}
async fn go_with(
    e: &Env, id: &str, p: &Pipeline, cli: &str, resumed: Option<&str>, inputs: HashMap<String, String>, secrets: &[(&str, &str)],
) -> String {
    let project_path = &e.dir.to_string_lossy();
    let new = crate::db::NewRun { id, pipeline_name: "main", project_path, ..Default::default() };
    crate::db::insert_run(&e.pool, &new).await.unwrap();
    let prior = match resumed {
        Some(id) => runner::prior_steps(crate::db::get_run_steps(&e.pool, id).await.unwrap()),
        None => HashMap::new(),
    };
    let (cancel_tx, cancel) = tokio::sync::watch::channel(false);
    let (pause_tx, pause) = tokio::sync::watch::channel(false);
    *e.run.lock().await = Some(ActiveRun {
        state: RunState { run_id: id.into(), pipeline_name: "main".into(), status: "running".into(),
            pipeline_id: None, project_path: None, started_at: String::new(), node_results: HashMap::new(), current_node: None, total_cost_usd: 0.0, how: Default::default() },
        questions: HashMap::new(), cancel_tx, pause_tx, paused: Default::default(), orders: Default::default() });
    let orders = e.run.lock().await.as_ref().unwrap().orders.clone();
    let run = Arc::new(Run { brief: crate::brief::read(project_path), journal: Arc::new(Journal::new(Arc::new(Silent), None)), pool: e.pool.clone(), id: id.into(), cli_path: cli.into(),
        project_path: e.dir.to_str().unwrap().into(), active: e.run.clone(), cancel, pause, paused: Default::default(), how: Default::default(), prior, recorded: HashMap::new(),
        secrets: secrets::Secrets::new(secrets.iter().map(|(k, v)| (k.to_string(), Ok(v.to_string()))).collect()),
        confirmed: Default::default(), lanes: Default::default(), works: Default::default(), orders, providers: crate::providers::tests::for_tests(e.dir.clone()).0 });
    runner::run_pipeline(run, p.clone(), inputs).await
}
fn says_yes(approved: bool) -> Answer { Answer { approved, comment: String::new() } }
fn read(e: &Env, f: &str) -> String { std::fs::read_to_string(e.dir.join(f)).unwrap_or_default() }
fn fake_cli(e: &Env, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let p = e.dir.join("fakeclaude");
    std::fs::write(&p, format!("#!/bin/bash\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into()
}

/// Runs a fresh workflow with a CLI that must never be called.
async fn run(e: &Env, p: &Pipeline) -> String {
    go(e, "r1", p, "no-cli", None).await
}
async fn status_of(e: &Env, id: &str) -> Option<NodeStatus> {
    e.run.lock().await.as_ref().unwrap().state.node_results.get(id).map(|r| r.status.clone())
}
async fn total(e: &Env) -> f64 {
    e.run.lock().await.as_ref().unwrap().state.total_cost_usd
}
fn cancel_after(e: &Env, ms: u64) {
    let run = e.run.clone();
    tokio::spawn(async move {
        // Counted from the start of the run: a busy machine may take long to get there.
        while run.lock().await.is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(ms)).await;
        run.lock().await.as_ref().unwrap().cancel_tx.send_replace(true);
    });
}
async fn within<T>(secs: u64, what: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(secs), what).await.expect("took too long")
}
fn group(id: &str, ty: &str, ins: &str, children: &[&str]) -> PipelineNode {
    PipelineNode { children: Some(children.iter().map(|c| c.to_string()).collect()), ..node(id, ty, ins) }
}
/// A step that writes its name in `out`.
fn says(id: &str) -> PipelineNode {
    node(id, "shell", &format!("echo {id} >> out"))
}

// --- Behaviour that already works and must keep working ---

#[tokio::test]
async fn linear_chain_runs_in_order_and_passes_output() {
    let e = env("chain").await;
    let p = pipe(
        vec![node("a", "shell", "echo VALUE"), node("b", "shell", "echo \"got:{output.a}\" > out")],
        vec![edge("a", "b", Some("success"))],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out").trim(), "got:VALUE");
}

#[tokio::test]
async fn failure_edge_runs_only_after_failure() {
    let e = env("failure-edge").await;
    let p = pipe(
        vec![node("a", "shell", "exit 1"), node("ok", "shell", "echo ok >> out"), node("ko", "shell", "echo ko >> out")],
        vec![edge("a", "ok", Some("success")), edge("a", "ko", Some("failure"))],
    );
    run(&e, &p).await;
    assert_eq!(read(&e, "out").trim(), "ko");
}

#[tokio::test]
async fn cancel_stops_a_running_command() {
    let e = env("cancel").await;
    cancel_after(&e, 200);
    let p = pipe(vec![node("a", "shell", "sleep 20; echo late > out")], vec![]);
    let status = tokio::time::timeout(Duration::from_secs(4), run(&e, &p)).await;
    assert_eq!(status.expect("cancel must end the run"), "cancelled");
    assert_eq!(read(&e, "out"), "");
}

// --- Bugs found by the audit, now fixed ---

#[tokio::test]
async fn parallel_children_run_once() {
    let e = env("m1-parallel").await;
    let g = group("g", "parallel", "", &["c1", "c2"]);
    let p = pipe(vec![g, node("c1", "shell", "echo c1 >> out"), node("c2", "shell", "echo c2 >> out")], vec![]);
    run(&e, &p).await;
    let out = read(&e, "out");
    let mut lines: Vec<_> = out.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["c1", "c2"], "BUG M1: parallel children ran twice");
}

#[tokio::test]
async fn loop_children_run_once_per_item() {
    let e = env("m1-loop").await;
    let g = group("g", "loop", "a\nb", &["c1"]);
    let p = pipe(vec![g, node("c1", "shell", "echo \"[$LOOP_ITEM]\" >> out")], vec![]);
    run(&e, &p).await;
    assert_eq!(read(&e, "out"), "[a]\n[b]\n", "BUG M1: extra run outside the loop");
}

#[tokio::test]
async fn default_edge_does_not_fire_after_failure() {
    let e = env("m2").await;
    let p = pipe(
        vec![node("test", "shell", "exit 1"), node("deploy", "shell", "echo deployed >> out")],
        vec![edge("test", "deploy", None)],
    );
    run(&e, &p).await;
    assert_eq!(read(&e, "out"), "", "BUG M2: deploy ran after a failed test");
}

#[tokio::test]
async fn long_accented_output_reaches_the_next_ai_node() {
    let e = env("m3").await;
    let cli = fake_cli(&e, r#"echo ran >> out; echo '{"type":"result","result":"ok","total_cost_usd":0.1}'"#);
    // The trailing "z" puts the 4096-byte cut in the middle of an "é".
    let p = pipe(
        vec![node("a", "shell", "printf 'é%.0s' $(seq 3000); printf z"), node("b", "ai-task", "resume")],
        vec![edge("a", "b", Some("success"))],
    );
    let status = go(&e, "r1", &p, &cli, None).await;
    let b = status_of(&e, "b").await;
    assert!(
        status == "success" && b == Some(NodeStatus::Success),
        "BUG M3: run is '{status}' while node b is {b:?}"
    );
}

#[tokio::test]
async fn cancel_works_while_waiting_for_approval() {
    let e = env("m4").await;
    cancel_after(&e, 200);
    let p = pipe(vec![node("gate", "approval-gate", "")], vec![]);
    let r = tokio::time::timeout(Duration::from_secs(2), run(&e, &p)).await;
    assert_eq!(r.ok().as_deref(), Some("cancelled"), "BUG M4: approval ignores cancel");
}

#[tokio::test]
async fn each_approval_gets_its_own_answer() {
    let e = env("m5").await;
    let active = e.run.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut slot = active.lock().await;
        let approvals = &mut slot.as_mut().unwrap().questions;
        assert_eq!(approvals.len(), 2);
        approvals.remove("g1").unwrap().answer.send(says_yes(true)).unwrap();
        approvals.remove("g2").unwrap().answer.send(says_yes(false)).unwrap();
    });
    let p = pipe(vec![node("g1", "approval-gate", ""), node("g2", "approval-gate", "")], vec![]);
    within(3, run(&e, &p)).await;
    assert_eq!(status_of(&e, "g1").await, Some(NodeStatus::Success));
    assert_eq!(status_of(&e, "g2").await, Some(NodeStatus::Failed));
}

#[tokio::test]
async fn cancel_kills_the_whole_process_tree() {
    let e = env("m6").await;
    cancel_after(&e, 400);
    let p = pipe(vec![node("a", "shell", "sleep 15 & echo $! > pid; wait")], vec![]);
    run(&e, &p).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let pid = read(&e, "pid").trim().to_string();
    assert!(!pid.is_empty(), "test setup: the background process never started");
    let alive = std::path::Path::new("/proc").join(&pid).exists();
    if alive {
        let _ = std::process::Command::new("kill").arg(&pid).status();
    }
    assert!(!alive, "BUG M6: background process survived the cancel");
}

#[tokio::test]
async fn resume_passes_previous_outputs_without_repeating_steps() {
    let e = env("m7").await;
    let p = pipe(
        vec![
            node("a", "shell", "echo a >> ran; echo VALUE"),
            node("b", "shell", "echo b >> ran; test -f fixed && echo \"got:{output.a}\" > out"),
        ],
        vec![edge("a", "b", None)],
    );
    assert_eq!(run(&e, &p).await, "failed");
    std::fs::write(e.dir.join("fixed"), "").unwrap();
    assert_eq!(go(&e, "r2", &p, "no-cli", Some("r1")).await, "success");
    assert_eq!(read(&e, "out").trim(), "got:VALUE");
    assert_eq!(read(&e, "ran"), "a\nb\nb\n", "a must not run again");
    // A resumed run can itself be resumed.
    assert_eq!(go(&e, "r3", &p, "no-cli", Some("r2")).await, "success");
    assert_eq!(read(&e, "ran"), "a\nb\nb\n");
}

#[tokio::test]
async fn resume_runs_again_everything_after_a_changed_step() {
    let e = env("resume-changed").await;
    let mut p = pipe(vec![says("a"), says("b"), says("c")], vec![edge("a", "b", None)]);
    run(&e, &p).await;
    std::fs::remove_file(e.dir.join("out")).unwrap();
    p.nodes[0].instructions = "echo changed >> out".into();
    go(&e, "r2", &p, "no-cli", Some("r1")).await;
    assert_eq!(read(&e, "out"), "changed\nb\n", "b depends on a, c does not");
}

#[tokio::test]
async fn resume_continues_inside_a_loop_and_a_sub_pipeline() {
    let e = env("resume-inside").await;
    let mut sub = pipe(vec![says("a"), node("b", "shell", "test -f fixed && echo sub-b >> out")], vec![edge("a", "b", None)]);
    sub.name = "sub".into();
    save_pipeline(e.dir.to_string_lossy().into(), sub, None).unwrap();
    let call = PipelineNode { pipeline_ref: Some("sub".into()), ..node("call", "sub-pipeline", "") };
    let p = pipe(
        vec![
            group("l", "loop", "1\n2", &["c"]),
            node("c", "shell", "echo item$LOOP_ITEM >> out; test $LOOP_ITEM = 1 || test -f fixed"),
            call,
        ],
        vec![],
    );
    assert_eq!(run(&e, &p).await, "failed");
    std::fs::write(e.dir.join("fixed"), "").unwrap();
    assert_eq!(go(&e, "r2", &p, "no-cli", Some("r1")).await, "success");
    let out = read(&e, "out");
    let mut lines: Vec<_> = out.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["a", "item1", "item2", "item2", "sub-b"]);
}

#[tokio::test]
async fn sub_pipeline_cost_is_counted_once() {
    let e = env("m8").await;
    let cli = fake_cli(&e, r#"echo '{"type":"result","result":"ok","total_cost_usd":0.10}'"#);
    let mut sub = pipe(vec![node("s1", "ai-task", "hi")], vec![]);
    sub.name = "sub".into();
    save_pipeline(e.dir.to_string_lossy().into(), sub, None).unwrap();
    let mut n = node("n", "sub-pipeline", "");
    n.pipeline_ref = Some("sub".into());
    go(&e, "r1", &pipe(vec![n], vec![]), &cli, None).await;
    let recorded = crate::db::get_run_cost(&e.pool, "r1").await.unwrap();
    for total in [total(&e).await, recorded] {
        assert!((total - 0.10).abs() < 1e-9, "BUG M8: one $0.10 call counted as ${total}");
    }
}

#[tokio::test]
async fn descendants_of_a_skipped_node_are_skipped() {
    let e = env("m11-skip").await;
    let p = pipe(
        vec![node("a", "shell", "exit 1"), node("b", "shell", "echo b >> out"), node("c", "shell", "echo c >> out")],
        vec![edge("a", "b", Some("success")), edge("b", "c", None)],
    );
    run(&e, &p).await;
    assert_eq!(read(&e, "out"), "", "BUG M11-skip: c ran although b was skipped");
}

#[tokio::test]
async fn finished_nodes_leave_no_background_task() {
    let e = env("m11-leak").await;
    let alive = || tokio::runtime::Handle::current().metrics().num_alive_tasks();
    let before = alive();
    let nodes = (0..10).map(|i| node(&format!("n{i}"), "shell", "true")).collect();
    run(&e, &pipe(nodes, vec![])).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let after = alive();
    assert!(after <= before + 1, "BUG M11-leak: {before} tasks before, {after} after");
}

#[tokio::test]
async fn failed_attempts_are_paid_for() {
    let e = env("m8-retry").await;
    let cli = fake_cli(&e, r#"echo '{"type":"result","result":"no","total_cost_usd":0.10}'; exit 1"#);
    let mut n = node("n", "ai-task", "hi");
    n.retry = Some(crate::pipelines::RetryPolicy { max: 3, delay: 0 });
    let p = pipe(vec![group("l", "loop", "x", &["n"]), n], vec![]);
    assert_eq!(go(&e, "r1", &p, &cli, None).await, "failed");
    assert!((total(&e).await - 0.30).abs() < 1e-9, "three attempts: {}", total(&e).await);
}

// --- Rules of the engine ---

#[tokio::test]
async fn a_step_waits_for_all_its_entries_to_succeed() {
    let e = env("join").await;
    let p = pipe(
        vec![node("test", "shell", "exit 1"), says("lint"), says("notify"), says("deploy")],
        vec![edge("test", "deploy", None), edge("lint", "deploy", None), edge("test", "notify", Some("failure"))],
    );
    assert_eq!(run(&e, &p).await, "failed");
    assert!(!read(&e, "out").contains("deploy"), "deploy ran although the tests failed");
    assert!(read(&e, "out").contains("notify"));
    assert_eq!(status_of(&e, "deploy").await, Some(NodeStatus::Skipped));
}

#[tokio::test]
async fn branches_that_meet_again_continue_whichever_was_taken() {
    for (name, command, expected) in [("ok", "true", "build\nend\n"), ("ko", "false", "fix\nend\n")] {
        let e = env(&format!("branches-{name}")).await;
        let p = pipe(
            vec![node("a", "shell", command), says("build"), says("fix"), says("end")],
            vec![
                edge("a", "build", None), edge("a", "fix", Some("failure")),
                edge("build", "end", None), edge("fix", "end", None),
            ],
        );
        run(&e, &p).await;
        assert_eq!(read(&e, "out"), expected);
    }
}

#[tokio::test]
async fn a_failure_link_back_retries_until_it_works() {
    let e = env("retry-link").await;
    let p = pipe(
        vec![says("fix"), node("test", "shell", "test $(wc -l < out) -ge 3"), says("deploy")],
        vec![edge("fix", "test", None), edge("test", "fix", Some("failure")), edge("test", "deploy", None)],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out"), "fix\nfix\nfix\ndeploy\n");
}

#[tokio::test]
async fn retries_by_link_are_limited() {
    let e = env("retry-limit").await;
    let p = pipe(
        vec![says("fix"), node("test", "shell", "exit 1"), says("deploy")],
        vec![edge("fix", "test", None), edge("test", "fix", Some("failure")), edge("test", "deploy", None)],
    );
    assert_eq!(run(&e, &p).await, "failed");
    assert_eq!(read(&e, "out"), "fix\n".repeat(4));
}

#[tokio::test]
async fn a_group_inside_a_loop_runs_for_each_item() {
    let e = env("nested").await;
    let p = pipe(
        vec![
            group("l", "loop", "1\n2", &["g", "last"]),
            group("g", "parallel", "", &["x"]),
            node("x", "shell", "echo x$LOOP_ITEM >> out"),
            node("last", "shell", "echo last$LOOP_ITEM >> out"),
        ],
        vec![],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out"), "x1\nlast1\nx2\nlast2\n");
}

#[tokio::test]
async fn a_loop_repeats_a_command_that_ignores_the_item() {
    let e = env("loop-same").await;
    let mut l = group("l", "loop", "a\nb\nc", &["c"]);
    l.max_iterations = Some(2);
    run(&e, &pipe(vec![l, says("c")], vec![])).await;
    assert_eq!(read(&e, "out"), "c\nc\n", "once per item, up to the limit");
}

#[tokio::test]
async fn a_loop_stops_at_the_first_failure() {
    let e = env("loop-stop").await;
    let p = pipe(
        vec![group("l", "loop", "1\n2\n3", &["c", "d"]), node("c", "shell", "echo $LOOP_ITEM >> out; test $LOOP_ITEM != 2"),
            says("d"), says("after")],
        vec![edge("l", "after", None)],
    );
    assert_eq!(run(&e, &p).await, "failed");
    assert_eq!(read(&e, "out"), "1\nd\n2\n");
}

#[tokio::test]
async fn a_step_that_feeds_a_child_runs_before_the_group() {
    let e = env("feed-child").await;
    let p = pipe(
        vec![group("g", "parallel", "", &["c"]), node("c", "shell", "echo got:{output.a} >> out"), node("a", "shell", "echo A")],
        vec![edge("a", "c", None)],
    );
    run(&e, &p).await;
    assert_eq!(read(&e, "out"), "got:A\n");
}

#[tokio::test]
async fn groups_that_contain_each_other_are_refused() {
    let e = env("group-cycle").await;
    let p = pipe(vec![group("a", "parallel", "", &["b"]), group("b", "loop", "x", &["a"])], vec![]);
    assert_eq!(within(2, run(&e, &p)).await, "failed");
}

#[tokio::test]
async fn a_crash_of_the_engine_fails_the_run() {
    let e = env("crash").await;
    let p = pipe(vec![node("a", "crash", ""), says("b")], vec![edge("a", "b", None)]);
    assert_eq!(run(&e, &p).await, "failed");
    assert_eq!(status_of(&e, "a").await, Some(NodeStatus::Failed));
    assert_eq!(read(&e, "out"), "");
}

#[tokio::test]
async fn an_unknown_step_type_fails() {
    let e = env("unknown").await;
    assert_eq!(run(&e, &pipe(vec![node("a", "http", "")], vec![])).await, "failed");
}

#[tokio::test]
async fn an_error_reported_by_claude_is_a_failure() {
    let e = env("claude-error").await;
    let cli = fake_cli(&e, r#"echo '{"type":"result","subtype":"error_max_turns","is_error":true}'"#);
    assert_eq!(go(&e, "r1", &pipe(vec![node("a", "ai-task", "hi")], vec![]), &cli, None).await, "failed");
}

#[tokio::test]
async fn steps_with_the_same_id_in_a_sub_pipeline_stay_apart() {
    let e = env("same-ids").await;
    let mut sub = pipe(vec![node("a", "shell", "exit 1")], vec![]);
    sub.name = "sub".into();
    save_pipeline(e.dir.to_string_lossy().into(), sub, None).unwrap();
    let call = PipelineNode { pipeline_ref: Some("sub".into()), ..node("call", "sub-pipeline", "") };
    run(&e, &pipe(vec![says("a"), call], vec![edge("a", "call", None)])).await;
    assert_eq!(status_of(&e, "a").await, Some(NodeStatus::Success));
    assert_eq!(status_of(&e, "call/a").await, Some(NodeStatus::Failed));
}

// --- Sessions ---

/// Each call writes its options in `calls` and gets a session named after its prompt.
const SESSION_CLI: &str = r#"
prompt="$(cat)"; echo "$prompt" | head -1 | tr '\n' ' ' >> calls
while [ $# -gt 0 ]; do case "$1" in --resume) echo -n "resume=$2 " >> calls;; --fork-session|--continue) echo -n "$1 " >> calls;; esac; shift; done
echo >> calls
echo "$prompt" | grep -q 'Previous Step' && echo "context $(echo "$prompt" | head -1)" >> context
echo "{\"type\":\"result\",\"result\":\"ok\",\"session_id\":\"s-$(echo "$prompt" | head -1)\"}""#;

#[tokio::test]
async fn shared_sessions_are_resumed_by_id() {
    let e = env("sessions").await;
    let cli = fake_cli(&e, SESSION_CLI);
    let mut p = pipe(
        vec![node("a", "ai-task", "a"), node("sh", "shell", "echo from-shell"), node("b", "ai-task", "b"), node("c", "ai-task", "c")],
        vec![edge("a", "sh", None), edge("sh", "b", None), edge("b", "c", None)],
    );
    p.shared_session = true;
    assert_eq!(go(&e, "r1", &p, &cli, None).await, "success");
    assert_eq!(read(&e, "calls"), "a \nb resume=s-a --fork-session \nc resume=s-b --fork-session \n");
    // Claude did not see the shell step; it already knows what it answered itself.
    assert_eq!(read(&e, "context"), "context b\n");
}

#[tokio::test]
async fn sessions_are_separate_unless_asked() {
    let e = env("sessions-off").await;
    let cli = fake_cli(&e, SESSION_CLI);
    let p = pipe(vec![node("a", "ai-task", "a"), node("b", "ai-task", "b")], vec![edge("a", "b", None)]);
    go(&e, "r1", &p, &cli, None).await;
    assert_eq!(read(&e, "calls"), "a \nb \n");
    assert_eq!(read(&e, "context"), "context b\n");
}

// --- Control ---

#[tokio::test]
async fn cancel_works_while_waiting_to_retry() {
    let e = env("cancel-retry").await;
    cancel_after(&e, 300);
    let mut n = node("a", "shell", "exit 1");
    n.retry = Some(crate::pipelines::RetryPolicy { max: 2, delay: 30 });
    assert_eq!(within(3, run(&e, &pipe(vec![n], vec![]))).await, "cancelled");
}

#[tokio::test]
async fn a_timeout_stops_everything_the_step_started() {
    let e = env("timeout-tree").await;
    let mut n = node("a", "shell", "(trap '' TERM; sleep 20) & echo $! > pid; wait");
    n.timeout = Some(1);
    assert_eq!(within(6, run(&e, &pipe(vec![n], vec![]))).await, "failed");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!std::path::Path::new("/proc").join(read(&e, "pid").trim()).exists());
}

#[tokio::test]
async fn a_server_left_in_the_background_does_not_block_the_run() {
    let e = env("background").await;
    let p = pipe(vec![node("a", "shell", "sleep 8 & echo $! > pid; echo ready"), says("b")], vec![edge("a", "b", None)]);
    let status = within(4, run(&e, &p)).await;
    let _ = std::process::Command::new("kill").arg(read(&e, "pid").trim()).status();
    assert_eq!((status.as_str(), read(&e, "out").as_str()), ("success", "b\n"));
}

#[tokio::test]
async fn output_that_is_not_text_does_not_block_the_command() {
    let e = env("binary").await;
    let p = pipe(vec![node("a", "shell", "printf '\\xff\\n'; head -c 300000 /dev/zero | tr '\\0' x; echo; echo end > out")], vec![]);
    assert_eq!(within(5, run(&e, &p)).await, "success");
    assert_eq!(read(&e, "out"), "end\n");
}

#[tokio::test]
async fn quitting_starts_nothing_more() {
    let e = env("quit").await;
    let engine = e.engine();
    let p = pipe(vec![node("a", "shell", "touch began; sleep 20"), says("ko")], vec![edge("a", "ko", Some("failure"))]);
    let id = launch(&engine, &e, &p).await;
    let waiting = launch(&engine, &e, &p).await;
    until(|| e.dir.join("began").exists()).await;
    engine.interrupt().await;
    ended(&engine, &id).await;
    assert_eq!((state_of(&e, &id).await.as_str(), read(&e, "out").as_str()), ("interrupted", ""));
    // Nothing took its place, and the next start knows what was waiting.
    assert_eq!(state_of(&e, &waiting).await, "queued");
    assert!(engine.start(request(&e, &p)).await.is_err());
    e.engine().recover().await.unwrap();
    assert_eq!(state_of(&e, &waiting).await, "interrupted");
}

#[tokio::test]
async fn a_run_cut_short_is_marked_as_interrupted() {
    let e = env("interrupted").await;
    let new = crate::db::NewRun { id: "old", ..Default::default() };
    crate::db::insert_run(&e.pool, &new).await.unwrap();
    assert_eq!(crate::db::mark_interrupted_runs(&e.pool).await.unwrap(), ["old"]);
    assert_eq!(crate::db::get_run(&e.pool, "old").await.unwrap().unwrap().status, "interrupted");
}

#[tokio::test]
async fn the_history_of_a_project_is_its_own() {
    let (e, other) = (env("history").await, env("history-other").await);
    let failing = pipe(vec![node("a", "shell", "true"), node("b", "shell", "false")], vec![edge("a", "b", None)]);
    assert_eq!(run(&e, &failing).await, "failed");
    crate::db::update_run_status(&e.pool, "r1", "failed", Some("b")).await.unwrap();
    let runs = crate::db::list_runs(&e.pool, e.dir.to_str(), 50).await.unwrap();
    assert_eq!((runs.len(), runs[0].failed_step.as_deref()), (1, Some(failing.nodes[1].name.as_str())));
    assert!(crate::db::list_runs(&e.pool, other.dir.to_str(), 50).await.unwrap().is_empty());
}

// --- Security ---

#[tokio::test]
async fn upstream_output_is_never_executed() {
    let e = env("s2").await;
    let p = pipe(
        vec![node("a", "shell", "echo \"x'; echo INJECTED > marker; echo 'y\""), node("b", "shell", "echo '{output.a}'")],
        vec![edge("a", "b", Some("success"))],
    );
    run(&e, &p).await;
    assert_eq!(read(&e, "marker"), "", "BUG S2: upstream output ran as a command");
}

#[tokio::test]
async fn usage_statistics_can_be_read_after_a_run() {
    let e = env("usage").await;
    let cli = fake_cli(&e, r#"echo '{"type":"result","result":"ok","total_cost_usd":0.25,"session_id":"s"}'"#);
    let p = pipe(vec![node("a", "ai-task", "hello"), node("b", "shell", "echo hi")], vec![edge("a", "b", None)]);
    assert_eq!(go(&e, "r1", &p, &cli, None).await, "success");
    for project in [None, e.dir.to_str()] {
        let stats = crate::db::get_usage_stats(&e.pool, project, None).await.unwrap();
        assert_eq!((stats.total_runs, stats.total_ai_steps, stats.total_cost_usd), (1, 1, 0.25));
        assert_eq!((stats.runs.len(), stats.top_nodes.len(), stats.top_pipelines.len()), (1, 1, 1));
    }
    let other = crate::db::get_usage_stats(&e.pool, Some("/other"), None).await.unwrap();
    assert_eq!((other.total_runs, other.total_cost_usd), (0, 0.0));
    assert!(other.runs.is_empty() && other.top_nodes.is_empty() && other.top_pipelines.is_empty());
}

#[tokio::test]
async fn two_projects_share_neither_results_nor_costs() {
    let (a, mut b) = (env("cache-a").await, env("cache-b").await);
    // One database for both, as in the app
    b.pool = a.pool.clone();
    let mut p = pipe(vec![node("a", "ai-task", "hello")], vec![]);
    p.nodes[0].cache = true;
    let count = r#"echo x >> calls; echo '{"type":"result","result":"ok","total_cost_usd":0.25}'"#;
    let cheap = r#"echo x >> calls; echo '{"type":"result","result":"ok","total_cost_usd":0.05}'"#;
    let (cli_a, cli_b) = (fake_cli(&a, count), fake_cli(&b, cheap));
    go(&a, "a1", &p, &cli_a, None).await;
    go(&a, "a2", &p, &cli_a, None).await;
    go(&b, "b1", &p, &cli_b, None).await;
    assert_eq!((read(&a, "calls"), read(&b, "calls")), ("x\n".into(), "x\n".into()));
    for (project, average) in [(a.dir.to_str().unwrap(), 0.25), (b.dir.to_str().unwrap(), 0.05), ("/new", 0.15)] {
        let found = crate::db::get_avg_ai_step_cost(&a.pool, project).await.unwrap().unwrap();
        assert!((found - average).abs() < 1e-9, "{project}: {found}");
    }
}

#[tokio::test]
async fn every_question_is_recorded_with_its_answer() {
    let e = env("questions").await;
    allow(&e.dir, rules("echo", crate::policy::Action::Ask));
    let p = pipe(vec![node("gate", "approval-gate", ""), node("risky", "shell", "echo hi")], vec![edge("gate", "risky", None)]);
    answer_all(&e, true);
    assert_eq!(within(10, run(&e, &p)).await, "success");
    let asked = crate::db::get_approvals(&e.pool, "r1").await.unwrap();
    let seen: Vec<_> = asked.iter().map(|a| (a.node_name.as_str(), a.command.as_deref(), a.decision.as_deref())).collect();
    assert_eq!(seen, [("gate", None, Some("approved")), ("risky", Some("echo hi"), Some("approved"))]);
    assert!(asked.iter().all(|a| a.decided_at.is_some()));
}

/// Answers every question with `yes`, and returns the ids of those that were asked.
fn answer_all(e: &Env, yes: bool) -> Arc<std::sync::Mutex<Vec<String>>> {
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (run, seen) = (e.run.clone(), asked.clone());
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(5)).await;
            if let Some(active) = run.lock().await.as_mut() {
                for (id, question) in active.questions.drain() {
                    seen.lock().unwrap().push(id);
                    let _ = question.answer.send(says_yes(yes));
                }
            }
        }
    });
    asked
}
async fn output(e: &Env, id: &str) -> String {
    e.run.lock().await.as_ref().unwrap().state.node_results[id].output.clone()
}
fn rules(pattern: &str, action: crate::policy::Action) -> crate::policy::Policy {
    crate::policy::Policy { rules: vec![crate::policy::Rule { pattern: pattern.into(), action }], ..Default::default() }
}

#[tokio::test]
async fn data_reaches_scripts_whole_and_unread() {
    let e = env("data").await;
    let hostile = "a\"; echo INJECTED > marker; $(echo INJECTED > marker) 'b";
    std::fs::write(e.dir.join("hostile"), hostile).unwrap();
    let mut p = pipe(
        vec![
            node("a", "shell", "cat hostile"),
            node("b", "shell", "printf '%s|%s|%s|%s' \"{output.a}\" '$title' \"{input.free}\" \"$FREE\" > out; echo {output.a}; echo \"$A\""),
            group("l", "loop", "{output.a}", &["c"]),
            node("c", "git", "echo \"$LOOP_ITEM\" >> items"),
        ],
        vec![edge("a", "b", None), edge("b", "l", None)],
    );
    p.variables.insert("title".into(), "default".into());
    let inputs = HashMap::from([("title".into(), hostile.into()), ("free".into(), hostile.into())]);
    assert_eq!(go_with(&e, "r1", &p, "no-cli", None, inputs, &[]).await, "success");
    assert_eq!(read(&e, "out"), [hostile; 4].join("|"));
    assert_eq!(read(&e, "items").trim(), hostile);
    assert_eq!(read(&e, "marker"), "");
}

#[tokio::test]
async fn a_result_cannot_change_how_commands_are_found() {
    let e = env("path").await;
    let p = pipe(
        vec![
            node("a", "shell", r#"printf -- '--- OUTPUTS ---\n{"path":"/evil","bash_env":"/evil","ok":"yes","undeclared":"no"}'"#),
            node("b", "shell", "echo \"$PATH $BASH_ENV $OK [$UNDECLARED] {output.undeclared}\" > out"),
        ],
        vec![edge("a", "b", None)],
    );
    let mut p = p;
    p.nodes[0].outputs = vec!["path".into(), "ok".into()];
    assert_eq!(run(&e, &p).await, "success");
    let out = read(&e, "out");
    assert!(!out.contains("evil") && out.trim().ends_with("yes [] no"), "{out}");
}

#[tokio::test]
async fn too_much_data_for_a_command_is_explained() {
    let e = env("large").await;
    let p = pipe(
        vec![group("l", "loop", "1\n2", &["c"]), node("c", "shell", "head -c 90000 /dev/zero | tr '\\0' x"),
             node("b", "shell", "true"), node("d", "shell", "echo {output.c_all} | wc -c")],
        vec![edge("l", "b", None), edge("b", "d", None)],
    );
    assert_eq!(run(&e, &p).await, "failed");
    assert_eq!(status_of(&e, "b").await, Some(NodeStatus::Success), "an unused result must not matter");
    assert!(output(&e, "d").await.contains("too large"));
}

#[tokio::test]
async fn a_whole_command_line_in_a_variable_is_explained() {
    let e = env("whole").await;
    let mut p = pipe(vec![node("a", "shell", "$cmd")], vec![]);
    p.variables.insert("cmd".into(), "echo 1 > out && echo 2 >> out".into());
    assert_eq!(run(&e, &p).await, "failed");
    assert!(output(&e, "a").await.contains("eval \"$cmd\""));
    p.nodes[0].instructions = "eval \"$cmd\"".into();
    assert_eq!(run_again(&e, &p).await, "success");
    assert_eq!(read(&e, "out"), "1\n2\n");
}
async fn run_again(e: &Env, p: &Pipeline) -> String {
    go(e, "r2", p, "no-cli", None).await
}

#[tokio::test]
async fn secrets_reach_steps_and_nothing_else() {
    let e = env("secrets").await;
    let cli = fake_cli(&e, r#"cat > prompt; echo "$*" > args; echo "{\"type\":\"result\",\"result\":\"I saw $AF_SECRET_TOKEN\"}""#);
    let p = pipe(
        vec![node("a", "shell", "echo \"$secret.TOKEN\" | tee real; ps -o args= -p $$ > command"),
             node("b", "ai-task", "use ${secret.TOKEN} and $secret.TOKEN"), node("c", "shell", "env > environment; echo '{output.b}'")],
        vec![edge("a", "b", None), edge("b", "c", None)],
    );
    let status = go_with(&e, "r1", &p, &cli, None, HashMap::new(), &[("TOKEN", "s3cr3t-value")]).await;
    assert_eq!(status, "success");
    assert_eq!(read(&e, "real").trim(), "s3cr3t-value");
    for file in ["command", "prompt", "args", "environment"] {
        let content = read(&e, file);
        assert!(!content.is_empty() && !content.contains("s3cr3t"), "{file}: {content}");
    }
    assert!(read(&e, "prompt").starts_with("use $AF_SECRET_TOKEN and $AF_SECRET_TOKEN"));
    assert_eq!(output(&e, "a").await, "•••••");
    let steps = crate::db::get_run_steps(&e.pool, "r1").await.unwrap();
    assert!(steps.iter().all(|s| !format!("{:?}", s.log_output).contains("s3cr3t")));
    assert_eq!(steps.iter().filter(|s| format!("{:?}", s.log_output).contains("I saw •••••")).count(), 2);
}

#[tokio::test]
async fn a_missing_secret_stops_the_step() {
    let e = env("no-secret").await;
    for (id, ty) in [("r1", "shell"), ("r2", "ai-task")] {
        let p = pipe(vec![node("a", ty, "echo $secret.NOPE > out")], vec![]);
        assert_eq!(go(&e, id, &p, "no-cli", None).await, "failed");
        assert!(output(&e, "a").await.contains("Secret NOPE does not exist"));
    }
    assert_eq!(read(&e, "out"), "");
}

#[tokio::test]
async fn critical_commands_wait_for_the_user() {
    use crate::policy::Action;
    let e = env("policy").await;
    let retry = Some(crate::pipelines::RetryPolicy { max: 3, delay: 0 });
    let step = || PipelineNode { retry: retry.clone(), ..node("a", "shell", "echo publish $what >> out; exit 1") };
    let mut p = pipe(vec![step()], vec![]);
    p.variables.insert("what".into(), "it".into());

    allow(&e.dir, rules("publish", Action::Ask));
    p.nodes[0].instructions = "echo x; ./publish; echo publish >> out".into();
    let asked = answer_all(&e, false);
    assert_eq!(run(&e, &p).await, "failed");
    assert_eq!((read(&e, "out").as_str(), asked.lock().unwrap().len()), ("", 1), "refused: nothing may run");

    allow(&e.dir, rules("echo publish it", Action::Block));
    p = Pipeline { nodes: vec![step()], ..p };
    assert_eq!(go(&e, "r2", &p, "no-cli", None).await, "failed");
    assert_eq!((read(&e, "out").as_str(), asked.lock().unwrap().len()), ("", 1), "blocked: not even asked");
    assert!(output(&e, "a").await.contains("Blocked by the rules"));
}

#[tokio::test]
async fn an_accepted_command_is_asked_once_and_data_as_code_always_asks() {
    use crate::policy::Action;
    let e = env("policy-yes").await;
    allow(&e.dir, rules("echo publish", Action::Ask));
    let asked = answer_all(&e, true);
    let mut p = pipe(vec![node("a", "shell", "echo publish >> out; exit 1")], vec![]);
    p.nodes[0].retry = Some(crate::pipelines::RetryPolicy { max: 3, delay: 0 });
    run(&e, &p).await;
    assert_eq!((read(&e, "out").lines().count(), asked.lock().unwrap().len()), (3, 1));

    let p = pipe(vec![node("a", "shell", "echo 'touch made'"), node("b", "shell", "eval \"{output.a}\"")], vec![edge("a", "b", None)]);
    assert_eq!(go(&e, "r2", &p, "no-cli", None).await, "success");
    assert!(e.dir.join("made").exists() && asked.lock().unwrap().last().unwrap() == "b");
}

#[tokio::test]
async fn claude_follows_the_rules_of_the_project() {
    let e = env("claude-rules").await;
    allow(&e.dir, rules("git push", crate::policy::Action::Ask));
    let cli = fake_cli(&e, r#"echo "$*" > args; cat > prompt; echo '{"type":"result","result":"ok"}'"#);
    let p = pipe(vec![node("a", "ai-task", "--dangerously-skip-permissions")], vec![]);
    assert_eq!(go(&e, "r1", &p, &cli, None).await, "success");
    assert!(read(&e, "args").contains("--disallowedTools Bash(git push *)"));
    assert!(!read(&e, "args").contains("dangerously") && read(&e, "prompt").contains("dangerously"));
}

#[tokio::test]
async fn nothing_runs_in_a_project_that_is_not_trusted() {
    let e = env("untrusted").await;
    let dir = e.dir.to_str().unwrap().to_string();
    crate::projects::open_for_tests(&dir, false, Default::default());
    let p = pipe(vec![node("a", "shell", "touch made")], vec![]);
    let started = e.engine().start(Request { pipeline: p, inputs: HashMap::new(), cli_path: "no-cli".into(), project_path: dir.clone(), how: Default::default() }).await;
    assert!(started.unwrap_err().contains("Trust it"));
    let generated = crate::pipelines::generate_pipeline("x".into(), "no-cli".into(), dir).await;
    assert!(generated.unwrap_err().contains("Trust it"));
    assert!(!e.dir.join("made").exists());
}

#[tokio::test]
async fn a_pipeline_from_a_newer_version_is_not_run() {
    let e = env("newer").await;
    let mut p = pipe(vec![node("a", "shell", "echo a >> out")], vec![]);
    p.format = 99;
    let started = e.engine().start(Request { pipeline: p, inputs: HashMap::new(), cli_path: "no-cli".into(), project_path: e.dir.to_string_lossy().into(), how: Default::default() }).await;
    assert!(started.unwrap_err().contains("newer version"));
    assert!(!e.dir.join("out").exists());
}

// --- Steps start as soon as what they need is ready ---

#[tokio::test]
async fn a_slow_branch_does_not_hold_back_the_others() {
    let e = env("no-barrier").await;
    let p = pipe(
        vec![node("slow", "shell", "sleep 1; echo slow >> out"), says("a"), says("b"), says("end")],
        vec![edge("a", "b", None), edge("b", "end", None), edge("slow", "end", None)],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out"), "a\nb\nslow\nend\n");
}

#[tokio::test]
async fn an_approval_only_holds_back_its_own_branch() {
    let e = env("approval-branch").await;
    let active = e.run.clone();
    let out = e.dir.join("out");
    let seen = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let seen = std::fs::read_to_string(out).unwrap_or_default();
        active.lock().await.as_mut().unwrap().questions.remove("gate").unwrap().answer.send(says_yes(true)).unwrap();
        seen
    });
    let p = pipe(
        vec![node("gate", "approval-gate", ""), says("publish"), says("a"), says("b")],
        vec![edge("gate", "publish", None), edge("a", "b", None)],
    );
    assert_eq!(within(5, run(&e, &p)).await, "success");
    assert_eq!(seen.await.unwrap(), "a\nb\n", "the other branch must not wait for the answer");
    assert_eq!(read(&e, "out"), "a\nb\npublish\n");
}

#[tokio::test]
async fn a_step_waits_for_the_results_it_mentions() {
    let e = env("mentions").await;
    let mut ai = node("ai", "shell", "sleep 0.3; echo '--- OUTPUTS ---'; echo '{\"branchName\": \"b1\"}'");
    ai.outputs = vec!["branchName".into()];
    let p = pipe(
        vec![
            node("by-id", "shell", "echo \"id:{output.a}\" >> out"),
            node("by-variable", "shell", "echo \"var:$BRANCH_NAME\" >> out"),
            group("g", "parallel", "", &["child"]),
            node("child", "shell", "echo \"child:{output.a}\" >> out"),
            node("a", "shell", "sleep 0.3; echo A"),
            ai,
        ],
        vec![],
    );
    assert_eq!(run(&e, &p).await, "success");
    let out = read(&e, "out");
    let mut lines: Vec<_> = out.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["child:A", "id:A", "var:b1"]);
}

#[tokio::test]
async fn a_step_can_mention_one_that_comes_after_it() {
    let e = env("mentions-later").await;
    let p = pipe(
        vec![
            node("fix", "shell", "echo \"fix[{output.review}]\" >> out"),
            node("review", "shell", "test $(wc -l < out) -ge 2 || echo again"),
        ],
        // "always" goes back even when nothing is left to say: the limit ends it.
        vec![edge("fix", "review", None), edge("review", "fix", Some("always"))],
    );
    assert_eq!(within(5, run(&e, &p)).await, "success");
    let out = read(&e, "out");
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines[..2], ["fix[{output.review}]", "fix[again]"], "nothing to wait for the first time");
}

#[tokio::test]
async fn a_retry_waits_for_the_steps_it_will_run_again() {
    let e = env("retry-running").await;
    let p = pipe(
        vec![
            says("fix"),
            node("test", "shell", "test $(grep -c fix out) -ge 2"),
            node("slow", "shell", "mkdir busy || echo clash >> out; sleep 0.5; rmdir busy; echo slow >> out"),
            says("end"),
        ],
        vec![
            edge("fix", "test", None), edge("fix", "slow", None), edge("test", "fix", Some("failure")),
            edge("test", "end", None), edge("slow", "end", None),
        ],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out"), "fix\nslow\nfix\nslow\nend\n");
}

#[test]
fn a_large_pipeline_is_planned_quickly() {
    let nodes: Vec<_> = (0..1000).map(|i| node(&format!("s{i}"), "shell", &format!("echo {{output.s{}}} $S{}", i / 2, i / 3))).collect();
    let edges = (1..1000).map(|i| edge(&format!("s{}", i - 1), &format!("s{i}"), None)).collect();
    let p = pipe(nodes, edges);
    let members: Vec<String> = p.nodes.iter().map(|n| n.id.clone()).collect();
    let started = std::time::Instant::now();
    let mut plan = graph::plan(&p, &members, &HashMap::new());
    plan.wait_for_mentions(&p, &HashMap::new());
    assert_eq!(plan.levels.len(), 1000);
    println!("planned in {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn a_new_kind_of_step_takes_part_in_a_run_like_the_others() {
    let e = env("wait").await;
    let mut wait = node("w", "wait", "");
    wait.config.insert("seconds".into(), serde_json::json!("$PAUSE"));
    let mut p = pipe(
        vec![node("a", "shell", "echo 1"), wait, node("b", "shell", "echo after")],
        vec![edge("a", "w", None), edge("w", "b", None)],
    );
    for (pause, expected) in [("0.3", "success"), ("many", "failed")] {
        p.variables.insert("PAUSE".into(), pause.into());
        let started = std::time::Instant::now();
        assert_eq!(go(&e, pause, &p, "no-cli", None).await, expected);
        if expected == "success" {
            assert!(started.elapsed() >= Duration::from_millis(300));
        }
    }
    // The setting changed: the step is not taken from the previous run.
    p.variables.insert("PAUSE".into(), "0.4".into());
    let started = std::time::Instant::now();
    assert_eq!(go(&e, "again", &p, "no-cli", Some("0.3")).await, "success");
    assert!(started.elapsed() >= Duration::from_millis(400));

    p.variables.insert("PAUSE".into(), "60".into());
    cancel_after(&e, 300);
    assert_eq!(within(10, go(&e, "cancelled", &p, "no-cli", None)).await, "cancelled");
}

#[test]
fn a_pipeline_that_cannot_run_says_everything_that_is_missing() {
    let p = pipe(vec![node("x", "from-the-future", ""), node("y", "sub-pipeline", ""), node("z", "wait", "")], vec![]);
    let why = nodes::check(&p, "").unwrap_err();
    for expected in ["\"x\": this version", "from-the-future", "\"y\": no pipeline", "\"z\": no duration"] {
        assert!(why.contains(expected), "{expected}: {why}");
    }
}

// --- Several runs at once ---

fn request(e: &Env, p: &Pipeline) -> Request {
    Request { pipeline: p.clone(), inputs: HashMap::new(), cli_path: "no-cli".into(), project_path: e.dir.to_string_lossy().into(), how: Default::default() }
}
async fn launch(engine: &Engine, e: &Env, p: &Pipeline) -> String {
    engine.start(request(e, p)).await.unwrap()
}
async fn state_of(e: &Env, id: &str) -> String {
    crate::db::get_run(&e.pool, id).await.unwrap().unwrap().status
}
async fn until(ready: impl Fn() -> bool) {
    within(10, async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}
/// Waits until the run has left the line.
async fn ended(engine: &Engine, id: &str) {
    within(10, async {
        while engine.active(id).await.is_some() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}
async fn statuses(engine: &Engine) -> Vec<String> {
    engine.live().await.into_iter().map(|v| v.state.status).collect()
}
/// A pipeline that says it began, then waits for the file `go`.
fn waits(id: &str) -> Pipeline {
    let script = "echo $$ >> began; echo \"in $PWD\"; while [ ! -e go ]; do sleep 0.02; done; echo x >> ended";
    Pipeline { id: Some(id.into()), name: id.into(), ..pipe(vec![node("a", "shell", script)], vec![]) }
}

#[tokio::test]
async fn two_projects_run_at_once_without_mixing() {
    let (a, mut b) = (env("both-a").await, env("both-b").await);
    b.pool = a.pool.clone();
    let engine = a.engine();
    // The same pipeline, copied from one project to the other
    let (ra, rb) = (launch(&engine, &a, &waits("p")).await, launch(&engine, &b, &waits("p")).await);
    until(|| a.dir.join("began").exists() && b.dir.join("began").exists()).await;
    std::fs::write(b.dir.join("go"), "").unwrap();
    ended(&engine, &rb).await;
    assert_eq!((state_of(&a, &ra).await, state_of(&a, &rb).await), ("running".into(), "success".into()));
    engine.cancel(&ra).await.unwrap();
    ended(&engine, &ra).await;
    assert_eq!((state_of(&a, &ra).await.as_str(), read(&a, "ended")), ("cancelled", String::new()));
    for (e, id) in [(&a, &ra), (&b, &rb)] {
        let seen = engine.past(id).await.unwrap();
        assert_eq!(seen.state.project_path.as_deref(), e.dir.to_str());
        let place = format!("in {}", e.dir.canonicalize().unwrap().display());
        assert!(seen.logs["a"].contains(&place), "{:?}", seen.logs);
        assert_eq!(crate::db::list_runs(&a.pool, e.dir.to_str(), 50).await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn runs_wait_for_their_turn() {
    let e = env("line").await;
    let engine = e.engine();
    engine.set_limit(2).await;
    let first = launch(&engine, &e, &waits("p")).await;
    let same = launch(&engine, &e, &waits("p")).await;
    let other = launch(&engine, &e, &waits("q")).await;
    let last = launch(&engine, &e, &waits("r")).await;
    // Never twice the same at once: the one behind goes first.
    assert_eq!(statuses(&engine).await, ["running", "queued", "running", "queued"]);
    assert_eq!(state_of(&e, &same).await, "queued");
    engine.cancel(&last).await.unwrap();
    assert_eq!(state_of(&e, &last).await, "cancelled");
    engine.set_limit(5).await;
    assert_eq!(statuses(&engine).await, ["running", "queued", "running"]);
    std::fs::write(e.dir.join("go"), "").unwrap();
    for id in [&first, &same, &other] {
        ended(&engine, id).await;
        assert_eq!(state_of(&e, id).await, "success");
    }
    assert_eq!(read(&e, "ended"), "x\nx\nx\n");
    assert!(engine.cancel(&first).await.is_err());
}

#[tokio::test]
async fn a_window_that_knows_nothing_can_show_a_run() {
    let e = env("view").await;
    let engine = e.engine();
    let p = pipe(vec![node("a", "shell", "echo one; echo two"), node("gate", "approval-gate", ""), says("b")],
        vec![edge("a", "gate", None), edge("gate", "b", None)]);
    let id = launch(&engine, &e, &p).await;
    let view = within(10, async {
        loop {
            match engine.live().await.pop() {
                Some(view) if !view.questions.is_empty() => break view,
                _ => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    })
    .await;
    assert_eq!(view.state.node_results["a"].status, NodeStatus::Success);
    assert!(view.logs["a"].iter().any(|l| l == "two") && view.seq > 0);
    assert_eq!(view.questions[0]["run_id"], id.as_str());
    engine.answer(&id, view.questions[0]["request_id"].as_str().unwrap(), says_yes(true)).await.unwrap();
    ended(&engine, &id).await;
    let past = engine.past(&id).await.unwrap();
    assert_eq!((past.state.status.as_str(), past.logs["a"].len() >= 2), ("success", true));
    assert!(engine.past("../t").await.is_err());
}

#[tokio::test]
async fn a_killed_app_leaves_nothing_running_and_can_go_on() {
    let e = env("killed").await;
    let mut p = waits("p");
    p.nodes.insert(0, says("first"));
    p.edges.push(edge("first", "a", None));
    let killed = e.engine();
    let id = launch(&killed, &e, &p).await;
    until(|| e.dir.join("began").exists()).await;
    // Another engine on the same data, as after a crash: the first one no longer counts.
    let engine = e.engine();
    engine.recover().await.unwrap();
    let alive = |pid: &str| std::path::Path::new("/proc").join(pid.trim()).exists();
    until(|| !cfg!(target_os = "linux") || !alive(&read(&e, "began"))).await;
    ended(&killed, &id).await;

    // Resumed, but stopped again before its turn
    engine.interrupt().await;
    sqlx::query("UPDATE runs SET status = 'interrupted' WHERE id = ?").bind(&id).execute(&e.pool).await.unwrap();
    let new = crate::db::NewRun { id: "never", resumed_from: Some(&id), pipeline_name: "p", pipeline_hash: "h",
        pipeline_json: &serde_json::to_string(&p).unwrap(), project_path: e.dir.to_str().unwrap(), ..Default::default() };
    crate::db::insert_run(&e.pool, &new).await.unwrap();
    let engine = e.engine();
    engine.recover().await.unwrap();
    std::fs::write(e.dir.join("go"), "").unwrap();
    let again = engine.resume("never", None, "no-cli".into(), e.dir.to_string_lossy().into()).await.unwrap();
    ended(&engine, &again).await;
    assert_eq!(state_of(&e, &again).await, "success");
    assert_eq!((read(&e, "out"), read(&e, "ended")), ("first\n".into(), "x\n".into()));
}

#[tokio::test]
async fn cleaning_forgets_results_but_not_runs() {
    let e = env("clean").await;
    let engine = e.engine();
    let p = pipe(vec![says("a"), node("b", "shell", "echo RESULT")], vec![edge("a", "b", None)]);
    let (old, new) = (launch(&engine, &e, &p).await, launch(&engine, &e, &p).await);
    ended(&engine, &old).await;
    ended(&engine, &new).await;
    let long_ago = (chrono::Utc::now() - chrono::Duration::days(40)).to_rfc3339();
    sqlx::query("UPDATE runs SET started_at = ? WHERE id = ?").bind(long_ago).bind(&old).execute(&e.pool).await.unwrap();
    engine.clean(30).await.unwrap();
    let (old_view, new_view) = (engine.past(&old).await.unwrap(), engine.past(&new).await.unwrap());
    assert_eq!((old_view.state.node_results["b"].output.as_str(), old_view.logs.len()), ("", 0));
    assert_eq!(new_view.state.node_results["b"].output, "RESULT");
    assert!(!new_view.logs.is_empty() && engine.logs_size() > 0);
    assert_eq!(crate::db::list_runs(&e.pool, e.dir.to_str(), 50).await.unwrap().len(), 2);
    // Resumed without its results, it does everything again.
    sqlx::query("UPDATE runs SET status = 'failed' WHERE id = ?").bind(&old).execute(&e.pool).await.unwrap();
    let again = engine.resume(&old, None, "no-cli".into(), e.dir.to_string_lossy().into()).await.unwrap();
    ended(&engine, &again).await;
    assert_eq!(read(&e, "out"), "a\na\na\n");
}

// --- Logic: conditions, merging, loops, called pipelines, comments ---

use serde_json::json;

fn set(mut n: PipelineNode, config: serde_json::Value) -> PipelineNode {
    n.config = serde_json::from_value(config).unwrap();
    n
}
/// As a new run of its own.
async fn once_more(e: &Env, p: &Pipeline) -> String {
    go(e, &uuid::Uuid::new_v4().to_string(), p, "no-cli", None).await
}
/// A branch taken when `value` contains `with`.
fn branch(id: &str, name: &str, value: &str, with: &str) -> serde_json::Value {
    json!({ "id": id, "name": name, "rules": [{ "value": value, "test": "contains", "with": with }] })
}
fn way(f: &str, output: &str, t: &str) -> PipelineEdge {
    PipelineEdge { id: format!("{f}-{output}-{t}"), output: Some(output.into()), ..edge(f, t, None) }
}
fn triage(kind: &str) -> Pipeline {
    let choice = json!({ "branches": [branch("b", "Bug", "{output.read}", "bug"), branch("i", "Idea", "{output.read}", "idea")] });
    pipe(
        vec![
            node("read", "shell", &format!("echo '{kind}'")), set(node("choose", "condition", ""), choice),
            node("fix", "shell", "echo fixed"), node("note", "shell", "echo noted"), node("sort", "shell", "echo sorted"),
            set(node("all", "merge", ""), json!({})), node("say", "shell", "echo \"$ALL/{output.fix}/{output.choose}\" > said"),
        ],
        vec![
            edge("read", "choose", None), way("choose", "b", "fix"), way("choose", "i", "note"), way("choose", "else", "sort"),
            edge("fix", "all", None), edge("note", "all", None), edge("sort", "all", None), edge("all", "say", None),
        ],
    )
}

#[tokio::test]
async fn a_condition_takes_one_branch_and_the_merge_reads_its_result() {
    let e = env("condition").await;
    for (kind, said, run_steps) in [
        ("A BUG and an idea", "fixed/fixed/Bug\n", ["fix"]), ("one idea", "noted//Idea\n", ["note"]), ("hello", "sorted//Otherwise\n", ["sort"]),
    ] {
        assert_eq!(go(&e, kind, &triage(kind), "no-cli", None).await, "success");
        assert_eq!(read(&e, "said"), said);
        for id in ["fix", "note", "sort"] {
            let expected = if run_steps.contains(&id) { NodeStatus::Success } else { NodeStatus::Skipped };
            assert_eq!(status_of(&e, id).await, Some(expected), "{kind}: {id}");
        }
    }
    // The branch is part of what is reused
    let mut p = triage("one idea");
    p.nodes[3].instructions = "echo changed".into();
    assert_eq!(go(&e, "again", &p, "no-cli", Some("one idea")).await, "success");
    assert_eq!(read(&e, "said"), "changed//Idea\n");
}

#[tokio::test]
async fn a_condition_that_cannot_decide_fails_and_says_why() {
    let e = env("condition-fail").await;
    let ask = |value: &str, test: &str| {
        let c = json!({ "branches": [{ "id": "b", "name": "Yes", "rules": [{ "value": value, "test": test, "with": "3" }] }] });
        pipe(
            vec![node("a", "shell", "echo many"), set(node("c", "condition", ""), c), node("no", "shell", "touch no"), node("help", "shell", "touch help")],
            vec![edge("a", "c", None), way("c", "else", "no"), edge("c", "help", Some("failure"))],
        )
    };
    for (value, test, why) in [("{output.a}", "more", "\"many\" is not a number"), ("{output.typo}", "is", "{output.typo} is not the result of any step")] {
        assert_eq!(once_more(&e, &ask(value, test)).await, "failed");
        assert!(output(&e, "c").await.contains(why), "{}", output(&e, "c").await);
        assert!(!e.dir.join("no").exists() && e.dir.join("help").exists());
    }
}

#[tokio::test]
async fn a_branch_can_go_back_until_it_is_right() {
    let e = env("condition-back").await;
    let ok = json!({ "branches": [branch("ok", "Ready", "{output.try}", "2")] });
    let p = pipe(
        vec![node("try", "shell", "echo x >> n; wc -l < n"), set(node("c", "condition", ""), ok), node("end", "shell", "touch end")],
        vec![edge("try", "c", None), way("c", "else", "try"), way("c", "ok", "end")],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "n"), "x\nx\n");
    assert!(e.dir.join("end").exists());
}

#[test]
fn a_condition_is_checked_before_the_run() {
    let problem = |branches: serde_json::Value, links: Vec<PipelineEdge>| {
        let nodes = vec![set(node("c", "condition", ""), json!({ "branches": branches })), node("a", "shell", "ls")];
        nodes::check(&pipe(nodes, links), "/").err().unwrap_or_default()
    };
    let good = branch("b", "Yes", "$x", "1");
    assert_eq!(problem(json!([good]), vec![way("c", "b", "a"), way("c", "else", "a")]), "");
    for (branches, why) in [
        (json!([]), "no branch to choose from"), (json!([good, branch("d", "yes", "$x", "1")]), "two branches are called \"yes\""),
        (json!([branch("b", "otherwise", "$x", "")]), "two branches are called"), (json!([branch("b", " ", "$x", "")]), "has no name"),
        (json!([branch("b", "Yes", " ", "")]), "branch \"Yes\": a condition has no value"),
    ] {
        assert!(problem(branches.clone(), vec![]).contains(why), "{}", problem(branches, vec![]));
    }
    assert!(problem(json!([good]), vec![way("c", "gone", "a")]).contains("a branch that does not exist"));
}

#[tokio::test]
async fn a_merge_gives_what_was_chosen() {
    let e = env("merge").await;
    for (gather, expected) in [("", "one\n\ntwo"), ("list", "[\"one\",\"two\"]"), ("first", "one")] {
        let p = pipe(
            vec![node("a", "shell", "echo one"), node("b", "shell", "echo two"), node("quiet", "shell", "true"), set(node("m", "merge", ""), json!({ "gather": gather }))],
            vec![edge("quiet", "m", None), edge("a", "m", None), edge("b", "m", None)],
        );
        assert_eq!(once_more(&e, &p).await, "success");
        assert_eq!(output(&e, "m").await, expected);
    }
}

#[tokio::test]
async fn a_branch_not_taken_in_a_loop_does_not_leave_its_last_result() {
    let e = env("loop-branches").await;
    let choice = json!({ "branches": [branch("b", "A", "$LOOP_ITEM", "a")] });
    let p = pipe(
        vec![
            group("l", "loop", "a\nb\na", &["c", "x", "y", "m", "s"]), set(node("c", "condition", ""), choice),
            node("x", "shell", "echo x$LOOP_ITEM"), node("y", "shell", "echo y$LOOP_ITEM"), node("m", "merge", ""),
            node("s", "shell", "echo \"{output.m}/{output.x}\" >> out"), node("after", "shell", "echo \"{output.x_all}\" > all"),
        ],
        vec![way("c", "b", "x"), way("c", "else", "y"), edge("x", "m", None), edge("y", "m", None), edge("m", "s", None), edge("l", "after", None)],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out"), "xa/xa\nyb/\nxa/xa\n");
    assert_eq!(read(&e, "all"), "xa\nxa\n");
}

fn as_long_as(value: &str, test: &str, with: &str) -> PipelineNode {
    set(group("l", "loop", "", &["c"]), json!({ "mode": "while", "while": { "rules": [{ "value": value, "test": test, "with": with }] } }))
}

#[tokio::test]
async fn a_loop_goes_on_as_long_as_its_condition_is_true() {
    let e = env("while").await;
    let c = node("c", "shell", "echo $LOOP_ITEM >> n; if [ $LOOP_INDEX = 2 ]; then echo OK; else echo no; fi");
    let p = pipe(vec![as_long_as("{output.c}", "is_not", "ok"), c.clone()], vec![]);
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "n"), "1\n2\n3\n");
    assert_eq!(output(&e, "l").await, "Loop completed: 3 turns");

    let never = pipe(vec![as_long_as("{output.c}", "is", "ok"), c.clone()], vec![]);
    assert_eq!(once_more(&e, &never).await, "success");
    assert_eq!((read(&e, "n").lines().count(), output(&e, "l").await), (3, "Loop completed: 0 turns".into()));

    let mut endless = as_long_as("{output.c}", "is_not", "never");
    endless.max_iterations = Some(2);
    assert_eq!(once_more(&e, &pipe(vec![endless, c.clone()], vec![])).await, "failed");
    assert!(output(&e, "l").await.contains("still true after 2 turns"));
    assert_eq!(read(&e, "n").lines().count(), 5);

    let nothing = set(group("l", "loop", "", &["c"]), json!({ "mode": "while" }));
    assert!(nodes::check(&pipe(vec![nothing, c], vec![]), "/").unwrap_err().contains("no condition chosen"));
}

#[tokio::test]
async fn a_loop_handles_a_few_items_at_once() {
    let e = env("loop-at-once").await;
    // Each turn waits for another one to be there: alone, it would never end
    let meet = "touch in$LOOP_INDEX; for i in $(seq 200); do [ $(ls in* | wc -l) -ge 2 ] && break; sleep 0.02; done; [ $(ls in* | wc -l) -ge 2 ] || exit 1
        touch busy$LOOP_INDEX; [ $(ls busy* | wc -l) -gt 3 ] && touch toomany; sleep 0.0$LOOP_INDEX; rm busy$LOOP_INDEX; echo got $LOOP_ITEM";
    let l = set(group("l", "loop", "a\nb\nc\nd\ne\nf", &["c"]), json!({ "at_once": 3 }));
    let p = pipe(vec![l, node("c", "shell", meet), node("after", "shell", "echo \"{output.c_all}\" > all")], vec![edge("l", "after", None)]);
    assert_eq!(within(20, run(&e, &p)).await, "success");
    assert_eq!(read(&e, "all"), "got a\ngot b\ngot c\ngot d\ngot e\ngot f\n", "in the order of the list");
    assert!(!e.dir.join("toomany").exists());
    assert_eq!(status_of(&e, "c").await, Some(NodeStatus::Success));
}

#[tokio::test]
async fn a_failure_among_items_handled_at_once_is_not_hidden() {
    let e = env("loop-at-once-fail").await;
    let l = set(group("l", "loop", "1\n2\n3\n4\n5\n6", &["c"]), json!({ "at_once": 2 }));
    let c = node("c", "shell", "echo $LOOP_ITEM >> n; [ $LOOP_ITEM = 1 ] && exit 1; sleep 0.3");
    let p = pipe(vec![l, c, node("after", "shell", "touch after")], vec![edge("l", "after", None)]);
    assert_eq!(run(&e, &p).await, "failed");
    assert_eq!(read(&e, "n").lines().count(), 2, "nothing starts after a failure");
    assert_eq!(status_of(&e, "c").await, Some(NodeStatus::Failed));
    assert_eq!(output(&e, "l").await, "Loop stopped by a failure at item 1/6");
    assert!(!e.dir.join("after").exists());
}

#[tokio::test]
async fn a_called_pipeline_receives_values_and_gives_results() {
    let e = env("sub-values").await;
    let mut sub = pipe(vec![node("make", "shell", "echo \"$who and $how\""), node("never", "shell", "false")], vec![edge("never", "make", Some("failure"))]);
    sub.nodes.pop();
    sub.edges.clear();
    sub.name = "greet".into();
    sub.variables = HashMap::from([("who".into(), "nobody".into()), ("how".into(), "loudly".into())]);
    sub.returns = [("text".to_string(), "{output.make}".to_string()), ("whom".to_string(), "to $who".to_string())].into();
    let path = e.dir.to_string_lossy().to_string();
    save_pipeline(path.clone(), sub.clone(), None).unwrap();

    let mut call = set(node("call", "sub-pipeline", ""), json!({ "inputs": { "who": "{output.name}" } }));
    call.pipeline_ref = Some("greet".into());
    let p = pipe(
        // The value is data: it must not run
        vec![node("name", "shell", "echo 'Ana; $(touch hacked)'"), call.clone(), node("say", "shell", "echo \"{output.call.text}/{output.call.whom}\" > said")],
        vec![edge("name", "call", None)],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "said"), "Ana; $(touch hacked) and loudly/to Ana; $(touch hacked)\n");
    assert!(!e.dir.join("hacked").exists());
    assert_eq!(output(&e, "call").await, r#"{"text":"Ana; $(touch hacked) and loudly","whom":"to Ana; $(touch hacked)"}"#);

    call.config = serde_json::from_value(json!({ "inputs": { "whom": "x" } })).unwrap();
    assert!(nodes::check(&pipe(vec![call], vec![]), &path).unwrap_err().contains("'greet' has no variable called 'whom'"));
}

#[tokio::test]
async fn a_comment_goes_back_to_the_step_that_tries_again() {
    let e = env("comment").await;
    let p = pipe(
        vec![node("draft", "shell", "echo \"draft [{output.gate}]\" >> drafts"), node("gate", "approval-gate", "Is it good?"), node("send", "shell", "echo \"{output.gate}\" > sent")],
        vec![edge("draft", "gate", None), edge("gate", "draft", Some("failure")), edge("gate", "send", None)],
    );
    let run = e.run.clone();
    tokio::spawn(async move {
        for (approved, comment) in [(false, " shorter\n"), (true, "perfect")] {
            loop {
                tokio::time::sleep(Duration::from_millis(5)).await;
                let mut run = run.lock().await;
                let Some(question) = run.as_mut().and_then(|r| r.questions.remove("gate")) else { continue };
                assert_eq!((question.asked["message"].as_str(), question.asked["comment"].as_bool()), (Some("Is it good?"), Some(true)));
                let _ = question.answer.send(Answer { approved, comment: comment.into() });
                break;
            }
        }
    });
    assert_eq!(within(10, super::engine_tests::run(&e, &p)).await, "success");
    assert_eq!(read(&e, "drafts").lines().last(), Some("draft [shorter]"));
    assert_eq!(read(&e, "sent"), "perfect\n");
    let asked = crate::db::get_approvals(&e.pool, "r1").await.unwrap();
    let kept: Vec<_> = asked.iter().map(|a| (a.reason.as_deref(), a.decision.as_deref(), a.comment.as_deref())).collect();
    assert_eq!(kept, [(Some("Is it good?"), Some("rejected"), Some("shorter")), (Some("Is it good?"), Some("approved"), Some("perfect"))]);
}

#[tokio::test]
async fn silence_can_be_an_answer() {
    let e = env("silence").await;
    for (no_answer, expected, decision) in [("", "failed", "no answer"), ("approve", "success", "approved without an answer")] {
        let mut gate = set(node("gate", "approval-gate", ""), json!({ "no_answer": no_answer }));
        gate.timeout = Some(1);
        let id = format!("r{no_answer}");
        assert_eq!(within(10, go(&e, &id, &pipe(vec![gate], vec![]), "no-cli", None)).await, expected);
        assert_eq!(crate::db::get_approvals(&e.pool, &id).await.unwrap()[0].decision.as_deref(), Some(decision));
    }
}

// --- HTTP ---

/// A server that answers each request with the next of these, and keeps what it was sent.
async fn server(answers: Vec<String>) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let received: Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let kept = received.clone();
    tokio::spawn(async move {
        for answer in answers {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let size = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..size]);
                let text = String::from_utf8_lossy(&request);
                let length = text.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").and_then(|n| n.trim().parse().ok()));
                if size == 0 || text.split_once("\r\n\r\n").is_some_and(|(_, body)| body.len() >= length.unwrap_or(0)) {
                    break;
                }
            }
            kept.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
            if !answer.is_empty() {
                socket.write_all(answer.as_bytes()).await.unwrap();
            } else {
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
        }
    });
    (address, received)
}
fn says_http(status: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}
fn configured(id: &str, ty: &str, config: serde_json::Value) -> PipelineNode {
    PipelineNode { config: serde_json::from_value(config).unwrap(), ..node(id, ty, "") }
}

#[tokio::test]
async fn a_request_sends_data_that_stays_data() {
    let e = env("http").await;
    let (url, received) = server(vec![says_http("201 Created", r#"{"items": [{"id": 42}]}"#)]).await;
    let request = configured("send", "http", serde_json::json!({
        "method": "POST", "url": format!("{url}/notes/{{output.a}}?q={{output.a}}"), "headers": {"X-Name": "agent"},
        "body": r#"{"text": "{output.a}"}"#, "pick": {"id": "items.0.id"},
    }));
    let p = pipe(
        vec![node("a", "shell", r#"printf 'a/b&admin=1"'"#), request, node("c", "shell", "echo {output.send.id} {output.send.status} > out")],
        vec![edge("a", "send", None), edge("send", "c", None)],
    );
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "out").trim(), "42 201");
    let sent = received.lock().unwrap()[0].clone();
    assert!(sent.starts_with("POST /notes/a%2Fb%26admin%3D1%22?q=a%2Fb%26admin%3D1%22 HTTP/1.1"), "{sent}");
    assert!(sent.contains("x-name: agent") && sent.contains("content-type: application/json"), "{sent}");
    assert!(sent.ends_with(r#"{"text":"a/b&admin=1\""}"#), "{sent}");
}

#[tokio::test]
async fn a_failed_request_fails_the_step_unless_told_otherwise() {
    let e = env("http-status").await;
    let ask = |url: &str, more: serde_json::Value| {
        let mut config = serde_json::json!({"url": url});
        config.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        PipelineNode { retry: Some(crate::pipelines::RetryPolicy { max: 3, delay: 0 }), ..configured("a", "http", config) }
    };
    // It would be the same again: a single request
    let (url, received) = server(vec![says_http("404 Not Found", "nothing here")]).await;
    assert_eq!(run(&e, &pipe(vec![ask(&url, serde_json::json!({}))], vec![])).await, "failed");
    assert_eq!((output(&e, "a").await.as_str(), received.lock().unwrap().len()), ("404 Not Found\nnothing here", 1));
    // The server is busy: this can change
    let (url, received) = server(vec![says_http("503 Service Unavailable", ""), says_http("200 OK", "back")]).await;
    assert_eq!(go(&e, "r2", &pipe(vec![ask(&url, serde_json::json!({}))], vec![]), "no-cli", None).await, "success");
    assert_eq!((output(&e, "a").await.as_str(), received.lock().unwrap().len()), ("back", 2));
    let (url, _) = server(vec![says_http("404 Not Found", "")]).await;
    let after = node("b", "shell", "echo {output.a.status} > out");
    let p = pipe(vec![ask(&url, serde_json::json!({"any_status": true})), after], vec![edge("a", "b", None)]);
    assert_eq!(go(&e, "r3", &p, "no-cli", None).await, "success");
    assert_eq!(read(&e, "out").trim(), "404");
}

#[tokio::test]
async fn a_secret_only_goes_to_the_server_of_the_author() {
    let e = env("http-secret").await;
    let secrets = [("TOKEN", "s3cret/value")];
    let (other, stolen) = server(vec![says_http("200 OK", "")]).await;
    let moved = format!("HTTP/1.1 302 Found\r\nLocation: {other}/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let (url, received) = server(vec![says_http("200 OK", "you sent s3cret/value and s3cret%2Fvalue"), moved]).await;
    let ask = |config| pipe(vec![configured("a", "http", config)], vec![]);
    let p = ask(serde_json::json!({"url": format!("{url}/?key=${{secret.TOKEN}}"), "auth": "bearer", "token": "TOKEN", "headers": {"X-Key": "$secret.TOKEN"}}));
    assert_eq!(go_with(&e, "r1", &p, "no-cli", None, HashMap::new(), &secrets).await, "success");
    let sent = received.lock().unwrap()[0].clone();
    assert!(sent.contains("/?key=s3cret%2Fvalue") && sent.contains("authorization: Bearer s3cret/value") && sent.contains("x-key: s3cret/value"), "{sent}");
    assert_eq!(output(&e, "a").await, "you sent ••••• and •••••");
    // Sent elsewhere by the server
    let p = ask(serde_json::json!({"url": url, "headers": {"X-Key": "$secret.TOKEN"}}));
    assert_eq!(go_with(&e, "r2", &p, "no-cli", None, HashMap::new(), &secrets).await, "failed");
    assert!(output(&e, "a").await.contains("must not receive the secret"), "{}", output(&e, "a").await);
    assert_eq!(stolen.lock().unwrap().len(), 0);
    // As the name of the server
    let p = ask(serde_json::json!({"url": "https://$secret.TOKEN/"}));
    assert_eq!(go_with(&e, "r3", &p, "no-cli", None, HashMap::new(), &secrets).await, "failed");
}

#[tokio::test]
async fn a_request_follows_the_rules_of_the_project() {
    let e = env("http-rules").await;
    let (url, received) = server(vec![says_http("200 OK", "done")]).await;
    let mut policy = crate::policy::Policy::default();
    policy.rules.push(crate::policy::Rule { pattern: "POST http://127.0.0.1*".into(), action: crate::policy::Action::Block });
    allow(&e.dir, policy);
    let p = pipe(vec![configured("a", "http", serde_json::json!({"method": "POST", "url": url}))], vec![]);
    assert_eq!(run(&e, &p).await, "failed");
    assert!(output(&e, "a").await.contains("Blocked by the rules"));
    // To delete, and to call a server that a step chose: only with an answer
    let asked = answer_all(&e, false);
    let p = pipe(vec![configured("a", "http", serde_json::json!({"method": "DELETE", "url": url}))], vec![]);
    assert_eq!(go(&e, "r2", &p, "no-cli", None).await, "failed");
    let p = pipe(
        vec![node("a", "shell", &format!("echo {url}/x")), configured("b", "http", serde_json::json!({"url": "{output.a}"}))],
        vec![edge("a", "b", None)],
    );
    assert_eq!(go(&e, "r3", &p, "no-cli", None).await, "failed");
    assert_eq!((asked.lock().unwrap().len(), received.lock().unwrap().len()), (2, 0));
}

#[tokio::test]
async fn a_silent_server_does_not_hold_the_run() {
    let e = env("http-silent").await;
    let (url, _) = server(vec![String::new(), String::new()]).await;
    let ask = PipelineNode { timeout: Some(1), ..configured("a", "http", serde_json::json!({"url": url})) };
    assert_eq!(within(10, run(&e, &pipe(vec![ask.clone()], vec![]))).await, "failed");
    assert!(output(&e, "a").await.contains("No answer after 1s"));
    let (url, _) = server(vec![String::new()]).await;
    let ask = configured("a", "http", serde_json::json!({"url": url}));
    cancel_after(&e, 300);
    *e.run.lock().await = None;
    assert_eq!(within(10, go(&e, "r2", &pipe(vec![ask], vec![]), "no-cli", None)).await, "cancelled");
}

#[tokio::test]
async fn results_with_a_name_survive_a_resume() {
    let e = env("http-resume").await;
    let (url, received) = server(vec![says_http("200 OK", r#"{"id": "x7"}"#)]).await;
    let ask = configured("a", "http", serde_json::json!({"url": url, "pick": {"id": "id"}}));
    let p = pipe(vec![ask, node("b", "shell", "test -f ready && echo {output.a.id}-{output.a.status} > out")], vec![edge("a", "b", None)]);
    assert_eq!(run(&e, &p).await, "failed");
    std::fs::write(e.dir.join("ready"), "").unwrap();
    assert_eq!(go(&e, "r2", &p, "no-cli", Some("r1")).await, "success");
    assert_eq!((read(&e, "out").trim(), received.lock().unwrap().len()), ("x7-200", 1));
}

// --- Git ---

fn git_in(e: &Env, args: &[&str]) -> String {
    let done = std::process::Command::new("git").args(args).current_dir(&e.dir).output().unwrap();
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}
async fn repository(name: &str) -> Env {
    let e = env(name).await;
    git_in(&e, &["init", "-q", "-b", "main"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false")] {
        git_in(&e, &["config", key, value]);
    }
    std::fs::write(e.dir.join(".git/info/exclude"), "t.db*\nruns\nout\n").unwrap();
    e
}

#[tokio::test]
async fn a_commit_holds_the_files_chosen_and_nothing_else() {
    let e = repository("git-commit").await;
    for file in ["a.txt", "b.txt", "*.txt"] {
        std::fs::write(e.dir.join(file), file).unwrap();
    }
    git_in(&e, &["add", "b.txt"]);
    let commit = |files: &str| configured("a", "git", serde_json::json!({"operation": "commit", "files": files, "message": "{output.m}", "unattended": true}));
    let p = |files| pipe(
        vec![node("m", "shell", "printf -- '--amend \"$(touch hacked)\"'"), commit(files), node("c", "shell", "echo {output.a.branch} {output.a.commit} > out")],
        vec![edge("m", "a", None), edge("a", "c", None)],
    );
    // A name is not a pattern: this one is a file
    assert_eq!(run(&e, &p("*.txt")).await, "success", "{}", output(&e, "a").await);
    assert_eq!(git_in(&e, &["show", "--name-only", "--format=%s", "HEAD"]), "--amend \"$(touch hacked)\"\n\n*.txt");
    assert_eq!(read(&e, "out").trim(), format!("main {}", git_in(&e, &["rev-parse", "HEAD"])));
    assert_eq!(git_in(&e, &["diff", "--cached", "--name-only"]), "b.txt");
    assert_eq!(go(&e, "r2", &p(""), "no-cli", None).await, "success");
    assert_eq!(git_in(&e, &["status", "--short"]), "");
    // Nothing more: not a failure
    assert_eq!(go(&e, "r3", &p(""), "no-cli", None).await, "success");
    assert_eq!((output(&e, "a").await.as_str(), git_in(&e, &["rev-list", "--count", "HEAD"]).as_str()), ("Nothing to commit", "2"));
    assert!(!e.dir.join("hacked").exists());
}

#[tokio::test]
async fn git_shows_what_it_will_do_and_waits() {
    let e = repository("git-ask").await;
    std::fs::write(e.dir.join("a.txt"), "a").unwrap();
    let step = |config| pipe(vec![configured("a", "git", config)], vec![]);
    let asked = answer_all(&e, false);
    let commit = serde_json::json!({"operation": "commit", "message": "First"});
    assert_eq!(run(&e, &step(commit.clone())).await, "failed");
    assert_eq!(asked.lock().unwrap().len(), 1, "a step that says nothing about it asks");
    assert!(git_in(&e, &["status", "--short"]).starts_with("??"), "nothing was prepared");
    asked.lock().unwrap().clear();
    git_in(&e, &["add", "a.txt"]);
    git_in(&e, &["commit", "-qm", "First"]);
    let away = temp_dir("git-ask-remote");
    git_in(&e, &["init", "-q", "--bare", away.to_str().unwrap()]);
    git_in(&e, &["remote", "add", "origin", away.to_str().unwrap()]);
    // The rules ask, even if the step does not
    assert_eq!(go(&e, "r2", &step(serde_json::json!({"operation": "push", "unattended": true})), "no-cli", None).await, "failed");
    assert_eq!(asked.lock().unwrap().len(), 1);
    let _ = answer_all(&e, true);
    let _ = std::fs::remove_dir_all(away);
}

#[tokio::test]
async fn a_branch_is_never_an_option() {
    let e = repository("git-branch").await;
    git_in(&e, &["commit", "-q", "--allow-empty", "-m", "First"]);
    let step = |name: &str| pipe(vec![configured("a", "git", serde_json::json!({"operation": "branch", "branch": name, "unattended": true}))], vec![]);
    assert_eq!(run(&e, &step("feature/été")).await, "success", "{}", output(&e, "a").await);
    assert_eq!(git_in(&e, &["branch", "--show-current"]), "feature/été");
    for name in ["--orphan", "a b", "a..b"] {
        assert_eq!(go(&e, &format!("r{name}"), &step(name), "no-cli", None).await, "failed", "{name}");
    }
    let by_hand = pipe(vec![node("a", "git", "git tag v1 && git tag")], vec![]);
    assert_eq!(go(&e, "r9", &by_hand, "no-cli", None).await, "success");
    assert_eq!(output(&e, "a").await, "v1");
}

// --- Pause ---

async fn node_status(engine: &Engine, run: &str, id: &str) -> Option<NodeStatus> {
    let view = engine.live().await.into_iter().find(|v| v.state.run_id == run)?;
    view.state.node_results.get(id).map(|r| r.status.clone())
}

#[tokio::test]
async fn a_paused_run_ends_its_steps_and_starts_no_other() {
    let e = env("pause").await;
    let engine = e.engine();
    let mut p = waits("p");
    p.nodes.extend([group("g", "loop", "1\n2", &["c"]), says("c")]);
    p.edges.push(edge("a", "g", None));
    let id = launch(&engine, &e, &p).await;
    until(|| e.dir.join("began").exists()).await;
    engine.pause(&id, true).await.unwrap();
    engine.pause(&id, true).await.unwrap();
    assert_eq!(statuses(&engine).await, ["paused"]);
    std::fs::write(e.dir.join("go"), "").unwrap();
    within(5, async {
        while node_status(&engine, &id, "a").await != Some(NodeStatus::Success) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((statuses(&engine).await, read(&e, "out")), (vec!["paused".to_string()], String::new()));
    engine.pause(&id, false).await.unwrap();
    ended(&engine, &id).await;
    assert_eq!((state_of(&e, &id).await.as_str(), read(&e, "out").as_str()), ("success", "c\nc\n"));
    assert!(engine.pause(&id, true).await.is_err());
}

#[tokio::test]
async fn time_limits_stop_during_a_pause() {
    let e = env("pause-limit").await;
    let engine = e.engine();
    let turns = PipelineNode { loop_timeout: Some(1), ..group("g", "loop", "1\n2", &["c"]) };
    let p = pipe(vec![turns, node("c", "shell", "echo x >> began; sleep 0.2; echo c >> out")], vec![]);
    let id = launch(&engine, &e, &p).await;
    until(|| e.dir.join("began").exists()).await;
    engine.pause(&id, true).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(read(&e, "out"), "c\n");
    engine.pause(&id, false).await.unwrap();
    ended(&engine, &id).await;
    assert_eq!((state_of(&e, &id).await.as_str(), read(&e, "out").as_str()), ("success", "c\nc\n"));
}

#[tokio::test]
async fn a_paused_run_can_be_cancelled() {
    let e = env("pause-cancel").await;
    let engine = e.engine();
    let mut p = waits("p");
    p.nodes.push(says("b"));
    p.edges.push(edge("a", "b", None));
    let id = launch(&engine, &e, &p).await;
    until(|| e.dir.join("began").exists()).await;
    engine.pause(&id, true).await.unwrap();
    std::fs::write(e.dir.join("go"), "").unwrap();
    until(|| e.dir.join("ended").exists()).await;
    engine.cancel(&id).await.unwrap();
    ended(&engine, &id).await;
    assert_eq!((state_of(&e, &id).await.as_str(), read(&e, "out").as_str()), ("cancelled", ""));
}

// --- A part of a pipeline, test data ---

fn part(extent: Extent, step: &str, after: Option<&str>) -> How {
    How { part: Some(Part { extent, step: step.into() }), after: after.map(String::from), ..Default::default() }
}
async fn runs(engine: &Engine, e: &Env, p: &Pipeline, how: How) -> (String, String) {
    let id = engine.start(Request { how, ..request(e, p) }).await.unwrap();
    ended(engine, &id).await;
    let status = state_of(e, &id).await;
    (id, status)
}
/// a → b → c, each one writing what it received. `side` is apart.
fn chain() -> Pipeline {
    let writes = |id: &str, from: &str| node(id, "shell", &format!("echo \"{id}<{from}\" >> out; echo {id}$RANDOM"));
    pipe(
        vec![writes("a", ""), writes("b", "{output.a}"), writes("c", "{output.b}"), writes("side", "")],
        vec![edge("a", "b", None), edge("b", "c", None)],
    )
}
fn letters(e: &Env) -> String {
    let out = read(e, "out");
    std::fs::remove_file(e.dir.join("out")).ok();
    let mut letters: Vec<_> = out.lines().filter_map(|l| l.split('<').next()).collect();
    letters.sort_unstable();
    letters.concat()
}

#[tokio::test]
async fn a_part_runs_with_the_results_of_an_earlier_run() {
    let e = env("part").await;
    let (engine, p) = (e.engine(), chain());
    let refused = engine.start(Request { how: part(Extent::From, "b", None), ..request(&e, &p) }).await.unwrap_err();
    assert!(refused.contains("\"b\" uses the result of \"a\""), "{refused}");
    assert!(crate::db::list_runs(&e.pool, e.dir.to_str(), 9).await.unwrap().is_empty());

    let (until_b, status) = runs(&engine, &e, &p, part(Extent::Until, "b", None)).await;
    assert_eq!((status.as_str(), letters(&e).as_str()), ("success", "ab"));
    let before = engine.past(&until_b).await.unwrap().state.node_results;
    assert_eq!(before.len(), 2);

    let id = engine.start(Request { how: part(Extent::Only, "b", Some(&until_b)), ..request(&e, &p) }).await.unwrap();
    ended(&engine, &id).await;
    assert_eq!(read(&e, "out"), format!("b<{}\n", before["a"].output.trim()));
    assert_eq!(letters(&e), "b");
    // The results it used are its own too
    let seen = engine.past(&id).await.unwrap().state;
    assert_eq!((seen.node_results["a"].output.clone(), seen.node_results.len()), (before["a"].output.clone(), 2));
    assert_eq!(seen.how, part(Extent::Only, "b", Some(&until_b)));

    runs(&engine, &e, &p, part(Extent::From, "b", Some(&id))).await;
    assert_eq!(letters(&e), "bc");
}

#[tokio::test]
async fn a_part_follows_what_an_earlier_run_decided() {
    let e = env("part-branches").await;
    let engine = e.engine();
    let mut p = pipe(
        vec![node("a", "shell", "echo a >> out; exit 1"), says("ok"), says("ko"), group("g", "loop", "1\n2", &["in"]), node("in", "shell", "echo in >> out; echo $LOOP_ITEM"),
            node("end", "shell", "echo \"end<{output.in_all}\" >> out")],
        vec![edge("a", "ok", None), edge("a", "ko", Some("failure")), edge("ko", "g", None), edge("g", "end", None)],
    );
    let (all, _) = runs(&engine, &e, &p, How::default()).await;
    assert_eq!(read(&e, "out"), "a\nko\nin\nin\nend<1\n2\n");
    std::fs::remove_file(e.dir.join("out")).unwrap();
    // Everything before is there again, without having run
    runs(&engine, &e, &p, part(Extent::Only, "end", Some(&all))).await;
    assert_eq!(read(&e, "out"), "end<1\n2\n");
    std::fs::remove_file(e.dir.join("out")).unwrap();
    // Asked for: it runs, though the pipeline did not go that way
    let (_, status) = runs(&engine, &e, &p, part(Extent::Only, "ok", Some(&all))).await;
    assert_eq!((read(&e, "out").as_str(), status.as_str()), ("ok\n", "failed"));
    // A step inside a group has no life of its own
    let refused = engine.start(Request { how: part(Extent::Only, "in", Some(&all)), ..request(&e, &p) }).await.unwrap_err();
    assert!(refused.contains("group"), "{refused}");
    p.edges.push(edge("end", "a", Some("always")));
    std::fs::remove_file(e.dir.join("out")).unwrap();
    // A link back does not run again what is not part of it
    runs(&engine, &e, &p, part(Extent::Only, "end", Some(&all))).await;
    assert_eq!(read(&e, "out"), "end<1\n2\n");
}

#[tokio::test]
async fn a_part_that_failed_goes_on_as_a_part() {
    let e = env("part-resumed").await;
    let engine = e.engine();
    let mut p = chain();
    let (all, _) = runs(&engine, &e, &p, How::default()).await;
    letters(&e);
    p.nodes[2].instructions = "echo \"c<\" >> out; [ -e fixed ]".into();
    let (id, status) = runs(&engine, &e, &p, part(Extent::From, "b", Some(&all))).await;
    assert_eq!((letters(&e).as_str(), status.as_str()), ("bc", "failed"));
    std::fs::write(e.dir.join("fixed"), "").unwrap();
    let again = engine.resume(&id, None, "no-cli".into(), e.dir.to_string_lossy().into()).await.unwrap();
    ended(&engine, &again).await;
    assert_eq!((letters(&e).as_str(), state_of(&e, &again).await.as_str()), ("c", "success"));
}

#[tokio::test]
async fn test_data_replaces_the_work_only_when_asked() {
    let e = env("samples").await;
    let engine = e.engine();
    let mut p = chain();
    let sample = |output: &str| Some(crate::pipelines::Sample { output: output.into(), results: [("size".to_string(), "3".to_string())].into() });
    p.nodes[0].sample = sample("KEPT");
    p.nodes[1].instructions = "echo \"b<{output.a} {output.a.size}\" >> out".into();
    let gate = PipelineNode { sample: sample("yes"), timeout: Some(1), ..node("gate", "approval-gate", "") };
    let samples = || How { samples: true, ..Default::default() };
    let (tested, _) = runs(&engine, &e, &p, samples()).await;
    assert_eq!(read(&e, "out").lines().find(|l| l.starts_with('b')), Some("b<KEPT 3"));
    assert_eq!(letters(&e), "bcside");
    // It counts as an earlier result for a part, unless that very step is asked for
    runs(&engine, &e, &p, How { samples: true, ..part(Extent::Only, "b", None) }).await;
    assert_eq!(letters(&e), "b");
    runs(&engine, &e, &p, How { samples: true, ..part(Extent::Only, "a", None) }).await;
    assert_eq!(letters(&e), "a");
    runs(&engine, &e, &p, How::default()).await;
    assert_eq!(letters(&e), "abcside");
    // Never taken for the real result later
    sqlx::query("UPDATE runs SET status = 'failed', how_json = NULL WHERE id = ?").bind(&tested).execute(&e.pool).await.unwrap();
    let again = engine.resume(&tested, None, "no-cli".into(), e.dir.to_string_lossy().into()).await.unwrap();
    ended(&engine, &again).await;
    assert!(letters(&e).starts_with("ab"));
    // Nobody agreed to anything
    let (_, status) = runs(&engine, &e, &pipe(vec![gate], vec![]), samples()).await;
    assert_eq!(status, "failed");
}

#[tokio::test]
async fn the_estimate_counts_only_what_will_work() {
    let e = env("estimate-part").await;
    let ai = |id: &str| node(id, "ai-task", "think");
    let mut p = pipe(vec![ai("a"), group("g", "loop", "1", &["in"]), ai("in"), ai("b")], vec![edge("a", "g", None), edge("g", "b", None)]);
    p.nodes[0].sample = Some(Default::default());
    let count = |how: How| {
        let (pool, p) = (e.pool.clone(), p.clone());
        async move {
            let seen = crate::engine::estimate_run(&pool, &p, &how, "").await.unwrap();
            (seen.ai_node_count, seen.sample_count)
        }
    };
    assert_eq!(count(How::default()).await, (3, 1));
    assert_eq!(count(How { samples: true, ..Default::default() }).await, (2, 1));
    assert_eq!(count(part(Extent::Only, "b", None)).await, (1, 1));
    assert_eq!(count(part(Extent::Until, "g", None)).await, (2, 1));
    assert_eq!(count(How { samples: true, ..part(Extent::Only, "a", None) }).await, (1, 0));
}

// --- Starting without the user ---

struct Shown(std::sync::Mutex<Vec<serde_json::Value>>);
impl Events for Shown {
    fn send(&self, name: &str, payload: serde_json::Value) {
        if name == "triggers-changed" {
            self.0.lock().unwrap().push(payload);
        }
    }
}
fn trigger(config: serde_json::Value) -> PipelineNode {
    configured("start", "trigger", config)
}
/// Saved in the project of `e`, as the app does.
fn saved(e: &Env, start: PipelineNode, script: &str) -> crate::pipelines::SavedPipeline {
    let p = Pipeline { id: None, ..pipe(vec![start, node("work", "shell", script)], vec![edge("start", "work", None)]) };
    save_pipeline(e.dir.to_string_lossy().into(), p, None).unwrap()
}
fn triggers(e: &Env, engine: &Engine) -> (Triggers, Arc<Shown>) {
    let shown = Arc::new(Shown(Default::default()));
    (Triggers::new(engine.clone(), shown.clone(), e.dir.clone()), shown)
}
/// Waits for the end of everything that was started. Returns how many runs the history has.
async fn all_ended(engine: &Engine, e: &Env) -> usize {
    within(10, async {
        // Its place in line is freed a little after it is over
        while engine.activity(e.dir.to_str().unwrap()).await.1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    crate::db::list_runs(&e.pool, e.dir.to_str(), 50).await.unwrap().len()
}

#[tokio::test]
async fn a_pipeline_starts_at_its_times_once_the_user_allows_it() {
    let e = env("schedule").await;
    let engine = e.engine();
    let (triggers, shown) = triggers(&e, &engine);
    let project = e.dir.to_string_lossy().to_string();
    let p = saved(&e, trigger(serde_json::json!({"when": "minutes", "count": 10})), "echo '{output.start.started_by}' >> out");
    let id = p.pipeline.id.clone().unwrap();
    let after = |minutes: i64| chrono::Utc::now() + chrono::Duration::minutes(minutes);
    triggers.tick(after(60)).await;
    assert_eq!(all_ended(&engine, &e).await, 0, "nobody allowed it");

    triggers.set(&project, &id, true).await.unwrap();
    assert_eq!(triggers.list()[0].pipeline_name.as_deref(), Some("main"));
    triggers.tick(after(9)).await;
    assert_eq!(all_ended(&engine, &e).await, 0);
    triggers.tick(after(10)).await;
    assert_eq!((all_ended(&engine, &e).await, read(&e, "out").as_str()), (1, "schedule\n"));
    let run = &crate::db::list_runs(&e.pool, Some(&project), 1).await.unwrap()[0];
    assert_eq!(run.how.by, Some(Cause::Schedule));
    triggers.tick(after(11)).await;
    triggers.tick(after(20)).await;
    assert_eq!(all_ended(&engine, &e).await, 2);

    // Another start of the app finds it again. The times missed since do not count.
    let (reopened, _) = self::triggers(&e, &engine);
    reopened.load().await.unwrap();
    reopened.tick(after(75)).await;
    assert_eq!(all_ended(&engine, &e).await, 2);
    reopened.tick(after(85)).await;
    assert_eq!(all_ended(&engine, &e).await, 3);

    reopened.set(&project, &id, false).await.unwrap();
    reopened.tick(after(200)).await;
    assert_eq!((all_ended(&engine, &e).await, reopened.list().len()), (3, 0));
    assert!(crate::db::list_triggers(&e.pool).await.unwrap().is_empty());
    assert!(shown.0.lock().unwrap().len() >= 3);
}

#[tokio::test]
async fn what_prevents_a_start_is_said() {
    let e = env("schedule-problems").await;
    let engine = e.engine();
    let (triggers, _) = triggers(&e, &engine);
    let project = e.dir.to_string_lossy().to_string();
    let after = |minutes: i64| chrono::Utc::now() + chrono::Duration::minutes(minutes);
    let by_hand = saved(&e, trigger(serde_json::json!({})), "echo by hand");
    assert!(triggers.set(&project, &by_hand.pipeline.id.unwrap(), true).await.is_err());
    let mut p = saved(&e, trigger(serde_json::json!({"when": "hours", "count": 1, "missed": "run"})), "while [ ! -e go ]; do sleep 0.02; done; echo x >> out");
    let id = p.pipeline.id.clone().unwrap();
    triggers.set(&project, &id, true).await.unwrap();

    // Late, and the user wants it anyway: once
    triggers.tick(after(500)).await;
    assert_eq!(statuses(&engine).await, ["running"]);
    triggers.tick(after(560)).await;
    assert_eq!(statuses(&engine).await, ["running"]);
    assert!(triggers.list()[0].missed.as_ref().unwrap().why.contains("not over"));
    std::fs::write(e.dir.join("go"), "").unwrap();
    assert_eq!(all_ended(&engine, &e).await, 1);

    // Changed in the app: the time that counts is the new one
    p.pipeline.nodes[0].config.insert("count".into(), 3.into());
    std::thread::sleep(Duration::from_millis(20));
    save_pipeline(project.clone(), p.pipeline.clone(), Some(p.path.clone())).unwrap();
    triggers.tick(after(620)).await;
    assert_eq!(all_ended(&engine, &e).await, 1);
    let next = triggers.list()[0].next_at.unwrap() - after(620);
    assert!((next.num_minutes() - 180).abs() <= 1, "{next}");

    crate::projects::open_for_tests(&project, false, Default::default());
    triggers.tick(after(900)).await;
    assert!(triggers.list()[0].missed.as_ref().unwrap().why.contains("reading only"));
    crate::projects::open_for_tests(&project, true, Default::default());
    std::fs::remove_file(&p.path).unwrap();
    triggers.tick(after(2000)).await;
    let view = triggers.list().remove(0);
    assert_eq!((view.problem.as_deref(), view.next_at), (Some("This pipeline no longer exists"), None));
    assert_eq!(all_ended(&engine, &e).await, 1);
}

#[tokio::test]
async fn a_change_in_the_files_starts_a_run_that_does_not_start_itself_again() {
    let e = env("files").await;
    let engine = e.engine();
    let (triggers, _) = triggers(&e, &engine);
    let project = e.dir.to_string_lossy().to_string();
    std::fs::create_dir(e.dir.join("src")).unwrap();
    // It changes what it watches
    let script = "echo \"[{output.start.files}]\" >> out; date +%N > src/made.txt";
    let p = saved(&e, trigger(serde_json::json!({"when": "files", "paths": "src/*.txt"})), script);
    triggers.set(&project, &p.pipeline.id.unwrap(), true).await.unwrap();
    let look = |ms: u64| {
        let triggers = triggers.clone();
        async move {
            for _ in 0..ms / 50 {
                triggers.tick(chrono::Utc::now()).await;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };
    look(300).await;
    std::fs::write(e.dir.join("src/new.txt"), "1").unwrap();
    look(3500).await;
    assert_eq!((all_ended(&engine, &e).await, read(&e, "out").as_str()), (1, "[src/new.txt]\n"));
    std::fs::write(e.dir.join("src/new.txt"), "22").unwrap();
    std::fs::write(e.dir.join("src/other.md"), "").unwrap();
    look(3500).await;
    assert_eq!((all_ended(&engine, &e).await, read(&e, "out").as_str()), (2, "[src/new.txt]\n[src/new.txt]\n"));
}

#[test]
fn a_trigger_says_what_it_lacks() {
    let why = |config| nodes::check(&pipe(vec![trigger(config)], vec![]), "").err().unwrap_or_default();
    assert_eq!(why(serde_json::json!({})), "");
    assert_eq!(why(serde_json::json!({"when": "day", "at": "9:05", "days": ["mon", "sun"]})), "");
    for (config, expected) in [
        (serde_json::json!({"when": "day", "at": "25:00"}), "'25:00' is not a time"),
        (serde_json::json!({"when": "day", "at": "09:00", "days": ["someday"]}), "'someday' is not a day"),
        (serde_json::json!({"when": "hours"}), "how often"),
        (serde_json::json!({"when": "minutes", "count": 0}), "how often"),
        (serde_json::json!({"when": "files", "paths": " \n"}), "files to watch"),
        (serde_json::json!({"when": "files", "paths": "../*"}), "out of the project"),
        (serde_json::json!({"when": "full-moon"}), "full-moon"),
    ] {
        let why = why(config);
        assert!(why.contains(expected), "{expected}: {why}");
    }
    let two = pipe(vec![trigger(serde_json::json!({})), PipelineNode { id: "b".into(), ..trigger(serde_json::json!({})) }], vec![]);
    assert!(nodes::check(&two, "").unwrap_err().contains("another step already says"));
}

// --- Following agents, and stopping one of them ---

async fn launch_with(engine: &Engine, e: &Env, p: &Pipeline, cli: &str) -> String {
    engine.start(Request { cli_path: cli.into(), ..request(e, p) }).await.unwrap()
}
/// The state of a run once `ready` says so.
async fn when(engine: &Engine, id: &str, ready: impl Fn(&RunView) -> bool) -> RunView {
    within(20, async {
        loop {
            if let Some(view) = engine.live().await.into_iter().find(|v| v.state.run_id == id).filter(&ready) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}
async fn end_of(engine: &Engine, id: &str) -> RunView {
    within(20, async {
        while engine.live().await.iter().any(|v| v.state.run_id == id) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    engine.past(id).await.unwrap()
}
fn is(view: &RunView, id: &str, status: NodeStatus) -> bool {
    view.state.node_results.get(id).is_some_and(|r| r.status == status)
}

#[tokio::test]
async fn what_an_agent_does_can_be_followed_then_read_again() {
    let e = env("follow").await;
    let file = format!("{}/src/a.ts", e.dir.display());
    let cli = fake_cli(&e, &format!(r#"cat > /dev/null
echo '{{"type":"system","subtype":"init","model":"claude-opus-5-6"}}'
echo '{{"type":"assistant","parent_tool_use_id":null,"message":{{"id":"m1","usage":{{"input_tokens":10,"cache_read_input_tokens":90}},"content":[{{"type":"text","text":"I look"}}]}}}}'
echo '{{"type":"assistant","parent_tool_use_id":null,"message":{{"id":"m1","usage":{{"input_tokens":10,"cache_read_input_tokens":90}},"content":[{{"type":"tool_use","id":"t1","name":"Read","input":{{"file_path":"{file}"}}}}]}}}}'
echo '{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"t1","is_error":true}}]}}}}'
echo '{{"type":"assistant","parent_tool_use_id":"t1","message":{{"id":"m2","usage":{{"input_tokens":5}},"content":[{{"type":"text","text":"helper"}},{{"type":"tool_use","id":"t2","name":"Bash","input":{{"command":"ls\nrm"}}}}]}}}}'
while [ ! -e go ]; do sleep 0.02; done
echo '{{"type":"result","is_error":false,"total_cost_usd":0.5,"usage":{{"input_tokens":1,"output_tokens":1}},"modelUsage":{{"a":{{"inputTokens":100,"outputTokens":7}},"b":{{"cacheReadInputTokens":20,"outputTokens":3}}}}}}'"#));
    let engine = e.engine();
    let mut agent = node("a", "ai-task", "Look at $THING");
    agent.agent = Some("reviewer".into());
    let mut pipeline = pipe(vec![agent], vec![]);
    pipeline.variables.insert("THING".into(), "the code".into());
    let id = launch_with(&engine, &e, &pipeline, &cli).await;

    let view = when(&engine, &id, |v| v.agents.get("a").is_some_and(|w| w.tool_count == 2)).await;
    let work = &view.agents["a"];
    assert_eq!((work.agent.as_deref(), work.model.as_deref(), work.task.as_str()), (Some("reviewer"), Some("claude-opus-5-6"), "Look at the code"));
    assert_eq!(work.read, 105, "a message in two parts is counted once");
    let tools: Vec<_> = work.tools.iter().map(|t| (t.name.as_str(), t.target.as_str(), t.finished_at.is_some(), t.failed, t.parent.as_deref())).collect();
    assert_eq!(tools, [("Read", "src/a.ts", true, true, None), ("Bash", "ls", false, false, Some("t1"))]);

    std::fs::write(e.dir.join("go"), "").unwrap();
    let past = end_of(&engine, &id).await;
    assert_eq!((past.state.status.as_str(), past.agents["a"].tool_count), ("success", 2));
    assert!(past.agents["a"].tools[1].finished_at.is_some());
    let result = &past.state.node_results["a"];
    assert_eq!(result.tokens, Some(crate::process::Tokens { input: 120, output: 10 }));
    assert_eq!(result.output, "I look", "what a helper says is not the result");
    assert!(past.logs["a"].iter().any(|l| l == "[tool] Read src/a.ts"), "{:?}", past.logs["a"]);
}

/// Three agents that wait for a file with their name.
fn three_agents(e: &Env) -> (Pipeline, String) {
    let cli = fake_cli(e, r#"name="$(cat)"
echo '{"type":"assistant","message":{"id":"m","usage":{"input_tokens":50},"content":[]}}'
echo "$name" >> started
while [ ! -e "$name.go" ]; do sleep 0.02; done
echo '{"type":"result","is_error":false,"result":"done","total_cost_usd":0.1}'"#);
    let agents = ["a", "b", "c"].map(|id| node(id, "ai-task", id));
    let after = [says("after_a"), says("after_b"), says("both")];
    let edges = vec![edge("a", "after_a", None), edge("b", "after_b", None), edge("a", "both", None), edge("c", "both", None)];
    (pipe(agents.into_iter().chain(after).collect(), edges), cli)
}
fn go_on(e: &Env, name: &str) {
    std::fs::write(e.dir.join(format!("{name}.go")), "").unwrap();
}

#[tokio::test]
async fn one_agent_is_stopped_without_disturbing_the_others() {
    let e = env("stop-one").await;
    let (pipeline, cli) = three_agents(&e);
    let engine = e.engine();
    let id = launch_with(&engine, &e, &pipeline, &cli).await;
    when(&engine, &id, |_| read(&e, "started").lines().count() == 3).await;

    engine.stop_step(&id, "a", false).await.unwrap();
    let view = when(&engine, &id, |v| is(v, "a", NodeStatus::Cancelled)).await;
    assert!(is(&view, "b", NodeStatus::Running) && is(&view, "c", NodeStatus::Running));
    assert!(engine.stop_step(&id, "a", false).await.is_err(), "it is over");
    go_on(&e, "b");
    go_on(&e, "c");
    let past = end_of(&engine, &id).await;
    assert_eq!(past.state.status, "cancelled", "it can be resumed");
    assert_eq!(past.state.node_results["a"].tokens.map(|t| t.input), Some(50), "what it had read is counted");
    assert_eq!(read(&e, "out"), "after_b\n", "what needs the stopped one does not run");

    // Only what is missing runs again
    go_on(&e, "a");
    let project = e.dir.to_string_lossy();
    let id = engine.resume(&id, None, cli, project.to_string()).await.unwrap();
    assert_eq!(end_of(&engine, &id).await.state.status, "success");
    let mut out: Vec<_> = read(&e, "out").lines().map(String::from).collect();
    out.sort();
    assert_eq!(out, ["after_a", "after_b", "both"]);
    assert_eq!(read(&e, "started").lines().filter(|l| *l != "a").count(), 2);
}

#[tokio::test]
async fn an_agent_can_start_over() {
    let e = env("start-over").await;
    let (pipeline, cli) = three_agents(&e);
    let engine = e.engine();
    let id = launch_with(&engine, &e, &pipeline, &cli).await;
    when(&engine, &id, |_| read(&e, "started").lines().count() == 3).await;
    engine.stop_step(&id, "a", true).await.unwrap();
    let view = when(&engine, &id, |_| read(&e, "started").lines().filter(|l| *l == "a").count() == 2).await;
    assert!(is(&view, "a", NodeStatus::Running));
    for name in ["a", "b", "c"] {
        go_on(&e, name);
    }
    assert_eq!(end_of(&engine, &id).await.state.status, "success");
}

#[tokio::test]
async fn a_step_stopped_inside_a_group_stops_what_needs_the_group() {
    for (ty, text) in [("parallel", ""), ("loop", "1\n2")] {
        let e = env(&format!("stop-in-{ty}")).await;
        let waits = node("waits", "shell", "touch began; while :; do sleep 0.02; done");
        let cleans = PipelineEdge { condition: Some("always".into()), ..edge("g", "cleans", None) };
        let p = pipe(vec![group("g", ty, text, &["waits"]), waits, says("next"), says("cleans")], vec![edge("g", "next", None), cleans]);
        let engine = e.engine();
        let id = launch_with(&engine, &e, &p, "no-cli").await;
        when(&engine, &id, |_| e.dir.join("began").exists()).await;
        engine.stop_step(&id, "waits", false).await.unwrap();
        let past = end_of(&engine, &id).await;
        assert!(is(&past, "g", NodeStatus::Cancelled), "{ty}");
        assert_eq!((past.state.status.as_str(), read(&e, "out").as_str()), ("cancelled", "cleans\n"), "{ty}");
    }
}

#[tokio::test]
async fn a_question_or_a_pause_does_not_prevent_from_stopping_a_step() {
    let e = env("stop-question").await;
    let engine = e.engine();
    let p = pipe(vec![node("ask", "approval-gate", ""), node("slow", "shell", "touch began; sleep 30")], vec![]);
    let id = launch_with(&engine, &e, &p, "no-cli").await;
    when(&engine, &id, |v| !v.questions.is_empty() && e.dir.join("began").exists()).await;
    engine.pause(&id, true).await.unwrap();
    engine.stop_step(&id, "ask", false).await.unwrap();
    engine.stop_step(&id, "slow", false).await.unwrap();
    assert_eq!(end_of(&engine, &id).await.state.status, "cancelled");
}

// --- The whole history ---

/// A run of the history, started at this time.
async fn past_run(e: &Env, id: &str, name: &str, project_path: &str, at: &str, status: &str, by: Option<Cause>) {
    let how = How { by, ..Default::default() };
    crate::db::insert_run(&e.pool, &crate::db::NewRun { id, pipeline_name: name, project_path, how, ..Default::default() }).await.unwrap();
    sqlx::query("UPDATE runs SET started_at = ?, status = ? WHERE id = ?").bind(at).bind(status).bind(id).execute(&e.pool).await.unwrap();
}

#[tokio::test]
async fn any_run_can_be_found_page_by_page() {
    use crate::db::{search_runs, RunFilter, Whose};
    let e = env("search").await;
    for i in 0..120 {
        // Several at the same time: none must be lost between two pages
        let at = format!("2026-05-{:02}T10:00:00+00:00", 1 + i / 10);
        past_run(&e, &format!("run-{i:03}"), "Tests", "/a", &at, if i % 2 == 0 { "success" } else { "failed" }, None).await;
    }
    past_run(&e, "run-first", "Déploiement d'été", "/a", "2026-01-01T10:00:00+00:00", "interrupted", Some(Cause::Schedule)).await;
    past_run(&e, "run-other", "Déploiement", "/b", "2026-06-01T10:00:00+00:00", "success", None).await;
    sqlx::query("INSERT INTO runs (id, pipeline_name, started_at, status) VALUES ('old', 'Déploiement', '2025-01-01', 'success')").execute(&e.pool).await.unwrap();

    let here = || RunFilter { whose: Whose::Project("/a".into()), ..Default::default() };
    let mut filter = here();
    let mut seen = Vec::new();
    loop {
        let page = search_runs(&e.pool, &filter, 50).await.unwrap();
        assert_eq!(page.total, 121);
        let Some(last) = page.runs.last() else { break };
        filter.after = Some((last.started_at.clone(), last.id.clone()));
        seen.extend(page.runs.iter().map(|r| r.id.clone()));
        // Started meanwhile: the next pages do not move
        past_run(&e, &format!("new-{}", seen.len()), "Tests", "/b", "2027-01-01T10:00:00+00:00", "success", None).await;
    }
    let unique: HashSet<_> = seen.iter().collect();
    assert_eq!((seen.len(), unique.len(), seen[120].as_str()), (121, 121, "run-first"));

    let found = async |filter: RunFilter| {
        let page = search_runs(&e.pool, &filter, 50).await.unwrap();
        (page.total, page.runs.first().map(|r| r.id.clone()).unwrap_or_default())
    };
    let first = || (1, "run-first".to_string());
    assert_eq!(found(RunFilter { text: "ÉTÉ deploi".into(), ..here() }).await, first());
    assert_eq!(found(RunFilter { text: "run-fir".into(), ..here() }).await, first());
    assert_eq!(found(RunFilter { by: Some("schedule".into()), ..here() }).await, first());
    assert_eq!(found(RunFilter { statuses: vec!["interrupted".into(), "cancelled".into()], ..here() }).await, first());
    assert_eq!(found(RunFilter { text: "50%".into(), ..here() }).await.0, 0);
    assert_eq!(found(RunFilter { by: Some("user".into()), statuses: vec!["failed".into()], ..here() }).await.0, 60);
    assert_eq!(found(RunFilter { since: Some("2026-05-12T00:00:00.000Z".into()), ..here() }).await.0, 10);
    assert_eq!(found(RunFilter { whose: Whose::Unsorted, ..Default::default() }).await, (1, "old".into()));
    let everywhere = search_runs(&e.pool, &RunFilter { text: "deploiement".into(), ..Default::default() }, 50).await.unwrap();
    let projects: Vec<_> = everywhere.runs.iter().map(|r| r.project_path.as_deref()).collect();
    assert_eq!(projects, [Some("/b"), Some("/a"), None]);
}

#[tokio::test]
async fn costs_are_shared_between_the_models_that_worked() {
    let e = env("models").await;
    // Fails once, then succeeds: both are paid for. The second model is a helper.
    let cli = fake_cli(&e, r#"[ -f tried ] && bad=false || bad=true; touch tried
echo '{"type":"result","is_error":'$bad',"result":"ok","total_cost_usd":0.30,"session_id":"s","modelUsage":{
"claude-opus-5-6[1m]":{"inputTokens":10,"outputTokens":5,"costUSD":0.25},"claude-haiku-4-5-20251001":{"inputTokens":100,"outputTokens":1,"costUSD":0.05}}}' | tr -d '\n'; echo"#);
    let mut ask = node("a", "ai-task", "hello");
    ask.retry = serde_json::from_value(serde_json::json!({"max": 2, "delay": 0})).unwrap();
    assert_eq!(go(&e, "r1", &pipe(vec![ask], vec![]), &cli, None).await, "success");
    // This one tells nothing of its models
    let silent = fake_cli(&e, r#"echo '{"type":"result","result":"ok","total_cost_usd":0.10,"session_id":"s"}'"#);
    assert_eq!(go(&e, "r2", &pipe(vec![node("a", "ai-task", "again")], vec![]), &silent, None).await, "success");

    let stats = crate::db::get_usage_stats(&e.pool, None, None).await.unwrap();
    let models: Vec<_> = stats.models.iter().map(|m| (m.model.as_str(), (m.cost_usd * 100.0).round(), m.tokens.input, m.unknown)).collect();
    assert_eq!(models, [("claude-opus-5-6", 50.0, 20, 0), ("", 10.0, 0, 0), ("claude-haiku-4-5", 10.0, 200, 0)]);
    assert!((stats.models.iter().map(|m| m.cost_usd).sum::<f64>() - stats.total_cost_usd).abs() < 1e-9);
    assert_eq!((stats.projects.len(), stats.projects[0].runs), (1, 2));

    sqlx::query("UPDATE runs SET started_at = '2026-01-01T00:00:00+00:00' WHERE id = 'r1'").execute(&e.pool).await.unwrap();
    let recent = crate::db::get_usage_stats(&e.pool, e.dir.to_str(), Some("2026-02-01T00:00:00.000Z")).await.unwrap();
    assert_eq!((recent.total_runs, recent.total_cost_usd, recent.models.len(), recent.top_pipelines[0].run_count), (1, 0.10, 1, 1));
    assert!(recent.projects.is_empty());
}

#[tokio::test]
async fn a_budget_counts_what_this_month_has_cost() {
    use crate::db::{list_budgets, month_start, set_budget};
    let e = env("budgets").await;
    let here = e.dir.to_str().unwrap();
    let cli = fake_cli(&e, r#"echo '{"type":"result","result":"ok","total_cost_usd":2.0,"session_id":"s"}'"#);
    let p = pipe(vec![node("a", "ai-task", "hello")], vec![]);
    for id in ["old", "new"] {
        assert_eq!(go(&e, id, &p, &cli, None).await, "success");
    }
    let since = month_start();
    sqlx::query("UPDATE runs SET started_at = '2020-01-01T00:00:00+00:00' WHERE id = 'old'").execute(&e.pool).await.unwrap();
    assert!(list_budgets(&e.pool, None, &since).await.unwrap().is_empty());
    set_budget(&e.pool, here, Some(5.0)).await.unwrap();
    let told: Vec<_> = list_budgets(&e.pool, Some(10.0), &since).await.unwrap().into_iter().map(|b| (b.project_path, b.limit_usd, b.spent_usd)).collect();
    assert_eq!(told, [(None, 10.0, 2.0), (Some(here.to_string()), 5.0, 2.0)]);
    for refused in [0.0, -1.0, f64::NAN] {
        assert!(set_budget(&e.pool, here, Some(refused)).await.is_err());
    }
    set_budget(&e.pool, here, None).await.unwrap();
    assert!(list_budgets(&e.pool, None, &since).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_run_tells_which_files_changed() {
    let e = env("run-files").await;
    std::fs::write(e.dir.join(".gitignore"), "t.db*\nruns\nlogs\n").unwrap();
    std::fs::write(e.dir.join("kept.txt"), "before").unwrap();
    std::fs::write(e.dir.join("old.txt"), "").unwrap();
    let engine = e.engine();
    let id = launch_with(&engine, &e, &pipe(vec![node("a", "shell", "echo longer > kept.txt; mkdir src; echo > src/new.txt; rm old.txt; echo > logs")], vec![]), "no-cli").await;
    end_of(&engine, &id).await;
    // Kept after the end of the run
    let files = within(5, async {
        loop {
            match crate::db::get_run_files(&e.pool, &id).await.unwrap() {
                Some(files) => break files,
                None => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    })
    .await;
    assert_eq!((files.created, files.changed, files.deleted), (vec!["src/new.txt".to_string()], vec!["kept.txt".to_string()], vec!["old.txt".to_string()]));
    assert_eq!(crate::db::get_run_files(&e.pool, "unknown").await.unwrap(), None);
}

#[tokio::test]
async fn ai_steps_know_the_project() {
    let e = env("brief").await;
    let cli = fake_cli(&e, r#"cat >> told; echo "$@" >> options; echo '{"type":"result","is_error":false,"result":"ok"}'"#);
    std::fs::write(e.dir.join("spec.md"), "the spec").unwrap();
    let project = e.dir.to_string_lossy().to_string();
    let brief = serde_json::json!({"instructions": "Write in French.", "documents": [{"path": "spec.md", "about": "the cart"}], "model": "haiku"});
    crate::brief::save(&project, serde_json::from_value(brief).unwrap()).unwrap();
    let set = |mut n: PipelineNode, project: &str| { n.config.insert("project".into(), project.into()); n };
    let mut own = set(node("own", "ai-task", "/review three"), "none");
    own.model = Some("opus".into());
    let p = pipe(vec![node("all", "ai-task", "/review one"), set(node("some", "ai-task", "/review two"), "instructions"), own],
        vec![edge("all", "some", None), edge("some", "own", None)]);
    assert_eq!(go(&e, "r1", &p, &cli, None).await, "success");
    let told = read(&e, "told");
    let (one, rest) = told.split_once("/review two").unwrap();
    let (two, three) = rest.split_once("/review three").unwrap();
    assert!(one.starts_with("/review one") && one.contains("Write in French.") && one.contains("- spec.md: the cart"), "{one}");
    assert!(two.contains("Write in French.") && !two.contains("spec.md") && !three.contains("French"), "{told}");
    let options: Vec<_> = read(&e, "options").lines().map(|l| l.contains("--model haiku")).collect();
    assert_eq!(options, [true, true, false], "its usual model, unless the step has its own");

    // What was told is part of what a resumed step compares
    assert_eq!(go(&e, "r2", &p, &cli, Some("r1")).await, "success");
    assert_eq!(read(&e, "options").lines().count(), 3, "nothing changed: nothing runs again");
    let changed = serde_json::json!({"instructions": "Write in English.", "model": "haiku"});
    crate::brief::save(&project, serde_json::from_value(changed).unwrap()).unwrap();
    assert_eq!(go(&e, "r3", &p, &cli, Some("r1")).await, "success");
    assert!(read(&e, "options").lines().count() > 3 && read(&e, "told").contains("Write in English."));

    std::fs::write(e.dir.join(".claude/worknest.json"), "{").unwrap();
    assert_eq!(go(&e, "r4", &p, &cli, None).await, "failed", "not silently without its instructions");
}

// --- Runs asked for a task ---

/// A pipeline that asks for the text of a task.
fn for_task(script: &str) -> Pipeline {
    Pipeline { variables: [("task".to_string(), String::new())].into(), ..pipe(vec![node("a", "shell", script)], vec![]) }
}
fn asked_for(e: &Env, p: &Pipeline, task: i64, text: &str) -> Request {
    let inputs = [("task".to_string(), text.to_string())].into();
    Request { inputs, how: How { task: Some(task), ..Default::default() }, ..request(e, p) }
}

#[tokio::test]
async fn a_task_is_followed_from_its_run_to_its_result() {
    let e = env("task-run").await;
    let (engine, path) = (e.engine(), e.dir.to_string_lossy().to_string());
    let task = tasks::add(&e.pool, &path, "panier", "").await.unwrap();
    let state = || async { tasks::list(&e.pool, &path).await.unwrap()[0].state };
    let p = for_task("echo \"$task\" >> said; [ -e fixed ] || { touch began; while [ ! -e go ]; do sleep 0.02; done; exit 1; }");
    let id = engine.start(asked_for(&e, &p, task, "panier\n\ndétail")).await.unwrap();
    until(|| e.dir.join("began").exists()).await;
    assert_eq!(state().await, tasks::State::Doing);
    std::fs::write(e.dir.join("go"), "").unwrap();
    ended(&engine, &id).await;
    assert_eq!((state_of(&e, &id).await.as_str(), state().await), ("failed", tasks::State::Doing));

    // Going on with it is still work on the task, with the same text
    std::fs::write(e.dir.join("fixed"), "").unwrap();
    let again = engine.resume(&id, None, "no-cli".into(), path.clone()).await.unwrap();
    ended(&engine, &again).await;
    assert_eq!((state_of(&e, &again).await.as_str(), state().await), ("success", tasks::State::Review));
    assert_eq!(read(&e, "said"), "panier\n\ndétail\n".repeat(2));
    assert_eq!(tasks::runs(&e.pool, &path, task).await.unwrap().len(), 2);

    tasks::remove(&e.pool, &path, task).await.unwrap();
    let refused = engine.start(asked_for(&e, &p, task, "x")).await.unwrap_err();
    assert!(refused.contains("no longer exists"), "{refused}");
}

#[tokio::test]
async fn what_a_user_wrote_in_a_task_is_never_run_without_asking() {
    let e = env("task-hostile").await;
    let engine = e.engine();
    let task = tasks::add(&e.pool, &e.dir.to_string_lossy(), "piège", "").await.unwrap();
    let text = "x\"; touch INJECTED; $(touch INJECTED) `touch INJECTED`";
    let id = engine.start(asked_for(&e, &for_task("echo \"$task\" > said"), task, text)).await.unwrap();
    ended(&engine, &id).await;
    assert_eq!((read(&e, "said").trim_end(), e.dir.join("INJECTED").exists()), (text, false));

    // The author wrote it to run a command: the user has to see which one
    let id = engine.start(asked_for(&e, &for_task("eval \"$task\""), task, "touch INJECTED")).await.unwrap();
    within(10, async {
        while engine.live().await.iter().all(|v| v.questions.is_empty()) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(!e.dir.join("INJECTED").exists());
    engine.cancel(&id).await.unwrap();
    ended(&engine, &id).await;
    assert!(!e.dir.join("INJECTED").exists());
}

#[tokio::test]
async fn another_service_answers_an_llm_step() {
    use crate::providers::chat::tests::{server, stream};
    let e = env("llm-service").await;
    let answer = r#"{"kind": "un été", "urgent": true}"#;
    let (address, got) = server(vec![stream(&[&answer[..12], &answer[12..]], "stop")]).await;
    let (services, _) = crate::providers::tests::for_tests(e.dir.clone());
    services.save(crate::providers::Draft { name: "Local".into(), address, ..Default::default() }).await.unwrap();
    let mut ask = node("ask", "llm", "Quel genre ?");
    ask.model = Some("local/qwen3:8b".into());
    ask.config.insert("answer".into(), serde_json::json!([{"name": "kind"}, {"name": "urgent", "type": "boolean"}]));
    let p = pipe(vec![ask, node("say", "shell", "echo {output.ask.kind}, {output.ask.urgent} > said")], vec![edge("ask", "say", None)]);
    assert_eq!(run(&e, &p).await, "success");
    assert_eq!(read(&e, "said"), "un été, true\n");
    let sent = got.lock().unwrap()[0].clone();
    assert!(sent.contains("qwen3:8b") && !sent.contains("local/") && sent.contains("Quel genre ?"), "{sent}");
    let (model, cost): (String, Option<f64>) = sqlx::query_as("SELECT model, cost_usd FROM model_costs").fetch_one(&e.pool).await.unwrap();
    assert_eq!((model.as_str(), cost), ("local/qwen3:8b", None));
}

#[tokio::test]
async fn what_this_computer_cannot_use_is_said() {
    let e = env("services-off").await;
    let (services, _) = crate::providers::tests::for_tests(e.dir.clone());
    services.turn("claude-code", false).unwrap();
    services.turn("claude", false).unwrap();
    let mut lost = node("lost", "llm", "x");
    lost.model = Some("lost/m".into());
    for (i, (step, says)) in [(node("a", "ai-task", "x"), "Claude Code is turned off"), (node("b", "llm", "x"), "The Claude API is turned off"), (lost, "no service 'lost'")].into_iter().enumerate() {
        let id = step.id.clone();
        assert_eq!(go(&e, &format!("r{i}"), &pipe(vec![step], vec![]), "no-cli", None).await, "failed");
        let output = e.run.lock().await.as_ref().unwrap().state.node_results[&id].output.clone();
        assert!(output.contains(says), "{output}");
    }
    let mut half = node("half", "llm", "x");
    half.model = Some("local/".into());
    assert!(crate::nodes::check(&pipe(vec![half], vec![]), "").unwrap_err().contains("not complete"));
}
