import { bench, describe } from "vitest";
import { makeLinearPipeline } from "./benchHelpers";
import { buildEdges, buildNodes } from "./canvasGraph";

describe.each([50, 250, 500])("canvas of %i steps", (count) => {
  const { nodes, edges } = makeLinearPipeline(count);
  const drawn = buildNodes(nodes, edges);
  const links = buildEdges(nodes, edges);
  const edited = nodes.map((n, i) => (i ? n : { ...n, name: "edited" }));
  const moved = nodes.map((n, i) => (i ? n : { ...n, position: { x: n.position.x, y: 500 } }));

  bench("open", () => {
    buildNodes(nodes, edges);
    buildEdges(nodes, edges);
  });
  bench("edit a step", () => {
    buildNodes(edited, edges, drawn);
    buildEdges(edited, edges, links);
  });
  bench("move a step", () => {
    buildNodes(moved, edges, drawn);
    buildEdges(moved, edges, links);
  });
});
