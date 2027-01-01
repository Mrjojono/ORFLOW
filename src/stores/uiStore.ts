import { create } from "zustand";
import type { DiffEntry } from "../lib/pipelineDiff";
import type { Part } from "../types/run";
import type { Task } from "../types/task";

/** The modules of the app. The studio is where pipelines are drawn. */
export type Page = "studio" | "monitor" | "projects" | "history" | "integrations" | "settings";

/** On the right of the canvas. */
export type PanelView = "library" | "editor" | "nodeConfig" | "edgeConfig" | "pipelineSettings";
/** Below the canvas, so that it can be read next to the settings of a step. */
export type DockView = "liveLog" | "errorLog";

export type HistoryView = "runs" | "usage";
export type ProjectView = "overview" | "tasks" | "feedback" | "context" | "access";

/** An earlier run whose results are used, and what it was given. */
export interface Earlier {
  run: string;
  started_at: string;
  inputs: Record<string, string>;
}

export interface Toast {
  id: string;
  message: string;
  level: "error" | "warning" | "info";
  onClick?: () => void;
}

export interface Dialog {
  title: string;
  message: string;
  /** Text to show as it is below the message. */
  preview?: string;
  /** Differences to show below the message. */
  changes?: DiffEntry[];
  buttons: { value: string; label: string; style?: "primary" | "danger" }[];
}

interface UIState {
  dialog: (Dialog & { resolve: (value: string | null) => void }) | null;
  /** Ask the user to choose. Resolves to the button's value, or null if dismissed. */
  ask: (dialog: Dialog) => Promise<string | null>;
  answer: (value: string | null) => void;

  /** Window shown before a run: what is missing, or the inputs and the cost. */
  runDialog: "setup" | "inputs" | null;
  /** What to run, if it is not the whole pipeline. */
  runPart: Part | null;
  /** The run it follows, if the user chose one. */
  runAfter: Earlier | null;
  /** The task it works on. */
  runTask: Task | null;
  askToRun: (dialog: "setup" | "inputs" | null, part?: Part | null, after?: Earlier | null, task?: Task | null) => void;

  page: Page;
  goTo: (page: Page) => void;
  sidebarOpen: boolean;
  toggleSidebar: () => void;
  commandsOpen: boolean;
  setCommandsOpen: (open: boolean) => void;

  /** The step followed in the monitor. */
  watched: { run: string; step: string } | null;
  watch: (watched: { run: string; step: string } | null) => void;

  /** The run read in the history. */
  examined: string | null;
  examine: (run: string | null) => void;
  historyView: HistoryView;
  setHistoryView: (view: HistoryView) => void;
  /** Part of the page of the project. */
  projectView: ProjectView;
  showProject: (view: ProjectView) => void;
  /** The task read next to the others. */
  openedTask: number | null;
  openTask: (task: number | null) => void;
  /** What was spent: where warnings about a budget lead. */
  showUsage: () => void;

  panelView: PanelView | null;
  panelOpen: boolean;
  dockView: DockView;
  dockOpen: boolean;
  zoomLevel: number;
  fitViewTrigger: number;
  toasts: Toast[];
  focusNodeId: string | null;

  openPanel: (view: PanelView) => void;
  closePanel: () => void;
  togglePanel: (view: PanelView) => void;
  openDock: (view: DockView) => void;
  closeDock: () => void;
  toggleDock: (view: DockView) => void;
  setZoomLevel: (level: number) => void;
  triggerFitView: () => void;
  addToast: (message: string, level?: "error" | "warning" | "info", onClick?: () => void) => void;
  removeToast: (id: string) => void;
  focusNode: (nodeId: string) => void;
  clearFocusNode: () => void;
}

const SIDEBAR = "af-sidebar";
let toastCounter = 0;

export const useUIStore = create<UIState>((set, get) => ({
  dialog: null,

  ask: (dialog) => {
    get().answer(null); // a newer question replaces the one on screen
    return new Promise((resolve) => set({ dialog: { ...dialog, resolve } }));
  },

  answer: (value) => {
    const { dialog } = get();
    set({ dialog: null });
    dialog?.resolve(value);
  },

  runDialog: null,
  runPart: null,
  runAfter: null,
  runTask: null,
  askToRun: (runDialog, runPart = null, runAfter = null, runTask = null) => set({ runDialog, runPart, runAfter, runTask }),

  page: "studio",
  goTo: (page) => set({ page }),
  sidebarOpen: localStorage.getItem(SIDEBAR) !== "closed",
  toggleSidebar: () => {
    const sidebarOpen = !get().sidebarOpen;
    localStorage.setItem(SIDEBAR, sidebarOpen ? "open" : "closed");
    set({ sidebarOpen });
  },
  commandsOpen: false,
  setCommandsOpen: (commandsOpen) => set({ commandsOpen }),

  watched: null,
  watch: (watched) => set({ watched }),

  examined: null,
  examine: (examined) => set({ examined }),
  historyView: "runs",
  setHistoryView: (historyView) => set({ historyView }),
  projectView: "overview",
  showProject: (projectView) => set({ page: "projects", projectView }),
  openedTask: null,
  openTask: (openedTask) => set(openedTask === null ? { openedTask } : { page: "projects", projectView: "tasks", openedTask }),
  showUsage: () => set({ page: "history", historyView: "usage" }),

  panelView: null,
  panelOpen: false,
  dockView: "liveLog",
  dockOpen: false,
  zoomLevel: 1,
  fitViewTrigger: 0,
  toasts: [],
  focusNodeId: null,

  openPanel: (view: PanelView) => {
    set({ page: "studio", panelView: view, panelOpen: true });
  },

  closePanel: () => {
    set({ panelOpen: false });
  },

  togglePanel: (view: PanelView) => {
    const { panelView, panelOpen } = get();
    if (panelOpen && panelView === view) {
      set({ panelOpen: false });
    } else {
      set({ panelView: view, panelOpen: true });
    }
  },

  openDock: (view) => set({ page: "studio", dockView: view, dockOpen: true }),
  closeDock: () => set({ dockOpen: false }),
  toggleDock: (view) => {
    const { dockView, dockOpen } = get();
    set({ dockView: view, dockOpen: !(dockOpen && dockView === view) });
  },

  setZoomLevel: (level: number) => {
    set({ zoomLevel: level });
  },

  triggerFitView: () => {
    set((s) => ({ fitViewTrigger: s.fitViewTrigger + 1 }));
  },

  addToast: (message: string, level: "error" | "warning" | "info" = "error", onClick?: () => void) => {
    const id = `toast-${++toastCounter}`;
    set((s) => ({ toasts: [...s.toasts, { id, message, level, onClick }] }));
  },

  removeToast: (id: string) => {
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
  },

  focusNode: (nodeId: string) => {
    set({ page: "studio", focusNodeId: nodeId });
  },

  clearFocusNode: () => {
    set({ focusNodeId: null });
  },
}));
