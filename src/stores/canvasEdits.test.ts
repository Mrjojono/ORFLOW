// What the user does on the canvas, and what one Ctrl+Z gives back.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Pipeline, PipelineNode } from "../types/pipeline";
import type { NodeResult } from "../types/run";
import { getCachedLayout } from "../lib/layoutCache";
import { usePipelineStore } from "./pipelineStore";
import { receiveDelta, receiveLogs, useRunStore } from "./runStore";

const store = () => usePipelineStore.getState();
const node = (id: string, more: Partial<PipelineNode> = {}): PipelineNode => ({
  id, name: id, type: "shell", instructions: "", inputs: [], outputs: [], requires_tools: [], position: { x: 0, y: 0 }, ...more,
});
const ids = () => store().currentPipeline!.nodes.map((n) => n.id);
const at = (id: string) => store().currentPipeline!.nodes.find((n) => n.id === id)!.position;

const memory = new Map<string, string>();
beforeEach(() => {
  vi.useFakeTimers();
  memory.clear();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => memory.get(k) ?? null, setItem: (k: string, v: string) => void memory.set(k, v), removeItem: (k: string) => void memory.delete(k),
  });
  store().reset();
  const pipeline: Pipeline = {
    name: "p", description: "", version: "1", variables: {},
    nodes: [node("a"), node("b", { instructions: "echo {output.a} {output.z}" }), node("c"), node("loop", { type: "loop", children: ["c"] })],
    edges: [{ id: "ab", from: "a", to: "b" }, { id: "bl", from: "b", to: "loop" }],
  };
  usePipelineStore.setState({ currentPipeline: pipeline, currentPipelinePath: "/p.json", dirty: false });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("several steps", () => {
  it("are deleted with their links, and come back with a single undo", () => {
    store().removeItems(["a", "c"], ["bl"]);
    expect(ids()).toEqual(["b", "loop"]);
    expect(store().currentPipeline!.edges).toEqual([]);
    expect(store().currentPipeline!.nodes[1].children ?? []).toEqual([]);
    store().undo();
    expect(ids()).toEqual(["a", "b", "c", "loop"]);
    expect(store().currentPipeline!.edges).toHaveLength(2);
    expect(store().canUndo()).toBe(false);
  });

  it("are moved together, and undo puts them back where they were", () => {
    store().moveNodes({ a: { x: 10.4, y: 20 }, b: { x: 30, y: 40 } });
    expect([at("a"), at("b")]).toEqual([{ x: 10, y: 20 }, { x: 30, y: 40 }]);
    expect(getCachedLayout("/p.json")!.b).toEqual({ x: 30, y: 40 });
    store().undo();
    expect([at("a"), at("b")]).toEqual([{ x: 0, y: 0 }, { x: 0, y: 0 }]);
    expect(getCachedLayout("/p.json")!.b).toEqual({ x: 0, y: 0 });
    store().redo();
    expect(at("b")).toEqual({ x: 30, y: 40 });
  });

  it("are copied with their links, and the copies use each other", () => {
    store().select(["a", "b"]);
    store().copyNodes();
    store().pasteNodes();
    const [a, b] = store().currentPipeline!.nodes.slice(4);
    expect(store().selectedNodeIds).toEqual([a.id, b.id]);
    expect(new Set(ids()).size).toBe(6);
    // {output.z} is not among the copies: it still means the same step
    expect(b.instructions).toBe(`echo {output.${a.id}} {output.z}`);
    expect(store().currentPipeline!.edges[2]).toMatchObject({ from: a.id, to: b.id });
    expect(store().currentPipeline!.edges).toHaveLength(3);
    store().undo();
    expect(ids()).toEqual(["a", "b", "c", "loop"]);
  });

  it("are copied with what a group runs", () => {
    store().selectNode("loop");
    store().copyNodes();
    store().pasteNodes();
    const [c, loop] = store().currentPipeline!.nodes.slice(4);
    expect(loop.children).toEqual([c.id]);
    expect(store().currentPipeline!.nodes[3].children).toEqual(["c"]);
  });

  it("do not cover each other when pasted twice", () => {
    store().selectNode("a");
    store().copyNodes();
    store().pasteNodes();
    store().pasteNodes();
    expect(store().currentPipeline!.nodes.slice(4).map((n) => n.position)).toEqual([{ x: 40, y: 80 }, { x: 80, y: 160 }]);
  });

  it("show the settings of none, and those of the only one", () => {
    store().select(["a", "b"]);
    expect(store().selectedNodeId).toBeNull();
    store().select(["a"]);
    expect(store().selectedNodeId).toBe("a");
    store().select([], "ab");
    expect(store()).toMatchObject({ selectedNodeIds: [], selectedNodeId: null, selectedEdgeId: "ab" });
  });
});

describe("undo", () => {
  const type = (text: string, key = "node a") => store().updateNode("a", { instructions: text }, key);

  it("takes what was typed in a row as one change", () => {
    type("e");
    vi.advanceTimersByTime(500);
    type("echo");
    store().undo();
    expect(store().currentPipeline!.nodes[0].instructions).toBe("");
    expect(store().canUndo()).toBe(false);
  });

  it("separates changes after a pause, or of something else", () => {
    type("one");
    vi.advanceTimersByTime(1500);
    type("two");
    store().updateNode("b", { name: "B" }, "node b");
    type("three");
    expect(store().undoStack).toHaveLength(4);
  });

  it("starts a new change after an undo", () => {
    type("one");
    vi.advanceTimersByTime(1500);
    type("two");
    store().undo();
    type("three");
    store().undo();
    expect(store().currentPipeline!.nodes[0].instructions).toBe("one");
  });
});

it("the first layout is not a change made by the user", () => {
  store().moveNodes({ a: { x: 100, y: 0 } }, true);
  expect(at("a").x).toBe(100);
  expect(store()).toMatchObject({ dirty: false });
  expect(store().canUndo()).toBe(false);
});

describe("progress of a run", () => {
  const result = (id: string, status: NodeResult["status"]): NodeResult => ({
    node_id: id, status, exit_code: null, output: "", started_at: null, finished_at: null, attempt: 1, cost_usd: null,
  });
  const runs = () => useRunStore.getState();
  const begin = () => runs().handleRunUpdate({
    run_id: "r", pipeline_name: "p", status: "running", node_results: {}, current_node: null, total_cost_usd: 0,
  });

  it("is shown once for all that arrives together", () => {
    begin();
    const drawn = vi.fn();
    const stop = useRunStore.subscribe(drawn);
    for (const id of ["a", "b", "c"]) receiveDelta({ run_id: "r", node_result: result(id, "Running") });
    receiveDelta({ run_id: "r", node_result: result("a", "Success") });
    expect(drawn).not.toHaveBeenCalled();
    vi.advanceTimersByTime(20);
    stop();
    expect(drawn).toHaveBeenCalledTimes(1);
    expect(Object.values(runs().runs.r.state.node_results).map((r) => r.status)).toEqual(["Success", "Running", "Running"]);
  });

  it("never comes after the end of the run", () => {
    begin();
    receiveDelta({ run_id: "r", node_result: result("a", "Running"), status: "running" });
    receiveLogs({ run_id: "r", node_id: "a", lines: ["one", "two"] });
    runs().handleRunUpdate({
      run_id: "r", pipeline_name: "p", status: "success", node_results: { a: result("a", "Success") }, current_node: null, total_cost_usd: 0,
    });
    vi.advanceTimersByTime(50);
    expect(runs().runs.r.state).toMatchObject({ status: "success", node_results: { a: { status: "Success" } } });
    expect(runs().runs.r.logs.a).toEqual(["one", "two"]);
  });
});

describe("the ways out of a step", () => {
  const branch = (id: string) => ({ id, name: id, rules: [{ value: "$x", test: "is", with: "1" }] });
  const links = () => store().currentPipeline!.edges.filter((e) => e.from !== "a" && e.from !== "b").map((e) => `${e.output} ${e.to}`);

  it("each have their own links, which go away with them and come back with a single undo", () => {
    store().addNode("condition", { x: 0, y: 0 });
    const { id, config } = store().currentPipeline!.nodes[4];
    expect(config?.branches).toHaveLength(1);
    store().updateNode(id, { config: { branches: [branch("b1"), branch("b2")] } });
    for (const output of ["b1", "b2", "b2", "else"]) store().addEdge(id, "a", { output });
    expect(links()).toEqual(["b1 a", "b2 a", "else a"]);
    store().updateNode(id, { config: { branches: [branch("b1")] } });
    expect(links()).toEqual(["b1 a", "else a"]);
    store().undo();
    expect(links()).toEqual(["b1 a", "b2 a", "else a"]);
    store().updateNode(id, { name: "other" });
    expect(links()).toHaveLength(3);
  });
});
