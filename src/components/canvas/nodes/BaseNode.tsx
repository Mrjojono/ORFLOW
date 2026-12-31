import { memo } from "react";
import { Handle, Position, type NodeProps } from "@xyflow/react";
import type { NodeType } from "../../../types/pipeline";
import { NODE_TYPE_META } from "../../../types/pipeline";
import { Bot, Layers, Link2, Repeat } from "lucide-react";
import { cn } from "../../../lib/utils";
import { Status, StatusIcon } from "../../ui/status";
import NodeIcon, { NodeIconTile } from "./NodeIcons";

export interface FlowNodeData {
  label: string;
  nodeType: NodeType;
  instructions?: string;
  inputs?: string[];
  outputs?: string[];
  runStatus?: string;
  agent?: string;
  pipelineRef?: string;
  costUsd?: number;
  durationStr?: string;
  groupParentName?: string;
  groupParentType?: NodeType;
  /** Which side the parent-child synthetic edge connects to: "left" (default) or "right" */
  groupParentSide?: "left" | "right";
  hasIncoming?: boolean;
  hasOutgoing?: boolean;
  compact?: boolean;
  [key: string]: unknown;
}

/** A line under the header: agent, group, instructions… */
const row = "flex items-center gap-1.5 border-t border-border-subtle px-3 py-1.5 text-2xs text-muted";

const BaseNode = memo(function BaseNode({ data, selected }: NodeProps) {
  const nodeData = data as unknown as FlowNodeData;
  const nodeType = nodeData.nodeType;
  const meta = NODE_TYPE_META[nodeType];

  const runStatus = nodeData.runStatus;
  const compact = nodeData.compact === true;
  const isComment = nodeType === "comment";
  const isCode = nodeType === "shell" || nodeType === "git";
  const isGroupChild = !!nodeData.groupParentName;
  const parentSide = nodeData.groupParentSide ?? "left";
  const childOnLeft = isGroupChild && parentSide === "left";
  const childOnRight = isGroupChild && parentSide === "right";
  const hasIncoming = nodeData.hasIncoming === true;
  const hasOutgoing = nodeData.hasOutgoing === true;
  const childHandleClass = isGroupChild
    ? nodeData.groupParentType === "parallel" ? "af-handle-child-parallel" : "af-handle-child"
    : "";

  return (
    <div
      className={cn(
        "group rounded-lg border border-border bg-elevated",
        compact
          ? "min-w-[120px] max-w-[160px]"
          : isComment ? "min-w-[220px] max-w-[300px]" : "min-w-[180px] max-w-[240px]",
        isComment && "border-dashed bg-surface",
        runStatus === "Running" && "border-info",
        runStatus === "Failed" && "border-danger",
        selected && "border-ring bg-hover",
      )}
    >
      {/* Input handle — non-interactive for group children (connected implicitly via parent) */}
      {!isComment && (
        <>
          <Handle
            type="target"
            id="left"
            position={Position.Left}
            isConnectable={!isGroupChild}
            className={`af-handle ${childOnLeft ? childHandleClass : hasIncoming ? "af-handle-connected" : "af-handle-subtle"}`}
          />
          {/* Hidden source handle on left — used by synthetic edges when child is to the left */}
          <Handle
            type="source"
            id="left-out"
            position={Position.Left}
            isConnectable={false}
            className="af-handle-hidden"
          />
        </>
      )}

      {/* Compact: icon + name only */}
      {compact ? (
        <div className="flex items-center gap-1.5 px-2 py-1.5">
          <NodeIcon type={nodeType} className="size-3.5" />
          <div className="min-w-0 flex-1 truncate text-xs font-medium text-foreground">
            {nodeData.label}
          </div>
          {runStatus && <StatusIcon status={runStatus} className="size-3" />}
        </div>
      ) : (
        <>
          {/* Header */}
          <div className="flex items-center gap-2.5 px-3 py-2.5">
            <NodeIconTile type={nodeType} />
            <div className="min-w-0 flex-1">
              <div className="truncate text-xs font-semibold text-foreground">
                {nodeData.label}
              </div>
              <div className="text-2xs text-subtle">{meta.label}</div>
            </div>
          </div>

          {/* Agent */}
          {nodeData.agent && (
            <div className={row}>
              <Bot className="size-3 shrink-0 text-subtle" />
              <span className="truncate">{nodeData.agent}</span>
            </div>
          )}

          {/* Pipeline run by this step */}
          {nodeData.pipelineRef && (
            <div className={row}>
              <Link2 className="size-3 shrink-0 text-subtle" />
              <span className="truncate">{nodeData.pipelineRef}</span>
            </div>
          )}

          {/* Group this step belongs to (loop or parallel) */}
          {nodeData.groupParentName && (
            <div className={row}>
              {nodeData.groupParentType === "loop"
                ? <Repeat className="size-3 shrink-0 text-subtle" />
                : <Layers className="size-3 shrink-0 text-subtle" />}
              <span className="truncate">
                {nodeData.groupParentType === "loop"
                  ? `repeats in ${nodeData.groupParentName}`
                  : `runs in ${nodeData.groupParentName}`}
              </span>
            </div>
          )}

          {/* Instructions preview */}
          {nodeData.instructions && (
            <div className="border-t border-border-subtle px-3 py-1.5">
              <div className={cn("line-clamp-2 text-2xs break-words text-muted", isCode && "font-mono")}>
                {nodeData.instructions}
              </div>
            </div>
          )}

          {/* State of the run */}
          {runStatus && (
            <div className="flex items-center gap-2 border-t border-border-subtle px-3 py-1.5 text-2xs text-subtle">
              <Status status={runStatus} className="mr-auto text-2xs" />
              {nodeData.durationStr && <span className="tabular-nums">{nodeData.durationStr}</span>}
              {nodeData.costUsd != null && nodeData.costUsd > 0 && (
                <span className="font-medium text-secondary tabular-nums">
                  ${nodeData.costUsd < 0.01 ? nodeData.costUsd.toFixed(4) : nodeData.costUsd.toFixed(2)}
                </span>
              )}
            </div>
          )}
        </>
      )}

      {/* Output handle */}
      {!isComment && (
        <>
          <Handle
            type="source"
            id="right"
            position={Position.Right}
            className={`af-handle ${childOnRight ? childHandleClass : hasOutgoing ? "af-handle-connected" : "af-handle-subtle"}`}
          />
          {/* Hidden target handle on right — used by synthetic edges when child is to the left */}
          <Handle
            type="target"
            id="right-in"
            position={Position.Right}
            isConnectable={false}
            className="af-handle-hidden"
          />
        </>
      )}
    </div>
  );
});

export default BaseNode;
