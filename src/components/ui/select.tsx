import type { ReactNode } from "react";
import { Select as SelectPrimitive } from "radix-ui";
import { Check, ChevronsUpDown } from "lucide-react";
import { cn } from "../../lib/utils";
import { fieldStyles } from "./input";

export interface SelectOption {
  value: string;
  label: string;
  /** Small text on the right of the list. */
  hint?: ReactNode;
}

interface SelectProps {
  value: string;
  onValueChange: (value: string) => void;
  options: SelectOption[];
  id?: string;
  "aria-label"?: string;
  className?: string;
  size?: "sm" | "md";
}

/** Radix keeps the empty string for "nothing chosen": here it is a choice like any other. */
const EMPTY = "\0empty";

export function Select({ value, onValueChange, options, id, className, size = "md", ...aria }: SelectProps) {
  const current = options.find((o) => o.value === value);
  return (
    <SelectPrimitive.Root value={value || EMPTY} onValueChange={(v) => onValueChange(v === EMPTY ? "" : v)}>
      <SelectPrimitive.Trigger
        id={id}
        {...aria}
        className={cn(
          fieldStyles,
          "nokey flex items-center justify-between gap-2 text-left data-[state=open]:border-ring",
          size === "sm" ? "h-7 px-2 text-xs" : "h-8",
          className,
        )}
      >
        {/* A value that is not in the list is shown as it is, not hidden */}
        <span className="truncate">
          <SelectPrimitive.Value>{current?.label ?? value}</SelectPrimitive.Value>
        </span>
        <ChevronsUpDown className="size-3.5 shrink-0 text-subtle" />
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={4}
          collisionPadding={8}
          className="nokey z-[60] max-h-(--radix-select-content-available-height) min-w-(--radix-select-trigger-width) max-w-80 animate-enter overflow-hidden rounded-lg border border-border bg-elevated shadow-float"
        >
          <SelectPrimitive.Viewport className="p-1">
            {options.map((o) => (
              <SelectPrimitive.Item
                key={o.value}
                value={o.value || EMPTY}
                className={cn(
                  "flex cursor-pointer items-center gap-2 rounded-md px-2 text-secondary outline-none select-none data-[highlighted]:bg-hover data-[highlighted]:text-foreground data-[state=checked]:text-foreground",
                  size === "sm" ? "h-7 text-xs" : "h-8 text-sm",
                )}
              >
                <span className="min-w-0 flex-1 truncate">
                  <SelectPrimitive.ItemText>{o.label}</SelectPrimitive.ItemText>
                </span>
                {o.hint && <span className="text-2xs text-subtle">{o.hint}</span>}
                <span className="flex size-3.5 shrink-0 items-center">
                  <SelectPrimitive.ItemIndicator>
                    <Check className="size-3.5" />
                  </SelectPrimitive.ItemIndicator>
                </span>
              </SelectPrimitive.Item>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}
