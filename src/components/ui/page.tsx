import type { ReactNode } from "react";
import { cn } from "../../lib/utils";

/** A module of the app: its title, its actions, and a column that scrolls. `wide`: as wide as the window. */
export function Page({ title, description, actions, wide, children }: { title: string; description?: ReactNode; actions?: ReactNode; wide?: boolean; children: ReactNode }) {
  return (
    <main className="nokey absolute inset-0 overflow-y-auto bg-background">
      <div className={cn("mx-auto flex min-h-full w-full flex-col px-6 py-6", !wide && "max-w-4xl")}>
        <div className="mb-6 flex min-h-8 items-start justify-between gap-4">
          <div className="min-w-0">
            <h1 className="text-lg font-semibold text-foreground">{title}</h1>
            {description && <p className="mt-0.5 text-sm text-subtle">{description}</p>}
          </div>
          {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
        </div>
        {children}
      </div>
    </main>
  );
}

/** A titled list of lines, on its own surface. */
export function Block({ title, action, className, children }: { title?: ReactNode; action?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <section className="mb-6">
      {title && (
        <div className="mb-2 flex min-h-7 items-center justify-between gap-2">
          <h2 className="text-sm font-semibold text-foreground">{title}</h2>
          {action}
        </div>
      )}
      <div className={cn("divide-y divide-border-subtle overflow-hidden rounded-lg border border-border bg-surface", className)}>{children}</div>
    </section>
  );
}
