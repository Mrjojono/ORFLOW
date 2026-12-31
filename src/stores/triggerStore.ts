import { create } from "zustand";
import { listTriggers, setTrigger } from "../lib/tauri";
import type { TriggerView } from "../types/run";

interface TriggerState {
  /** Pipelines that may start by themselves, in every project. */
  triggers: TriggerView[];
  receive: (triggers: TriggerView[]) => void;
  /** `listening`: resolves once no change can be missed any more. */
  load: (listening: Promise<unknown>) => Promise<void>;
  allow: (projectPath: string, pipelineId: string, on: boolean) => Promise<void>;
}

let received = false;

export const useTriggerStore = create<TriggerState>((set) => ({
  triggers: [],
  receive: (triggers) => {
    received = true;
    set({ triggers });
  },
  load: async (listening) => {
    received = false;
    // While the app starts there is nothing to read yet: the first change will tell
    const triggers = await listening.then(listTriggers).catch(() => null);
    if (triggers && !received) set({ triggers });
  },
  allow: async (projectPath, pipelineId, on) => {
    await setTrigger(projectPath, pipelineId, on);
    set({ triggers: await listTriggers() });
  },
}));

export const triggerOf = (triggers: TriggerView[], project: string | undefined, pipeline: string | null | undefined) =>
  triggers.find((t) => t.project_path === project && t.pipeline_id === pipeline);
