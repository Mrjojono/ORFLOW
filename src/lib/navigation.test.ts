import { describe, expect, it } from "vitest";
import { formatCost, formatNext } from "./format";
import { needsAttention, unusual } from "./runs";
import { canRunPart, describePart } from "./runPart";
import { search } from "./search";
import { shiftIntoView } from "./view";
import type { RunRow } from "../types/run";

describe("what needs attention", () => {
  const row = (id: number, pipeline_name: string, status: string) => ({ id: String(id), pipeline_name, status }) as RunRow;

  it("is the latest run of each pipeline, if a problem stopped it", () => {
    const rows = [
      row(9, "repaired", "success"), row(8, "repaired", "failed"),
      row(7, "broken", "failed"), row(6, "broken", "failed"),
      row(5, "stopped by the user", "cancelled"), row(4, "stopped by the user", "failed"),
      row(3, "crashed", "interrupted"), row(2, "expensive", "budget_exceeded"), row(1, "active", "running"),
    ];
    expect(needsAttention(rows).map((r) => r.id)).toEqual(["7", "3", "2"]);
  });

  it("is not told by the run of a part, good or bad", () => {
    const part = (r: RunRow): RunRow => ({ ...r, how: { part: { extent: "only", step: "a" } } });
    const rows = [part(row(4, "fine", "failed")), row(3, "fine", "success"), part(row(2, "broken", "success")), row(1, "broken", "failed")];
    expect(needsAttention(rows).map((r) => r.id)).toEqual(["1"]);
  });
});

describe("search", () => {
  it("ignores accents, capitals and the order of the words", () => {
    const names = ["Déploiement été", "Tests", "Déployer les tests"];
    expect(search(names, "deploi", (n) => n)).toEqual(["Déploiement été"]);
    expect(search(names, "TESTS dép", (n) => n)).toEqual(["Déployer les tests"]);
    expect(search(names, "  ", (n) => n)).toEqual(names);
  });
});

describe("keeping a step in view", () => {
  it("moves only what is hidden, and shows the start of what does not fit", () => {
    expect(shiftIntoView(100, 200, 0, 500)).toBe(0);
    expect(shiftIntoView(450, 550, 0, 500)).toBe(-74);
    expect(shiftIntoView(-50, 50, 0, 500)).toBe(74);
    expect(shiftIntoView(100, 900, 0, 500)).toBe(-76);
  });
});

it("shows costs below a cent, and zero", () => {
  expect([0, 0.0042, 1.5].map(formatCost)).toEqual(["$0.00", "$0.0042", "$1.50"]);
});

it("says what is unusual about a run, and nothing for the others", () => {
  expect(unusual()).toEqual([]);
  expect(unusual({ by: "schedule" })).toEqual(["scheduled"]);
  expect(unusual({ part: { extent: "from", step: "a" }, samples: true, after: "x" })).toEqual(["a part", "test data"]);
});

it("says when the next start is", () => {
  const now = new Date(2026, 11, 31, 22, 0);
  const says = (...at: [number, number, number, number, number]) => formatNext(new Date(...at).toISOString(), now);
  expect(says(2026, 11, 31, 23, 5)).toMatch(/^today at /);
  expect(says(2027, 0, 1, 0, 5)).toMatch(/^tomorrow at /);
  expect(says(2027, 0, 4, 9, 0)).not.toMatch(/today|tomorrow/);
});

it("runs a part from any step that is not in a group", () => {
  const step = (id: string, type: string, children?: string[]) => ({ id, name: id, type, instructions: "", inputs: [], outputs: [], children, position: { x: 0, y: 0 } });
  const nodes = [step("start", "trigger"), step("g", "loop", ["in"]), step("in", "shell"), step("note", "comment"), step("b", "shell")];
  const pipeline = { name: "p", description: "", version: "1", variables: {}, edges: [], nodes };
  expect(nodes.filter((n) => canRunPart(pipeline, n)).map((n) => n.id)).toEqual(["g", "b"]);
  expect(describePart(pipeline, { extent: "until", step: "b" })).toBe("The steps up to “b” will run.");
});
