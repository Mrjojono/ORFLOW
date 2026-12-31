import { useState, useEffect, type KeyboardEvent } from "react";
import { flushDraft, usePipelineStore } from "../../stores/pipelineStore";
import { useProjectStore } from "../../stores/projectStore";
import { useUIStore } from "../../stores/uiStore";
import { logError, addToast } from "../../lib/errorReporter";
import { exportPipelineFile, importPipelineFile } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { Check, ChevronsUpDown, Download, LayoutTemplate, Plus, Sparkles, Trash2, Upload, Workflow, X } from "lucide-react";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Popover, PopoverContent, PopoverTrigger, menuItemStyles } from "../ui/menu";
import GeneratePrompt from "../modals/GeneratePrompt";
import TemplatePickerModal from "../modals/TemplatePickerModal";

export default function PipelineSelector() {
  const pipelines = usePipelineStore((s) => s.pipelines);
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const currentPipelinePath = usePipelineStore((s) => s.currentPipelinePath);
  const loadPipelines = usePipelineStore((s) => s.loadPipelines);
  const openPipeline = usePipelineStore((s) => s.openPipeline);
  const createPipeline = usePipelineStore((s) => s.createPipeline);
  const deletePipeline = usePipelineStore((s) => s.deletePipeline);
  const closePipeline = usePipelineStore((s) => s.closePipeline);
  const currentProject = useProjectStore((s) => s.currentProject);

  const leavePipeline = usePipelineStore((s) => s.leavePipeline);

  /** Run an action and report its failure instead of dropping it. */
  const attempt = async (label: string, action: () => Promise<unknown>) => {
    try {
      await action();
    } catch (e) {
      logError(`${label} failed: ${e}`, "PipelineSelector");
      addToast(`${label} failed: ${e}`);
    }
  };
  const [open, setOpen] = useState(false);
  const [showCreate, setShowCreate] = useState(false);
  const [newName, setNewName] = useState("");
  const [generateOpen, setGenerateOpen] = useState(false);
  const [templateOpen, setTemplateOpen] = useState(false);

  useEffect(() => {
    if (currentProject) {
      loadPipelines(currentProject.path);
    }
  }, [currentProject, loadPipelines]);

  const show = (next: boolean) => {
    setOpen(next);
    if (!next) setShowCreate(false);
  };

  /** Up and down go through the lines, as in a menu. */
  const handleArrows = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const lines = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-line]")];
    const at = lines.indexOf(document.activeElement as HTMLElement);
    lines[e.key === "ArrowDown" ? (at + 1) % lines.length : at <= 0 ? lines.length - 1 : at - 1]?.focus();
  };

  const handleCreate = () => {
    if (!currentProject || !newName.trim()) return;
    const { path } = currentProject;
    const name = newName.trim();
    void attempt("Create", () => createPipeline(path, { name }));
    setNewName("");
    show(false);
  };

  const handleDelete = async (path: string, name: string) => {
    if (!currentProject) return;
    const answer = await useUIStore.getState().ask({
      title: "Delete pipeline",
      message: `Delete "${name}"? Its last saved version stays in .claude/pipelines/.backup.`,
      buttons: [
        { value: "cancel", label: "Cancel" },
        { value: "delete", label: "Delete", style: "danger" },
      ],
    });
    if (answer === "delete") {
      await attempt("Delete", () => deletePipeline(currentProject.path, path));
    }
  };

  return (
    <>
      <Popover open={open} onOpenChange={show}>
        <PopoverTrigger asChild>
          <Button variant="outline" className="min-w-0 shrink justify-between gap-2 bg-field">
            <Workflow className="text-subtle" />
            <span className="max-w-[200px] truncate">
              {currentPipeline?.name ?? "No pipeline"}
            </span>
            <ChevronsUpDown className="!size-3.5 text-subtle" />
          </Button>
        </PopoverTrigger>

        <PopoverContent aria-label="Pipelines" className="flex w-80 flex-col" onKeyDown={handleArrows}>
          {/* Pipeline list */}
          {pipelines.length > 0 && (
            <div className="max-h-72 min-h-0 overflow-y-auto border-b border-border-subtle p-1">
              {pipelines.map((p) => (
                <div key={p.path} className="group relative">
                  <button
                    data-line
                    onClick={() => {
                      show(false);
                      void attempt("Open", () => openPipeline(p.path));
                    }}
                    className={cn(menuItemStyles, "pr-9")}
                  >
                    <Check className={cn(currentPipelinePath !== p.path && "invisible")} />
                    <span className="min-w-0 flex-1 truncate">{p.name}</span>
                    <span className="text-2xs text-subtle">
                      {p.node_count} {p.node_count === 1 ? "step" : "steps"}
                    </span>
                  </button>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-label={`Delete ${p.name}`}
                    onClick={() => void handleDelete(p.path, p.name)}
                    className="absolute top-1 right-1 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 hover:text-danger focus-visible:opacity-100"
                  >
                    <Trash2 />
                  </Button>
                </div>
              ))}
            </div>
          )}

          <div className="p-1">
            {showCreate ? (
              <div className="flex gap-2 p-1">
                <Input
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder="Pipeline name..."
                  onKeyDown={(e) => e.key === "Enter" && handleCreate()}
                  autoFocus
                />
                <Button variant="primary" onClick={handleCreate}>Create</Button>
              </div>
            ) : (
              <button data-line onClick={() => setShowCreate(true)} className={menuItemStyles}>
                <Plus />
                New Pipeline
              </button>
            )}
            <button
              data-line
              onClick={() => {
                show(false);
                setTemplateOpen(true);
              }}
              className={menuItemStyles}
            >
              <LayoutTemplate />
              From Template...
            </button>
            <button
              data-line
              onClick={() => {
                show(false);
                setGenerateOpen(true);
              }}
              className={menuItemStyles}
            >
              <Sparkles />
              Generate with AI
            </button>
          </div>

          <div className="border-t border-border-subtle p-1">
            <button
              data-line
              onClick={async () => {
                try {
                  if (!currentProject) return;
                  const pipeline = await importPipelineFile();
                  if (!pipeline) return;
                  show(false);
                  await createPipeline(currentProject.path, pipeline);
                  addToast("Pipeline imported successfully", "info");
                } catch (err) {
                  logError(`Import failed: ${err}`, "PipelineSelector");
                  addToast(`Import failed: ${err}`);
                }
              }}
              className={menuItemStyles}
            >
              <Upload />
              Import Pipeline
            </button>
            {currentPipeline && (
              <button
                data-line
                onClick={async () => {
                  try {
                    flushDraft();
                    const { currentPipeline } = usePipelineStore.getState();
                    const project = useProjectStore.getState().currentProject;
                    if (!currentPipeline || !project || !(await exportPipelineFile(project.path, currentPipeline))) return;
                    show(false);
                    addToast("Pipeline exported successfully", "info");
                  } catch (err) {
                    logError(`Export failed: ${err}`, "PipelineSelector");
                    addToast(`Export failed: ${err}`);
                  }
                }}
                className={menuItemStyles}
              >
                <Download />
                Export Pipeline
              </button>
            )}
          </div>

          {currentPipeline && (
            <div className="border-t border-border-subtle p-1">
              <button
                data-line
                onClick={async () => {
                  show(false);
                  if (await leavePipeline()) closePipeline();
                }}
                className={menuItemStyles}
              >
                <X />
                Close Pipeline
              </button>
            </div>
          )}
        </PopoverContent>
      </Popover>

      <GeneratePrompt
        open={generateOpen}
        onGenerated={async (pipeline) => {
          setGenerateOpen(false);
          if (currentProject) {
            await attempt("Create", () => createPipeline(currentProject.path, pipeline));
          }
        }}
        onCancel={() => setGenerateOpen(false)}
      />
      <TemplatePickerModal
        open={templateOpen}
        onClose={() => setTemplateOpen(false)}
        onSelect={(template) => {
          setTemplateOpen(false);
          if (currentProject) {
            void attempt("Create", () => createPipeline(currentProject.path, template.pipeline));
          }
        }}
      />
    </>
  );
}
