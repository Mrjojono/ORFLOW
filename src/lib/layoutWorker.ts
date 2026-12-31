import { computeLayout } from "./autoLayout";
import type { PipelineEdge, PipelineNode } from "../types/pipeline";

self.onmessage = (e: MessageEvent<{ nodes: PipelineNode[]; edges: PipelineEdge[] }>) => {
  self.postMessage({ positions: computeLayout(e.data.nodes, e.data.edges) });
};
