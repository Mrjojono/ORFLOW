import { useProjectStore } from "../../stores/projectStore";
import { useTriggerStore } from "../../stores/triggerStore";
import { stopTrigger } from "../../lib/actions";
import { formatMoment, formatNext } from "../../lib/format";
import { folderName } from "../../lib/runs";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Block } from "../ui/page";
import { StatusIcon } from "../ui/status";

/** Pipelines that may start by themselves, in every project. */
export default function Planned() {
  const open = useProjectStore((s) => s.currentProject?.path);
  const triggers = useTriggerStore((s) => s.triggers);
  if (triggers.length === 0) return null;
  return (
    <Block title="Start by themselves">
      {triggers.map((t) => (
        <div key={`${t.project_path}\n${t.pipeline_id}`} data-trigger={t.pipeline_id} className="flex items-center gap-3 px-4 py-3">
          <StatusIcon status={t.problem ? "failed" : "queued"} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <span className="min-w-0 truncate text-sm font-medium text-foreground">{t.pipeline_name ?? "A pipeline"}</span>
              {t.project_path !== open && <Badge title={t.project_path}>{folderName(t.project_path)}</Badge>}
            </div>
            <div className="mt-0.5 flex flex-wrap gap-x-3 text-xs text-subtle tabular-nums">
              <span className={t.problem ? "text-danger" : "text-secondary"}>
                {t.problem ?? (t.next_at ? `Next: ${formatNext(t.next_at)}` : "When files change")}
              </span>
              {t.last_run_at && <span>Last started: {formatMoment(t.last_run_at)}</span>}
              {t.missed && <span>Not started at {formatMoment(t.missed.at)}: {t.missed.why}</span>}
            </div>
          </div>
          <Button size="sm" variant="outline" onClick={() => void stopTrigger(t)}>Turn off</Button>
        </div>
      ))}
    </Block>
  );
}
