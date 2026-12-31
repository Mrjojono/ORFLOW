import { useRef, useState, type DragEvent } from "react";
import { nodeTypes, type NodeType } from "../../lib/nodeTypes";
import { useSettingsStore } from "../../stores/settingsStore";
import { AlignHorizontalDistributeCenter, ChevronRight } from "lucide-react";
import { cn } from "../../lib/utils";
import NodeIcon, { NodeIconTile } from "./nodes/NodeIcons";

/** One line of the palette. Its label only shows once the palette is open. */
const item = "flex w-full items-center rounded-md px-2 py-1.5 text-xs text-muted transition-colors duration-150 hover:bg-hover hover:text-foreground";
const reveal = "overflow-hidden whitespace-nowrap transition-all duration-200 ease-in-out";

interface NodePaletteProps {
  /** Clicked, or chosen with the keyboard, instead of dragged. */
  onAdd: (type: string) => void;
  onAutoLayout?: () => void;
}

export default function NodePalette({ onAdd, onAutoLayout }: NodePaletteProps) {
  const previewRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const [expanded, setExpanded] = useState(false);
  const [advancedExpanded, setAdvancedExpanded] = useState(false);
  const mode = useSettingsStore((s) => s.local.mode);
  const isSimple = mode === "simple";

  const allTypes = nodeTypes();
  const advancedTypes = allTypes.filter((t) => t.advanced);
  const visibleTypes = isSimple ? allTypes.filter((t) => !t.advanced) : allTypes;

  const onDragStart = (event: DragEvent, { type }: NodeType) => {
    event.dataTransfer.setData("application/agentflow-node", type);
    event.dataTransfer.effectAllowed = "move";

    const preview = previewRefs.current[type];
    if (preview) {
      event.dataTransfer.setDragImage(preview, 90, 25);
    }
  };

  const getLabel = (kind: NodeType) => (isSimple ? kind.friendly_label : kind.label);

  const renderNodeItem = (kind: NodeType) => {
    return (
      <div
        key={kind.type}
        draggable
        role="button"
        tabIndex={0}
        aria-label={`Add ${getLabel(kind)}`}
        onClick={() => onAdd(kind.type)}
        onKeyDown={(e) => {
          if (e.key !== "Enter" && e.key !== " ") return;
          e.preventDefault();
          onAdd(kind.type);
        }}
        onDragStart={(e) => onDragStart(e, kind)}
        className={cn(item, "group/item cursor-grab active:cursor-grabbing")}
        title={`Drag to add ${getLabel(kind)}, or click`}
      >
        <NodeIcon type={kind.type} />
        <div className={cn(reveal, expanded ? "ml-2 max-w-[260px]" : "ml-0 max-w-0")}>
          {getLabel(kind)}
          {isSimple && expanded && (
            <div className="hidden text-2xs text-subtle group-hover/item:block">{kind.friendly_description}</div>
          )}
        </div>
      </div>
    );
  };

  return (
    <>
      {/* Off-screen drag preview elements (styled like actual nodes) */}
      <div style={{ position: "fixed", left: -10000, top: -10000, pointerEvents: "none" }}>
        {allTypes.map((kind) => (
          <div
            key={kind.type}
            ref={(el) => { previewRefs.current[kind.type] = el; }}
            className="flex w-45 items-center gap-2.5 rounded-lg border border-border bg-elevated px-3 py-2"
          >
            <NodeIconTile type={kind.type} />
            <span className="text-xs font-semibold text-foreground">{getLabel(kind)}</span>
          </div>
        ))}
      </div>

      {/* Visible palette */}
      <div
        className="absolute bottom-3 left-3 z-10 max-h-[calc(100%-1.5rem)] overflow-x-hidden overflow-y-auto rounded-lg border border-border bg-elevated p-1"
        onMouseEnter={() => setExpanded(true)}
        onMouseLeave={() => { setExpanded(false); setAdvancedExpanded(false); }}
        onFocus={(e) => { if (e.target.matches(":focus-visible")) setExpanded(true); }}
        onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) { setExpanded(false); setAdvancedExpanded(false); } }}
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
