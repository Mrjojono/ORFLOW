//! End-to-end tests of the execution engine: real loop, real processes, fake Claude CLI.
//!
//! Every test asserts the behaviour we WANT. Tests of bugs listed in `docs/audit/` carry
//! `#[should_panic(expected = "BUG <id>")]`: they pass while the bug exists and start
//! failing once it is fixed. Fixing a bug therefore means deleting that attribute.

use super::*;
use crate::pipeline_engine::{save_pipeline, Pipeline, PipelineEdge, PipelineNode, Position};
use std::path::PathBuf;
use std::time::Duration;

fn node(id: &str, ty: &str, ins: &str) -> PipelineNode {
    PipelineNode {
        id: id.into(), name: id.into(), node_type: ty.into(), instructions: ins.into(),
        agent: None, inputs: vec![], outputs: vec![], retry: None, timeout: None,
        children: None, pipeline_ref: None, requires_tools: vec![], model: None, cache: false,
        loop_separator: None, max_iterations: None, loop_timeout: None, loop_model: None,
        position: Position { x: 0.0, y: 0.0 },
    }
}
fn edge(f: &str, t: &str, c: Option<&str>) -> PipelineEdge {
    PipelineEdge { id: format!("{f}-{t}"), from: f.into(), to: t.into(), condition: c.map(|s| s.into()) }
}
fn pipe(nodes: Vec<PipelineNode>, edges: Vec<PipelineEdge>) -> Pipeline {
    Pipeline { id: None, format: 1, name: "main".into(), description: "".into(), version: "1".into(), variables: HashMap::new(),
        nodes, edges, shared_session: false, default_model: None, max_cost_usd: None }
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
struct Env { dir: PathBuf, app: tauri::App<tauri::test::MockRuntime>, pool: SqlitePool, run: ActiveRunHandle }
async fn env(name: &str) -> Env {
    let dir = temp_dir(name);
    let app = tauri::test::mock_app();
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1)
        .connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display())).await.unwrap();
    crate::db::run_migrations(&pool).await.unwrap();
    Env { dir, app, pool, run: Arc::new(Mutex::new(None)) }
}
/// Runs `p` as run `id`, reusing the steps of run `resumed`.
async fn go(e: &Env, id: &str, p: &Pipeline, cli: &str, resumed: Option<&str>) -> String {
    let new = crate::db::NewRun { id, pipeline_name: "main", ..Default::default() };
    crate::db::insert_run(&e.pool, &new).await.unwrap();
    let prior = match resumed {
        Some(id) => runner::prior_steps(crate::db::get_run_steps(&e.pool, id).await.unwrap()),
        None => HashMap::new(),
    };
    let (cancel_tx, cancel) = tokio::sync::watch::channel(false);
    *e.run.lock().await = Some(ActiveRun {
        state: RunState { run_id: id.into(), pipeline_name: "main".into(), status: "running".into(),
            node_results: HashMap::new(), current_node: None, total_cost_usd: 0.0 },
        approvals: HashMap::new(), cancel_tx });
    let run = Arc::new(Run { app: e.app.handle().clone(), pool: e.pool.clone(), id: id.into(), cli_path: cli.into(),
        project_path: e.dir.to_str().unwrap().into(), active: e.run.clone(), cancel, prior });
    runner::run_pipeline(run, p.clone(), HashMap::new()).await
}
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
        let approvals = &mut slot.as_mut().unwrap().approvals;
        assert_eq!(approvals.len(), 2);
        approvals.remove("g1").unwrap().send(true).unwrap();
        approvals.remove("g2").unwrap().send(false).unwrap();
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
    n.retry = Some(crate::pipeline_engine::RetryPolicy { max: 3, delay: 0 });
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
prompt="${@: -1}"; echo "$prompt" | head -1 | tr '\n' ' ' >> calls
while [ $# -gt 1 ]; do case "$1" in --resume) echo -n "resume=$2 " >> calls;; --fork-session|--continue) echo -n "$1 " >> calls;; esac; shift; done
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
    n.retry = Some(crate::pipeline_engine::RetryPolicy { max: 2, delay: 30 });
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
    e.app.manage(Mutex::new(ExecutorState { active_run: e.run.clone() }));
    let app = e.app.handle().clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        interrupt(&app).await;
    });
    let p = pipe(vec![node("a", "shell", "sleep 20"), says("ko")], vec![edge("a", "ko", Some("failure"))]);
    assert_eq!(within(4, run(&e, &p)).await, "interrupted");
    assert_eq!(read(&e, "out"), "");
}

#[tokio::test]
async fn a_run_cut_short_is_marked_as_interrupted() {
    let e = env("interrupted").await;
    let new = crate::db::NewRun { id: "old", ..Default::default() };
    crate::db::insert_run(&e.pool, &new).await.unwrap();
    assert_eq!(crate::db::mark_interrupted_runs(&e.pool).await.unwrap(), 1);
    assert_eq!(crate::db::get_run(&e.pool, "old").await.unwrap().unwrap().status, "interrupted");
}

// --- Known bugs: security and data ---

#[tokio::test]
#[should_panic(expected = "BUG S2")]
async fn upstream_output_is_never_executed() {
    let e = env("s2").await;
    let p = pipe(
        vec![node("a", "shell", "echo \"x'; echo INJECTED > marker; echo 'y\""), node("b", "shell", "echo '{output.a}'")],
        vec![edge("a", "b", Some("success"))],
    );
    run(&e, &p).await;
    assert_eq!(read(&e, "marker"), "", "BUG S2: upstream output ran as a command");
}

#[test]
#[should_panic(expected = "BUG S1")]
fn secrets_can_be_read_back() {
    let entry = || keyring::Entry::new("agentflow-test", "probe").unwrap();
    entry().set_password("v").unwrap();
    let got = entry().get_password().ok();
    let _ = entry().delete_credential();
    assert_eq!(got.as_deref(), Some("v"), "BUG S1: secret silently dropped");
}

#[test]
fn agents_with_accented_descriptions_are_listed() {
    let dir = temp_dir("m3-agents");
    std::fs::create_dir_all(dir.join(".claude/agents")).unwrap();
    std::fs::write(dir.join(".claude/agents/x.md"), format!("a{}", "é".repeat(100))).unwrap();
    let path = dir.to_string_lossy().to_string();
    let listed = std::panic::catch_unwind(|| crate::agent_manager::list_agents(path));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(listed.is_ok(), "BUG M3: listing agents panicked");
}

#[tokio::test]
async fn usage_statistics_can_be_read_after_a_run() {
    let e = env("usage").await;
    let cli = fake_cli(&e, r#"echo '{"type":"result","result":"ok","total_cost_usd":0.25,"session_id":"s"}'"#);
    let p = pipe(vec![node("a", "ai-task", "hello"), node("b", "shell", "echo hi")], vec![edge("a", "b", None)]);
    assert_eq!(go(&e, "r1", &p, &cli, None).await, "success");
    crate::db::invalidate_usage_stats_cache();
    let stats = crate::db::get_usage_stats(&e.pool).await.unwrap();
    assert_eq!((stats.total_ai_steps, stats.total_cost_usd), (1, 0.25));
}
