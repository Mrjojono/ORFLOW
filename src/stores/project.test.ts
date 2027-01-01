import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentInfo } from "../types/agent";
import type { Brief } from "../types/project";

const disk: Record<string, Brief> = {};
const agents: Record<string, (list: AgentInfo[]) => void> = {};
const view = (path: string) => ({ brief: structuredClone(disk[path]), missing: [], has_claude_md: false });

vi.mock("../lib/tauri", async (original) => ({
  ...(await original<object>()),
  openProject: async (path: string) => ({ path, name: path, has_claude_dir: true, agent_count: 0, trusted: true }),
  addRecentProject: async () => {},
  getRecentProjects: async () => ({ projects: [] }),
  getBrief: async (path: string) => view(path),
  setBrief: async (path: string, brief: Brief) => { disk[path] = structuredClone(brief); return view(path); },
  listAgents: (path: string) => new Promise((resolve) => { agents[path] = resolve; }),
}));

const { useProjectStore } = await import("./projectStore");
const { useAgentStore } = await import("./agentStore");
const { useUIStore } = await import("./uiStore");
const project = () => useProjectStore.getState();
const brief = (instructions: string): Brief => ({ instructions, documents: [], model: null });
const agent = (name: string) => ({ name, path: name }) as AgentInfo;

beforeEach(async () => {
  disk["/A"] = brief("of A");
  disk["/B"] = brief("of B");
  useProjectStore.setState({ currentProject: null, about: null });
  await project().openProject("/A");
  await vi.waitFor(() => expect(project().about?.brief.instructions).toBe("of A"));
});

describe("changing project", () => {
  it("leaves nothing of the one before", async () => {
    useUIStore.setState({ examined: "run-of-A", openedTask: 3 });
    useAgentStore.setState({ agents: [agent("a")], selectedAgent: { path: "a", content: "" } as never });
    await project().openProject("/B");
    expect([useUIStore.getState().examined, useUIStore.getState().openedTask, useAgentStore.getState().agents, useAgentStore.getState().selectedAgent]).toEqual([null, null, [], null]);
    await vi.waitFor(() => expect(project().about?.brief.instructions).toBe("of B"));
  });

  it("ignores the agents of the one before when they come late", async () => {
    void useAgentStore.getState().loadAgents("/A");
    await project().openProject("/B");
    void useAgentStore.getState().loadAgents("/B");
    agents["/B"]([agent("b")]);
    await vi.waitFor(() => expect(useAgentStore.getState().agents).toEqual([agent("b")]));
    agents["/A"]([agent("a")]);
    await Promise.resolve();
    expect(useAgentStore.getState().agents).toEqual([agent("b")]);
  });

  it("saves what was typed in the project it was typed for", async () => {
    await project().openProject("/B");
    await project().saveBrief("/A", { instructions: "typed in A" });
    expect([disk["/A"].instructions, disk["/B"].instructions, project().about?.brief.instructions]).toEqual(["typed in A", "of B", "of B"]);
  });
});

it("changes only what the user changed, even at the same time as others", async () => {
  disk["/A"].model = "changed elsewhere";
  const document = { path: "a.md", about: "" };
  await Promise.all([project().saveBrief("/A", { instructions: "new" }), project().saveBrief("/A", { documents: [document] })]);
  expect(disk["/A"]).toEqual({ instructions: "new", documents: [document], model: "changed elsewhere" });
  expect(project().about?.brief).toEqual(disk["/A"]);
});
