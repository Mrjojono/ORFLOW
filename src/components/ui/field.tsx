import { useId, type ComponentProps, type ReactNode } from "react";
import { CircleAlert } from "lucide-react";
import { cn } from "../../lib/utils";

export function Label({ className, ...props }: ComponentProps<"label">) {
  return <label className={cn("text-xs font-medium text-muted", className)} {...props} />;
}

export function Hint({ className, ...props }: ComponentProps<"p">) {
  return <p className={cn("text-xs text-subtle", className)} {...props} />;
}

interface FieldProps {
  id?: string;
  label: ReactNode;
  /** Shown after the label, outside of it. */
  help?: ReactNode;
  /** Shown at the end of the label's line. */
  action?: ReactNode;
  hint?: ReactNode;
  className?: string;
  /** Receives the id to give to the control, so that the label is tied to it. */
  children: (id: string) => ReactNode;
}

/** A label, its control and a line of explanation. */
export function Field({ id, label, help, action, hint, className, children }: FieldProps) {
  const auto = useId();
  const controlId = id ?? auto;
  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <div className="flex min-h-5 items-center gap-1.5">
        <Label htmlFor={controlId}>{label}</Label>
        {help}
        {action && <div className="ml-auto flex">{action}</div>}
      </div>
      {children(controlId)}
      {hint && <Hint>{hint}</Hint>}
    </div>
  );
}

/** What went wrong, next to where it did. */
export function ErrorBox({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <div role="alert" className={cn("flex items-start gap-2 rounded-md border border-border bg-field px-3 py-2 text-xs break-words text-secondary", className)}>
      <CircleAlert aria-hidden className="mt-px size-3.5 shrink-0 text-danger" />
      <span className="min-w-0">{children}</span>
    </div>
  );
}
