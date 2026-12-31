import { Ban, Check, CircleDashed, CircleDollarSign, Loader, Minus, X, type LucideIcon } from "lucide-react";
import { cn } from "../../lib/utils";

/** How each state of a run or a step looks. The only place where state colours are chosen. */
const STATES: Record<string, { icon: LucideIcon; color: string }> = {
  pending: { icon: CircleDashed, color: "text-subtle" },
  running: { icon: Loader, color: "text-info" },
  success: { icon: Check, color: "text-success" },
  failed: { icon: X, color: "text-danger" },
  cancelled: { icon: Ban, color: "text-warning" },
  interrupted: { icon: Ban, color: "text-warning" },
  budget_exceeded: { icon: CircleDollarSign, color: "text-warning" },
  skipped: { icon: Minus, color: "text-subtle" },
};

const stateOf = (status: string) => STATES[status.toLowerCase()] ?? STATES.pending;

export const statusColor = (status: string) => stateOf(status).color;

export function StatusIcon({ status, className }: { status: string; className?: string }) {
  const { icon: Icon, color } = stateOf(status);
  const running = status.toLowerCase() === "running";
  return <Icon aria-hidden strokeWidth={2.5} className={cn("size-3.5 shrink-0", color, running && "animate-spin [animation-duration:2s]", className)} />;
}

/** Icon and name of a state. */
export function Status({ status, label = status, className }: { status: string; label?: string; className?: string }) {
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-1.5 text-xs font-medium", statusColor(status), className)}>
      <StatusIcon status={status} />
      {label}
    </span>
  );
}
