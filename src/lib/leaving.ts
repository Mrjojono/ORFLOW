import { usePipelineStore } from "../stores/pipelineStore";
import { useRunStore } from "../stores/runStore";
import { tasksSaved } from "../stores/taskStore";
import { useUIStore } from "../stores/uiStore";
import { liveRuns } from "./runs";

const WORDS = {
  close: { what: "Closing the app", button: "Stop and close" },
  update: { what: "Restarting the app to update it", button: "Stop and update" },
};

/**
 * Settle what leaving the app would lose: unsaved changes, then runs in progress.
 * Null when the user stays. `stopsRuns`: they accepted that runs are stopped.
 */
export async function mayLeave(why: keyof typeof WORDS): Promise<{ stopsRuns: boolean } | null> {
  // The user must be able to close an app that cannot save. Nothing forces them to update it.
  const settled = await usePipelineStore.getState().leavePipeline().catch((e) => {
    if (why === "update") throw e;
    return true;
  });
  if (!settled) return null;
  if (why === "update") await tasksSaved().catch(() => {});
  const count = liveRuns(useRunStore.getState().runs).length;
  if (count === 0) return { stopsRuns: false };
  const { what, button } = WORDS[why];
  const answer = await useUIStore.getState().ask({
    title: count === 1 ? "A run is in progress" : `${count} runs are in progress`,
    message: `${what} stops ${count === 1 ? "it" : "them"}. You will be able to resume from the run history.`,
    buttons: [
      { value: "stay", label: "Keep running", style: "primary" },
      { value: "leave", label: button, style: "danger" },
    ],
  });
  return answer === "leave" ? { stopsRuns: true } : null;
}
