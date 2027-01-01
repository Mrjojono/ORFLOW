import { useEffect, useState } from "react";
import { FolderPlus } from "lucide-react";
import { chooseProject, openPipelineInStudio, switchProject } from "../../lib/actions";
import { levelOf } from "../../lib/budgets";
import { formatCost, formatMoment, formatNext } from "../../lib/format";
import { startOf } from "../../lib/period";
import { liveRuns } from "../../lib/runs";
import { taskState } from "../../lib/tasks";
import { getUsageStats } from "../../lib/tauri";
import { useAgentStore } from "../../stores/agentStore";
import { useBudgetStore } from "../../stores/budgetStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useProjectStore } from "../../stores/projectStore";
import { useRunStore } from "../../stores/runStore";
import { useTaskStore } from "../../stores/taskStore";
import { triggerOf, useTriggerStore } from "../../stores/triggerStore";
import { useUIStore } from "../../stores/uiStore";
import { isFinished } from "../../types/run";
import { Button, CloseButton } from "../ui/button";
import { Fact } from "../ui/facts";
import { Block } from "../ui/page";
import { StatusIcon } from "../ui/status";
import ActivityList from "./ActivityList";
import { TaskFacts } from "./TaskBoard";

const row = "flex w-full items-center gap-3 px-4 py-2.5 text-left transition-colors duration-100 hover:bg-hover focus-visible:-outline-offset-2";

function OtherProjects({ path }: { path: string }) {
  const recent = useProjectStore((s) => s.recentProjects);
  const removeRecent = useProjectStore((s) => s.removeRecent);
  const live = liveRuns(useRunStore((s) => s.runs));
  const others = recent.filter((p) => p.path !== path);
  return (
    <Block title="Other projects" action={<Button size="sm" variant="outline" onClick={() => void chooseProject()}><FolderPlus />Open a folder</Button>}>
      {others.map((p) => {
        const count = live.filter((r) => r.state.project_path === p.path).length;
        return (
          <div key={p.path} className="flex items-center gap-1 pr-2 transition-colors duration-100 hover:bg-hover">
            <button type="button" onClick={() => void switchProject(p.path)} className="flex min-w-0 flex-1 items-center gap-3 px-4 py-2.5 text-left focus-visible:-outline-offset-2">
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-medium text-foreground">{p.name}</span>
                <span className="block truncate text-xs text-subtle">{p.path}</span>
              </span>
              {count > 0 && <span className="flex items-center gap-2 text-xs text-muted tabular-nums"><StatusIcon status="running" />{count} running</span>}
            </button>
            <CloseButton size="icon-xs" onClick={() => void removeRecent(p.path)} title="Remove from list" aria-label={`Remove ${p.name} from list`} />
          </div>
        );
      })}
      {others.length === 0 && <p className="px-4 py-4 text-sm text-subtle">Each project keeps its own pipelines, agents, secrets and history.</p>}
    </Block>
  );
}

/** Shown here: the page of the tasks has the others. */
const TASKS = 5;

function OpenTasks() {
  const tasks = useTaskStore((s) => s.tasks);
  const showProject = useUIStore((s) => s.showProject);
  const openTask = useUIStore((s) => s.openTask);
  const open = ["review", "doing", "todo"].flatMap((state) => tasks.filter((t) => t.state === state));
  return (
    <Block title="Tasks" action={<Button size="sm" variant="ghost" onClick={() => showProject("tasks")}>{open.length > TASKS ? `All ${open.length} tasks` : "All tasks"}</Button>}>
      {open.slice(0, TASKS).map((t) => (
        <button key={t.id} type="button" onClick={() => openTask(t.id)} className={row}>
          <StatusIcon status={taskState(t.state).icon} />
          <span className="min-w-0 flex-1 truncate text-sm text-foreground">{t.title}</span>
          <TaskFacts task={t} />
          <span className="w-24 text-right text-xs whitespace-nowrap text-subtle">{taskState(t.state).label}</span>
        </button>
      ))}
      {open.length === 0 && <p className="px-4 py-4 text-sm text-subtle">{tasks.length === 0 ? "No task yet. Write what there is to do, then have a pipeline work on it." : "Everything is done."}</p>}
    </Block>
  );
}

/** What happens in the open project, and the way to the others. */
export default function ProjectOverview({ path }: { path: string }) {
  const pipelines = usePipelineStore((s) => s.pipelines);
  const agents = useAgentStore((s) => s.agents);
  const about = useProjectStore((s) => s.about);
  const live = liveRuns(useRunStore((s) => s.runs));
  const history = useRunStore((s) => s.persistedHistory);
  const triggers = useTriggerStore((s) => s.triggers);
  const budget = useBudgetStore((s) => s.budgets).find((b) => b.project_path === path);
  const goTo = useUIStore((s) => s.goTo);
  const showProject = useUIStore((s) => s.showProject);
  const [month, setMonth] = useState<{ runs: number; cost: number } | null>(null);

  useEffect(() => {
    let current = true;
    getUsageStats(path, startOf("month")).then((s) => current && setMonth({ runs: s.total_runs, cost: s.total_cost_usd }), () => {});
    return () => { current = false; };
  }, [path, history]);

  const here = live.filter((r) => r.state.project_path === path);
  const asking = here.reduce((n, r) => n + r.questions.length, 0);
  const past = history.filter((r) => isFinished(r.status));
  const documents = about?.brief.documents.length ?? 0;
  const spent = month && formatCost(month.cost);
  return (
    <>
      <Block>
        <dl className="grid grid-cols-4 gap-4 px-4 py-4">
          <Fact label="Running now">{String(here.length)}</Fact>
          <Fact label="Waiting for your answer">{String(asking)}</Fact>
          <Fact label="Runs this month">{month ? String(month.runs) : ""}</Fact>
          <Fact label="Spent this month">{spent && (budget ? `${spent} of ${formatCost(budget.limit_usd)}` : spent)}</Fact>
        </dl>
        {(asking > 0 || (budget && levelOf(budget) !== "fine")) && (
          <div className="flex items-center gap-3 px-4 py-2 text-xs text-secondary">
            <StatusIcon status={asking > 0 ? "paused" : "budget_exceeded"} />
            <span className="flex-1">{asking > 0 ? "A run needs you to go on." : "The budget of this month is nearly or fully used up."}</span>
            <Button size="sm" variant="ghost" onClick={() => goTo("monitor")}>See the monitor</Button>
          </div>
        )}
      </Block>

      <OpenTasks />

      <Block title="Pipelines" action={<Button size="sm" variant="ghost" onClick={() => goTo("studio")}>Go to the studio</Button>}>
        {pipelines.map((p) => {
          const running = here.find((r) => (p.id && r.state.pipeline_id ? r.state.pipeline_id === p.id : r.state.pipeline_name === p.name));
          const last = past.find((r) => r.pipeline_name === p.name);
          const next = triggerOf(triggers, path, p.id);
          return (
            <button key={p.path} type="button" onClick={() => void openPipelineInStudio(p.path)} className={row}>
              <StatusIcon status={running ? running.state.status : last?.status ?? "pending"} />
              <span className="min-w-0 flex-1 truncate text-sm text-foreground">{p.name}</span>
              {next && !next.problem && <span className="text-xs text-subtle tabular-nums">{next.next_at ? `next ${formatNext(next.next_at)}` : "when files change"}</span>}
              <span className="w-32 text-right text-xs whitespace-nowrap text-subtle tabular-nums">{running ? "in progress" : last ? formatMoment(last.started_at) : ""}</span>
              <span className="w-16 text-right text-xs text-subtle tabular-nums">{p.node_count} {p.node_count === 1 ? "step" : "steps"}</span>
            </button>
          );
        })}
        {pipelines.length === 0 && <p className="px-4 py-4 text-sm text-subtle">No pipeline yet. Create one in the studio.</p>}
      </Block>

      <Block title="What its agents know">
        <button type="button" onClick={() => showProject("context")} className={row}>
          <span className="min-w-0 flex-1 truncate text-sm text-secondary">{about?.brief.instructions.trim().split("\n")[0] || "No instructions yet"}</span>
          <span className="text-xs text-subtle tabular-nums">
            {documents} {documents === 1 ? "document" : "documents"}, {agents.length} {agents.length === 1 ? "agent" : "agents"}
          </span>
        </button>
      </Block>

      <ActivityList path={path} />

      <OtherProjects path={path} />
    </>
  );
}
