import type { RunRow, RunStepRow, Work } from "../types/run";

/** One execution of a step, placed in the time of its run. */
export interface TimelineRow {
  step: RunStepRow;
  name: string;
  /** Loops and called pipelines it is in. */
  depth: number;
  /** From 0, the start of the run, to 1, its end. */
  from: number;
  to: number;
  ms: number;
}

const time = (iso: string | null) => (iso ? new Date(iso).getTime() : NaN);

/** `loop[2]/step`: the third turn. */
function turnOf(key: string | null): number | null {
  const turn = key?.match(/\[(\d+)\]\/[^/]*$/);
  return turn ? Number(turn[1]) + 1 : null;
}

export function stepName(step: RunStepRow): string {
  const turn = turnOf(step.step_key);
  return `${step.node_name || step.node_id}${turn ? ` (turn ${turn})` : ""}`;
}

const depthOf = (step: RunStepRow) => (step.step_key?.match(/\//g) ?? []).length;

/** A group is recorded after what it contains, but starts before it. */
const inOrder = (a: RunStepRow, b: RunStepRow) =>
  (time(a.started_at) || 0) - (time(b.started_at) || 0) || depthOf(a) - depthOf(b) || a.id - b.id;

/** The steps that did something, in the order in which they started. `now`: for a run that is not over. */
export function timeline(run: RunRow, steps: RunStepRow[], now = Date.now()): TimelineRow[] {
  const timed = steps.filter((s) => s.status !== "Skipped" && !Number.isNaN(time(s.started_at)));
  const ends = timed.map((s) => time(s.finished_at)).filter((t) => !Number.isNaN(t));
  const start = Math.min(time(run.started_at), ...timed.map((s) => time(s.started_at)));
  const end = Math.max(run.finished_at ? time(run.finished_at) : now, ...ends, start + 1);
  const at = (t: number) => (t - start) / (end - start);
  const rows = timed.map((step) => {
    const from = time(step.started_at);
    const to = step.finished_at ? time(step.finished_at) : end;
    return { step, name: stepName(step), depth: depthOf(step), from: at(from), to: at(Math.max(from, to)), ms: Math.max(0, to - from) };
  });
  return rows.sort((a, b) => inOrder(a.step, b.step));
}

export interface StepPair {
  key: string;
  name: string;
  before: RunStepRow | null;
  after: RunStepRow | null;
  /** Of their results. `null`: one of them is missing. */
  same: boolean | null;
}

/** The same steps in two runs. One that ran several times counts by its last result. */
export function pairSteps(before: RunStepRow[], after: RunStepRow[]): StepPair[] {
  const byKey = (steps: RunStepRow[]) => {
    const last = new Map(steps.filter((s) => s.status !== "Skipped").map((s) => [s.step_key ?? s.node_id, s]));
    return new Map([...last].sort(([, a], [, b]) => inOrder(a, b)));
  };
  const [old, recent] = [byKey(before), byKey(after)];
  return [...new Set([...recent.keys(), ...old.keys()])].map((key) => {
    const [a, b] = [old.get(key) ?? null, recent.get(key) ?? null];
    const known = a?.log_output != null && b?.log_output != null;
    return { key, name: stepName((b ?? a)!), before: a, after: b, same: known ? a!.log_output === b!.log_output && a!.status === b!.status : null };
  });
}

const WRITES = ["Edit", "MultiEdit", "Write", "NotebookEdit"];

/** Which agents wrote each file, as far as they said so. */
export function writers(agents: Record<string, Work>, name: (stepId: string) => string): Map<string, string[]> {
  const found = new Map<string, string[]>();
  for (const [id, work] of Object.entries(agents)) {
    for (const tool of work.tools) {
      if (!WRITES.includes(tool.name) || tool.failed) continue;
      const names = found.get(tool.target) ?? [];
      if (!names.includes(name(id))) found.set(tool.target, [...names, name(id)]);
    }
  }
  return found;
}
