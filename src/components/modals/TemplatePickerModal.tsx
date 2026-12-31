import { TEMPLATES, type PipelineTemplate } from "../../data/templates";
import { Dialog, DialogBody } from "../ui/dialog";
import TemplateIcon from "../TemplateIcon";

interface TemplatePickerModalProps {
  open: boolean;
  onSelect: (template: PipelineTemplate) => void;
  onClose: () => void;
}

export default function TemplatePickerModal({ open, onSelect, onClose }: TemplatePickerModalProps) {
  return (
    <Dialog open={open} onClose={onClose} title="Choose a Template" description="A ready-made pipeline to adapt to your project." className="max-w-2xl">
      <DialogBody className="grid grid-cols-2 gap-2">
        {TEMPLATES.map((t) => (
          <button
            key={t.id}
            onClick={() => onSelect(t)}
            className="flex gap-3 rounded-lg border border-border bg-elevated p-3 text-left transition-colors duration-100 hover:border-border-strong hover:bg-hover"
          >
            <TemplateIcon icon={t.icon} />
            <span className="min-w-0">
              <span className="block text-sm font-medium text-foreground">{t.name}</span>
              <span className="mt-0.5 block text-xs text-muted">{t.description}</span>
              <span className="mt-1.5 block text-2xs text-subtle">{t.nodeCount} nodes</span>
            </span>
          </button>
        ))}
      </DialogBody>
    </Dialog>
  );
}
