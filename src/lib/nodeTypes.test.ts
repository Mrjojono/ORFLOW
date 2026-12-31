import { describe, expect, it } from "vitest";
import { getSetting, nodeType, summary, withSettings } from "./nodeTypes";
import { validatePipeline } from "./validatePipeline";
import type { PipelineNode } from "../types/pipeline";

const node = (over: Partial<PipelineNode>): PipelineNode => ({
  id: "a", name: "a", type: "wait", instructions: "", inputs: [], outputs: [], position: { x: 0, y: 0 }, ...over,
});

describe("settings of a step", () => {
  it("reads and writes them where the type keeps them", () => {
    const wait = node({ config: { seconds: 5, other: "kept" } });
    expect(getSetting(wait, "config.seconds")).toBe(5);
    expect(withSettings(wait, { "config.seconds": 8 })).toEqual({ config: { seconds: 8, other: "kept" } });
    expect(withSettings(wait, { model: "opus" })).toEqual({ model: "opus" });
    expect(wait.config).toEqual({ seconds: 5, other: "kept" });
  });

  it("removes the empty ones from the file, but keeps zero", () => {
    expect(withSettings(node({ config: { seconds: 5 } }), { "config.seconds": undefined })).toEqual({ config: undefined });
    expect(withSettings(node({}), { agent: "", cache: false, children: [], instructions: "" }))
      .toEqual({ agent: undefined, cache: undefined, children: undefined, instructions: "" });
    expect(withSettings(node({}), { loop_separator: " " })).toEqual({ loop_separator: " " });
    expect(withSettings(node({}), { "config.seconds": 0 })).toEqual({ config: { seconds: 0 } });
  });

  it("says on the canvas what a step does", () => {
    expect(summary(node({ config: { seconds: 5 } }))).toBe("Seconds: 5");
    expect(summary(node({ type: "shell", instructions: "npm test" }))).toBe("npm test");
  });
});

describe("a type from a newer version", () => {
  it("is shown, and refused before a run", () => {
    const future = node({ type: "from-the-future", config: { x: 1 } });
    expect(nodeType(future.type).label).toBe("from-the-future");
    const problems = validatePipeline({ name: "p", description: "", version: "1", variables: {}, edges: [], nodes: [future] });
    expect(problems.map((p) => p.message).join()).toContain("does not know the step type");
  });
});

describe("what a type requires", () => {
  const problems = (n: PipelineNode) =>
    validatePipeline({ name: "p", description: "", version: "1", variables: {}, edges: [], nodes: [n] }).map((p) => p.message);
  it("is asked before a run", () => {
    expect(problems(node({}))).toEqual(['Node "a": "Seconds" is empty']);
    expect(problems(node({ config: { seconds: 0 } }))).toEqual([]);
  });
});
