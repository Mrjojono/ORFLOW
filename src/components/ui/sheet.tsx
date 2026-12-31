import type { ComponentProps, ReactNode } from "react";
import { cn } from "../../lib/utils";

/*
 * The parts of a side panel: a body made of sections, then the actions, always in view.
 * The panel is not a modal window: the canvas next to it stays usable.
 */

export function SheetBody({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("min-h-0 flex-1 overflow-x-hidden overflow-y-auto", className)} {...props} />;
}

interface SectionProps {
  title?: ReactNode;
  action?: ReactNode;
  description?: ReactNode;
  className?: string;
  children?: ReactNode;
}

export function SheetSection({ title, action, description, className, children }: SectionProps) {
  return (
    <section className="border-b border-border-subtle px-4 py-4 last:border-b-0">
      {title && (
        <div className="mb-3">
          <div className="flex min-h-6 items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-foreground">{title}</h3>
            {action}
          </div>
          {description && <p className="mt-1 text-xs text-subtle">{description}</p>}
        </div>
      )}
      <div className={cn("flex flex-col gap-4", className)}>{children}</div>
    </section>
  );
}

/** Actions of the panel: the main one on the right. */
export function SheetFooter({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("flex shrink-0 items-center gap-2 border-t border-border px-4 py-3", className)} {...props} />;
}

export function EmptyState({ icon, title, children, className }: { icon?: ReactNode; title: ReactNode; children?: ReactNode; className?: string }) {
  return (
    <div className={cn("flex h-full flex-col items-center justify-center gap-1 p-8 text-center", className)}>
      {icon && <div className="mb-2 flex size-9 items-center justify-center rounded-md border border-border bg-hover text-subtle [&_svg]:size-4">{icon}</div>}
      <p className="text-sm text-muted">{title}</p>
      {children && <div className="text-xs text-subtle">{children}</div>}
    </div>
  );
}
