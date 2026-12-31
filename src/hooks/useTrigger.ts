import { usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { triggerOf, useTriggerStore } from "../stores/triggerStore";

/** Defined if the user lets the open pipeline start by itself. */
export function useTrigger() {
  const project = useProjectStore((s) => s.currentProject?.path);
  const pipeline = usePipelineStore((s) => s.currentPipeline?.id);
  return useTriggerStore((s) => triggerOf(s.triggers, project, pipeline));
}
