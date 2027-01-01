import { useState, useEffect, useCallback, useRef, type ReactNode } from "react";
import { addToast } from "../../lib/errorReporter";
import { detectClaudeCliDetailed, openLink } from "../../lib/tauri";
import { open } from "@tauri-apps/plugin-dialog";
import { useProjectStore } from "../../stores/projectStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { Check, ExternalLink, Folder, Loader, X } from "lucide-react";
import { Button } from "../ui/button";
import { Dialog, DialogBody } from "../ui/dialog";
import { cn } from "../../lib/utils";

interface SetupWizardProps {
  open: boolean;
  projectPath: string | null;
  cliPath: string | null;
  onComplete: () => void;
  onCancel: () => void;
}

type StepStatus = "pending" | "checking" | "passed" | "failed";

const STEP_LABELS = [
  "Claude CLI",
  "Version",
  "Project",
  "Confirmation",
] as const;

const AUTO_ADVANCE_MS = 1000;
const INSTALL_GUIDE = "https://docs.anthropic.com/en/docs/claude-code/getting-started";

/** The state of a check, in a flat square. */
function StepIcon({ status, waiting }: { status: StepStatus; waiting?: ReactNode }) {
  return (
    <div className="flex size-11 items-center justify-center rounded-lg border border-border bg-elevated [&_svg]:size-5">
      {status === "passed" ? (
        <Check className="text-success" />
      ) : status === "failed" ? (
        waiting ?? <X className="text-danger" />
      ) : (
        <Loader className="animate-spin text-muted" />
      )}
    </div>
  );
}

export default function SetupWizard({
  open: isOpen,
  projectPath: initialProjectPath,
  cliPath: initialCliPath,
  onComplete,
  onCancel,
}: SetupWizardProps) {
  const [step, setStep] = useState(0);
  const [cliStatus, setCliStatus] = useState<StepStatus>("pending");
  const [cliPathDetected, setCliPathDetected] = useState<string | null>(
    initialCliPath,
  );
  const [cliVersion, setCliVersion] = useState<string | null>(null);
  const [runsStatus, setRunsStatus] = useState<StepStatus>("pending");
  const [projectStatus, setProjectStatus] = useState<StepStatus>("pending");
  const [selectedProjectPath, setSelectedProjectPath] = useState<string | null>(
    initialProjectPath,
  );
  const [selectedProjectName, setSelectedProjectName] = useState<string | null>(
    null,
  );

  const openProject = useProjectStore((s) => s.openProject);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const settings = useSettingsStore((s) => s.settings);

  // Reset state only when the modal transitions from closed to open
  const prevOpenRef = useRef(false);
  useEffect(() => {
    if (isOpen && !prevOpenRef.current) {
      setStep(0);
      setCliStatus("pending");
      setCliPathDetected(initialCliPath);
      setCliVersion(null);
      setRunsStatus("pending");
      setProjectStatus("pending");
      setSelectedProjectPath(initialProjectPath);
      setSelectedProjectName(
        initialProjectPath
          ? initialProjectPath.split("/").pop() ??
              initialProjectPath.split("\\").pop() ??
              null
          : null,
      );
    }
    prevOpenRef.current = isOpen;
  }, [isOpen]); // eslint-disable-line react-hooks/exhaustive-deps

  // ---- Step 0: CLI Detection ----
  const checkCli = useCallback(async () => {
    setCliStatus("checking");
    try {
      const result = await detectClaudeCliDetailed();
      if (result.path) {
        setCliPathDetected(result.path);
        setCliVersion(result.version);
        setCliStatus("passed");
      } else {
        setCliStatus("failed");
      }
    } catch {
      setCliStatus("failed");
    }
  }, []);

  useEffect(() => {
    if (isOpen && step === 0 && cliStatus === "pending") {
      checkCli();
    }
  }, [isOpen, step, cliStatus, checkCli]);

  // Auto-advance from step 0 when CLI is found
  useEffect(() => {
    if (step === 0 && cliStatus === "passed") {
      const timer = setTimeout(() => setStep(1), AUTO_ADVANCE_MS);
      return () => clearTimeout(timer);
    }
  }, [step, cliStatus]);

  // ---- Step 1: Does it run? ----
  // It gave its version in step 0. This does not say whether the user is signed in.
  const checkRuns = useCallback(() => {
    setRunsStatus("checking");
    if (cliVersion) {
      setRunsStatus("passed");
    } else {
      setRunsStatus("failed");
    }
  }, [cliVersion]);

  useEffect(() => {
    if (isOpen && step === 1 && runsStatus === "pending") {
      checkRuns();
    }
  }, [isOpen, step, runsStatus, checkRuns]);

  // Auto-advance from step 1 when it runs
  useEffect(() => {
    if (step === 1 && runsStatus === "passed") {
      const timer = setTimeout(() => setStep(2), AUTO_ADVANCE_MS);
      return () => clearTimeout(timer);
    }
  }, [step, runsStatus]);

  // ---- Step 2: Project Selection ----
  useEffect(() => {
    if (isOpen && step === 2 && projectStatus === "pending") {
      if (selectedProjectPath) {
        const name =
          selectedProjectPath.split("/").pop() ??
          selectedProjectPath.split("\\").pop() ??
          selectedProjectPath;
        setSelectedProjectName(name);
        setProjectStatus("passed");
      } else {
        setProjectStatus("failed");
      }
    }
  }, [isOpen, step, projectStatus, selectedProjectPath]);

  // Auto-advance from step 2 when project is selected
  useEffect(() => {
    if (step === 2 && projectStatus === "passed") {
      const timer = setTimeout(() => setStep(3), AUTO_ADVANCE_MS);
      return () => clearTimeout(timer);
    }
  }, [step, projectStatus]);

  const handleSelectProject = async () => {
    const selected = await open({ directory: true, multiple: false });
    if (!selected) return;
    const path = selected as string;
    const name =
      path.split("/").pop() ?? path.split("\\").pop() ?? path;
    setSelectedProjectPath(path);
    setSelectedProjectName(name);
    setProjectStatus("passed");

    // Persist the project selection
    try {
      await openProject(path);
    } catch {
      // Project store handles errors internally
    }
  };

  // ---- Step 3: Confirmation ----
  const handleStartPipeline = async () => {
    // Persist CLI path to settings if it changed
    if (cliPathDetected && cliPathDetected !== settings.claude_cli_path) {
      try {
        await updateSettings({
          ...settings,
          claude_cli_path: cliPathDetected,
        });
      } catch {
        // Non-critical
      }
    }
    onComplete();
  };

  return (
    <Dialog
      open={isOpen}
      onClose={onCancel}
      title="Setup Required"
      className="max-w-xl"
      footer={
        <>
          <Button variant="ghost" onClick={onCancel} className="mr-auto">Cancel</Button>
          {step > 0 && step < 3 && (
            <Button variant="outline" onClick={() => setStep((s) => s - 1)}>Back</Button>
          )}
          {step < 3 ? (
            <Button
              variant="primary"
              onClick={() => setStep((s) => s + 1)}
              disabled={
                (step === 0 && cliStatus !== "passed") ||
                (step === 1 && runsStatus !== "passed") ||
                (step === 2 && projectStatus !== "passed")
              }
            >
              Next
            </Button>
          ) : (
            <Button variant="primary" onClick={handleStartPipeline}>Start Pipeline</Button>
          )}
        </>
      }
    >
      {/* Step indicators */}
      <ol className="flex shrink-0 items-center gap-2 border-b border-border px-5 py-3">
        {STEP_LABELS.map((label, i) => {
          const done = i < step;
          const active = i === step;
          return (
            <li key={label} aria-current={active ? "step" : undefined} className="flex items-center gap-2 [&:not(:last-child)]:flex-1">
              <span
                className={cn(
                  "flex size-5 shrink-0 items-center justify-center rounded-full border text-2xs tabular-nums",
                  active ? "border-ring text-foreground" : "border-border text-subtle",
                )}
              >
                {done ? <Check className="size-3 text-success" /> : i + 1}
              </span>
              <span className={cn("text-xs whitespace-nowrap", active ? "font-medium text-foreground" : "text-subtle")}>{label}</span>
              {i < STEP_LABELS.length - 1 && <span className="h-px min-w-2 flex-1 bg-border" />}
            </li>
          );
        })}
      </ol>

      <DialogBody className="py-8">
        {/* ---- Step 0: CLI Detection ---- */}
        {step === 0 && (
          <div className="flex flex-col items-center gap-4 text-center">
            <StepIcon status={cliStatus} />
            <div>
              <h3 className="text-sm font-medium text-foreground">Claude Code CLI</h3>
              {cliStatus === "checking" && (
                <p className="mt-1 text-xs text-muted">Detecting Claude Code CLI...</p>
              )}
              {cliStatus === "passed" && (
                <>
                  <p className="mt-1 text-xs break-all text-muted">Found at {cliPathDetected}</p>
                  {cliVersion && <p className="mt-0.5 text-xs text-subtle">Version {cliVersion}</p>}
                </>
              )}
              {cliStatus === "failed" && (
                <>
                  <p className="mt-1 text-xs text-muted">Claude Code CLI was not found on this system.</p>
                  <div className="mt-4 flex items-center justify-center gap-2">
                    <Button
                      variant="outline"
                      onClick={() => {
                        setCliStatus("pending");
                        checkCli();
                      }}
                    >
                      I've installed it
                    </Button>
                    <Button onClick={() => void openLink(INSTALL_GUIDE).catch((e) => addToast(`Cannot open the browser: ${e}`))}>
                      Install Claude Code
                      <ExternalLink className="!size-3.5" />
                    </Button>
                  </div>
                </>
              )}
            </div>
          </div>
        )}

        {/* ---- Step 1: Does it run? ---- */}
        {step === 1 && (
          <div className="flex flex-col items-center gap-4 text-center">
            <StepIcon status={runsStatus} />
            <div>
              <h3 className="text-sm font-medium text-foreground">Claude Code</h3>
              {runsStatus === "checking" && (
                <p className="mt-1 text-xs text-muted">Checking that it runs...</p>
              )}
              {runsStatus === "passed" && (
                <p className="mt-1 text-xs text-muted">It runs on this computer</p>
              )}
              {runsStatus === "failed" && (
                <>
                  <p className="mt-1 text-xs text-muted">
                    Claude Code was found, but it did not give its version. Try “claude --version” in a terminal.
                  </p>
                  <div className="mt-4 flex items-center justify-center gap-2">
                    <Button
                      variant="outline"
                      onClick={async () => {
                        setRunsStatus("checking");
                        try {
                          const result = await detectClaudeCliDetailed();
                          if (result.version) {
                            setCliVersion(result.version);
                            setRunsStatus("passed");
                          } else {
                            setRunsStatus("failed");
                          }
                        } catch {
                          setRunsStatus("failed");
                        }
                      }}
                    >
                      Check again
                    </Button>
                    <Button onClick={() => void openLink(INSTALL_GUIDE).catch((e) => addToast(`Cannot open the browser: ${e}`))}>
                      Installation guide
                      <ExternalLink className="!size-3.5" />
                    </Button>
                  </div>
                </>
              )}
            </div>
          </div>
        )}

        {/* ---- Step 2: Project Selection ---- */}
        {step === 2 && (
          <div className="flex flex-col items-center gap-4 text-center">
            <StepIcon status={projectStatus} waiting={<Folder className="text-muted" />} />
            <div>
              <h3 className="text-sm font-medium text-foreground">Project Selection</h3>
              {projectStatus === "passed" && selectedProjectName && (
                <>
                  <p className="mt-1 text-xs text-muted">{selectedProjectName}</p>
                  <p className="mt-0.5 max-w-xs truncate text-2xs text-subtle">{selectedProjectPath}</p>
                </>
              )}
              {projectStatus === "failed" && (
                <>
                  <p className="mt-1 text-xs text-muted">Which project folder should AgentFlow work on?</p>
                  <Button onClick={handleSelectProject} className="mt-4">
                    <Folder />
                    Choose Folder
                  </Button>
                </>
              )}
            </div>
          </div>
        )}

        {/* ---- Step 3: Confirmation ---- */}
        {step === 3 && (
          <div className="flex flex-col items-center gap-4">
            <StepIcon status="passed" />
            <h3 className="text-sm font-medium text-foreground">Ready to Run</h3>
            <dl className="w-full divide-y divide-border-subtle rounded-lg border border-border bg-elevated text-xs">
              {[
                ["CLI", cliPathDetected ?? "Not detected"],
                ["Project", selectedProjectPath ?? "Not selected"],
              ].map(([name, value]) => (
                <div key={name} className="flex gap-4 px-4 py-2.5">
                  <dt className="w-14 shrink-0 text-subtle">{name}</dt>
                  <dd className="min-w-0 break-all text-secondary">{value}</dd>
                </div>
              ))}
            </dl>
            <p className="text-center text-xs text-subtle">
              Your sign-in to Claude is not checked here. If you never signed in, run “claude” in a terminal first.
            </p>
          </div>
        )}
      </DialogBody>
    </Dialog>
  );
}
