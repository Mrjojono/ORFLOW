import { useProjectStore } from "../stores/projectStore";
import { inProgress, pipelineKey, useRunStore, type LiveRun } from "../stores/runStore";
import type { How, RunRow } from "../types/run";

/** Runs in progress or waiting, in every project, in the order in which they were asked for. */
export const liveRuns = (runs: Record<string, LiveRun>) => Object.values(runs).filter(inProgress);

/** Names of the pipelines of a project that are busy, as one text so that it can be compared. */
export const busyPipelines = (runs: Record<string, LiveRun>, project: string | undefined) =>
  liveRuns(runs).filter((r) => r.state.project_path === project).map((r) => r.state.pipeline_name).join("\n");

/** Name of a folder, for a project that is not open. */
export const folderName = (path: string | null | undefined) => path?.split(/[\\/]/).filter(Boolean).pop() ?? "";

/**
 * Pipelines whose latest run stopped before its end. One that worked since, or that the
 * user stopped, needs nothing. `rows`: the latest first.
 */
export function needsAttention(rows: RunRow[]): RunRow[] {
  const seen = new Set<string>();
  return rows.filter((row) => {
    if (row.how?.part) return false; // a trial, says nothing of the whole
    if (seen.has(row.pipeline_name)) return false;
    seen.add(row.pipeline_name);
    return ["failed", "interrupted", "budget_exceeded"].includes(row.status);
  });
}

/** What is unusual about a run, in a few words. */
export function unusual(how: How = {}): string[] {
  const labels = [
    how.by === "schedule" && "scheduled",
    how.by === "files" && "files changed",
    how.part && (how.part.extent === "only" ? "one step" : "a part"),
    how.samples && "test data",
  ];
  return labels.filter((l) => typeof l === "string");
}

/** Name of a state of a run, as the user reads it. */
export const statusName = (status: string) => (status === "budget_exceeded" ? "over budget" : status);

/** The run whose results a part of this pipeline can use: the one on screen, or the last one. */
export function lastRunOf(pipeline: { id?: string | null; name: string }): string | undefined {
  const { runs, shown, persistedHistory } = useRunStore.getState();
  const onScreen = shown[pipelineKey(useProjectStore.getState().currentProject?.path, pipeline)];
  return runs[onScreen] ? onScreen : persistedHistory.find((row) => row.pipeline_name === pipeline.name)?.id;
}
