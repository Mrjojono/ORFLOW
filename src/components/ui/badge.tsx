import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";

/** A neutral tag. Its meaning is in the text, not in a colour. */
export function Badge({ className, ...props }: ComponentProps<"span">) {
  return (
    <span
      className={cn("inline-flex h-4.5 shrink-0 items-center gap-1 rounded-sm border border-border px-1.5 text-2xs font-medium text-muted", className)}
      {...props}
    />
  );
}
