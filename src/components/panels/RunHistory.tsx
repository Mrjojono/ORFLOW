import { useState, useMemo, memo } from "react";
import { useRunStore } from "../../stores/runStore";
import { canResume, type RunRow } from "../../types/run";
import { formatCost, formatDuration, formatMoment } from "../../lib/format";
import { resume, showRun } from "../../lib/actions";
import { busyPipelines, unusual } from "../../lib/runs";
import { useProjectStore } from "../../stores/projectStore";
import { addToast } from "../../lib/errorReporter";
import { History } from "lucide-react";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody } from "../ui/sheet";
import { Status } from "../ui/status";
import { Segmented } from "../ui/tabs";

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

interface Props {
  /** As recorded, the latest first. */
  rows: RunRow[];
  /** Runs that no longer have what is needed to go on. */
  over?: boolean;
}

export default memo(function RunHistory({ rows, over = false }: Props) {
  const project = useProjectStore((s) => s.currentProject?.path);
  const busy = useRunStore((s) => busyPipelines(s.runs, project)).split("\n");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [pipelineFilter, setPipelineFilter] = useState("");
  const [dateFilter, setDateFilter] = useState<DateFilter>("all");

  // Apply filters — precompute date thresholds once instead of per-row
  const filteredRuns = useMemo(() => {
    const nowMs = Date.now();
    const todayStr = dateFilter === "today" ? new Date(nowMs).toDateString() : "";
    const weekAgoMs = nowMs - 7 * 24 * 60 * 60 * 1000;
    const monthAgoMs = nowMs - 30 * 24 * 60 * 60 * 1000;
    const lowerFilter = pipelineFilter.toLowerCase();

    return rows.filter(({ status, pipeline_name: pName, started_at: startedAt }) => {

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
  }, [rows, statusFilter, pipelineFilter, dateFilter]);

  const handleExportRun = async (runId: string) => {
    try {
      const { getPastRun, getRunDetails } = await import("../../lib/tauri");
      const [{ state, logs }, [, , approvals]] = await Promise.all([getPastRun(runId), getRunDetails(runId)]);
      const { generateRunReport } = await import("../../lib/exportReport");
      const report = generateRunReport(state, logs, null, approvals);
      await navigator.clipboard.writeText(report);
      addToast("Run report copied to clipboard", "info");
    } catch {
      addToast("Failed to export run report", "warning");
    }
  };

  if (rows.length === 0) {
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
        {filteredRuns.map((row) => { const { id, status } = row; return (
          <div key={id} data-run={id} className="px-4 py-3">
            <div className="flex items-center justify-between gap-3">
              <span className="min-w-0 truncate text-sm font-medium text-foreground">{row.pipeline_name}</span>
              <span className="flex shrink-0 items-center gap-2">
                {unusual(row.how).map((label) => <Badge key={label}>{label}</Badge>)}
                {row.resumed_from && <Badge>resumed</Badge>}
                <Status status={status} />
              </span>
            </div>
            <div className="mt-1 flex min-h-6 items-center gap-2.5 text-2xs whitespace-nowrap text-subtle tabular-nums">
              <span>{formatMoment(row.started_at)}</span>
              {row.finished_at && <span>{formatDuration(row.started_at, row.finished_at)}</span>}
              {row.steps > 0 && <span>{row.steps} {row.steps === 1 ? "step" : "steps"}</span>}
              {row.failed_steps > 0 && <span className="text-danger">{row.failed_steps} failed</span>}
              {row.cost_usd > 0 && <span className="font-medium text-secondary">{formatCost(row.cost_usd)}</span>}
              {row.failed_step && <span className="min-w-0 truncate">stopped at “{row.failed_step}”</span>}
              <span className="min-w-0 truncate font-mono" title={id}>{id}</span>
              <span className="ml-auto flex shrink-0 gap-1">
                {!over && !busy.includes(row.pipeline_name) && (
                  <Button variant="ghost" size="xs" onClick={() => void showRun({ run_id: id, status, pipeline_name: row.pipeline_name })}>Show</Button>
                )}
                {canResume(status) && !over && !busy.includes(row.pipeline_name) && <Button size="xs" onClick={() => void resume(id)}>Resume</Button>}
                <Button variant="ghost" size="xs" onClick={() => handleExportRun(id)}>Export</Button>
              </span>
            </div>
          </div>
        ); })}
        {filteredRuns.length === 0 && <p className="px-4 py-6 text-center text-xs text-subtle">No run matches these filters.</p>}
      </SheetBody>
    </div>
  );
});
