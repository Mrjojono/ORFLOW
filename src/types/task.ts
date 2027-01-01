/** Mirrors `core/src/tasks.rs`. */
export type TaskState = "todo" | "doing" | "review" | "done";

export interface Task {
  id: number;
  title: string;
  details: string;
  state: TaskState;
  created_at: string;
  /** When it came in this state. */
  moved_at: string;
  /** How many runs were asked for it, what they cost, and the last one. */
  runs: number;
  cost_usd: number;
  last_run: { id: string; pipeline_name: string; status: string } | null;
  /** How many users asked for it. */
  feedback: number;
}

/** Something a user said. */
export interface Feedback {
  id: number;
  text: string;
  /** Who said it, or where. May be empty. */
  source: string;
  created_at: string;
  /** The task made of it. */
  task: TaskRef | null;
  /** Nothing will be done about it. */
  aside: boolean;
}

export interface TaskRef {
  id: number;
  title: string;
}

export interface Activity {
  at: string;
  /** `planned`: a task was made of what a user said. */
  what: "added" | "moved" | "removed" | "feedback" | "planned" | "run";
  /** Title of the task, start of what the user said, or name of the pipeline. */
  title: string;
  /** New state of the task, or how the run ended. */
  detail: string | null;
  /** `null`: no task, or it no longer exists. */
  task_id: number | null;
  /** For a run: title of its task. */
  task_title: string | null;
  run_id: string | null;
}
