import { create } from "zustand";
import * as api from "../lib/tauri";
import type { Provider, Runtime } from "../types/provider";

interface ProviderState {
  /** The Claude API first. */
  providers: Provider[];
  runtimes: Runtime[];
  /** Why they cannot be read. */
  problem: string | null;
  load: () => Promise<void>;
}

/** What this computer can use, whatever the project. */
export const useProviderStore = create<ProviderState>((set) => ({
  providers: [],
  runtimes: [],
  problem: null,
  load: async () => {
    try {
      const [providers, runtimes] = await Promise.all([api.listProviders(), api.listRuntimes()]);
      set({ providers, runtimes, problem: null });
    } catch (e) {
      set({ problem: String(e) });
    }
  },
}));
