import type { PipelineNode } from "../types/pipeline";
import { isOfService } from "./providers";
import { listNodeTypes } from "./tauri";

/** How a setting is edited. Mirrors `Input` in `core/src/nodes/mod.rs`. */
export type NodeInput =
  | { kind: "text" | "code" | "line" | "switch" | "list" | "separator" | "agent" | "model" | "anymodel" | "pipeline" | "steps" | "secret" }
  | { kind: "number"; min: number; max: number }
  | { kind: "choice" | "several"; options: Option[] }
  | { kind: "rules"; tests: Test[] }
  | { kind: "branches"; tests: Test[]; otherwise: Option }
  | { kind: "arguments" }
  | { kind: "pairs"; gives: boolean }
  | { kind: "shape"; types: Option[] };

interface Option { value: string; label: string }

/** A way to compare a value. `with`: it needs something to compare it with. */
export interface Test { id: string; label: string; with: boolean }

export interface Rule { value: string; test: string; with?: string }

/** `any`: one true rule is enough. Mirrors `core/src/rules.rs`. */
export interface Rules { any?: boolean; rules: Rule[] }

export interface Branch extends Rules { id: string; name: string }

/** Something the answer of a model has to hold. */
export interface AnswerPart { name: string; type?: string; about?: string }

/** A way out of a step. Links refer to its id. */
export interface Exit { id: string; name: string }

export interface NodeField {
  /** Property of the node: `instructions`, or `config.<name>`. */
  key: string;
  label: string;
  help: string;
  placeholder: string;
  input: NodeInput;
  required: boolean;
  advanced: boolean;
  /** What a new step starts with. */
  initial?: unknown;
  /** Only makes sense when this other setting has one of these values. */
  only?: [key: string, values: string[]];
  /** Only makes sense with a model of Claude. */
  claude?: boolean;
  /** Its value says enough: no need for its label. */
  plain?: boolean;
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
  /** It says when the pipeline starts. */
  starts: boolean;
  /** Links can arrive at it, and start from it. */
  entry: boolean;
  exit: boolean;
  /** Results it always gives besides its output. */
  results: string[];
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
    retries: false, asks: false, starts: false, entry: true, exit: true, results: [], fields: [],
  };
}

const CONFIG = "config.";

export function getSetting(node: PipelineNode, key: string): unknown {
  return key.startsWith(CONFIG)
    ? node.config?.[key.slice(CONFIG.length)]
    : (node as unknown as Record<string, unknown>)[key];
}

/** Does this setting make sense, given the others? */
export const isShown = ({ only, claude }: NodeField, get: (key: string) => unknown) =>
  (!only || only[1].includes(String(get(only[0]) ?? ""))) && !(claude && isOfService(get("model")));

/** The settings of a step that make sense now. */
const shownFields = (node: PipelineNode) => nodeType(node.type).fields.filter((f) => isShown(f, (key) => getSetting(node, key)));

/** Required settings that are empty. */
export const missingFields = (node: PipelineNode) => shownFields(node).filter((f) => f.required && isUnset(getSetting(node, f.key)));

export const branchesOf = (value: unknown): Branch[] => (Array.isArray(value) ? value : []);

/** Ways out of a step whose result decides which one is taken. Empty: a single one. */
export function exitsOf(node: PipelineNode): Exit[] {
  for (const { key, input } of nodeType(node.type).fields) {
    if (input.kind !== "branches") continue;
    return [
      ...branchesOf(getSetting(node, key)).map(({ id, name }) => ({ id, name })),
      { id: input.otherwise.value, name: input.otherwise.label },
    ];
  }
  return NO_EXITS;
}
const NO_EXITS: Exit[] = [];

/** Results of a step that have a name, written `{output.step.name}`. */
export function resultNames(node: PipelineNode): string[] {
  const { results, fields } = nodeType(node.type);
  const named = fields.flatMap(({ key, input }) => {
    const value = getSetting(node, key);
    if (input.kind === "pairs" && input.gives) return Object.keys(value ?? {});
    if (input.kind === "shape" && Array.isArray(value)) return (value as AnswerPart[]).map((p) => p.name).filter(Boolean);
    return [];
  });
  return [...named, ...results];
}

/** Settings of a new step. */
export function initialSettings(type: string): Partial<PipelineNode> {
  const given = nodeType(type).fields.filter((f) => f.initial !== undefined);
  return withSettings({} as PipelineNode, Object.fromEntries(given.map((f) => [f.key, f.initial])));
}

const isEmpty = (value: unknown) =>
  value === undefined || value === null || value === false || value === "" || (typeof value === "object" && Object.keys(value).length === 0);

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

/** A setting in a few words. Null: there is no short way to say it. */
function describe({ label, input, plain }: NodeField, value: unknown): string | null {
  const named = "options" in input ? [value].flat().map((v) => input.options.find((o) => o.value === v)?.label ?? String(v)).join(", ") : null;
  if (plain) return named ?? String(value);
  switch (input.kind) {
    case "rules":
    case "secret":
    case "switch":
      return null;
    case "branches":
      return branchesOf(value).map((b) => b.name).join(" / ");
    case "shape":
      return `${label}: ${(value as AnswerPart[]).map((p) => p.name).join(", ")}`;
    case "pairs":
    case "arguments":
      return `${label}: ${Object.keys(value as object).join(", ")}`;
    case "choice":
    case "several":
      return `${label}: ${named}`;
    default:
      return `${label}: ${String(value)}`;
  }
}

/** What a step does, in a few words for the canvas. */
export function summary(node: PipelineNode): string {
  const fields = shownFields(node);
  if (node.instructions && (fields.some((f) => f.key === "instructions") || !isKnownType(node.type))) return node.instructions;
  const lines: string[] = [];
  let gap = false;
  for (const field of fields) {
    const value = getSetting(node, field.key);
    const line = field.key.startsWith(CONFIG) && !isUnset(value) ? describe(field, value) : null;
    if (line === null) continue;
    // "Every … hours", then 2
    if (gap && field.plain) lines.push(lines.pop()!.replace("…", line));
    else lines.push(line);
    gap = field.input.kind === "choice" && line.includes("…");
  }
  return lines.join("\n");
}
