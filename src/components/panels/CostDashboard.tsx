import { useEffect, useState, memo } from "react";
import { getUsageStats } from "../../lib/tauri";
import type { UsageStats } from "../../types/run";
import { formatCost, formatMoment, formatMs, formatTokens } from "../../lib/format";
import { budgetName, levelOf } from "../../lib/budgets";
import { startOf, type Period } from "../../lib/period";
import { folderName } from "../../lib/runs";
import { modelName } from "../../data/models";
import { useBudgetStore } from "../../stores/budgetStore";
import { useRunStore } from "../../stores/runStore";
import { useUIStore } from "../../stores/uiStore";
import { ChartColumn } from "lucide-react";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { ErrorBox } from "../ui/field";
import { EmptyState, SheetSection } from "../ui/sheet";
import { StatusIcon } from "../ui/status";

function Figure({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col-reverse bg-elevated px-3 py-2">
      <dt className="text-2xs text-subtle">{label}</dt>
      <dd className="text-sm font-medium text-foreground tabular-nums">{value}</dd>
    </div>
  );
}

/** A name, its cost, and with `max` a bar that compares it to the most expensive one. */
function CostRow({ name, cost, max, details, className, onOpen }: {
  name: string;
  /** Leads to the run. */
  onOpen?: () => void;
  cost: number;
  max?: number;
  details: (string | false | null | undefined)[];
  className?: string;
}) {
  return (
    <div className={className}>
      <div className="flex items-baseline justify-between gap-3 text-xs">
        {onOpen ? (
          <button type="button" onClick={onOpen} className="min-w-0 truncate text-left text-secondary hover:text-foreground hover:underline">{name}</button>
        ) : (
          <span className="min-w-0 truncate text-secondary">{name}</span>
        )}
        <span className={cn("font-medium tabular-nums", cost > 0 ? "text-foreground" : "text-subtle")}>{formatCost(cost)}</span>
      </div>
      {!!max && (
        <div aria-hidden className="mt-1 h-1 bg-field">
          <div className="h-full rounded-r-sm bg-subtle" style={{ width: `${(cost / max) * 100}%` }} />
        </div>
      )}
      <div className="mt-0.5 truncate text-2xs text-subtle">{details.filter(Boolean).join(" · ")}</div>
    </div>
  );
}

/** What was spent of each budget that counts here. */
function Budgets({ projectPath }: { projectPath: string | null }) {
  const budgets = useBudgetStore((s) => s.budgets).filter((b) => !b.project_path || !projectPath || b.project_path === projectPath);
  const goTo = useUIStore((s) => s.goTo);
  const showProject = useUIStore((s) => s.showProject);
  return (
    <SheetSection
      title="Budgets of This Month"
      action={<Button size="sm" variant="ghost" onClick={() => (projectPath ? showProject("access") : goTo("settings"))}>{budgets.length ? "Change" : "Set a budget"}</Button>}
      className="gap-3"
    >
      {budgets.length === 0 && <p className="text-xs text-subtle">None. With a budget, you are warned before it is used up.</p>}
      {budgets.map((budget) => {
        const level = levelOf(budget);
        const share = budget.spent_usd / budget.limit_usd;
        return (
          <div key={budget.project_path} data-budget={level}>
            <div className="flex items-center gap-2 text-xs">
              {level !== "fine" && <StatusIcon status={level === "over" ? "failed" : "budget_exceeded"} />}
              <span className="min-w-0 flex-1 truncate text-secondary">{budget.project_path ? budgetName(budget) : "All projects"}</span>
              <span className="text-subtle tabular-nums">
                <span className="font-medium text-foreground">{formatCost(budget.spent_usd)}</span> of {formatCost(budget.limit_usd)} ({Math.floor(share * 100)}%)
              </span>
            </div>
            <div aria-hidden className="mt-1 h-1 bg-field">
              <div
                className={cn("h-full rounded-r-sm", level === "over" ? "bg-danger" : level === "near" ? "bg-warning" : "bg-subtle")}
                style={{ width: `${Math.min(1, share) * 100}%` }}
              />
            </div>
          </div>
        );
      })}
    </SheetSection>
  );
}

export default memo(function CostDashboard({ projectPath, period }: { projectPath: string | null; period: Period }) {
  const [stats, setStats] = useState<UsageStats | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const examine = useUIStore((s) => s.examine);
  const loadBudgets = useBudgetStore((s) => s.load);
  // Read again each time a run ends
  const latest = useRunStore((s) => s.persistedHistory);
  const since = startOf(period);

  useEffect(() => void loadBudgets(), [loadBudgets]);
  useEffect(() => {
    let mounted = true;
    getUsageStats(projectPath, since)
      .then((s) => {
        if (!mounted) return;
        setStats(s);
        setError(null);
      })
      .catch((e) => mounted && setError(String(e)))
      .finally(() => {
        if (mounted) setLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [projectPath, since, latest]);

  if (loading) {
    return <EmptyState title="Loading usage data..." />;
  }

  if (error) return <ErrorBox>{error}</ErrorBox>;

  if (!stats || stats.total_runs === 0) {
    return (
      <div className="rounded-lg border border-border bg-surface">
        <Budgets projectPath={projectPath} />
        <EmptyState icon={<ChartColumn />} title={period === "all" ? "No usage data yet" : "Nothing ran in this period"}>
          {period === "all" && "Run a pipeline with AI tasks to see stats here."}
        </EmptyState>
      </div>
    );
  }

  const top = Math.max(...stats.top_pipelines.map((p) => p.total_cost_usd), 0);
  const topNode = Math.max(...stats.top_nodes.map((n) => n.cost_usd), 0);

  const topModel = Math.max(...stats.models.map((m) => m.cost_usd), 0);
  const topProject = Math.max(...stats.projects.map((p) => p.cost_usd), 0);
  const where = (path: string | null) => (path ? folderName(path) : "Unsorted");

  return (
    <div className="overflow-hidden rounded-lg border border-border bg-surface">
      <Budgets projectPath={projectPath} />

      {/* Overview Stats */}
      <SheetSection title="Total Usage">
        <div className="flex items-baseline justify-between">
          <span className="text-2xl leading-none font-semibold text-foreground tabular-nums">
            {formatCost(stats.total_cost_usd)}
          </span>
          <span className="text-sm text-muted">
            {stats.total_runs} run{stats.total_runs !== 1 ? "s" : ""}
          </span>
        </div>
        <dl className="grid grid-cols-2 gap-px overflow-hidden rounded-lg border border-border bg-border-subtle">
          <Figure label="Avg cost per run" value={formatCost(stats.avg_cost_per_run)} />
          <Figure label="Avg time per run" value={stats.avg_duration_secs != null ? formatMs(stats.avg_duration_secs * 1000) : "–"} />
          <Figure label="AI steps" value={String(stats.total_ai_steps)} />
          <Figure label="Avg cost per AI step" value={formatCost(stats.avg_cost_per_ai_step)} />
        </dl>
      </SheetSection>

      {stats.projects.length > 0 && (
        <SheetSection title="Projects" className="gap-3">
          {stats.projects.map((p) => (
            <CostRow key={p.project_path} name={where(p.project_path)} cost={p.cost_usd} max={topProject} details={[`${p.runs} ${p.runs === 1 ? "run" : "runs"}`]} />
          ))}
        </SheetSection>
      )}

      {stats.models.length > 0 && (
        <SheetSection title="Models" className="gap-3">
          {stats.models.map((m) => (
            <CostRow
              key={m.model}
              name={m.model ? modelName(m.model) : "Not recorded"}
              cost={m.cost_usd}
              max={topModel}
              details={[
                m.tokens.input + m.tokens.output > 0 && formatTokens(m.tokens),
                !m.model && "older runs, or the command did not say which model it used",
                m.unknown > 0 && `the cost of ${m.unknown} ${m.unknown === 1 ? "step" : "steps"} is not known`,
              ]}
            />
          ))}
        </SheetSection>
      )}

      {/* Top Pipelines */}
      {stats.top_pipelines.length > 0 && (
        <SheetSection title="Top Pipelines by Cost" className="gap-3">
          {stats.top_pipelines.map((p) => (
            <CostRow
              key={`${p.project_path} ${p.pipeline_name}`}
              name={p.pipeline_name}
              cost={p.total_cost_usd}
              max={top}
              details={[
                !projectPath && where(p.project_path),
                `${p.run_count}x`,
                `avg ${formatCost(p.avg_cost_per_run)}/run`,
                p.avg_duration_secs != null && `avg ${formatMs(p.avg_duration_secs * 1000)}`,
              ]}
            />
          ))}
        </SheetSection>
      )}

      {/* Top Nodes */}
      {stats.top_nodes.length > 0 && (
        <SheetSection title="Top Node Executions by Cost" className="gap-3">
          {stats.top_nodes.map((n, i) => (
            <CostRow
              key={`${n.run_id}-${n.node_id}-${i}`}
              name={n.node_name || n.node_id}
              onOpen={() => examine(n.run_id)}
              cost={n.cost_usd}
              max={topNode}
              details={[
                n.pipeline_name,
                n.started_at && formatMoment(n.started_at),
                n.duration_secs != null && formatMs(n.duration_secs * 1000),
              ]}
            />
          ))}
        </SheetSection>
      )}

      {/* Recent Runs */}
      <SheetSection title="Recent Runs" className="gap-0 divide-y divide-border-subtle">
        {stats.runs.length === 0 ? (
          <p className="text-xs text-subtle">No runs yet.</p>
        ) : (
          stats.runs.map((run) => (
            <CostRow
              key={run.run_id}
              name={run.pipeline_name}
              onOpen={() => examine(run.run_id)}
              cost={run.cost_usd}
              details={[formatMoment(run.started_at), run.duration_secs != null && formatMs(run.duration_secs * 1000)]}
              className="py-2"
            />
          ))
        )}
      </SheetSection>
    </div>
  );
});
