// Nothing the user wrote is lost: saving, switching, undoing, and changes made outside the app.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Pipeline } from "../types/pipeline";
import { saveCachedLayout } from "../lib/layoutCache";

vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });

let disk: Record<string, Pipeline> = {};
let trust: Record<string, boolean> = {};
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
  openProject: async (path: string) => ({ path, name: path, has_claude_dir: true, agent_count: 0, trusted: trust[path] ?? null }),
  trustProject: async (path: string, trusted: boolean) => { trust[path] = trusted; },
  // The real questions are tested in formats.rs. One for each old format here.
  upgradePipeline: async (pipeline: Pipeline, answer: string | null = null) => {
    let format = pipeline.format ?? 0;
    let { nodes } = pipeline;
    const question = (title: string) => ({ pipeline: { ...pipeline, format, nodes }, question: { title, message: "", buttons: [] }, problem: null });
    if (format === 0) {
      if (nodes[0]?.instructions !== "$cmd") return { pipeline: { ...pipeline, format: 2 }, question: null, problem: null };
      if (!answer) return question("first");
      if (answer === "later") return { pipeline, question: null, problem: null };
      nodes = nodes.map((n) => ({ ...n, instructions: `${n.instructions} ${answer}` }));
      answer = null;
      format = 1;
    }
    if (format === 1) {
      if (!answer) return question("second");
      if (answer === "later") return { pipeline, question: null, problem: null };
      nodes = nodes.map((n) => ({ ...n, instructions: `${n.instructions} ${answer}` }));
      format = 2;
    }
    return { pipeline: { ...pipeline, format, nodes }, question: null, problem: format > 2 ? "made with a newer version" : null };
  },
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
  trust = { "/A": true, "/B": true };
  beforeWrite = null;
  answers = [];
  questions = [];
  store().reset();
  useProjectStore.setState({ currentProject: null });
  useRunStore.setState({ runs: {}, shown: {} });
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
    ["moving", () => store().moveNodes({ n1: { x: 9, y: 9 } })],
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

  it("opens with the arrangement kept on this machine", async () => {
    const path = onDisk("/A", "first");
    saveCachedLayout(path, { n1: { x: 7, y: 8 } });
    await store().openPipeline(path);
    expect(store().currentPipeline!.nodes[0].position).toEqual({ x: 7, y: 8 });
    expect(store().dirty).toBe(false);
  });

  it("does not ask when only the layout moved", async () => {
    await store().openPipeline(onDisk("/A", "first"));
    store().moveNodes({ n1: { x: 50, y: 50 } });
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

  it("leaves its runs going on, and finds them again", async () => {
    const { studioRun } = await import("../hooks/useStudioRun");
    const [a, b] = [onDisk("/A", "same"), onDisk("/B", "same")];
    await open("/A");
    await store().openPipeline(a);
    useRunStore.getState().handleRunUpdate({
      run_id: "r", pipeline_name: "same", pipeline_id: `id-${a}`, project_path: "/A", status: "running",
      node_results: {}, current_node: null, total_cost_usd: 0,
    });
    expect(studioRun()?.state.run_id).toBe("r");
    expect(await open("/B")).toBe(true);
    await store().openPipeline(b);
    expect(studioRun()).toBeUndefined();
    await open("/A");
    await store().openPipeline(a);
    expect(studioRun()?.state.status).toBe("running");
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

describe("files from another version", () => {
  const withFormat = (format?: number, text = "$cmd") => {
    const path = onDisk("/A", "old");
    disk[path] = { ...disk[path], format, nodes: [{ ...disk[path].nodes[0], instructions: text }] };
    return path;
  };
  const open = async (path: string) => {
    await store().openPipeline(path);
    await new Promise((r) => setTimeout(r));
  };
  const shown = () => [store().currentPipeline?.nodes[0].instructions, store().currentPipeline?.format, store().dirty];

  it("are updated with each answer, and saved when the user decides", async () => {
    answers = ["one", "two"];
    const path = withFormat();
    await open(path);
    expect(shown()).toEqual(["$cmd one two", 2, true]);
    expect(step(path)).toBe("$cmd");
    await store().savePipeline();
    store().closePipeline();
    await open(path); // would throw on an unexpected question
    expect(questions).toHaveLength(2);
  });

  it("keep the first answer if the second is for later", async () => {
    answers = ["one", "later"];
    await open(withFormat());
    expect(shown()).toEqual(["$cmd one", 1, true]);
  });

  it("stay as they are otherwise, and the question comes back even after a save", async () => {
    answers = ["later", "later"];
    const path = withFormat(1);
    await open(path);
    expect(shown()).toEqual(["$cmd", 1, false]);
    store().updateNode("n1", { name: "renamed" });
    await store().savePipeline();
    store().closePipeline();
    await open(path);
    expect(questions).toHaveLength(2);
  });

  it("are not shown as modified when there was nothing to decide", async () => {
    await open(withFormat(0, "ls"));
    expect(store().dirty).toBe(false);
    expect(questions).toEqual([]);
  });

  it("are announced when they are too recent", async () => {
    await open(withFormat(3));
    expect(shown()).toEqual(["$cmd", 3, false]);
    expect(useUIStore.getState().toasts.map((t) => t.message)).toEqual(["made with a newer version"]);
  });
});

describe("trusting a project", () => {
  const project = () => useProjectStore.getState();

  it("is asked once, and remembered", async () => {
    answers = ["trust"];
    await project().openProject("/new");
    expect(project().currentProject?.trusted).toBe(true);
    await project().closeProject();
    await project().openProject("/new");
    expect(questions).toHaveLength(1);
  });

  it("is asked again before a run if the project is read only", async () => {
    answers = ["read", "read", "trust"];
    await project().openProject("/new");
    expect(project().currentProject?.trusted).toBe(false);
    expect(await project().ensureTrusted()).toBe(false);
    expect(await project().ensureTrusted()).toBe(true);
    expect(trust["/new"]).toBe(true);
  });

  it("decides whether a run can be prepared, whatever starts it", async () => {
    const { useSettingsStore } = await import("./settingsStore");
    const { requestRun } = await import("../lib/requestRun");
    const dialog = () => useUIStore.getState().runDialog;
    useSettingsStore.setState((s) => ({ settings: { ...s.settings, claude_cli_path: "/claude" } }));
    useUIStore.setState({ runDialog: null });
    answers = ["read", "read", "trust"];
    await project().openProject("/new");
    await store().openPipeline(onDisk("/new", "a"));
    await requestRun();
    expect(dialog()).toBeNull();
    await requestRun();
    expect([dialog(), useRunStore.getState().runs]).toEqual(["inputs", {}]);
  });
});
