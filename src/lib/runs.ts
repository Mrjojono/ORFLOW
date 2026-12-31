import type { RunRow } from "../types/run";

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
