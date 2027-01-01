import { formatDuration, formatMoment } from "../../lib/format";
import { unusual } from "../../lib/runs";
import { useUIStore } from "../../stores/uiStore";
import type { RunRow } from "../../types/run";
import { Badge } from "../ui/badge";
import { StatusIcon } from "../ui/status";

/** A run that is over, in one line: its name leads to its details. */
export default function RunLine({ row }: { row: RunRow }) {
  const open = () => {
    const { examine, setHistoryView, goTo } = useUIStore.getState();
    examine(row.id);
    setHistoryView("runs");
    goTo("history");
  };
  return (
    <div className="flex items-center gap-3 px-4 py-2 text-xs text-subtle tabular-nums">
      <StatusIcon status={row.status} />
      <button type="button" onClick={open} className="min-w-0 truncate text-sm text-secondary hover:text-foreground hover:underline">{row.pipeline_name}</button>
      <span className="flex min-w-0 flex-1 gap-1.5">{unusual(row.how).map((label) => <Badge key={label}>{label}</Badge>)}</span>
      {row.finished_at && <span>{formatDuration(row.started_at, row.finished_at)}</span>}
      <span className="min-w-28 text-right whitespace-nowrap">{formatMoment(row.started_at)}</span>
    </div>
  );
}
