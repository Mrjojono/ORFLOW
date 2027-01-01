import { memo, useEffect, useState } from "react";
import { useSettingsStore } from "../../stores/settingsStore";
import { useUIStore } from "../../stores/uiStore";
import { addToast } from "../../lib/errorReporter";
import { formatSize } from "../../lib/format";
import { getLogsSize } from "../../lib/tauri";
import { Switch } from "../ui/checkbox";
import { Field, Hint } from "../ui/field";
import { Select } from "../ui/select";
import { EmptyState, SheetSection } from "../ui/sheet";
import { Segmented } from "../ui/tabs";
import BudgetSettings from "./BudgetSettings";
import UpdateSettings from "./UpdateSettings";
import type { AppSettings, ExperienceMode } from "../../types/settings";

const DAYS = [["", "For ever"], ["365", "One year"], ["90", "90 days"], ["30", "30 days"], ["7", "7 days"]];

function Runs() {
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const [size, setSize] = useState<number | null>(null);
  useEffect(() => {
    getLogsSize().then(setSize, () => {});
  }, []);
  const save = (changes: Partial<AppSettings>) => updateSettings({ ...settings, ...changes }).catch((e) => addToast(String(e)));

  const keep = async (value: string) => {
    const keep_days = value ? Number(value) : null;
    if (keep_days !== null && (settings.keep_days === null || keep_days < settings.keep_days)) {
      const answer = await useUIStore.getState().ask({
        title: `Delete results older than ${keep_days} days?`,
        message:
          "The results and logs of older runs are deleted now, then each time the app starts, in all projects. " +
          "The runs stay in the history with their costs, but resuming one starts it from the beginning.",
        buttons: [
          { value: "keep", label: "Keep them" },
          { value: "delete", label: "Delete", style: "danger" },
        ],
      });
      if (answer !== "delete") return;
    }
    await save({ keep_days });
  };

  return (
    <SheetSection title="Runs">
      <Field label="Runs at the same time" hint="All projects together. The others wait for their turn.">
        {(id) => (
          <Select
            id={id}
            value={String(settings.max_runs)}
            onValueChange={(v) => void save({ max_runs: Number(v) })}
            options={["1", "2", "3", "4", "5", "8"].map((n) => ({ value: n, label: n }))}
          />
        )}
      </Field>
      <Field
        label="Keep results and logs"
        hint={size ? `Logs take ${formatSize(size)} on this computer.` : undefined}
      >
        {(id) => (
          <Select
            id={id}
            value={String(settings.keep_days ?? "")}
            onValueChange={(v) => void keep(v)}
            options={DAYS.map(([value, label]) => ({ value, label }))}
          />
        )}
      </Field>
    </SheetSection>
  );
}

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

        <Runs />

        <BudgetSettings />

        <UpdateSettings />

    </>
  );
});
