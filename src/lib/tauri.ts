import type { Provider, ProviderDraft, Runtime, RuntimeFound } from "../types/provider";
import type { Activity, Feedback, Task, TaskState } from "../types/task";
import type { Dialog } from "../stores/uiStore";
import type { NodeType } from "./nodeTypes";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AgentInfo, AgentContent } from "../types/agent";
import type { AppSettings, UpdateCheck } from "../types/settings";
import type { Brief, BriefView, ProjectInfo, RecentProjects } from "../types/project";
import type { Pipeline, PipelineInfo, Sample } from "../types/pipeline";
import type { Budget, How, RunDetails, RunFilter, RunPage, RunView, RunRow, TriggerView, UsageStats } from "../types/run";
import type { Pipeline as RunPipeline } from "../types/pipeline";
import type { LogInfo } from "../types/errorLog";
import type { Policy } from "../types/policy";

// Agent CRUD
export async function listAgents(projectPath: string): Promise<AgentInfo[]> {
  return invoke("list_agents", { projectPath });
}

export async function readAgent(path: string): Promise<AgentContent> {
  return invoke("read_agent", { path });
}

export async function writeAgent(path: string, content: string): Promise<void> {
  return invoke("write_agent", { path, content });
}

export async function deleteAgent(path: string): Promise<void> {
  return invoke("delete_agent", { path });
}

export async function createAgent(
  projectPath: string,
  name: string,
  content: string,
): Promise<string> {
  return invoke("create_agent", { projectPath, name, content });
}

// Project management
/** Must come before any other call about this project. */
export async function openProject(projectPath: string): Promise<ProjectInfo> {
  return invoke("open_project", { projectPath });
}

export async function trustProject(projectPath: string, trusted: boolean): Promise<void> {
  return invoke("trust_project", { projectPath, trusted });
}

export async function getPolicy(projectPath: string): Promise<Policy> {
  return invoke("get_policy", { projectPath });
}

export async function setPolicy(projectPath: string, policy: Policy): Promise<void> {
  return invoke("set_policy", { projectPath, policy });
}

export async function initProject(projectPath: string): Promise<void> {
  return invoke("init_project", { projectPath });
}

export async function getRecentProjects(): Promise<RecentProjects> {
  return invoke("get_recent_projects");
}

export async function addRecentProject(projectPath: string): Promise<void> {
  return invoke("add_recent_project", { projectPath });
}

export async function removeRecentProject(projectPath: string): Promise<void> {
  return invoke("remove_recent_project", { projectPath });
}

export async function detectProjectFromCwd(): Promise<string | null> {
  return invoke("detect_project_from_cwd");
}

// Pipeline CRUD
export const listNodeTypes = () => invoke<NodeType[]>("list_node_types");

export async function listPipelines(
  projectPath: string,
): Promise<PipelineInfo[]> {
  return invoke("list_pipelines", { projectPath });
}

export async function readPipeline(path: string): Promise<Pipeline> {
  return invoke("read_pipeline", { path });
}

/** Save a pipeline to the file it came from, or as a new one when `path` is null. */
export async function savePipeline(
  projectPath: string,
  pipeline: Pipeline,
  path: string | null,
): Promise<{ path: string; pipeline: Pipeline }> {
  return invoke("save_pipeline", { projectPath, pipeline, path });
}

export async function deletePipeline(
  projectPath: string,
  path: string,
): Promise<void> {
  return invoke("delete_pipeline", { projectPath, path });
}

export async function generatePipeline(
  prompt: string,
  cliPath: string,
  projectPath: string,
): Promise<Pipeline> {
  return invoke("generate_pipeline", {
    prompt,
    cliPath,
    projectPath,
  });
}

/** Bring an older pipeline up to date, until a question only the user can answer. */
export async function upgradePipeline(
  pipeline: Pipeline,
  answer: string | null = null,
): Promise<{ pipeline: Pipeline; question: Dialog | null; problem: string | null }> {
  return invoke("upgrade_pipeline", { pipeline, answer });
}

/** Resolves to null if the user chose no file. */
export async function importPipelineFile(): Promise<(Partial<Pipeline> & { name: string }) | null> {
  return invoke("import_pipeline_file");
}

/** Resolves to false if the user chose no file. */
export async function exportPipelineFile(projectPath: string, pipeline: Pipeline): Promise<boolean> {
  return invoke("export_pipeline_file", { projectPath, pipeline });
}

// File watcher
export async function startWatching(projectPath: string): Promise<void> {
  return invoke("start_watching", { projectPath });
}

export async function stopWatching(): Promise<void> {
  return invoke("stop_watching");
}

// Executor
export async function startRun(
  pipeline: Pipeline,
  inputs: Record<string, string>,
  claudeCliPath: string,
  projectPath: string,
  how: How = {},
): Promise<string> {
  return invoke("start_run", {
    pipeline,
    inputs,
    claudeCliPath,
    projectPath,
    how,
  });
}

/** The steps that are running go on to their end, no other one starts. */
export async function pauseRun(runId: string, paused: boolean): Promise<void> {
  return invoke("pause_run", { runId, paused });
}

/** What a step gave in a run, whole. */
export async function getStepResult(runId: string, nodeId: string): Promise<Sample> {
  return invoke("get_step_result", { runId, nodeId });
}

/** Pipelines that may start by themselves, in every project. */
export async function listTriggers(): Promise<TriggerView[]> {
  return invoke("list_triggers");
}

/** It follows what is saved in the file of the pipeline. */
export async function setTrigger(projectPath: string, pipelineId: string, on: boolean): Promise<void> {
  return invoke("set_trigger", { projectPath, pipelineId, on });
}

/** Stop one step, and nothing else. `again`: to start it over. */
export async function stopStep(runId: string, nodeId: string, again: boolean): Promise<void> {
  return invoke("stop_step", { runId, nodeId, again });
}

export async function cancelRun(runId: string): Promise<void> {
  return invoke("cancel_run", { runId });
}

export async function respondToApproval(
  runId: string,
  requestId: string,
  approved: boolean,
  comment?: string,
): Promise<void> {
  return invoke("respond_to_approval", { runId, requestId, approved, comment });
}

/** Runs in progress or waiting, in every project. */
export async function listLiveRuns(): Promise<RunView[]> {
  return invoke("list_live_runs");
}

/** A run of the history, with its results and its logs if they are still kept. */
export async function getPastRun(runId: string): Promise<RunView> {
  return invoke("get_past_run", { runId });
}

/** Room taken by the logs, in bytes. */
export async function getLogsSize(): Promise<number> {
  return invoke("get_logs_size");
}

/** `null`: the runs made before projects were recorded. */
export async function listRunHistory(projectPath: string | null, limit?: number): Promise<RunRow[]> {
  return invoke("list_run_history", { projectPath, limit: limit ?? null });
}

/** Look in the whole history, the latest first. */
export async function searchRuns(filter: RunFilter, limit: number): Promise<RunPage> {
  return invoke("search_runs", { filter, limit });
}

export async function getRunDetails(runId: string): Promise<RunDetails> {
  return invoke("get_run_details", { runId });
}

/** The files that changed during a run are known a little after its end. */
export const onRunFiles = (then: (runId: string) => void) =>
  listen<{ run_id: string }>("run-files", ({ payload }) => then(payload.run_id));

/** What can be spent this month, and what was. */
export async function listBudgets(): Promise<Budget[]> {
  return invoke("list_budgets");
}

/** `null`: no limit. */
export async function setProjectBudget(projectPath: string, limitUsd: number | null): Promise<void> {
  return invoke("set_project_budget", { projectPath, limitUsd });
}

export async function resumeRun(
  originalRunId: string,
  onScreen: RunPipeline | null,
  claudeCliPath: string,
  projectPath: string,
): Promise<string> {
  return invoke("resume_run", {
    originalRunId,
    onScreen,
    claudeCliPath,
    projectPath,
  });
}

/** `null`: all projects together, from the start. */
export async function getUsageStats(projectPath: string | null, since: string | null = null): Promise<UsageStats> {
  return invoke("get_usage_stats", { projectPath, since });
}

export interface RunEstimate {
  ai_node_count: number;
  shell_node_count: number;
  other_node_count: number;
  avg_ai_cost: number | null;
  estimated_low: number | null;
  estimated_high: number | null;
  max_cost_usd: number | null;
  /** Steps that could give their test data instead of doing their work. */
  sample_count: number;
}

export async function estimateRun(pipeline: Pipeline, projectPath: string, how: How): Promise<RunEstimate> {
  return invoke("estimate_run", { pipeline, projectPath, how });
}

/** Show a page in the browser. Only those of the project and of Claude Code. */
export async function openLink(link: string): Promise<void> {
  return invoke("open_link", { link });
}

// New versions of the app
export async function checkUpdate(): Promise<UpdateCheck> {
  return invoke("check_update");
}

export async function downloadUpdate(): Promise<void> {
  return invoke("download_update");
}

/** `false`: it is installed, but a run started meanwhile. Ask again to restart. */
export async function installUpdate(stopRuns: boolean): Promise<boolean> {
  return invoke("install_update", { stopRuns });
}

// Settings
export async function getSettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

export async function saveSettings(settings: AppSettings): Promise<void> {
  return invoke("save_settings", { settings });
}

export async function detectClaudeCli(): Promise<string | null> {
  return invoke("detect_claude_cli");
}

export async function detectClaudeCliDetailed(): Promise<{
  path: string | null;
  version: string | null;
  source: string | null;
}> {
  return invoke("detect_claude_cli_detailed");
}

// What this computer can use
export async function listProviders(): Promise<Provider[]> {
  return invoke("list_providers");
}

/** Resolves to its id. */
export async function saveProvider(draft: ProviderDraft): Promise<string> {
  return invoke("save_provider", { draft });
}

export async function removeProvider(id: string): Promise<void> {
  return invoke("remove_provider", { id });
}

/** Resolves to its models. Nothing is paid for. */
export async function testProvider(id: string): Promise<string[]> {
  return invoke("test_provider", { id });
}

/** A service or an agent. */
export async function turnIntegration(id: string, on: boolean): Promise<void> {
  return invoke("turn_integration", { id, on });
}

export async function listRuntimes(): Promise<Runtime[]> {
  return invoke("list_runtimes");
}

/** With the path of the settings. Nothing is asked to a model. */
export async function testRuntime(id: string): Promise<RuntimeFound> {
  return invoke("test_runtime", { id });
}

// Error log
export async function getErrorLog(limit?: number): Promise<LogInfo> {
  return invoke("get_error_log", { limit: limit ?? null });
}

export async function getFullLog(): Promise<string> {
  return invoke("get_full_log");
}

export async function getLogPath(): Promise<string> {
  return invoke("get_log_path");
}

export async function clearErrorLog(): Promise<void> {
  return invoke("clear_error_log");
}

/** What AI steps are told about a project. */
export async function getBrief(projectPath: string): Promise<BriefView> {
  return invoke("get_brief", { projectPath });
}

/** A new document can be given by its full path. Resolves to what was saved. */
export async function setBrief(projectPath: string, brief: Brief): Promise<BriefView> {
  return invoke("set_brief", { projectPath, brief });
}

// Secrets
export async function listSecrets(projectPath: string): Promise<string[]> {
  return invoke("list_secrets", { projectPath });
}

export async function setSecret(
  projectPath: string,
  key: string,
  value: string,
): Promise<void> {
  return invoke("set_secret", { projectPath, key, value });
}

export async function deleteSecret(
  projectPath: string,
  key: string,
): Promise<void> {
  return invoke("delete_secret", { projectPath, key });
}

/** Tasks of a project, each state in the order chosen by the user. */
export async function listTasks(projectPath: string): Promise<Task[]> {
  return invoke("list_tasks", { projectPath });
}

export async function addTask(projectPath: string, title: string, details: string): Promise<number> {
  return invoke("add_task", { projectPath, title, details });
}

export async function editTask(projectPath: string, id: number, changes: { title?: string; details?: string }): Promise<void> {
  return invoke("edit_task", { projectPath, id, title: changes.title ?? null, details: changes.details ?? null });
}

/** `before`: another task of that state. `null`: after them all. */
export async function moveTask(projectPath: string, id: number, to: TaskState, before: number | null): Promise<void> {
  return invoke("move_task", { projectPath, id, to, before });
}

export async function removeTask(projectPath: string, id: number): Promise<void> {
  return invoke("remove_task", { projectPath, id });
}

/** The latest first. */
export async function listTaskRuns(projectPath: string, id: number): Promise<RunRow[]> {
  return invoke("list_task_runs", { projectPath, id });
}

export async function listFeedback(projectPath: string): Promise<Feedback[]> {
  return invoke("list_feedback", { projectPath });
}

export async function addFeedback(projectPath: string, text: string, source: string): Promise<number> {
  return invoke("add_feedback", { projectPath, text, source });
}

export async function sortFeedback(projectPath: string, id: number, task: number | null, aside: boolean): Promise<void> {
  return invoke("sort_feedback", { projectPath, id, task, aside });
}

/** Make a task of it. Returns the task. */
export async function planFeedback(projectPath: string, id: number): Promise<number> {
  return invoke("plan_feedback", { projectPath, id });
}

export async function removeFeedback(projectPath: string, id: number): Promise<void> {
  return invoke("remove_feedback", { projectPath, id });
}

/** Tasks, what users said and runs, the latest first. */
export async function listActivity(projectPath: string, limit: number): Promise<Activity[]> {
  return invoke("list_activity", { projectPath, limit });
}
