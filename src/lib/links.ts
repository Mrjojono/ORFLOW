import type { Pipeline } from "../types/pipeline";
import { nodeType } from "./nodeTypes";

/** The group that runs each step, when it is inside one. */
function groupsOf(pipeline: Pipeline): Map<string, string> {
  const groups = new Map<string, string>();
  for (const node of pipeline.nodes) {
    if (!nodeType(node.type).has_children) continue;
    for (const child of node.children ?? []) if (child !== node.id && !groups.has(child)) groups.set(child, node.id);
  }
  return groups;
}

/** Why these two steps cannot be linked. Null if they can. `output`: the way out of the first one. */
export function linkProblem(pipeline: Pipeline, from: string, to: string, output?: string): string | null {
  const [source, target] = [from, to].map((id) => pipeline.nodes.find((n) => n.id === id));
  if (!source || !target) return "One of these steps no longer exists";
  if (from === to) return "A step cannot follow itself. To try it again after a failure, set its number of attempts.";
  if (!nodeType(source.type).exit) return `Nothing can follow "${source.name}"`;
  if (!nodeType(target.type).entry) return `"${target.name}" cannot follow another step`;
  if (pipeline.edges.some((e) => e.from === from && e.to === to && e.output === output)) return "These steps are already linked";
  const groups = groupsOf(pipeline);
  if (groups.get(to) === from) return `"${source.name}" already runs "${target.name}"`;
  if (groups.get(from) === to) return `"${target.name}" already runs "${source.name}"`;
  return null;
}

/** Would this link lead back to a step that comes before? A group counts as one step. */
export function goesBack(pipeline: Pipeline, from: string, to: string): boolean {
  const groups = groupsOf(pipeline);
  const outermost = (id: string) => {
    for (let i = 0; i <= groups.size && groups.has(id); i++) id = groups.get(id)!;
    return id;
  };
  const reaches = (place: (id: string) => string) => {
    const [start, end] = [place(to), place(from)];
    if (start === end) return false; // inside one group
    const seen = new Set([start]);
    for (const at of seen) {
      for (const e of pipeline.edges) if (place(e.from) === at) seen.add(place(e.to));
    }
    return seen.has(end);
  };
  return reaches((id) => id) || reaches(outermost);
}
