import type { PipelineNode } from "../types/pipeline";
import { listNodeTypes } from "./tauri";

/** How a setting is edited. Mirrors `Input` in `core/src/nodes/mod.rs`. */
export type NodeInput =
  | { kind: "text" | "code" | "switch" | "list" | "separator" | "agent" | "model" | "pipeline" | "steps" }
  | { kind: "number"; min: number; max: number };

export interface NodeField {
  /** Property of the node: `instructions`, or `config.<name>`. */
  key: string;
  label: string;
  help: string;
  placeholder: string;
  input: NodeInput;
  required: boolean;
  advanced: boolean;
}

/** A kind of step, as described by the engine. The interface knows none of them by name. */
export interface NodeType {
  type: string;
  label: string;
  description: string;
  friendly_label: string;
  friendly_description: string;
  icon: string;
  advanced: boolean;
  /** `step` does something, `group` runs other steps, `note` does nothing. */
  role: "step" | "group" | "note";
  has_children: boolean;
  repeats: boolean;
  ai: boolean;
  commands: boolean;
  retries: boolean;
  asks: boolean;
  /** Links can arrive at it, and start from it. */
  entry: boolean;
  exit: boolean;
  fields: NodeField[];
}

let types = new Map<string, NodeType>();

export function setNodeTypes(list: NodeType[]) {
  types = new Map(list.map((t) => [t.type, t]));
}

/** Before the first screen: everything that shows a step needs it. */
export async function loadNodeTypes() {
  setNodeTypes(await listNodeTypes());
}

export const nodeTypes = (): NodeType[] => [...types.values()];

export const isKnownType = (type: string) => types.has(type);

/** A type made by a newer version is still shown, and its settings are left alone. */
export function nodeType(type: string): NodeType {
  return types.get(type) ?? {
    type, label: type, description: "", friendly_label: type, friendly_description: "", icon: "unknown",
    advanced: true, role: "step", has_children: false, repeats: false, ai: false, commands: false,
    retries: false, asks: false, entry: true, exit: true, fields: [],
  };
}

const CONFIG = "config.";

export function getSetting(node: PipelineNode, key: string): unknown {
  return key.startsWith(CONFIG)
    ? node.config?.[key.slice(CONFIG.length)]
    : (node as unknown as Record<string, unknown>)[key];
}

const isEmpty = (value: unknown) =>
  value === undefined || value === null || value === false || value === "" || (Array.isArray(value) && value.length === 0);

/** Nothing useful was given: a text made of spaces does not count. */
export const isUnset = (value: unknown) => isEmpty(typeof value === "string" ? value.trim() : value);

/** What to change in the node to give it these settings. An empty one is removed from the file. */
export function withSettings(node: PipelineNode, settings: Record<string, unknown>): Partial<PipelineNode> {
  const updates: Record<string, unknown> = {};
  const config = { ...node.config };
  let configured = false;
  for (const [key, value] of Object.entries(settings)) {
    const kept = isEmpty(value) ? undefined : value;
    if (key.startsWith(CONFIG)) {
      configured = true;
      if (kept === undefined) delete config[key.slice(CONFIG.length)];
      else config[key.slice(CONFIG.length)] = kept;
    } else {
      updates[key] = key === "instructions" ? value ?? "" : kept;
    }
  }
  if (configured) updates.config = Object.keys(config).length > 0 ? config : undefined;
  return updates;
}

/** What a step does, in a few words for the canvas. */
export function summary(node: PipelineNode): string {
  if (node.instructions) return node.instructions;
  return nodeType(node.type).fields
    .filter((f) => f.key.startsWith(CONFIG) && !isUnset(getSetting(node, f.key)))
    .map((f) => `${f.label}: ${String(getSetting(node, f.key))}`)
    .join("\n");
}
