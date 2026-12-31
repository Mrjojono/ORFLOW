import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  BackgroundVariant,
  type Connection,
  type Edge,
  type EdgeChange,
  type EdgeTypes,
  type Node,
  type NodeChange,
  type NodeTypes,
  type OnConnectEnd,
  type ReactFlowInstance,
  type Viewport,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useProjectStore } from "../../stores/projectStore";
import { useStudioRunning } from "../../hooks/useStudioRun";
import { useUIStore } from "../../stores/uiStore";
import { logError, addToast } from "../../lib/errorReporter";
import { heightOf, NODE_H, NODE_W } from "../../lib/autoLayout";
import { computeLayoutAsync } from "../../lib/autoLayoutAsync";
import { buildEdges, buildNodes, makeDecorator, neighbours, outputOf, type LinkData, type Links, type StepData } from "../../lib/canvasGraph";
import { getCachedLayout, type PositionMap } from "../../lib/layoutCache";
import { goesBack, linkProblem } from "../../lib/links";
import { isKnownType } from "../../lib/nodeTypes";
import { shiftIntoView } from "../../lib/view";
import { cn } from "../../lib/utils";
import { Workflow } from "lucide-react";
import { Button } from "../ui/button";
import BaseNode from "./nodes/BaseNode";
import ConditionalEdge, { LinkArrows } from "./edges/ConditionalEdge";
import NodePalette from "./NodePalette";

type StepNode = Node<StepData>;
type LinkEdge = Edge<LinkData>;

const nodeTypes: NodeTypes = { step: BaseNode };
const edgeTypes: EdgeTypes = { link: ConditionalEdge };

/** Room taken on each side of the canvas by the palette and the zoom buttons. */
const TOOLS = 40;
const DELETE_KEYS = ["Backspace", "Delete"];
const PRO = { hideAttribution: true };
/** A small pipeline keeps its real size instead of filling the window. */
const FIT = { padding: 0.2, maxZoom: 1 };
/** Over this number of steps, only those in view are drawn. */
const MANY = 60;

const problemOf = (from?: string | null, to?: string | null, handle?: string | null) => {
  const pipeline = usePipelineStore.getState().currentPipeline;
  return pipeline && from && to ? linkProblem(pipeline, from, to, outputOf(handle)) : null;
};
const isValidConnection = (link: Connection | Edge) => !problemOf(link.source, link.target, link.sourceHandle);

/** Ids still selected once these changes are made. */
function selectedAfter(changes: (NodeChange<StepNode> | EdgeChange<LinkEdge>)[], before: string[]): string[] | null {
  const ids = new Set(before);
  let changed = false;
  for (const c of changes) {
    if (c.type !== "select" || c.selected === ids.has(c.id)) continue;
    changed = true;
    if (c.selected) ids.add(c.id);
    else ids.delete(c.id);
  }
  return changed ? [...ids] : null;
}

export default function Canvas() {
  const pipelineNodes = usePipelineStore((s) => s.currentPipeline?.nodes);
  const pipelineEdges = usePipelineStore((s) => s.currentPipeline?.edges);
  const opened = usePipelineStore((s) => s.opened);
  const pipelineCount = usePipelineStore((s) => s.pipelines.length);
  const createPipeline = usePipelineStore((s) => s.createPipeline);
  const selectedNodeIds = usePipelineStore((s) => s.selectedNodeIds);
  const selectedNodeId = usePipelineStore((s) => s.selectedNodeId);
  const selectedEdgeId = usePipelineStore((s) => s.selectedEdgeId);
  const currentProject = useProjectStore((s) => s.currentProject);
  const running = useStudioRunning();
  const inStudio = useUIStore((s) => s.page === "studio");
  const panelOpen = useUIStore((s) => s.panelOpen);
  const dockOpen = useUIStore((s) => s.dockOpen);
  const fitViewTrigger = useUIStore((s) => s.fitViewTrigger);
  const focusNodeId = useUIStore((s) => s.focusNodeId);

  const wrapper = useRef<HTMLDivElement>(null);
  const flow = useRef<ReactFlowInstance<StepNode, LinkEdge> | null>(null);
  const isPanning = useRef(false);
  const [minimapOverlap, setMinimapOverlap] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [hovered, setHovered] = useState<string | null>(null);
  /** Where the steps being dragged are. The pipeline only changes once they are dropped. */
  const [dragged, setDragged] = useState<PositionMap | null>(null);

  // ── What is drawn ──
  const lastNodes = useRef<StepNode[]>([]);
  const lastLinks = useRef<Links>(undefined);
  const baseNodes = useMemo(
    () => (lastNodes.current = pipelineNodes && pipelineEdges ? buildNodes(pipelineNodes, pipelineEdges, lastNodes.current) : []),
    [pipelineNodes, pipelineEdges],
  );
  const baseEdges = useMemo(
    () => (lastLinks.current = pipelineNodes && pipelineEdges ? buildEdges(pipelineNodes, pipelineEdges, lastLinks.current) : undefined)?.drawn ?? [],
    [pipelineNodes, pipelineEdges],
  );
  const lit = useMemo(
    () => (hovered && pipelineNodes && pipelineEdges ? neighbours(pipelineNodes, pipelineEdges, hovered) : null),
    [hovered, pipelineNodes, pipelineEdges],
  );
  const [decorateNodes] = useState(() => makeDecorator<StepNode>());
  const [decorateEdges] = useState(() => makeDecorator<LinkEdge>());
  const nodes = useMemo(() => {
    const selected = new Set(selectedNodeIds);
    return decorateNodes(baseNodes, ({ id }) => ({
      ...(selected.has(id) && { selected: true }),
      ...(lit?.nodes.has(id) && { className: "af-lit" }),
      ...(dragged?.[id] && { position: dragged[id] }),
    }));
  }, [baseNodes, selectedNodeIds, lit, dragged, decorateNodes]);
  const litLinks = useRef(new Map<LinkData, LinkData>());
  const edges = useMemo(() => {
    const data = new Map<LinkData, LinkData>();
    const result = decorateEdges(baseEdges, (e) => {
      if (!lit?.links.has(e.id)) return e.id === selectedEdgeId ? { selected: true } : {};
      const bright = litLinks.current.get(e.data!) ?? { ...e.data!, lit: true };
      data.set(e.data!, bright);
      return { ...(e.id === selectedEdgeId && { selected: true }), className: cn(e.className, "af-lit"), data: bright };
    });
    litLinks.current = data;
    return result;
  }, [baseEdges, selectedEdgeId, lit, decorateEdges]);

  // ── What the user does ──
  const onNodesChange = useCallback((changes: NodeChange<StepNode>[]) => {
    const store = usePipelineStore.getState();
    const selected = selectedAfter(changes, store.selectedNodeIds);
    if (selected) store.select(selected, selected.length ? null : store.selectedEdgeId);
    const moves = changes.filter((c) => c.type === "position");
    if (!moves.length) return;
    const positions = Object.fromEntries(moves.flatMap((c) => (c.position ? [[c.id, c.position]] : [])));
    if (moves.some((c) => c.dragging)) return setDragged((before) => ({ ...before, ...positions }));
    // Dropped, or moved with the arrows
    setDragged(null);
    store.moveNodes(positions);
  }, []);

  const onEdgesChange = useCallback((changes: EdgeChange<LinkEdge>[]) => {
    const store = usePipelineStore.getState();
    const selected = selectedAfter(changes, store.selectedEdgeId ? [store.selectedEdgeId] : []);
    if (selected) store.select(store.selectedNodeIds, selected.length === 1 ? selected[0] : null);
  }, []);

  const onDelete = useCallback(({ nodes, edges }: { nodes: Node[]; edges: Edge[] }) => {
    usePipelineStore.getState().removeItems(nodes.map((n) => n.id), edges.map((e) => e.id));
  }, []);

  const onConnect = useCallback(({ source, target, sourceHandle }: Connection) => {
    const { currentPipeline, addEdge } = usePipelineStore.getState();
    if (!currentPipeline) return;
    // A link that goes back only makes sense to try again: a cycle without a condition cannot run
    const back = goesBack(currentPipeline, source, target);
    const output = outputOf(sourceHandle);
    addEdge(source, target, output !== undefined ? { output } : back ? { condition: "failure" } : undefined);
    if (!back) return;
    const when = output !== undefined ? "when this branch is taken" : "after a failure";
    useUIStore.getState().addToast(`This link goes back: it will run again from there ${when}.`, "info");
  }, []);

  const onConnectEnd: OnConnectEnd = useCallback((_event, { isValid, fromHandle, toHandle, toNode }) => {
    setConnecting(false);
    if (isValid !== false || !fromHandle || !toNode) return;
    const [from, to] = fromHandle.type === "source" ? [fromHandle.nodeId, toNode.id] : [toNode.id, fromHandle.nodeId];
    const problem = problemOf(from, to, fromHandle.type === "source" ? fromHandle.id : toHandle?.id);
    if (problem) useUIStore.getState().addToast(problem, "warning");
  }, []);

  const onConnectStart = useCallback(() => setConnecting(true), []);

  const openNode = useCallback((id: string) => {
    usePipelineStore.getState().selectNode(id);
    useUIStore.getState().openPanel("nodeConfig");
  }, []);
  const openEdge = useCallback((id: string) => {
    usePipelineStore.getState().selectEdge(id);
    useUIStore.getState().openPanel("edgeConfig");
  }, []);
  const onNodeClick = useCallback(
    // With a key held, the click adds to the selection or removes from it
    (e: MouseEvent, node: Node) => { if (!e.ctrlKey && !e.metaKey && !e.shiftKey) openNode(node.id); },
    [openNode],
  );
  const onEdgeClick = useCallback((_e: MouseEvent, edge: Edge) => { if (!edge.id.startsWith("_synth_")) openEdge(edge.id); }, [openEdge]);
  const onPaneClick = useCallback(() => usePipelineStore.getState().select([]), []);

  // Enter opens what has the focus
  const onKeyDown = (e: KeyboardEvent) => {
    const id = e.target instanceof Element && e.target.getAttribute("data-id");
    if (e.key !== "Enter" || !id) return;
    if (pipelineNodes?.some((n) => n.id === id)) openNode(id);
    else if (pipelineEdges?.some((edge) => edge.id === id)) openEdge(id);
  };

  const onNodeMouseEnter = useCallback((_e: MouseEvent, node: Node) => { if (!isPanning.current) setHovered(node.id); }, []);
  const onNodeMouseLeave = useCallback(() => setHovered(null), []);

  const onDragOver = useCallback((e: DragEvent) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
  }, []);
  const onDrop = useCallback((e: DragEvent) => {
    e.preventDefault();
    const type = e.dataTransfer.getData("application/agentflow-node");
    if (!isKnownType(type) || !flow.current) return;
    usePipelineStore.getState().addNode(type, flow.current.screenToFlowPosition({ x: e.clientX, y: e.clientY }));
  }, []);

  /** In the middle of what is shown, or under the steps that are already there. */
  const addInView = useCallback((type: string) => {
    const area = wrapper.current?.getBoundingClientRect();
    if (!flow.current || !area) return;
    const { x, y } = flow.current.screenToFlowPosition({ x: area.x + area.width / 2, y: area.y + area.height / 2 });
    const at = { x: Math.round(x - NODE_W / 2), y: Math.round(y - NODE_H / 2) };
    const { currentPipeline, addNode } = usePipelineStore.getState();
    while (currentPipeline?.nodes.some((n) => Math.abs(n.position.x - at.x) < NODE_W && n.position.y < at.y + NODE_H && n.position.y + heightOf(n) > at.y)) {
      at.y += NODE_H + 24;
    }
    addNode(type, at);
  }, []);

  // ── What is shown ──
  const fit = useCallback((duration = 300) => void flow.current?.fitView({ ...FIT, duration }), []);

  // Checked only when a movement ends
  const checkMinimapOverlap = useCallback(() => {
    const map = wrapper.current?.querySelector(".react-flow__minimap")?.getBoundingClientRect();
    if (!flow.current || !map) return;
    const [a, b] = [flow.current.screenToFlowPosition({ x: map.left, y: map.top }), flow.current.screenToFlowPosition({ x: map.right, y: map.bottom })];
    setMinimapOverlap(
      !!usePipelineStore.getState().currentPipeline?.nodes.some(
        (n) => n.position.x + NODE_W > a.x && n.position.x < b.x && n.position.y + heightOf(n) > a.y && n.position.y < b.y,
      ),
    );
  }, []);

  const onInit = useCallback((instance: ReactFlowInstance<StepNode, LinkEdge>) => {
    flow.current = instance;
    checkMinimapOverlap();
  }, [checkMinimapOverlap]);
  const onMoveStart = useCallback(() => {
    isPanning.current = true;
    setHovered(null);
  }, []);
  const onMoveEnd = useCallback((_e: unknown, { zoom }: Viewport) => {
    isPanning.current = false;
    checkMinimapOverlap();
    const { zoomLevel, setZoomLevel } = useUIStore.getState();
    if (Math.abs(zoom - zoomLevel) > 0.01) setZoomLevel(zoom);
  }, [checkMinimapOverlap]);

  useEffect(() => {
    if (fitViewTrigger > 0) fit();
  }, [fitViewTrigger, fit]);

  // A pipeline has just been opened: arrange it if the user never did, then show it whole
  useEffect(() => {
    const { currentPipeline, currentPipelinePath, moveNodes } = usePipelineStore.getState();
    if (!currentPipeline || !currentPipelinePath) return;
    if (!currentPipeline.nodes.length || getCachedLayout(currentPipelinePath)) return fit(0);
    let cancelled = false;
    let frame = 0;
    computeLayoutAsync(currentPipeline.nodes, currentPipeline.edges)
      .then((positions) => {
        if (cancelled) return;
        moveNodes(positions, true);
        frame = requestAnimationFrame(() => fit());
      })
      .catch((e) => { if (!cancelled) logError(`The steps could not be arranged: ${e}`, "Canvas"); });
    return () => {
      cancelled = true;
      cancelAnimationFrame(frame);
    };
  }, [opened, fit]);

  const arrange = useCallback(async () => {
    const { currentPipeline, moveNodes } = usePipelineStore.getState();
    if (!currentPipeline?.nodes.length) return;
    try {
      moveNodes(await computeLayoutAsync(currentPipeline.nodes, currentPipeline.edges));
      requestAnimationFrame(() => fit());
    } catch (e) {
      logError(`The steps could not be arranged: ${e}`, "Canvas");
      addToast("The steps could not be arranged");
    }
  }, [fit]);

  // Go to a step when asked, for instance from a message
  useEffect(() => {
    const node = focusNodeId && usePipelineStore.getState().currentPipeline?.nodes.find((n) => n.id === focusNodeId);
    if (!node || !flow.current) return;
    openNode(node.id);
    void flow.current.setCenter(node.position.x + NODE_W / 2, node.position.y + heightOf(node) / 2, { zoom: 1.2, duration: 400 });
    useUIStore.getState().clearFocusNode();
  }, [focusNodeId, openNode]);

  // A panel that opens takes room from the canvas: keep the selected step in view
  useEffect(() => {
    const frame = requestAnimationFrame(() => {
      const area = wrapper.current?.getBoundingClientRect();
      const step = selectedNodeId && usePipelineStore.getState().currentPipeline?.nodes.find((n) => n.id === selectedNodeId);
      if (!flow.current || !area || !step) return;
      const view = flow.current.getViewport();
      const { x, y } = flow.current.flowToScreenPosition(step.position);
      const dx = shiftIntoView(x, x + NODE_W * view.zoom, area.left + TOOLS, area.right - TOOLS);
      const dy = shiftIntoView(y, y + heightOf(step) * view.zoom, area.top, area.bottom);
      if (dx || dy) void flow.current.setViewport({ ...view, x: view.x + dx, y: view.y + dy }, { duration: 200 });
    });
    return () => cancelAnimationFrame(frame);
  }, [selectedNodeId, panelOpen, dockOpen]);

  // The same elements each time: they have nothing to do when a step moves
  const tools = useMemo(
    () => (
      <>
        <Background variant={BackgroundVariant.Dots} gap={24} size={1} />
        <Controls position="bottom-right" fitViewOptions={FIT} />
        <MiniMap
          className={cn("transition-opacity duration-150 hover:!opacity-100", minimapOverlap && "!opacity-25")}
          position="top-right"
          pannable
          zoomable
        />
      </>
    ),
    [minimapOverlap],
  );

  if (!pipelineNodes) {
    const handleCreateSample = () => {
      if (!currentProject) return;
      import("../../data/templates").then(({ TEMPLATES }) => {
        if (TEMPLATES.length > 0) {
          createPipeline(currentProject.path, TEMPLATES[0].pipeline).catch((e) => {
            logError(`Could not create the sample: ${e}`, "Canvas");
            addToast(`Could not create the sample: ${e}`);
          });
        }
      });
    };

    return (
      <div className="relative h-full w-full">
        <ReactFlow
          nodes={[]}
          edges={[]}
          fitView
          proOptions={{ hideAttribution: true }}
        >
          <Background variant={BackgroundVariant.Dots} gap={24} size={1} />
        </ReactFlow>
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <div className="flex flex-col items-center text-center">
            <div className="mb-3 flex size-10 items-center justify-center rounded-lg border border-border bg-surface">
              <Workflow className="size-5 text-subtle" strokeWidth={1.5} />
            </div>
            {pipelineCount === 0 ? (
              <>
                <p className="text-sm font-medium text-foreground">No pipelines yet</p>
                <p className="mt-1 text-xs text-subtle">Get started by creating your first pipeline</p>
                <ul className="mt-4 flex list-disc flex-col gap-1 pl-4 text-left text-xs text-subtle">
                  <li>Drag nodes from the palette to build workflows</li>
                  <li>Connect nodes to define execution order</li>
                  <li>Run pipelines to automate tasks with AI</li>
                </ul>
                <Button variant="primary" onClick={handleCreateSample} className="pointer-events-auto mt-5">
                  Create Sample Pipeline
                </Button>
              </>
            ) : (
              <>
                <p className="text-sm font-medium text-secondary">Select a pipeline or create a new one</p>
                <p className="mt-1 text-xs text-subtle">Use the pipeline selector in the top bar</p>
              </>
            )}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="af-canvas relative h-full w-full" ref={wrapper} onKeyDown={onKeyDown}>
      <LinkArrows />
      <ReactFlow
        className={cn(lit && !connecting && "af-focus", connecting && "connecting-mode")}
        nodes={nodes}
        edges={edges}
        nodeTypes={nodeTypes}
        edgeTypes={edgeTypes}
        onlyRenderVisibleElements={nodes.length > MANY}
        onNodesChange={onNodesChange}
        onEdgesChange={onEdgesChange}
        onDelete={onDelete}
        onConnect={onConnect}
        onConnectStart={onConnectStart}
        onConnectEnd={onConnectEnd}
        isValidConnection={isValidConnection}
        onNodeClick={onNodeClick}
        onEdgeClick={onEdgeClick}
        onPaneClick={onPaneClick}
        onNodeMouseEnter={onNodeMouseEnter}
        onNodeMouseLeave={onNodeMouseLeave}
        onDragOver={onDragOver}
        onDrop={onDrop}
        onInit={onInit}
        onMoveStart={onMoveStart}
        onMoveEnd={onMoveEnd}
        nodesDraggable={!running}
        nodesConnectable={!running}
        fitView
        fitViewOptions={FIT}
        minZoom={0.1}
        maxZoom={2.5}
        zoomOnDoubleClick={false}
        deleteKeyCode={inStudio ? DELETE_KEYS : null}
        proOptions={PRO}
      >
        {tools}
      </ReactFlow>
      <NodePalette onAdd={addInView} onAutoLayout={arrange} />
    </div>
  );
}
