import { useEffect, useRef, type ReactNode } from "react";
import { usePanelSize } from "../../hooks/usePanelSize";
import { pause, resume, showRun, stopOne } from "../../lib/actions";
import { agentStep, doing } from "../../lib/agents";
import { formatCost } from "../../lib/format";
import { folderName } from "../../lib/runs";
import { MODEL_OPTIONS } from "../../data/models";
import { useAgentStore } from "../../stores/agentStore";
import { useProjectStore } from "../../stores/projectStore";
import { inProgress, useRunStore } from "../../stores/runStore";
import { useUIStore } from "../../stores/uiStore";
import { canResume } from "../../types/run";
import ToolList from "../panels/ToolList";
import { Button, CloseButton } from "../ui/button";
import { Resizer } from "../ui/resizer";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";
import { AgentIcon, AgentTime, agentTokens } from "./AgentLine";

function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-2xs text-subtle">{label}</dt>
      <dd className="truncate text-sm text-foreground tabular-nums">{children || "—"}</dd>
    </div>
  );
}

const box = "overflow-y-auto rounded-md border border-border bg-background px-2.5 py-2 text-2xs leading-relaxed break-words whitespace-pre-wrap";

/** The log, which follows its end unless the user looks at something above. */
function Log({ lines }: { lines: string[] }) {
  const ref = useRef<HTMLPreElement>(null);
  const isAtEnd = useRef(true);
  useEffect(() => {
    if (ref.current && isAtEnd.current) ref.current.scrollTop = ref.current.scrollHeight;
  }, [lines]);
  return (
    <pre
      ref={ref}
      onScroll={({ currentTarget: e }) => { isAtEnd.current = e.scrollHeight - e.scrollTop - e.clientHeight < 40; }}
      className={`${box} max-h-96 font-mono text-muted`}
    >
      {lines.slice(-500).join("\n")}
    </pre>
  );
}

const NO_LOGS: string[] = [];

function Details({ runId, stepId }: { runId: string; stepId: string }) {
  const run = useRunStore((s) => s.runs[runId]);
  const agents = useAgentStore((s) => s.agents);
  const project = useProjectStore((s) => s.currentProject?.path);
  const step = run && agentStep(run, stepId);
  if (!step) return <EmptyState title="This run is no longer in memory. Open it again from the history." />;

  const { state } = run;
  const { work, result } = step;
  const isHere = state.project_path === project;
  const role = isHere ? agents.find((a) => a.name === work.agent)?.description : undefined;
  const live = step.status === "running" || step.status === "waiting";
  const running = inProgress(run);
  const paused = state.status === "paused";
  const model = MODEL_OPTIONS.find((m) => m.value === work.model)?.label ?? work.model;
  const logs = run.logs[stepId] ?? NO_LOGS;
  return (
    <>
      <SheetBody>
        <SheetSection>
          <div>
            <p className="flex items-center gap-2 text-sm text-foreground">
              <AgentIcon status={step.status} />
              <span className="min-w-0 truncate">{doing(step)}</span>
            </p>
            <p className="mt-1 truncate text-xs text-subtle">
              {state.pipeline_name}{!isHere && `, in ${folderName(state.project_path)}`}
            </p>
          </div>
          <dl className="grid grid-cols-3 gap-x-4 gap-y-3">
            <Fact label="Time"><AgentTime step={step} /></Fact>
            <Fact label={live && work.read > 0 ? "Read so far" : "Tokens"}>{agentTokens(step)}</Fact>
            <Fact label="Cost">{result?.cost_usd ? formatCost(result.cost_usd) : live ? "Known at the end" : ""}</Fact>
            <Fact label="Model">{model}</Fact>
            <Fact label="Agent">{work.agent ?? "None"}</Fact>
            <Fact label="Tools used">{String(work.tool_count)}</Fact>
          </dl>
          {role && <p className="text-xs text-muted">{role}</p>}
        </SheetSection>
        <SheetSection title="Task">
          <pre className={`${box} max-h-40 font-sans text-xs text-secondary`}>{work.task || "No instructions"}</pre>
        </SheetSection>
        {work.tools.length > 0 && (
          <SheetSection title="Tools">
            <ToolList work={work} live={live} className="max-h-64" />
          </SheetSection>
        )}
        {!live && result?.output && (
          <SheetSection title="Result">
            <pre className={`${box} max-h-64 font-mono text-secondary`}>{result.output}</pre>
          </SheetSection>
        )}
        <SheetSection title="Log">
          {logs.length > 0 ? <Log lines={logs} /> : <p className="text-xs text-subtle">Nothing yet</p>}
        </SheetSection>
      </SheetBody>
      <SheetFooter className="flex-wrap">
        <Button size="sm" variant="outline" onClick={() => void showRun(state)}>Show in studio</Button>
        <span className="flex-1" />
        {running && (
          <Button size="sm" variant="outline" title={paused ? undefined : "What is running goes on to its end, nothing else starts"} onClick={() => void pause(runId, !paused)}>
            {paused ? "Continue the run" : "Pause the run"}
          </Button>
        )}
        {live && <Button size="sm" variant="outline" title="Stop it and give it the same task again" onClick={() => void stopOne(runId, stepId, true)}>Start over</Button>}
        {live && <Button size="sm" variant="danger" title="The other steps go on" onClick={() => void stopOne(runId, stepId)}>Stop</Button>}
        {isHere && !running && canResume(state.status) && <Button size="sm" onClick={() => void resume(runId)}>Resume the run</Button>}
      </SheetFooter>
    </>
  );
}

/** On the right of the monitor: everything about one agent. */
export default function AgentPanel() {
  const watched = useUIStore((s) => s.watched);
  const watch = useUIStore((s) => s.watch);
  const name = useRunStore((s) => watched && (s.runs[watched.run]?.state.node_results[watched.step]?.node_name || watched.step));
  const width = usePanelSize("agent", { initial: 440, min: 340, max: 800 });
  if (!watched) return null;
  return (
    <aside aria-label="Agent" style={{ width: width.size }} className="nokey relative max-w-[60%] shrink-0 border-l border-border bg-surface">
      <Resizer edge="left" label="Panel width" {...width} />
      <div className="flex h-full flex-col">
        <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-border pr-1.5 pl-4">
          <h2 className="min-w-0 truncate text-sm font-semibold text-foreground">{name}</h2>
          <CloseButton onClick={() => watch(null)} />
        </div>
        <Details key={`${watched.run} ${watched.step}`} runId={watched.run} stepId={watched.step} />
      </div>
    </aside>
  );
}
