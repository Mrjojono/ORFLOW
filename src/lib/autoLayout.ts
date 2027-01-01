import dagre from "@dagrejs/dagre";
import type { PipelineNode, PipelineEdge } from "../types/pipeline";
import { exitsOf, nodeType } from "./nodeTypes";

/** The size of a step only depends on its type and its ways out: nothing to measure. */
export const NODE_W = 220;
export const NODE_H = 56;
/** Added for each way out, when there are several. */
export const EXIT_H = 24;
/** A note holds a few lines. */
export const NOTE_H = 96;

export function heightOf(node: PipelineNode): number {
  if (nodeType(node.type).role === "note") return NOTE_H;
  const exits = exitsOf(node).length;
  return exits ? NODE_H + exits * EXIT_H + 4 : NODE_H;
}

/** Where a link leaves a step, from its top. Without `output`, or if it is gone: next to its name. */
export function exitY(node: PipelineNode, output?: string): number {
  const i = output === undefined ? -1 : exitsOf(node).findIndex((e) => e.id === output);
  return i < 0 ? NODE_H / 2 : NODE_H + i * EXIT_H + EXIT_H / 2;
}

/** Between a step and the next one, when it is added with a click. */
const GAP = 80;

/**
 * Where a step added with a click goes: on the right of the one it most likely follows, as
 * pipelines are read, or in `middle`. Lower if something is already there.
 */
export function placeForNew(nodes: PipelineNode[], afterId: string | null, middle: { x: number; y: number }) {
  const after = nodes.find((n) => n.id === afterId && nodeType(n.type).role !== "note");
  const at = after ? { x: after.position.x + NODE_W + GAP, y: after.position.y } : { ...middle };
  const isTaken = (n: PipelineNode) =>
    Math.abs(n.position.x - at.x) < NODE_W && n.position.y < at.y + NODE_H && n.position.y + heightOf(n) > at.y;
  while (nodes.some(isTaken)) at.y += NODE_H + 24;
  return at;
}

/**
 * Compute a left-to-right dagre layout for pipeline nodes and edges.
 * Returns a position map keyed by node id.
 */
export function computeLayout(
  nodes: PipelineNode[],
  edges: PipelineEdge[],
): Record<string, { x: number; y: number }> {
  const g = new dagre.graphlib.Graph();
  g.setDefaultEdgeLabel(() => ({}));

  g.setGraph({
    rankdir: "LR",
    nodesep: 48,
    ranksep: 100,
    marginx: 40,
    marginy: 40,
  });

  for (const node of nodes) {
    g.setNode(node.id, { width: NODE_W, height: heightOf(node) });
  }

  for (const edge of edges) {
    g.setEdge(edge.from, edge.to);
  }

  // Children come after their group, although no edge is drawn between them.
  for (const node of nodes) {
    for (const child of node.children ?? []) {
      if (g.hasNode(child)) g.setEdge(node.id, child);
    }
  }

  dagre.layout(g);

  const positions: Record<string, { x: number; y: number }> = {};
  for (const node of nodes) {
    const pos = g.node(node.id);
    if (pos) {
      // dagre returns center coords; convert to top-left for React Flow
      positions[node.id] = {
        x: Math.round(pos.x - NODE_W / 2),
        y: Math.round(pos.y - heightOf(node) / 2),
      };
    }
  }

  return positions;
}
