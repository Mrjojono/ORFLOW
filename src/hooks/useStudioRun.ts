import { usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { inProgress, pipelineKey, useRunStore, type LiveRun } from "../stores/runStore";

function useKey(): string | null {
  const project = useProjectStore((s) => s.currentProject?.path);
  return usePipelineStore((s) => (s.currentPipeline ? pipelineKey(project, s.currentPipeline) : null));
}

/** The run shown with the open pipeline: in progress, or the last one. */
export function useStudioRun(): LiveRun | undefined {
  const key = useKey();
  return useRunStore((s) => (key === null ? undefined : s.runs[s.shown[key]]));
}

/** The same, outside of a component. */
export function studioRun(): LiveRun | undefined {
  const { currentPipeline } = usePipelineStore.getState();
  if (!currentPipeline) return undefined;
  const { runs, shown } = useRunStore.getState();
  return runs[shown[pipelineKey(useProjectStore.getState().currentProject?.path, currentPipeline)]];
}

/** Is the open pipeline running, or waiting to? */
export function useStudioRunning(): boolean {
  const key = useKey();
  return useRunStore((s) => key !== null && inProgress(s.runs[s.shown[key]]));
}

/** `queued`, `running` or `paused`. Null if it is not running. */
export function useStudioStatus(): string | null {
  const key = useKey();
  return useRunStore((s) => {
    const run = key === null ? undefined : s.runs[s.shown[key]];
    return run && inProgress(run) ? run.state.status : null;
  });
}

/** What its run says about one step. Only its own changes draw it again. */
export function useNodeResult(id: string) {
  const key = useKey();
  return useRunStore((s) => (key === null ? undefined : s.runs[s.shown[key]]?.state.node_results[id]));
}
