import { useUIStore } from "../../stores/uiStore";
import { usePanelSize } from "../../hooks/usePanelSize";
import ErrorBoundary from "../ErrorBoundary";
import { CloseButton } from "../ui/button";
import { Resizer } from "../ui/resizer";
import AgentLibrary from "./AgentLibrary";
import AgentEditor from "./AgentEditor";
import NodeConfig from "./NodeConfig";
import EdgeConfig from "./EdgeConfig";
import PipelineSettings from "./PipelineSettings";

const VIEWS = {
  library: { title: "Agent Library", Content: AgentLibrary },
  editor: { title: "Agent Editor", Content: AgentEditor },
  nodeConfig: { title: "Node Config", Content: NodeConfig },
  edgeConfig: { title: "Edge Config", Content: EdgeConfig },
  pipelineSettings: { title: "Pipeline Settings", Content: PipelineSettings },
};

/** On the right of the canvas: the settings of what is selected. */
export default function SidePanel() {
  const view = useUIStore((s) => (s.panelOpen ? s.panelView : null));
  const closePanel = useUIStore((s) => s.closePanel);
  const width = usePanelSize("panel", { initial: 384, min: 320, max: 800 });

  if (!view) return null;
  const { title, Content } = VIEWS[view];
  return (
    <aside aria-label={title} style={{ width: width.size }} className="nokey relative max-w-[65%] shrink-0 border-l border-border bg-surface">
      <Resizer edge="left" label="Panel width" {...width} />
      <div className="flex h-full flex-col">
        <div className="flex h-10 shrink-0 items-center justify-between border-b border-border pr-1.5 pl-4">
          <h2 className="text-sm font-semibold text-foreground">{title}</h2>
          <CloseButton onClick={closePanel} />
        </div>
        <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
          <ErrorBoundary key={view}><Content /></ErrorBoundary>
        </div>
      </div>
    </aside>
  );
}
