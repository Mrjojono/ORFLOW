import { flushDraft, usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { inProgress, useRunStore } from "../stores/runStore";
import { studioRun } from "../hooks/useStudioRun";
import { useSettingsStore } from "../stores/settingsStore";
import { useUIStore, type Earlier } from "../stores/uiStore";
import type { Part } from "../types/run";
import type { Task } from "../types/task";
import { validatePipeline } from "./validatePipeline";

/**
 * The only way to start or stop the run of the open pipeline, from the button and from the keyboard alike:
 * checks, then the window that shows the inputs and the cost. Nothing runs before that.
 */
export async function requestRun(part: Part | null = null, after: Earlier | null = null, task: Task | null = null) {
  const { addToast, focusNode, askToRun } = useUIStore.getState();
  const run = studioRun();
  // For a task, it waits for its turn instead
  if (run && inProgress(run) && !task) {
    if (part) return;
    await useRunStore.getState().cancelRun(run.state.run_id).catch((e) => addToast(String(e), "warning"));
    return;
  }
  flushDraft();
  const { currentPipeline } = usePipelineStore.getState();
  if (!currentPipeline) return;
  if (!useSettingsStore.getState().settings.claude_cli_path || !useProjectStore.getState().currentProject) {
    askToRun("setup", part, after, task);
    return;
  }
  const problems = validatePipeline(currentPipeline);
  const errors = problems.filter((p) => p.severity === "error");
  for (const { message, severity, nodeId } of errors.length ? errors : problems) {
    addToast(message, severity, nodeId ? () => focusNode(nodeId) : undefined);
  }
  if (errors.length) return;
  if (await useProjectStore.getState().ensureTrusted()) askToRun("inputs", part, after, task);
}
