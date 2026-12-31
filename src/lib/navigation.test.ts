import { describe, expect, it } from "vitest";
import { formatCost } from "./format";
import { needsAttention } from "./runs";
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
