import { useUIStore } from "../../stores/uiStore";
import ErrorBoundary from "../ErrorBoundary";
import { CloseButton } from "../ui/button";
import { cn } from "../../lib/utils";
import AgentLibrary from "./AgentLibrary";
import AgentEditor from "./AgentEditor";
import Settings from "./Settings";
import NodeConfig from "./NodeConfig";
import EdgeConfig from "./EdgeConfig";
import PipelineSettings from "./PipelineSettings";
import LiveLog from "./LiveLog";
import RunHistory from "./RunHistory";
import CostDashboard from "./CostDashboard";
import ErrorLog from "./ErrorLog";

export default function SidePanel() {
  const panelView = useUIStore((s) => s.panelView);
  const panelOpen = useUIStore((s) => s.panelOpen);
  const closePanel = useUIStore((s) => s.closePanel);

  const title = {
    library: "Agent Library",
    editor: "Agent Editor",
    settings: "Settings",
    nodeConfig: "Node Config",
    edgeConfig: "Edge Config",
    pipelineSettings: "Pipeline Settings",
    liveLog: "Run Output",
    runHistory: "Run History",
    costDashboard: "Usage Stats",
    errorLog: "Error Log",
  }[panelView ?? "library"];

  return (
    <aside
      aria-label={panelOpen ? title : undefined}
      className={cn(
        "nokey absolute top-0 right-0 h-full border-border bg-surface transition-[width] duration-200",
        panelOpen ? "w-100 border-l" : "w-0 overflow-hidden",
      )}
    >
      {panelOpen && (
        <div className="flex h-full flex-col">
          <div className="flex h-12 shrink-0 items-center justify-between border-b border-border pr-2.5 pl-4">
            <h2 className="text-sm font-semibold text-foreground">{title}</h2>
            <CloseButton onClick={closePanel} />
          </div>

          <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
            <ErrorBoundary>
              {panelView === "library" && <AgentLibrary />}
              {panelView === "editor" && <AgentEditor />}
              {panelView === "settings" && <Settings />}
              {panelView === "nodeConfig" && <NodeConfig />}
              {panelView === "edgeConfig" && <EdgeConfig />}
              {panelView === "pipelineSettings" && <PipelineSettings />}
              {panelView === "liveLog" && <LiveLog />}
              {panelView === "runHistory" && <RunHistory />}
              {panelView === "costDashboard" && <CostDashboard />}
              {panelView === "errorLog" && <ErrorLog />}
            </ErrorBoundary>
          </div>
        </div>
      )}
    </aside>
  );
}
