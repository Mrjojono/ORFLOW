import { Check, CircleDot, CornerDownRight, X } from "lucide-react";
import { formatDuration } from "../../lib/format";
import type { Work } from "../../types/run";
import { cn } from "../../lib/utils";

/** The tools an agent used, the last one first. `live`: it is still at work. */
export default function ToolList({ work, live, className }: { work: Work; live: boolean; className?: string }) {
  const earlier = work.tool_count - work.tools.length;
  return (
    <div className={cn("overflow-y-auto", className)}>
      <ul className="flex flex-col">
        {[...work.tools].reverse().map((tool, i) => {
          const open = live && !tool.finished_at;
          const Icon = tool.failed ? X : open ? CircleDot : Check;
          // Equal when its end is not known: the program was stopped
          const isTimed = tool.finished_at && tool.finished_at !== tool.started_at;
          return (
            <li key={`${tool.id}-${i}`} className="flex min-h-6 items-center gap-2 text-2xs">
              {tool.parent && <CornerDownRight className="size-3 shrink-0 text-subtle" aria-label="By an agent that Claude started" />}
              <Icon
                strokeWidth={2.5}
                aria-label={tool.failed ? "Failed" : open ? "In progress" : "Done"}
                className={cn("size-3 shrink-0", tool.failed ? "text-danger" : open ? "text-info" : "text-subtle")}
              />
              <span className="shrink-0 font-medium text-secondary">{tool.name}</span>
              <span title={tool.target} className="min-w-0 flex-1 truncate font-mono text-muted">{tool.target}</span>
              {isTimed && <span className="shrink-0 text-subtle tabular-nums">{formatDuration(tool.started_at, tool.finished_at!)}</span>}
            </li>
          );
        })}
      </ul>
      {earlier > 0 && <p className="pt-1 text-2xs text-subtle">{earlier} earlier ones are in the log</p>}
    </div>
  );
}
