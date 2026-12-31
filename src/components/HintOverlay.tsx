import { useState, useRef, useEffect } from "react";
import { CircleQuestionMark } from "lucide-react";
import { useSettingsStore } from "../stores/settingsStore";
import { CloseButton } from "./ui/button";
import { Tooltip } from "./ui/tooltip";

// ---------------------------------------------------------------------------
// HintOverlay – contextual hint banner that can be permanently dismissed
// ---------------------------------------------------------------------------

interface HintOverlayProps {
  hintId: string;
  content: string;
  position?: "top" | "bottom";
  className?: string;
}

export default function HintOverlay({
  hintId,
  content,
  position = "top",
  className = "",
}: HintOverlayProps) {
  const dismissedHints = useSettingsStore((s) => s.local.dismissed_hints);
  const dismissHint = useSettingsStore((s) => s.dismissHint);
  const [visible, setVisible] = useState(true);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, []);

  if (dismissedHints.includes(hintId)) return null;

  const handleDismiss = () => {
    setVisible(false);
    timerRef.current = setTimeout(() => dismissHint(hintId), 200);
  };

  const positionClasses =
    position === "top" ? "top-0 left-0 right-0" : "bottom-0 left-0 right-0";

  return (
    <div
      className={`${positionClasses} z-40 transition-opacity duration-200 ${
        visible ? "opacity-100" : "opacity-0"
      } ${className}`}
    >
      <div className="flex items-center gap-2 rounded-lg border border-border bg-elevated py-2 pr-2 pl-3">
        <p className="flex-1 text-xs text-secondary">{content}</p>
        <CloseButton size="icon-xs" onClick={handleDismiss} aria-label="Dismiss hint" />
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// HelpIcon – small "?" with an explanation
// ---------------------------------------------------------------------------

export function HelpIcon({ text }: { text: string }) {
  return (
    <Tooltip text={text}>
      <button type="button" className="flex size-4 items-center justify-center rounded-full text-subtle hover:text-foreground" aria-label="Show help">
        <CircleQuestionMark className="size-3.5" />
      </button>
    </Tooltip>
  );
}
