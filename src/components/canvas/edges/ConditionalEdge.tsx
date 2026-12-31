import { memo } from "react";
import { BaseEdge, EdgeLabelRenderer, getBezierPath, useStore, type Edge, type EdgeProps } from "@xyflow/react";
import { useNodeResult } from "../../../hooks/useNodeResult";
import type { LinkData } from "../../../lib/canvasGraph";
import { useSettingsStore } from "../../../stores/settingsStore";
import { FAR } from "../nodes/BaseNode";

type Path = [path: string, labelX: number, labelY: number];

/** A loop back to an earlier step, above or below the others. */
function backPath(sx: number, sy: number, tx: number, ty: number, offset: number): Path {
  const reach = Math.max(50, Math.abs(sx - tx) * 0.3);
  const height = Math.max(80, Math.abs(sy - ty) * 0.5 + 60) + Math.abs(offset);
  const arc = offset > 0 ? Math.max(sy, ty) + height : Math.min(sy, ty) - height;
  const middle = (sx + tx) / 2;
  return [
    `M ${sx},${sy} C ${sx + reach},${sy} ${sx + reach},${arc} ${middle},${arc} C ${tx - reach},${arc} ${tx - reach},${ty} ${tx},${ty}`,
    middle,
    arc,
  ];
}

/** Forward, but around the steps that are in the way. */
function aroundPath(sx: number, sy: number, tx: number, ty: number, offset: number): Path {
  const [x, y] = [(sx + tx) / 2, (sy + ty) / 2 + offset];
  // Never past the middle: between close steps the line would loop
  const spread = Math.min(Math.max(60, Math.abs(tx - sx) * 0.25), Math.abs(tx - sx) / 2);
  return [`M ${sx},${sy} C ${sx + spread},${sy} ${x},${y} ${x},${y} S ${tx - spread},${ty} ${tx},${ty}`, x, y];
}

const FRIENDLY: Record<string, string> = { success: "If successful", failure: "If failed", always: "Always" };

/** The arrows, shared by all links. */
export function LinkArrows() {
  return (
    <svg className="pointer-events-none absolute size-0" aria-hidden>
      <defs>
        {[["", "var(--edge)"], ["-failure", "var(--edge-failure)"], ["-selected", "var(--ring)"]].map(([name, color]) => (
          <marker key={name} id={`af-arrow${name}`} markerWidth="16" markerHeight="16" viewBox="-10 -10 20 20" orient="auto-start-reverse" markerUnits="strokeWidth" refX="0" refY="0">
            <polyline style={{ stroke: color, fill: color }} strokeLinecap="round" strokeLinejoin="round" strokeWidth="1" points="-5,-4 0,0 -5,4 -5,-4" />
          </marker>
        ))}
      </defs>
    </svg>
  );
}

function ConditionalEdge({ id, sourceX, sourceY, targetX, targetY, target, sourcePosition, targetPosition, data, selected }: EdgeProps<Edge<LinkData>>) {
  const { condition, synthetic, direct, offset = 0, lit } = data ?? {};
  const isSimple = useSettingsStore((s) => s.local.mode === "simple");
  const far = useStore((s) => s.transform[2] < FAR);
  // Only the links to a running step move, and not from far away, where a colour says it:
  // each one that moves makes the window draw its surroundings again at every image
  const flowing = useNodeResult(target)?.status === "Running";

  const [path, labelX, labelY]: Path =
    !direct && sourceX > targetX - 20
      ? backPath(sourceX, sourceY, targetX, targetY, offset)
      : offset
        ? aroundPath(sourceX, sourceY, targetX, targetY, offset)
        : (getBezierPath({ sourceX, sourceY, sourcePosition, targetX, targetY, targetPosition }).slice(0, 3) as Path);

  // Only a failure has its own colour: a link is a line, not a signal
  const failure = condition === "failure" && !synthetic;
  const label = synthetic ?? (condition && isSimple ? FRIENDLY[condition] : condition);

  return (
    <>
      <BaseEdge
        id={id}
        path={path}
        className={flowing && !far ? "af-flowing" : undefined}
        markerEnd={`url(#af-arrow${selected ? "-selected" : failure ? "-failure" : ""})`}
        style={{
          stroke: selected ? "var(--ring)" : flowing && far ? "var(--info)" : failure ? "var(--edge-failure)" : "var(--edge)",
          // Still a line from far away
          strokeWidth: far ? 3 : synthetic ? 1 : 1.5,
          strokeDasharray: synthetic ? "6,4" : undefined,
        }}
      />
      {/* No label for the usual case: the next step, after a success */}
      {label && !far && (
        <EdgeLabelRenderer>
          <div
            className="af-link-label nodrag nopan pointer-events-none absolute flex items-center gap-1 rounded-sm border border-border bg-surface px-1.5 text-2xs text-muted"
            data-lit={lit || undefined}
            data-synthetic={synthetic ? true : undefined}
            style={{ transform: `translate(-50%, -50%) translate(${labelX}px,${labelY}px)` }}
          >
            {!synthetic && (condition === "success" || condition === "failure") && (
              <span className={`size-1.5 rounded-full ${condition === "success" ? "bg-success" : "bg-danger"}`} />
            )}
            {label}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  );
}

export default memo(ConditionalEdge);
