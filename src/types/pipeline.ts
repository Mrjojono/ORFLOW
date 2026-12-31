export type NodeType =
  | "ai-task"
  | "shell"
  | "git"
  | "parallel"
  | "loop"
  | "approval-gate"
  | "sub-pipeline"
  | "comment";

export interface ValidationError {
  nodeId?: string;
  severity: "error" | "warning";
  message: string;
}

export interface SecretInfo {
  name: string;
}

export interface RetryPolicy {
  max: number;
  delay: number;
}

export interface PipelineNode {
  id: string;
  name: string;
  type: NodeType;
  instructions: string;
  agent?: string;
  inputs: string[];
  outputs: string[];
  retry?: RetryPolicy;
  timeout?: number;
  children?: string[];
  loop_separator?: string;
  max_iterations?: number;
  loop_timeout?: number;
  pipeline_ref?: string;
  requires_tools?: string[];
  model?: string;
  loop_model?: string;
  cache?: boolean;
  position: { x: number; y: number };
}

export interface PipelineEdge {
  id: string;
  from: string;
  to: string;
  /** Absent means "success". */
  condition?: "success" | "failure" | "always" | string;
}

export interface PipelineVariables {
  [key: string]: string;
}

export interface Pipeline {
  /** Stable identity, set by the backend on first save. */
  id?: string;
  /** Rules the file follows, set by the backend on save. Before 1, a link without a condition meant "always". */
  format?: number;
  name: string;
  description: string;
  version: string;
  variables: PipelineVariables;
  nodes: PipelineNode[];
  edges: PipelineEdge[];
  /** Consecutive AI steps continue the same Claude conversation. Off by default. */
  shared_session?: boolean;
  default_model?: string;
  max_cost_usd?: number;
}

export interface PipelineInfo {
  name: string;
  path: string;
  description: string;
  node_count: number;
}

// Node type metadata for the palette
export interface NodeTypeMeta {
  label: string;
  friendlyLabel: string;
  description: string;
  /** A token of globals.css, so that it follows the theme. */
  color: string;
  icon: string;
  isAdvanced: boolean;
}

export const NODE_TYPE_META: Record<NodeType, NodeTypeMeta> = {
  "ai-task":       { label: "AI Task",       friendlyLabel: "AI Step",              description: "Ask Claude to do something with your code",           color: "var(--node-ai)", icon: "brain",    isAdvanced: false },
  "shell":         { label: "Shell",         friendlyLabel: "Run Command",          description: "Execute a shell command",                            color: "var(--node-shell)", icon: "terminal", isAdvanced: false },
  "git":           { label: "Git",           friendlyLabel: "Git Action",           description: "Run a git operation",                                color: "var(--node-git)", icon: "git",      isAdvanced: false },
  "parallel":      { label: "Parallel",      friendlyLabel: "Parallel Group",       description: "Run multiple steps at the same time",                color: "var(--node-parallel)", icon: "layers",   isAdvanced: true  },
  "loop":          { label: "Loop",          friendlyLabel: "Repeat",               description: "Repeat steps for each item in a list",               color: "var(--node-loop)", icon: "loop",     isAdvanced: true  },
  "approval-gate": { label: "Approval Gate", friendlyLabel: "Wait for Approval",    description: "Pause and wait for you to approve before continuing", color: "var(--node-approval)", icon: "shield",   isAdvanced: false },
  "sub-pipeline":  { label: "Sub-pipeline",  friendlyLabel: "Run Another Pipeline", description: "Run a different pipeline as a step",                 color: "var(--node-sub)", icon: "workflow", isAdvanced: true  },
  "comment":       { label: "Comment",       friendlyLabel: "Note",                 description: "Add a note to the canvas (doesn't execute)",         color: "var(--node-comment)", icon: "message",  isAdvanced: false },
};
