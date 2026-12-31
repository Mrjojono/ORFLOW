import Settings from "../panels/Settings";
import { Page } from "../ui/page";

export default function SettingsPage() {
  return (
    <Page title="Settings">
      <div className="max-w-2xl rounded-lg border border-border bg-surface">
        <Settings />
      </div>
    </Page>
  );
}
