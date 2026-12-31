import { memo } from "react";
import { useSettingsStore } from "../../stores/settingsStore";
import { Switch } from "../ui/checkbox";
import { Field, Hint } from "../ui/field";
import { Select } from "../ui/select";
import { EmptyState, SheetSection } from "../ui/sheet";
import { Segmented } from "../ui/tabs";
import ProjectRules from "./ProjectRules";
import type { ExperienceMode } from "../../types/settings";

export default memo(function Settings() {
  const settings = useSettingsStore((s) => s.settings);
  const loading = useSettingsStore((s) => s.loading);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const mode = useSettingsStore((s) => s.local.mode);
  const setMode = useSettingsStore((s) => s.setMode);
  if (loading) {
    return <EmptyState title="Loading settings..." />;
  }

  return (
    <>
        <SheetSection title="General">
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
    </>
  );
});
