//! End-to-end tests of the execution engine: real loop, real processes, fake Claude CLI.
//!
//! Every test asserts the behaviour we WANT. Tests of bugs listed in `docs/audit/` carry
//! `#[should_panic(expected = "BUG <id>")]`: they pass while the bug exists and start
//! failing once it is fixed. Fixing a bug therefore means deleting that attribute.

use super::*;
use crate::pipeline_engine::{write_pipeline, Pipeline, PipelineEdge, PipelineNode, Position};
use std::path::PathBuf;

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
    Pipeline { name: "main".into(), description: "".into(), version: "1".into(), variables: HashMap::new(),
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
struct Env { dir: PathBuf, app: tauri::App<tauri::test::MockRuntime>, pool: SqlitePool, run: ActiveRunHandle,
    rx: tokio::sync::watch::Receiver<bool> }
async fn env(name: &str) -> Env {
    let dir = temp_dir(name);
    let app = tauri::test::mock_app();
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1)
        .connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display())).await.unwrap();
    crate::db::run_migrations(&pool).await.unwrap();
    crate::db::insert_run(&pool, "r1", "main", "running", None, None, "h").await.unwrap();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let run = Arc::new(Mutex::new(Some(ActiveRun {
        state: RunState { run_id: "r1".into(), pipeline_name: "main".into(), status: "running".into(),
            node_results: HashMap::new(), current_node: None, total_cost_usd: 0.0 },
        cancelled: false, approval_tx: None, cancel_tx: tx })));
    Env { dir, app, pool, run, rx }
}
async fn go(e: &Env, p: &Pipeline, cli: &str, prior: HashMap<String, NodeResult>, hashes: HashMap<String, String>) -> String {
    run_pipeline_loop(e.app.handle(), &e.pool, "r1", p, &HashMap::new(), cli, e.dir.to_str().unwrap(),
        &e.run, &e.rx, prior, HashMap::new(), hashes, &HashSet::new()).await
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
    go(e, p, "no-cli", HashMap::new(), HashMap::new()).await
}
async fn status_of(e: &Env, id: &str) -> Option<NodeStatus> {
    e.run.lock().await.as_ref().unwrap().state.node_results.get(id).map(|r| r.status.clone())
}
fn cancel_after(e: &Env, ms: u64) {
    let run = e.run.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        let mut guard = run.lock().await;
        let r = guard.as_mut().unwrap();
        r.cancelled = true;
        let _ = r.cancel_tx.send(true);
    });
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

// --- Known bugs: execution ---

#[tokio::test]
#[should_panic(expected = "BUG M1")]
async fn parallel_children_run_once() {
    let e = env("m1-parallel").await;
    let mut g = node("g", "parallel", "");
    g.children = Some(vec!["c1".into(), "c2".into()]);
    let p = pipe(vec![g, node("c1", "shell", "echo c1 >> out"), node("c2", "shell", "echo c2 >> out")], vec![]);
    run(&e, &p).await;
    let out = read(&e, "out");
    let mut lines: Vec<_> = out.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["c1", "c2"], "BUG M1: parallel children ran twice");
}

#[tokio::test]
#[should_panic(expected = "BUG M1")]
async fn loop_children_run_once_per_item() {
    let e = env("m1-loop").await;
    let mut g = node("g", "loop", "a\nb");
    g.children = Some(vec!["c1".into()]);
    let p = pipe(vec![g, node("c1", "shell", "echo \"[$LOOP_ITEM]\" >> out")], vec![]);
    run(&e, &p).await;
    assert_eq!(read(&e, "out"), "[a]\n[b]\n", "BUG M1: extra run outside the loop");
}

#[tokio::test]
#[should_panic(expected = "BUG M2")]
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
#[should_panic(expected = "BUG M3")]
async fn long_accented_output_reaches_the_next_ai_node() {
    let e = env("m3").await;
    let cli = fake_cli(&e, r#"echo ran >> out; echo '{"type":"result","result":"ok","total_cost_usd":0.1}'"#);
    // The trailing "z" puts the 4096-byte cut in the middle of an "é".
    let p = pipe(
        vec![node("a", "shell", "printf 'é%.0s' $(seq 3000); printf z"), node("b", "ai-task", "resume")],
        vec![edge("a", "b", Some("success"))],
    );
    let status = go(&e, &p, &cli, HashMap::new(), HashMap::new()).await;
    let b = status_of(&e, "b").await;
    assert!(
        status == "success" && b == Some(NodeStatus::Success),
        "BUG M3: run is '{status}' while node b is {b:?}"
    );
}

#[tokio::test]
#[should_panic(expected = "BUG M4")]
async fn cancel_works_while_waiting_for_approval() {
    let e = env("m4").await;
    cancel_after(&e, 200);
    let p = pipe(vec![node("gate", "approval-gate", "")], vec![]);
    let r = tokio::time::timeout(Duration::from_secs(2), run(&e, &p)).await;
    assert_eq!(r.ok().as_deref(), Some("cancelled"), "BUG M4: approval ignores cancel");
}

#[tokio::test]
#[should_panic(expected = "BUG M5")]
async fn approving_one_gate_does_not_reject_the_other() {
    let e = env("m5").await;
    let active = e.run.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut guard = active.lock().await;
        let _ = guard.as_mut().unwrap().approval_tx.take().unwrap().send(true);
    });
    let p = pipe(vec![node("g1", "approval-gate", ""), node("g2", "approval-gate", "")], vec![]);
    let _ = tokio::time::timeout(Duration::from_secs(2), run(&e, &p)).await;
    let states = [status_of(&e, "g1").await, status_of(&e, "g2").await];
    assert!(!states.contains(&Some(NodeStatus::Failed)), "BUG M5: a gate failed by itself: {states:?}");
}

#[tokio::test]
#[should_panic(expected = "BUG M6")]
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
#[should_panic(expected = "BUG M7")]
async fn resume_passes_previous_outputs_downstream() {
    let e = env("m7").await;
    let a = node("a", "shell", "echo VALUE");
    let hashes = HashMap::from([("a".to_string(), hash_instructions(&a.instructions))]);
    let prior = HashMap::from([(
        "a".to_string(),
        NodeResult {
            node_id: "a".into(), status: NodeStatus::Success, exit_code: Some(0), output: "VALUE".into(),
            started_at: None, finished_at: None, attempt: 1, cost_usd: None,
        },
    )]);
    let p = pipe(vec![a, node("b", "shell", "echo \"got:{output.a}\" > out")], vec![edge("a", "b", Some("success"))]);
    go(&e, &p, "no-cli", prior, hashes).await;
    assert_eq!(read(&e, "out").trim(), "got:VALUE", "BUG M7: previous output lost on resume");
}

#[tokio::test]
#[should_panic(expected = "BUG M8")]
async fn sub_pipeline_cost_is_counted_once() {
    let e = env("m8").await;
    let cli = fake_cli(&e, r#"echo '{"type":"result","result":"ok","total_cost_usd":0.10}'"#);
    let mut sub = pipe(vec![node("s1", "ai-task", "hi")], vec![]);
    sub.name = "sub".into();
    write_pipeline(e.dir.to_string_lossy().into(), sub).unwrap();
    let mut n = node("n", "sub-pipeline", "");
    n.pipeline_ref = Some("sub".into());
    go(&e, &pipe(vec![n], vec![]), &cli, HashMap::new(), HashMap::new()).await;
    let total = e.run.lock().await.as_ref().unwrap().state.total_cost_usd;
    assert!((total - 0.10).abs() < 1e-9, "BUG M8: one $0.10 call counted as ${total}");
}

#[tokio::test]
#[should_panic(expected = "BUG M11-skip")]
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
#[should_panic(expected = "BUG M11-leak")]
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
#[should_panic(expected = "BUG M3")]
fn agents_with_accented_descriptions_are_listed() {
    let dir = temp_dir("m3-agents");
    std::fs::create_dir_all(dir.join(".claude/agents")).unwrap();
    std::fs::write(dir.join(".claude/agents/x.md"), format!("a{}", "é".repeat(100))).unwrap();
    let path = dir.to_string_lossy().to_string();
    let listed = std::panic::catch_unwind(|| crate::agent_manager::list_agents(path));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(listed.is_ok(), "BUG M3: listing agents panicked");
}

#[test]
#[should_panic(expected = "BUG D4")]
fn two_names_never_share_a_file() {
    let dir = temp_dir("d4");
    let save = |name: &str| {
        let mut p = pipe(vec![], vec![]);
        p.name = name.into();
        write_pipeline(dir.to_string_lossy().into(), p)
    };
    let (first, second) = (save("a b"), save("a.b"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(first, second, "BUG D4: second workflow overwrote the first");
}
