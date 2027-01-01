import { describe, expect, it } from "vitest";
import { agentsOf, countBusy, doing, agentStep } from "./agents";
import type { LiveRun } from "../stores/runStore";
import type { NodeResult, NodeStatus, ToolUse, Work } from "../types/run";

const work = (changes: Partial<Work> = {}): Work => ({ agent: null, model: null, task: "", tools: [], tool_count: 0, read: 0, ...changes });
const tool = (name: string, target: string, finished_at: string | null = null): ToolUse =>
  ({ id: name, name, target, started_at: "1", finished_at, failed: false });
const result = (id: string, status: NodeStatus, at: string): NodeResult =>
  ({ node_id: id, status, exit_code: null, output: "", started_at: at, finished_at: status === "Running" ? null : at, attempt: 1, cost_usd: null });

function run(steps: [string, NodeStatus, string][], agents: Record<string, Work>, asking: string[] = []): LiveRun {
  return {
    state: {
      run_id: "r", pipeline_name: "p", status: "running", current_node: null, total_cost_usd: 0,
      node_results: Object.fromEntries(steps.map(([id, status, at]) => [id, result(id, status, at)])),
    },
    logs: {}, agents, answered: null, loopCostSnapshot: {},
    questions: asking.map((node_id) => ({ run_id: "r", request_id: node_id, node_id, name: node_id })),
  };
}

describe("agents of a run", () => {
  const all = run(
    [["old", "Success", "1"], ["b", "Running", "5"], ["a", "Running", "4"], ["bad", "Failed", "3"], ["sh", "Running", "2"]],
    { old: work(), a: work(), b: work(), bad: work() },
    ["b"],
  );

  it("shows those at work first, then the last that ended", () => {
    const { shown, more } = agentsOf(all, 1);
    expect(shown.map((s) => `${s.id} ${s.status}`)).toEqual(["a running", "b waiting", "bad failed"]);
    expect(more).toBe(1);
  });

  it("counts only the agents at work", () => {
    expect(countBusy([all, run([], {})])).toBe(2);
  });

  it("says what each one does", () => {
    const at = (w: Work, status: NodeStatus = "Running") => doing(agentStep(run([["a", status, "1"]], { a: w }), "a")!);
    expect(at(work())).toBe("Thinking…");
    expect(at(work({ tools: [tool("Read", "a.ts", "2"), tool("Bash", "npm test"), tool("Read", "b.ts", "3")] }))).toBe("Bash npm test");
    expect(at(work({ tools: [tool("TodoRead", "")] }))).toBe("TodoRead");
    expect(at(work({ tools: [tool("Bash", "npm test")] }), "Cancelled")).toBe("Stopped");
  });

  it("is not about the other steps", () => {
    expect(agentStep(all, "sh")).toBeUndefined();
  });
});
