import {
  CircleHelp, Clock, GitBranch, Globe, Layers, Merge, MessageCircleQuestionMark, MessageSquareText, Repeat, ShieldCheck, Sparkles, Split, SquareTerminal, Workflow, Zap,
  type LucideIcon,
} from "lucide-react";
import { nodeType } from "../../../lib/nodeTypes";
import { cn } from "../../../lib/utils";

/** The icons a type can ask for, and their tint (a token of globals.css, so that it follows the theme). */
const ICONS: Record<string, [LucideIcon, string]> = {
  sparkles: [Sparkles, "var(--node-ai)"],
  message: [MessageCircleQuestionMark, "var(--node-ai)"],
  terminal: [SquareTerminal, "var(--node-shell)"],
  globe: [Globe, "var(--node-sub)"],
  git: [GitBranch, "var(--node-git)"],
  split: [Split, "var(--node-approval)"],
  merge: [Merge, "var(--node-parallel)"],
  layers: [Layers, "var(--node-parallel)"],
  repeat: [Repeat, "var(--node-loop)"],
  shield: [ShieldCheck, "var(--node-approval)"],
  workflow: [Workflow, "var(--node-sub)"],
  clock: [Clock, "var(--node-sub)"],
  zap: [Zap, "var(--node-ai)"],
  note: [MessageSquareText, "var(--node-comment)"],
};
const UNKNOWN: [LucideIcon, string] = [CircleHelp, "var(--node-comment)"];

/** The icon of a step type, in its tint: the only place where that tint is used on a step. */
export default function NodeIcon({ type, className }: { type: string; className?: string }) {
  const [Icon, color] = ICONS[nodeType(type).icon] ?? UNKNOWN;
  return <Icon aria-hidden strokeWidth={1.75} className={cn("size-4 shrink-0", className)} style={{ color }} />;
}

/** The same icon in a flat square. */
export function NodeIconTile({ type, small }: { type: string; small?: boolean }) {
  return (
    <span className={cn("flex shrink-0 items-center justify-center rounded-sm bg-background", small ? "size-5" : "size-7")}>
      <NodeIcon type={type} className={small ? "size-3" : undefined} />
    </span>
  );
}
