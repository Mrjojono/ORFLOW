import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { Activity, CirclePause, Folder, FolderKanban, FileText, FolderPlus, ShieldCheck, History, ListTodo, Maximize, MessageSquare, Play, Plug, Save, Settings, SlidersHorizontal, Square, SquarePlay, Workflow, type LucideIcon } from "lucide-react";
import { useUIStore, type Page } from "../stores/uiStore";
import { usePipelineStore } from "../stores/pipelineStore";
import { useProjectStore } from "../stores/projectStore";
import { studioRun, useStudioRunning, useStudioStatus } from "../hooks/useStudioRun";
import { chooseProject, openPipelineInStudio, pause, saveCurrent, switchProject } from "../lib/actions";
import { requestRun } from "../lib/requestRun";
import { canRunPart, PARTS } from "../lib/runPart";
import { search } from "../lib/search";
import { cn } from "../lib/utils";
import { dialogBox, dialogOverlay } from "./ui/dialog";

interface Command {
  group: string;
  label: string;
  icon: LucideIcon;
  /** Shown on the right: shortcut or path. */
  note?: string;
  run: () => void;
}

const PAGES: [Page, string, LucideIcon][] = [
  ["studio", "Studio", Workflow],
  ["monitor", "Monitor", Activity],
  ["projects", "Projects", FolderKanban],
  ["history", "History", History],
  ["integrations", "Integrations", Plug],
  ["settings", "Settings", Settings],
];

function useCommands(): Command[] {
  const { goTo, showProject, openPanel, openDock, triggerFitView } = useUIStore.getState();
  const pipelines = usePipelineStore((s) => s.pipelines);
  const open = usePipelineStore((s) => s.currentPipeline !== null);
  const dirty = usePipelineStore((s) => s.dirty);
  const recent = useProjectStore((s) => s.recentProjects);
  const project = useProjectStore((s) => s.currentProject?.path);
  const running = useStudioRunning();
  const status = useStudioStatus();
  const step = usePipelineStore((s) => {
    const node = s.currentPipeline?.nodes.find((n) => n.id === s.selectedNodeId);
    return node && s.currentPipeline && canRunPart(s.currentPipeline, node) ? node : null;
  });

  const actions: (Command | false)[] = [
    running && status !== "queued" && { group: "Actions", label: status === "paused" ? "Continue this run" : "Pause this run", icon: CirclePause, run: () => { const run = studioRun(); if (run) void pause(run.state.run_id, status !== "paused"); } },
    ...(!running && step ? PARTS.map(({ extent, label }) => ({ group: "Actions", label: `Run ${label[0].toLowerCase()}${label.slice(1)}: ${step.name}`, icon: Play, run: () => { goTo("studio"); void requestRun({ extent, step: step.id }); } })) : []),
    running && { group: "Actions", label: "Stop this pipeline", icon: Square, run: () => void requestRun() },
    !running && open && { group: "Actions", label: "Run this pipeline", icon: Play, note: "Ctrl R", run: () => { goTo("studio"); void requestRun(); } },
    open && dirty && { group: "Actions", label: "Save", icon: Save, note: "Ctrl S", run: () => void saveCurrent() },
    open && { group: "Actions", label: "Show the output", icon: SquarePlay, run: () => openDock("liveLog") },
    open && { group: "Actions", label: "Variables and settings of this pipeline", icon: SlidersHorizontal, run: () => openPanel("pipelineSettings") },
    open && { group: "Actions", label: "Zoom to fit", icon: Maximize, note: "Space", run: () => { goTo("studio"); triggerFitView(); } },
  ];
  return [
    ...actions.filter((a) => a !== false),
    ...pipelines.map((p) => ({ group: "Pipelines", label: p.name, icon: Workflow, run: () => void openPipelineInStudio(p.path) })),
    ...PAGES.map(([page, label, icon]) => ({ group: "Go to", label, icon, run: () => goTo(page) })),
    ...recent.filter((p) => p.path !== project).map((p) => ({ group: "Projects", label: p.name, icon: Folder, note: p.path, run: () => void switchProject(p.path) })),
    { group: "Projects", label: "Tasks of this project", icon: ListTodo, run: () => showProject("tasks") },
    { group: "Projects", label: "Feedback of users", icon: MessageSquare, run: () => showProject("feedback") },
    { group: "Projects", label: "Instructions and documents of this project", icon: FileText, run: () => showProject("context") },
    { group: "Projects", label: "Secrets and rules of this project", icon: ShieldCheck, run: () => showProject("access") },
    { group: "Projects", label: "Open a folder", icon: FolderPlus, run: () => void chooseProject() },
  ];
}

function Commands({ close }: { close: () => void }) {
  const all = useCommands();
  const [typed, setTyped] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const found = search(all, typed, (c) => `${c.group} ${c.label}`);
  const current = Math.min(at, found.length - 1);

  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [current, typed]);

  const run = (command: Command | undefined) => {
    if (!command) return;
    close();
    command.run();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step && found.length) {
      e.preventDefault();
      setAt((current + step + found.length) % found.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(found[current]);
    }
  };

  return (
    <>
      <input
        autoFocus
        role="combobox"
        aria-expanded
        aria-controls={id}
        aria-activedescendant={found.length ? `${id}-${current}` : undefined}
        aria-label="Search"
        value={typed}
        onChange={(e) => { setTyped(e.target.value); setAt(0); }}
        onKeyDown={onKeyDown}
        placeholder="Search a pipeline, a page or an action…"
        className="h-11 w-full shrink-0 border-b border-border bg-transparent px-4 text-sm text-foreground outline-none placeholder:text-subtle"
      />
      <div ref={list} id={id} role="listbox" aria-label="Results" className="max-h-80 overflow-y-auto p-1.5">
        {found.map((c, i) => (
          <div key={`${c.group} ${c.label} ${c.note ?? ""} ${i}`}>
            {c.group !== found[i - 1]?.group && <div className="px-2 pt-2 pb-1 text-2xs font-medium text-subtle">{c.group}</div>}
            <div
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === current}
              onPointerMove={() => i !== current && setAt(i)}
              onClick={() => run(c)}
              className={cn("flex h-8 cursor-pointer items-center gap-2.5 rounded-md px-2 text-sm text-secondary", i === current && "bg-hover text-foreground")}
            >
              <c.icon className="size-4 shrink-0 text-subtle" />
              <span className="min-w-0 shrink-0 truncate">{c.label}</span>
              {c.note && <span className="ml-auto min-w-0 truncate text-2xs text-subtle">{c.note}</span>}
            </div>
          </div>
        ))}
        {found.length === 0 && <p className="px-2 py-6 text-center text-sm text-subtle">Nothing found</p>}
      </div>
    </>
  );
}

/** Ctrl+K: go anywhere, do anything, without the mouse. */
export default function CommandPalette() {
  const open = useUIStore((s) => s.commandsOpen);
  const setOpen = useUIStore((s) => s.setCommandsOpen);
  return (
    <DialogPrimitive.Root open={open} onOpenChange={setOpen}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={dialogOverlay} />
        <DialogPrimitive.Content aria-describedby={undefined} className={cn(dialogBox, "top-24 max-w-xl translate-y-0")}>
          <DialogPrimitive.Title className="sr-only">Search</DialogPrimitive.Title>
          <Commands close={() => setOpen(false)} />
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
