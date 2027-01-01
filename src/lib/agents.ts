import type { LiveRun } from "../stores/runStore";
import type { NodeResult, ToolUse, Work } from "../types/run";

/** A step done by an AI, in a run. */
export interface AgentStep {
  id: string;
  work: Work;
  result: NodeResult | undefined;
  /** `waiting`: for the user. */
  status: "running" | "waiting" | "success" | "failed" | "cancelled";
}

export function agentStep(run: LiveRun, id: string): AgentStep | undefined {
  const work = run.agents[id];
  if (!work) return undefined;
  const result = run.state.node_results[id];
  const asks = run.questions.some((q) => q.node_id === id);
  const ended = { Success: "success", Failed: "failed", Cancelled: "cancelled", Skipped: "cancelled" } as const;
  const status = asks ? "waiting" : result && result.status in ended ? ended[result.status as keyof typeof ended] : "running";
  return { id, work, result, status };
}

const isBusy = (step: AgentStep) => step.status === "running" || step.status === "waiting";

/** The agents of a run: those at work, then the last that ended. `more`: how many are left out. */
export function agentsOf(run: LiveRun, ended = 3): { shown: AgentStep[]; more: number } {
  const all = Object.keys(run.agents).flatMap((id) => agentStep(run, id) ?? []);
  const byStart = (a: AgentStep, b: AgentStep) => (a.result?.started_at ?? "").localeCompare(b.result?.started_at ?? "");
  const over = all.filter((step) => !isBusy(step)).sort((a, b) => (b.result?.finished_at ?? "").localeCompare(a.result?.finished_at ?? ""));
  return { shown: [...all.filter(isBusy).sort(byStart), ...over.slice(0, ended)], more: Math.max(0, over.length - ended) };
}

export const countBusy = (runs: LiveRun[]) =>
  runs.reduce((sum, run) => sum + Object.keys(run.agents).filter((id) => isBusy(agentStep(run, id)!)).length, 0);

const isOpen = (tool: ToolUse) => !tool.finished_at;

/** What it does right now, in a few words. */
export function doing({ work, status }: AgentStep): string {
  if (status === "waiting") return "Waiting for your answer";
  if (status === "success") return "Done";
  if (status === "failed") return "Failed";
  if (status === "cancelled") return "Stopped";
  const tool = work.tools.filter(isOpen).pop();
  return tool ? `${tool.name} ${tool.target}`.trim() : "Thinking…";
}
