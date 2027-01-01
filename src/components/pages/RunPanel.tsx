import { useEffect, useState } from "react";
import { usePanelSize } from "../../hooks/usePanelSize";
import { resume, runAgainFrom, showRun } from "../../lib/actions";
import { addToast } from "../../lib/errorReporter";
import { formatCost, formatDuration, formatMoment, formatMs, formatTokens } from "../../lib/format";
import { timeline, writers, type TimelineRow } from "../../lib/runDetails";
import { canRunPart } from "../../lib/runPart";
import { busyPipelines, folderName, statusName, unusual } from "../../lib/runs";
import { getPastRun, getRunDetails, onRunFiles } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { useRunStore } from "../../stores/runStore";
import { useUIStore } from "../../stores/uiStore";
import { canResume, isFinished, type FileChanges, type RunDetails, type RunView } from "../../types/run";
import CompareRuns from "../modals/CompareRuns";
import { Badge } from "../ui/badge";
import { Button, CloseButton } from "../ui/button";
import { Fact, OutputBox } from "../ui/facts";
import { Resizer } from "../ui/resizer";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";
import { Status, StatusIcon } from "../ui/status";

/** Steps shown at first: a loop can have hundreds of turns. */
const SHOWN = 60;

function Step({ row, run, pipeline, canRun }: { row: TimelineRow; canRun: boolean } & Pick<RunDetails, "run" | "pipeline">) {
  const [open, setOpen] = useState(false);
  const { step } = row;
  const node = row.depth === 0 && pipeline?.nodes.find((n) => n.id === step.node_id);
  const facts = [
    `started ${formatMoment(step.started_at!)}`,
    step.attempt > 1 && `${step.attempt} attempts`,
    step.exit_code != null && step.exit_code !== 0 && `exit code ${step.exit_code}`,
    step.cost_usd ? formatCost(step.cost_usd) : false,
    step.tokens && formatTokens(step.tokens),
  ].filter(Boolean);
  return (
    <li data-step={step.step_key}>
      <button
        type="button"
        aria-expanded={open}
        title={`${row.name}: ${formatMs(row.ms)}`}
        onClick={() => setOpen(!open)}
        className="group grid w-full grid-cols-[minmax(0,2fr)_minmax(0,3fr)_3.5rem] items-center gap-3 rounded-sm px-1 py-1 text-left text-xs hover:bg-hover"
      >
        <span className="flex min-w-0 items-center gap-2" style={{ paddingLeft: Math.min(row.depth, 4) * 12 }}>
          <StatusIcon status={step.status} />
          <span className="min-w-0 truncate text-secondary">{row.name}</span>
        </span>
        <span aria-hidden className="relative h-2">
          <span
            className="absolute inset-y-0 min-w-0.5 rounded-r-sm bg-subtle group-hover:bg-muted"
            style={{ left: `min(${row.from * 100}%, 100% - 2px)`, width: `${(row.to - row.from) * 100}%` }}
          />
        </span>
        <span className="text-right text-2xs text-subtle tabular-nums">{formatMs(row.ms)}</span>
      </button>
      {open && (
        <div className="mt-1 mb-3 flex flex-col gap-2 pl-7">
          <div className="flex min-h-6 items-center justify-between gap-2">
            <p className="text-2xs text-subtle tabular-nums">{facts.join(" · ")}</p>
            {canRun && node && pipeline && canRunPart(pipeline, node) && (
              <Button size="xs" title="With the results that the steps before it gave in this run" onClick={() => void runAgainFrom(run, step.node_id)}>Run again from here</Button>
            )}
          </div>
          {step.log_output === null ? (
            <p className="text-xs text-subtle">Its result was deleted, as chosen in the settings.</p>
          ) : (
            <OutputBox className="max-h-64">{step.log_output || "No result"}</OutputBox>
          )}
        </div>
      )}
    </li>
  );
}

function Files({ files, by }: { files: FileChanges; by: Map<string, string[]> }) {
  const all = [
    ...files.changed.map((path) => ({ path, what: "Changed" })),
    ...files.created.map((path) => ({ path, what: "Created" })),
    ...files.deleted.map((path) => ({ path, what: "Deleted" })),
  ];
  if (!all.length) return <p className="text-xs text-subtle">None</p>;
  return (
    <div className="max-h-72 overflow-y-auto">
      <ul className="flex flex-col">
        {all.map(({ path, what }) => (
          <li key={path} className="flex min-h-6 items-center gap-3 text-2xs">
            <span className="w-14 shrink-0 text-subtle">{what}</span>
            <span title={path} className="min-w-0 flex-1 truncate font-mono text-secondary">{path}</span>
            {by.has(path) && <span className="max-w-[40%] shrink-0 truncate text-subtle">{by.get(path)!.join(", ")}</span>}
          </li>
        ))}
      </ul>
      {files.more > 0 && <p className="pt-1 text-2xs text-subtle">and {files.more} others</p>}
    </div>
  );
}

const STARTS = { schedule: "Its schedule", files: "Changed files" };

function Details({ id, details, view }: { id: string; details: RunDetails; view: RunView | null }) {
  const project = useProjectStore((s) => s.currentProject?.path);
  const openTask = useUIStore((s) => s.openTask);
  const [all, setAll] = useState(false);
  const [comparing, setComparing] = useState(false);
  const { run, steps, approvals, files, pipeline } = details;
  const isBusy = useRunStore((s) => busyPipelines(s.runs, run.project_path ?? undefined)).split("\n").includes(run.pipeline_name);

  const over = isFinished(run.status);
  const isHere = !!project && run.project_path === project;
  const rows = timeline(run, steps);
  const tokens = steps.reduce((sum, { tokens: t }) => ({ input: sum.input + (t?.input ?? 0), output: sum.output + (t?.output ?? 0) }), { input: 0, output: 0 });
  const names = new Map(steps.map((s) => [s.node_id, s.node_name || s.node_id]));
  const by = writers(view?.agents ?? {}, (step) => names.get(step) ?? step);
  const length = run.finished_at ? formatDuration(run.started_at, run.finished_at) : "";

  const copyReport = async () => {
    try {
      const { generateRunReport } = await import("../../lib/exportReport");
      const { state, logs } = view ?? (await getPastRun(id));
      await navigator.clipboard.writeText(generateRunReport(state, logs, pipeline, approvals));
      addToast("Run report copied to clipboard", "info");
    } catch {
      addToast("Failed to export run report", "warning");
    }
  };

  return (
    <>
      <SheetBody>
        <SheetSection>
          <div className="flex flex-wrap items-center gap-2">
            <Status status={run.status} label={statusName(run.status)} />
            {run.failed_step && <span className="text-xs text-subtle">at “{run.failed_step}”</span>}
            {unusual(run.how).map((label) => <Badge key={label}>{label}</Badge>)}
            {run.resumed_from && <Badge>resumed</Badge>}
          </div>
          <dl className="grid grid-cols-3 gap-x-4 gap-y-3">
            <Fact label="Started">{formatMoment(run.started_at)}</Fact>
            <Fact label="Time">{length}</Fact>
            <Fact label="Cost">{run.cost_usd > 0 ? formatCost(run.cost_usd) : ""}</Fact>
            <Fact label="Started by">{run.how?.by ? STARTS[run.how.by] : "You"}</Fact>
            <Fact label="Steps">{String(run.steps)}</Fact>
            <Fact label="Tokens">{tokens.input + tokens.output > 0 ? formatTokens(tokens) : ""}</Fact>
          </dl>
          {run.task && (
            <p className="truncate text-xs text-subtle">
              For the task {isHere ? <button type="button" onClick={() => openTask(run.task!.id)} className="text-secondary hover:text-foreground hover:underline">{run.task.title}</button> : run.task.title}
            </p>
          )}
          {run.project_path && !isHere && <p className="truncate text-xs text-subtle" title={run.project_path}>In {folderName(run.project_path)}</p>}
        </SheetSection>

        <SheetSection title="Timeline" action={length && <span className="text-2xs text-subtle tabular-nums">{length}</span>} className="gap-2">
          {rows.length === 0 && <p className="text-xs text-subtle">{over ? "No step ran." : "No step is over yet."}</p>}
          <ol className="flex flex-col">
            {(all ? rows : rows.slice(0, SHOWN)).map((row) => (
              <Step key={row.step.id} row={row} run={run} pipeline={pipeline} canRun={over && isHere && !isBusy} />
            ))}
          </ol>
          {!all && rows.length > SHOWN && <Button size="sm" variant="ghost" onClick={() => setAll(true)}>Show the {rows.length - SHOWN} others</Button>}
        </SheetSection>

        {over && (
          <SheetSection
            title="Files of the project"
            description={files ? "All that changed while it ran, even if something else did it. Files that git ignores are left out." : undefined}
          >
            {files ? <Files files={files} by={by} /> : <p className="text-xs text-subtle">Not known for this run: it was cut short, is older than this version, or the project has too many files.</p>}
          </SheetSection>
        )}

        {approvals.length > 0 && (
          <SheetSection title="Questions" className="gap-3">
            {approvals.map((question, i) => (
              <div key={i} className="text-xs">
                <p className="flex justify-between gap-3">
                  <span className="min-w-0 truncate text-secondary">{question.node_name}</span>
                  <span className="shrink-0 text-subtle">{question.decision ?? "no answer"}{question.decided_at && `, ${formatMoment(question.decided_at)}`}</span>
                </p>
                {question.comment && <p className="mt-0.5 break-words text-muted">“{question.comment}”</p>}
              </div>
            ))}
          </SheetSection>
        )}
      </SheetBody>
      <SheetFooter className="flex-wrap">
        {run.project_path && !isBusy && <Button size="sm" variant="outline" onClick={() => void showRun({ run_id: id, status: run.status, pipeline_name: run.pipeline_name, project_path: run.project_path })}>Show in studio</Button>}
        {over && <Button size="sm" variant="outline" onClick={() => setComparing(true)}>Compare</Button>}
        <Button size="sm" variant="outline" onClick={() => void copyReport()}>Copy report</Button>
        <span className="flex-1" />
        {isHere && !isBusy && canResume(run.status) && <Button size="sm" onClick={() => void resume(id)}>Resume</Button>}
      </SheetFooter>
      {comparing && <CompareRuns details={details} onClose={() => setComparing(false)} />}
    </>
  );
}

function Loaded({ id }: { id: string }) {
  const [details, setDetails] = useState<RunDetails | null>(null);
  const [view, setView] = useState<RunView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [turn, setTurn] = useState(0);
  const over = !details || isFinished(details.run.status);

  useEffect(() => {
    let current = true;
    getRunDetails(id).then((d) => current && setDetails(d), (e) => current && setError(String(e)));
    return () => { current = false; };
  }, [id, turn]);
  // What agents did is in the journal, which can be long: once, at the end
  useEffect(() => {
    let current = true;
    if (details && over) getPastRun(id).then((v) => current && setView(v), () => {});
    return () => { current = false; };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, over, !details]);
  useEffect(() => {
    if (over) return;
    const timer = setInterval(() => setTurn((t) => t + 1), 2000);
    return () => clearInterval(timer);
  }, [over]);
  useEffect(() => {
    const listening = onRunFiles((run) => run === id && setTurn((t) => t + 1));
    return () => void listening.then((stop) => stop());
  }, [id]);

  if (error) return <EmptyState title="This run cannot be read">{error}</EmptyState>;
  return details && <Details id={id} details={details} view={view} />;
}

/** On the right of the history: everything about one run. */
export default function RunPanel() {
  const id = useUIStore((s) => s.examined);
  const examine = useUIStore((s) => s.examine);
  const width = usePanelSize("run", { initial: 480, min: 380, max: 900 });
  if (!id) return null;
  return (
    <aside aria-label="Run" style={{ width: width.size }} className="nokey relative max-w-[60%] shrink-0 border-l border-border bg-surface">
      <Resizer edge="left" label="Panel width" {...width} />
      <div className="flex h-full flex-col">
        <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-border pr-1.5 pl-4">
          <h2 className="min-w-0 truncate font-mono text-xs text-muted" title={id}>{id}</h2>
          <CloseButton onClick={() => examine(null)} />
        </div>
        <Loaded key={id} id={id} />
      </div>
    </aside>
  );
}
