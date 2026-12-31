import { usePipelineStore } from "../stores/pipelineStore";
import { useRunStore } from "../stores/runStore";

/** What the current run says about one step of the open pipeline. Only its own changes draw it again. */
export function useNodeResult(id: string) {
  const name = usePipelineStore((s) => s.currentPipeline?.name);
  return useRunStore((s) => (s.runState?.pipeline_name === name ? s.runState?.node_results[id] : undefined));
}
