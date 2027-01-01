import { create } from "zustand";
import { describeBudget, newAlerts, type Told } from "../lib/budgets";
import { listBudgets } from "../lib/tauri";
import type { Budget } from "../types/run";
import { useSettingsStore } from "./settingsStore";
import { useUIStore } from "./uiStore";

const TOLD = "af-budgets-told";

interface BudgetState {
  /** All projects together first, then those that have a limit. */
  budgets: Budget[];
  /** Read them again, and tell the user about those that are nearly used up. */
  load: () => Promise<void>;
}

function read(): Told | null {
  try {
    return JSON.parse(localStorage.getItem(TOLD) ?? "null");
  } catch {
    return null;
  }
}

export const useBudgetStore = create<BudgetState>((set) => ({
  budgets: [],
  load: async () => {
    const budgets = await listBudgets().catch(() => null);
    if (!budgets) return;
    set({ budgets });
    const { alerts, told } = newAlerts(budgets, read());
    localStorage.setItem(TOLD, JSON.stringify(told));
    for (const budget of alerts) {
      const message = describeBudget(budget);
      const { addToast, showUsage } = useUIStore.getState();
      addToast(message, "warning", showUsage);
      if (!document.hasFocus() && useSettingsStore.getState().settings.notifications_enabled) {
        import("../lib/notifications").then((n) => n.notify("Budget", message)).catch(() => {});
      }
    }
  },
}));

let waiting: ReturnType<typeof setTimeout> | null = null;

/** Something was paid for. Several steps often end together. */
export function spent() {
  waiting ??= setTimeout(() => {
    waiting = null;
    void useBudgetStore.getState().load();
  }, 1000);
}
