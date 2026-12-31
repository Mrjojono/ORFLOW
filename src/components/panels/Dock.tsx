import { useUIStore, type DockView } from "../../stores/uiStore";
import { usePanelSize } from "../../hooks/usePanelSize";
import ErrorBoundary from "../ErrorBoundary";
import { CloseButton } from "../ui/button";
import { Resizer } from "../ui/resizer";
import { Tabs } from "../ui/tabs";
import ErrorLog from "./ErrorLog";
import LiveLog from "./LiveLog";

const VIEWS: { value: DockView; label: string }[] = [
  { value: "liveLog", label: "Output" },
  { value: "errorLog", label: "Errors" },
];

/** Below the canvas: what happens, readable next to the settings of a step. */
export default function Dock() {
  const view = useUIStore((s) => (s.dockOpen ? s.dockView : null));
  const openDock = useUIStore((s) => s.openDock);
  const closeDock = useUIStore((s) => s.closeDock);
  const height = usePanelSize("dock", { initial: 280, min: 140, max: 900 });

  if (!view) return null;
  return (
    <section aria-label="Run output" style={{ height: height.size }} className="nokey relative flex max-h-[75%] shrink-0 flex-col border-t border-border bg-surface">
      <Resizer edge="top" label="Output height" {...height} />
      <div className="relative shrink-0">
        <Tabs<DockView> aria-label="Output" value={view} onValueChange={openDock} items={VIEWS} />
        <CloseButton size="icon-xs" onClick={closeDock} className="absolute inset-y-0 right-1.5 my-auto" />
      </div>
      <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        <ErrorBoundary key={view}>{view === "liveLog" ? <LiveLog /> : <ErrorLog />}</ErrorBoundary>
      </div>
    </section>
  );
}
