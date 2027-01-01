import { describe, expect, it } from "vitest";
import type { Budget, RunRow, RunStepRow, Work } from "../types/run";
import { describeBudget, levelOf, newAlerts, type Told } from "./budgets";
import { startOf } from "./period";
import { pairSteps, timeline, writers } from "./runDetails";

const at = (s: number) => new Date(Date.UTC(2027, 0, 1, 10, 0, s)).toISOString();
const step = (id: number, key: string, from: number | null, to: number | null, more: Partial<RunStepRow> = {}) =>
  ({ id, step_key: key, node_id: key, node_name: key.split("/").pop(), started_at: from === null ? null : at(from), finished_at: to === null ? null : at(to), status: "Success", log_output: "ok", ...more }) as RunStepRow;
const run = (to: number | null) => ({ started_at: at(0), finished_at: to === null ? null : at(to) }) as RunRow;

describe("the timeline of a run", () => {
  it("places each step in the time of the run, a group before what it contains", () => {
    const rows = timeline(run(10), [
      step(1, "loop[0]/work", 2, 4), step(2, "loop[1]/work", 4, 8), step(3, "loop", 2, 8), step(4, "last", 8, 10),
      step(5, "not taken", 8, 8, { status: "Skipped" }),
    ]);
    expect(rows.map((r) => [r.name, r.depth, r.from, r.to, r.ms])).toEqual([
      ["loop", 0, 0.2, 0.8, 6000], ["work (turn 1)", 1, 0.2, 0.4, 2000], ["work (turn 2)", 1, 0.4, 0.8, 4000], ["last", 0, 0.8, 1, 2000],
    ]);
  });

  it("holds when dates are missing, equal or out of order", () => {
    expect(timeline(run(0), [step(1, "a", 0, 0)]).map((r) => [r.from, r.to])).toEqual([[0, 0]]);
    expect(timeline(run(null), [step(1, "a", 5, null), step(2, "b", null, 3)], Date.parse(at(10)))).toMatchObject([{ from: 0.5, to: 1, ms: 5000 }]);
    // The clock of the computer went back
    expect(timeline(run(4), [step(1, "a", 3, 1)])).toMatchObject([{ from: 0.75, to: 0.75, ms: 0 }]);
  });
});

it("pairs the steps of two runs by their place, with their last result", () => {
  const pairs = pairSteps(
    [step(1, "a", 0, 1), step(2, "b", 1, 2, { log_output: "old" }), step(3, "gone", 2, 3), step(4, "d", 3, 4, { log_output: null })],
    [step(5, "a", 0, 1, { status: "Failed" }), step(6, "a", 1, 2), step(7, "b", 2, 3, { log_output: "new" }), step(8, "added", 3, 4), step(9, "d", 4, 5)],
  );
  expect(pairs.map((p) => [p.key, p.same, !!p.before, !!p.after])).toEqual([
    ["a", true, true, true], ["b", false, true, true], ["added", null, false, true], ["d", null, true, true], ["gone", null, true, false],
  ]);
});

it("compares a group before what it contains", () => {
  const steps = [step(1, "loop[0]/work", 2, 4), step(2, "loop", 2, 4), step(3, "first", 0, 2)];
  expect(pairSteps(steps, steps).map((p) => p.key)).toEqual(["first", "loop", "loop[0]/work"]);
});

it("knows which agent wrote a file", () => {
  const work = (...tools: [string, string, boolean?][]) => ({ tools: tools.map(([name, target, failed = false]) => ({ name, target, failed })) }) as Work;
  const found = writers({ a: work(["Edit", "x.ts"], ["Read", "y.ts"], ["Write", "x.ts"]), b: work(["Write", "x.ts"], ["Edit", "z.ts", true]) }, (id) => id.toUpperCase());
  expect([...found]).toEqual([["x.ts", ["A", "B"]]]);
});

describe("budgets", () => {
  const budget = (spent_usd: number, limit_usd = 10, project_path: string | null = null): Budget => ({ project_path, limit_usd, spent_usd });
  const january = new Date(2027, 0, 15);

  it("has two levels", () => {
    expect([0, 7.99, 8, 9.99, 10, 12].map((s) => levelOf(budget(s)))).toEqual(["fine", "fine", "near", "near", "over", "over"]);
    expect(describeBudget(budget(8, 10, "/home/me/app"))).toBe("Budget nearly used up: $8.00 of $10.00 spent this month in app");
  });

  it("tells each level once a month, and again when the limit changes", () => {
    let told: Told | null = null;
    const ask = (budgets: Budget[], now = january) => {
      const answer = newAlerts(budgets, told, now);
      told = JSON.parse(JSON.stringify(answer.told));
      return answer.alerts.map((b) => b.spent_usd);
    };
    expect(ask([budget(5), budget(9, 10, "/a")])).toEqual([9]);
    expect(ask([budget(8.5), budget(9.5, 10, "/a")])).toEqual([8.5]);
    expect(ask([budget(8.6), budget(11, 10, "/a")])).toEqual([11]);
    expect(ask([budget(8.6), budget(11, 10, "/a")])).toEqual([]);
    expect(ask([budget(8.6, 20), budget(11, 12, "/a")])).toEqual([11]);
    expect(ask([budget(18, 20)])).toEqual([18]);
    expect(ask([budget(18, 20)], new Date(2027, 1, 1))).toEqual([18]);
  });
});

it("starts periods at midnight, where the user is", () => {
  const now = new Date(2027, 2, 3, 15, 30);
  const starts = (["today", "week", "days", "month"] as const).map((p) => new Date(startOf(p, now)!).toString().slice(4, 21));
  expect(starts).toEqual(["Mar 03 2027 00:00", "Feb 25 2027 00:00", "Feb 02 2027 00:00", "Mar 01 2027 00:00"]);
  expect(startOf("all", now)).toBeNull();
});
