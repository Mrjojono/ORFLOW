import { useRef, type ComponentProps } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { cn } from "../../lib/utils";

/** Shared by everything that holds a value: input, text area, select. */
export const fieldStyles =
  "w-full min-w-0 rounded-md border border-border bg-field px-2.5 text-sm text-foreground transition-colors duration-100 hover:enabled:border-border-strong focus-visible:border-ring focus-visible:outline-1 focus-visible:-outline-offset-1 disabled:cursor-not-allowed disabled:opacity-50";

export function Input({ className, type = "text", ...props }: ComponentProps<"input">) {
  return <input type={type} className={cn(fieldStyles, "h-8", className)} {...props} />;
}

export function Textarea({ className, ...props }: ComponentProps<"textarea">) {
  return <textarea className={cn(fieldStyles, "block resize-none py-1.5 leading-relaxed", className)} {...props} />;
}

/** A number field with our own arrows, since the browser's are hidden. */
export function NumberInput({ className, disabled, ...props }: Omit<ComponentProps<"input">, "type">) {
  const ref = useRef<HTMLInputElement>(null);
  const step = (direction: "stepUp" | "stepDown") => {
    const input = ref.current;
    if (!input) return;
    input[direction]();
    input.dispatchEvent(new Event("input", { bubbles: true })); // React only listens to typing
  };
  const arrow = "flex h-1/2 w-6 items-center justify-center text-subtle hover:bg-hover hover:text-foreground";

  return (
    <div className={cn("relative", className)}>
      <input ref={ref} type="number" disabled={disabled} className={cn(fieldStyles, "h-8 pr-8")} {...props} />
      {!disabled && (
        // The keyboard already has its arrows
        <div aria-hidden className="absolute inset-y-px right-px flex flex-col overflow-hidden rounded-r-md border-l border-border">
          <button type="button" tabIndex={-1} className={arrow} onClick={() => step("stepUp")}><ChevronUp className="size-3" /></button>
          <button type="button" tabIndex={-1} className={arrow} onClick={() => step("stepDown")}><ChevronDown className="size-3" /></button>
        </div>
      )}
    </div>
  );
}
