import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from "react";
import { MessageSquare } from "lucide-react";
import { addToast } from "../../lib/errorReporter";
import { formatCost } from "../../lib/format";
import { neighbour, TASK_STATES } from "../../lib/tasks";
import { cn } from "../../lib/utils";
import { useRunStore } from "../../stores/runStore";
import { useTaskStore } from "../../stores/taskStore";
import { useUIStore } from "../../stores/uiStore";
import type { Task, TaskState } from "../../types/task";
import { Button } from "../ui/button";
import { StatusIcon } from "../ui/status";

/** Tasks that are done and shown at first: they only grow in number. */
const DONE_SHOWN = 15;
/** Less than this is a click. */
const DRAG_FROM = 5;
/** Close to an edge, the page follows. */
const EDGE = 48;

/** What was done for a task, in a few signs. */
export function TaskFacts({ task }: { task: Task }) {
  const live = useRunStore((s) => (task.last_run ? s.runs[task.last_run.id]?.state.status : undefined));
  const asking = useRunStore((s) => !!task.last_run && !!s.runs[task.last_run.id]?.questions.length);
  const { last_run: run, feedback } = task;
  if (!run && !feedback) return null;
  return (
    <span className="flex min-w-0 items-center gap-2.5 text-2xs text-subtle tabular-nums">
      {run && (
        <span className="flex min-w-0 items-center gap-1" title={`Last run: ${live ?? run.status}`}>
          <StatusIcon status={asking ? "paused" : live ?? run.status} className="size-3" />
          <span className="min-w-0 truncate">{asking ? "needs your answer" : run.pipeline_name}</span>
        </span>
      )}
      {task.cost_usd > 0 && <span>{formatCost(task.cost_usd)}</span>}
      {feedback > 0 && (
        <span className="flex items-center gap-1" title={`${feedback} ${feedback === 1 ? "user" : "users"} asked for it`}>
          <MessageSquare aria-hidden className="size-3" />{feedback}
        </span>
      )}
    </span>
  );
}

const card = "flex w-full cursor-pointer flex-col gap-1.5 rounded-md border border-border bg-elevated px-3 py-2 text-left select-none";

function CardContent({ task }: { task: Task }) {
  return (
    <>
      <span className="line-clamp-3 text-sm break-words text-foreground">{task.title}</span>
      <TaskFacts task={task} />
    </>
  );
}

interface Drag {
  task: Task;
  /** Where the card is on the screen. */
  x: number;
  y: number;
  width: number;
  to: { state: TaskState; before: number | null } | null;
}

/** The place under the pointer: a column, and the card below. */
function placeAt(board: HTMLElement, x: number, y: number, moving: number): Drag["to"] {
  const column = [...board.querySelectorAll<HTMLElement>("[data-column]")].find((c) => {
    const box = c.getBoundingClientRect();
    return x >= box.left && x <= box.right;
  });
  if (!column) return null;
  const state = column.dataset.column as TaskState;
  // What is done is sorted by date
  if (state === "done") return { state, before: null };
  const below = [...column.querySelectorAll<HTMLElement>("[data-task]")].find((c) => {
    const box = c.getBoundingClientRect();
    return Number(c.dataset.task) !== moving && y < box.top + box.height / 2;
  });
  return { state, before: below ? Number(below.dataset.task) : null };
}

/** Tasks in columns, moved with the mouse, or with Alt and the arrows. */
export default function TaskBoard({ path, tasks }: { path: string; tasks: Task[] }) {
  const move = useTaskStore((s) => s.move);
  const opened = useUIStore((s) => s.openedTask);
  const openTask = useUIStore((s) => s.openTask);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [allDone, setAllDone] = useState(false);
  const board = useRef<HTMLDivElement>(null);
  const stop = useRef<(() => void) | null>(null);
  const wasDragged = useRef(false);
  const focus = useRef<number | null>(null);

  const go = (id: number, to: TaskState, before: number | null) => void move(path, id, to, before).catch((e) => addToast(String(e)));

  // A card that changes column is another element: the keyboard must stay on it
  useLayoutEffect(() => {
    if (focus.current === null) return;
    board.current?.querySelector<HTMLElement>(`[data-task="${focus.current}"]`)?.focus();
    focus.current = null;
  }, [tasks]);
  useEffect(() => () => stop.current?.(), []);

  const start = (e: ReactPointerEvent<HTMLElement>, task: Task) => {
    if (e.button !== 0 || !board.current) return;
    wasDragged.current = false;
    const element = board.current;
    const page = element.closest("main");
    const box = e.currentTarget.getBoundingClientRect();
    const from = { x: e.clientX, y: e.clientY };
    let at: Drag | null = null;
    const onMove = (m: PointerEvent) => {
      if (!at && Math.hypot(m.clientX - from.x, m.clientY - from.y) < DRAG_FROM) return;
      const edges = page?.getBoundingClientRect();
      if (edges && m.clientY < edges.top + EDGE) page?.scrollBy(0, -12);
      else if (edges && m.clientY > edges.bottom - EDGE) page?.scrollBy(0, 12);
      at = { task, x: box.left + m.clientX - from.x, y: box.top + m.clientY - from.y, width: box.width, to: placeAt(element, m.clientX, m.clientY, task.id) };
      setDrag(at);
    };
    const end = (drop: boolean) => {
      stop.current?.();
      if (!at) return;
      wasDragged.current = true;
      if (drop && at.to) go(task.id, at.to.state, at.to.before);
    };
    const onUp = () => end(true);
    const onCancel = () => end(false);
    const onKey = (k: globalThis.KeyboardEvent) => k.key === "Escape" && end(false);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey);
    stop.current = () => {
      stop.current = null;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey);
      setDrag(null);
    };
  };

  const onKeyDown = (e: KeyboardEvent, task: Task) => {
    if (!e.altKey) return;
    const next = neighbour(tasks, task, e.key);
    if (!next) return;
    e.preventDefault();
    focus.current = task.id;
    go(task.id, next.to, next.before);
  };

  // Above the card that is carried
  const line = <div aria-hidden className="relative z-50 -my-1 h-0.5 rounded-full bg-ring" />;
  return (
    <div ref={board} className={cn("grid flex-1 grid-cols-[repeat(4,minmax(11rem,1fr))] gap-3 overflow-x-auto pb-2", drag && "cursor-grabbing")}>
      {TASK_STATES.map(({ value, label, icon }) => {
        const all = tasks.filter((t) => t.state === value);
        const shown = value === "done" && !allDone ? all.slice(0, DONE_SHOWN) : all;
        const target = drag?.to?.state === value ? drag.to : null;
        return (
          <section key={value} data-column={value} aria-label={label} className={cn("flex min-h-40 min-w-0 flex-col rounded-lg border border-border-subtle bg-surface", target && "border-border-strong")}>
            <h3 className="flex h-9 shrink-0 items-center gap-2 px-3 text-xs font-medium text-muted">
              <StatusIcon status={icon} />
              {label}
              <span className="ml-auto text-2xs font-normal text-subtle tabular-nums">{all.length}</span>
            </h3>
            <div className="flex flex-1 flex-col gap-2 px-2 pb-2">
              {shown.map((t) => (
                <div key={t.id} className="contents">
                  {target?.before === t.id && line}
                  <button
                    type="button"
                    data-task={t.id}
                    aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Alt+ArrowUp Alt+ArrowDown"
                    onPointerDown={(e) => start(e, t)}
                    onKeyDown={(e) => onKeyDown(e, t)}
                    // The end of a drag is not a click. Enter and Space are: they have no `detail`
                    onClick={(e) => (e.detail === 0 || !wasDragged.current) && openTask(t.id)}
                    className={cn(card, "transition-colors duration-100 hover:border-border-strong", opened === t.id && "border-ring", drag?.task.id === t.id && "opacity-40")}
                  >
                    <CardContent task={t} />
                  </button>
                </div>
              ))}
              {target && target.before === null && line}
              {shown.length < all.length && <Button size="sm" variant="ghost" onClick={() => setAllDone(true)}>Show the {all.length - shown.length} others</Button>}
            </div>
          </section>
        );
      })}
      {drag && (
        <div aria-hidden style={{ left: drag.x, top: drag.y, width: drag.width }} className={cn(card, "pointer-events-none fixed z-40 border-border-strong shadow-float")}>
          <CardContent task={drag.task} />
        </div>
      )}
    </div>
  );
}
