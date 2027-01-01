import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { useSettingsStore } from "../../stores/settingsStore";
import { useUpdateStore } from "../../stores/updateStore";
import { addToast } from "../../lib/errorReporter";
import { Button } from "../ui/button";
import { CheckField } from "../ui/checkbox";
import { ErrorBox, Hint } from "../ui/field";
import { SheetSection } from "../ui/sheet";

export default function UpdateSettings() {
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const { found, off, step, error, checkedAt, check, setOpen } = useUpdateStore();
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then(setVersion, () => {});
  }, []);

  return (
    <SheetSection title="Updates">
      <div className="flex items-center justify-between gap-4">
        <div className="min-w-0">
          <div className="text-sm font-medium text-secondary">AgentFlow {version}</div>
          <Hint className="mt-0.5">
            {off ?? (found ? `Version ${found.version} is available.` : checkedAt ? "This is the latest version." : "Nothing is installed without asking you.")}
          </Hint>
        </div>
        {found ? (
          <Button variant="outline" size="sm" onClick={() => setOpen(true)}>See what is new</Button>
        ) : (
          <Button variant="outline" size="sm" disabled={step !== "idle"} onClick={() => void check()}>
            {step === "checking" ? "Looking..." : "Look for updates"}
          </Button>
        )}
      </div>
      {error && <ErrorBox>{error}</ErrorBox>}
      <CheckField
        id="check-updates"
        label="Look for updates each day"
        hint="Asks GitHub for the list of versions. Nothing about you or your projects is sent."
        checked={settings.check_updates}
        onCheckedChange={(check_updates) => updateSettings({ ...settings, check_updates }).catch((e) => addToast(String(e)))}
      />
    </SheetSection>
  );
}
