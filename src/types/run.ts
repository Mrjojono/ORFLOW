import type { Pipeline } from "./pipeline";
import type { TaskRef } from "./task";

export type NodeStatus =
  | "Pending"
  | "Running"
  | "Success"
  | "Failed"
  | "Skipped"
  | "Cancelled";

export interface NodeResult {
  node_id: string;
  /** Readable name, useful for steps of a sub-pipeline. */
  node_name?: string;
  status: NodeStatus;
  exit_code: number | null;
  output: string;
  started_at: string | null;
  finished_at: string | null;
  attempt: number;
  cost_usd: number | null;
  /** What a model read and wrote. */
  tokens?: { input: number; output: number } | null;
}

/** How a run was asked for. Mirrors `core/src/how.rs`. */
export interface How {
  /** What started it. Absent: the user. */
  by?: "schedule" | "files";
  files?: string[];
  /** Absent: the whole pipeline. */
  part?: Part;
  /** The run whose results are used by the steps of that part. */
  after?: string;
  /** The task it works on. */
  task?: number;
  /** Steps that have test data give it instead of doing their work. */
  samples?: boolean;
}

/** `until`: the step and all it needs. `from`: the step and all that follows. */
export interface Part {
  extent: "until" | "from" | "only";
  step: string;
}

/** A pipeline that may start by itself. Mirrors `core/src/triggers.rs`. */
export interface TriggerView {
  project_path: string;
  pipeline_id: string;
  pipeline_name: string | null;
  /** `null`: it waits for files, or for its problem to be solved. */
  next_at: string | null;
  last_run_at: string | null;
  problem: string | null;
  /** Why it did not start the last time. */
  missed: { at: string; why: string } | null;
}

export interface RunState {
  run_id: string;
  pipeline_name: string;
  pipeline_id?: string | null;
  project_path?: string | null;
  /** When it was asked for, then when it started. */
  started_at?: string;
  /** `queued`, `running`, `paused`, or how it ended. */
  status: string;
  node_results: Record<string, NodeResult>;
  current_node: string | null;
  total_cost_usd: number;
  how?: How;
  seq?: number;
}

/** What an AI step does while it works. Mirrors `core/src/work.rs`. */
export interface Work {
  agent: string | null;
  /** The one that answers, as soon as it is known. */
  model: string | null;
  task: string;
  /** The last ones, oldest first. */
  tools: ToolUse[];
  /** All of them. */
  tool_count: number;
  /** Tokens read so far. Those written are only known at the end. */
  read: number;
}

export interface ToolUse {
  id: string;
  name: string;
  /** A file, a command, an address… */
  target: string;
  /** Set if an agent started by Claude itself uses it. */
  parent?: string;
  started_at: string;
  finished_at: string | null;
  failed: boolean;
}

/** A run, with what is needed to show it from nothing. */
export interface RunView {
  state: RunState;
  logs: Record<string, string[]>;
  agents: Record<string, Work>;
  questions: ApprovalRequest[];
  /** Number of the last event it contains. */
  seq: number;
}

export interface RunStateDelta {
  run_id: string;
  status?: string;
  current_node?: string | null;
  total_cost_usd?: number;
  node_result?: NodeResult;
  /** Each run numbers its events. */
  seq?: number;
}

export interface NodeLogEvent {
  run_id: string;
  node_id: string;
  line: string;
  seq?: number;
}

export interface AgentUpdate {
  run_id: string;
  node_id: string;
  work: Work;
  seq?: number;
}

export interface NodeLogBatchEvent {
  run_id: string;
  node_id: string;
  lines: string[];
  seq?: number;
}

export interface ApprovalRequest {
  run_id: string;
  request_id: string;
  node_id: string;
  name: string;
  /** What to check before answering. */
  message?: string | null;
  /** For a command to confirm: why, and what would run. */
  reason?: string | null;
  command?: string | null;
  /** The answer may come with a text. */
  comment?: boolean;
  asked_at?: string;
  /** When it is too late to answer, and what happens then. */
  until?: string | null;
  silence_approves?: boolean;
  seq?: number;
}

const FINISHED = ["success", "failed", "cancelled", "budget_exceeded", "interrupted"];

export const isFinished = (status: string) => FINISHED.includes(status);
/** Everything that stopped before its end can continue from there. */
export const canResume = (status: string) => isFinished(status) && status !== "success";

// Persisted DB types
export interface RunRow {
  id: string;
  pipeline_name: string;
  started_at: string;
  finished_at: string | null;
  status: string;
  trigger_input: string | null;
  resumed_from: string | null;
  how?: How;
  failed_node_id: string | null;
  failed_step: string | null;
  /** Steps that ended, those that failed, and what they cost. */
  steps: number;
  failed_steps: number;
  cost_usd: number;
  /** `null`: made before projects were recorded. */
  project_path: string | null;
  /** The task it works on. */
  task?: TaskRef | null;
}

export interface RunStepRow {
  id: number;
  run_id: string;
  node_id: string;
  node_name: string | null;
  started_at: string | null;
  finished_at: string | null;
  status: string;
  exit_code: number | null;
  log_output: string | null;
  attempt: number;
  cost_usd: number | null;
  model: string | null;
  approval_state: string | null;
  instructions_hash: string | null;
  /** Unique place in the run, turns of loops and called pipelines included: `loop[0]/step`. */
  step_key: string | null;
  tokens: { input: number; output: number } | null;
  results: Record<string, string>;
}

/** Which runs of the history to show. Mirrors `RunFilter` in `core/src/db.rs`. */
export interface RunFilter {
  whose: "all" | "unsorted" | { project: string };
  text?: string;
  /** Empty: all of them. */
  statuses?: string[];
  by?: "user" | "schedule" | "files" | null;
  since?: string | null;
  /** The last one already shown: when it started, and its id. */
  after?: [string, string] | null;
}

export interface RunPage {
  runs: RunRow[];
  /** All those that match, shown or not. */
  total: number;
}

/** What changed in the folder of the project during a run, by it or not. */
export interface FileChanges {
  created: string[];
  changed: string[];
  deleted: string[];
  /** How many others are not in these lists. */
  more: number;
}

export interface RunDetails {
  run: RunRow;
  steps: RunStepRow[];
  approvals: ApprovalRow[];
  /** `null`: not known. */
  files: FileChanges | null;
  /** As it was when it ran. `null`: an older version did not keep it. */
  pipeline: Pipeline | null;
}

/** What can be spent in a month, and what was. */
export interface Budget {
  /** `null`: all projects together. */
  project_path: string | null;
  limit_usd: number;
  spent_usd: number;
}

export interface ModelCost {
  /** Empty: it was not recorded. */
  model: string;
  cost_usd: number;
  /** How many times its cost is not known. */
  unknown: number;
  tokens: { input: number; output: number };
}

export interface ProjectCost {
  project_path: string | null;
  cost_usd: number;
  runs: number;
}

/** A question asked during a run, and what was answered. */
export interface ApprovalRow {
  node_name: string;
  reason: string | null;
  command: string | null;
  requested_at: string;
  decided_at: string | null;
  /** `null`: the run stopped before an answer. */
  decision: "approved" | "rejected" | "no answer" | "approved without an answer" | null;
  comment: string | null;
}

export interface RunCost {
  run_id: string;
  pipeline_name: string;
  started_at: string;
  cost_usd: number;
  duration_secs: number | null;
}

export interface UsageStats {
  total_cost_usd: number;
  total_runs: number;
  total_ai_steps: number;
  avg_cost_per_run: number;
  avg_cost_per_ai_step: number;
  avg_duration_secs: number | null;
  runs: RunCost[];
  top_nodes: NodeCostEntry[];
  top_pipelines: PipelineCostEntry[];
  models: ModelCost[];
  /** Empty when a single one was asked for. */
  projects: ProjectCost[];
}

export interface NodeCostEntry {
  node_name: string;
  node_id: string;
  run_id: string;
  pipeline_name: string;
  cost_usd: number;
  started_at: string;
  duration_secs: number | null;
}

export interface PipelineCostEntry {
  pipeline_name: string;
  project_path: string | null;
  total_cost_usd: number;
  run_count: number;
  avg_cost_per_run: number;
  avg_duration_secs: number | null;
}

export interface RunEstimate {
  ai_node_count: number;
  shell_node_count: number;
  other_node_count: number;
  avg_ai_node_cost: number | null;
  estimated_low: number | null;
  estimated_high: number | null;
  has_historical_data: boolean;
}
