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

export interface Sample {
  output: string;
  results?: Record<string, string>;
}

export interface PipelineNode {
  id: string;
  name: string;
  /** See `lib/nodeTypes.ts`. */
  type: string;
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
  /** Identity of the pipeline to call. Its name in older or imported files. */
  pipeline_ref?: string;
  requires_tools?: string[];
  model?: string;
  loop_model?: string;
  cache?: boolean;
  /** Settings of the types that have their own. */
  config?: Record<string, unknown>;
  /** A result kept to try the steps that follow. */
  sample?: Sample;
  position: { x: number; y: number };
}

export interface PipelineEdge {
  id: string;
  from: string;
  to: string;
  /** Absent means "success". */
  condition?: "success" | "failure" | "always" | string;
  /** Way out of `from` that it starts at, when there are several. */
  output?: string;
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
  /** What it gives to a pipeline that calls it: names, and texts that mention its results. */
  returns?: Record<string, string>;
  nodes: PipelineNode[];
  edges: PipelineEdge[];
  /** Consecutive AI steps continue the same Claude conversation. Off by default. */
  shared_session?: boolean;
  default_model?: string;
  max_cost_usd?: number;
}

export interface PipelineInfo {
  /** What other pipelines call it by. `null`: an older file, not saved since. */
  id: string | null;
  name: string;
  path: string;
  description: string;
  node_count: number;
  /** What a pipeline that calls it can give to it, with the usual values. */
  variables: Record<string, string>;
  /** What it gives back. */
  returns: string[];
}
