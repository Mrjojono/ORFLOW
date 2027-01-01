import { beforeEach, describe, expect, it, vi } from "vitest";
import { fillFromTask, moved, neighbour, resultOf } from "../lib/tasks";
import type { RunDetails } from "../types/run";
import type { Task, TaskState } from "../types/task";

const task = (id: number, state: TaskState = "todo", title = `t${id}`): Task => ({
  id, title, details: "", state, created_at: "2027-01-01T00:00:00Z", moved_at: "2027-01-01T00:00:00Z", runs: 0, cost_usd: 0, last_run: null, feedback: 0,
});
const disk: Record<string, Task[]> = {};
let slow: Promise<void> | null = null;
/** Moves that wait to be let through, when they are held. */
let held: (() => void)[] | null = null;

vi.mock("../lib/tauri", async (original) => ({
  ...(await original<object>()),
  listTasks: async (path: string) => { const found = structuredClone(disk[path] ?? []); await slow; return found; },
  listFeedback: async () => [],
  moveTask: async (path: string, id: number, to: TaskState, before: number | null) => {
    if (held) await new Promise<void>((go) => held!.push(go));
    if (id === 99) throw "This task no longer exists";
    disk[path] = moved(disk[path], id, to, before);
  },
  editTask: async (path: string, id: number, changes: Partial<Task>) => { disk[path] = disk[path].map((t) => (t.id === id ? { ...t, ...changes } : t)); },
}));
const { tasksSaved, useTaskStore } = await import("./taskStore");
const store = () => useTaskStore.getState();
const ids = (state: TaskState, tasks = store().tasks) => tasks.filter((t) => t.state === state).map((t) => t.id);

beforeEach(async () => {
  slow = null;
  held = null;
  disk["/A"] = [task(1), task(2), task(3), task(4, "doing")];
  disk["/B"] = [task(9)];
  await store().open("/A");
});

describe("tasks of a project", () => {
  it("moves a card at once, and keeps the order chosen", async () => {
    const saving = store().move("/A", 3, "todo", 1);
    expect(ids("todo")).toEqual([3, 1, 2]);
    await saving;
    await store().move("/A", 1, "doing", 4);
    expect([ids("todo"), ids("doing")]).toEqual([[3, 2], [1, 4]]);
  });

  it("puts a card back if it could not be moved", async () => {
    useTaskStore.setState({ tasks: [...store().tasks, task(99)] });
    await expect(store().move("/A", 99, "done", null)).rejects.toBe("This task no longer exists");
    expect([ids("done"), ids("todo")]).toEqual([[], [1, 2, 3]]);
  });

  it("is not undone by what was being read before a move", async () => {
    let free = () => {};
    slow = new Promise((resolve) => { free = resolve; });
    const reading = store().load();
    slow = null;
    await store().move("/A", 1, "review", null);
    free();
    await reading;
    expect(ids("review")).toEqual([1]);
  });

  it("keeps a move on screen until it is saved, whatever is read meanwhile", async () => {
    const waiting = (held = [] as (() => void)[]);
    const next = async () => { await vi.waitFor(() => expect(waiting).toHaveLength(1)); waiting.pop()!(); };
    const first = store().move("/A", 1, "todo", 3);
    const second = store().move("/A", 1, "todo", null);
    await store().load(); // a run that ends, for instance
    expect(ids("todo")).toEqual([2, 3, 1]);
    await next();
    await first;
    expect([ids("todo"), ids("todo", disk["/A"])]).toEqual([[2, 3, 1], [2, 1, 3]]);
    await next();
    await second;
    expect([ids("todo"), ids("todo", disk["/A"])]).toEqual([[2, 3, 1], [2, 3, 1]]);
  });

  it("leaves nothing of the project before, even what comes late", async () => {
    let free = () => {};
    slow = new Promise((resolve) => { free = resolve; });
    const reading = store().load();
    slow = null;
    const opening = store().open("/B");
    expect(store().tasks).toEqual([]);
    await opening;
    free();
    await reading;
    expect(ids("todo")).toEqual([9]);
    // Typed for A, saved after B was opened
    await store().edit("/A", 1, { details: "typed in A" });
    expect([disk["/A"][0].details, disk["/B"][0].details, ids("todo")]).toEqual(["typed in A", "", [9]]);
  });

  it("knows when everything typed is saved", async () => {
    void store().edit("/A", 1, { title: "new" });
    await tasksSaved();
    expect([disk["/A"][0].title, store().tasks[0].title]).toEqual(["new", "new"]);
  });
});

it("moves with the arrows, without leaving the board", () => {
  const all = [task(1), task(2), task(3), task(4, "done")];
  expect(neighbour(all, all[0], "ArrowUp")).toBeNull();
  expect(neighbour(all, all[2], "ArrowUp")).toEqual({ to: "todo", before: 2 });
  expect(neighbour(all, all[0], "ArrowDown")).toEqual({ to: "todo", before: 3 });
  expect(neighbour(all, all[1], "ArrowDown")).toEqual({ to: "todo", before: null });
  expect(neighbour(all, all[0], "ArrowLeft")).toBeNull();
  expect(neighbour(all, all[3], "ArrowLeft")).toEqual({ to: "review", before: null });
  expect([neighbour(all, all[3], "ArrowRight"), neighbour(all, all[3], "ArrowUp"), neighbour(all, all[0], "a")]).toEqual([null, null, null]);
});

it("gives a pipeline what it asks for, and nothing else", () => {
  const text = { title: "Panier", details: " Il se vide \n" };
  expect(fillFromTask(["TASK", "task_title", "branch"], text)).toEqual({ TASK: "Panier\n\nIl se vide", task_title: "Panier" });
  expect(fillFromTask(["task"], { title: "Panier", details: "" })).toEqual({ task: "Panier" });
});

describe("the result of a run", () => {
  const step = (node_id: string, log_output: string | null, at: number, more = {}) => ({ node_id, log_output, status: "Success", step_key: node_id, finished_at: `2027-01-01T00:00:0${at}Z`, ...more });
  const details = (steps: object[], failed: string | null = null) => ({
    run: { failed_node_id: failed },
    steps,
    pipeline: { nodes: [{ id: "a" }, { id: "loop", children: ["in"] }, { id: "b" }, { id: "side" }], edges: [{ from: "a", to: "loop" }, { from: "loop", to: "b" }] },
  }) as unknown as RunDetails;
  const of = (...args: Parameters<typeof details>) => resultOf(details(...args))?.node_id;

  it("is what the last step gave", () => {
    expect(of([step("side", "s", 1), step("a", "a", 2), step("b", "b", 3)])).toBe("b");
    expect(of([step("in", "turn", 9, { step_key: "loop[0]/in" }), step("loop", "all", 2), step("b", "", 3)])).toBe("loop");
    expect(of([step("b", null, 3)])).toBe("b");
    expect(of([])).toBeUndefined();
  });

  it("is what stopped it, when it failed", () => {
    expect(of([step("a", "ok", 1), step("b", "why", 2, { status: "Failed" })], "b")).toBe("b");
    expect(of([step("in", "why", 1, { status: "Failed", step_key: "loop[0]/in" })], "in")).toBe("in");
  });
});
