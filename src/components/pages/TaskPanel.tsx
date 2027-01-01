import { useEffect, useState } from "react";
import { ChevronDown, Play } from "lucide-react";
import { usePanelSize } from "../../hooks/usePanelSize";
import { useSavedText } from "../../hooks/useSavedText";
import { resume, runForTask } from "../../lib/actions";
import { addToast } from "../../lib/errorReporter";
import { formatCost, formatMoment } from "../../lib/format";
import { statusName, unusual } from "../../lib/runs";
import { resultOf, TASK_STATES } from "../../lib/tasks";
import { getRunDetails, listTaskRuns, onRunFiles } from "../../lib/tauri";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useRunStore } from "../../stores/runStore";
import { useTaskStore } from "../../stores/taskStore";
import { useUIStore } from "../../stores/uiStore";
import { canResume, isFinished, type RunDetails, type RunRow } from "../../types/run";
import type { Task, TaskState } from "../../types/task";
import { Badge } from "../ui/badge";
import { Button, CloseButton } from "../ui/button";
import { ConfirmDelete } from "../ui/confirm-delete";
import { OutputBox } from "../ui/facts";
import { Field } from "../ui/field";
import { Input, Textarea } from "../ui/input";
import { Menu, MenuContent, MenuItem, MenuLabel, MenuTrigger } from "../ui/menu";
import { Resizer } from "../ui/resizer";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";
import { StatusIcon } from "../ui/status";

const warn = (e: unknown) => addToast(String(e));

/** What a run that is over gave, without leaving the task. */
function Result({ id }: { id: string }) {
  const [details, setDetails] = useState<RunDetails | null>(null);
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    let current = true;
    getRunDetails(id).then((d) => current && setDetails(d), () => {});
    return () => { current = false; };
  }, [id, turn]);
  useEffect(() => {
    const listening = onRunFiles((run) => run === id && setTurn((t) => t + 1));
    return () => void listening.then((stop) => stop());
  }, [id]);
  if (!details) return null;
  const { run, files } = details;
  const step = resultOf(details);
  const count = files ? files.changed.length + files.created.length + files.deleted.length + files.more : 0;
  return (
    <div className="mt-2 flex flex-col gap-1.5">
      {run.failed_step && <p className="text-xs text-secondary">Stopped at “{run.failed_step}”</p>}
      {step && (step.log_output === null
        ? <p className="text-xs text-subtle">Its result was deleted, as chosen in the settings.</p>
        : step.log_output.trim() && <OutputBox className="max-h-64">{step.log_output}</OutputBox>)}
      {count > 0 && <p className="text-2xs text-subtle">{count} {count === 1 ? "file" : "files"} changed while it ran</p>}
    </div>
  );
}

function TaskRun({ row, latest }: { row: RunRow; latest: boolean }) {
  const live = useRunStore((s) => s.runs[row.id]);
  const goTo = useUIStore((s) => s.goTo);
  const [chosen, setOpen] = useState<boolean | null>(null);
  const open = chosen ?? latest;
  const status = live?.state.status ?? row.status;
  const over = isFinished(status);
  const asking = !!live?.questions.length;
  const cost = Math.max(live?.state.total_cost_usd ?? 0, row.cost_usd);
  const examine = () => {
    const { examine, setHistoryView, goTo } = useUIStore.getState();
    examine(row.id);
    setHistoryView("runs");
    goTo("history");
  };
  return (
    <li data-run={row.id} className="px-3 py-2">
      <div className="flex min-h-6 items-center gap-2 text-xs text-subtle tabular-nums">
        <StatusIcon status={asking ? "paused" : status} />
        <button type="button" aria-expanded={over ? open : undefined} disabled={!over} onClick={() => setOpen(!open)} className="min-w-0 truncate text-sm text-foreground enabled:hover:underline">{row.pipeline_name}</button>
        {unusual(row.how).map((label) => <Badge key={label}>{label}</Badge>)}
        <span className="flex-1" />
        {cost > 0 && <span>{formatCost(cost)}</span>}
        <span className="whitespace-nowrap">{over ? formatMoment(row.started_at) : asking ? "needs your answer" : status === "queued" ? "waits for its turn" : statusName(status)}</span>
      </div>
      {over && open && <Result id={row.id} />}
      {(!over || open) && (
        <div className="mt-2 flex gap-2">
          {over ? <Button size="xs" variant="outline" onClick={examine}>Details</Button> : <Button size="xs" variant={asking ? "primary" : "outline"} onClick={() => goTo("monitor")}>{asking ? "Answer" : "Follow it"}</Button>}
          {latest && over && canResume(status) && <Button size="xs" variant="outline" onClick={() => void resume(row.id)}>Resume</Button>}
        </div>
      )}
    </li>
  );
}

function Runs({ path, task }: { path: string; task: Task }) {
  const pipelines = usePipelineStore((s) => s.pipelines);
  const goTo = useUIStore((s) => s.goTo);
  const [runs, setRuns] = useState<RunRow[]>([]);
  // The task is read again each time one of its runs starts or ends
  useEffect(() => {
    let current = true;
    listTaskRuns(path, task.id).then((all) => current && setRuns(all), () => {});
    return () => { current = false; };
  }, [path, task]);
  return (
    <SheetSection
      title="Runs"
      description={runs.length === 0 ? "Have a pipeline work on this task: it receives its text, and its result stays here." : undefined}
      action={pipelines.length === 0 ? (
        <Button size="sm" variant="outline" onClick={() => goTo("studio")}>Create a pipeline</Button>
      ) : (
        <Menu>
          <MenuTrigger asChild>
            <Button size="sm" variant={task.state === "review" ? "outline" : "primary"}><Play />Run a pipeline<ChevronDown /></Button>
          </MenuTrigger>
          <MenuContent align="end" className="max-w-72 min-w-48">
            <MenuLabel>Work on this task with</MenuLabel>
            {pipelines.map((p) => <MenuItem key={p.path} onSelect={() => void runForTask(task.id, p.path)}><span className="min-w-0 truncate">{p.name}</span></MenuItem>)}
          </MenuContent>
        </Menu>
      )}
    >
      {runs.length > 0 && (
        <ul className="divide-y divide-border-subtle rounded-md border border-border">
          {runs.map((row, i) => <TaskRun key={row.id} row={row} latest={i === 0} />)}
        </ul>
      )}
    </SheetSection>
  );
}

function Details({ path, task }: { path: string; task: Task }) {
  const { edit, move, remove } = useTaskStore.getState();
  const feedback = useTaskStore((s) => s.feedback).filter((f) => f.task?.id === task.id);
  const openTask = useUIStore((s) => s.openTask);
  const [asking, setAsking] = useState(false);
  // An empty title is not saved: the one before stays
  const title = useSavedText(task.title, (text) => void (text.trim() && edit(path, task.id, { title: text }).catch(warn)));
  const details = useSavedText(task.details, (text) => void edit(path, task.id, { details: text }).catch(warn));
  const put = (to: TaskState) => void move(path, task.id, to, null).catch(warn);
  return (
    <>
      <SheetBody>
        <SheetSection>
          <Field label="Title">{(id) => <Input id={id} placeholder={task.title} {...title} />}</Field>
          <Field label="State" hint={`Added ${formatMoment(task.created_at)}`}>
            {(id) => <Select id={id} value={task.state} onValueChange={(state) => put(state as TaskState)} options={TASK_STATES} />}
          </Field>
          <Field label="Details" hint="A pipeline with a variable named “task” receives the title and this text.">
            {(id) => <Textarea id={id} rows={6} placeholder="What is expected, where, and how to check it" {...details} />}
          </Field>
        </SheetSection>
        <Runs path={path} task={task} />
        {feedback.length > 0 && (
          <SheetSection title="Asked by users" className="gap-3">
            {feedback.map((f) => (
              <div key={f.id} className="text-xs">
                <p className="line-clamp-4 break-words whitespace-pre-wrap text-secondary">{f.text}</p>
                <p className="mt-0.5 text-2xs text-subtle">{[f.source, formatMoment(f.created_at)].filter(Boolean).join(", ")}</p>
              </div>
            ))}
          </SheetSection>
        )}
      </SheetBody>
      <SheetFooter>
        <ConfirmDelete
          label="Delete"
          question="Delete this task? Its runs stay in the history."
          asking={asking}
          onAsk={setAsking}
          onConfirm={() => { openTask(null); void remove(path, task.id).catch(warn); }}
        />
        {!asking && task.state === "review" && <Button variant="outline" onClick={() => put("doing")}>Not yet</Button>}
        {!asking && task.state !== "done" && <Button variant={task.state === "review" ? "primary" : "outline"} onClick={() => put("done")}>Mark as done</Button>}
      </SheetFooter>
    </>
  );
}

/** On the right of the tasks: one of them, from what was asked to what was done. */
export default function TaskPanel({ path }: { path: string }) {
  const id = useUIStore((s) => s.openedTask);
  const openTask = useUIStore((s) => s.openTask);
  const task = useTaskStore((s) => s.tasks.find((t) => t.id === id));
  const width = usePanelSize("task", { initial: 420, min: 340, max: 800 });
  if (id === null) return null;
  return (
    <aside aria-label="Task" style={{ width: width.size }} className="nokey relative max-w-[60%] shrink-0 border-l border-border bg-surface">
      <Resizer edge="left" label="Panel width" {...width} />
      <div className="flex h-full flex-col">
        <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-border pr-1.5 pl-4">
          <h2 className="min-w-0 truncate text-sm font-semibold text-foreground">{task?.title ?? "Task"}</h2>
          <CloseButton onClick={() => openTask(null)} />
        </div>
        {task ? <Details key={id} path={path} task={task} /> : <EmptyState title="This task no longer exists" />}
      </div>
    </aside>
  );
}
