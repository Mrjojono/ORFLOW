import { Lock, ShieldCheck } from "lucide-react";
import { addToast } from "../../lib/errorReporter";
import { useProjectStore } from "../../stores/projectStore";
import { useUIStore, type ProjectView } from "../../stores/uiStore";
import { ProjectBudget } from "../panels/BudgetSettings";
import ProjectContext from "../panels/ProjectContext";
import ProjectRules from "../panels/ProjectRules";
import Secrets from "../panels/Secrets";
import { Button } from "../ui/button";
import { Page } from "../ui/page";
import { Tabs } from "../ui/tabs";
import ProjectOverview from "./ProjectOverview";

const VIEWS: { value: ProjectView; label: string }[] = [
  { value: "overview", label: "Overview" },
  { value: "context", label: "Instructions and documents" },
  { value: "access", label: "Secrets and rules" },
];

const surface = "max-w-2xl rounded-lg border border-border bg-surface";

/** The open project: what happens in it, what its agents know, what it may do. And the way to the others. */
export default function Projects() {
  const project = useProjectStore((s) => s.currentProject);
  const closeProject = useProjectStore((s) => s.closeProject);
  const ensureTrusted = useProjectStore((s) => s.ensureTrusted);
  const view = useUIStore((s) => s.projectView);
  const showProject = useUIStore((s) => s.showProject);
  if (!project) return null;
  return (
    <Page
      title={project.name}
      description={project.path}
      actions={
        <>
          {project.trusted ? (
            <span className="flex items-center gap-1.5 px-2 text-xs text-muted"><ShieldCheck className="size-3.5" />Trusted</span>
          ) : (
            <Button size="sm" variant="outline" onClick={() => void ensureTrusted().catch((e) => addToast(String(e)))}>
              <Lock className="text-warning" />Read only
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => void closeProject()}>Close</Button>
        </>
      }
    >
      <Tabs aria-label="Parts of the project" value={view} onValueChange={showProject} items={VIEWS} className="mb-6 px-0" />
      {/* Started again for another project: nothing typed for one may reach the other */}
      {view === "overview" && <ProjectOverview key={project.path} path={project.path} />}
      {view === "context" && <div className={surface}><ProjectContext key={project.path} path={project.path} /></div>}
      {view === "access" && <div key={project.path} className={surface}><Secrets /><ProjectBudget /><ProjectRules /></div>}
    </Page>
  );
}
