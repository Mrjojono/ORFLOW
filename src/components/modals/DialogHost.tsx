import { useEffect, useRef } from "react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { useUIStore } from "../../stores/uiStore";
import { Button } from "../ui/button";
import { DialogFooter, dialogBox, dialogOverlay } from "../ui/dialog";
import { cn } from "../../lib/utils";
import DiffList from "./DiffList";

const VARIANTS = { primary: "primary", danger: "destructive", default: "outline" } as const;

/** Shows the question raised by `useUIStore.ask`. `window.confirm` cannot be used: Tauri makes it async. */
export default function DialogHost() {
  const dialog = useUIStore((s) => s.dialog);
  const answer = useUIStore((s) => s.answer);
  const ref = useRef<HTMLDivElement>(null);

  // Keep the app's shortcuts (save, undo, delete…) from acting behind the dialog.
  useEffect(() => {
    if (!dialog) return;
    const outside = (e: KeyboardEvent) => {
      if (e.key !== "Escape" && !ref.current?.contains(e.target as Node)) e.stopPropagation();
    };
    const inside = (e: KeyboardEvent) => e.stopPropagation(); // once the dialog itself has seen the key
    window.addEventListener("keydown", outside, true);
    document.addEventListener("keydown", inside);
    return () => {
      window.removeEventListener("keydown", outside, true);
      document.removeEventListener("keydown", inside);
    };
  }, [dialog]);

  if (!dialog) return null;
  const hasPrimary = dialog.buttons.some((b) => b.style === "primary");

  return (
    <DialogPrimitive.Root open onOpenChange={(open) => !open && answer(null)}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={cn(dialogOverlay, "z-[80]")} />
        <DialogPrimitive.Content
          key={`${dialog.title}\n${dialog.message}`}
          ref={ref}
          role="alertdialog"
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            ref.current?.querySelector<HTMLElement>("[data-answers] button")?.focus(); // the first choice changes nothing
          }}
          className={cn(dialogBox, "z-[80] max-w-md")}
        >
          <div className="min-h-0 overflow-y-auto px-5 pt-5 pb-5">
            <DialogPrimitive.Title className="text-sm font-semibold text-foreground">{dialog.title}</DialogPrimitive.Title>
            <DialogPrimitive.Description className="mt-1.5 text-sm break-words text-muted">{dialog.message}</DialogPrimitive.Description>
            {dialog.preview && (
              <pre className="mt-3 max-h-60 overflow-auto rounded-md border border-border bg-background p-2.5 font-mono text-2xs break-all whitespace-pre-wrap text-secondary">
                {dialog.preview}
              </pre>
            )}
            {dialog.changes && (
              <div className="mt-3 max-h-60 overflow-y-auto">
                <DiffList entries={dialog.changes} />
              </div>
            )}
          </div>
          <DialogFooter data-answers className="flex-wrap">
            {dialog.buttons.map((b) => (
              // One filled button at most: next to a main action, a dangerous one is only outlined
              <Button key={b.value} variant={b.style === "danger" && hasPrimary ? "danger" : VARIANTS[b.style ?? "default"]} onClick={() => answer(b.value)}>
                {b.label}
              </Button>
            ))}
          </DialogFooter>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
