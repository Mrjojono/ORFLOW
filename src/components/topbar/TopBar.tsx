import { useState, useEffect } from "react";
import { useProjectStore } from "../../stores/projectStore";
import { flushDraft, usePipelineStore } from "../../stores/pipelineStore";
import { useRunStore } from "../../stores/runStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { useUIStore } from "../../stores/uiStore";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check, ChevronsUpDown, CircleQuestionMark, Folder, FolderPlus, FolderX, Lock, Play, Redo2, Settings as SettingsIcon, Sparkles, Square, Undo2,
} from "lucide-react";
import { requestRun } from "../../lib/requestRun";
import { logError, addToast } from "../../lib/errorReporter";
import { Button } from "../ui/button";
import { Menu, MenuContent, MenuItem, MenuLabel, MenuSeparator, MenuTrigger } from "../ui/menu";
import { Segmented } from "../ui/tabs";
import PipelineSelector from "./PipelineSelector";
import AboutModal from "../AboutModal";
import InputPrompt from "../modals/InputPrompt";
import GeneratePrompt from "../modals/GeneratePrompt";
import DiffModal from "../modals/DiffModal";
import SetupWizard from "../modals/SetupWizard";

export default function TopBar() {
  const currentProject = useProjectStore((s) => s.currentProject);
  const recentProjects = useProjectStore((s) => s.recentProjects);
  const openProject = useProjectStore((s) => s.openProject);
  const ensureTrusted = useProjectStore((s) => s.ensureTrusted);
  const closeProject = useProjectStore((s) => s.closeProject);
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const dirty = usePipelineStore((s) => s.dirty);
  const savePipeline = usePipelineStore((s) => s.savePipeline);
  const undo = usePipelineStore((s) => s.undo);
  const redo = usePipelineStore((s) => s.redo);
  const canUndo = usePipelineStore((s) => s.canUndo);
  const canRedo = usePipelineStore((s) => s.canRedo);
  const running = useRunStore((s) => s.running);
  const startRun = useRunStore((s) => s.startRun);
  const settings = useSettingsStore((s) => s.settings);
  const mode = useSettingsStore((s) => s.local.mode);
  const setModeRaw = useSettingsStore((s) => s.setMode);

  const handleModeSwitch = (newMode: "simple" | "advanced") => {
    flushDraft();
    if (newMode === "simple" && currentPipeline) {
      const hasAdvancedSyntax = currentPipeline.nodes.some((n) =>
        /\{output\.\w+\}|\$[A-Z_]+/.test(n.instructions),
      );
      if (hasAdvancedSyntax) {
        addToast(
          "Some steps use advanced syntax. They'll still work, but switch to Advanced Mode to edit them.",
          "warning",
        );
      }
    }
    setModeRaw(newMode);
  };
  const togglePanel = useUIStore((s) => s.togglePanel);
  const openPanel = useUIStore((s) => s.openPanel);
  const [aboutOpen, setAboutOpen] = useState(false);
  const runDialog = useUIStore((s) => s.runDialog);
  const askToRun = useUIStore((s) => s.askToRun);
  const [generateOpen, setGenerateOpen] = useState(false);
  const [diffOpen, setDiffOpen] = useState(false);
  const savedPipeline = usePipelineStore((s) => s.savedPipeline);
  const createPipeline = usePipelineStore((s) => s.createPipeline);

  const switchTo = async (path: string) => {
    try {
      await openProject(path);
    } catch (e) {
      logError(`Failed to open project: ${e}`, "TopBar");
      addToast(`Failed to open project: ${e}`);
    }
  };

  const handleOpenProject = async () => {
    const selected = await open({ directory: true, multiple: false });
    if (selected) await switchTo(selected as string);
  };

  const handleSave = async () => {
    if (!currentProject || !currentPipeline) return;
    try {
      await savePipeline();
    } catch (e) {
      logError(`Save failed: ${e}`, "TopBar");
      addToast(`Save failed: ${e}`);
    }
  };

  const doRun = async (inputs: Record<string, string>) => {
    if (!currentPipeline || !currentProject) return;
    askToRun(null);
    openPanel("liveLog");
    try {
      await startRun(
        currentPipeline,
        inputs,
        settings.claude_cli_path || "claude",
        currentProject.path,
      );
    } catch (e) {
      logError(`Run failed: ${e}`, "TopBar");
      addToast(`Run failed: ${e}`);
    }
  };

  // Ctrl+S / Cmd+S save shortcut
  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        handleSave();
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [currentProject, currentPipeline, savePipeline]);

  return (
    <div className="nokey flex h-12 items-center justify-between gap-3 border-b border-border bg-surface px-3">
      {/* Left: project */}
      <Menu>
        <MenuTrigger asChild>
          <Button variant="ghost" className="min-w-0 shrink text-foreground" aria-label={`Project: ${currentProject?.name ?? "none"}`}>
            <Folder className="text-subtle" />
            <span className="max-w-[180px] truncate">{currentProject?.name ?? "AgentFlow"}</span>
            <ChevronsUpDown className="!size-3.5 text-subtle" />
          </Button>
        </MenuTrigger>
        <MenuContent className="w-72">
          <MenuItem onSelect={() => void handleOpenProject()}>
            <FolderPlus />
            Open Another Project...
          </MenuItem>
          {recentProjects.length > 0 && (
            <>
              <MenuSeparator />
              <MenuLabel>Recent</MenuLabel>
              {recentProjects.map((p) => (
                <MenuItem key={p.path} onSelect={() => void switchTo(p.path)} className="h-auto py-1.5">
                  <div className="min-w-0 flex-1">
                    <div className="truncate">{p.name}</div>
                    <div className="truncate text-2xs text-subtle">{p.path}</div>
                  </div>
                  {p.path === currentProject?.path && <Check />}
                </MenuItem>
              ))}
            </>
          )}
          {currentProject && (
            <>
              <MenuSeparator />
              <MenuItem onSelect={() => void closeProject()}>
                <FolderX />
                Close Project
              </MenuItem>
            </>
          )}
        </MenuContent>
      </Menu>

      {/* Center: Pipeline selector + Generate */}
      <div className="flex min-w-0 items-center gap-1">
        <PipelineSelector />
        {currentProject && (
          <Button variant="ghost" size="icon" onClick={() => setGenerateOpen(true)} title="Generate Pipeline with AI">
            <Sparkles />
          </Button>
        )}
      </div>

      {/* Right: Actions */}
      <div className="flex shrink-0 items-center gap-2">
        {currentPipeline && (
          <div className="flex items-center">
            <Button variant="ghost" size="icon" onClick={undo} disabled={!canUndo()} title="Undo (Ctrl+Z)">
              <Undo2 />
            </Button>
            <Button variant="ghost" size="icon" onClick={redo} disabled={!canRedo()} title="Redo (Ctrl+Shift+Z)">
              <Redo2 />
            </Button>
          </div>
        )}
        {currentProject && !currentProject.trusted && (
          <Button
            variant="outline"
            onClick={() => void ensureTrusted().catch((e) => addToast(String(e)))}
            title="Nothing can run in this project until you trust it"
          >
            <Lock className="!size-3.5 text-warning" />
            Read only
          </Button>
        )}
        {/* Mode Toggle — only visible with a pipeline open */}
        {currentPipeline && (
          <Segmented
            aria-label="Mode"
            value={mode}
            onValueChange={handleModeSwitch}
            items={[{ value: "simple", label: "Simple" }, { value: "advanced", label: "Advanced" }]}
            className="h-8"
          />
        )}
        {currentPipeline && dirty && (
          <>
            {savedPipeline && (
              <Button
                variant="ghost"
                onClick={() => {
                  flushDraft();
                  setDiffOpen(true);
                }}
                title="Review changes before saving"
              >
                Review
              </Button>
            )}
            <Button onClick={handleSave}>Save</Button>
          </>
        )}
        <Button
          variant={running ? "danger" : "primary"}
          disabled={!currentPipeline}
          onClick={() => void requestRun()}
        >
          {running ? <Square className="!size-3 fill-current" /> : <Play className="!size-3 fill-current" />}
          {running ? "Cancel" : "Run"}
        </Button>
        <div className="flex items-center border-l border-border pl-2">
          <Button variant="ghost" size="icon" onClick={() => togglePanel("settings")} title="Settings">
            <SettingsIcon />
          </Button>
          <Button variant="ghost" size="icon" onClick={() => setAboutOpen(true)} title="About AgentFlow">
            <CircleQuestionMark />
          </Button>
        </div>
      </div>

      <AboutModal open={aboutOpen} onClose={() => setAboutOpen(false)} />
      <InputPrompt
        open={runDialog === "inputs"}
        pipeline={currentPipeline}
        variables={currentPipeline?.variables || {}}
        onRun={doRun}
        onCancel={() => askToRun(null)}
      />
      <GeneratePrompt
        open={generateOpen}
        onGenerated={async (pipeline) => {
          setGenerateOpen(false);
          if (currentProject) {
            try {
              await createPipeline(currentProject.path, pipeline);
            } catch (e) {
              logError(`Failed to load generated pipeline: ${e}`, "TopBar");
              addToast(`Failed to load generated pipeline: ${e}`);
            }
          }
        }}
        onCancel={() => setGenerateOpen(false)}
      />
      {savedPipeline && currentPipeline && (
        <DiffModal
          open={diffOpen}
          onClose={() => setDiffOpen(false)}
          saved={savedPipeline}
          current={currentPipeline}
        />
      )}
      <SetupWizard
        open={runDialog === "setup"}
        projectPath={currentProject?.path ?? null}
        cliPath={settings.claude_cli_path}
        onComplete={() => {
          askToRun(null);
          // After wizard completes, proceed to input prompt
          void requestRun();
        }}
        onCancel={() => askToRun(null)}
      />
    </div>
  );
}
