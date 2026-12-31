import { CircleCheck } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useRunStore } from "../../stores/runStore";
import { useUIStore } from "../../stores/uiStore";
import { useElapsed } from "../../hooks/useElapsed";
import { openPipelineInStudio, resume } from "../../lib/actions";
import { formatCost, formatDuration, formatMoment, formatMs } from "../../lib/format";
import { requestRun } from "../../lib/requestRun";
import { needsAttention } from "../../lib/runs";
import type { RunRow, RunState } from "../../types/run";
import Approvals from "../panels/Approvals";
import { Button } from "../ui/button";
import { Block, Page } from "../ui/page";
import { Status, StatusIcon } from "../ui/status";

/** Open a pipeline and what it says. Nothing if its file is gone or has another name. */
function useShow(name: string): (() => void) | undefined {
  const path = usePipelineStore((s) => s.pipelines.find((p) => p.name === name)?.path);
  const openDock = useUIStore((s) => s.openDock);
  if (!path) return undefined;
  return async () => {
    await openPipelineInStudio(path);
    if (usePipelineStore.getState().currentPipelinePath === path) openDock("liveLog");
  };
}

function Current({ run }: { run: RunState }) {
  const show = useShow(run.pipeline_name);
  const results = Object.values(run.node_results);
  const active = results.filter((r) => r.status === "Running");
  const starts = results.flatMap((r) => (r.started_at ? [r.started_at] : [])).sort();
  const elapsed = useElapsed(starts[0], true);
  const over = results.filter((r) => !["Pending", "Running"].includes(r.status)).length;
  return (
    <div className="flex items-start gap-3 px-4 py-3">
      <StatusIcon status="running" className="mt-1" />
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-medium text-foreground">{run.pipeline_name}</div>
        <div className="mt-0.5 flex flex-wrap gap-x-3 text-xs text-subtle tabular-nums">
          <span className="min-w-0 truncate text-secondary">{active.map((r) => r.node_name || r.node_id).join(", ") || "Starting…"}</span>
          <span>{over} {over === 1 ? "step" : "steps"} done</span>
          {elapsed != null && <span>{formatMs(elapsed * 1000)}</span>}
          {run.total_cost_usd > 0 && <span>{formatCost(run.total_cost_usd)}</span>}
        </div>
      </div>
      {show && <Button size="sm" variant="outline" onClick={show}>Show</Button>}
      <Button size="sm" variant="danger" onClick={() => void requestRun()}>Stop</Button>
    </div>
  );
}

function Stopped({ row }: { row: RunRow }) {
  const running = useRunStore((s) => s.running);
  const show = useShow(row.pipeline_name);
  return (
    <div className="flex items-center gap-3 px-4 py-3">
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2.5">
          <span className="min-w-0 truncate text-sm font-medium text-foreground">{row.pipeline_name}</span>
          <Status status={row.status} label={row.status.replace("_", " ")} />
        </div>
        <div className="mt-0.5 truncate text-xs text-subtle tabular-nums">
          {formatMoment(row.started_at)}
          {row.failed_step && <> · stopped at “{row.failed_step}”</>}
        </div>
      </div>
      {show && <Button size="sm" variant="outline" onClick={show}>Show</Button>}
      <Button size="sm" disabled={running} onClick={() => void resume(row.id)}>Resume</Button>
    </div>
  );
}

const Quiet = ({ children }: { children: React.ReactNode }) => <p className="px-4 py-4 text-sm text-subtle">{children}</p>;

/** What runs, what waits for the user, and what stopped. */
export default function Monitor() {
  const project = useProjectStore((s) => s.currentProject?.name);
  const run = useRunStore((s) => (s.running ? s.runState : null));
  const running = useRunStore((s) => s.running);
  const approvals = useRunStore((s) => s.approvalRequests.length);
  const history = useRunStore((s) => s.persistedHistory);
  const goTo = useUIStore((s) => s.goTo);
  const stopped = needsAttention(history).filter((row) => !run || row.pipeline_name !== run.pipeline_name);

  return (
    <Page title="Monitor" description={`What happens in ${project}`}>
      {approvals > 0 && (
        <section className="mb-6">
          <h2 className="mb-2 flex min-h-7 items-center text-sm font-semibold text-foreground">Waiting for your answer</h2>
          <Approvals />
        </section>
      )}

      <Block title="Running now">
        {run ? <Current run={run} /> : <Quiet>{running ? "Starting…" : "Nothing is running."}</Quiet>}
      </Block>

      <Block title="Stopped before the end">
        {stopped.map((row) => <Stopped key={row.id} row={row} />)}
        {stopped.length === 0 && (
          <p className="flex items-center gap-2 px-4 py-4 text-sm text-subtle">
            <CircleCheck className="size-4" />
            {history.length ? "Nothing to look at: no pipeline is stopped by a problem." : "No run yet in this project."}
          </p>
        )}
      </Block>

      {history.length > 0 && (
        <Block title="Latest runs" action={<Button size="sm" variant="ghost" onClick={() => goTo("history")}>All the history</Button>}>
          {history.slice(0, 6).map((row) => (
            <div key={row.id} className="flex items-center gap-3 px-4 py-2 text-xs text-subtle tabular-nums">
              <StatusIcon status={row.status} />
              <span className="min-w-0 flex-1 truncate text-sm text-secondary">{row.pipeline_name}</span>
              {row.finished_at && <span>{formatDuration(row.started_at, row.finished_at)}</span>}
              <span className="w-28 text-right">{formatMoment(row.started_at)}</span>
            </div>
          ))}
        </Block>
      )}
    </Page>
  );
}
