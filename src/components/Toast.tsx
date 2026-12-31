import { useEffect } from "react";
import { CircleX, Info, TriangleAlert, type LucideIcon } from "lucide-react";
import { useUIStore, type Toast } from "../stores/uiStore";
import { CloseButton } from "./ui/button";
import { cn } from "../lib/utils";

const levels: Record<Toast["level"], { icon: LucideIcon; color: string }> = {
  error: { icon: CircleX, color: "text-danger" },
  warning: { icon: TriangleAlert, color: "text-warning" },
  info: { icon: Info, color: "text-info" },
};

export default function ToastStack() {
  const toasts = useUIStore((s) => s.toasts);
  const removeToast = useUIStore((s) => s.removeToast);

  // `data-toasts` and the pointer events: they stay usable while a window is open
  return (
    <div data-toasts role="status" className="pointer-events-auto fixed right-4 bottom-12 z-[70] flex flex-col gap-2">
      {toasts.map((toast) => (
        <ToastItem key={toast.id} {...toast} onDismiss={removeToast} />
      ))}
    </div>
  );
}

function ToastItem({ id, message, level, onClick, onDismiss }: Toast & { onDismiss: (id: string) => void }) {
  useEffect(() => {
    const timer = setTimeout(() => onDismiss(id), 8000);
    return () => clearTimeout(timer);
  }, [id, onDismiss]);

  const { icon: Icon, color } = levels[level];
  return (
    <div className="flex w-90 max-w-[calc(100vw-2rem)] animate-enter items-start gap-2.5 rounded-lg border border-border bg-elevated py-2.5 pr-2 pl-3 shadow-float">
      <Icon aria-hidden className={cn("mt-px size-4 shrink-0", color)} />
      {onClick ? (
        <button
          onClick={() => { onClick(); onDismiss(id); }}
          className="min-w-0 flex-1 text-left text-xs leading-relaxed break-words text-secondary underline decoration-dotted underline-offset-2 hover:text-foreground"
        >
          {message} <span className="text-2xs text-subtle">(click to locate)</span>
        </button>
      ) : (
        <p className="min-w-0 flex-1 text-xs leading-relaxed break-words text-secondary">{message}</p>
      )}
      <CloseButton size="icon-xs" onClick={() => onDismiss(id)} aria-label="Dismiss" className="-mt-0.5" />
    </div>
  );
}
