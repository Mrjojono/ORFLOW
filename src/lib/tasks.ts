import type { RunDetails, RunStepRow } from "../types/run";
import type { Task, TaskState } from "../types/task";

/** In the order of the work. `icon`: a state of `ui/status`. */
export const TASK_STATES: { value: TaskState; label: string; icon: string }[] = [
  { value: "todo", label: "To do", icon: "pending" },
  { value: "doing", label: "In progress", icon: "running" },
  { value: "review", label: "To check", icon: "paused" },
  { value: "done", label: "Done", icon: "success" },
];

export const taskState = (state: string | null) => TASK_STATES.find((s) => s.value === state) ?? TASK_STATES[0];

type Text = Pick<Task, "title" | "details">;

export const taskText = ({ title, details }: Text) => [title, details.trim()].filter(Boolean).join("\n\n");

/** What a pipeline that asks for a task receives, by the names of its variables. */
export function fillFromTask(names: string[], task: Text): Record<string, string> {
  const known: Record<string, string> = { task: taskText(task), task_title: task.title, task_details: task.details };
  return Object.fromEntries(names.flatMap((name) => (name.toLowerCase() in known ? [[name, known[name.toLowerCase()]]] : [])));
}

/**
 * Where a task goes: in a state, before another one. As the engine does it, so that the
 * screen does not wait. What is done is shown by date.
 */
export function moved(tasks: Task[], id: number, to: TaskState, before: number | null): Task[] {
  const task = tasks.find((t) => t.id === id);
  if (!task) return tasks;
  const others = tasks.filter((t) => t.id !== id);
  const next = task.state === to ? task : { ...task, state: to, moved_at: new Date().toISOString() };
  if (to === "done") return task.state === to ? tasks : [next, ...others];
  const at = others.findIndex((t) => t.id === before && t.state === to);
  return at < 0 ? [...others, next] : [...others.slice(0, at), next, ...others.slice(at)];
}

/** The next place of a task when it is moved with the keyboard. `null`: it cannot go there. */
export function neighbour(tasks: Task[], task: Task, key: string): { to: TaskState; before: number | null } | null {
  const column = tasks.filter((t) => t.state === task.state);
  const at = column.indexOf(task);
  if (key === "ArrowLeft" || key === "ArrowRight") {
    const to = TASK_STATES[TASK_STATES.findIndex((s) => s.value === task.state) + (key === "ArrowRight" ? 1 : -1)];
    return to ? { to: to.value, before: null } : null;
  }
  if (task.state === "done") return null;
  if (key === "ArrowUp" && at > 0) return { to: task.state, before: column[at - 1].id };
  if (key === "ArrowDown" && at < column.length - 1) return { to: task.state, before: column[at + 2]?.id ?? null };
  return null;
}

/** What a run has to show: what its last step gave, or the one that stopped it. */
export function resultOf({ run, steps, pipeline }: Pick<RunDetails, "run" | "steps" | "pipeline">): RunStepRow | null {
  const over = steps.filter((s) => s.finished_at && !s.step_key?.includes("/"));
  if (run.failed_node_id) {
    const failed = [...steps, ...over].reverse().find((s) => s.node_id === run.failed_node_id);
    if (failed) return failed;
  }
  const inside = new Set(pipeline?.nodes.flatMap((n) => n.children ?? []));
  const followed = new Set(pipeline?.edges.map((e) => e.from));
  const good = over
    .filter((s) => s.status === "Success" && !inside.has(s.node_id))
    .sort((a, b) => b.finished_at!.localeCompare(a.finished_at!));
  const last = good.filter((s) => !followed.has(s.node_id));
  // A last step without anything to say: what led to it says more
  return last.find((s) => s.log_output?.trim()) ?? good.find((s) => s.log_output?.trim()) ?? last[0] ?? null;
}
