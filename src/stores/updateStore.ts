import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import * as api from "../lib/tauri";
import { logWarning } from "../lib/errorReporter";
import { mayLeave } from "../lib/leaving";

interface UpdateStore {
  /** What was found, until it is installed. */
  found: { version: string; notes: string | null } | null;
  /** Why this copy of the app cannot be updated from here. */
  off: string | null;
  /** `installed`: only a restart is missing. */
  step: "idle" | "checking" | "downloading" | "installing" | "installed";
  /** Of the download. Null: its size is not known. */
  percent: number | null;
  error: string | null;
  /** When the last answer came. */
  checkedAt: number | null;
  /** The window that tells what is new. */
  open: boolean;
  setOpen: (open: boolean) => void;

  /** `quietly`: the user did not ask, so a failure is only written in the log. */
  check: (quietly?: boolean) => Promise<void>;
  /** Download, ask about what it would stop, install, restart. */
  install: () => Promise<void>;
}

export const useUpdateStore = create<UpdateStore>((set, get) => ({
  found: null,
  off: null,
  step: "idle",
  percent: null,
  error: null,
  checkedAt: null,
  open: false,
  setOpen: (open) => set({ open }),

  check: async (quietly = false) => {
    if (get().step !== "idle") return;
    set({ step: "checking", error: quietly ? get().error : null });
    try {
      const result = await api.checkUpdate();
      set({
        found: result.state === "found" ? { version: result.version, notes: result.notes } : null,
        off: result.state === "off" ? result.why : null,
        checkedAt: Date.now(),
        error: null,
      });
    } catch (e) {
      if (quietly) logWarning(`Updates could not be checked: ${e}`, "Updates");
      else set({ error: String(e) });
    } finally {
      set({ step: "idle" });
    }
  },

  install: async () => {
    const before = get().step;
    if (before !== "idle" && before !== "installed") return;
    try {
      if (before === "idle") {
        set({ step: "downloading", percent: null, error: null });
        const unlisten = await listen<number>("update-progress", ({ payload }) => set({ percent: payload }));
        await api.downloadUpdate().finally(unlisten);
      }
      // Asked once the download is over: runs went on meanwhile
      const leave = await mayLeave("update");
      if (!leave) return set({ step: before });
      set({ step: "installing", error: null });
      const restarts = await api.installUpdate(leave.stopsRuns);
      // When it restarts, the window closes by itself
      if (!restarts) set({ step: "installed" });
    } catch (e) {
      set({ step: before, error: String(e) });
    }
  },
}));
