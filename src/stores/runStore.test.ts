// What the interface knows of the runs, with several of them and several questions at once.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovalRequest, NodeResult, RunState, RunView } from "../types/run";
import { canResume } from "../types/run";

const respondToApproval = vi.fn(async () => {});
let live: () => Promise<RunView[]> = async () => [];
vi.mock("../lib/tauri", () => ({ respondToApproval, listRunHistory: async () => [], listLiveRuns: () => live() }));
const { inProgress, pipelineKey, receive, restoreRuns, useRunStore } = await import("./runStore");
const store = () => useRunStore.getState();
const run = (id = "r1") => store().runs[id];

const request = (id: string, run_id = "r1"): ApprovalRequest => ({ run_id, request_id: `l[0]/${id}`, node_id: id, name: id });
const result = (node_id: string, status: NodeResult["status"]): NodeResult => ({
  node_id, status, exit_code: null, output: "", started_at: null, finished_at: null, attempt: 1, cost_usd: null,
});
const state = (status: string, more: Partial<RunState> = {}): RunState => ({
  run_id: "r1", pipeline_name: "p", status, node_results: {}, current_node: null, total_cost_usd: 0, ...more,
});

beforeEach(() => {
  vi.useFakeTimers();
  respondToApproval.mockClear();
  useRunStore.setState({ runs: {}, shown: {} });
  store().handleRunUpdate(state("running"));
});

describe("approvals", () => {
  it("answers the one that was clicked and keeps the others", async () => {
    store().handleRunUpdate(state("running", { run_id: "r2", project_path: "/B" }));
    store().handleApprovalRequest(request("a"));
    store().handleApprovalRequest(request("b"));
    store().handleApprovalRequest(request("b", "r2"));
    await store().respondToApproval(run().questions[1], true, "looks good");
    expect(respondToApproval).toHaveBeenCalledWith("r1", "l[0]/b", true, "looks good");
    expect(run().questions.map((r) => r.node_id)).toEqual(["a"]);
    expect(run("r2").questions.map((r) => r.node_id)).toEqual(["b"]);
    expect([run().answered, run("r2").answered]).toEqual(["approved", null]);
  });

  it("removes a question that timed out", () => {
    store().handleApprovalRequest(request("a"));
    store().handleRunDelta({ run_id: "r1", node_result: result("a", "Running") });
    expect(run().questions).toHaveLength(1);
    store().handleRunDelta({ run_id: "r1", node_result: result("a", "Failed") });
    expect(run().questions).toHaveLength(0);
  });

  it("removes every question when the run ends", () => {
    store().handleApprovalRequest(request("a"));
    store().handleRunUpdate(state("budget_exceeded"));
    expect(run().questions).toHaveLength(0);
    expect(inProgress(run())).toBe(false);
  });
});

describe("several runs at once", () => {
  it("keeps apart the steps and logs of the same pipeline in two projects", () => {
    store().handleRunUpdate(state("running", { run_id: "r2", project_path: "/B" }));
    receive({ name: "run-update-delta", payload: { run_id: "r1", node_result: result("a", "Success") } });
    receive({ name: "node-log", payload: { run_id: "r2", node_id: "a", line: "from B" } });
    vi.advanceTimersByTime(200);
    expect(run().state.node_results.a.status).toBe("Success");
    expect(run("r2").state.node_results).toEqual({});
    expect([run().logs, run("r2").logs]).toEqual([{}, { a: ["from B"] }]);
    expect(store().shown).toEqual({ [pipelineKey(null, { name: "p" })]: "r1", [pipelineKey("/B", { name: "p" })]: "r2" });
  });

  it("shows the one that runs, not the one behind it", () => {
    const shown = () => Object.values(store().shown);
    store().handleRunUpdate(state("queued", { run_id: "r2" }));
    expect(shown()).toEqual(["r1"]);
    store().handleRunUpdate(state("success"));
    store().handleRunUpdate(state("running", { run_id: "r2" }));
    expect(shown()).toEqual(["r2"]);
    expect(run()).toBeUndefined();
  });
});

describe("a window that was reloaded", () => {
  const view = (seq: number): RunView => ({ state: state("running", { run_id: "r3" }), logs: { a: ["one"] }, agents: {}, questions: [request("q", "r3")], seq });

  it("finds the runs again, without losing nor repeating anything", async () => {
    let answer: (views: RunView[]) => void = () => {};
    live = () => new Promise((r) => (answer = r));
    const restored = restoreRuns(Promise.resolve());
    await vi.advanceTimersByTimeAsync(1);
    const log = (line: string, seq: number, run_id = "r3") => receive({ name: "node-log", payload: { run_id, node_id: "a", line, seq } });
    log("one", 7);
    log("two", 8);
    receive({ name: "run-update", payload: state("running", { run_id: "new", pipeline_name: "n", seq: 1 }) });
    log("hello", 2, "new");
    expect(run("r3")).toBeUndefined();
    answer([view(7)]);
    await restored;
    log("three", 9);
    vi.advanceTimersByTime(200);
    expect(run("r3").logs.a).toEqual(["one", "two", "three"]);
    expect(run("r3").questions).toHaveLength(1);
    expect(run("new").logs.a).toEqual(["hello"]);
  });

  it("goes on when nothing can be found", async () => {
    live = () => Promise.reject("Database not available");
    await restoreRuns(Promise.resolve());
    receive({ name: "run-update", payload: state("success") });
    expect(run().state.status).toBe("success");
  });
});

it("lets the user resume whatever stopped before its end", () => {
  const statuses = ["queued", "running", "success", "failed", "cancelled", "budget_exceeded", "interrupted"];
  expect(statuses.filter(canResume)).toEqual(["failed", "cancelled", "budget_exceeded", "interrupted"]);
});

describe("agents", () => {
  const work = (read: number) => ({ agent: "reviewer", model: null, task: "look", tools: [], tool_count: 0, read });

  it("keeps the last state of each one, and ignores runs it does not know", async () => {
    store().handleRunUpdate(state("running", { run_id: "r5" }));
    for (const [run_id, node_id, read] of [["r5", "a", 1], ["r5", "b", 2], ["r5", "a", 3], ["unknown", "a", 4]] as const) {
      receive({ name: "agent-update", payload: { run_id, node_id, work: work(read) } });
    }
    await vi.advanceTimersByTimeAsync(20);
    expect(run("r5")?.agents).toEqual({ a: work(3), b: work(2) });
    expect(run("unknown")).toBeUndefined();
  });

  it("replaces a question that is asked again", () => {
    store().handleRunUpdate(state("running", { run_id: "r5" }));
    store().handleApprovalRequest(request("q", "r5"));
    store().handleApprovalRequest({ ...request("q", "r5"), name: "again" });
    expect(run("r5")?.questions.map((q) => q.name)).toEqual(["again"]);
  });
});
