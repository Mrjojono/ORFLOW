import { Minus, Pencil, Plus, type LucideIcon } from "lucide-react";
import type { DiffEntry } from "../../lib/pipelineDiff";
import { Badge } from "../ui/badge";
import { cn } from "../../lib/utils";

export const diffTypes: Record<DiffEntry["type"], { icon: LucideIcon; color: string }> = {
  added: { icon: Plus, color: "text-success" },
  removed: { icon: Minus, color: "text-danger" },
  changed: { icon: Pencil, color: "text-warning" },
};

export default function DiffList({ entries }: { entries: DiffEntry[] }) {
  return (
    <ul className="divide-y divide-border-subtle rounded-md border border-border bg-field">
      {entries.map((entry, i) => {
        const { icon: Icon, color } = diffTypes[entry.type];
        return (
          <li key={i} className="flex items-start gap-2.5 px-3 py-2">
            <Icon aria-label={entry.type} className={cn("mt-0.5 size-3.5 shrink-0", color)} />
            <span className="min-w-0 flex-1 text-xs break-words text-secondary">{entry.description}</span>
            <Badge>{entry.category}</Badge>
          </li>
        );
      })}
    </ul>
  );
}
