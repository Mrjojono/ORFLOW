import { create } from "zustand";
import type {
  AgentUpdate,
  ApprovalRequest,
  How,
  NodeLogBatchEvent,
  NodeLogEvent,
  RunRow,
  RunState,
  RunStateDelta,
  RunView,
  Work,
} from "../types/run";
import { isFinished } from "../types/run";
import * as api from "../lib/tauri";
import type { Pipeline } from "../types/pipeline";

/** Lines kept on screen for each step. All of them are on the disk. */
const MAX_LOG_LINES = 2000;
const LOG_FLUSH_INTERVAL = 100; // ms
/** Finished runs that can still be shown at once. */
const MAX_FINISHED = 10;

/** A run in progress, waiting, or the last one of its pipeline. */
export interface LiveRun {
  state: RunState;
  logs: Record<string, string[]>;
  /** What each AI step does, by id. */
  agents: Record<string, Work>;
  /** Questions waiting for an answer, oldest first. */
  questions: ApprovalRequest[];
  /** The last answer given, shown for a moment. */
  answered: "approved" | "rejected" | null;
  /** Cost of the run when each loop started. */
  loopCostSnapshot: Record<string, number>;
}

export const inProgress = (run: LiveRun | undefined) => !!run && !isFinished(run.state.status);

/** Pipelines are told apart by project, then by identity. A file never saved by the app only has a name. */
export const pipelineKey = (project: string | null | undefined, pipeline: { id?: string | null; name: string }) =>
  `${project ?? ""}\n${pipeline.id ?? pipeline.name}`;

const keyOf = (state: RunState) =>
  pipelineKey(state.project_path, { id: state.pipeline_id, name: state.pipeline_name });

const answerTimers: Record<string, ReturnType<typeof setTimeout>> = {};
let historyDebounce: ReturnType<typeof setTimeout> | null = null;

/* ── Logs: gathered, then shown together ── */
let logBuffer: Record<string, Record<string, string[]>> = {};
let logFlushTimer: ReturnType<typeof setTimeout> | null = null;

function flushLogBuffer() {
  if (logFlushTimer) clearTimeout(logFlushTimer);
  logFlushTimer = null;
  const buffer = logBuffer;
  logBuffer = {};
  if (Object.keys(buffer).length === 0) return;
  useRunStore.setState((s) => {
    const runs = { ...s.runs };
    for (const [runId, added] of Object.entries(buffer)) {
      const run = runs[runId];
      if (!run) continue;
      const logs = { ...run.logs };
      let { loopCostSnapshot } = run;
      for (const [nodeId, lines] of Object.entries(added)) {
        const merged = (logs[nodeId] ?? []).concat(lines);
        logs[nodeId] = merged.length > MAX_LOG_LINES ? merged.slice(-MAX_LOG_LINES) : merged;
        if (!(nodeId in loopCostSnapshot) && lines.some((l) => /^--- Loop iteration 1\/\d+:/.test(l))) {
          loopCostSnapshot = { ...loopCostSnapshot, [nodeId]: run.state.total_cost_usd };
        }
      }
      runs[runId] = { ...run, logs, loopCostSnapshot };
    }
    return { runs };
  });
}

/* ── Progress of the steps: drawn once per image, however much arrives ── */
let deltas: RunStateDelta[] = [];
let logs: NodeLogBatchEvent[] = [];
let works: AgentUpdate[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;

export function receiveDelta(delta: RunStateDelta) {
  deltas.push(delta);
  timer ??= setTimeout(flushProgress, 16);
}

export function receiveLogs(batch: NodeLogBatchEvent) {
  logs.push(batch);
  timer ??= setTimeout(flushProgress, 16);
}

export function receiveWork(update: AgentUpdate) {
  works.push(update);
  timer ??= setTimeout(flushProgress, 16);
}

/** Before anything that must come after it. React draws what changes in one go only once. */
function flushProgress() {
  if (timer) clearTimeout(timer);
  timer = null;
  const [states, lines, agents] = [deltas, logs, works];
  [deltas, logs, works] = [[], [], []];
  const store = useRunStore.getState();
  if (states.length) store.handleRunDelta(...states);
  if (agents.length) store.handleAgentUpdate(...agents);
  lines.forEach(store.handleNodeLogBatch);
}

/* ── Events of the engine ── */
export type RunEvent =
  | { name: "run-update"; payload: RunState }
  | { name: "run-update-delta"; payload: RunStateDelta }
  | { name: "node-log"; payload: NodeLogEvent }
  | { name: "node-log-batch"; payload: NodeLogBatchEvent }
  | { name: "agent-update"; payload: AgentUpdate }
  | { name: "approval-requested"; payload: ApprovalRequest };

/** Events kept aside until the runs they are about are known. */
let early: RunEvent[] | null = null;

export function receive(event: RunEvent) {
  if (early) {
    early.push(event);
    return;
  }
  const { name, payload } = event;
  const store = useRunStore.getState();
  if (name === "run-update") store.handleRunUpdate(payload);
  else if (name === "run-update-delta") receiveDelta(payload);
  else if (name === "agent-update") receiveWork(payload);
  else if (name === "node-log-batch") receiveLogs(payload);
  else if (name === "node-log") receiveLogs({ run_id: payload.run_id, node_id: payload.node_id, lines: [payload.line] });
  else store.handleApprovalRequest(payload);
}

/**
 * Find the runs that are already going on: the window was reloaded, not the engine.
 * `listening`: resolves once no event can be missed any more.
 */
export async function restoreRuns(listening: Promise<unknown>) {
  early = [];
  const views = await listening.then(api.listLiveRuns).catch(() => [] as RunView[]);
  const seen = new Map(views.map((view) => [view.state.run_id, view.seq]));
  views.forEach(useRunStore.getState().show);
  const waiting: RunEvent[] = early ?? [];
  early = null;
  for (const event of waiting) {
    // What the view already contains must not be added twice.
    if ((event.payload.seq ?? Infinity) > (seen.get(event.payload.run_id) ?? -1)) receive(event);
  }
}

let historyOf: string | null = null;

interface RunStoreState {
  runs: Record<string, LiveRun>;
  /** The run shown for each pipeline, by `pipelineKey`. */
  shown: Record<string, string>;
  /** The latest runs of the project, as recorded. */
  persistedHistory: RunRow[];
  /** Why it cannot be read. */
  historyError: string | null;

  startRun: (
    pipeline: Pipeline,
    inputs: Record<string, string>,
    cliPath: string,
    projectPath: string,
    how?: How,
  ) => Promise<void>;
  cancelRun: (runId: string) => Promise<void>;
  respondToApproval: (request: ApprovalRequest, approved: boolean, comment?: string) => Promise<void>;
  /** The backend uses `onScreen` only if it is the pipeline that ran. */
  resumeRun: (
    originalRunId: string,
    onScreen: Pipeline | null,
    cliPath: string,
    projectPath: string,
  ) => Promise<void>;
  /** Show a run with all that happened in it. */
  show: (view: RunView) => void;
  handleRunUpdate: (state: RunState) => void;
  handleRunDelta: (...deltas: RunStateDelta[]) => void;
  handleAgentUpdate: (...updates: AgentUpdate[]) => void;
  handleNodeLog: (event: NodeLogEvent) => void;
  handleNodeLogBatch: (event: NodeLogBatchEvent) => void;
  handleApprovalRequest: (req: ApprovalRequest) => void;
  /** Show the history of this project only. */
  setProject: (path: string | null) => void;
  loadHistory: () => Promise<void>;
}

/** Add a run, which becomes the one of its pipeline. What is over and no longer shown is forgotten. */
function withRun(s: RunStoreState, run: LiveRun): Pick<RunStoreState, "runs" | "shown"> {
  const runs = { ...s.runs };
  const shown = { ...s.shown };
  const { run_id } = run.state;
  const key = keyOf(run.state);
  const current = runs[shown[key]];
  // One that waits behind another of the same pipeline does not hide it.
  if (!(run.state.status === "queued" && inProgress(current))) shown[key] = run_id;
  runs[run_id] = run;
  const kept = new Set(Object.values(shown));
  const over = Object.values(runs).filter((r) => !inProgress(r)).map((r) => r.state.run_id);
  const extra = over.filter((id) => !kept.has(id));
  const old = over.filter((id) => kept.has(id) && id !== run_id).slice(0, -(MAX_FINISHED - 1));
  for (const id of [...extra, ...old]) {
    delete runs[id];
    for (const k in shown) if (shown[k] === id) delete shown[k];
  }
  return { runs, shown };
}

const change = (s: RunStoreState, runId: string, changes: Partial<LiveRun>) =>
  s.runs[runId] ? { runs: { ...s.runs, [runId]: { ...s.runs[runId], ...changes } } } : {};

export const useRunStore = create<RunStoreState>((set, get) => ({
  runs: {},
  shown: {},
  persistedHistory: [],
  historyError: null,

  startRun: async (pipeline, inputs, cliPath, projectPath, how) => {
    await api.startRun(pipeline, inputs, cliPath, projectPath, how);
  },

  cancelRun: (runId) => api.cancelRun(runId),

  respondToApproval: async (request, approved, comment) => {
    const { run_id, request_id } = request;
    const others = () => get().runs[run_id]?.questions.filter((r) => r !== request) ?? [];
    try {
      await api.respondToApproval(run_id, request_id, approved, comment);
    } catch (e) {
      set((s) => change(s, run_id, { questions: others() }));
      throw e;
    }
    set((s) => change(s, run_id, { questions: others(), answered: approved ? "approved" : "rejected" }));
    clearTimeout(answerTimers[run_id]);
    answerTimers[run_id] = setTimeout(() => {
      delete answerTimers[run_id];
      set((s) => change(s, run_id, { answered: null }));
    }, 3000);
  },

  resumeRun: async (originalRunId, onScreen, cliPath, projectPath) => {
    await api.resumeRun(originalRunId, onScreen, cliPath, projectPath);
  },

  show: ({ state, logs, agents, questions }) => {
    set((s) => withRun(s, { state, logs, agents, questions, answered: null, loopCostSnapshot: {} }));
  },

  handleRunUpdate: (state) => {
    flushProgress();
    const finished = isFinished(state.status);
    if (finished) flushLogBuffer();
    set((s) => {
      const known = s.runs[state.run_id] ?? { logs: {}, agents: {}, questions: [], answered: null, loopCostSnapshot: {} };
      return withRun(s, { ...known, state, ...(finished ? { questions: [] } : {}) });
    });
    if (historyDebounce) clearTimeout(historyDebounce);
    historyDebounce = setTimeout(() => {
      historyDebounce = null;
      void get().loadHistory();
    }, 500);
  },

  handleRunDelta: (...deltas) => {
    set((s) => {
      const runs = { ...s.runs };
      const changed = new Set<string>();
      for (const delta of deltas) {
        const run = runs[delta.run_id];
        if (!run) continue;
        const { node_result: result } = delta;
        // Changed in place rather than copied for each delta: what depends on it either
        // reads one result, which is a new object, or the run, which is one too
        if (result) run.state.node_results[result.node_id] = result;
        const state = {
          ...run.state,
          status: delta.status ?? run.state.status,
          current_node: delta.current_node !== undefined ? delta.current_node : run.state.current_node,
          total_cost_usd: delta.total_cost_usd ?? run.state.total_cost_usd,
        };
        const isOver = (r: ApprovalRequest) => r.node_id === result?.node_id && result.status !== "Running";
        const questions = run.questions.some(isOver) ? run.questions.filter((r) => !isOver(r)) : run.questions;
        runs[delta.run_id] = { ...run, state, questions };
        changed.add(delta.run_id);
      }
      return changed.size ? { runs } : {};
    });
  },

  handleAgentUpdate: (...updates) => {
    set((s) => {
      const runs = { ...s.runs };
      for (const { run_id, node_id, work } of updates) {
        if (runs[run_id]) runs[run_id] = { ...runs[run_id], agents: { ...runs[run_id].agents, [node_id]: work } };
      }
      return { runs };
    });
  },

  handleNodeLog: ({ run_id, node_id, line }) => get().handleNodeLogBatch({ run_id, node_id, lines: [line] }),

  handleNodeLogBatch: ({ run_id, node_id, lines }) => {
    if (lines.length === 0) return;
    ((logBuffer[run_id] ??= {})[node_id] ??= []).push(...lines);
    logFlushTimer ??= setTimeout(flushLogBuffer, LOG_FLUSH_INTERVAL);
  },

  handleApprovalRequest: (req) => {
    flushProgress();
    // A step that starts over asks again
    const others = (s: RunStoreState) => s.runs[req.run_id]?.questions.filter((r) => r.request_id !== req.request_id) ?? [];
    set((s) => change(s, req.run_id, { questions: [...others(s), req] }));
  },

  setProject: (path) => {
    if (path === historyOf) return;
    historyOf = path;
    set({ persistedHistory: [] });
    void get().loadHistory();
  },

  loadHistory: async () => {
    const project = historyOf;
    if (!project) return;
    try {
      const history = await api.listRunHistory(project, 50);
      if (project === historyOf) set({ persistedHistory: history, historyError: null });
    } catch (e) {
      if (project === historyOf) set({ historyError: String(e) });
    }
  },
}));
