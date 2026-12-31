import { create } from "zustand";
import type { DiffEntry } from "../lib/pipelineDiff";

export type PanelView = "library" | "editor" | "settings" | "nodeConfig" | "edgeConfig" | "pipelineSettings" | "liveLog" | "runHistory" | "costDashboard" | "errorLog" | null;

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
  askToRun: (dialog: "setup" | "inputs" | null) => void;

  panelView: PanelView;
  panelOpen: boolean;
  zoomLevel: number;
  fitViewTrigger: number;
  toasts: Toast[];
  focusNodeId: string | null;
  compactCanvas: boolean;

  openPanel: (view: PanelView) => void;
  closePanel: () => void;
  togglePanel: (view: PanelView) => void;
  setZoomLevel: (level: number) => void;
  triggerFitView: () => void;
  addToast: (message: string, level?: "error" | "warning" | "info", onClick?: () => void) => void;
  removeToast: (id: string) => void;
  focusNode: (nodeId: string) => void;
  clearFocusNode: () => void;
  toggleCompactCanvas: () => void;
}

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
  askToRun: (runDialog) => set({ runDialog }),

  panelView: null,
  panelOpen: false,
  zoomLevel: 1,
  fitViewTrigger: 0,
  toasts: [],
  focusNodeId: null,
  compactCanvas: false,

  openPanel: (view: PanelView) => {
    set({ panelView: view, panelOpen: true });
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
    set({ focusNodeId: nodeId });
  },

  clearFocusNode: () => {
    set({ focusNodeId: null });
  },

  toggleCompactCanvas: () => {
    set((s) => ({ compactCanvas: !s.compactCanvas }));
  },
}));
