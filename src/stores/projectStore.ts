import { create } from "zustand";
import type { Brief, BriefView, ProjectInfo, RecentProject } from "../types/project";
import * as api from "../lib/tauri";
import { useAgentStore } from "./agentStore";
import { usePipelineStore } from "./pipelineStore";
import { useTaskStore } from "./taskStore";
import { useUIStore } from "./uiStore";

/** Can we leave the current project? Not without settling unsaved changes. Its runs go on. */
const canLeave = () => usePipelineStore.getState().leavePipeline();

/** Nothing of a project may stay on screen once another one is open. */
function forget() {
  usePipelineStore.getState().reset();
  useAgentStore.getState().reset();
  void useTaskStore.getState().open(null);
  useUIStore.setState({ examined: null, openedTask: null });
}

/** One at a time: each starts from what the one before it wrote. */
let saving: Promise<unknown> = Promise.resolve();

/** Resolves to null if the user gave no answer: they will be asked again. */
async function askTrust(name: string, path: string): Promise<boolean | null> {
  const answer = await useUIStore.getState().ask({
    title: `Do you trust "${name}"?`,
    message:
      `The pipelines of ${path} can run commands on your computer, with your rights. ` +
      "If you do not know who wrote them, open the project for reading only: you can see everything, nothing runs.",
    buttons: [
      { value: "read", label: "Read only" },
      { value: "trust", label: "Trust this project", style: "primary" },
    ],
  });
  return answer ? answer === "trust" : null;
}

interface ProjectState {
  currentProject: ProjectInfo | null;
  recentProjects: RecentProject[];
  /** What AI steps are told about it. `null`: not read yet, or not readable. */
  about: BriefView | null;
  loading: boolean;

  /** Resolves to false if the user chose to stay. */
  openProject: (path: string) => Promise<boolean>;
  /** Is the project allowed to run things? Asks the user if it is not. */
  ensureTrusted: () => Promise<boolean>;
  setTrusted: (trusted: boolean) => Promise<void>;
  /** Read it again: another program may have changed it. */
  loadBrief: () => Promise<void>;
  /** `path`: the project can have changed while the user was typing. */
  saveBrief: (path: string, changes: Partial<Brief>) => Promise<void>;
  loadRecentProjects: () => Promise<void>;
  removeRecent: (path: string) => Promise<void>;
  detectFromCwd: () => Promise<void>;
  closeProject: () => Promise<void>;
}

export const useProjectStore = create<ProjectState>((set, get) => ({
  currentProject: null,
  recentProjects: [],
  about: null,
  loading: true,

  openProject: async (path: string) => {
    const switching = get().currentProject?.path !== path;
    if (switching && !(await canLeave())) return false;
    set({ loading: true });
    try {
      const info = await api.openProject(path);
      if (info.trusted === null) {
        info.trusted = await askTrust(info.name, path);
        if (info.trusted !== null) await api.trustProject(path, info.trusted);
      }
      if (info.trusted && !info.has_claude_dir) {
        await api.initProject(path);
        info.has_claude_dir = true;
      }
      await api.addRecentProject(path);
      if (switching) forget();
      set({ currentProject: info, loading: false, ...(switching && { about: null }) });
      // Its own page says what is wrong with it
      get().loadBrief().catch(() => {});
      // Refresh recent list
      get().loadRecentProjects();
      return true;
    } catch (e) {
      set({ loading: false });
      throw e;
    }
  },

  setTrusted: async (trusted) => {
    const { currentProject } = get();
    if (!currentProject) return;
    await api.trustProject(currentProject.path, trusted);
    set((s) => (s.currentProject?.path === currentProject.path ? { currentProject: { ...s.currentProject, trusted } } : {}));
  },

  ensureTrusted: async () => {
    const { currentProject } = get();
    if (!currentProject || currentProject.trusted) return !!currentProject;
    if (!(await askTrust(currentProject.name, currentProject.path))) return false;
    await get().setTrusted(true);
    return get().currentProject?.trusted === true;
  },

  loadBrief: async () => {
    const path = get().currentProject?.path;
    if (!path) return;
    const about = await api.getBrief(path);
    if (get().currentProject?.path === path) set({ about });
  },

  saveBrief: (path, changes) => {
    const save = async () => {
      // From the disk, and not from the screen: only what the user changed is replaced
      const { brief } = await api.getBrief(path);
      const about = await api.setBrief(path, { ...brief, ...changes });
      if (get().currentProject?.path === path) set({ about });
    };
    const done = saving.then(save);
    saving = done.catch(() => {});
    return done;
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
    forget();
    set({ currentProject: null, about: null });
  },
}));
