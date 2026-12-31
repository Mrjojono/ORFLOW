import { describe, expect, it } from "vitest";
import type { PipelineEdge, PipelineNode } from "../types/pipeline";
import { NODE_H, NODE_W } from "./autoLayout";
import { buildEdges, buildNodes, makeDecorator, neighbours, routeLinks } from "./canvasGraph";

const step = (id: string, x: number, y: number, more: Partial<PipelineNode> = {}): PipelineNode => ({
  id, name: id, type: "shell", instructions: "", inputs: [], outputs: [], requires_tools: [], position: { x, y }, ...more,
});
const link = (from: string, to: string, condition?: string): PipelineEdge => ({ id: `${from}-${to}`, from, to, condition });

/** Always the same numbers, so that a failure can be seen again. */
function random(seed: number) {
  return () => (seed = (seed * 16807) % 2147483647) / 2147483647;
}

describe("steps", () => {
  const nodes = [step("a", 0, 0), step("b", 400, 0), step("c", 800, 0)];
  const edges = [link("a", "b")];

  it("draws again only the step that changed", () => {
    const before = buildNodes(nodes, edges);
    const after = buildNodes([nodes[0], { ...nodes[1], name: "B" }, nodes[2]], edges, before);
    expect(after.map((n, i) => n === before[i])).toEqual([true, false, true]);
    expect(buildNodes([...nodes], edges, before)).toBe(before);
  });

  it("draws both ends of a new link again, not the others", () => {
    const before = buildNodes(nodes, []);
    const after = buildNodes(nodes, edges, before);
    expect(after.map((n, i) => n === before[i])).toEqual([false, false, true]);
  });

  it("has every point that a link is attached to", () => {
    const group = [step("loop", 500, 0, { type: "loop", children: ["left", "right"] }), step("left", 0, 200), step("right", 900, 200)];
    const drawn = buildNodes(group, []);
    for (const e of buildEdges(group, []).drawn) {
      const has = (id: string, handle: string, type: string) =>
        drawn.find((n) => n.id === id)!.handles!.some((h) => h.id === handle && h.type === type);
      expect(has(e.source, e.sourceHandle!, "source")).toBe(true);
      expect(has(e.target, e.targetHandle!, "target")).toBe(true);
    }
  });
});

describe("links", () => {
  const row = [step("a", 0, 0), step("b", 400, 0), step("c", 800, 0)];

  it("go straight when nothing is in the way, around otherwise", () => {
    expect(routeLinks(row, [link("a", "b"), link("b", "c")]).size).toBe(0);
    expect([...routeLinks(row, [link("a", "c")]).keys()]).toEqual(["a-c"]);
    expect([...routeLinks(row, [link("c", "a")]).keys()]).toEqual(["c-a"]);
  });

  it("do not cover each other when they go around the same steps", () => {
    const nodes = [step("a", 0, 0), step("a2", 0, 90), step("b", 400, 0), step("b2", 400, 90), step("c", 800, 0), step("c2", 800, 90)];
    const lanes = [...routeLinks(nodes, [link("a", "c"), link("a2", "c2"), link("a", "c2"), link("a2", "c")]).values()];
    expect(lanes.length).toBeGreaterThan(1);
    expect(new Set(lanes).size).toBe(lanes.length);
  });

  it("find the same steps in the way as a look at all of them", () => {
    const next = random(42);
    const nodes = Array.from({ length: 80 }, (_, i) => step(`n${i}`, Math.round(next() * 4000) - 1000, Math.round(next() * 1500) - 500));
    const edges = nodes.flatMap((n) => [0, 1, 2].map(() => link(n.id, nodes[Math.floor(next() * 80)].id)));
    const at = new Map(nodes.map((n) => [n.id, n]));
    const expected = edges.filter((e) => {
      const [from, to] = [at.get(e.from)!, at.get(e.to)!];
      const [sx, tx] = [from.position.x + NODE_W, to.position.x];
      if (sx > tx - 20) return true;
      const ys = [from.position.y + NODE_H / 2, to.position.y + NODE_H / 2];
      return nodes.some(
        (n) => n !== from && n !== to && tx - 15 > sx + 15 && n.position.x + NODE_W >= sx + 15 && n.position.x <= tx - 15 &&
          n.position.y + NODE_H >= Math.min(...ys) - 15 && n.position.y <= Math.max(...ys) + 15,
      );
    });
    const found = routeLinks(nodes, edges);
    expect(expected.length).toBeGreaterThan(50);
    expect([...found.keys()].sort()).toEqual([...new Set(expected.map((e) => e.id))].sort());
  });

  it("are computed again only when steps move or links change", () => {
    const edges = [link("a", "b"), link("b", "c")];
    const before = buildEdges(row, edges);
    const renamed = [{ ...row[0], instructions: "ls" }, row[1], row[2]];
    expect(buildEdges(renamed, edges, before).drawn).toBe(before.drawn);
    const moved = [row[0], row[1], { ...row[2], position: { x: 100, y: 300 } }];
    const after = buildEdges(moved, edges, before).drawn;
    expect(after[0]).toBe(before.drawn[0]);
    expect(after[1]).not.toBe(before.drawn[1]);
  });
});

it("keeps bright what is linked to the step under the pointer", () => {
  const nodes = [step("loop", 0, 0, { type: "loop", children: ["x", "y"] }), step("x", 0, 0), step("y", 0, 0), step("next", 0, 0), step("far", 0, 0)];
  const edges = [link("loop", "next"), link("next", "far")];
  const lit = neighbours(nodes, edges, "x");
  expect([...lit.nodes].sort()).toEqual(["loop", "x", "y"]);
  expect([...lit.links].sort()).toEqual(["_synth_loop_x", "_synth_loop_y"]);
  expect([...neighbours(nodes, edges, "next").links].sort()).toEqual(["loop-next", "next-far"]);
});

it("marks an item without touching the others", () => {
  const mark = makeDecorator<{ id: string; selected?: boolean }>();
  const items = [{ id: "a" }, { id: "b" }];
  const first = mark(items, (n) => (n.id === "a" ? { selected: true } : {}));
  expect(first).toEqual([{ id: "a", selected: true }, { id: "b" }]);
  const second = mark(items, (n) => (n.id === "a" ? { selected: true } : {}));
  expect(second[0]).toBe(first[0]);
  expect(second[1]).toBe(items[1]);
  expect(mark(items, () => ({}))[0]).toBe(items[0]);
});
