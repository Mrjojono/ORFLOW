import type { ReactNode } from "react";
import { cn } from "../../lib/utils";

/** A small label above what it says. To put in a `dl`. */
export function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-2xs text-subtle">{label}</dt>
      <dd className="truncate text-sm text-foreground tabular-nums">{children || "—"}</dd>
    </div>
  );
}

export const outputBox = "overflow-y-auto rounded-md border border-border bg-background px-2.5 py-2 text-2xs leading-relaxed break-words whitespace-pre-wrap";

/** More would slow the window down, and nobody reads it here. */
const LONGEST = 20_000;

/** What a step gave, as it is. */
export function OutputBox({ className, children }: { className?: string; children: string }) {
  const isCut = children.length > LONGEST;
  return (
    <pre className={cn(outputBox, "font-mono text-secondary", className)}>
      {isCut ? `${children.slice(0, LONGEST)}\n\n(${children.length - LONGEST} more characters: see it in the studio)` : children}
    </pre>
  );
}
