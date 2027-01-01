import { useEffect, useRef, useState, memo } from "react";
import { useRunStore } from "../../stores/runStore";
import { useUIStore } from "../../stores/uiStore";
import { canResume, type RunFilter, type RunPage } from "../../types/run";
import { formatCost, formatDuration, formatMoment } from "../../lib/format";
import { resume, showRun } from "../../lib/actions";
import { startOf, type Period } from "../../lib/period";
import { busyPipelines, folderName, statusName, unusual } from "../../lib/runs";
import { searchRuns } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { History } from "lucide-react";
import { cn } from "../../lib/utils";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { ErrorBox } from "../ui/field";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState } from "../ui/sheet";
import { Status } from "../ui/status";

const STATUSES = [
  { value: "", label: "Any result" },
  { value: "success", label: "Success" },
  { value: "failed", label: "Failed" },
  { value: "budget_exceeded", label: "Over budget" },
  { value: "cancelled", label: "Cancelled" },
  { value: "interrupted", label: "Interrupted" },
];

const CAUSES = [
  { value: "", label: "Any cause" },
  { value: "user", label: "Started by you" },
  { value: "schedule", label: "Scheduled" },
  { value: "files", label: "Files changed" },
];

const PAGE = 50;
/** The most that is read again when something changes. */
const MOST = 200;

/** Every run that matches, page by page: the whole history can be long. */
export default memo(function RunHistory({ whose, period }: { whose: RunFilter["whose"]; period: Period }) {
  const project = useProjectStore((s) => s.currentProject?.path);
  const busy = useRunStore((s) => busyPipelines(s.runs, project)).split("\n");
  // Read again each time a run starts or ends
  const latest = useRunStore((s) => s.persistedHistory);
  const examined = useUIStore((s) => s.examined);
  const examine = useUIStore((s) => s.examine);
  const [typed, setTyped] = useState("");
  const [text, setText] = useState("");
  const [status, setStatus] = useState("");
  const [by, setBy] = useState<NonNullable<RunFilter["by"]> | "">("");
  const [page, setPage] = useState<RunPage | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const count = useRef(PAGE);
  const asked = useRef(0);

  useEffect(() => {
    const timer = setTimeout(() => setText(typed), 200);
    return () => clearTimeout(timer);
  }, [typed]);

  const filterKey = JSON.stringify({
    whose, text, statuses: status ? [status] : [], by: by || null, since: startOf(period),
  } satisfies RunFilter);
  const shownFilter = useRef(filterKey);

  useEffect(() => {
    if (shownFilter.current !== filterKey) count.current = PAGE;
    shownFilter.current = filterKey;
    const request = ++asked.current;
    searchRuns(JSON.parse(filterKey), Math.min(MOST, count.current)).then(
      (found) => {
        if (request !== asked.current) return; // a newer answer is coming
        setPage(found);
        setError(null);
      },
      (e) => request === asked.current && setError(String(e)),
    );
  }, [filterKey, latest]);

  const more = async () => {
    const last = page?.runs[page.runs.length - 1];
    if (!last || loading) return;
    setLoading(true);
    const request = ++asked.current;
    try {
      const next = await searchRuns({ ...JSON.parse(filterKey), after: [last.started_at, last.id] }, PAGE);
      if (request !== asked.current) return;
      count.current = page.runs.length + next.runs.length;
      setPage({ runs: [...page.runs, ...next.runs], total: next.total });
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const isFiltered = !!(text || status || by || period !== "all");
  const runs = page?.runs ?? [];
  return (
    <>
      <div className="mb-3 flex flex-wrap gap-2">
        <Input aria-label="Search runs" value={typed} onChange={(e) => setTyped(e.target.value)} placeholder="Pipeline, or id of a run..." className="min-w-48 flex-1" />
        <Select aria-label="Result" value={status} onValueChange={setStatus} options={STATUSES} className="w-36" />
        <Select aria-label="Cause" value={by} onValueChange={(v) => setBy(v as typeof by)} options={CAUSES} className="w-40" />
      </div>
      {error && <ErrorBox className="mb-3">{error}</ErrorBox>}
      <div className="divide-y divide-border-subtle overflow-hidden rounded-lg border border-border bg-surface">
        {runs.map((row) => {
          const { id } = row;
          const isHere = row.project_path === project;
          const isBusy = isHere && busy.includes(row.pipeline_name);
          return (
            <div key={id} data-run={id} className={cn("px-4 py-3", examined === id && "bg-hover")}>
              <div className="flex items-center justify-between gap-3">
                <button type="button" onClick={() => examine(id)} className="min-w-0 truncate text-left text-sm font-medium text-foreground hover:underline">
                  {row.pipeline_name}
                </button>
                <span className="flex shrink-0 items-center gap-2">
                  {row.project_path && !isHere && <Badge title={row.project_path}>{folderName(row.project_path)}</Badge>}
                  {unusual(row.how).map((label) => <Badge key={label}>{label}</Badge>)}
                  {row.resumed_from && <Badge>resumed</Badge>}
                  <Status status={row.status} label={statusName(row.status)} />
                </span>
              </div>
              <div className="mt-1 flex min-h-6 items-center gap-2.5 text-2xs whitespace-nowrap text-subtle tabular-nums">
                <span>{formatMoment(row.started_at)}</span>
                {row.finished_at && <span>{formatDuration(row.started_at, row.finished_at)}</span>}
                {row.steps > 0 && <span>{row.steps} {row.steps === 1 ? "step" : "steps"}</span>}
                {row.failed_steps > 0 && <span className="text-danger">{row.failed_steps} failed</span>}
                {row.cost_usd > 0 && <span className="font-medium text-secondary">{formatCost(row.cost_usd)}</span>}
                {row.failed_step && <span className="min-w-0 truncate">stopped at “{row.failed_step}”</span>}
                <span className="ml-auto flex shrink-0 gap-1">
                  <Button variant="ghost" size="xs" onClick={() => examine(id)}>Details</Button>
                  {row.project_path && !isBusy && (
                    <Button variant="ghost" size="xs" onClick={() => void showRun({ run_id: id, status: row.status, pipeline_name: row.pipeline_name, project_path: row.project_path })}>Show</Button>
                  )}
                  {isHere && !isBusy && canResume(row.status) && <Button size="xs" onClick={() => void resume(id)}>Resume</Button>}
                </span>
              </div>
            </div>
          );
        })}
        {page && runs.length === 0 && (isFiltered
          ? <p className="px-4 py-6 text-center text-xs text-subtle">No run matches these filters.</p>
          : <EmptyState icon={<History />} title="No run yet. Run a pipeline to see results here." />)}
      </div>
      {page && runs.length > 0 && (
        <div className="flex items-center justify-between py-3 text-xs text-subtle tabular-nums">
          <span>{runs.length} of {page.total} {page.total === 1 ? "run" : "runs"}</span>
          {runs.length < page.total && <Button size="sm" disabled={loading} onClick={() => void more()}>Show more</Button>}
        </div>
      )}
    </>
  );
});
