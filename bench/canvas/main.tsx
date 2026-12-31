// Renders the real <Canvas> with N nodes and times what the user feels.
import "../../src/testSetup";
import ReactDOM from "react-dom/client";
import Canvas from "../../src/components/canvas/Canvas";
import { computeLayout } from "../../src/lib/autoLayout";
import { usePipelineStore } from "../../src/stores/pipelineStore";
import { useRunStore } from "../../src/stores/runStore";
import { useUIStore } from "../../src/stores/uiStore";
import type { Pipeline } from "../../src/types/pipeline";
import "../../src/styles/globals.css";

const TYPES: string[] = ["ai-task", "shell", "git", "approval-gate"];

/** Resolves once the next frame has been produced. */
const frame = () =>
  new Promise<void>((resolve) =>
    requestAnimationFrame(() => {
      const channel = new MessageChannel();
      channel.port1.onmessage = () => resolve();
      channel.port2.postMessage(0);
    }),
  );
const frames = async (n: number) => {
  for (let i = 0; i < n; i++) await frame();
};

/** Median and 95th percentile, in ms, of `count` runs of `action` up to the next frame. */
async function measure(count: number, action: (i: number) => void) {
  const times: number[] = [];
  for (let i = 0; i < count; i++) {
    const start = performance.now();
    action(i);
    await frame();
    times.push(performance.now() - start);
  }
  times.sort((a, b) => a - b);
  const at = (q: number) => Math.round(times[Math.floor(times.length * q)] * 10) / 10;
  return { median: at(0.5), p95: at(0.95) };
}

function makePipeline(n: number): Pipeline {
  const width = Math.max(4, Math.round(Math.sqrt(n)));
  const pipeline: Pipeline = { name: `bench-${n}`, description: "", version: "1.0.0", variables: {}, nodes: [], edges: [] };
  for (let i = 0; i < n; i++) {
    pipeline.nodes.push({
      id: `n${i}`, name: `Node ${i}`, type: TYPES[i % TYPES.length], instructions: `echo ${i}`,
      inputs: [], outputs: [], requires_tools: [], position: { x: 0, y: 0 },
    });
    if (i >= width) pipeline.edges.push({ id: `e${i}`, from: `n${i - width}`, to: `n${i}`, condition: "success" });
    if (i > width && i % 3 === 0 && i % width) {
      pipeline.edges.push({ id: `f${i}`, from: `n${i - width - 1}`, to: `n${i}`, condition: "success" });
    }
  }
  const layout = computeLayout(pipeline.nodes, pipeline.edges);
  for (const node of pipeline.nodes) node.position = layout[node.id];
  return pipeline;
}

const mouse = (target: EventTarget, type: string, x: number, y: number) =>
  target.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button: 0, buttons: 1, bubbles: true, cancelable: true, view: window }));

async function run(n: number) {
  localStorage.clear();
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <div style={{ width: "100vw", height: "100vh" }}><Canvas /></div>,
  );
  await frames(10);

  const pipeline = makePipeline(n);
  const start = performance.now();
  usePipelineStore.setState({ currentPipeline: pipeline, currentPipelinePath: "/bench/p.pipeline.json" });
  while (document.querySelectorAll(".react-flow__node").length === 0) await frame();
  await frames(2);
  const open = Math.round(performance.now() - start);
  // Only steps in view are drawn: measure with the whole pipeline on screen, the worst case
  useUIStore.getState().triggerFitView();
  await frames(40);
  const shown = document.querySelectorAll(".react-flow__node").length;
  const links = document.querySelectorAll(".react-flow__edge").length;
  if (shown < n * 0.9 || links < pipeline.edges.length * 0.9) throw new Error(`only ${shown} steps and ${links} links are drawn`);
  const dom = document.querySelectorAll("*").length;

  const run = { run_id: "r", pipeline_name: pipeline.name, node_results: {}, current_node: null, total_cost_usd: 0 };
  useRunStore.getState().handleRunUpdate({ ...run, status: "running" });
  await frames(10);
  const status = await measure(30, (i) =>
    useRunStore.getState().handleRunDelta({
      run_id: "r",
      node_result: {
        node_id: `n${i}`, status: i % 2 ? "Success" : "Running", exit_code: 0, output: "",
        started_at: new Date().toISOString(), finished_at: null, attempt: 1, cost_usd: 0.01,
      },
    }),
  );
  useRunStore.getState().handleRunDelta({ run_id: "r", status: "success" }); // nodes cannot be dragged during a run
  await frames(10);

  const pane = document.querySelector(".react-flow__pane")!;
  mouse(pane, "mousedown", 600, 400);
  const pan = await measure(40, (i) => mouse(window, "mousemove", 600 + i * 5, 400 + i * 3));
  mouse(window, "mouseup", 800, 520);

  const node = document.querySelector<HTMLElement>(".react-flow__node")!;
  const { x, y, width, height } = node.getBoundingClientRect();
  const before = node.style.transform;
  mouse(node, "mousedown", x + width / 2, y + height / 2);
  const drag = await measure(40, (i) => mouse(window, "mousemove", x + width / 2 + i * 4, y + height / 2 + i * 4));
  mouse(window, "mouseup", x + 200, y + 200);
  if (node.style.transform === before) throw new Error("the node did not move, drag timing is meaningless");

  return { nodes: n, shown, open, status, drag, pan, dom };
}

run(Number(new URLSearchParams(location.search).get("n")))
  .catch((e) => ({ error: String(e) }))
  .then((result) => fetch("/result", { method: "POST", body: JSON.stringify(result) }));
