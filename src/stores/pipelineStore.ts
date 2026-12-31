import { create } from "zustand";
import type {
  Pipeline,
  PipelineInfo,
  PipelineNode,
  PipelineEdge,
  NodeType,
} from "../types/pipeline";
import * as api from "../lib/tauri";
import { getCachedLayout, moveCachedLayout, saveCachedLayout } from "../lib/layoutCache";
import { computePipelineDiff, samePipeline } from "../lib/pipelineDiff";
import { useUIStore } from "./uiStore";

let nodeIdCounter = 0;
const MAX_HISTORY = 30;

/** Shallow-clone a pipeline (71x–2302x faster than structuredClone). */
function clonePipeline(p: Pipeline): Pipeline {
  return {
    ...p,
    variables: { ...p.variables },
    nodes: p.nodes.map((n) => ({
      ...n,
      inputs: n.inputs.slice(),
      outputs: n.outputs.slice(),
      children: n.children ? n.children.slice() : undefined,
      retry: n.retry ? { ...n.retry } : undefined,
      position: { ...n.position },
    })),
    edges: p.edges.map((e) => ({ ...e })),
  };
}

/** Shallow-clone a single node. */
function cloneNode(n: PipelineNode): PipelineNode {
  return {
    ...n,
    inputs: n.inputs.slice(),
    outputs: n.outputs.slice(),
    children: n.children ? n.children.slice() : undefined,
    retry: n.retry ? { ...n.retry } : undefined,
    position: { ...n.position },
  };
}

function nextNodeId(): string {
  return `node-${Date.now()}-${nodeIdCounter++}`;
}

function nextEdgeId(): string {
  return `edge-${Date.now()}-${nodeIdCounter++}`;
}

/** Everything that belongs to the open document, including its own undo history. */
function openDocument(pipeline: Pipeline | null, path: string | null) {
  return {
    currentPipeline: pipeline,
    currentPipelinePath: path,
    savedPipeline: pipeline ? clonePipeline(pipeline) : null,
    dirty: false,
    selectedNodeId: null,
    selectedEdgeId: null,
    undoStack: [],
    redoStack: [],
  };
}

/** The project a pipeline file belongs to. */
function projectOf(path: string): string {
  return path.slice(0, path.lastIndexOf(".claude") - 1);
}

/** Drop references to steps that no longer exist. */
function withoutMissingChildren(p: Pipeline): Pipeline {
  const ids = new Set(p.nodes.map((n) => n.id));
  if (p.nodes.every((n) => (n.children ?? []).every((id) => ids.has(id)))) return p;
  return {
    ...p,
    nodes: p.nodes.map((n) =>
      n.children ? { ...n, children: n.children.filter((id) => ids.has(id)) } : n,
    ),
  };
}

/**
 * Older files: a link without a condition also ran after a failure. It now needs a
 * success, so let the user decide what those links should do. Dismissing changes nothing.
 */
async function settleOldLinks<T extends Partial<Pipeline>>(p: T): Promise<T> {
  const count = p.format ? 0 : (p.edges ?? []).filter((e) => !e.condition).length;
  if (count === 0) return p;
  const answer = await useUIStore.getState().ask({
    title: "Links without a condition",
    message:
      `"${p.name}" was made with an older version. ${count === 1 ? "One link has" : `${count} links have`} no condition: ` +
      "the next step used to run even after a failure. It now runs only after a success.",
    buttons: [
      { value: "success", label: "Only after a success", style: "primary" },
      { value: "always", label: "Run even after a failure" },
    ],
  });
  if (!answer) return p;
  const edges = p.edges?.map((e) => (e.condition || answer === "success" ? e : { ...e, condition: "always" }));
  return { ...p, format: 1, edges };
}

/**
 * Older files: variables and results were pasted in the text of commands. They are now
 * given separately, so a variable that holds a command needs `eval` to run.
 */
async function settleOldScripts<T extends Partial<Pipeline>>(p: T): Promise<T> {
  if ((p.format ?? 0) >= 2 || !p.nodes?.length) return p;
  // Links first: while that question is open, the file is still an old one.
  if (!p.format && p.edges?.some((e) => !e.condition)) return p;
  const old = { description: "", version: "1.0.0", variables: {}, edges: [], ...p } as unknown as Pipeline;
  const done = await api.modernizePipeline(old).catch(() => null);
  if (!done || (!done.converted.length && !done.to_check.length)) return p;
  const list = (names: string[]) => names.map((n) => `"${n}"`).join(", ");
  const parts = [
    `"${p.name}" was made with an older version, which pasted variables and results into the text of commands. ` +
      "They are now given separately, so that their content cannot run by accident.",
  ];
  if (done.converted.length) parts.push(`These steps run one as a command, and need "eval" to keep doing it: ${list(done.converted)}.`);
  if (done.to_check.length) parts.push(`Check these steps yourself, their variables hold quotes or symbols: ${list(done.to_check)}.`);
  const answer = await useUIStore.getState().ask({
    title: "Commands made from variables",
    message: parts.join(" "),
    buttons: done.converted.length
      ? [{ value: "later", label: "Not now" }, { value: "convert", label: "Update these steps", style: "primary" }]
      : [{ value: "convert", label: "I will check them", style: "primary" }],
  });
  return answer === "convert" ? { ...p, format: 2, nodes: done.pipeline.nodes } : p;
}

const settleOldFormat = async <T extends Partial<Pipeline>>(p: T) => settleOldScripts(await settleOldLinks(p));

/** Ask about the open document, once it is on screen. */
async function settleOpenDocument() {
  const { currentPipeline: opened, currentPipelinePath: path } = usePipelineStore.getState();
  if (!opened) return;
  const { format, edges, nodes } = await settleOldFormat(opened);
  if (format === opened.format) return;
  usePipelineStore.setState((s) => {
    if (s.currentPipelinePath !== path || !s.currentPipeline) return {};
    return { currentPipeline: { ...s.currentPipeline, format, edges, nodes }, dirty: true };
  });
}

function hasUnsavedChanges({ currentPipeline, savedPipeline, dirty }: PipelineState): boolean {
  if (!currentPipeline || !dirty) return false;
  return !savedPipeline || !samePipeline(currentPipeline, savedPipeline);
}

/** Saves and disk checks run one at a time, so that none sees another half done. */
let queue: Promise<unknown> = Promise.resolve();
function inOrder<T>(task: () => Promise<T>): Promise<T> {
  const result = queue.then(task, task);
  queue = result.catch(() => {});
  return result;
}

/** Edits typed in a side panel and not applied yet (see useDraft). */
let draft: (() => void) | null = null;

export function setDraft(apply: (() => void) | null) {
  draft = apply;
  const { currentPipeline, dirty } = usePipelineStore.getState();
  if (apply && currentPipeline && !dirty) usePipelineStore.setState({ dirty: true });
}

/** Apply them, so that what follows works on what the user sees. */
export function flushDraft() {
  const apply = draft;
  draft = null;
  apply?.();
}

/** Only the latest request may decide what is shown. */
let latestOpen = 0;
let latestList = 0;

interface PipelineState {
  pipelines: PipelineInfo[];
  currentPipeline: Pipeline | null;
  currentPipelinePath: string | null;
  savedPipeline: Pipeline | null;
  dirty: boolean;
  loading: boolean;
  selectedNodeId: string | null;
  selectedEdgeId: string | null;
  undoStack: Pipeline[];
  redoStack: Pipeline[];
  clipboardNode: PipelineNode | null;

  loadPipelines: (projectPath: string) => Promise<void>;
  /** Resolves to false if the user chose to stay on the current pipeline. */
  openPipeline: (path: string) => Promise<boolean>;
  /** Resolves to false if nothing was saved because the user kept another version. */
  savePipeline: () => Promise<boolean>;
  /** Save a new pipeline (blank, template, import…) then open it. */
  createPipeline: (projectPath: string, pipeline: Partial<Pipeline> & { name: string }) => Promise<boolean>;
  deletePipeline: (projectPath: string, path: string) => Promise<void>;
  /** Settle unsaved changes before closing. False means: stay here. */
  leavePipeline: () => Promise<boolean>;
  closePipeline: () => void;
  /** Forget everything about the project. */
  reset: () => void;
  /** React to the open file being changed by another program. */
  syncWithDisk: () => Promise<void>;

  // Canvas operations
  addNode: (type: NodeType, position: { x: number; y: number }) => void;
  updateNode: (id: string, updates: Partial<PipelineNode>) => void;
  removeNode: (id: string) => void;
  addEdge: (from: string, to: string, condition?: string) => void;
  updateEdge: (id: string, updates: Partial<PipelineEdge>) => void;
  removeEdge: (id: string) => void;
  updateNodePosition: (id: string, position: { x: number; y: number }) => void;
  /** `dirty: false` for the automatic layout of a pipeline the user has just opened. */
  updateAllNodePositions: (positions: Record<string, { x: number; y: number }>, dirty?: boolean) => void;
  selectNode: (id: string | null) => void;
  selectEdge: (id: string | null) => void;
  updatePipelineMeta: (updates: Partial<Pipeline>) => void;
  copyNode: () => void;
  pasteNode: () => void;
  pushUndoSnapshot: () => void;
  undo: () => void;
  redo: () => void;
  canUndo: () => boolean;
  canRedo: () => boolean;
}

/**
 * Compare the open document with its file. Returns false when the user has not
 * agreed to replace what another program wrote.
 */
async function reconcile(): Promise<boolean> {
  const { setState: set, getState: get } = usePipelineStore;
  const path = get().currentPipelinePath;
  if (!path) return true;

  let disk: Pipeline;
  try {
    disk = withoutMissingChildren(await api.readPipeline(path));
  } catch {
    if (get().currentPipelinePath === path && get().savedPipeline) {
      set({ savedPipeline: null, dirty: true });
      useUIStore.getState().addToast("This pipeline's file is missing or damaged. Save to write it again.", "warning");
    }
    return true;
  }

  const { currentPipelinePath, savedPipeline } = get();
  if (currentPipelinePath !== path) return false;
  if (savedPipeline && samePipeline(disk, savedPipeline)) return true;
  flushDraft();
  const now = get();
  if (!now.currentPipeline) return false;
  if (samePipeline(disk, now.currentPipeline)) {
    set({ savedPipeline: disk });
    return true;
  }
  if (!hasUnsavedChanges(now)) {
    set(openDocument(disk, path));
    useUIStore.getState().addToast(`"${disk.name}" was changed by another program and has been reloaded.`, "info");
    return true;
  }

  const answer = await useUIStore.getState().ask({
    title: "Changed by another program",
    message: `"${now.currentPipeline.name}" was modified on disk while you were editing it. Differences between your version and the one on disk:`,
    changes: computePipelineDiff(now.currentPipeline, disk),
    buttons: [
      { value: "later", label: "Decide later" },
      { value: "reload", label: "Load the disk version", style: "danger" },
      { value: "keep", label: "Keep mine", style: "primary" },
    ],
  });
  if (get().currentPipelinePath !== path) return false;
  if (answer === "reload") set(openDocument(disk, path));
  if (answer === "keep") set({ savedPipeline: disk, dirty: true });
  return answer === "reload" || answer === "keep";
}

export const usePipelineStore = create<PipelineState>((set, get) => ({
  pipelines: [],
  currentPipeline: null,
  currentPipelinePath: null,
  savedPipeline: null,
  dirty: false,
  loading: false,
  selectedNodeId: null,
  selectedEdgeId: null,
  undoStack: [],
  redoStack: [],
  clipboardNode: null,

  loadPipelines: async (projectPath: string) => {
    const request = ++latestList;
    const pipelines = await api.listPipelines(projectPath).catch(() => []);
    if (request === latestList) set({ pipelines });
  },

  openPipeline: async (path: string) => {
    if (path === get().currentPipelinePath) return true;
    if (!(await get().leavePipeline())) return false;
    const request = ++latestOpen;
    set({ loading: true });
    try {
      const pipeline = await api.readPipeline(path);
      if (request !== latestOpen) return false;
      const cleaned = withoutMissingChildren(pipeline);
      set(openDocument(cleaned, path));
      if (cleaned !== pipeline) {
        useUIStore.getState().addToast("References to deleted steps were removed from this pipeline.", "warning");
      }
      void settleOpenDocument();
      return true;
    } finally {
      if (request === latestOpen) set({ loading: false });
    }
  },

  savePipeline: () =>
    inOrder(async () => {
      flushDraft();
      if (!(await reconcile())) return false;
      const { currentPipeline: sent, currentPipelinePath: path } = get();
      if (!sent || !path) return true;
      const project = projectOf(path);
      const saved = await api.savePipeline(project, sent, path);
      moveCachedLayout(path, saved.path);
      set((s) => {
        // Another document was opened meanwhile: this one is safely on disk, leave it there.
        if (s.currentPipelinePath !== path || !s.currentPipeline) return {};
        return {
          currentPipeline: { ...s.currentPipeline, id: saved.pipeline.id, format: saved.pipeline.format },
          currentPipelinePath: saved.path,
          savedPipeline: saved.pipeline,
          dirty: s.currentPipeline !== sent, // edited while saving
        };
      });
      void get().loadPipelines(project);
      return true;
    }),

  createPipeline: async (projectPath, pipeline) => {
    pipeline = await settleOldFormat(pipeline);
    // Saved before leaving the current one: whatever the user answers, nothing is lost.
    const saved = await api.savePipeline(
      projectPath,
      withoutMissingChildren({
        description: "",
        version: "1.0.0",
        variables: {},
        nodes: [],
        edges: [],
        ...pipeline,
      }),
      null,
    );
    void get().loadPipelines(projectPath);
    return get().openPipeline(saved.path);
  },

  deletePipeline: (projectPath: string, path: string) =>
    inOrder(async () => {
      await api.deletePipeline(projectPath, path);
      if (get().currentPipelinePath === path) get().closePipeline();
      void get().loadPipelines(projectPath);
    }),

  leavePipeline: async () => {
    flushDraft();
    const name = get().currentPipeline?.name;
    if (!hasUnsavedChanges(get())) return true;
    const answer = await useUIStore.getState().ask({
      title: "Unsaved changes",
      message: `Save the changes made to "${name}"?`,
      buttons: [
        { value: "cancel", label: "Cancel" },
        { value: "discard", label: "Don't save", style: "danger" },
        { value: "save", label: "Save", style: "primary" },
      ],
    });
    if (answer === "discard") return true;
    if (answer !== "save") return false;
    try {
      return await get().savePipeline();
    } catch (e) {
      useUIStore.getState().addToast(`Save failed: ${e}`);
      return false;
    }
  },

  closePipeline: () => {
    draft = null;
    latestOpen++;
    set({ ...openDocument(null, null), loading: false });
  },

  reset: () => {
    latestList++;
    get().closePipeline();
    set({ pipelines: [] });
  },

  syncWithDisk: async () => {
    await inOrder(reconcile);
  },

  addNode: (type: NodeType, position: { x: number; y: number }) => {
    flushDraft();
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    const typeLabels: Record<NodeType, string> = {
      "ai-task": "AI Task",
      shell: "Shell Command",
      git: "Git Operation",
      parallel: "Parallel Group",
      loop: "Loop",
      "approval-gate": "Approval Gate",
      "sub-pipeline": "Sub-pipeline",
      comment: "Comment",
    };

    const node: PipelineNode = {
      id: nextNodeId(),
      name: typeLabels[type],
      type,
      instructions: "",
      inputs: [],
      outputs: [],
      requires_tools: [],
      position,
    };

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: {
        ...currentPipeline,
        nodes: [...currentPipeline.nodes, node],
      },
      dirty: true,
      selectedNodeId: node.id,
    });
  },

  updateNode: (id: string, updates: Partial<PipelineNode>) => {
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: {
        ...currentPipeline,
        nodes: currentPipeline.nodes.map((n) =>
          n.id === id ? { ...n, ...updates } : n,
        ),
      },
      dirty: true,
    });
  },

  removeNode: (id: string) => {
    flushDraft();
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: {
        ...currentPipeline,
        nodes: currentPipeline.nodes
          .filter((n) => n.id !== id)
          .map((n) =>
            n.children?.includes(id) ? { ...n, children: n.children.filter((c) => c !== id) } : n,
          ),
        edges: currentPipeline.edges.filter(
          (e) => e.from !== id && e.to !== id,
        ),
      },
      dirty: true,
      selectedNodeId: null,
    });
  },

  addEdge: (from: string, to: string, condition?: string) => {
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    // Prevent duplicate edges
    const exists = currentPipeline.edges.some(
      (e) => e.from === from && e.to === to,
    );
    if (exists) return;

    const edge: PipelineEdge = {
      id: nextEdgeId(),
      from,
      to,
      ...(condition ? { condition } : {}),
    };

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: {
        ...currentPipeline,
        edges: [...currentPipeline.edges, edge],
      },
      dirty: true,
    });
  },

  updateEdge: (id: string, updates: Partial<PipelineEdge>) => {
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: {
        ...currentPipeline,
        edges: currentPipeline.edges.map((e) =>
          e.id === id ? { ...e, ...updates } : e,
        ),
      },
      dirty: true,
    });
  },

  removeEdge: (id: string) => {
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: {
        ...currentPipeline,
        edges: currentPipeline.edges.filter((e) => e.id !== id),
      },
      dirty: true,
    });
  },

  updateNodePosition: (id: string, position: { x: number; y: number }) => {
    flushDraft();
    const { currentPipeline } = get();
    if (!currentPipeline) return;
    // Position changes don't push to undo — they are a layout/view concern
    // persisted via the layout cache, not structural pipeline changes.
    set({
      currentPipeline: {
        ...currentPipeline,
        nodes: currentPipeline.nodes.map((n) =>
          n.id === id ? { ...n, position } : n,
        ),
      },
      dirty: true,
    });
  },

  updateAllNodePositions: (positions: Record<string, { x: number; y: number }>, dirty = true) => {
    flushDraft();
    const { currentPipeline } = get();
    if (!currentPipeline) return;
    // Position changes don't push to undo — auto-layout and drag are view concerns.
    set({
      currentPipeline: {
        ...currentPipeline,
        nodes: currentPipeline.nodes.map((n) =>
          positions[n.id] ? { ...n, position: positions[n.id] } : n,
        ),
      },
      dirty: get().dirty || dirty,
    });
  },

  selectNode: (id: string | null) => {
    flushDraft();
    set({ selectedNodeId: id, selectedEdgeId: null });
  },

  selectEdge: (id: string | null) => {
    flushDraft();
    set({ selectedEdgeId: id, selectedNodeId: null });
  },

  updatePipelineMeta: (updates: Partial<Pipeline>) => {
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      currentPipeline: { ...currentPipeline, ...updates },
      dirty: true,
    });
  },

  copyNode: () => {
    flushDraft();
    const { currentPipeline, selectedNodeId } = get();
    if (!currentPipeline || !selectedNodeId) return;
    const node = currentPipeline.nodes.find((n) => n.id === selectedNodeId);
    if (node) {
      set({ clipboardNode: cloneNode(node) });
    }
  },

  pasteNode: () => {
    flushDraft();
    const { currentPipeline, clipboardNode, undoStack } = get();
    if (!currentPipeline || !clipboardNode) return;

    const newNode: PipelineNode = {
      ...cloneNode(clipboardNode),
      id: nextNodeId(),
      name: `${clipboardNode.name} (copy)`,
      position: {
        x: clipboardNode.position.x + 40,
        y: clipboardNode.position.y + 40,
      },
    };

    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
      // The copied group may come from another pipeline, without its children.
      currentPipeline: withoutMissingChildren({
        ...currentPipeline,
        nodes: [...currentPipeline.nodes, newNode],
      }),
      dirty: true,
      selectedNodeId: newNode.id,
    });
  },

  pushUndoSnapshot: () => {
    flushDraft();
    const { currentPipeline, undoStack } = get();
    if (!currentPipeline) return;
    set({
      undoStack: [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
      redoStack: [],
    });
  },

  undo: () => {
    flushDraft();
    const { currentPipeline, currentPipelinePath, undoStack, redoStack } = get();
    if (undoStack.length === 0 || !currentPipeline) return;
    const prev = undoStack[undoStack.length - 1];
    // Merge restored positions into cache: keep current positions for nodes
    // that exist in both (preserves user drags), add positions only for
    // nodes reintroduced by the undo (e.g. undeleted nodes).
    if (currentPipelinePath) {
      const cached = getCachedLayout(currentPipelinePath) ?? {};
      const merged = { ...cached };
      for (const n of prev.nodes) {
        if (!merged[n.id]) merged[n.id] = n.position;
      }
      // Also update the prev snapshot positions so Canvas picks them up correctly
      for (const n of prev.nodes) {
        if (cached[n.id]) n.position = cached[n.id];
      }
      saveCachedLayout(currentPipelinePath, merged);
    }
    set({
      currentPipeline: { ...prev, id: currentPipeline.id },
      undoStack: undoStack.slice(0, -1),
      redoStack: [...redoStack, clonePipeline(currentPipeline)],
      dirty: true,
    });
  },

  redo: () => {
    flushDraft();
    const { currentPipeline, currentPipelinePath, undoStack, redoStack } = get();
    if (redoStack.length === 0 || !currentPipeline) return;
    const next = redoStack[redoStack.length - 1];
    // Merge restored positions into cache (same logic as undo)
    if (currentPipelinePath) {
      const cached = getCachedLayout(currentPipelinePath) ?? {};
      const merged = { ...cached };
      for (const n of next.nodes) {
        if (!merged[n.id]) merged[n.id] = n.position;
      }
      for (const n of next.nodes) {
        if (cached[n.id]) n.position = cached[n.id];
      }
      saveCachedLayout(currentPipelinePath, merged);
    }
    set({
      currentPipeline: { ...next, id: currentPipeline.id },
      redoStack: redoStack.slice(0, -1),
      undoStack: [...undoStack, clonePipeline(currentPipeline)],
      dirty: true,
    });
  },

  canUndo: () => get().undoStack.length > 0,
  canRedo: () => get().redoStack.length > 0,
}));
