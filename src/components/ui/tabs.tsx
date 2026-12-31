import type { ReactNode } from "react";
import { Tabs as TabsPrimitive, ToggleGroup } from "radix-ui";
import { cn } from "../../lib/utils";

interface Choice<T extends string> {
  value: T;
  label: ReactNode;
}

interface ChoiceProps<T extends string> {
  value: T;
  onValueChange: (value: T) => void;
  items: Choice<T>[];
  "aria-label"?: string;
  className?: string;
}

/** Underlined tabs, on top of a list. The content below is up to the caller. */
export function Tabs<T extends string>({ value, onValueChange, items, className, ...aria }: ChoiceProps<T>) {
  return (
    <TabsPrimitive.Root value={value} onValueChange={(v) => onValueChange(v as T)}>
      <TabsPrimitive.List {...aria} className={cn("flex gap-4 border-b border-border px-4", className)}>
        {items.map((t) => (
          <TabsPrimitive.Trigger
            key={t.value}
            value={t.value}
            className="nokey -mb-px border-b border-transparent py-2 text-xs font-medium text-subtle transition-colors duration-100 hover:text-foreground focus-visible:-outline-offset-2 data-[state=active]:border-ring data-[state=active]:text-foreground"
          >
            {t.label}
          </TabsPrimitive.Trigger>
        ))}
      </TabsPrimitive.List>
    </TabsPrimitive.Root>
  );
}

/** A few exclusive choices side by side. */
export function Segmented<T extends string>({ value, onValueChange, items, className, ...aria }: ChoiceProps<T>) {
  return (
    <ToggleGroup.Root
      type="single"
      value={value}
      onValueChange={(v) => v && onValueChange(v as T)} // a second click does not empty the choice
      {...aria}
      className={cn("flex h-7 items-center gap-0.5 rounded-md border border-border bg-field p-0.5", className)}
    >
      {items.map((t) => (
        <ToggleGroup.Item
          key={t.value}
          value={t.value}
          className="nokey flex h-full flex-1 items-center justify-center gap-1.5 rounded-sm px-2 text-xs font-medium whitespace-nowrap text-subtle transition-colors duration-100 hover:text-foreground data-[state=on]:bg-active data-[state=on]:text-foreground"
        >
          {t.label}
        </ToggleGroup.Item>
      ))}
    </ToggleGroup.Root>
  );
}
