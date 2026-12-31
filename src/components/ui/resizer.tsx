import type { KeyboardEvent, PointerEvent } from "react";
import { cn } from "../../lib/utils";

interface ResizerProps {
  /** The edge of the panel it moves. */
  edge: "left" | "top";
  label: string;
  size: number;
  min: number;
  max: number;
  /** `null`: back to the first size. */
  resize: (size: number | null) => void;
}

/** The edge of a panel: drag it, use the arrows, or double-click to reset it. */
export function Resizer({ edge, label, size, min, max, resize }: ResizerProps) {
  const vertical = edge === "left";

  const drag = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const handle = e.currentTarget;
    const position = (at: { clientX: number; clientY: number }) => (vertical ? at.clientX : at.clientY);
    const start = position(e);
    // What is shown may be smaller than the size asked for, in a small window
    const panel = handle.parentElement?.getBoundingClientRect();
    const from = (vertical ? panel?.width : panel?.height) ?? size;
    const move = (m: globalThis.PointerEvent) => resize(from + start - position(m));
    const stop = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", stop);
      handle.removeEventListener("pointercancel", stop);
    };
    e.preventDefault();
    handle.setPointerCapture(e.pointerId);
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", stop);
    handle.addEventListener("pointercancel", stop);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const step = { [vertical ? "ArrowLeft" : "ArrowUp"]: 24, [vertical ? "ArrowRight" : "ArrowDown"]: -24 }[e.key];
    if (!step) return;
    e.preventDefault();
    resize(size + step);
  };

  return (
    <div
      role="separator"
      tabIndex={0}
      aria-label={label}
      aria-orientation={vertical ? "vertical" : "horizontal"}
      aria-valuenow={size}
      aria-valuemin={min}
      aria-valuemax={max}
      onPointerDown={drag}
      onKeyDown={onKeyDown}
      onDoubleClick={() => resize(null)}
      className={cn(
        "nokey absolute z-20 touch-none transition-colors duration-100 hover:bg-border-strong focus-visible:bg-ring focus-visible:outline-none active:bg-ring",
        vertical ? "inset-y-0 -left-0.5 w-1 cursor-col-resize" : "inset-x-0 -top-0.5 h-1 cursor-row-resize",
      )}
    />
  );
}
