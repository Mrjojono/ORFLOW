import { useState, useMemo, memo } from "react";
import { useRunStore } from "../../stores/runStore";
import { canResume, type RunRow, type RunState } from "../../types/run";
import { formatCost, formatDuration, formatMoment } from "../../lib/format";
import { resume } from "../../lib/actions";
import { addToast } from "../../lib/errorReporter";
import { History } from "lucide-react";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody } from "../ui/sheet";
import { Status } from "../ui/status";
import { Segmented } from "../ui/tabs";

interface Entry {
  id: string;
  name: string;
  status: string;
  /** As recorded in the database. */
  row?: RunRow;
  /** As seen in this session. */
  run?: RunState;
}

type StatusFilter = "all" | "success" | "failed" | "cancelled" | "interrupted";
type DateFilter = "all" | "today" | "week" | "month";

const STATUS_FILTERS: { value: StatusFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "success", label: "Success" },
  { value: "failed", label: "Failed" },
  { value: "cancelled", label: "Cancelled" },
  { value: "interrupted", label: "Interrupted" },
];

const DATE_FILTERS: { value: DateFilter; label: string }[] = [
  { value: "all", label: "All time" },
  { value: "today", label: "Today" },
  { value: "week", label: "This week" },
  { value: "month", label: "This month" },
];

/** What is known of a run of this session. */
function MemoryDetails({ run }: { run: RunState }) {
  const results = Object.values(run.node_results);
  const count = (status: string) => results.filter((r) => r.status === status).length;
  const failed = count("Failed");
  return (
    <>
      <span>{count("Success")}/{results.length} passed</span>
      {failed > 0 && <span className="text-danger">{failed} failed</span>}
      {run.total_cost_usd > 0 && <span className="font-medium text-secondary">{formatCost(run.total_cost_usd)}</span>}
    </>
  );
}

interface Props {
  /** As recorded, the latest first. */
  rows: RunRow[];
  /** Seen in this session. */
  seen?: RunState[];
  /** Runs that no longer have what is needed to go on. */
  over?: boolean;
}

const NONE: RunState[] = [];

export default memo(function RunHistory({ rows, seen = NONE, over = false }: Props) {
  const running = useRunStore((s) => s.running);
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [pipelineFilter, setPipelineFilter] = useState("");
  const [dateFilter, setDateFilter] = useState<DateFilter>("all");

  // What this session knows of a run completes what was recorded. The latest may not be recorded yet.
  const allRuns = useMemo(() => {
    const known = new Map(seen.map((run) => [run.run_id, run]));
    const recorded: Entry[] = rows.map((row) => ({ id: row.id, name: row.pipeline_name, status: row.status, row, run: known.get(row.id) }));
    const ids = new Set(rows.map((row) => row.id));
    const latest: Entry[] = seen
      .filter((run) => !ids.has(run.run_id))
      .map((run) => ({ id: run.run_id, name: run.pipeline_name, status: run.status, run }));
    return [...latest, ...recorded];
  }, [rows, seen]);

  // Apply filters — precompute date thresholds once instead of per-row
  const filteredRuns = useMemo(() => {
    const nowMs = Date.now();
    const todayStr = dateFilter === "today" ? new Date(nowMs).toDateString() : "";
    const weekAgoMs = nowMs - 7 * 24 * 60 * 60 * 1000;
    const monthAgoMs = nowMs - 30 * 24 * 60 * 60 * 1000;
    const lowerFilter = pipelineFilter.toLowerCase();

    return allRuns.filter(({ status, name: pName, row }) => {
      const startedAt = row?.started_at;

      if (statusFilter !== "all" && status !== statusFilter) return false;
      if (lowerFilter && !pName.toLowerCase().includes(lowerFilter)) return false;
      if (dateFilter !== "all" && startedAt) {
        const dMs = new Date(startedAt).getTime();
        if (dateFilter === "today") {
          if (new Date(dMs).toDateString() !== todayStr) return false;
        } else if (dateFilter === "week") {
          if (dMs < weekAgoMs) return false;
        } else if (dateFilter === "month") {
          if (dMs < monthAgoMs) return false;
        }
      }
      return true;
    });
  }, [allRuns, statusFilter, pipelineFilter, dateFilter]);

  const handleExportRun = async (runId: string) => {
    try {
      const { getRunDetails } = await import("../../lib/tauri");
      const [run, steps, approvals] = await getRunDetails(runId);
      const { generateRunReport } = await import("../../lib/exportReport");
      // Build a minimal RunState from persisted data
      const nodeResults: Record<string, { node_name: string; status: string; exit_code?: number | null; output: string; started_at?: string | null; finished_at?: string | null; attempt: number; cost_usd?: number | null }> = {};
      for (const step of steps) {
        nodeResults[step.node_id] = {
          node_name: step.node_name ?? step.node_id,
          status: step.status,
          exit_code: step.exit_code,
          output: "",
          started_at: step.started_at,
          finished_at: step.finished_at,
          attempt: step.attempt,
          cost_usd: step.cost_usd,
        };
      }
      const cost = steps.reduce((sum, step) => sum + (step.cost_usd ?? 0), 0);
      const report = generateRunReport(
        { run_id: run.id, pipeline_name: run.pipeline_name, status: run.status, node_results: nodeResults as never, current_node: null, total_cost_usd: cost },
        {},
        null,
        approvals,
      );
      await navigator.clipboard.writeText(report);
      addToast("Run report copied to clipboard", "info");
    } catch {
      addToast("Failed to export run report", "warning");
    }
  };

  if (allRuns.length === 0) {
    return <EmptyState icon={<History />} title="No run history yet. Run a pipeline to see results here." />;
  }

  return (
    <div className="flex h-full flex-col">
      {/* Filter bar */}
      <div className="flex shrink-0 flex-col gap-2 border-b border-border p-3">
        <Segmented<StatusFilter>
          aria-label="Status"
          value={statusFilter}
          onValueChange={setStatusFilter}
          items={STATUS_FILTERS}
          className="[&_button]:px-1"
        />
        <div className="flex gap-2">
          <Input
            aria-label="Filter by pipeline"
            value={pipelineFilter}
            onChange={(e) => setPipelineFilter(e.target.value)}
            placeholder="Filter by pipeline..."
            className="h-7 text-xs"
          />
          <Select
            size="sm"
            aria-label="Period"
            value={dateFilter}
            onValueChange={(v) => setDateFilter(v as DateFilter)}
            options={DATE_FILTERS}
            className="w-32 shrink-0"
          />
        </div>
      </div>

      <SheetBody className="divide-y divide-border-subtle">
        {filteredRuns.map(({ id, name, status, row, run }) => (
          <div key={id} data-run={id} className="px-4 py-3">
            <div className="flex items-center justify-between gap-3">
              <span className="min-w-0 truncate text-sm font-medium text-foreground">{name}</span>
              <span className="flex shrink-0 items-center gap-2">
                {row?.resumed_from && <Badge>resumed</Badge>}
                <Status status={status} />
              </span>
            </div>
            <div className="mt-1 flex min-h-6 items-center gap-2.5 text-2xs whitespace-nowrap text-subtle tabular-nums">
              {row && <span>{formatMoment(row.started_at)}</span>}
              {row?.finished_at && <span>{formatDuration(row.started_at, row.finished_at)}</span>}
              {run && <MemoryDetails run={run} />}
              {row?.failed_step && <span className="min-w-0 truncate">stopped at “{row.failed_step}”</span>}
              <span className="min-w-0 truncate font-mono" title={id}>{id}</span>
              <span className="ml-auto flex shrink-0 gap-1">
                {canResume(status) && !running && !over && <Button size="xs" onClick={() => void resume(id)}>Resume</Button>}
                {row && <Button variant="ghost" size="xs" onClick={() => handleExportRun(id)}>Export</Button>}
              </span>
            </div>
          </div>
        ))}
        {filteredRuns.length === 0 && <p className="px-4 py-6 text-center text-xs text-subtle">No run matches these filters.</p>}
      </SheetBody>
    </div>
  );
});
