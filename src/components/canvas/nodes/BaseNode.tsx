import { memo } from "react";
import { Handle, Position, useStore, type Node, type NodeProps } from "@xyflow/react";
import { Bot, Check, FlaskConical, Layers, Repeat } from "lucide-react";
import { useNodeResult } from "../../../hooks/useStudioRun";
import { useTrigger } from "../../../hooks/useTrigger";
import { exitHandle, type StepData } from "../../../lib/canvasGraph";
import { EXIT_H, exitY, NODE_H } from "../../../lib/autoLayout";
import { calledPipeline, MISSING_PIPELINE } from "../../../lib/calledPipeline";
import { formatCost, formatDuration } from "../../../lib/format";
import { exitsOf, nodeType } from "../../../lib/nodeTypes";
import { cn } from "../../../lib/utils";
import { usePipelineStore } from "../../../stores/pipelineStore";
import { StatusIcon } from "../../ui/status";
import NodeIcon, { NodeIconTile } from "./NodeIcons";

/** Under this zoom small text cannot be read: only the icon and the name are drawn, larger. */
export const FAR = 0.45;

/** Whether the pipeline really starts by itself on this computer. */
function Armed() {
  return <span className="shrink-0 rounded-sm border border-border px-1 text-secondary">{useTrigger() ? "On" : "Off"}</span>;
}

/** A step: its name, what it does, how it went. Its size never changes, whatever it shows. */
export default memo(function BaseNode({ id, data, selected }: NodeProps<Node<StepData>>) {
  const { step, summary, group, groupSide, linkedIn, linkedOut } = data;
  const far = useStore((s) => s.transform[2] < FAR);
  const result = useNodeResult(id);
  // A name, not the list: it changes each time a file does
  const called = usePipelineStore((s) =>
    step.pipeline_ref && s.pipelines.length ? calledPipeline(s.pipelines, step.pipeline_ref)?.name ?? MISSING_PIPELINE : "",
  );
  const kind = nodeType(step.type);
  const status = result?.status;
  const isNote = kind.role === "note";
  const exits = exitsOf(step);
  /** With several ways out, the rest is on the first line. */
  const top = exits.length ? { top: NODE_H / 2 } : undefined;

  const frame = cn(
    "group flex h-full w-full rounded-lg border border-border bg-elevated",
    isNote && "border-dashed bg-surface",
    status === "Running" && "border-info",
    status === "Failed" && "border-danger",
    selected && "border-ring bg-hover",
  );

  const childHandle = group && (group.repeats ? "af-handle-child" : "af-handle-child-parallel");
  const handle = (linked: boolean, side: "left" | "right") =>
    cn("af-handle", far ? "af-handle-far" : groupSide === side ? childHandle : linked ? "af-handle-connected" : "af-handle-subtle");
  // All of them at any zoom: React Flow looks for them here, and draws no link to one that is missing
  const handles = (
    <>
      {/* A step run by a group is reached through it, not by a link */}
      {kind.entry && <Handle type="target" id="left" position={Position.Left} isConnectable={!group && !far} className={handle(linkedIn && groupSide !== "right", "left")} style={top} />}
      {kind.exit && <Handle type="source" id="right" position={Position.Right} isConnectable={!far && !exits.length} className={exits.length ? "af-handle-hidden" : handle(linkedOut, "right")} style={top} />}
      {exits.map((e) => (
        <Handle key={e.id} type="source" id={exitHandle(e.id)} position={Position.Right} isConnectable={!far} className={cn("af-handle", far ? "af-handle-far" : "af-handle-connected")} style={{ top: exitY(step, e.id) }} />
      ))}
      {kind.has_children && <Handle type="source" id="left-out" position={Position.Left} isConnectable={false} className="af-handle-hidden" />}
      {groupSide === "right" && <Handle type="target" id="right-in" position={Position.Right} isConnectable={false} className="af-handle-hidden" />}
    </>
  );

  if (far) {
    return (
      <div className={cn(frame, "items-center gap-2 px-2")}>
        {handles}
        <NodeIcon type={step.type} className="size-7" />
        <span className="line-clamp-2 min-w-0 flex-1 text-[20px] leading-[1.15] font-semibold break-words text-foreground">{step.name}</span>
        {status && <StatusIcon status={status} className="size-7" />}
      </div>
    );
  }

  const duration = result?.started_at && result.finished_at ? formatDuration(result.started_at, result.finished_at) : "";
  const cost = result?.cost_usd ? formatCost(result.cost_usd) : "";

  const line = cn("flex min-w-0 flex-1", isNote ? "gap-2 p-2.5" : "items-center gap-2.5 px-2.5");
  const main = (
    <>
      <NodeIconTile type={step.type} small={isNote} />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="min-w-0 truncate text-xs font-semibold text-foreground">{step.name || kind.label}</span>
          {status && (
            <span className="ml-auto flex shrink-0">
              <StatusIcon status={status} />
              <span className="sr-only">{status}</span>
            </span>
          )}
        </div>
        {isNote ? (
          <p className="line-clamp-4 text-2xs break-words text-muted">{summary}</p>
        ) : (
          <div className="flex items-center gap-1.5 text-2xs text-muted">
            {group && (
              <span title={group.repeats ? `Repeats in ${group.name}` : `Runs in ${group.name}`}>
                {group.repeats ? <Repeat className="size-3 text-subtle" /> : <Layers className="size-3 text-subtle" />}
              </span>
            )}
            {step.sample && <FlaskConical aria-label="Has test data" className="size-3 shrink-0 text-subtle" />}
            {kind.starts && !!step.config && <Armed />}
            {step.agent && (
              <span className="flex max-w-1/2 shrink-0 items-center gap-1 text-secondary">
                <Bot className="size-3 shrink-0 text-subtle" />
                <span className="truncate">{step.agent}</span>
              </span>
            )}
            <span className={cn("min-w-0 flex-1 truncate", kind.commands && summary && "font-mono", called === MISSING_PIPELINE && "text-danger")}>
              {called || summary || kind.label}
            </span>
            {(duration || cost) && <span className="shrink-0 text-subtle tabular-nums">{[duration, cost].filter(Boolean).join(" · ")}</span>}
          </div>
        )}
      </div>
    </>
  );
  return (
    <div className={cn(frame, exits.length && "flex-col")} title={summary ? `${step.name}\n${summary}` : step.name}>
      {handles}
      {exits.length ? <div className={cn(line, "flex-none")} style={{ height: NODE_H - 2 }}>{main}</div> : <div className={line}>{main}</div>}
      {exits.map((e) => {
        const taken = status === "Success" && result?.output === e.name;
        return (
          <div key={e.id} style={{ height: EXIT_H }} className={cn("flex items-center justify-end gap-1.5 border-t border-border-subtle pr-3 pl-2.5 text-2xs", taken ? "font-medium text-foreground" : "text-muted")}>
            {taken && <Check aria-label="Taken" className="size-3 shrink-0 text-success" />}
            <span className="truncate">{e.name}</span>
          </div>
        );
      })}
    </div>
  );
});
