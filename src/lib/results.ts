import type { Pipeline, PipelineInfo, PipelineNode } from "../types/pipeline";
import { calledPipeline } from "./calledPipeline";
import { nodeType, resultNames } from "./nodeTypes";

/** A result that a text can mention, and the way to write it. */
export interface Result {
  ref: string;
  label: string;
}

function resultsOf(node: PipelineNode, pipelines: PipelineInfo[]): Result[] {
  const whole = { ref: `{output.${node.id}}`, label: node.name };
  const returns = (node.pipeline_ref && calledPipeline(pipelines, node.pipeline_ref)?.returns) || [];
  // With a single one, it is the result of the step
  const names = [...(returns.length > 1 ? returns : []), ...resultNames(node)];
  return [whole, ...names.map((name) => ({ ref: `{output.${node.id}.${name}}`, label: `${node.name} › ${name}` }))];
}

const isStep = (node: PipelineNode) => nodeType(node.type).role !== "note";

/** Results of the whole pipeline, once it is over. */
export const allResults = (pipeline: Pipeline, pipelines: PipelineInfo[]): Result[] =>
  pipeline.nodes.filter(isStep).flatMap((n) => resultsOf(n, pipelines));

/** Results a step can use: those of the steps that lead to it, to its group, and of those it runs. */
export function resultsFor(pipeline: Pipeline, node: PipelineNode, pipelines: PipelineInfo[]): Result[] {
  const seen = new Set([node.id]);
  const before = new Set<string>(node.children);
  for (const id of seen) {
    const parent = pipeline.nodes.find((n) => nodeType(n.type).has_children && n.children?.includes(id));
    if (parent) {
      seen.add(parent.id);
      // The steps of a loop also see its previous turn
      if (nodeType(parent.type).repeats) parent.children?.forEach((c) => before.add(c));
    }
    for (const e of pipeline.edges) if (e.to === id) {
      seen.add(e.from);
      before.add(e.from);
    }
  }
  before.delete(node.id);
  return pipeline.nodes.filter((n) => before.has(n.id) && isStep(n)).flatMap((n) => resultsOf(n, pipelines));
}
