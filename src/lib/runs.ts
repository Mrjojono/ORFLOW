import { inProgress, type LiveRun } from "../stores/runStore";
import type { RunRow } from "../types/run";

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
    if (seen.has(row.pipeline_name)) return false;
    seen.add(row.pipeline_name);
    return ["failed", "interrupted", "budget_exceeded"].includes(row.status);
  });
}
