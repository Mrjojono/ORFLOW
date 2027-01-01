import type { Pipeline, PipelineNode } from "../types/pipeline";
import type { Part } from "../types/run";
import { nodeType } from "./nodeTypes";

export const PARTS: { extent: Part["extent"]; label: string }[] = [
  { extent: "only", label: "This step only" },
  { extent: "until", label: "Up to this step" },
  { extent: "from", label: "From this step" },
];

/** Steps that a group runs go with it, and the first one alone would do nothing. */
export const canRunPart = (pipeline: Pipeline, node: PipelineNode) => {
  const { role, starts } = nodeType(node.type);
  return role !== "note" && !starts && !pipeline.nodes.some((n) => nodeType(n.type).has_children && n.children?.includes(node.id));
};

/** What will run, to be checked before saying yes. */
export function describePart(pipeline: Pipeline, { extent, step }: Part): string {
  const name = `“${pipeline.nodes.find((n) => n.id === step)?.name ?? step}”`;
  if (extent === "only") return `Only ${name} will run.`;
  return extent === "until" ? `The steps up to ${name} will run.` : `The steps from ${name} on will run.`;
}
