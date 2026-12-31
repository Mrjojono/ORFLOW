import type { DiffEntry } from "../../lib/pipelineDiff";

const typeColors: Record<DiffEntry["type"], string> = {
  added: "text-green-400",
  removed: "text-red-400",
  changed: "text-amber-400",
};

const typeLabels: Record<DiffEntry["type"], string> = {
  added: "+",
  removed: "-",
  changed: "~",
};

const categoryBadgeColors: Record<DiffEntry["category"], string> = {
  node: "bg-violet-500/20 text-violet-400",
  edge: "bg-blue-500/20 text-blue-400",
  variable: "bg-emerald-500/20 text-emerald-400",
  meta: "bg-zinc-500/20 text-zinc-400",
};

export default function DiffList({ entries }: { entries: DiffEntry[] }) {
  return (
    <div className="flex flex-col gap-2">
      {entries.map((entry, i) => (
        <div key={i} className="flex items-start gap-2 rounded border border-zinc-700/50 bg-zinc-800 px-3 py-2">
          <span className={`mt-0.5 font-mono text-xs font-bold ${typeColors[entry.type]}`}>
            {typeLabels[entry.type]}
          </span>
          <div className="flex-1 min-w-0">
            <div className="text-xs text-zinc-200">{entry.description}</div>
          </div>
          <span className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium ${categoryBadgeColors[entry.category]}`}>
            {entry.category}
          </span>
        </div>
      ))}
    </div>
  );
}
