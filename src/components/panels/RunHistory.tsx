import { useState, useMemo, memo } from "react";
import { useRunStore } from "../../stores/runStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { useProjectStore } from "../../stores/projectStore";
import { canResume, type RunRow, type RunState } from "../../types/run";
import { formatDuration } from "../../lib/format";
import { addToast } from "../../lib/errorReporter";
import { History } from "lucide-react";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody } from "../ui/sheet";
import { Status } from "../ui/status";
import { Segmented } from "../ui/tabs";

function formatCost(cost: number): string {
  if (cost < 0.01) return `$${cost.toFixed(4)}`;
  return `$${cost.toFixed(2)}`;
}

function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  } catch {
    return iso;
  }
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

export default memo(function RunHistory() {
  const runHistory = useRunStore((s) => s.runHistory);
  const persistedHistory = useRunStore((s) => s.persistedHistory);
  const running = useRunStore((s) => s.running);
  const resumeRun = useRunStore((s) => s.resumeRun);
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const settings = useSettingsStore((s) => s.settings);
  const currentProject = useProjectStore((s) => s.currentProject);
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [pipelineFilter, setPipelineFilter] = useState("");
  const [dateFilter, setDateFilter] = useState<DateFilter>("all");

  // Merge in-memory and persisted history, deduplicate by run_id
  const allRuns = useMemo(() => {
    const seen = new Set<string>();
    const runs: Array<{ type: "memory"; data: (typeof runHistory)[0] } | { type: "persisted"; data: RunRow }> = [];

    for (const run of runHistory) {
      if (!seen.has(run.run_id)) {
        seen.add(run.run_id);
        runs.push({ type: "memory", data: run });
      }
    }
    for (const run of persistedHistory) {
      if (!seen.has(run.id)) {
        seen.add(run.id);
        runs.push({ type: "persisted", data: run });
      }
    }
    return runs;
  }, [runHistory, persistedHistory]);

  // Apply filters — precompute date thresholds once instead of per-row
  const filteredRuns = useMemo(() => {
    const nowMs = Date.now();
    const todayStr = dateFilter === "today" ? new Date(nowMs).toDateString() : "";
    const weekAgoMs = nowMs - 7 * 24 * 60 * 60 * 1000;
    const monthAgoMs = nowMs - 30 * 24 * 60 * 60 * 1000;
    const lowerFilter = pipelineFilter.toLowerCase();

    return allRuns.filter((entry) => {
      const status = entry.data.status;
      const pName = entry.data.pipeline_name;
      const startedAt = entry.type === "persisted" ? entry.data.started_at : null;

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

  const handleResume = async (runId: string) => {
    if (!currentProject) return;
    try {
      if (!(await useProjectStore.getState().ensureTrusted())) return;
      await resumeRun(runId, currentPipeline, settings?.claude_cli_path || "claude", currentProject.path);
    } catch (e) {
      addToast(`Resume failed: ${e}`, "error");
    }
  };

  const handleExportRun = async (runId: string) => {
    try {
      const { getRunDetails } = await import("../../lib/tauri");
      const [run, steps] = await getRunDetails(runId);
      const { generateRunReport } = await import("../../lib/exportReport");
      // Build a minimal RunState from persisted data
      const nodeResults: Record<string, { status: string; exit_code?: number | null; output: string; started_at?: string | null; finished_at?: string | null; attempt: number; cost_usd?: number | null }> = {};
      for (const step of steps) {
        nodeResults[step.node_id] = {
          status: step.status,
          exit_code: step.exit_code,
          output: "",
          started_at: step.started_at,
          finished_at: step.finished_at,
          attempt: step.attempt,
          cost_usd: step.cost_usd,
        };
      }
      const report = generateRunReport(
        { run_id: run.id, pipeline_name: run.pipeline_name, status: run.status, node_results: nodeResults as never, current_node: null, total_cost_usd: 0 },
        {},
        null,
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
        {filteredRuns.map((entry, i) => {
          const { data } = entry;
          const id = entry.type === "memory" ? entry.data.run_id : entry.data.id;
          return (
            <div key={`${id}-${i}`} data-run={id} className="px-4 py-3">
              <div className="flex items-center justify-between gap-3">
                <span className="min-w-0 truncate text-sm font-medium text-foreground">{data.pipeline_name}</span>
                <span className="flex shrink-0 items-center gap-2">
                  {entry.type === "persisted" && entry.data.resumed_from && <Badge>resumed</Badge>}
                  <Status status={data.status} />
                </span>
              </div>
              <div className="mt-1 flex min-h-6 items-center gap-2.5 text-2xs whitespace-nowrap text-subtle tabular-nums">
                {entry.type === "memory" ? (
                  <MemoryDetails run={entry.data} />
                ) : (
                  <>
                    <span>{formatTime(entry.data.started_at)}</span>
                    {entry.data.finished_at && <span>{formatDuration(entry.data.started_at, entry.data.finished_at)}</span>}
                  </>
                )}
                <span className="min-w-0 truncate font-mono" title={id}>{id}</span>
                <span className="ml-auto flex shrink-0 gap-1">
                  {canResume(data.status) && !running && (
                    <Button size="xs" onClick={() => handleResume(id)}>Resume</Button>
                  )}
                  {entry.type === "persisted" && (
                    <Button variant="ghost" size="xs" onClick={() => handleExportRun(id)}>Export</Button>
                  )}
                </span>
              </div>
            </div>
          );
        })}
      </SheetBody>
    </div>
  );
});
