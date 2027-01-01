import { CircleCheck } from "lucide-react";
import { describeBudget, levelOf } from "../../lib/budgets";
import { useBudgetStore } from "../../stores/budgetStore";
import { useProjectStore } from "../../stores/projectStore";
import { useRunStore, type LiveRun } from "../../stores/runStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { useUIStore } from "../../stores/uiStore";
import { agentsOf, countBusy } from "../../lib/agents";
import { useElapsed } from "../../hooks/useElapsed";
import { pause, resume, showRun } from "../../lib/actions";
import { formatCost, formatDuration, formatMoment, formatMs } from "../../lib/format";
import { addToast } from "../../lib/errorReporter";
import { busyPipelines, folderName, liveRuns, needsAttention, statusName, unusual } from "../../lib/runs";
import { isFinished, type RunRow } from "../../types/run";
import { Approval } from "../panels/Approvals";
import { Badge } from "../ui/badge";
import AgentLine from "./AgentLine";
import AgentPanel from "./AgentPanel";
import Planned from "./Planned";
import { Button } from "../ui/button";
import { Block, Page } from "../ui/page";
import { Status, StatusIcon } from "../ui/status";

const stop = (run: LiveRun) => {
  useRunStore.getState().cancelRun(run.state.run_id).catch((e) => addToast(String(e), "warning"));
};

/** Named if it is not the open one. */
function Place({ path }: { path: string | null | undefined }) {
  const open = useProjectStore((s) => s.currentProject?.path);
  if (!path || path === open) return null;
  return <Badge title={path}>{folderName(path)}</Badge>;
}

function Current({ run }: { run: LiveRun }) {
  const { state } = run;
  const results = Object.values(state.node_results);
  const active = results.filter((r) => r.status === "Running");
  const elapsed = useElapsed(state.started_at, true);
  const paused = state.status === "paused";
  const over = results.filter((r) => !["Pending", "Running"].includes(r.status)).length;
  const agents = agentsOf(run);
  return (
    <div data-run={state.run_id}>
      <div className="flex items-start gap-3 px-4 py-3">
        <StatusIcon status={state.status} className="mt-1" />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="min-w-0 truncate text-sm font-medium text-foreground">{state.pipeline_name}</span>
            <Place path={state.project_path} />
            {unusual(state.how).map((label) => <Badge key={label}>{label}</Badge>)}
          </div>
          <div className="mt-0.5 flex flex-wrap gap-x-3 text-xs text-subtle tabular-nums">
            <span className="min-w-0 truncate text-secondary">{active.map((r) => r.node_name || r.node_id).join(", ") || (paused ? "Paused" : "Starting…")}</span>
            {paused && active.length > 0 && <span>Pausing after this step</span>}
            <span>{over} {over === 1 ? "step" : "steps"} done</span>
            {elapsed != null && <span>{formatMs(elapsed * 1000)}</span>}
            {state.total_cost_usd > 0 && <span>{formatCost(state.total_cost_usd)}</span>}
          </div>
        </div>
        <Button size="sm" variant="outline" onClick={() => void showRun(state)}>Show</Button>
        <Button size="sm" variant="outline" onClick={() => void pause(state.run_id, !paused)}>{paused ? "Continue" : "Pause"}</Button>
        <Button size="sm" variant="danger" onClick={() => stop(run)}>Stop</Button>
      </div>
      {agents.shown.map((step) => <AgentLine key={step.id} run={state.run_id} step={step} />)}
      {agents.more > 0 && <p className="border-t border-border-subtle py-2 pl-10 text-xs text-subtle">{agents.more} more {agents.more === 1 ? "agent is" : "agents are"} done</p>}
    </div>
  );
}

function Waiting({ run }: { run: LiveRun }) {
  return (
    <div data-run={run.state.run_id} className="flex items-center gap-3 px-4 py-3">
      <StatusIcon status="queued" />
      <span className="min-w-0 truncate text-sm font-medium text-foreground">{run.state.pipeline_name}</span>
      <Place path={run.state.project_path} />
      <Button size="sm" variant="outline" className="ml-auto" onClick={() => stop(run)}>Remove</Button>
    </div>
  );
}

function Stopped({ row }: { row: RunRow }) {
  return (
    <div className="flex items-center gap-3 px-4 py-3">
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2.5">
          <span className="min-w-0 truncate text-sm font-medium text-foreground">{row.pipeline_name}</span>
          <Status status={row.status} label={statusName(row.status)} />
        </div>
        <div className="mt-0.5 truncate text-xs text-subtle tabular-nums">
          {formatMoment(row.started_at)}
          {row.failed_step && <> · stopped at “{row.failed_step}”</>}
        </div>
      </div>
      <Button size="sm" variant="outline" onClick={() => void showRun({ run_id: row.id, status: row.status, pipeline_name: row.pipeline_name })}>Show</Button>
      <Button size="sm" onClick={() => void resume(row.id)}>Resume</Button>
    </div>
  );
}

const Quiet = ({ children }: { children: React.ReactNode }) => <p className="px-4 py-4 text-sm text-subtle">{children}</p>;

/** What runs, what waits for the user, and what stopped. */
export default function Monitor() {
  const project = useProjectStore((s) => s.currentProject);
  const runs = useRunStore((s) => s.runs);
  const history = useRunStore((s) => s.persistedHistory);
  const limit = useSettingsStore((s) => s.settings.max_runs);
  const goTo = useUIStore((s) => s.goTo);
  const showUsage = useUIStore((s) => s.showUsage);
  const examine = useUIStore((s) => s.examine);
  const low = useBudgetStore((s) => s.budgets).filter((b) => levelOf(b) !== "fine");
  const live = liveRuns(runs);
  const current = live.filter((r) => r.state.status !== "queued");
  const waiting = live.filter((r) => r.state.status === "queued");
  const asking = current
    .flatMap((run) => run.questions.map((question) => ({ question, state: run.state })))
    .sort((a, b) => (a.question.asked_at ?? "").localeCompare(b.question.asked_at ?? ""));
  const agents = countBusy(current);
  const busy = busyPipelines(runs, project?.path).split("\n");
  const past = history.filter((row) => isFinished(row.status));
  const stopped = needsAttention(past).filter((row) => !busy.includes(row.pipeline_name));

  return (
    <div className="absolute inset-0 flex">
      <div className="relative min-w-0 flex-1">
        <Page title="Monitor" description="What runs in all projects, and what needs you">
          {low.length > 0 && (
            <div className="mb-6 flex flex-col gap-2 rounded-lg border border-border bg-surface px-4 py-3">
              {low.map((budget) => (
                <p key={budget.project_path} className="flex items-center gap-2 text-sm text-secondary">
                  <StatusIcon status={levelOf(budget) === "over" ? "failed" : "budget_exceeded"} />
                  <span className="min-w-0 flex-1">{describeBudget(budget)}</span>
                  <Button size="sm" variant="ghost" onClick={showUsage}>See usage</Button>
                </p>
              ))}
            </div>
          )}

          {asking.length > 0 && (
            <section className="mb-6">
              <h2 className="mb-2 flex min-h-7 items-center text-sm font-semibold text-foreground">Waiting for your answer</h2>
              <div className="flex flex-col gap-2">
                {asking.map(({ state, question }) => (
                  <Approval
                    key={`${state.run_id} ${question.request_id}`}
                    request={question}
                    onShow={() => void showRun(state)}
                    where={state.project_path === project?.path ? state.pipeline_name : `${state.pipeline_name}, in ${folderName(state.project_path)}`}
                  />
                ))}
              </div>
            </section>
          )}

          <Block title="Running now" action={agents > 0 && <span className="text-xs text-subtle tabular-nums">{agents} {agents === 1 ? "agent" : "agents"} at work</span>}>
            {current.map((run) => <Current key={run.state.run_id} run={run} />)}
            {current.length === 0 && <Quiet>Nothing is running.</Quiet>}
          </Block>

          {waiting.length > 0 && (
            <Block
              title="Waiting for their turn"
              action={<Button size="sm" variant="ghost" onClick={() => goTo("settings")}>{limit} at once</Button>}
            >
              {waiting.map((run) => <Waiting key={run.state.run_id} run={run} />)}
            </Block>
          )}

          <Planned />

          <Block title={`Stopped before the end in ${project?.name}`}>
            {stopped.map((row) => <Stopped key={row.id} row={row} />)}
            {stopped.length === 0 && (
              <p className="flex items-center gap-2 px-4 py-4 text-sm text-subtle">
                <CircleCheck className="size-4" />
                {past.length ? "Nothing to look at: no pipeline is stopped by a problem." : "No run yet in this project."}
              </p>
            )}
          </Block>

          {past.length > 0 && (
            <Block title={`Latest runs in ${project?.name}`} action={<Button size="sm" variant="ghost" onClick={() => goTo("history")}>All the history</Button>}>
              {past.slice(0, 6).map((row) => (
                <div key={row.id} className="flex items-center gap-3 px-4 py-2 text-xs text-subtle tabular-nums">
                  <StatusIcon status={row.status} />
                  <button type="button" onClick={() => { examine(row.id); goTo("history"); }} className="min-w-0 truncate text-sm text-secondary hover:text-foreground hover:underline">{row.pipeline_name}</button>
                  <span className="flex min-w-0 flex-1 gap-1.5">{unusual(row.how).map((label) => <Badge key={label}>{label}</Badge>)}</span>
                  {row.finished_at && <span>{formatDuration(row.started_at, row.finished_at)}</span>}
                  <span className="min-w-28 text-right whitespace-nowrap">{formatMoment(row.started_at)}</span>
                </div>
              ))}
            </Block>
          )}
        </Page>
      </div>
      <AgentPanel />
    </div>
  );
}
