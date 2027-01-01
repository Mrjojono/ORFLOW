import { ShieldQuestionMark } from "lucide-react";
import { useElapsed } from "../../hooks/useElapsed";
import { stopOne } from "../../lib/actions";
import { doing, type AgentStep } from "../../lib/agents";
import { formatCost, formatDuration, formatMs, formatTokens } from "../../lib/format";
import { cn } from "../../lib/utils";
import { useUIStore } from "../../stores/uiStore";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { StatusIcon } from "../ui/status";

export function AgentIcon({ status, className }: { status: AgentStep["status"]; className?: string }) {
  if (status === "waiting") return <ShieldQuestionMark aria-hidden className={cn("size-3.5 shrink-0 text-warning", className)} />;
  return <StatusIcon status={status} className={className} />;
}

/** Time it has been at work, or that it took. */
export function AgentTime({ step }: { step: AgentStep }) {
  const live = step.status === "running" || step.status === "waiting";
  const elapsed = useElapsed(step.result?.started_at, live);
  const { started_at, finished_at } = step.result ?? {};
  if (live) return <>{elapsed == null ? "" : formatMs(elapsed * 1000)}</>;
  return <>{started_at && finished_at ? formatDuration(started_at, finished_at) : ""}</>;
}

/** What it read and wrote, or only what it read while it works. */
export const agentTokens = ({ result, work }: AgentStep) =>
  result?.tokens ? formatTokens(result.tokens) : work.read > 0 ? formatTokens({ input: work.read, output: 0 }) : "";

/** One agent of a run: who it is, what it does, what it takes. Opens its details. */
export default function AgentLine({ run, step }: { run: string; step: AgentStep }) {
  const isWatched = useUIStore((s) => s.watched?.run === run && s.watched.step === step.id);
  const watch = useUIStore((s) => s.watch);
  const name = step.result?.node_name || step.id;
  const live = step.status === "running";
  return (
    <div
      data-agent={step.id}
      className={cn("relative flex h-9 items-center gap-2.5 border-t border-border-subtle pr-4 pl-10 text-xs text-subtle tabular-nums hover:bg-hover", isWatched && "bg-hover")}
    >
      {/* Over the whole line, under its button */}
      <button
        type="button"
        aria-label={`Details of ${name}`}
        aria-pressed={isWatched}
        onClick={() => watch(isWatched ? null : { run, step: step.id })}
        className="absolute inset-0 rounded-none focus-visible:-outline-offset-2"
      />
      <AgentIcon status={step.status} />
      <span className="max-w-[35%] min-w-0 shrink-0 truncate text-sm text-foreground">{name}</span>
      {step.work.agent && <Badge>{step.work.agent}</Badge>}
      <span className={cn("min-w-0 flex-1 truncate", live && "text-secondary")}>{doing(step)}</span>
      <span className="shrink-0">{agentTokens(step)}</span>
      <span className="w-12 shrink-0 text-right"><AgentTime step={step} /></span>
      <span className="w-12 shrink-0 text-right">{step.result?.cost_usd ? formatCost(step.result.cost_usd) : ""}</span>
      <span className="flex w-14 shrink-0 justify-end">
        {live && (
          <Button size="xs" variant="danger" className="relative" aria-label={`Stop ${name}`} onClick={() => void stopOne(run, step.id)}>Stop</Button>
        )}
      </span>
    </div>
  );
}
