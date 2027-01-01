import { useState } from "react";
import { Activity, CircleQuestionMark, Download, FolderKanban, History, PanelLeftClose, PanelLeftOpen, Plug, Search, Settings, Workflow, type LucideIcon } from "lucide-react";
import { useUIStore, type Page } from "../stores/uiStore";
import { useRunStore } from "../stores/runStore";
import { useUpdateStore } from "../stores/updateStore";
import { liveRuns } from "../lib/runs";
import { cn } from "../lib/utils";
import AboutModal from "./AboutModal";
import { StatusIcon } from "./ui/status";

const MODULES: { page: Page; label: string; icon: LucideIcon }[] = [
  { page: "studio", label: "Studio", icon: Workflow },
  { page: "monitor", label: "Monitor", icon: Activity },
  { page: "projects", label: "Projects", icon: FolderKanban },
  { page: "history", label: "History", icon: History },
  { page: "integrations", label: "Integrations", icon: Plug },
];

function Item({ icon: Icon, label, wide, current, onClick, children }: {
  icon: LucideIcon;
  label: string;
  wide: boolean;
  current?: boolean;
  onClick: () => void;
  children?: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={current ? "page" : undefined}
      aria-label={label}
      title={wide ? undefined : label}
      className={cn(
        "relative flex h-8 w-full items-center gap-2.5 rounded-md px-2 text-sm font-medium text-muted transition-colors duration-100 hover:bg-hover hover:text-foreground",
        !wide && "justify-center px-0",
        current && "bg-hover text-foreground",
      )}
    >
      <Icon className="size-4 shrink-0" />
      {wide && <span className="min-w-0 flex-1 truncate text-left">{label}</span>}
      {children}
    </button>
  );
}

/** What needs attention, wherever the user is. */
function MonitorSign({ wide }: { wide: boolean }) {
  const count = useRunStore((s) => liveRuns(s.runs).filter((r) => r.state.status !== "queued").length);
  const waiting = useRunStore((s) => liveRuns(s.runs).reduce((sum, r) => sum + r.questions.length, 0));
  const place = wide ? "" : "absolute top-0.5 right-0.5";
  if (waiting > 0) {
    return (
      <span aria-label={`${waiting} waiting for your answer`} className={cn("flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-2xs leading-none text-primary-foreground tabular-nums", place)}>
        {waiting}
      </span>
    );
  }
  if (count === 0) return null;
  return (
    <span aria-label={`${count} running`} className={cn("flex items-center gap-1 text-2xs text-subtle tabular-nums", place)}>
      {count > 1 && wide && count}
      <StatusIcon status="running" className="size-3" />
    </span>
  );
}

/** A new version, for as long as it is not installed. The welcome screen announces it too. */
function UpdateItem({ wide }: { wide: boolean }) {
  const isFound = useUpdateStore((s) => !!s.found);
  const step = useUpdateStore((s) => s.step);
  const percent = useUpdateStore((s) => s.percent);
  const setOpen = useUpdateStore((s) => s.setOpen);
  if (!isFound) return null;
  return (
    <Item icon={Download} label={step === "installed" ? "Restart to update" : "Update"} wide={wide} onClick={() => setOpen(true)}>
      {step === "downloading" && percent !== null && wide
        ? <span className="text-2xs text-subtle tabular-nums">{percent}%</span>
        : <span aria-hidden className={cn("size-1.5 rounded-full bg-info", !wide && "absolute top-1 right-1")} />}
    </Item>
  );
}

export default function Sidebar() {
  const page = useUIStore((s) => s.page);
  const goTo = useUIStore((s) => s.goTo);
  const wide = useUIStore((s) => s.sidebarOpen);
  const toggle = useUIStore((s) => s.toggleSidebar);
  const setCommandsOpen = useUIStore((s) => s.setCommandsOpen);
  const [aboutOpen, setAboutOpen] = useState(false);

  return (
    <nav aria-label="Main" className={cn("nokey flex shrink-0 flex-col gap-0.5 border-r border-border bg-surface p-2", wide ? "w-44" : "w-[49px]")}>
      <Item icon={Search} label="Search" wide={wide} onClick={() => setCommandsOpen(true)}>
        {wide && <kbd className="font-sans text-2xs font-normal text-subtle">Ctrl K</kbd>}
      </Item>
      <div className="my-1.5 h-px shrink-0 bg-border-subtle" />
      {MODULES.map(({ page: target, label, icon }) => (
        <Item key={target} icon={icon} label={label} wide={wide} current={page === target} onClick={() => goTo(target)}>
          {target === "monitor" && <MonitorSign wide={wide} />}
        </Item>
      ))}
      <div className="flex-1" />
      <UpdateItem wide={wide} />
      <Item icon={Settings} label="Settings" wide={wide} current={page === "settings"} onClick={() => goTo("settings")} />
      <Item icon={CircleQuestionMark} label="About" wide={wide} onClick={() => setAboutOpen(true)} />
      <Item icon={wide ? PanelLeftClose : PanelLeftOpen} label={wide ? "Collapse" : "Expand"} wide={wide} onClick={toggle} />
      <AboutModal open={aboutOpen} onClose={() => setAboutOpen(false)} />
    </nav>
  );
}
