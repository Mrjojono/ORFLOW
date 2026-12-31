import { create } from "zustand";
import type { ProjectInfo, RecentProject } from "../types/project";
import * as api from "../lib/tauri";
import { usePipelineStore } from "./pipelineStore";
import { useRunStore } from "./runStore";
import { useUIStore } from "./uiStore";

/** Can we leave the current project? Not during a run, nor without settling unsaved changes. */
async function canLeave(): Promise<boolean> {
  if (useRunStore.getState().running) {
    useUIStore.getState().addToast("A pipeline is running. Stop it before switching project.", "warning");
    return false;
  }
  return usePipelineStore.getState().leavePipeline();
}

interface ProjectState {
  currentProject: ProjectInfo | null;
  recentProjects: RecentProject[];
  loading: boolean;

  /** Resolves to false if the user chose to stay. */
  openProject: (path: string) => Promise<boolean>;
  loadRecentProjects: () => Promise<void>;
  removeRecent: (path: string) => Promise<void>;
  initProject: (path: string) => Promise<void>;
  detectFromCwd: () => Promise<void>;
  closeProject: () => Promise<void>;
}

export const useProjectStore = create<ProjectState>((set, get) => ({
  currentProject: null,
  recentProjects: [],
  loading: true,

  openProject: async (path: string) => {
    const switching = get().currentProject?.path !== path;
    if (switching && !(await canLeave())) return false;
    set({ loading: true });
    try {
      const info = await api.scanProject(path);
      await api.addRecentProject(path);
      if (switching) usePipelineStore.getState().reset();
      set({ currentProject: info, loading: false });
      // Refresh recent list
      get().loadRecentProjects();
      return true;
    } catch (e) {
      set({ loading: false });
      throw e;
    }
  },

  loadRecentProjects: async () => {
    try {
      const data = await api.getRecentProjects();
      set({ recentProjects: data.projects });
    } catch {
      // Ignore errors on load
    }
  },

  removeRecent: async (path: string) => {
    await api.removeRecentProject(path);
    set((s) => ({
      recentProjects: s.recentProjects.filter((p) => p.path !== path),
    }));
  },

  initProject: async (path: string) => {
    await api.initProject(path);
    // Re-open to refresh info
    await get().openProject(path);
  },

  detectFromCwd: async () => {
    set({ loading: true });
    try {
      const path = await api.detectProjectFromCwd();
      if (path) {
        await get().openProject(path);
      } else {
        set({ loading: false });
      }
    } catch {
      set({ loading: false });
    }
  },

  closeProject: async () => {
    if (!(await canLeave())) return;
    usePipelineStore.getState().reset();
    set({ currentProject: null });
  },
}));
