import { useState } from "react";
import { TEMPLATES, type PipelineTemplate } from "../data/templates";
import { useProjectStore } from "../stores/projectStore";
import { usePipelineStore } from "../stores/pipelineStore";
import { useUpdateStore } from "../stores/updateStore";
import { open } from "@tauri-apps/plugin-dialog";
import { logError, addToast } from "../lib/errorReporter";
import { ChevronRight, CircleQuestionMark, Download, FolderOpen, Plus, Workflow } from "lucide-react";
import { cn } from "../lib/utils";
import { Badge } from "./ui/badge";
import { Button, CloseButton } from "./ui/button";
import TemplateIcon from "./TemplateIcon";
import AboutModal from "./AboutModal";
import UpdateDialog from "./UpdateDialog";

/* ---------- Main component ---------- */

export default function WelcomeScreen() {
  const [aboutOpen, setAboutOpen] = useState(false);
  const [recentOpen, setRecentOpen] = useState(false);
  const [loadingTemplateId, setLoadingTemplateId] = useState<string | null>(null);
  const recentProjects = useProjectStore((s) => s.recentProjects);
  const openProject = useProjectStore((s) => s.openProject);
  const removeRecent = useProjectStore((s) => s.removeRecent);
  const createPipeline = usePipelineStore((s) => s.createPipeline);
  const currentProject = useProjectStore((s) => s.currentProject);
  const update = useUpdateStore((s) => s.found);
  const openUpdate = useUpdateStore((s) => s.setOpen);

  /** Open a directory picker and return the project path. */
  const pickProject = async (): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false });
    if (!selected) return null;

    const path = selected as string;
    return (await openProject(path)) ? path : null;
  };

  /** Handle "Open Project" (secondary button) */
  const handleOpenProject = async () => {
    try {
      await pickProject();
    } catch (e) {
      logError(`Failed to open project: ${e}`, "WelcomeScreen");
      addToast(`Failed to open project: ${e}`);
    }
  };

  /** Handle "Use Template" on a card */
  const handleUseTemplate = async (template: PipelineTemplate) => {
    setLoadingTemplateId(template.id);
    try {
      let projectPath = currentProject?.path ?? null;

      if (!projectPath) {
        projectPath = await pickProject();
        if (!projectPath) {
          setLoadingTemplateId(null);
          return;
        }
      }

      await createPipeline(projectPath, template.pipeline);
    } catch (e) {
      logError(`Failed to load template: ${e}`, "WelcomeScreen");
      addToast(`Failed to load template "${template.name}": ${e}`);
    } finally {
      setLoadingTemplateId(null);
    }
  };

  /** Handle "+ Create from Scratch" */
  const handleCreateBlank = async () => {
    try {
      await pickProject();
    } catch (e) {
      logError(`Failed to open project: ${e}`, "WelcomeScreen");
      addToast(`Failed to open project: ${e}`);
    }
  };

  return (
    <div className="flex h-screen w-screen flex-col items-center overflow-y-auto bg-background">
      <div className="w-full max-w-4xl px-6 py-12">
        {/* ---------- Header ---------- */}
        <div className="mb-10 flex items-center gap-3">
          <div className="flex size-10 shrink-0 items-center justify-center rounded-lg border border-border bg-surface">
            <Workflow className="size-5 text-foreground" strokeWidth={1.75} />
          </div>
          <div className="min-w-0 flex-1">
            <h1 className="text-lg leading-tight font-semibold text-foreground">AgentFlow</h1>
            <p className="text-sm text-subtle">Automate your development workflow with AI</p>
          </div>
          <Button variant="primary" onClick={handleOpenProject}>
            <FolderOpen />
            Open Existing Project
          </Button>
        </div>

        {/* ---------- Template Gallery ---------- */}
        <h2 className="mb-3 text-sm font-semibold text-foreground">Start from a Template</h2>
        <div className="mb-8 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {TEMPLATES.map((template) => (
            <div key={template.id} className="flex flex-col rounded-lg border border-border bg-surface p-4">
              <div className="mb-3 flex items-start justify-between">
                <TemplateIcon icon={template.icon} />
                <Badge>
                  {template.nodeCount} {template.nodeCount === 1 ? "node" : "nodes"}
                </Badge>
              </div>
              <h3 className="mb-1 text-sm font-semibold text-foreground">{template.name}</h3>
              <p className="mb-4 flex-1 text-xs text-muted">{template.description}</p>
              <Button size="sm" onClick={() => handleUseTemplate(template)} disabled={loadingTemplateId === template.id}>
                {loadingTemplateId === template.id ? "Loading..." : "Use Template"}
              </Button>
            </div>
          ))}

          {/* + Create from Scratch */}
          <button
            onClick={handleCreateBlank}
            className="flex min-h-36 flex-col items-center justify-center rounded-lg border border-dashed border-border-strong p-4 transition-colors duration-100 hover:bg-surface"
          >
            <Plus className="mb-2 size-5 text-subtle" />
            <span className="text-sm font-semibold text-foreground">Create from Scratch</span>
            <span className="mt-0.5 text-xs text-subtle">Open a blank canvas</span>
          </button>
        </div>

        {/* ---------- Recent Projects (collapsible) ---------- */}
        {recentProjects.length > 0 && (
          <div className="mb-8">
            <button
              onClick={() => setRecentOpen((prev) => !prev)}
              aria-expanded={recentOpen}
              className="mb-2 flex items-center gap-1.5 rounded-md text-sm font-semibold text-foreground"
            >
              <ChevronRight className={cn("size-4 text-subtle transition-transform duration-200", recentOpen && "rotate-90")} />
              Recent Projects
              <span className="font-normal text-subtle">({recentProjects.length})</span>
            </button>
            {recentOpen && (
              <div className="divide-y divide-border-subtle overflow-hidden rounded-lg border border-border bg-surface">
                {recentProjects.map((p) => (
                  <div key={p.path} className="group flex items-center pr-2 transition-colors duration-100 hover:bg-hover">
                    <button onClick={() => openProject(p.path)} className="min-w-0 flex-1 px-4 py-2.5 text-left focus-visible:-outline-offset-2">
                      <div className="truncate text-sm font-medium text-foreground">{p.name}</div>
                      <div className="truncate text-xs text-subtle">{p.path}</div>
                    </button>
                    <CloseButton
                      size="icon-xs"
                      onClick={() => removeRecent(p.path)}
                      className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
                      title="Remove from list"
                      aria-label={`Remove ${p.name} from list`}
                    />
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* ---------- About link ---------- */}
        <div className="-ml-2.5 flex items-center gap-1">
          <Button variant="ghost" size="sm" onClick={() => setAboutOpen(true)}>
            <CircleQuestionMark />
            What is AgentFlow?
          </Button>
          {update && (
            <Button variant="ghost" size="sm" onClick={() => openUpdate(true)}>
              <Download />
              Update to {update.version}
            </Button>
          )}
        </div>
      </div>

      <UpdateDialog />
      <AboutModal open={aboutOpen} onClose={() => setAboutOpen(false)} />
    </div>
  );
}
