import { useRef, useState, type DragEvent } from "react";
import type { NodeType } from "../../types/pipeline";
import { NODE_TYPE_META } from "../../types/pipeline";
import { useSettingsStore } from "../../stores/settingsStore";
import { AlignHorizontalDistributeCenter, ChevronRight } from "lucide-react";
import { cn } from "../../lib/utils";
import NodeIcon, { NodeIconTile } from "./nodes/NodeIcons";

const allNodeTypes: NodeType[] = [
  "ai-task",
  "shell",
  "git",
  "parallel",
  "loop",
  "approval-gate",
  "sub-pipeline",
  "comment",
];

/** One line of the palette. Its label only shows once the palette is open. */
const item = "flex w-full items-center rounded-md px-2 py-1.5 text-xs text-muted transition-colors duration-150 hover:bg-hover hover:text-foreground";
const reveal = "overflow-hidden whitespace-nowrap transition-all duration-200 ease-in-out";

interface NodePaletteProps {
  onAutoLayout?: () => void;
}

export default function NodePalette({ onAutoLayout }: NodePaletteProps) {
  const previewRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const [expanded, setExpanded] = useState(false);
  const [advancedExpanded, setAdvancedExpanded] = useState(false);
  const mode = useSettingsStore((s) => s.local.mode);
  const isSimple = mode === "simple";

  const basicTypes = allNodeTypes.filter((t) => !NODE_TYPE_META[t].isAdvanced);
  const advancedTypes = allNodeTypes.filter((t) => NODE_TYPE_META[t].isAdvanced);
  const visibleTypes = isSimple ? basicTypes : allNodeTypes;

  const onDragStart = (event: DragEvent, nodeType: NodeType) => {
    event.dataTransfer.setData("application/agentflow-node", nodeType);
    event.dataTransfer.effectAllowed = "move";

    const preview = previewRefs.current[nodeType];
    if (preview) {
      event.dataTransfer.setDragImage(preview, 90, 25);
    }
  };

  const getLabel = (type: NodeType) => {
    const meta = NODE_TYPE_META[type];
    return isSimple ? meta.friendlyLabel : meta.label;
  };

  const renderNodeItem = (type: NodeType) => {
    const meta = NODE_TYPE_META[type];
    return (
      <div
        key={type}
        draggable
        onDragStart={(e) => onDragStart(e, type)}
        className={cn(item, "group/item cursor-grab active:cursor-grabbing")}
        title={`Drag to add ${getLabel(type)}`}
      >
        <NodeIcon type={type} />
        <div className={cn(reveal, expanded ? "ml-2 max-w-[260px]" : "ml-0 max-w-0")}>
          {getLabel(type)}
          {isSimple && expanded && (
            <div className="hidden text-2xs text-subtle group-hover/item:block">{meta.description}</div>
          )}
        </div>
      </div>
    );
  };

  return (
    <>
      {/* Off-screen drag preview elements (styled like actual nodes) */}
      <div style={{ position: "fixed", left: -10000, top: -10000, pointerEvents: "none" }}>
        {allNodeTypes.map((type) => (
          <div
            key={type}
            ref={(el) => { previewRefs.current[type] = el; }}
            className="flex w-45 items-center gap-2.5 rounded-lg border border-border bg-elevated px-3 py-2"
          >
            <NodeIconTile type={type} />
            <span className="text-xs font-semibold text-foreground">{getLabel(type)}</span>
          </div>
        ))}
      </div>

      {/* Visible palette */}
      <div
        className="absolute bottom-3 left-3 z-10 overflow-hidden rounded-lg border border-border bg-elevated p-1"
        onMouseEnter={() => setExpanded(true)}
        onMouseLeave={() => { setExpanded(false); setAdvancedExpanded(false); }}
      >
        <div className="flex flex-col gap-0.5">
          {visibleTypes.map(renderNodeItem)}

          {/* Advanced nodes section in simple mode */}
          {isSimple && expanded && (
            <>
              <div className="-mx-1 my-1 h-px bg-border-subtle" />
              <button onClick={() => setAdvancedExpanded(!advancedExpanded)} aria-expanded={advancedExpanded} className={cn(item, "whitespace-nowrap")}>
                <ChevronRight className={cn("mr-2 size-4 shrink-0 text-subtle transition-transform duration-200", advancedExpanded && "rotate-90")} />
                Advanced Nodes
              </button>
              {advancedExpanded && advancedTypes.map(renderNodeItem)}
            </>
          )}
        </div>
        {onAutoLayout && (
          <>
            <div className="-mx-1 my-1 h-px bg-border-subtle" />
            <button onClick={onAutoLayout} className={item} title="Auto-arrange nodes (left-to-right)">
              <AlignHorizontalDistributeCenter className="size-4 shrink-0 text-subtle" strokeWidth={1.75} />
              <span className={cn(reveal, expanded ? "ml-2 max-w-[120px]" : "ml-0 max-w-0")}>
                Auto Layout
              </span>
            </button>
          </>
        )}
      </div>
    </>
  );
}
