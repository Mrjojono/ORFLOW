import { describe, expect, it } from "vitest";
import type { PipelineNode } from "../types/pipeline";
import { computeLayout, placeForNew } from "./autoLayout";

it("places children after their group, although no edge is drawn between them", () => {
  const nodes = [{ id: "a" }, { id: "group", children: ["child", "deleted"] }, { id: "child" }] as PipelineNode[];
  const at = computeLayout(nodes, [{ id: "e", from: "a", to: "group" }]);
  expect(Object.keys(at)).toEqual(["a", "group", "child"]);
  expect(at.child.x).toBeGreaterThan(at.group.x);
  expect(at.group.x).toBeGreaterThan(at.a.x);
});

describe("a step added with a click", () => {
  const at = (id: string, x: number, y: number, type = "shell") =>
    ({ id, name: id, type, instructions: "", position: { x, y } }) as PipelineNode;
  const middle = { x: 500, y: 300 };

  it("goes on the right of the one it follows, in the middle when there is none", () => {
    expect(placeForNew([], null, middle)).toEqual(middle);
    const first = at("a", 500, 300);
    expect(placeForNew([first], "a", middle)).toEqual({ x: 800, y: 300 });
    expect(placeForNew([first, at("note", 0, 0, "comment")], "note", { x: 0, y: 500 })).toEqual({ x: 0, y: 500 });
  });

  it("goes lower when something is there", () => {
    const steps = [at("a", 0, 0), at("b", 300, 0)];
    expect(placeForNew(steps, "a", middle)).toEqual({ x: 300, y: 80 });
    expect(placeForNew([at("a", 500, 300)], null, middle)).toEqual({ x: 500, y: 380 });
  });
});
