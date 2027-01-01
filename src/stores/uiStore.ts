import { create } from "zustand";
import type { DiffEntry } from "../lib/pipelineDiff";
import type { Part } from "../types/run";

/** The modules of the app. The studio is where pipelines are drawn. */
export type Page = "studio" | "monitor" | "projects" | "history" | "integrations" | "settings";

/** On the right of the canvas. */
export type PanelView = "library" | "editor" | "nodeConfig" | "edgeConfig" | "pipelineSettings";
/** Below the canvas, so that it can be read next to the settings of a step. */
export type DockView = "liveLog" | "errorLog";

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
  askToRun: (dialog: "setup" | "inputs" | null, part?: Part | null) => void;

  page: Page;
  goTo: (page: Page) => void;
  sidebarOpen: boolean;
  toggleSidebar: () => void;
  commandsOpen: boolean;
  setCommandsOpen: (open: boolean) => void;

  /** The step followed in the monitor. */
  watched: { run: string; step: string } | null;
  watch: (watched: { run: string; step: string } | null) => void;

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
  askToRun: (runDialog, runPart = null) => set({ runDialog, runPart }),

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
