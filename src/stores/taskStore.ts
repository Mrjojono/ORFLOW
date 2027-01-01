import { create } from "zustand";
import * as api from "../lib/tauri";
import { moved } from "../lib/tasks";
import type { Feedback, Task, TaskState } from "../types/task";

/*
 * Tasks of the open project, and what users said. Every action takes the project it is
 * about: the user can have opened another one meanwhile.
 */

interface TaskStore {
  /** The project they are about. `null`: none was read yet. */
  path: string | null;
  tasks: Task[];
  feedback: Feedback[];
  error: string | null;
  /** Read those of a project, which becomes the one shown. */
  open: (path: string | null) => Promise<void>;
  /** Read them again: a run can have moved a task. */
  load: () => Promise<void>;
  add: (path: string, title: string) => Promise<number>;
  edit: (path: string, id: number, changes: { title?: string; details?: string }) => Promise<void>;
  move: (path: string, id: number, to: TaskState, before: number | null) => Promise<void>;
  remove: (path: string, id: number) => Promise<void>;
  say: (path: string, text: string, source: string) => Promise<void>;
  /** `task`: the one that answers it. Without one: put aside, or not decided yet. */
  sort: (path: string, id: number, task: number | null, aside?: boolean) => Promise<void>;
  /** Make a task of what a user said. */
  plan: (path: string, id: number) => Promise<number>;
  forgetFeedback: (path: string, id: number) => Promise<void>;
}

/** One at a time, in the order of the user. */
let pending: Promise<unknown> = Promise.resolve();
let latest = 0;
/** Moves that are not saved yet: what is read meanwhile does not know them. */
let moves: { path: string; id: number; to: TaskState; before: number | null }[] = [];

/** Resolves once all that was asked is saved, and read again. */
export const tasksSaved = () => pending;

export const useTaskStore = create<TaskStore>((set, get) => {
  function then<T>(path: string, action: () => Promise<T>): Promise<T> {
    const done = pending.then(async () => {
      try {
        return await action();
      } finally {
        // Even after a failure: what is on screen may be wrong
        if (path === get().path) await get().load();
      }
    });
    pending = done.catch(() => {});
    return done;
  }
  return {
    path: null,
    tasks: [],
    feedback: [],
    error: null,

    open: async (path) => {
      if (path !== get().path) set({ path, tasks: [], feedback: [], error: null });
      await get().load();
    },

    load: async () => {
      const { path } = get();
      if (!path) return;
      const request = ++latest;
      try {
        const [tasks, feedback] = await Promise.all([api.listTasks(path), api.listFeedback(path)]);
        if (request !== latest || path !== get().path) return;
        const shown = moves.filter((m) => m.path === path).reduce((all, m) => moved(all, m.id, m.to, m.before), tasks);
        set({ tasks: shown, feedback, error: null });
      } catch (e) {
        if (request === latest && path === get().path) set({ error: String(e) });
      }
    },

    add: (path, title) => then(path, () => api.addTask(path, title, "")),
    edit: (path, id, changes) => then(path, () => api.editTask(path, id, changes)),
    move: (path, id, to, before) => {
      const move = { path, id, to, before };
      moves.push(move);
      if (path === get().path) set((s) => ({ tasks: moved(s.tasks, id, to, before) }));
      return then(path, () => api.moveTask(path, id, to, before).finally(() => { moves = moves.filter((m) => m !== move); }));
    },
    remove: (path, id) => then(path, () => api.removeTask(path, id)),
    say: (path, text, source) => then(path, async () => void (await api.addFeedback(path, text, source))),
    sort: (path, id, task, aside = false) => then(path, () => api.sortFeedback(path, id, task, aside)),
    plan: (path, id) => then(path, () => api.planFeedback(path, id)),
    forgetFeedback: (path, id) => then(path, () => api.removeFeedback(path, id)),
  };
});
