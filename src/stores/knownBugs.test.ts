// Data-loss bugs listed in docs/audit/. Each test asserts the behaviour we WANT.
// `it.fails` passes while the bug exists and breaks once it is fixed: then use plain `it`.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Pipeline } from "../types/pipeline";

vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });

const disk: Record<string, Pipeline> = {};
const writes: { project: string; pipeline: Pipeline }[] = [];
const renames: { from: string; to: string }[] = [];

vi.mock("../lib/tauri", () => ({
  listPipelines: async () => [],
  readPipeline: async (path: string) => structuredClone(disk[path]),
  writePipeline: async (project: string, pipeline: Pipeline) => {
    writes.push({ project, pipeline: structuredClone(pipeline) });
    return `${project}/.claude/pipelines/${pipeline.name}.pipeline.json`;
  },
  // Like Rust's rename_pipeline: only the path and new name are sent, never the content.
  renamePipeline: async (project: string, from: string, to: string) => {
    renames.push({ from, to });
    return `${project}/.claude/pipelines/${to}.pipeline.json`;
  },
  scanProject: async (path: string) => ({ path, name: path }),
  addRecentProject: async () => {},
  getRecentProjects: async () => ({ projects: [] }),
}));

const { usePipelineStore } = await import("./pipelineStore");
const { useProjectStore } = await import("./projectStore");
const store = () => usePipelineStore.getState();

function onDisk(project: string, name: string): string {
  const path = `${project}/.claude/pipelines/${name}.pipeline.json`;
  disk[path] = {
    name, description: "", version: "1.0.0", variables: {}, edges: [],
    nodes: [{ id: `${name}-n1`, name: "n", type: "shell", instructions: "old", inputs: [], outputs: [], position: { x: 0, y: 0 } }],
  } as unknown as Pipeline;
  return path;
}

describe("known data-loss bugs", () => {
  beforeEach(() => {
    writes.length = 0;
    renames.length = 0;
    store().closePipeline();
  });

  it("saves edits of a plainly named pipeline", async () => {
    await store().openPipeline(onDisk("/A", "deploy"));
    store().updateNode("deploy-n1", { instructions: "NEW" });
    await store().savePipeline("/A");
    expect(writes[writes.length - 1]?.pipeline.nodes[0].instructions).toBe("NEW");
  });

  it.fails("D1: saves edits of a pipeline with an accented name", async () => {
    await store().openPipeline(onDisk("/A", "Déploiement"));
    store().updateNode("Déploiement-n1", { instructions: "NEW" });
    await store().savePipeline("/A");
    expect(writes[writes.length - 1]?.pipeline.nodes[0].instructions).toBe("NEW");
  });

  it.fails("D2: undo never brings back another pipeline", async () => {
    await store().openPipeline(onDisk("/A", "first"));
    store().updateNode("first-n1", { instructions: "NEW" });
    await store().openPipeline(onDisk("/A", "second"));
    store().undo();
    expect(store().currentPipeline?.name).toBe("second");
  });

  it.fails("D3: switching project never leaves the previous pipeline open", async () => {
    await useProjectStore.getState().openProject("/A");
    await store().openPipeline(onDisk("/A", "deploy"));
    await useProjectStore.getState().openProject("/B");
    await store().savePipeline("/B");
    expect(writes.filter((w) => w.project === "/B")).toHaveLength(0);
  });

  it.fails("C6: deleting a node removes it from its group", async () => {
    const path = onDisk("/A", "group");
    disk[path].nodes.push({ ...disk[path].nodes[0], id: "g", type: "parallel", children: ["group-n1"] });
    await store().openPipeline(path);
    store().removeNode("group-n1");
    expect(store().currentPipeline?.nodes.find((n) => n.id === "g")?.children).toEqual([]);
  });
});
