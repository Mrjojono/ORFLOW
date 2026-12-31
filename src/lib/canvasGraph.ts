import { Position, type Edge, type Node } from "@xyflow/react";
import type { PipelineEdge, PipelineNode } from "../types/pipeline";
import { exitY, heightOf, NODE_H, NODE_W } from "./autoLayout";
import { exitsOf, nodeType, summary } from "./nodeTypes";

/*
 * From a pipeline to what the canvas draws. A step that did not change keeps the same
 * object, so that the canvas has nothing to do for it. What changes during a run is not
 * here: each step reads its own state (see useNodeResult).
 */

export interface StepData {
  step: PipelineNode;
  summary: string;
  /** The group that runs it. */
  group?: { name: string; repeats: boolean };
  /** Side on which its group is, and so where the dashed link arrives. */
  groupSide?: "left" | "right";
  linkedIn: boolean;
  linkedOut: boolean;
  [key: string]: unknown;
}

export interface LinkData {
  condition?: string;
  /** Drawn between a group and what it runs. It is not in the file. */
  synthetic?: string;
  /** Goes from the left of the group to the right of the step. */
  direct?: boolean;
  /** Way around the steps: above if negative, below if positive, straight if 0. */
  offset: number;
  lit?: boolean;
  [key: string]: unknown;
}

type StepNode = Node<StepData>;
type LinkEdge = Edge<LinkData>;

/** The point of a step where the links of this way out start. */
export const exitHandle = (output?: string) => (output === undefined ? "right" : `out:${output}`);
export const outputOf = (handle?: string | null) => (handle?.startsWith("out:") ? handle.slice(4) : undefined);

/** Where links are attached. Known in advance for steps out of view; BaseNode draws the same ones. */
function handlesOf(node: PipelineNode, groupSide?: "left" | "right") {
  const kind = nodeType(node.type);
  const exits = exitsOf(node);
  const middle = exits.length ? NODE_H / 2 : heightOf(node) / 2;
  const at = (id: string, type: "source" | "target", position: Position, x: number, size: number, y = middle) => ({
    id, type, position, x: x - size / 2, y: y - size / 2, width: size, height: size,
  });
  return [
    ...(kind.entry ? [at("left", "target", Position.Left, 0, 10)] : []),
    ...(kind.exit ? [at("right", "source", Position.Right, NODE_W, exits.length ? 0 : 10)] : []),
    ...exits.map((e) => at(exitHandle(e.id), "source", Position.Right, NODE_W, 10, exitY(node, e.id))),
    ...(kind.has_children ? [at("left-out", "source", Position.Left, 0, 0)] : []),
    ...(groupSide === "right" ? [at("right-in", "target", Position.Right, NODE_W, 0)] : []),
  ];
}

export function buildNodes(nodes: PipelineNode[], edges: PipelineEdge[], previous: StepNode[] = []): StepNode[] {
  const before = new Map(previous.map((n) => [n.id, n]));
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const linkedIn = new Set(edges.map((e) => e.to));
  const linkedOut = new Set(edges.map((e) => e.from));
  const groups = new Map<string, PipelineNode>();
  for (const node of nodes) {
    if (!nodeType(node.type).has_children || !node.children?.length) continue;
    linkedOut.add(node.id);
    for (const child of node.children) {
      linkedIn.add(child);
      groups.set(child, node);
    }
  }
  const next = nodes.map((step): StepNode => {
    const parent = groups.get(step.id);
    const repeats = !!parent && nodeType(parent.type).repeats;
    const groupSide = parent && (isLeftOf(step, byId.get(parent.id)!) ? "right" : "left");
    const old = before.get(step.id);
    if (
      old && old.data.step === step && old.data.group?.name === parent?.name && !!old.data.group?.repeats === repeats &&
      old.data.groupSide === groupSide && old.data.linkedIn === linkedIn.has(step.id) && old.data.linkedOut === linkedOut.has(step.id)
    ) return old;
    const size = { width: NODE_W, height: heightOf(step) };
    return {
      id: step.id,
      type: "step",
      position: step.position,
      ...size,
      measured: size,
      handles: handlesOf(step, groupSide),
      ariaLabel: `${nodeType(step.type).label}: ${step.name}`,
      data: {
        step,
        summary: summary(step),
        group: parent && { name: parent.name, repeats },
        groupSide,
        linkedIn: linkedIn.has(step.id),
        linkedOut: linkedOut.has(step.id),
      },
    };
  });
  return next.length === previous.length && next.every((n, i) => n === previous[i]) ? previous : next;
}

const isLeftOf = (child: PipelineNode, group: PipelineNode) => child.position.x + NODE_W < group.position.x + NODE_W / 2;

/* ── Links ── */

const COLUMN = 240;
const columnOf = (x: number) => Math.floor(x / COLUMN);

/** Steps by vertical band: a link only looks at those it goes through. */
function columnsOf(nodes: PipelineNode[]) {
  const columns = new Map<number, PipelineNode[]>();
  for (const node of nodes) {
    for (let c = columnOf(node.position.x); c <= columnOf(node.position.x + NODE_W); c++) {
      const column = columns.get(c);
      if (column) column.push(node);
      else columns.set(c, [node]);
    }
  }
  return columns;
}

/** Is there a step in the way of a straight link? */
function isBlocked(from: PipelineNode, to: PipelineNode, output: string | undefined, columns: Map<number, PipelineNode[]>): boolean {
  const pad = 15;
  const [left, right] = [from.position.x + NODE_W + pad, to.position.x - pad];
  if (right <= left) return false;
  const [y1, y2] = [from.position.y + exitY(from, output), to.position.y + NODE_H / 2];
  const [top, bottom] = [Math.min(y1, y2) - pad, Math.max(y1, y2) + pad];
  for (let c = columnOf(left); c <= columnOf(right); c++) {
    for (const node of columns.get(c) ?? []) {
      if (node === from || node === to) continue;
      const { x, y } = node.position;
      if (x + NODE_W >= left && x <= right && y + heightOf(node) >= top && y <= bottom) return true;
    }
  }
  return false;
}

const LANE = 60;
const LANES = 8;

/**
 * Links that go back, or that a step hides, go around. Those that cover the same columns
 * take different lanes: the closest free one, on the side of the graph with more room.
 */
export function routeLinks(nodes: PipelineNode[], edges: PipelineEdge[]): Map<string, number> {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const columns = columnsOf(nodes);
  const around: { id: string; back: boolean; sx: number; tx: number; y: number }[] = [];
  for (const e of edges) {
    const [from, to] = [byId.get(e.from), byId.get(e.to)];
    if (!from || !to) continue;
    const [sx, tx] = [from.position.x + NODE_W, to.position.x];
    const back = sx > tx - 20;
    if (back || isBlocked(from, to, e.output, columns)) {
      around.push({ id: e.id, back, sx, tx, y: (from.position.y + to.position.y + NODE_H) / 2 });
    }
  }
  if (around.length === 0) return new Map();

  let [top, bottom] = [Infinity, -Infinity];
  for (const node of nodes) {
    top = Math.min(top, node.position.y);
    bottom = Math.max(bottom, node.position.y + heightOf(node));
  }
  // Those that go back first, then the longest
  around.sort((a, b) => Number(b.back) - Number(a.back) || Math.abs(b.sx - b.tx) - Math.abs(a.sx - a.tx));
  const taken = new Map<string, Set<number>>();
  const offsets = new Map<string, number>();
  for (const link of around) {
    const span = `${columnOf(Math.min(link.sx, link.tx))} ${columnOf(Math.max(link.sx, link.tx))}`;
    const used = taken.get(span) ?? new Set<number>();
    taken.set(span, used);
    const side = link.y < (top + bottom) / 2 ? 1 : -1;
    let lane = side * LANE;
    search: for (const direction of [side, -side]) {
      for (let i = 1; i <= LANES; i++) {
        if (used.has(direction * i * LANE)) continue;
        lane = direction * i * LANE;
        break search;
      }
    }
    used.add(lane);
    offsets.set(link.id, lane);
  }
  return offsets;
}

/** What the drawing of links depends on: nothing to do again if only a setting changed. */
const sameShape = (a: PipelineNode[], b: PipelineNode[]) =>
  a.length === b.length &&
  a.every((n, i) => {
    const m = b[i];
    return n === m || (n.id === m.id && n.type === m.type && n.children === m.children && n.config === m.config &&
      n.position.x === m.position.x && n.position.y === m.position.y);
  });

export interface Links {
  nodes: PipelineNode[];
  edges: PipelineEdge[];
  drawn: LinkEdge[];
}

export function buildEdges(nodes: PipelineNode[], edges: PipelineEdge[], previous?: Links): Links {
  if (previous && previous.edges === edges && sameShape(previous.nodes, nodes)) return { ...previous, nodes };
  const before = new Map(previous?.drawn.map((e) => [e.id, e]));
  const offsets = routeLinks(nodes, edges);
  const keep = (next: LinkEdge): LinkEdge => {
    const old = before.get(next.id);
    const [a, b] = [old?.data, next.data!];
    return old && a && old.source === next.source && old.target === next.target && old.sourceHandle === next.sourceHandle && a.condition === b.condition &&
      a.offset === b.offset && a.synthetic === b.synthetic && a.direct === b.direct ? old : next;
  };
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const drawn = edges.map((e) =>
    keep({
      id: e.id, type: "link", source: e.from, sourceHandle: exitHandle(e.output), target: e.to, targetHandle: "left",
      ariaLabel: `From ${byId.get(e.from)?.name} to ${byId.get(e.to)?.name}`,
      data: { condition: e.condition, offset: offsets.get(e.id) ?? 0 },
    }),
  );
  for (const node of nodes) {
    const kind = nodeType(node.type);
    if (!kind.has_children) continue;
    for (const id of node.children ?? []) {
      const child = byId.get(id);
      if (!child) continue;
      const direct = isLeftOf(child, node);
      drawn.push(
        keep({
          id: `_synth_${node.id}_${id}`, type: "link", className: "af-synthetic",
          source: node.id, sourceHandle: direct ? "left-out" : "right", target: id, targetHandle: direct ? "right-in" : "left",
          deletable: false, selectable: false, focusable: false,
          data: { synthetic: kind.repeats ? "repeat" : "branch", direct, offset: 0 },
        }),
      );
    }
  }
  return { nodes, edges, drawn };
}

/** What stays bright around the step under the pointer: its links, its group, what it runs. */
export function neighbours(nodes: PipelineNode[], edges: PipelineEdge[], id: string) {
  const lit = new Set([id]);
  const links = new Set<string>();
  for (const node of nodes) {
    if (node.id !== id && !node.children?.includes(id)) continue;
    for (const child of node.children ?? []) lit.add(child).add(node.id);
  }
  const family = new Set(lit);
  for (const e of edges) {
    if (e.from !== id && e.to !== id && !(family.has(e.from) && family.has(e.to))) continue;
    lit.add(e.from).add(e.to);
    links.add(e.id);
  }
  for (const node of nodes) {
    if (family.has(node.id)) for (const child of node.children ?? []) if (family.has(child)) links.add(`_synth_${node.id}_${child}`);
  }
  return { nodes: lit, links };
}

/** Adds what comes and goes to each item, which stays the same object as long as nothing changes for it. */
export function makeDecorator<T extends { id: string }>() {
  let kept = new Map<string, { item: T; extra: Partial<T>; result: T }>();
  return (items: T[], extraOf: (item: T) => Partial<T>): T[] => {
    const next: typeof kept = new Map();
    const results = items.map((item) => {
      const extra = extraOf(item);
      const old = kept.get(item.id);
      const keys = Object.keys({ ...old?.extra, ...extra }) as (keyof T)[];
      const same = old?.item === item && keys.every((k) => old.extra[k] === extra[k]);
      const entry = same ? old : { item, extra, result: Object.keys(extra).length ? { ...item, ...extra } : item };
      next.set(item.id, entry);
      return entry.result;
    });
    kept = next;
    return results;
  };
}
