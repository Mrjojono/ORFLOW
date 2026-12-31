import { GitBranch, Layers, MessageSquareText, Repeat, ShieldCheck, Sparkles, SquareTerminal, Workflow, type LucideIcon } from "lucide-react";
import { NODE_TYPE_META, type NodeType } from "../../../types/pipeline";
import { cn } from "../../../lib/utils";

const ICONS: Record<NodeType, LucideIcon> = {
  "ai-task": Sparkles,
  "shell": SquareTerminal,
  "git": GitBranch,
  "parallel": Layers,
  "loop": Repeat,
  "approval-gate": ShieldCheck,
  "sub-pipeline": Workflow,
  "comment": MessageSquareText,
};

/** The icon of a step type, in its tint: the only place where that tint is used on a step. */
export default function NodeIcon({ type, className }: { type: NodeType; className?: string }) {
  const Icon = ICONS[type];
  return <Icon aria-hidden strokeWidth={1.75} className={cn("size-4 shrink-0", className)} style={{ color: NODE_TYPE_META[type].color }} />;
}

/** The same icon in a flat square. */
export function NodeIconTile({ type, small }: { type: NodeType; small?: boolean }) {
  return (
    <span className={cn("flex shrink-0 items-center justify-center rounded-sm bg-background", small ? "size-5" : "size-7")}>
      <NodeIcon type={type} className={small ? "size-3" : undefined} />
    </span>
  );
}
