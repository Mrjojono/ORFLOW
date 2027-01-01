import { useEffect, useState } from "react";
import { GitCompareArrows } from "lucide-react";
import { formatCost, formatDuration, formatMoment } from "../../lib/format";
import { computePipelineDiff } from "../../lib/pipelineDiff";
import { pairSteps, type StepPair } from "../../lib/runDetails";
import { statusName } from "../../lib/runs";
import { getRunDetails, searchRuns } from "../../lib/tauri";
import { isFinished, type RunDetails, type RunRow, type RunStepRow } from "../../types/run";
import { Dialog, DialogBody } from "../ui/dialog";
import { ErrorBox } from "../ui/field";
import { OutputBox } from "../ui/facts";
import { Select } from "../ui/select";
import { Status, StatusIcon } from "../ui/status";

const lasted = (x: { started_at: string | null; finished_at: string | null }) =>
  x.started_at && x.finished_at ? formatDuration(x.started_at, x.finished_at) : "";
const cost = (usd: number | null) => (usd ? formatCost(usd) : "—");
const columns = "grid grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)_minmax(0,1fr)] items-center gap-3";

function Cell({ step }: { step: RunStepRow | null }) {
  if (!step) return <span className="text-subtle">Did not run</span>;
  return (
    <span className="flex min-w-0 items-center gap-2 text-muted tabular-nums">
      <StatusIcon status={step.status} />
      <span className="truncate">{[lasted(step), step.cost_usd ? formatCost(step.cost_usd) : ""].filter(Boolean).join(" · ")}</span>
    </span>
  );
}

function Pair({ pair }: { pair: StepPair }) {
  const [open, setOpen] = useState(false);
  const outputs = [pair.before, pair.after];
  return (
    <li data-pair={pair.key} className="py-0.5">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={`${columns} w-full rounded-sm px-2 py-1.5 text-left text-xs hover:bg-hover`}>
        <span className="flex min-w-0 items-baseline gap-2">
          <span className="min-w-0 truncate text-secondary">{pair.name}</span>
          <span className={pair.same === false ? "shrink-0 text-2xs text-warning" : "shrink-0 text-2xs text-subtle"}>
            {pair.same === false ? "different" : pair.same ? "same result" : ""}
          </span>
        </span>
        <Cell step={pair.before} />
        <Cell step={pair.after} />
      </button>
      {open && (
        <div className="grid grid-cols-2 gap-3 px-2 pt-1 pb-3">
          {outputs.map((step, i) => (
            <OutputBox key={i} className="max-h-72">{step ? step.log_output ?? "Its result was deleted." : "Did not run"}</OutputBox>
          ))}
        </div>
      )}
    </li>
  );
}

/** What differs between a run and another one of the same pipeline. */
export default function CompareRuns({ details, onClose }: { details: RunDetails; onClose: () => void }) {
  const { run } = details;
  const [others, setOthers] = useState<RunRow[] | null>(null);
  const [chosen, setChosen] = useState("");
  const [other, setOther] = useState<RunDetails | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const whose = run.project_path ? { project: run.project_path } : ("unsorted" as const);
    searchRuns({ whose, text: run.pipeline_name }, 200).then(({ runs }) => {
      const same = runs.filter((r) => r.pipeline_name === run.pipeline_name && r.id !== run.id && isFinished(r.status));
      setOthers(same);
      // The one before it says most often what changed
      setChosen((same.find((r) => r.started_at < run.started_at) ?? same[0])?.id ?? "");
    }, (e) => setError(String(e)));
  }, [run]);
  useEffect(() => {
    let current = true;
    setOther(null);
    if (chosen) getRunDetails(chosen).then((d) => current && setOther(d), (e) => current && setError(String(e)));
    return () => { current = false; };
  }, [chosen]);

  // The older one is always on the left
  const [a, b] = other && other.run.started_at > run.started_at ? [details, other] : [other, details];
  const pairs = a && b ? pairSteps(a.steps, b.steps) : [];
  const changes = a?.pipeline && b?.pipeline ? computePipelineDiff(a.pipeline, b.pipeline) : null;
  const facts: [string, (r: RunRow) => string][] = [
    ["Time", (r) => lasted(r) || "—"],
    ["Cost", (r) => cost(r.cost_usd)],
    ["Steps", (r) => String(r.steps)],
  ];
  return (
    <Dialog
      open
      onClose={onClose}
      icon={<GitCompareArrows />}
      title="Compare Runs"
      description={run.pipeline_name}
      className="max-w-4xl"
    >
      <DialogBody className="flex flex-col gap-5">
        {error && <ErrorBox>{error}</ErrorBox>}
        {others?.length === 0 && <p className="text-sm text-muted">This pipeline has no other run to compare with.</p>}
        {others && others.length > 0 && (
          <div className="flex items-center gap-3">
            <span className="text-xs text-muted">Compare the run of {formatMoment(run.started_at, true)} with</span>
            <Select
              aria-label="Other run"
              className="w-72"
              value={chosen}
              onValueChange={setChosen}
              options={others.map((r) => ({ value: r.id, label: `${formatMoment(r.started_at, true)}, ${statusName(r.status)}` }))}
            />
          </div>
        )}
        {a && b && (
          <>
            <section>
              <div className={`${columns} border-b border-border px-2 pb-2 text-xs`}>
                <span />
                {[a, b].map(({ run: r }) => (
                  <span key={r.id} className="flex min-w-0 flex-col gap-1">
                    <span className="truncate font-medium text-foreground">{formatMoment(r.started_at, true)}{r.id === run.id && " (this one)"}</span>
                    <Status status={r.status} label={statusName(r.status)} />
                  </span>
                ))}
              </div>
              <dl>
                {facts.map(([label, value]) => (
                  <div key={label} className={`${columns} px-2 py-1 text-xs tabular-nums`}>
                    <dt className="text-subtle">{label}</dt>
                    <dd className="text-secondary">{value(a.run)}</dd>
                    <dd className="text-secondary">{value(b.run)}</dd>
                  </div>
                ))}
              </dl>
            </section>
            <section>
              <h3 className="mb-1 px-2 text-sm font-semibold text-foreground">Steps</h3>
              <ul>{pairs.map((pair) => <Pair key={pair.key} pair={pair} />)}</ul>
            </section>
            <section className="px-2">
              <h3 className="mb-1 text-sm font-semibold text-foreground">Changes of the pipeline</h3>
              {changes === null ? (
                <p className="text-xs text-subtle">Not known: an older version did not keep it.</p>
              ) : changes.length === 0 ? (
                <p className="text-xs text-subtle">None: both ran the same pipeline.</p>
              ) : (
                <ul className="flex flex-col gap-1 text-xs text-secondary">{changes.map((c, i) => <li key={i} className="break-words">{c.description}</li>)}</ul>
              )}
            </section>
          </>
        )}
      </DialogBody>
    </Dialog>
  );
}
