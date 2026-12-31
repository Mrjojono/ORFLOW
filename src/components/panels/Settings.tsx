import { useEffect, useState, memo } from "react";
import { useSettingsStore } from "../../stores/settingsStore";
import { detectClaudeCliDetailed } from "../../lib/tauri";
import { logWarning, addToast } from "../../lib/errorReporter";
import { Check } from "lucide-react";
import { Button } from "../ui/button";
import { Switch } from "../ui/checkbox";
import { Field, Hint } from "../ui/field";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";
import { Segmented } from "../ui/tabs";
import ProjectRules from "./ProjectRules";
import type { ExperienceMode } from "../../types/settings";

export default memo(function Settings() {
  const settings = useSettingsStore((s) => s.settings);
  const loading = useSettingsStore((s) => s.loading);
  const loadSettings = useSettingsStore((s) => s.loadSettings);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const mode = useSettingsStore((s) => s.local.mode);
  const setMode = useSettingsStore((s) => s.setMode);
  const [cliPath, setCliPath] = useState(settings.claude_cli_path ?? "");
  const [detecting, setDetecting] = useState(false);
  const [detectInfo, setDetectInfo] = useState<{
    version: string | null;
    source: string | null;
  } | null>(null);

  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

  useEffect(() => {
    setCliPath(settings.claude_cli_path ?? "");
  }, [settings.claude_cli_path]);

  const handleSave = async () => {
    await updateSettings({
      ...settings,
      claude_cli_path: cliPath || null,
    });
  };

  const handleDetect = async () => {
    setDetecting(true);
    setDetectInfo(null);
    try {
      const result = await detectClaudeCliDetailed();
      if (result.path) {
        setCliPath(result.path);
        setDetectInfo({ version: result.version, source: result.source });
      } else {
        setDetectInfo(null);
        logWarning("Claude CLI not found during detection", "Settings");
        addToast(
          "Claude CLI not found. Install it with: npm install -g @anthropic-ai/claude-code",
          "warning",
        );
      }
    } finally {
      setDetecting(false);
    }
  };

  if (loading) {
    return <EmptyState title="Loading settings..." />;
  }

  return (
    <div className="flex h-full flex-col">
      <SheetBody>
        <SheetSection title="Global Settings">
          <div className="flex flex-col gap-1.5">
            <div className="text-xs font-medium text-muted">Experience Mode</div>
            <Segmented<ExperienceMode>
              aria-label="Experience Mode"
              value={mode}
              onValueChange={setMode}
              items={[{ value: "simple", label: "Simple" }, { value: "advanced", label: "Advanced" }]}
              className="h-8"
            />
            <Hint>
              {mode === "simple"
                ? "Form-based configuration with friendly labels. Best for getting started."
                : "Full control with variable syntax, loops, and parallel execution."}
            </Hint>
          </div>

          <Field label="Claude Code CLI Path" hint="Path to the Claude Code CLI executable. Click Detect to auto-find it.">
            {(id) => (
              <>
                <div className="flex gap-2">
                  <Input id={id} value={cliPath} onChange={(e) => setCliPath(e.target.value)} placeholder="/usr/bin/claude" />
                  <Button onClick={handleDetect} disabled={detecting}>
                    {detecting ? "..." : "Detect"}
                  </Button>
                </div>
                {detectInfo && (
                  <div className="flex items-start gap-2 rounded-md border border-border bg-field px-3 py-2 text-xs text-muted">
                    <Check className="mt-px size-3.5 shrink-0 text-success" />
                    <div>
                      {detectInfo.source && <div>Found via: <span className="text-foreground">{detectInfo.source}</span></div>}
                      {detectInfo.version && <div>Version: <span className="text-foreground">{detectInfo.version}</span></div>}
                    </div>
                  </div>
                )}
              </>
            )}
          </Field>

          <Field label="Theme">
            {(id) => (
              <Select
                id={id}
                value={settings.theme}
                onValueChange={(theme) => updateSettings({ ...settings, theme })}
                options={[{ value: "dark", label: "Dark" }]}
              />
            )}
          </Field>

          <div className="flex items-start justify-between gap-4">
            <div>
              <label htmlFor="notifications" className="cursor-pointer text-sm font-medium text-secondary">Desktop Notifications</label>
              <Hint className="mt-0.5">Get notified when pipelines complete or need approval</Hint>
            </div>
            <Switch
              id="notifications"
              checked={settings.notifications_enabled}
              onCheckedChange={(notifications_enabled) => updateSettings({ ...settings, notifications_enabled })}
              className="mt-0.5"
            />
          </div>
        </SheetSection>

        <ProjectRules />
      </SheetBody>

      <SheetFooter className="justify-end">
        <Button variant="primary" onClick={handleSave}>Save Settings</Button>
      </SheetFooter>
    </div>
  );
});
