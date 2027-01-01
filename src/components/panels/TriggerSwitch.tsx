import { useState } from "react";
import { CalendarClock } from "lucide-react";
import { useTrigger } from "../../hooks/useTrigger";
import { allowTrigger, saveCurrent } from "../../lib/actions";
import { formatNext, formatMoment } from "../../lib/format";
import { usePipelineStore } from "../../stores/pipelineStore";
import { Button } from "../ui/button";
import { Switch } from "../ui/checkbox";
import { ErrorBox } from "../ui/field";

/** Lets the open pipeline start by itself on this computer. `wanted`: it says when. */
export default function TriggerSwitch({ wanted }: { wanted: boolean }) {
  const trigger = useTrigger();
  const dirty = usePipelineStore((s) => s.dirty);
  const [busy, setBusy] = useState(false);
  if (!wanted && !trigger) return null;

  const change = async (on: boolean) => {
    setBusy(true);
    await allowTrigger(on);
    setBusy(false);
  };
  return (
    <div className="flex flex-col gap-2 rounded-lg border border-border bg-elevated p-3">
      <div className="flex items-center gap-3">
        <label htmlFor="starts-by-itself" className="min-w-0 flex-1 cursor-pointer text-sm font-medium text-foreground">Start by itself</label>
        <Switch id="starts-by-itself" checked={!!trigger} disabled={busy} onCheckedChange={(on) => void change(on)} />
      </div>
      {trigger?.problem ? (
        <ErrorBox>{trigger.problem}</ErrorBox>
      ) : trigger && (
        <p className="flex items-center gap-2 text-xs text-secondary tabular-nums">
          <CalendarClock className="size-3.5 shrink-0 text-subtle" />
          {trigger.next_at ? `Next start: ${formatNext(trigger.next_at)}` : "Waiting for a file to change"}
        </p>
      )}
      {trigger?.missed && <p className="text-xs text-muted">Not started at {formatMoment(trigger.missed.at)}: {trigger.missed.why}.</p>}
      {trigger && dirty && (
        <div className="flex items-center gap-2 text-xs text-muted">
          <span className="min-w-0 flex-1">It follows the saved version, without your last changes.</span>
          <Button size="xs" onClick={() => void saveCurrent()}>Save</Button>
        </div>
      )}
      <p className="text-xs text-subtle">On this computer, while AgentFlow is open. Steps that ask still wait for you.</p>
    </div>
  );
}
