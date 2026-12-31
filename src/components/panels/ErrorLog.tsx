import { useEffect, useRef, useState, memo } from "react";
import { useErrorLogStore } from "../../stores/errorLogStore";
import { useUIStore } from "../../stores/uiStore";
import { openUrl } from "@tauri-apps/plugin-opener";
import { addToast, buildGitHubIssueUrl, formatErrorsForExport } from "../../lib/errorReporter";
import { Check, CircleCheck, CircleX, Copy, Info, Trash2, TriangleAlert, type LucideIcon } from "lucide-react";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { EmptyState, SheetBody } from "../ui/sheet";
import { Tabs } from "../ui/tabs";

function levelStyle(level: string): { icon: LucideIcon; color: string } {
  const upper = level.toUpperCase();
  if (upper.includes("ERROR")) return { icon: CircleX, color: "text-danger" };
  if (upper.includes("WARN")) return { icon: TriangleAlert, color: "text-warning" };
  return { icon: Info, color: "text-info" };
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default memo(function ErrorLog() {
  const sessionErrors = useErrorLogStore((s) => s.sessionErrors);
  const fileEntries = useErrorLogStore((s) => s.fileEntries);
  const logPath = useErrorLogStore((s) => s.logPath);
  const logSizeBytes = useErrorLogStore((s) => s.logSizeBytes);
  const loadFileErrors = useErrorLogStore((s) => s.loadFileErrors);
  const getFullLog = useErrorLogStore((s) => s.getFullLog);
  const clearLog = useErrorLogStore((s) => s.clearLog);
  const markRead = useErrorLogStore((s) => s.markRead);

  const [tab, setTab] = useState<"session" | "file">("session");
  const [copied, setCopied] = useState(false);
  const copiedTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    markRead();
  }, [markRead]);

  useEffect(() => {
    if (tab === "file") {
      loadFileErrors();
    }
  }, [tab, loadFileErrors]);

  // Clean up copy timer on unmount
  useEffect(() => {
    return () => { if (copiedTimer.current) clearTimeout(copiedTimer.current); };
  }, []);

  const entries = tab === "session" ? sessionErrors : fileEntries;

  const handleCopy = async () => {
    const text = formatErrorsForExport(entries);
    await navigator.clipboard.writeText(text);
    setCopied(true);
    if (copiedTimer.current) clearTimeout(copiedTimer.current);
    copiedTimer.current = setTimeout(() => setCopied(false), 2000);
  };

  const handleCopyFullLog = async () => {
    const log = await getFullLog();
    await navigator.clipboard.writeText(log);
    setCopied(true);
    if (copiedTimer.current) clearTimeout(copiedTimer.current);
    copiedTimer.current = setTimeout(() => setCopied(false), 2000);
  };

  const handleGitHubIssue = async () => {
    const text = formatErrorsForExport(entries.slice(-20)).slice(0, 3000);
    const answer = await useUIStore.getState().ask({
      title: "Report on GitHub",
      message: "This text will be sent to GitHub, where anyone can read it once you submit the report. Check that it holds nothing private: names, paths, results of your steps.",
      preview: text,
      buttons: [
        { value: "cancel", label: "Cancel" },
        { value: "empty", label: "Report without it" },
        { value: "send", label: "Continue with this text", style: "primary" },
      ],
    });
    if (answer !== "empty" && answer !== "send") return;
    const errorLog = answer === "send" ? text : undefined;
    openUrl(buildGitHubIssueUrl({ title: "Error report", errorLog })).catch((e) => addToast(`Cannot open the browser: ${e}`));
  };

  const handleClear = async () => {
    const answer = await useUIStore.getState().ask({
      title: "Clear error logs",
      message: "Clear all error logs? This cannot be undone.",
      buttons: [
        { value: "cancel", label: "Cancel" },
        { value: "clear", label: "Clear", style: "danger" },
      ],
    });
    if (answer === "clear") clearLog();
  };

  return (
    <div className="flex h-full flex-col">
      <Tabs
        aria-label="Source"
        value={tab}
        onValueChange={setTab}
        items={[
          { value: "session", label: `Session (${sessionErrors.length})` },
          { value: "file", label: "Log File" },
        ]}
        className="pt-1"
      />

      {/* Actions */}
      <div className="flex shrink-0 items-center gap-0.5 border-b border-border-subtle px-2 py-1.5">
        <Button variant="ghost" size="xs" onClick={handleCopy}>
          {copied ? <Check /> : <Copy />}
          {copied ? "Copied!" : "Copy"}
        </Button>
        <Button variant="ghost" size="xs" onClick={handleCopyFullLog}>Copy Full Log</Button>
        <Button variant="ghost" size="xs" onClick={handleGitHubIssue}>GitHub Issue</Button>
        <Button variant="ghost" size="xs" onClick={handleClear} className="ml-auto hover:enabled:text-danger">
          <Trash2 />
          Clear
        </Button>
      </div>

      {/* Log path info (file tab only) */}
      {tab === "file" && logPath && (
        <div className="flex shrink-0 gap-3 border-b border-border-subtle px-4 py-2 text-2xs text-subtle">
          <span className="min-w-0 flex-1 truncate font-mono" title={logPath}>{logPath}</span>
          <span className="shrink-0 tabular-nums">{formatSize(logSizeBytes)}</span>
        </div>
      )}

      {/* Entries */}
      {entries.length === 0 ? (
        <EmptyState
          icon={<CircleCheck />}
          title={tab === "session"
            ? "No errors this session."
            : "No errors or warnings in log file."}
        />
      ) : (
        <SheetBody className="divide-y divide-border-subtle">
          {entries.map((entry, i) => {
            const { icon: Icon, color } = levelStyle(entry.level);
            return (
              <div key={`${entry.timestamp}-${i}`} className="flex gap-2.5 px-4 py-2.5">
                <Icon aria-hidden className={cn("mt-px size-3.5 shrink-0", color)} />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2 text-2xs text-subtle">
                    <span className="font-medium text-muted">{entry.level}</span>
                    {entry.timestamp && <span className="truncate tabular-nums">{entry.timestamp}</span>}
                  </div>
                  <div className="mt-0.5 text-xs break-words text-secondary">{entry.message}</div>
                </div>
              </div>
            );
          })}
        </SheetBody>
      )}
    </div>
  );
});
