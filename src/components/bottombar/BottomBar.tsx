import type { ReactNode } from "react";
import { Bot, Circle, SlidersHorizontal, SquarePlay, TriangleAlert, type LucideIcon } from "lucide-react";
import { useUIStore } from "../../stores/uiStore";
import { useAgentStore } from "../../stores/agentStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useStudioStatus } from "../../hooks/useStudioRun";
import { useErrorLogStore } from "../../stores/errorLogStore";
import { Button } from "../ui/button";
import { StatusIcon } from "../ui/status";

const RUN_LABELS: Record<string, string> = { queued: "Waiting", running: "Running", paused: "Paused" };

function formatZoom(zoom: number): string {
  return `${Math.round(zoom * 100)}%`;
}

function Toggle({ icon: Icon, count, shown, onToggle, disabled, children }: {
  icon: LucideIcon | null;
  count?: number;
  shown: boolean;
  onToggle: () => void;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <Button variant="ghost" size="xs" aria-pressed={shown} disabled={disabled} onClick={onToggle}>
      {Icon && <Icon />}
      {children}
      {!!count && <span className="font-normal text-subtle tabular-nums">{count}</span>}
    </Button>
  );
}

export default function BottomBar() {
  const agents = useAgentStore((s) => s.agents);
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const dirty = usePipelineStore((s) => s.dirty);
  const status = useStudioStatus();
  const zoomLevel = useUIStore((s) => s.zoomLevel);
  const panel = useUIStore((s) => (s.panelOpen ? s.panelView : null));
  const dock = useUIStore((s) => (s.dockOpen ? s.dockView : null));
  const togglePanel = useUIStore((s) => s.togglePanel);
  const toggleDock = useUIStore((s) => s.toggleDock);
  const unreadErrors = useErrorLogStore((s) => s.unreadCount);

  return (
    <div className="nokey flex h-9 items-center justify-between gap-4 border-t border-border bg-surface px-2">
      {/* Left: Panel toggles */}
      <div className="flex items-center gap-0.5">
        <Toggle icon={status ? null : SquarePlay} shown={dock === "liveLog"} onToggle={() => toggleDock("liveLog")}>
          {status && <StatusIcon status={status} className="size-3" />}
          {status ? RUN_LABELS[status] : "Output"}
        </Toggle>
        <Toggle icon={Bot} count={agents.length} shown={panel === "library" || panel === "editor"} onToggle={() => togglePanel("library")}>Agents</Toggle>
        <Toggle icon={SlidersHorizontal} disabled={!currentPipeline} shown={panel === "pipelineSettings"} onToggle={() => togglePanel("pipelineSettings")}>Variables</Toggle>
        <Toggle icon={TriangleAlert} shown={dock === "errorLog"} onToggle={() => toggleDock("errorLog")}>
          Errors
          {unreadErrors > 0 && (
            <span className="flex h-4 min-w-4 items-center justify-center rounded-full bg-danger-solid px-1 text-2xs leading-none text-primary-foreground tabular-nums">
              {unreadErrors}
            </span>
          )}
        </Toggle>
      </div>

      <div className="flex items-center gap-3 pr-2 text-2xs text-subtle tabular-nums">
        {currentPipeline && (
          <>
            {dirty && (
              <span className="flex items-center gap-1.5 text-muted">
                <Circle className="size-1.5 fill-warning text-warning" />
                unsaved
              </span>
            )}
            <span>{currentPipeline.nodes.length} nodes</span>
            <span>{currentPipeline.edges.length} {currentPipeline.edges.length === 1 ? "edge" : "edges"}</span>
            <span className="h-3 w-px bg-border" />
          </>
        )}
        <span>{formatZoom(zoomLevel)}</span>
      </div>
    </div>
  );
}
