import type { ReactNode } from "react";
import { Bot, ChartColumn, Circle, History, SlidersHorizontal, SquarePlay, TriangleAlert, type LucideIcon } from "lucide-react";
import { useUIStore, type PanelView } from "../../stores/uiStore";
import { useAgentStore } from "../../stores/agentStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useRunStore } from "../../stores/runStore";
import { useErrorLogStore } from "../../stores/errorLogStore";
import { Button } from "../ui/button";
import { StatusIcon } from "../ui/status";

function formatZoom(zoom: number): string {
  return `${Math.round(zoom * 100)}%`;
}

function PanelToggle({ view, icon: Icon, count, disabled, children }: {
  view: PanelView;
  icon: LucideIcon | null;
  count?: number;
  disabled?: boolean;
  children: ReactNode;
}) {
  const togglePanel = useUIStore((s) => s.togglePanel);
  const shown = useUIStore((s) => s.panelOpen && s.panelView === view);
  return (
    <Button variant="ghost" size="xs" aria-pressed={shown} disabled={disabled} onClick={() => togglePanel(view)}>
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
  const running = useRunStore((s) => s.running);
  const runHistory = useRunStore((s) => s.runHistory);
  const zoomLevel = useUIStore((s) => s.zoomLevel);
  const unreadErrors = useErrorLogStore((s) => s.unreadCount);

  return (
    <div className="nokey flex h-9 items-center justify-between gap-4 border-t border-border bg-surface px-2">
      {/* Left: Panel toggles */}
      <div className="flex items-center gap-0.5">
        <PanelToggle view="library" icon={Bot} count={agents.length}>Agents</PanelToggle>
        <PanelToggle view="liveLog" icon={running ? null : SquarePlay}>
          {running && <StatusIcon status="running" className="size-3" />}
          {running ? "Running" : "Output"}
        </PanelToggle>
        <PanelToggle view="runHistory" icon={History} count={runHistory.length}>History</PanelToggle>
        <PanelToggle view="costDashboard" icon={ChartColumn}>Usage</PanelToggle>
        <PanelToggle view="pipelineSettings" icon={SlidersHorizontal} disabled={!currentPipeline}>Variables</PanelToggle>
        <PanelToggle view="errorLog" icon={TriangleAlert}>
          Errors
          {unreadErrors > 0 && (
            <span className="flex h-4 min-w-4 items-center justify-center rounded-full bg-danger-solid px-1 text-2xs leading-none text-primary-foreground tabular-nums">
              {unreadErrors}
            </span>
          )}
        </PanelToggle>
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
            <span>{currentPipeline.edges.length} edges</span>
            <span className="h-3 w-px bg-border" />
          </>
        )}
        <span>{formatZoom(zoomLevel)}</span>
      </div>
    </div>
  );
}
