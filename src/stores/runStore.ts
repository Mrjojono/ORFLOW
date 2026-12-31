import { create } from "zustand";
import type {
  RunState,
  RunStateDelta,
  NodeResult,
  NodeLogEvent,
  NodeLogBatchEvent,
  ApprovalRequest,
  RunRow,
} from "../types/run";
import { isFinished } from "../types/run";
import * as api from "../lib/tauri";
import { clearDurationCache } from "../lib/format";
import type { Pipeline } from "../types/pipeline";

let approvalTimer: ReturnType<typeof setTimeout> | null = null;
let historyDebounce: ReturnType<typeof setTimeout> | null = null;

/* ── Log throttle buffer ── */
const LOG_FLUSH_INTERVAL = 100; // ms
const MAX_LOG_LINES = 2000;
let logBuffer: Record<string, string[]> = {};
let logFlushTimer: ReturnType<typeof setTimeout> | null = null;

function flushLogBuffer() {
  if (logFlushTimer) {
    clearTimeout(logFlushTimer);
    logFlushTimer = null;
  }
  const buf = logBuffer;
  // Check if buffer has any entries
  let hasEntries = false;
  for (const _k in buf) { hasEntries = true; break; }
  if (!hasEntries) return;
  logBuffer = {};

  useRunStore.setState((s) => {
    const newLogs = { ...s.logs };
    for (const [nodeId, lines] of Object.entries(buf)) {
      const existing = newLogs[nodeId] || [];
      const merged = existing.concat(lines);
      newLogs[nodeId] = merged.length > MAX_LOG_LINES
        ? merged.slice(-MAX_LOG_LINES)
        : merged;
    }

    // Check for loop start cost snapshot in buffered lines
    let loopUpdate: { loopCostSnapshot: Record<string, number> } | undefined;
    for (const [nodeId, lines] of Object.entries(buf)) {
      if (nodeId in s.loopCostSnapshot) continue;
      for (const line of lines) {
        const iterMatch = line.match(/^--- Loop iteration 1\/(\d+):/);
        if (iterMatch) {
          if (!loopUpdate) {
            loopUpdate = { loopCostSnapshot: { ...s.loopCostSnapshot } };
          }
          loopUpdate.loopCostSnapshot[nodeId] = s.runState?.total_cost_usd ?? 0;
          break;
        }
      }
    }

    return { logs: newLogs, ...(loopUpdate || {}) };
  });
}

function scheduleLogFlush() {
  if (!logFlushTimer) {
    logFlushTimer = setTimeout(flushLogBuffer, LOG_FLUSH_INTERVAL);
  }
}

/* ── Progress of the steps: drawn once per image, however much arrives ── */
let deltas: RunStateDelta[] = [];
let logs: NodeLogBatchEvent[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;

export function receiveDelta(delta: RunStateDelta) {
  deltas.push(delta);
  timer ??= setTimeout(flushProgress, 16);
}

export function receiveLogs(batch: NodeLogBatchEvent) {
  logs.push(batch);
  timer ??= setTimeout(flushProgress, 16);
}

/** Before anything that must come after it. React draws what changes in one go only once. */
function flushProgress() {
  if (timer) clearTimeout(timer);
  timer = null;
  const [states, lines] = [deltas, logs];
  [deltas, logs] = [[], []];
  const store = useRunStore.getState();
  if (states.length) store.handleRunDelta(...states);
  lines.forEach(store.handleNodeLogBatch);
}

/** Strip heavy output strings from a RunState before storing in history. */
function stripForHistory(state: RunState): RunState {
  const stripped: Record<string, NodeResult> = {};
  for (const [id, r] of Object.entries(state.node_results)) {
    stripped[id] = { ...r, output: "" };
  }
  return { ...state, node_results: stripped };
}

let historyOf: string | null = null;

interface RunStoreState {
  runState: RunState | null;
  running: boolean;
  logs: Record<string, string[]>;
  /** Questions waiting for an answer, oldest first. */
  approvalRequests: ApprovalRequest[];
  approvalResponse: "approved" | "rejected" | null;
  runHistory: RunState[];
  /** The latest runs of the project, as recorded. */
  persistedHistory: RunRow[];
  /** Why it cannot be read. */
  historyError: string | null;
  focusedNodeId: string | null;
  loopCostSnapshot: Record<string, number>;

  startRun: (
    pipeline: Pipeline,
    inputs: Record<string, string>,
    cliPath: string,
    projectPath: string,
  ) => Promise<void>;
  cancelRun: () => Promise<void>;
  respondToApproval: (request: ApprovalRequest, approved: boolean) => Promise<void>;
  /** The backend uses `onScreen` only if it is the pipeline that ran. */
  resumeRun: (
    originalRunId: string,
    onScreen: Pipeline | null,
    cliPath: string,
    projectPath: string,
  ) => Promise<void>;
  handleRunUpdate: (state: RunState) => void;
  handleRunDelta: (...deltas: RunStateDelta[]) => void;
  handleNodeLog: (event: NodeLogEvent) => void;
  handleNodeLogBatch: (event: NodeLogBatchEvent) => void;
  handleApprovalRequest: (req: ApprovalRequest) => void;
  clearRun: () => void;
  getNodeLogs: (nodeId: string) => string[];
  /** Show the history of this project only. */
  setProject: (path: string | null) => void;
  loadHistory: () => Promise<void>;
}

export const useRunStore = create<RunStoreState>((set, get) => ({
  runState: null,
  running: false,
  logs: {},
  approvalRequests: [],
  approvalResponse: null,
  runHistory: [],
  persistedHistory: [],
  historyError: null,

  focusedNodeId: null,
  loopCostSnapshot: {},

  startRun: async (pipeline, inputs, cliPath, projectPath) => {
    logBuffer = {};
    if (logFlushTimer) { clearTimeout(logFlushTimer); logFlushTimer = null; }
    set({ running: true, logs: {}, approvalRequests: [], approvalResponse: null, focusedNodeId: null, loopCostSnapshot: {} });
    try {
      await api.startRun(pipeline, inputs, cliPath, projectPath);
    } catch (e) {
      set({ running: false });
      throw e;
    }
  },

  cancelRun: async () => {
    await api.cancelRun();
  },

  respondToApproval: async (request, approved) => {
    const others = () => get().approvalRequests.filter((r) => r !== request);
    try {
      await api.respondToApproval(request.run_id, request.request_id, approved);
    } catch (e) {
      set({ approvalRequests: others() });
      throw e;
    }
    set({ approvalRequests: others(), approvalResponse: approved ? "approved" : "rejected" });
    // Auto-clear after 3 seconds (cancel any previous timer)
    if (approvalTimer) clearTimeout(approvalTimer);
    approvalTimer = setTimeout(() => {
      approvalTimer = null;
      set((s) => s.approvalResponse ? { approvalResponse: null } : {});
    }, 3000);
  },

  resumeRun: async (originalRunId, onScreen, cliPath, projectPath) => {
    logBuffer = {};
    if (logFlushTimer) { clearTimeout(logFlushTimer); logFlushTimer = null; }
    set({ running: true, logs: {}, approvalRequests: [], approvalResponse: null, focusedNodeId: null, loopCostSnapshot: {} });
    try {
      await api.resumeRun(
        originalRunId,
        onScreen,
        cliPath,
        projectPath,
      );
    } catch (e) {
      set({ running: false });
      throw e;
    }
  },

  handleRunUpdate: (state: RunState) => {
    flushProgress();
    const finished = isFinished(state.status);
    if (finished) flushLogBuffer();
    set((s) => ({
      runState: state,
      running: !finished,
      ...(finished ? { approvalRequests: [] } : {}),
      runHistory: finished
        ? [stripForHistory(state), ...s.runHistory].slice(0, 10)
        : s.runHistory,
    }));
    // Refresh persisted history when a run finishes (debounced)
    if (finished) {
      if (historyDebounce) clearTimeout(historyDebounce);
      historyDebounce = setTimeout(() => { historyDebounce = null; get().loadHistory(); }, 500);
    }
  },

  handleRunDelta: (...deltas) => {
    set((s) => {
      let { runState, approvalRequests } = s;
      for (const delta of deltas) {
        if (!runState || runState.run_id !== delta.run_id) continue;
        const { node_result: result } = delta;
        // Changed in place rather than copied for each delta: what depends on it either
        // reads one result, which is a new object, or the run, which is one too
        if (result) runState.node_results[result.node_id] = result;
        runState = {
          ...runState,
          status: delta.status ?? runState.status,
          current_node: delta.current_node !== undefined ? delta.current_node : runState.current_node,
          total_cost_usd: delta.total_cost_usd ?? runState.total_cost_usd,
        };
        if (result && result.status !== "Running" && approvalRequests.some((r) => r.node_id === result.node_id)) {
          approvalRequests = approvalRequests.filter((r) => r.node_id !== result.node_id);
        }
      }
      return runState === s.runState ? {} : { runState, approvalRequests };
    });
  },

  handleNodeLog: (event: NodeLogEvent) => {
    const buf = logBuffer[event.node_id];
    if (buf) {
      buf.push(event.line);
    } else {
      logBuffer[event.node_id] = [event.line];
    }
    scheduleLogFlush();
  },

  handleNodeLogBatch: (event: NodeLogBatchEvent) => {
    if (event.lines.length === 0) return;
    const buf = logBuffer[event.node_id];
    if (buf) {
      buf.push(...event.lines);
    } else {
      logBuffer[event.node_id] = event.lines.slice();
    }
    scheduleLogFlush();
  },

  handleApprovalRequest: (req: ApprovalRequest) => {
    flushProgress();
    set((s) => ({ approvalRequests: [...s.approvalRequests, req] }));
  },

  clearRun: () => {
    clearDurationCache();
    set({ runState: null, logs: {}, approvalRequests: [] });
  },

  getNodeLogs: (nodeId: string) => {
    return get().logs[nodeId] || [];
  },

  setProject: (path) => {
    if (path === historyOf) return;
    historyOf = path;
    get().clearRun();
    set({ runHistory: [], persistedHistory: [] });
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
