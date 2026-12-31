import { useState } from "react";
import CostDashboard from "../panels/CostDashboard";
import RunHistory from "../panels/RunHistory";
import { Page } from "../ui/page";
import { Segmented } from "../ui/tabs";

type View = "runs" | "usage";

export default function HistoryPage() {
  const [view, setView] = useState<View>("runs");
  return (
    <Page
      title="History"
      description={view === "runs" ? "The latest runs of this project" : "What AI steps have cost, in all projects"}
      actions={
        <Segmented<View>
          aria-label="View"
          value={view}
          onValueChange={setView}
          items={[{ value: "runs", label: "Runs" }, { value: "usage", label: "Usage" }]}
          className="h-8"
        />
      }
    >
      <div className="overflow-hidden rounded-lg border border-border bg-surface">
        {view === "runs" ? <RunHistory /> : <CostDashboard />}
      </div>
    </Page>
  );
}
