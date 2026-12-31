import { usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { useRunStore } from "../stores/runStore";
import { useSettingsStore } from "../stores/settingsStore";
import { useUIStore } from "../stores/uiStore";
import { addToast, logError } from "./errorReporter";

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
    if (await useProjectStore.getState().openProject(path)) useUIStore.getState().goTo("studio");
  });

/** Ask for a folder, then open it. */
export async function chooseProject() {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ directory: true, multiple: false });
  if (path) await switchProject(path);
}

/** Continue a run that stopped before its end. */
export const resume = (runId: string) =>
  attempt("Resume", async () => {
    const project = useProjectStore.getState();
    if (!project.currentProject || !(await project.ensureTrusted())) return;
    const cli = useSettingsStore.getState().settings.claude_cli_path || "claude";
    await useRunStore.getState().resumeRun(runId, usePipelineStore.getState().currentPipeline, cli, project.currentProject.path);
  });
