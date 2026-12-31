import type { Pipeline } from "../types/pipeline";
import { isKnownType, missingFields, nodeType } from "./nodeTypes";

export interface ValidationError {
  nodeId?: string;
  severity: "error" | "warning";
  message: string;
}

export function validatePipeline(pipeline: Pipeline): ValidationError[] {
  const errors: ValidationError[] = [];

  // 1. Check for disconnected nodes (no incoming or outgoing edges)
  // Collect nodes that are children of a parallel or loop node (implicitly connected)
  const childOfGroup = new Set<string>();
  for (const node of pipeline.nodes) {
    if (nodeType(node.type).has_children && node.children?.length) {
      for (const cid of node.children) childOfGroup.add(cid);
    }
  }
  for (const node of pipeline.nodes) {
    if (nodeType(node.type).role === "note") continue; // notes don't need connections
    if (childOfGroup.has(node.id)) continue; // implicitly connected via parent
    if (nodeType(node.type).has_children && node.children?.length) continue; // and the parent through them
    const hasIncoming = pipeline.edges.some((e) => e.to === node.id);
    const hasOutgoing = pipeline.edges.some((e) => e.from === node.id);
    if (!hasIncoming && !hasOutgoing && pipeline.nodes.length > 1) {
      errors.push({
        nodeId: node.id,
        severity: "warning",
        message: `Node "${node.name}" is disconnected (no edges)`,
      });
    }
  }

  // 2. Each type says what it needs
  for (const node of pipeline.nodes) {
    const problem = (message: string) => errors.push({ nodeId: node.id, severity: "error", message });
    if (!isKnownType(node.type)) {
      problem(`Node "${node.name}": this version of AgentFlow does not know the step type "${node.type}"`);
    }
    for (const field of missingFields(node)) problem(`Node "${node.name}": "${field.label}" is empty`);
  }

  const starts = pipeline.nodes.filter((n) => nodeType(n.type).starts);
  for (const node of starts.slice(1)) {
    errors.push({ nodeId: node.id, severity: "error", message: `Node "${node.name}": "${starts[0].name}" already says when this pipeline starts` });
  }

  // 3. Cycle detection using Kahn's algorithm
  // Exclude conditional (failure/success) back-edges — these are intentional
  // retry/recovery loops handled by the executor, not true DAG violations.
  const inDegree = new Map<string, number>();
  const adj = new Map<string, string[]>();
  for (const node of pipeline.nodes) {
    inDegree.set(node.id, 0);
    adj.set(node.id, []);
  }
  for (const edge of pipeline.edges) {
    if (edge.condition || edge.output) continue; // conditional edges can form retry loops
    adj.get(edge.from)?.push(edge.to);
    inDegree.set(edge.to, (inDegree.get(edge.to) ?? 0) + 1);
  }
  const queue: string[] = [];
  for (const [id, deg] of inDegree) {
    if (deg === 0) queue.push(id);
  }
  let visited = 0;
  while (queue.length > 0) {
    const id = queue.shift()!;
    visited++;
    for (const neighbor of adj.get(id) ?? []) {
      const newDeg = (inDegree.get(neighbor) ?? 1) - 1;
      inDegree.set(neighbor, newDeg);
      if (newDeg === 0) queue.push(neighbor);
    }
  }
  if (visited < pipeline.nodes.length) {
    errors.push({
      severity: "error",
      message: "Pipeline contains a cycle — nodes cannot reference each other in a loop",
    });
  }

  // Children that no longer exist
  const ids = new Set(pipeline.nodes.map((n) => n.id));
  for (const node of pipeline.nodes) {
    const missing = (node.children ?? []).filter((id) => !ids.has(id)).length;
    if (missing > 0) {
      errors.push({
        nodeId: node.id,
        severity: "error",
        message: `Group "${node.name}" refers to ${missing} deleted step${missing > 1 ? "s" : ""}`,
      });
    }
  }

  return errors;
}
