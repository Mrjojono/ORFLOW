import { memo } from "react";
import {
  BaseEdge,
  EdgeLabelRenderer,
  getBezierPath,
  useStore,
  type EdgeProps,
} from "@xyflow/react";
import { useSettingsStore } from "../../../stores/settingsStore";

export interface NodeRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface ConditionalEdgeData {
  condition?: string;
  synthetic?: boolean;
  synthLabel?: string;
  graphMidY?: number;
  nodeRects?: NodeRect[];
  /**
   * Pre-computed routing offset from central lane assignment.
   * Negative = route above, positive = route below, 0 = default bezier.
   */
  routeOffset?: number;
  /** When true, always draw a direct bezier — skip backward edge detection */
  directPath?: boolean;
  dimmed?: boolean;
  [key: string]: unknown;
}

/**
 * Build a looping path for backward edges (source is to the right of target).
 * Uses the routeOffset to determine direction and magnitude of the arc.
 */
function getBackwardEdgePath(
  sourceX: number,
  sourceY: number,
  targetX: number,
  targetY: number,
  routeOffset: number,
): [string, number, number] {
  const dx = Math.abs(sourceX - targetX);
  const dy = Math.abs(sourceY - targetY);
  const offset = Math.max(50, dx * 0.3);
  const baseLoopHeight = Math.max(80, dy * 0.5 + 60);

  const midX = (sourceX + targetX) / 2;
  const magnitude = Math.abs(routeOffset);
  const loopHeight = baseLoopHeight + magnitude;

  let arcY: number;
  if (routeOffset > 0) {
    // Route below
    arcY = Math.max(sourceY, targetY) + loopHeight;
  } else {
    // Route above (default)
    arcY = Math.min(sourceY, targetY) - loopHeight;
  }

  const path = [
    `M ${sourceX},${sourceY}`,
    `C ${sourceX + offset},${sourceY}`,
    `  ${sourceX + offset},${arcY}`,
    `  ${midX},${arcY}`,
    `C ${targetX - offset},${arcY}`,
    `  ${targetX - offset},${targetY}`,
    `  ${targetX},${targetY}`,
  ].join(" ");

  return [path, midX, arcY];
}

/**
 * Build a custom bezier for forward edges that need to avoid obstacles.
 * Uses routeOffset to curve the edge above or below the straight path.
 */
function getAvoidancePath(
  sourceX: number,
  sourceY: number,
  targetX: number,
  targetY: number,
  routeOffset: number,
): [string, number, number] {
  const midX = (sourceX + targetX) / 2;
  const midY = (sourceY + targetY) / 2;
  const cpY = midY + routeOffset;
  const dx = Math.abs(targetX - sourceX);
  const cpSpread = Math.max(60, dx * 0.25);

  const path = [
    `M ${sourceX},${sourceY}`,
    `C ${sourceX + cpSpread},${sourceY}`,
    `  ${midX},${cpY}`,
    `  ${midX},${cpY}`,
    `S ${targetX - cpSpread},${targetY}`,
    `  ${targetX},${targetY}`,
  ].join(" ");

  return [path, midX, cpY];
}

function ConditionalEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  target,
  sourcePosition,
  targetPosition,
  data,
  selected,
}: EdgeProps) {
  const edgeData = data as ConditionalEdgeData | undefined;
  const condition = edgeData?.condition;
  const isSynthetic = edgeData?.synthetic === true;
  const isDimmed = edgeData?.dimmed === true;
  const routeOffset = edgeData?.routeOffset ?? 0;
  const isSimple = useSettingsStore.getState().local.mode === "simple";

  // Only the links to a running step move: an endless animation on every link keeps the window repainting
  const flowing = useStore((s) => s.nodeLookup.get(target)?.data.runStatus === "Running");

  // Fully hide synthetic edges when dimmed (hover-focus on a different node).
  // CSS alone can't reach the SVG marker <defs>, so we bail out here.
  if (isSynthetic && isDimmed) return null;

  // Detect backward edge: source is to the right of (or very close to) target
  // directPath edges (reversed synthetic edges) skip backward detection
  const isBackward = !edgeData?.directPath && sourceX > targetX - 20;

  let edgePath: string;
  let labelX: number;
  let labelY: number;

  if (isBackward) {
    [edgePath, labelX, labelY] = getBackwardEdgePath(
      sourceX, sourceY, targetX, targetY, routeOffset,
    );
  } else if (routeOffset !== 0) {
    [edgePath, labelX, labelY] = getAvoidancePath(
      sourceX, sourceY, targetX, targetY, routeOffset,
    );
  } else {
    [edgePath, labelX, labelY] = getBezierPath({
      sourceX,
      sourceY,
      sourcePosition,
      targetX,
      targetY,
      targetPosition,
    });
  }

  // Only a failure has its own colour: a link is a line, not a signal
  const strokeColor = condition === "failure" && !isSynthetic ? "var(--edge-failure)" : "var(--edge)";
  const arrowColor = selected ? "var(--ring)" : strokeColor;
  const markerId = `af-arrow-${id}`;

  const label = isSynthetic && edgeData?.synthLabel
    ? edgeData.synthLabel
    : !condition
      ? isSimple ? "Then" : "then →"
      : !isSimple
        ? condition
        : { success: "If successful", failure: "If failed", always: "Always" }[condition] ?? condition;

  return (
    <>
      <defs>
        <marker
          id={markerId}
          markerWidth="16"
          markerHeight="16"
          viewBox="-10 -10 20 20"
          orient="auto-start-reverse"
          markerUnits="strokeWidth"
          refX="0"
          refY="0"
        >
          <polyline
            style={{ stroke: arrowColor, fill: arrowColor }}
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeWidth="1"
            points="-5,-4 0,0 -5,4 -5,-4"
          />
        </marker>
      </defs>
      <BaseEdge
        id={id}
        path={edgePath}
        className={flowing ? "af-flowing" : undefined}
        markerEnd={`url(#${markerId})`}
        style={{
          stroke: arrowColor,
          strokeWidth: isSynthetic ? 1 : 1.5,
          strokeDasharray: isSynthetic ? "6,4" : undefined,
        }}
      />
      <EdgeLabelRenderer>
        <div
          className="nodrag nopan pointer-events-auto absolute"
          style={{
            transform: `translate(-50%, -50%) translate(${labelX}px,${labelY}px)`,
            opacity: edgeData?.dimmed ? 0.1 : undefined,
            transition: "opacity 0.35s ease-in-out",
          }}
        >
          <span className="flex items-center gap-1 rounded-sm border border-border bg-surface px-1.5 text-2xs text-muted">
            {(condition === "success" || condition === "failure") && !isSynthetic && (
              <span className={`size-1.5 rounded-full ${condition === "success" ? "bg-success" : "bg-danger"}`} />
            )}
            {label}
          </span>
        </div>
      </EdgeLabelRenderer>
    </>
  );
}

export default memo(ConditionalEdge, (prev, next) => {
  const pd = prev.data as ConditionalEdgeData | undefined;
  const nd = next.data as ConditionalEdgeData | undefined;
  return (
    prev.id === next.id &&
    prev.sourceX === next.sourceX &&
    prev.sourceY === next.sourceY &&
    prev.targetX === next.targetX &&
    prev.targetY === next.targetY &&
    prev.sourcePosition === next.sourcePosition &&
    prev.targetPosition === next.targetPosition &&
    pd?.condition === nd?.condition &&
    pd?.synthetic === nd?.synthetic &&
    pd?.synthLabel === nd?.synthLabel &&
    pd?.routeOffset === nd?.routeOffset &&
    pd?.directPath === nd?.directPath &&
    pd?.dimmed === nd?.dimmed &&
    prev.selected === next.selected
  );
});
