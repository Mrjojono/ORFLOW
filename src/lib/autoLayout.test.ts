import { expect, it } from "vitest";
import type { PipelineNode } from "../types/pipeline";
import { computeLayout } from "./autoLayout";

it("places children after their group, although no edge is drawn between them", () => {
  const nodes = [{ id: "a" }, { id: "group", children: ["child", "deleted"] }, { id: "child" }] as PipelineNode[];
  const at = computeLayout(nodes, [{ id: "e", from: "a", to: "group" }]);
  expect(Object.keys(at)).toEqual(["a", "group", "child"]);
  expect(at.child.x).toBeGreaterThan(at.group.x);
  expect(at.group.x).toBeGreaterThan(at.a.x);
});
