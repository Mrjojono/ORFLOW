import { useEffect, useState, memo } from "react";
import { getUsageStats } from "../../lib/tauri";
import type { UsageStats } from "../../types/run";
import { formatMs } from "../../lib/format";
import { ChartColumn } from "lucide-react";
import { cn } from "../../lib/utils";
import { EmptyState, SheetSection } from "../ui/sheet";

function formatCost(cost: number): string {
  if (cost === 0) return "$0.00";
  if (cost < 0.01) return `$${cost.toFixed(4)}`;
  return `$${cost.toFixed(2)}`;
}

function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleDateString([], {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return iso;
  }
}

function Figure({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col-reverse bg-elevated px-3 py-2">
      <dt className="text-2xs text-subtle">{label}</dt>
      <dd className="text-sm font-medium text-foreground tabular-nums">{value}</dd>
    </div>
  );
}

/** A name, its cost, and with `max` a bar that compares it to the most expensive one. */
function CostRow({ name, cost, max, details, className }: {
  name: string;
  cost: number;
  max?: number;
  details: (string | false | null | undefined)[];
  className?: string;
}) {
  return (
    <div className={className}>
      <div className="flex items-baseline justify-between gap-3 text-xs">
        <span className="min-w-0 truncate text-secondary">{name}</span>
        <span className={cn("font-medium tabular-nums", cost > 0 ? "text-foreground" : "text-subtle")}>{formatCost(cost)}</span>
      </div>
      {!!max && (
        <div aria-hidden className="mt-1 h-1 rounded-full bg-field">
          <div className="h-full rounded-full bg-subtle" style={{ width: `${(cost / max) * 100}%` }} />
        </div>
      )}
      <div className="mt-0.5 truncate text-2xs text-subtle">{details.filter(Boolean).join(" · ")}</div>
    </div>
  );
}

export default memo(function CostDashboard() {
  const [stats, setStats] = useState<UsageStats | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let mounted = true;
    getUsageStats()
      .then((s) => {
        if (mounted) setStats(s);
      })
      .catch(() => {})
      .finally(() => {
        if (mounted) setLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, []);

  if (loading) {
    return <EmptyState title="Loading usage data..." />;
  }

  if (!stats || (stats.total_runs === 0 && stats.runs.length === 0)) {
    return (
      <EmptyState icon={<ChartColumn />} title="No usage data yet">
        Run a pipeline with AI tasks to see stats here.
      </EmptyState>
    );
  }

  const top = Math.max(...stats.top_pipelines.map((p) => p.total_cost_usd), 0);
  const topNode = Math.max(...stats.top_nodes.map((n) => n.cost_usd), 0);

  return (
    <div>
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

      {/* Top Pipelines */}
      {stats.top_pipelines.length > 0 && (
        <SheetSection title="Top Pipelines by Cost" className="gap-3">
          {stats.top_pipelines.map((p) => (
            <CostRow
              key={p.pipeline_name}
              name={p.pipeline_name}
              cost={p.total_cost_usd}
              max={top}
              details={[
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
              cost={n.cost_usd}
              max={topNode}
              details={[
                n.pipeline_name,
                n.started_at && formatTime(n.started_at),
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
              cost={run.cost_usd}
              details={[formatTime(run.started_at), run.duration_secs != null && formatMs(run.duration_secs * 1000)]}
              className="py-2"
            />
          ))
        )}
      </SheetSection>
    </div>
  );
});
