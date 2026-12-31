import { Trash2 } from "lucide-react";
import { Button } from "./button";

interface ConfirmDeleteProps {
  label: string;
  question: string;
  asking: boolean;
  onAsk: (asking: boolean) => void;
  onConfirm: () => void;
}

/** A deletion in two steps, in the footer of a panel. */
export function ConfirmDelete({ label, question, asking, onAsk, onConfirm }: ConfirmDeleteProps) {
  if (!asking) {
    return (
      <Button variant="ghost" onClick={() => onAsk(true)} className="mr-auto -ml-2 px-2 text-subtle hover:enabled:text-danger">
        <Trash2 className="!size-3.5" />
        {label}
      </Button>
    );
  }
  return (
    <>
      <span className="mr-auto min-w-0 truncate text-xs text-secondary">{question}</span>
      <Button variant="ghost" onClick={() => onAsk(false)}>Cancel</Button>
      <Button variant="destructive" onClick={onConfirm}>Confirm</Button>
    </>
  );
}
