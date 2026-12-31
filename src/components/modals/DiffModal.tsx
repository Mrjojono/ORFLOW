import type { Pipeline } from "../../types/pipeline";
import { computePipelineDiff } from "../../lib/pipelineDiff";
import { Dialog, DialogBody } from "../ui/dialog";
import DiffList, { diffTypes } from "./DiffList";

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
    <Dialog
      open
      onClose={onClose}
      title="Unsaved Changes"
      className="max-w-md"
      footer={
        <div className="mr-auto flex items-center gap-4 text-xs text-muted">
          {(["added", "changed", "removed"] as const).map((type) => {
            const { icon: Icon, color } = diffTypes[type];
            return (
              <span key={type} className="flex items-center gap-1.5">
                <Icon aria-hidden className={`size-3 ${color}`} />
                {entries.filter((e) => e.type === type).length} {type}
              </span>
            );
          })}
        </div>
      }
    >
      <DialogBody>
        {entries.length === 0 ? (
          <p className="text-sm text-subtle">No changes detected.</p>
        ) : (
          <DiffList entries={entries} />
        )}
      </DialogBody>
    </Dialog>
  );
}
