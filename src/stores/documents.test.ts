// Nothing the user wrote is lost: saving, switching, undoing, and changes made outside the app.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Pipeline } from "../types/pipeline";

vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });

let disk: Record<string, Pipeline> = {};
let beforeWrite: (() => void) | null = null;
const file = (project: string, name: string) => `${project}/.claude/pipelines/${name}.pipeline.json`;

vi.mock("../lib/tauri", () => ({
  listPipelines: async (project: string) =>
    Object.keys(disk).filter((p) => p.startsWith(`${project}/`)).map((path) => ({ path, name: disk[path].name })),
  readPipeline: async (path: string) => {
    if (!disk[path]) throw "Failed to read pipeline";
    return structuredClone(disk[path]);
  },
  // Same contract as Rust's save_pipeline.
  savePipeline: async (project: string, pipeline: Pipeline, from: string | null) => {
    beforeWrite?.();
    const path = from && disk[from]?.name === pipeline.name ? from : file(project, pipeline.name);
    if (from && from !== path) delete disk[from];
    disk[path] = structuredClone({ ...pipeline, id: (from && pipeline.id) || `id-${path}` });
    return { path, pipeline: structuredClone(disk[path]) };
  },
  deletePipeline: async (_project: string, path: string) => { delete disk[path]; },
  scanProject: async (path: string) => ({ path, name: path }),
  addRecentProject: async () => {},
  getRecentProjects: async () => ({ projects: [] }),
}));

const { usePipelineStore, setDraft } = await import("./pipelineStore");
const { useProjectStore } = await import("./projectStore");
const { useRunStore } = await import("./runStore");
const { useUIStore } = await import("./uiStore");
const store = () => usePipelineStore.getState();
const step = (path: string, i = 0) => disk[path].nodes[i].instructions;

/** What the user answers to the next questions, in order. */
let answers: string[] = [];
let questions: string[] = [];

function onDisk(project: string, name: string): string {
  const path = file(project, name);
  disk[path] = {
    id: `id-${path}`, name, description: "", version: "1.0.0", variables: {}, edges: [],
    nodes: [{ id: "n1", name: "n", type: "shell", instructions: "old", inputs: [], outputs: [], position: { x: 0, y: 0 } }],
  } as unknown as Pipeline;
  return path;
}
const edit = (text: string) => store().updateNode("n1", { instructions: text });

beforeEach(() => {
  disk = {};
  beforeWrite = null;
  answers = [];
  questions = [];
  store().reset();
  useProjectStore.setState({ currentProject: null });
  useRunStore.setState({ running: false });
  useUIStore.setState({
    toasts: [],
    ask: async (d) => {
      questions.push(d.title);
      if (!answers.length) throw new Error(`Unexpected question: ${d.title}`);
      return answers.shift()!;
    },
  });
});

describe("saving", () => {
  it.each(["deploy", "Déploiement", "🚀 日本語"])("keeps edits of %s", async (name) => {
    const path = onDisk("/A", name);
    await store().openPipeline(path);
    edit("NEW");
    expect(await store().savePipeline()).toBe(true);
    expect(step(path)).toBe("NEW");
    expect(store().dirty).toBe(false);
  });

  it("keeps edits made together with a rename", async () => {
    await store().openPipeline(onDisk("/A", "old name"));
    edit("NEW");
    store().updatePipelineMeta({ name: "new name" });
    await store().savePipeline();
    expect(Object.keys(disk)).toEqual([file("/A", "new name")]);
    expect(step(store().currentPipelinePath!)).toBe("NEW");
  });

  it("saves once and in order when asked twice during a rename", async () => {
    await store().openPipeline(onDisk("/A", "a"));
    store().updatePipelineMeta({ name: "b" });
    await Promise.all([store().savePipeline(), store().savePipeline()]);
    expect(Object.keys(disk)).toEqual([file("/A", "b")]);
  });

  it("stays unsaved if edited while saving", async () => {
    const path = onDisk("/A", "a");
    await store().openPipeline(path);
    edit("first");
    beforeWrite = () => edit("second");
    await store().savePipeline();
    expect(step(path)).toBe("first");
    expect(store().currentPipeline?.nodes[0].instructions).toBe("second");
    expect(store().dirty).toBe(true);
  });

  it("keeps the identity after undo", async () => {
    await store().openPipeline(onDisk("/A", "a"));
    const id = store().currentPipeline?.id;
    edit("NEW");
    store().undo();
    expect(store().currentPipeline?.id).toBe(id);
  });
});

describe("text typed in a panel and not applied", () => {
  const type = (text: string) => setDraft(() => edit(text));
  const shown = () => store().currentPipeline?.nodes[0].instructions;

  it("is saved, once", async () => {
    const path = onDisk("/A", "a");
    await store().openPipeline(path);
    type("typed");
    expect(store().dirty).toBe(true);
    await store().savePipeline();
    expect(step(path)).toBe("typed");
    store().undo();
    expect(shown()).toBe("old");
    expect(store().canUndo()).toBe(false);
  });

  it.each([
    ["selecting", () => store().selectNode(null)],
    ["moving", () => store().updateNodePosition("n1", { x: 9, y: 9 })],
    ["adding", () => store().addNode("shell", { x: 0, y: 0 })],
  ])("survives %s", async (_label, action) => {
    await store().openPipeline(onDisk("/A", "a"));
    type("typed");
    action();
    expect(shown()).toBe("typed");
  });

  it("counts as an unsaved change, and is dropped with it", async () => {
    await store().openPipeline(onDisk("/A", "first"));
    type("typed");
    answers = ["discard"];
    await store().openPipeline(onDisk("/A", "second"));
    store().selectNode(null);
    expect(shown()).toBe("old");
    expect(questions).toEqual(["Unsaved changes"]);
  });

  it("is protected from a change on disk", async () => {
    const path = onDisk("/A", "a");
    await store().openPipeline(path);
    type("typed");
    disk[path].nodes[0].instructions = "pulled";
    answers = ["keep"];
    await store().syncWithDisk();
    expect(shown()).toBe("typed");
  });
});

describe("one document at a time", () => {
  it("undo never brings back another pipeline", async () => {
    await store().openPipeline(onDisk("/A", "first"));
    edit("NEW");
    await store().savePipeline();
    await store().openPipeline(onDisk("/A", "second"));
    expect(store().canUndo()).toBe(false);
    store().undo();
    expect(store().currentPipeline?.name).toBe("second");
  });

  it.each([
    ["cancel", "first", "old"],
    ["discard", "second", "old"],
    ["save", "second", "NEW"],
  ])("asks about unsaved changes: %s", async (answer, open, saved) => {
    const first = onDisk("/A", "first");
    await store().openPipeline(first);
    edit("NEW");
    answers = [answer];
    await store().openPipeline(onDisk("/A", "second"));
    expect(store().currentPipeline?.name).toBe(open);
    expect(step(first)).toBe(saved);
  });

  it("does not ask when only the layout moved", async () => {
    await store().openPipeline(onDisk("/A", "first"));
    store().updateAllNodePositions({ n1: { x: 50, y: 50 } });
    expect(await store().leavePipeline()).toBe(true);
  });

  it("keeps a new pipeline even if the user stays on the current one", async () => {
    await store().openPipeline(onDisk("/A", "first"));
    edit("NEW");
    answers = ["cancel"];
    await store().createPipeline("/A", { name: "generated" });
    expect(store().currentPipeline?.name).toBe("first");
    expect(disk[file("/A", "generated")]).toBeDefined();
  });
});

describe("switching project", () => {
  const open = (p: string) => useProjectStore.getState().openProject(p);

  it("closes the pipeline and never writes into the other project", async () => {
    await open("/A");
    await store().openPipeline(onDisk("/A", "deploy"));
    expect(await open("/B")).toBe(true);
    expect(store().currentPipeline).toBeNull();
    await store().savePipeline();
    expect(Object.keys(disk)).toEqual([file("/A", "deploy")]);
  });

  it("stays when the user cancels, saves in the right project otherwise", async () => {
    await open("/A");
    const path = onDisk("/A", "deploy");
    await store().openPipeline(path);
    edit("NEW");
    answers = ["cancel", "save"];
    expect(await open("/B")).toBe(false);
    expect(useProjectStore.getState().currentProject?.path).toBe("/A");
    expect(await open("/B")).toBe(true);
    expect(step(path)).toBe("NEW");
  });

  it("is refused during a run", async () => {
    await open("/A");
    useRunStore.setState({ running: true });
    expect(await open("/B")).toBe(false);
    await useProjectStore.getState().closeProject();
    expect(useProjectStore.getState().currentProject?.path).toBe("/A");
  });
});

describe("changes made by another program", () => {
  it("reloads silently when there is nothing to lose", async () => {
    const path = onDisk("/A", "a");
    await store().openPipeline(path);
    disk[path].nodes[0].instructions = "pulled";
    await store().syncWithDisk();
    expect(store().currentPipeline?.nodes[0].instructions).toBe("pulled");
  });

  it.each([
    ["later", "mine", "pulled"],
    ["reload", "pulled", "pulled"],
    ["keep", "mine", "mine"],
  ])("asks before a save replaces them: %s", async (answer, screen, saved) => {
    const path = onDisk("/A", "a");
    await store().openPipeline(path);
    edit("mine");
    disk[path].nodes[0].instructions = "pulled";
    answers = [answer];
    await store().savePipeline();
    expect(questions).toEqual(["Changed by another program"]);
    expect(store().currentPipeline?.nodes[0].instructions).toBe(screen);
    expect(step(path)).toBe(saved);
  });

  it("does not take our own save for an outside change", async () => {
    await store().openPipeline(onDisk("/A", "a"));
    edit("mine");
    await Promise.all([store().savePipeline(), store().syncWithDisk()]);
    expect(questions).toEqual([]);
  });

  it("offers to write the file again when it disappears", async () => {
    const path = onDisk("/A", "a");
    await store().openPipeline(path);
    delete disk[path];
    await store().syncWithDisk();
    expect(store().dirty).toBe(true);
    await store().savePipeline();
    expect(step(path)).toBe("old");
  });
});

describe("groups", () => {
  const withGroup = (children: string[]) => {
    const path = onDisk("/A", "group");
    disk[path].nodes.push({ ...disk[path].nodes[0], id: "g", type: "parallel", children });
    return path;
  };
  const children = () => store().currentPipeline?.nodes.find((n) => n.id === "g")?.children;

  it("deleting a step removes it from its group, and undo restores it", async () => {
    await store().openPipeline(withGroup(["n1"]));
    store().removeNode("n1");
    expect(children()).toEqual([]);
    store().undo();
    expect(children()).toEqual(["n1"]);
  });

  it("cleans and reports references left by older versions", async () => {
    await store().openPipeline(withGroup(["n1", "ghost"]));
    expect(children()).toEqual(["n1"]);
    expect(useUIStore.getState().toasts).toHaveLength(1);
    await store().syncWithDisk();
    expect(children()).toEqual(["n1"]);
  });
});

describe("links without a condition in older files", () => {
  function oldFile(format?: number): string {
    const path = onDisk("/A", "old");
    disk[path] = {
      ...disk[path], format,
      edges: [{ id: "e1", from: "n1", to: "n1" }, { id: "e2", from: "n1", to: "n1", condition: "failure" }],
    };
    return path;
  }
  const conditions = () => store().currentPipeline?.edges.map((e) => e.condition);
  const open = async (path: string) => {
    await store().openPipeline(path);
    await vi.waitFor(() => expect(answers).toEqual([]));
    await Promise.resolve();
  };

  it("keeps the old behaviour if the user wants it", async () => {
    answers = ["always"];
    const path = oldFile();
    await open(path);
    expect(conditions()).toEqual(["always", "failure"]);
    expect(store().dirty).toBe(true);
    await store().savePipeline();
    expect(disk[path].edges[0].condition).toBe("always");
  });

  it("asks once: the answer is kept in the file", async () => {
    answers = ["success"];
    const path = oldFile();
    await open(path);
    expect(conditions()).toEqual([undefined, "failure"]);
    await store().savePipeline();
    store().closePipeline();
    await store().openPipeline(path); // would throw on an unexpected question
    expect(questions).toHaveLength(1);
  });

  it("does not ask about recent files", async () => {
    await store().openPipeline(oldFile(1));
    expect(questions).toEqual([]);
  });
});
