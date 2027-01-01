import { usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { useRunStore } from "../stores/runStore";
import { useSettingsStore } from "../stores/settingsStore";
import { tasksSaved, useTaskStore } from "../stores/taskStore";
import { useTriggerStore } from "../stores/triggerStore";
import { useUIStore } from "../stores/uiStore";
import { isFinished, type RunRow, type RunState, type TriggerView } from "../types/run";
import { getPastRun, pauseRun, stopStep } from "./tauri";
import { addToast, logError } from "./errorReporter";
import { requestRun } from "./requestRun";
import { canRunPart } from "./runPart";

/*
 * What several places of the app can ask for: buttons, keyboard, command palette.
 * Problems are told to the user here.
 */

async function attempt(what: string, action: () => Promise<unknown>) {
  try {
    await action();
  } catch (e) {
    logError(`${what} failed: ${e}`, "Actions");
    addToast(`${what} failed: ${e}`);
  }
}

export const saveCurrent = () => attempt("Save", () => usePipelineStore.getState().savePipeline());

export const openPipelineInStudio = (path: string) =>
  attempt("Open", async () => {
    if (await usePipelineStore.getState().openPipeline(path)) useUIStore.getState().goTo("studio");
  });

export const switchProject = (path: string) =>
  attempt("Open", async () => {
    if (await useProjectStore.getState().openProject(path)) useUIStore.getState().showProject("overview");
  });

/** Ask for a folder, then open it. */
export async function chooseProject() {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ directory: true, multiple: false });
  if (path) await switchProject(path);
}

/**
 * Show a run in the studio, on its pipeline: steps, results and logs. One that is over is
 * read again from the disk.
 */
export const showRun = (run: ShownRun) => attempt("Show", () => openRun(run));

/** Returns false if it could not be shown, which was told. */
async function openRun({ run_id, status, pipeline_name, pipeline_id, project_path }: ShownRun): Promise<boolean> {
  const open = useProjectStore.getState();
  if (project_path && project_path !== open.currentProject?.path && !(await open.openProject(project_path))) return false;
  const project = useProjectStore.getState().currentProject;
  if (!project) return false;
  await usePipelineStore.getState().loadPipelines(project.path);
  const view = isFinished(status) && !useRunStore.getState().runs[run_id] ? await getPastRun(run_id) : null;
  const id = view ? view.state.pipeline_id : pipeline_id;
  const { pipelines } = usePipelineStore.getState();
  const found = (id && pipelines.find((p) => p.id === id)) || pipelines.find((p) => p.name === pipeline_name);
  if (!found) {
    addToast(`"${pipeline_name}" is no longer in this project`, "warning");
    return false;
  }
  if (!(await usePipelineStore.getState().openPipeline(found.path))) return false;
  if (view) useRunStore.getState().show(view);
  useUIStore.getState().openDock("liveLog");
  return true;
}

type ShownRun = Pick<RunState, "run_id" | "status" | "pipeline_name" | "pipeline_id" | "project_path">;

export const pause = (runId: string, paused: boolean) => attempt(paused ? "Pause" : "Continue", () => pauseRun(runId, paused));

/** Stop one step of a run, the others go on. `again`: it starts over. */
export const stopOne = (runId: string, step: string, again = false) =>
  attempt(again ? "Start over" : "Stop", () => stopStep(runId, step, again));

/** Let the open pipeline start by itself, or no longer. It follows the file: what is on screen is saved first. */
export const allowTrigger = (on: boolean) =>
  attempt(on ? "Start by itself" : "Turn off", async () => {
    const { currentProject, ensureTrusted } = useProjectStore.getState();
    if (!currentProject) return;
    if (on && (!(await ensureTrusted()) || !(await usePipelineStore.getState().savePipeline()))) return;
    const id = usePipelineStore.getState().currentPipeline?.id;
    if (id) await useTriggerStore.getState().allow(currentProject.path, id, on);
  });

export const stopTrigger = ({ project_path, pipeline_id }: TriggerView) =>
  attempt("Turn off", () => useTriggerStore.getState().allow(project_path, pipeline_id, false));

/** Start again from a step of an earlier run, with the results of the steps before it. */
export const runAgainFrom = (run: RunRow, step: string) =>
  attempt("Run again", async () => {
    const shown = await openRun({ run_id: run.id, status: run.status, pipeline_name: run.pipeline_name, project_path: run.project_path });
    const pipeline = usePipelineStore.getState().currentPipeline;
    if (!shown || !pipeline) return;
    const node = pipeline.nodes.find((n) => n.id === step);
    if (!node || !canRunPart(pipeline, node)) {
      addToast("This step is no longer in the pipeline, or cannot start a run by itself", "warning");
      return;
    }
    let inputs = {};
    try {
      inputs = JSON.parse(run.trigger_input ?? "{}") ?? {};
    } catch { /* an older run: nothing to fill */ }
    const task = useTaskStore.getState().tasks.find((t) => t.id === run.task?.id);
    await requestRun({ extent: "from", step }, { run: run.id, started_at: run.started_at, inputs }, task);
  });

/** Have a pipeline work on a task, with its text as it was just typed. The page stays where it is. */
export const runForTask = (id: number, pipeline: string) =>
  attempt("Run", async () => {
    await tasksSaved();
    if (!(await usePipelineStore.getState().openPipeline(pipeline))) return;
    const task = useTaskStore.getState().tasks.find((t) => t.id === id);
    if (task) await requestRun(null, null, task);
  });

const resuming = new Set<string>();

/** Continue a run that stopped before its end. */
export const resume = (runId: string) =>
  attempt("Resume", async () => {
    if (resuming.has(runId)) return; // clicked twice
    resuming.add(runId);
    setTimeout(() => resuming.delete(runId), 1000);
    const project = useProjectStore.getState();
    if (!project.currentProject || !(await project.ensureTrusted())) return;
    const cli = useSettingsStore.getState().settings.claude_cli_path || "claude";
    await useRunStore.getState().resumeRun(runId, usePipelineStore.getState().currentPipeline, cli, project.currentProject.path);
  });
