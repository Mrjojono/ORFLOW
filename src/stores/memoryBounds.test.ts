import { describe, it, expect, beforeEach, vi } from "vitest";
import { usePipelineStore } from "./pipelineStore";
import { useRunStore } from "./runStore";
import type { Pipeline, PipelineNode } from "../types/pipeline";
import type { RunState, NodeResult } from "../types/run";

// Mock localStorage for Node test environment
const storage: Record<string, string> = {};
vi.stubGlobal("localStorage", {
  getItem: (key: string) => storage[key] ?? null,
  setItem: (key: string, value: string) => { storage[key] = value; },
  removeItem: (key: string) => { delete storage[key]; },
  clear: () => { for (const k in storage) delete storage[k]; },
});

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

let _id = 0;
function uid(): string {
  return `node-${++_id}`;
}

function makeNode(name?: string, overrides?: Partial<PipelineNode>): PipelineNode {
  return {
    id: uid(),
    name: name ?? "Node",
    type: "shell" as string,
    instructions: "echo test",
    inputs: [],
    outputs: [],
    position: { x: Math.random() * 500, y: Math.random() * 500 },
    ...overrides,
  };
}

function makePipeline(nodeCount: number, name?: string): Pipeline {
  const nodes = Array.from({ length: nodeCount }, (_, i) => makeNode(`Node ${i}`));
  return {
    name: name ?? "Test Pipeline",
    description: "",
    version: "1.0.0",
    variables: {},
    nodes,
    edges: [],
  };
}

function makeRunState(pipelineName: string, nodeCount: number): RunState {
  const results: Record<string, NodeResult> = {};
  for (let i = 0; i < nodeCount; i++) {
    const id = `node-${i}`;
    results[id] = {
      node_id: id,
      status: "Success",
      exit_code: 0,
      output: "x".repeat(1000), // 1KB output per node
      started_at: new Date().toISOString(),
      finished_at: new Date().toISOString(),
      attempt: 1,
      cost_usd: 0.01,
    };
  }
  return {
    run_id: `run-${Date.now()}-${Math.random()}`,
    pipeline_name: pipelineName,
    status: "success",
    node_results: results,
    current_node: null,
    total_cost_usd: nodeCount * 0.01,
  };
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("Memory bounds", () => {
  beforeEach(() => {
    // Reset stores between tests
    usePipelineStore.setState({
      currentPipeline: null,
      currentPipelinePath: null,
      undoStack: [],
      redoStack: [],
      dirty: false,
    });
    useRunStore.setState({ runs: {}, shown: {}, persistedHistory: [] });
  });

  describe("Undo stack", () => {
    it("caps at 30 entries", () => {
      const pipeline = makePipeline(10);
      usePipelineStore.setState({
        currentPipeline: pipeline,
        currentPipelinePath: "/test/path",
      });

      // Push 50 snapshots — should only keep 30
      for (let i = 0; i < 50; i++) {
        usePipelineStore.getState().addNode("shell", { x: i * 10, y: 0 });
      }

      const { undoStack } = usePipelineStore.getState();
      expect(undoStack.length).toBeLessThanOrEqual(30);
    });

    it("clears redo stack on new action", () => {
      const pipeline = makePipeline(5);
      usePipelineStore.setState({
        currentPipeline: pipeline,
        currentPipelinePath: "/test/path",
      });

      // Add node, undo, then add another node
      usePipelineStore.getState().addNode("shell", { x: 0, y: 0 });
      usePipelineStore.getState().undo();
      expect(usePipelineStore.getState().redoStack.length).toBe(1);

      usePipelineStore.getState().addNode("shell", { x: 100, y: 0 });
      expect(usePipelineStore.getState().redoStack.length).toBe(0);
    });

    it("moving steps does not exceed cap", () => {
      const pipeline = makePipeline(10);
      usePipelineStore.setState({
        currentPipeline: pipeline,
        currentPipelinePath: "/test/path",
      });

      for (let i = 0; i < 50; i++) {
        usePipelineStore.getState().moveNodes({ [pipeline.nodes[i % 10].id]: { x: i + 1000, y: i } });
      }
      expect(usePipelineStore.getState().undoStack.length).toBeGreaterThan(1);

      expect(usePipelineStore.getState().undoStack.length).toBeLessThanOrEqual(30);
    });
  });

  const runs = () => useRunStore.getState().runs;
  const begin = (id: string) =>
    useRunStore.getState().handleRunUpdate({ ...makeRunState("Test", 1), run_id: id, status: "running" });

  describe("Finished runs", () => {
    it("only keeps the last one of each pipeline, up to 10", () => {
      for (let i = 0; i < 5; i++) useRunStore.getState().handleRunUpdate(makeRunState("Same", 6));
      expect(Object.keys(runs())).toHaveLength(1);
      for (let i = 0; i < 20; i++) useRunStore.getState().handleRunUpdate(makeRunState("Pipeline " + i, 6));
      const names = Object.values(runs()).map((r) => r.state.pipeline_name);
      expect(names).toHaveLength(10);
      expect(names).toContain("Pipeline 19");
      expect(Object.keys(useRunStore.getState().shown)).toHaveLength(10);
    });

    it("never forgets one in progress", () => {
      begin("busy");
      for (let i = 0; i < 20; i++) useRunStore.getState().handleRunUpdate(makeRunState("Pipeline " + i, 1));
      expect(runs().busy.state.status).toBe("running");
    });
  });

  describe("Logs", () => {
    it("caps at 2000 lines per step, however they come", () => {
      vi.useFakeTimers();
      begin("r");
      const { handleNodeLog, handleNodeLogBatch } = useRunStore.getState();
      for (let i = 0; i < 3000; i++) handleNodeLog({ run_id: "r", node_id: "a", line: `line ${i}` });
      handleNodeLogBatch({ run_id: "r", node_id: "b", lines: Array.from({ length: 3000 }, (_, i) => `line ${i}`) });
      vi.advanceTimersByTime(200);
      vi.useRealTimers();
      expect([runs().r.logs.a.length, runs().r.logs.b.length]).toEqual([2000, 2000]);
      expect(runs().r.logs.a[1999]).toBe("line 2999");
    });
  });

  describe("Loop node", () => {
    it("loop pipeline with all fields in stress simulation", () => {
      // Simulate repeated loop pipeline runs exercising all loop fields
      for (let run = 0; run < 15; run++) {
        const childNodes = Array.from({ length: 4 }, (_, i) =>
          makeNode(`Child ${i}`, {
            instructions: `echo "Processing $LOOP_ITEM (index $LOOP_INDEX of $LOOP_COUNT)"`,
          }),
        );
        const loopNode: PipelineNode = {
          id: uid(),
          name: "Loop",
          type: "loop",
          instructions: "item1\nitem2\nitem3\nitem4\nitem5",
          inputs: [],
          outputs: ["loop_results"],
          children: childNodes.map((n) => n.id),
          loop_separator: "newline",
          max_iterations: 50,
          loop_timeout: 120,
          loop_model: "claude-haiku-4-5-20251001",
          position: { x: 0, y: 0 },
        };
        const pipeline: Pipeline = {
          name: `Loop Pipeline ${run % 3}`,
          description: "",
          version: "1.0.0",
          variables: {},
          nodes: [loopNode, ...childNodes],
          edges: [],
        };

        usePipelineStore.setState({
          currentPipeline: pipeline,
          currentPipelinePath: `/test/loop-pipeline-${run % 3}`,
        });

        // Push undo snapshots
        for (let drag = 0; drag < 5; drag++) {
          usePipelineStore.getState().moveNodes({ [pipeline.nodes[drag % 2].id]: { x: drag + 1000, y: drag } });
        }

        // Simulate run completing with loop child results per iteration
        const runState = makeRunState(pipeline.name, 5);
        // Add _all accumulation keys to simulate output accumulation
        for (let c = 0; c < 4; c++) {
          const cid = childNodes[c].id;
          runState.node_results[`${cid}_all`] = {
            node_id: `${cid}_all`,
            status: "Success",
            exit_code: 0,
            output: Array.from({ length: 5 }, (_, i) => `iter ${i} result`).join("\n"),
            started_at: new Date().toISOString(),
            finished_at: new Date().toISOString(),
            attempt: 1,
            cost_usd: 0.05,
          };
        }
        useRunStore.getState().handleRunUpdate(runState);

        // Add logs for child nodes (simulating per-iteration logs)
        for (let n = 0; n < 4; n++) {
          for (let iter = 0; iter < 5; iter++) {
            for (let l = 0; l < 50; l++) {
              useRunStore.getState().handleNodeLog({
                run_id: runState.run_id,
                node_id: childNodes[n].id,
                line: `[run ${run} iter ${iter}] child ${n} line ${l}: $LOOP_ITEM=item${iter + 1}`,
              });
            }
          }
        }
      }

      const pState = usePipelineStore.getState();
      const rState = useRunStore.getState();

      expect(pState.undoStack.length).toBeLessThanOrEqual(30);
      const kept = Object.values(rState.runs);
      expect(kept.length).toBeLessThanOrEqual(3);
      for (const lines of kept.flatMap((r) => Object.values(r.logs))) {
        expect(lines.length).toBeLessThanOrEqual(2000);
      }
    });

    it("loop node with loop_timeout and loop_model fields preserved in undo", () => {
      const childNode = makeNode("Loop Child");
      const loopNode: PipelineNode = {
        id: uid(),
        name: "Timed Loop",
        type: "loop",
        instructions: "a,b,c,d,e",
        inputs: [],
        outputs: [],
        children: [childNode.id],
        loop_separator: "comma",
        max_iterations: 10,
        loop_timeout: 60,
        loop_model: "claude-sonnet-4-6",
        position: { x: 100, y: 100 },
      };
      const pipeline: Pipeline = {
        name: "Loop Field Test",
        description: "",
        version: "1.0.0",
        variables: {},
        nodes: [loopNode, childNode],
        edges: [],
      };

      usePipelineStore.setState({
        currentPipeline: pipeline,
        currentPipelinePath: "/test/loop-fields",
      });

      usePipelineStore.getState().updateNode(loopNode.id, {
        max_iterations: 500,
        loop_timeout: 300,
        loop_model: "claude-haiku-4-5-20251001",
      });

      // Verify modified values
      const modified = usePipelineStore.getState().currentPipeline!.nodes.find(
        (n) => n.id === loopNode.id,
      )!;
      expect(modified.max_iterations).toBe(500);
      expect(modified.loop_timeout).toBe(300);
      expect(modified.loop_model).toBe("claude-haiku-4-5-20251001");

      // Undo and verify original values restored
      usePipelineStore.getState().undo();
      const restored = usePipelineStore.getState().currentPipeline!.nodes.find(
        (n) => n.id === loopNode.id,
      )!;
      expect(restored.max_iterations).toBe(10);
      expect(restored.loop_timeout).toBe(60);
      expect(restored.loop_model).toBe("claude-sonnet-4-6");
      expect(restored.loop_separator).toBe("comma");
      expect(restored.children).toEqual([childNode.id]);
    });
  });

  describe("Stress simulation", () => {
    it("memory stays bounded after repeated runs and pipeline switches", () => {
      // Simulate 20 pipeline runs with 10 nodes each
      for (let run = 0; run < 20; run++) {
        const pipeline = makePipeline(10, `Pipeline ${run % 3}`);
        usePipelineStore.setState({
          currentPipeline: pipeline,
          currentPipelinePath: `/test/pipeline-${run % 3}`,
        });

        // Drag some nodes (push undo snapshots)
        for (let drag = 0; drag < 5; drag++) {
          usePipelineStore.getState().moveNodes({ [pipeline.nodes[drag].id]: { x: drag * 50 + 7, y: drag * 50 } });
        }

        // Simulate a run completing
        const runState = makeRunState(pipeline.name, 10);
        useRunStore.getState().handleRunUpdate(runState);

        // Add some logs
        for (let n = 0; n < 10; n++) {
          for (let l = 0; l < 50; l++) {
            useRunStore.getState().handleNodeLog({
              run_id: runState.run_id,
              node_id: `node-${n}`,
              line: `[run ${run}] node ${n} line ${l}`,
            });
          }
        }
      }

      // Verify bounds
      const pState = usePipelineStore.getState();
      const rState = useRunStore.getState();

      expect(pState.undoStack.length).toBeLessThanOrEqual(30);
      const kept = Object.values(rState.runs);
      expect(kept.length).toBeLessThanOrEqual(3);
      for (const lines of kept.flatMap((r) => Object.values(r.logs))) {
        expect(lines.length).toBeLessThanOrEqual(2000);
      }
    });
  });
});
