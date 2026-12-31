import { useEffect, useRef } from "react";
import { useUIStore } from "../../stores/uiStore";
import DiffList from "./DiffList";

const STYLES = {
  primary: "bg-violet-600 text-white hover:bg-violet-500",
  danger: "bg-red-600/20 text-red-300 hover:bg-red-600/30",
  default: "bg-zinc-800 text-zinc-300 hover:bg-zinc-700",
};

/** Shows the question raised by `useUIStore.ask`. `window.confirm` cannot be used: Tauri makes it async. */
export default function DialogHost() {
  const dialog = useUIStore((s) => s.dialog);
  const answer = useUIStore((s) => s.answer);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!dialog) return;
    const previous = document.activeElement as HTMLElement | null;
    const buttons = () => [...(ref.current?.querySelectorAll("button") ?? [])];
    buttons()[0]?.focus(); // the first choice changes nothing

    // Keep the app's shortcuts (save, undo, delete…) from acting behind the dialog.
    const onKeyDown = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === "Escape") answer(null);
      if (e.key === "Tab") {
        e.preventDefault();
        const all = buttons();
        const step = e.shiftKey ? all.length - 1 : 1;
        all[(all.indexOf(document.activeElement as HTMLButtonElement) + step) % all.length]?.focus();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      previous?.focus();
    };
  }, [dialog, answer]);

  if (!dialog) return null;

  return (
    <div
      className="fixed inset-0 z-[100] flex items-center justify-center bg-black/60"
      onMouseDown={(e) => e.target === e.currentTarget && answer(null)}
    >
      <div
        ref={ref}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="dialog-title"
        aria-describedby="dialog-message"
        className="w-full max-w-md rounded-xl border border-zinc-700 bg-zinc-900 p-5 shadow-2xl"
      >
        <h2 id="dialog-title" className="text-sm font-semibold text-zinc-100">{dialog.title}</h2>
        <p id="dialog-message" className="mt-2 text-sm break-words text-zinc-400">{dialog.message}</p>
        {dialog.preview && (
          <pre className="mt-3 max-h-60 overflow-auto rounded bg-black/40 p-2 font-mono text-[11px] break-all whitespace-pre-wrap text-zinc-300">
            {dialog.preview}
          </pre>
        )}
        {dialog.changes && (
          <div className="mt-3 max-h-60 overflow-y-auto">
            <DiffList entries={dialog.changes} />
          </div>
        )}
        <div className="mt-5 flex justify-end gap-2">
          {dialog.buttons.map((b) => (
            <button
              key={b.value}
              onClick={() => answer(b.value)}
              className={`rounded-lg px-3 py-1.5 text-xs font-medium focus-visible:ring-2 focus-visible:ring-violet-400 focus-visible:outline-none ${STYLES[b.style ?? "default"]}`}
            >
              {b.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
