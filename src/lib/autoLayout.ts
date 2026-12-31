import dagre from "@dagrejs/dagre";
import type { PipelineNode, PipelineEdge } from "../types/pipeline";

/** Every step has the same size: nothing to measure, whatever it shows. */
export const NODE_W = 220;
export const NODE_H = 56;
/** A note holds a few lines. */
export const NOTE_H = 96;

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
    g.setNode(node.id, { width: NODE_W, height: NODE_H });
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
        y: Math.round(pos.y - NODE_H / 2),
      };
    }
  }

  return positions;
}
