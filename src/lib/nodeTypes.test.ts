import { describe, expect, it } from "vitest";
import { exitY, heightOf, NODE_H } from "./autoLayout";
import { buildEdges, buildNodes, outputOf } from "./canvasGraph";
import { exitsOf, getSetting, initialSettings, missingFields, nodeType, resultNames, summary, withSettings } from "./nodeTypes";
import { resultsFor } from "./results";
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

describe("a step with several ways out", () => {
  const condition = { ...node({ type: "condition", id: "c", name: "c" }), ...initialSettings("condition") };
  const two = node({ type: "condition", id: "c", config: { branches: [{ id: "b1", name: "Bug", rules: [] }, { id: "b2", name: "Idea", rules: [] }] } });

  it("starts with one branch, and always has another way", () => {
    expect(exitsOf(condition).map((e) => e.name)).toEqual(["Yes", "Otherwise"]);
    expect(exitsOf(node({}))).toEqual([]);
    expect(summary(two)).toBe("Bug / Idea");
  });

  it("makes room for them, each link starting next to its own", () => {
    expect([heightOf(node({})), heightOf(two) > heightOf(condition)]).toEqual([NODE_H, true]);
    const ys = ["b1", "b2", "else"].map((id) => exitY(two, id));
    expect(ys).toEqual([...ys].sort((a, b) => a - b));
    expect(new Set([...ys, exitY(two), exitY(two, "gone")]).size).toBe(4);
    const { drawn } = buildEdges([two, node({ id: "x", position: { x: 400, y: 0 } })], [{ id: "e", from: "c", to: "x", output: "b2" }]);
    const [drawnNode] = buildNodes([two], []);
    expect(drawn[0].sourceHandle).toBe("out:b2");
    expect(outputOf(drawn[0].sourceHandle)).toBe("b2");
    expect(drawnNode.handles?.map((h) => h.id)).toEqual(["left", "right", "out:b1", "out:b2", "out:else"]);
    expect(drawnNode.height).toBe(heightOf(two));
  });
});

describe("settings that depend on another one", () => {
  const loop = (config?: Record<string, unknown>, instructions = "") => node({ type: "loop", instructions, config });
  it("are only required and shown when they make sense", () => {
    expect(missingFields(loop()).map((f) => f.key)).toEqual(["instructions"]);
    expect(missingFields(loop({ mode: "while" })).map((f) => f.key)).toEqual(["config.while"]);
    expect(summary(loop({ mode: "while" }, "old list"))).toBe("Repeat: As long as a condition is true");
    expect(summary(loop(undefined, "a list"))).toBe("a list");
  });
});

describe("results a step can use", () => {
  const steps = [
    node({ id: "a", name: "A" }), node({ id: "call", name: "Call", type: "sub-pipeline", pipeline_ref: "sub" }),
    node({ id: "l", name: "L", type: "loop", children: ["in", "in2"] }), node({ id: "in", name: "In" }), node({ id: "in2", name: "In2" }), node({ id: "z", name: "Z" }),
  ];
  const p = { name: "p", description: "", version: "1", variables: {}, nodes: steps, edges: [{ id: "1", from: "a", to: "call" }, { id: "2", from: "call", to: "l" }, { id: "3", from: "l", to: "z" }] };
  const called = [{ id: "sub", name: "Sub", path: "", description: "", node_count: 1, variables: {}, returns: ["text", "size"] }];
  const labels = (id: string) => resultsFor(p, steps.find((n) => n.id === id)!, called).map((r) => r.label);

  it("are those of the steps before it, near or far", () => {
    expect(labels("a")).toEqual([]);
    expect(labels("call")).toEqual(["A"]);
    expect(labels("l")).toEqual(["A", "Call", "Call › text", "Call › size", "In", "In2"]);
    expect(labels("in")).toEqual(["A", "Call", "Call › text", "Call › size", "In2"]);
    expect(resultsFor(p, steps[2], called)[2].ref).toBe("{output.call.text}");
  });
});

describe("steps that act outside", () => {
  const git = (config: Record<string, unknown>) => node({ type: "git", config });
  it("only ask for what their operation needs", () => {
    expect(missingFields(git({ operation: "status" }))).toEqual([]);
    expect(missingFields(git({ operation: "commit" })).map((f) => f.key)).toEqual(["config.message"]);
    expect(missingFields(git({ operation: "switch" })).map((f) => f.key)).toEqual(["config.branch"]);
    // A file made before the operations
    expect(missingFields(node({ type: "git", instructions: "git tag" }))).toEqual([]);
    expect(missingFields(node({ type: "http", config: { url: "https://x", auth: "bearer" } })).map((f) => f.key)).toEqual(["config.token"]);
  });

  it("name the results they give", () => {
    expect(resultNames(node({ type: "http", config: { pick: { id: "items.0.id" }, headers: { "X-Name": "a" } } }))).toEqual(["id", "status"]);
    expect(resultNames(node({ type: "llm", config: { answer: [{ name: "kind" }, { name: "" }, { name: "urgent", type: "boolean" }] } }))).toEqual(["kind", "urgent"]);
    expect(resultNames(git({ operation: "commit" }))).toEqual(["branch", "commit"]);
    expect(resultNames(node({}))).toEqual([]);
  });

  it("say on the canvas what they do, never a secret", () => {
    const http = node({ type: "http", config: { method: "POST", url: "https://x/notes", auth: "bearer", token: "MY_KEY" } });
    expect(summary(http)).toContain("POST");
    expect(summary(http)).not.toContain("MY_KEY");
  });
});

describe("a step that says when the pipeline starts", () => {
  const trigger = (config: Record<string, unknown> | undefined, id = "t") => node({ type: "trigger", id, name: id, config });
  it("says it in a few words", () => {
    expect(summary(trigger(undefined))).toBe("");
    expect(summary(trigger({ when: "hours", count: 2 }))).toBe("Every 2 hours");
    expect(summary(trigger({ when: "day", at: "09:30", days: ["mon", "fri"] }))).toBe("At a set time\n09:30\nMon, Fri");
    expect(summary(trigger({ when: "files", paths: "src/**" }))).toBe("When files change\nsrc/**");
    // What is left of another choice does not count
    expect(summary(trigger({ when: "minutes", count: 5, at: "09:30" }))).toBe("Every 5 minutes");
  });

  it("needs what goes with the choice, and to be alone", () => {
    const problems = (...nodes: PipelineNode[]) =>
      validatePipeline({ name: "p", description: "", version: "1", variables: {}, edges: [], nodes }).filter((p) => p.severity === "error").map((p) => p.message);
    expect(problems(trigger(undefined))).toEqual([]);
    expect(problems(trigger({ when: "day" }))).toEqual(['Node "t": "Time" is empty']);
    expect(problems(trigger(undefined), trigger(undefined, "u"))).toEqual(['Node "u": "t" already says when this pipeline starts']);
  });
});
