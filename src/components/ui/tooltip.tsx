import type { ReactNode } from "react";
import { Tooltip as TooltipPrimitive } from "radix-ui";

/** A short explanation, on hover or with the keyboard focus. */
export function Tooltip({ text, children }: { text: ReactNode; children: ReactNode }) {
  return (
    <TooltipPrimitive.Provider delayDuration={150}>
      <TooltipPrimitive.Root>
        <TooltipPrimitive.Trigger
          asChild
          // Without this a click hides the text it is meant to show
          onPointerDown={(e) => e.preventDefault()}
          onClick={(e) => e.preventDefault()}
        >
          {children}
        </TooltipPrimitive.Trigger>
        <TooltipPrimitive.Portal>
          <TooltipPrimitive.Content
            sideOffset={5}
            collisionPadding={8}
            className="z-[60] max-w-56 animate-enter rounded-md border border-border bg-elevated px-2.5 py-1.5 text-xs text-secondary shadow-float"
          >
            {text}
          </TooltipPrimitive.Content>
        </TooltipPrimitive.Portal>
      </TooltipPrimitive.Root>
    </TooltipPrimitive.Provider>
  );
}
