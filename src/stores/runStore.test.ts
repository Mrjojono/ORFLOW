// What the interface shows of a run, with several approvals at once.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovalRequest, NodeResult, RunState } from "../types/run";
import { canResume } from "../types/run";

const respondToApproval = vi.fn(async () => {});
vi.mock("../lib/tauri", () => ({ respondToApproval, listRunHistory: async () => [] }));
const { useRunStore } = await import("./runStore");
const store = () => useRunStore.getState();

const request = (id: string): ApprovalRequest => ({ run_id: "r1", request_id: `l[0]/${id}`, node_id: id, name: id });
const result = (node_id: string, status: NodeResult["status"]): NodeResult => ({
  node_id, status, exit_code: null, output: "", started_at: null, finished_at: null, attempt: 1, cost_usd: null,
});
const state = (status: string): RunState => ({
  run_id: "r1", pipeline_name: "p", status, node_results: {}, current_node: null, total_cost_usd: 0,
});

beforeEach(() => {
  respondToApproval.mockClear();
  useRunStore.setState({ approvalRequests: [], runHistory: [] });
  store().handleRunUpdate(state("running"));
});

describe("approvals", () => {
  it("answers the one that was clicked and keeps the other", async () => {
    store().handleApprovalRequest(request("a"));
    store().handleApprovalRequest(request("b"));
    await store().respondToApproval(store().approvalRequests[1], true);
    expect(respondToApproval).toHaveBeenCalledWith("r1", "l[0]/b", true);
    expect(store().approvalRequests.map((r) => r.node_id)).toEqual(["a"]);
  });

  it("removes a question that timed out", () => {
    store().handleApprovalRequest(request("a"));
    store().handleRunDelta({ run_id: "r1", node_result: result("a", "Running") });
    expect(store().approvalRequests).toHaveLength(1);
    store().handleRunDelta({ run_id: "r1", node_result: result("a", "Failed") });
    expect(store().approvalRequests).toHaveLength(0);
  });

  it("removes every question when the run ends, and records it once", () => {
    store().handleApprovalRequest(request("a"));
    store().handleRunUpdate(state("budget_exceeded"));
    expect(store().approvalRequests).toHaveLength(0);
    expect(store().running).toBe(false);
    expect(store().runHistory).toHaveLength(1);
  });
});

it("lets the user resume whatever stopped before its end", () => {
  const statuses = ["running", "success", "failed", "cancelled", "budget_exceeded", "interrupted"];
  expect(statuses.filter(canResume)).toEqual(["failed", "cancelled", "budget_exceeded", "interrupted"]);
});
