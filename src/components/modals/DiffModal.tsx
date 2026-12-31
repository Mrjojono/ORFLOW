import type { Pipeline } from "../../types/pipeline";
import { computePipelineDiff } from "../../lib/pipelineDiff";
import DiffList from "./DiffList";

interface DiffModalProps {
  open: boolean;
  saved: Pipeline;
  current: Pipeline;
  onClose: () => void;
}

export default function DiffModal({ open, saved, current, onClose }: DiffModalProps) {
  if (!open) return null;

  const entries = computePipelineDiff(saved, current);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onClick={onClose}>
      <div className="w-full max-w-md rounded-xl border border-zinc-700 bg-zinc-850 shadow-2xl" onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center justify-between border-b border-zinc-700 px-5 py-4">
          <h2 className="text-sm font-semibold text-zinc-100">Unsaved Changes</h2>
          <button onClick={onClose} className="rounded p-1 text-zinc-400 hover:bg-zinc-700 hover:text-zinc-200">
            <svg className="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" strokeWidth={2}>
              <path strokeLinecap="round" strokeLinejoin="round" d="M6 18L18 6M6 6l12 12" />
            </svg>
          </button>
        </div>
        <div className="max-h-80 overflow-y-auto p-5">
          {entries.length === 0 ? (
            <p className="text-sm text-zinc-500">No changes detected.</p>
          ) : (
            <DiffList entries={entries} />
          )}
        </div>
        <div className="border-t border-zinc-700 px-5 py-3">
          <div className="flex items-center gap-2 text-xs text-zinc-500">
            <span className="text-green-400">{entries.filter((e) => e.type === "added").length} added</span>
            <span className="text-zinc-600">|</span>
            <span className="text-amber-400">{entries.filter((e) => e.type === "changed").length} changed</span>
            <span className="text-zinc-600">|</span>
            <span className="text-red-400">{entries.filter((e) => e.type === "removed").length} removed</span>
          </div>
        </div>
      </div>
    </div>
  );
}
