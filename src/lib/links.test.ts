import { describe, expect, it } from "vitest";
import { goesBack, linkProblem } from "./links";
import type { Pipeline, PipelineNode } from "../types/pipeline";

const node = (id: string, type = "shell", children?: string[]) =>
  ({ id, name: id, type, instructions: "", inputs: [], outputs: [], position: { x: 0, y: 0 }, children }) as PipelineNode;
const pipeline = (nodes: PipelineNode[], ...links: string[]): Pipeline => ({
  name: "p", description: "", version: "1", variables: {}, nodes,
  edges: links.map((l) => ({ id: l, from: l.split(">")[0], to: l.split(">")[1] })),
});

describe("linking two steps", () => {
  const p = pipeline([node("a"), node("b"), node("note", "comment"), node("group", "parallel", ["c"]), node("c"), node("new", "from-the-future")], "a>b");

  it("is possible between two steps, even of an unknown type", () => {
    for (const [from, to] of [["b", "group"], ["b", "a"], ["a", "new"], ["c", "b"]]) expect(linkProblem(p, from, to)).toBeNull();
  });

  it.each([
    ["a", "a", "cannot follow itself"],
    ["a", "b", "already linked"],
    ["a", "note", '"note" cannot follow'],
    ["note", "a", 'Nothing can follow "note"'],
    ["group", "c", '"group" already runs "c"'],
    ["c", "group", '"group" already runs "c"'],
    ["a", "deleted", "no longer exists"],
  ])("%s to %s is refused and explained", (from, to, why) => {
    expect(linkProblem(p, from, to)).toContain(why);
  });
});

describe("a link that goes back", () => {
  it("is recognised, directly or through other steps", () => {
    const p = pipeline([node("a"), node("b"), node("c"), node("d")], "a>b", "b>c");
    expect([goesBack(p, "b", "a"), goesBack(p, "c", "a"), goesBack(p, "a", "c"), goesBack(p, "c", "d")]).toEqual([true, true, false, false]);
  });

  it("is recognised through a group", () => {
    const p = pipeline([node("before"), node("group", "loop", ["in", "in2"]), node("in"), node("in2")], "before>in", "in>in2");
    expect(goesBack(p, "group", "before")).toBe(true);
    expect(goesBack(p, "in2", "in")).toBe(true);
    expect(goesBack(p, "in", "in2")).toBe(false);
  });

  it("does not search forever in a pipeline that already has one", () => {
    const p = pipeline([node("a"), node("b"), node("c")], "a>b", "b>a");
    expect(goesBack(p, "b", "c")).toBe(false);
  });
});
