import { exitsOf, initialSettings, nodeType } from "../lib/nodeTypes";
import { create } from "zustand";
import type {
  Pipeline,
  PipelineInfo,
  PipelineNode,
  PipelineEdge,
} from "../types/pipeline";
import * as api from "../lib/tauri";
import { heightOf } from "../lib/autoLayout";
import { getCachedLayout, moveCachedLayout, saveCachedLayout, type PositionMap } from "../lib/layoutCache";
import { computePipelineDiff, samePipeline } from "../lib/pipelineDiff";
import { logError } from "../lib/errorReporter";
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
      config: n.config ? { ...n.config } : undefined,
      position: { ...n.position },
    })),
    edges: p.edges.map((e) => ({ ...e })),
  };
}

/** The user's own arrangement of the steps, kept on this machine, wins over the file's. */
function withCachedLayout(p: Pipeline, path: string): Pipeline {
  const cached = getCachedLayout(path);
  return cached ? { ...p, nodes: p.nodes.map((n) => ({ ...n, position: cached[n.id] ?? n.position })) } : p;
}

function rememberLayout({ currentPipeline, currentPipelinePath }: PipelineState) {
  if (!currentPipeline || !currentPipelinePath) return;
  saveCachedLayout(currentPipelinePath, Object.fromEntries(currentPipeline.nodes.map((n) => [n.id, n.position])));
}

/** Shallow-clone a single node. */
function cloneNode(n: PipelineNode): PipelineNode {
  return {
    ...n,
    inputs: n.inputs.slice(),
    outputs: n.outputs.slice(),
    children: n.children ? n.children.slice() : undefined,
    retry: n.retry ? { ...n.retry } : undefined,
    config: n.config ? { ...n.config } : undefined,
    position: { ...n.position },
  };
}

function nextNodeId(): string {
  return `node-${Date.now()}-${nodeIdCounter++}`;
}

function nextEdgeId(): string {
  return `edge-${Date.now()}-${nodeIdCounter++}`;
}

let documents = 0;

/** Everything that belongs to the open document, including its own undo history. */
function openDocument(pipeline: Pipeline | null, path: string | null) {
  lastEdit = null;
  return {
    opened: ++documents,
    currentPipeline: pipeline && path ? withCachedLayout(pipeline, path) : pipeline,
    currentPipelinePath: path,
    savedPipeline: pipeline ? clonePipeline(pipeline) : null,
    dirty: false,
    ...selection([]),
    undoStack: [],
    redoStack: [],
  };
}

/** What is selected. The panels show one item, so nothing when there are several. */
function selection(nodeIds: string[], edgeId: string | null = null) {
  return {
    selectedNodeIds: nodeIds,
    selectedNodeId: nodeIds.length === 1 ? nodeIds[0] : null,
    selectedEdgeId: nodeIds.length ? null : edgeId,
  };
}

/** Edits of the same thing made in a row are undone together. */
const SAME_EDIT = 1000;
let lastEdit: { key: string; at: number } | null = null;

/** The history once the current state is remembered. `key`: what is being edited. */
function remember({ currentPipeline, undoStack }: PipelineState, key?: string) {
  const now = Date.now();
  const goesOn = !!key && lastEdit?.key === key && now - lastEdit.at < SAME_EDIT && undoStack.length > 0;
  lastEdit = key ? { key, at: now } : null;
  return {
    undoStack: goesOn || !currentPipeline ? undoStack : [...undoStack, clonePipeline(currentPipeline)].slice(-MAX_HISTORY),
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

/** A way out of this step was removed: its links go with it. The same list if there are none. */
function withoutLostExits(edges: PipelineEdge[], node: PipelineNode): PipelineEdge[] {
  const exits = new Set(exitsOf(node).map((e) => e.id));
  const isLost = (e: PipelineEdge) => e.from === node.id && e.output !== undefined && !exits.has(e.output);
  return edges.some(isLost) ? edges.filter((e) => !isLost(e)) : edges;
}

/**
 * Bring the open document up to date with what files mean today, once it is on screen.
 * The user answers what only they can decide. Dismissing a question keeps it for later.
 */
async function settleOldFormat() {
  const { currentPipeline: opened, currentPipelinePath: path } = usePipelineStore.getState();
  if (!opened) return;
  let answered = false;
  let { pipeline, question, problem } = await api.upgradePipeline(opened);
  while (question) {
    const answer = await useUIStore.getState().ask(question);
    if (!answer) break;
    const before = pipeline.format;
    ({ pipeline, question, problem } = await api.upgradePipeline(pipeline, answer));
    answered ||= pipeline.format !== before;
  }
  if (problem) useUIStore.getState().addToast(problem, "warning");
  if (!answered) return;
  usePipelineStore.setState((s) => {
    if (s.currentPipelinePath !== path || !s.currentPipeline) return {};
    // The automatic layout may have moved the steps while the question was open
    const positions = new Map(s.currentPipeline.nodes.map((n) => [n.id, n.position]));
    const nodes = pipeline.nodes.map((n) => ({ ...n, position: positions.get(n.id) ?? n.position }));
    return { currentPipeline: { ...pipeline, nodes }, dirty: true };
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
  /** Changes each time a document is opened or loaded again. */
  opened: number;
  selectedNodeIds: string[];
  /** The selected step, if there is only one. */
  selectedNodeId: string | null;
  selectedEdgeId: string | null;
  undoStack: Pipeline[];
  redoStack: Pipeline[];
  clipboard: { nodes: PipelineNode[]; edges: PipelineEdge[] } | null;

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
  addNode: (type: string, position: { x: number; y: number }) => void;
  /** `key`: calls in a row with the same one are undone together. */
  updateNode: (id: string, updates: Partial<PipelineNode>, key?: string) => void;
  removeNode: (id: string) => void;
  /** Remove them all, with the links of the steps, in a single undo. */
  removeItems: (nodeIds: string[], edgeIds?: string[]) => void;
  addEdge: (from: string, to: string, link?: Pick<PipelineEdge, "condition" | "output">) => void;
  updateEdge: (id: string, updates: Partial<PipelineEdge>) => void;
  /** `automatic` for the first layout of a pipeline: it is not a change made by the user. */
  moveNodes: (positions: PositionMap, automatic?: boolean) => void;
  select: (nodeIds: string[], edgeId?: string | null) => void;
  selectNode: (id: string | null) => void;
  selectEdge: (id: string | null) => void;
  updatePipelineMeta: (updates: Partial<Pipeline>, key?: string) => void;
  /** Copy what is selected: steps, those that a group runs, and the links between them. */
  copyNodes: () => void;
  pasteNodes: () => void;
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
  opened: 0,
  selectedNodeIds: [],
  selectedNodeId: null,
  selectedEdgeId: null,
  undoStack: [],
  redoStack: [],
  clipboard: null,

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
      settleOldFormat().catch((e) => logError(`The format of this pipeline could not be checked: ${e}`, "Pipelines"));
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

  addNode: (type, position) => {
    flushDraft();
    const { currentPipeline } = get();
    if (!currentPipeline) return;
    const node: PipelineNode = {
      id: nextNodeId(),
      name: nodeType(type).label,
      type,
      instructions: "",
      inputs: [],
      outputs: [],
      requires_tools: [],
      position,
      ...initialSettings(type),
    };
    set({
      ...remember(get()),
      currentPipeline: { ...currentPipeline, nodes: [...currentPipeline.nodes, node] },
      dirty: true,
      ...selection([node.id]),
    });
  },

  updateNode: (id, updates, key) => {
    const { currentPipeline } = get();
    const node = currentPipeline?.nodes.find((n) => n.id === id);
    if (!currentPipeline || !node) return;
    set({
      ...remember(get(), key),
      currentPipeline: {
        ...currentPipeline,
        nodes: currentPipeline.nodes.map((n) => (n.id === id ? { ...n, ...updates } : n)),
        edges: updates.config ? withoutLostExits(currentPipeline.edges, { ...node, ...updates }) : currentPipeline.edges,
      },
      dirty: true,
    });
  },

  removeNode: (id) => get().removeItems([id]),

  removeItems: (nodeIds, edgeIds = []) => {
    flushDraft();
    const { currentPipeline } = get();
    if (!currentPipeline || !(nodeIds.length || edgeIds.length)) return;
    const [nodes, edges] = [new Set(nodeIds), new Set(edgeIds)];
    set({
      ...remember(get()),
      currentPipeline: withoutMissingChildren({
        ...currentPipeline,
        nodes: currentPipeline.nodes.filter((n) => !nodes.has(n.id)),
        edges: currentPipeline.edges.filter((e) => !edges.has(e.id) && !nodes.has(e.from) && !nodes.has(e.to)),
      }),
      dirty: true,
      ...selection([]),
    });
  },

  addEdge: (from, to, link) => {
    const { currentPipeline } = get();
    if (!currentPipeline || currentPipeline.edges.some((e) => e.from === from && e.to === to && e.output === link?.output)) return;
    const edge: PipelineEdge = { id: nextEdgeId(), from, to, ...link };
    set({
      ...remember(get()),
      currentPipeline: { ...currentPipeline, edges: [...currentPipeline.edges, edge] },
      dirty: true,
    });
  },

  updateEdge: (id, updates) => {
    const { currentPipeline } = get();
    if (!currentPipeline) return;
    set({
      ...remember(get()),
      currentPipeline: {
        ...currentPipeline,
        edges: currentPipeline.edges.map((e) => (e.id === id ? { ...e, ...updates } : e)),
      },
      dirty: true,
    });
  },

  moveNodes: (positions, automatic = false) => {
    flushDraft();
    const { currentPipeline, dirty } = get();
    if (!currentPipeline) return;
    let moved = false;
    const nodes = currentPipeline.nodes.map((n) => {
      const to = positions[n.id];
      if (!to) return n;
      const position = { x: Math.round(to.x), y: Math.round(to.y) };
      if (position.x === n.position.x && position.y === n.position.y) return n;
      moved = true;
      return { ...n, position };
    });
    if (moved) {
      set({
        ...(automatic ? {} : remember(get(), `move ${Object.keys(positions).sort().join(" ")}`)),
        currentPipeline: { ...currentPipeline, nodes },
        dirty: dirty || !automatic,
      });
    }
    rememberLayout(get());
  },

  select: (nodeIds, edgeId = null) => {
    flushDraft();
    set(selection(nodeIds, edgeId));
  },
  selectNode: (id) => get().select(id ? [id] : []),
  selectEdge: (id) => get().select([], id),

  updatePipelineMeta: (updates, key) => {
    const { currentPipeline } = get();
    if (!currentPipeline) return;
    set({ ...remember(get(), key), currentPipeline: { ...currentPipeline, ...updates }, dirty: true });
  },

  copyNodes: () => {
    flushDraft();
    const { currentPipeline, selectedNodeIds } = get();
    if (!currentPipeline || !selectedNodeIds.length) return;
    const ids = new Set(selectedNodeIds);
    // A set also goes through what is added on the way: groups inside groups
    for (const id of ids) currentPipeline.nodes.find((n) => n.id === id)?.children?.forEach((c) => ids.add(c));
    set({
      clipboard: {
        nodes: currentPipeline.nodes.filter((n) => ids.has(n.id)).map(cloneNode),
        edges: currentPipeline.edges.filter((e) => ids.has(e.from) && ids.has(e.to)).map((e) => ({ ...e })),
      },
    });
  },

  pasteNodes: () => {
    flushDraft();
    const { currentPipeline, clipboard } = get();
    if (!currentPipeline || !clipboard) return;
    const ids = new Map(clipboard.nodes.map((n) => [n.id, nextNodeId()]));
    /** The copies use each other's results, not those of the originals. */
    const refer = <T,>(value: T): T => {
      if (typeof value === "string") return value.replace(/\{output\.([^{}]+)\}/g, (all, id) => (ids.has(id) ? `{output.${ids.get(id)}}` : all)) as T;
      if (Array.isArray(value)) return value.map(refer) as T;
      if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, refer(v)])) as T;
      return value;
    };
    const shifted = clipboard.nodes.map((n) => ({ ...n, position: { x: n.position.x + 40, y: n.position.y + heightOf(n) + 24 } }));
    const nodes = shifted.map((n) => ({
      ...refer(cloneNode(n)),
      id: ids.get(n.id)!,
      name: `${n.name} (copy)`,
      children: n.children?.map((c) => ids.get(c) ?? c),
    }));
    const edges = clipboard.edges.map((e) => ({ ...e, id: nextEdgeId(), from: ids.get(e.from)!, to: ids.get(e.to)! }));
    set({
      ...remember(get()),
      currentPipeline: withoutMissingChildren({
        ...currentPipeline,
        nodes: [...currentPipeline.nodes, ...nodes],
        edges: [...currentPipeline.edges, ...edges],
      }),
      dirty: true,
      ...selection(nodes.map((n) => n.id)),
      // Pasted again, they do not cover the previous ones
      clipboard: { ...clipboard, nodes: shifted },
    });
  },

  undo: () => {
    flushDraft();
    const { currentPipeline, undoStack, redoStack } = get();
    if (undoStack.length === 0 || !currentPipeline) return;
    lastEdit = null;
    set({
      currentPipeline: { ...undoStack[undoStack.length - 1], id: currentPipeline.id },
      undoStack: undoStack.slice(0, -1),
      redoStack: [...redoStack, clonePipeline(currentPipeline)],
      dirty: true,
    });
    rememberLayout(get());
  },

  redo: () => {
    flushDraft();
    const { currentPipeline, undoStack, redoStack } = get();
    if (redoStack.length === 0 || !currentPipeline) return;
    lastEdit = null;
    set({
      currentPipeline: { ...redoStack[redoStack.length - 1], id: currentPipeline.id },
      redoStack: redoStack.slice(0, -1),
      undoStack: [...undoStack, clonePipeline(currentPipeline)],
      dirty: true,
    });
    rememberLayout(get());
  },

  canUndo: () => get().undoStack.length > 0,
  canRedo: () => get().redoStack.length > 0,
}));
