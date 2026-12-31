import { FolderPlus, Lock, ShieldCheck, Workflow } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useUIStore } from "../../stores/uiStore";
import { chooseProject, openPipelineInStudio, switchProject } from "../../lib/actions";
import { addToast } from "../../lib/errorReporter";
import { Button, CloseButton } from "../ui/button";
import { Block, Page } from "../ui/page";

export default function Projects() {
  const current = useProjectStore((s) => s.currentProject);
  const recent = useProjectStore((s) => s.recentProjects);
  const removeRecent = useProjectStore((s) => s.removeRecent);
  const closeProject = useProjectStore((s) => s.closeProject);
  const ensureTrusted = useProjectStore((s) => s.ensureTrusted);
  const pipelines = usePipelineStore((s) => s.pipelines);
  const goTo = useUIStore((s) => s.goTo);
  const others = recent.filter((p) => p.path !== current?.path);

  return (
    <Page
      title="Projects"
      description="Each project keeps its own pipelines, agents, rules and history"
      actions={<Button variant="primary" onClick={() => void chooseProject()}><FolderPlus />Open a folder</Button>}
    >
      {current && (
        <Block title="Open project">
          <div className="flex items-center gap-3 px-4 py-3">
            <div className="min-w-0 flex-1">
              <div className="truncate text-sm font-medium text-foreground">{current.name}</div>
              <div className="truncate text-xs text-subtle">{current.path}</div>
            </div>
            {current.trusted ? (
              <span className="flex items-center gap-1.5 text-xs text-muted"><ShieldCheck className="size-3.5" />Trusted</span>
            ) : (
              <Button size="sm" variant="outline" onClick={() => void ensureTrusted().catch((e) => addToast(String(e)))}>
                <Lock className="text-warning" />Read only
              </Button>
            )}
            <Button size="sm" variant="outline" onClick={() => goTo("settings")}>Rules</Button>
            <Button size="sm" variant="ghost" onClick={() => void closeProject()}>Close</Button>
          </div>
          {pipelines.map((p) => (
            <button
              key={p.path}
              onClick={() => void openPipelineInStudio(p.path)}
              className="flex w-full items-center gap-2.5 px-4 py-2 text-left text-sm text-secondary transition-colors duration-100 hover:bg-hover focus-visible:-outline-offset-2"
            >
              <Workflow className="size-3.5 shrink-0 text-subtle" />
              <span className="min-w-0 flex-1 truncate">{p.name}</span>
              <span className="text-xs text-subtle tabular-nums">{p.node_count} {p.node_count === 1 ? "step" : "steps"}</span>
            </button>
          ))}
          {pipelines.length === 0 && <p className="px-4 py-3 text-sm text-subtle">No pipelines yet.</p>}
        </Block>
      )}

      {others.length > 0 && (
        <Block title="Recent projects">
          {others.map((p) => (
            <div key={p.path} className="flex items-center gap-1 pr-2 transition-colors duration-100 hover:bg-hover">
              <button onClick={() => void switchProject(p.path)} className="min-w-0 flex-1 px-4 py-2.5 text-left focus-visible:-outline-offset-2">
                <div className="truncate text-sm font-medium text-foreground">{p.name}</div>
                <div className="truncate text-xs text-subtle">{p.path}</div>
              </button>
              <CloseButton size="icon-xs" onClick={() => void removeRecent(p.path)} title="Remove from list" aria-label={`Remove ${p.name} from list`} />
            </div>
          ))}
        </Block>
      )}
    </Page>
  );
}
