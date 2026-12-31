import { flushDraft, usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { useRunStore } from "../stores/runStore";
import { useSettingsStore } from "../stores/settingsStore";
import { useUIStore } from "../stores/uiStore";
import { validatePipeline } from "./validatePipeline";

/**
 * The only way to start or stop a run, from the button and from the keyboard alike:
 * checks, then the window that shows the inputs and the cost. Nothing runs before that.
 */
export async function requestRun() {
  const { addToast, focusNode, askToRun } = useUIStore.getState();
  if (useRunStore.getState().running) {
    await useRunStore.getState().cancelRun().catch((e) => addToast(String(e), "warning"));
    return;
  }
  flushDraft();
  const { currentPipeline } = usePipelineStore.getState();
  if (!currentPipeline) return;
  if (!useSettingsStore.getState().settings.claude_cli_path || !useProjectStore.getState().currentProject) {
    askToRun("setup");
    return;
  }
  const problems = validatePipeline(currentPipeline);
  const errors = problems.filter((p) => p.severity === "error");
  for (const { message, severity, nodeId } of errors.length ? errors : problems) {
    addToast(message, severity, nodeId ? () => focusNode(nodeId) : undefined);
  }
  if (errors.length) return;
  if (await useProjectStore.getState().ensureTrusted()) askToRun("inputs");
}
