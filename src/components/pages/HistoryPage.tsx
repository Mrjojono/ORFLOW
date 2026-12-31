import { useEffect, useState } from "react";
import { listRunHistory } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { useRunStore } from "../../stores/runStore";
import type { RunRow } from "../../types/run";
import CostDashboard from "../panels/CostDashboard";
import RunHistory from "../panels/RunHistory";
import { Page } from "../ui/page";
import { Select } from "../ui/select";
import { EmptyState } from "../ui/sheet";
import { Segmented } from "../ui/tabs";

type View = "runs" | "usage";

export default function HistoryPage() {
  const project = useProjectStore((s) => s.currentProject);
  const rows = useRunStore((s) => s.persistedHistory);
  const seen = useRunStore((s) => s.runHistory);
  const error = useRunStore((s) => s.historyError);
  const [view, setView] = useState<View>("runs");
  /** In "runs": those without a project. In "usage": all projects. */
  const [others, setOthers] = useState(false);
  const [unsorted, setUnsorted] = useState<RunRow[]>([]);
  useEffect(() => {
    listRunHistory(null, 200).then(setUnsorted, () => {});
  }, []);

  const here = project?.name ?? "This project";
  const descriptions = {
    runs: others ? "Made before the app recorded the project of each run" : `The latest runs of ${here}`,
    usage: `What AI steps have cost in ${others ? "all projects" : here}`,
  };
  return (
    <Page
      title="History"
      description={descriptions[view]}
      actions={
        <>
          {(view === "usage" || unsorted.length > 0) && (
            <Select
              aria-label="Project"
              size="sm"
              className="h-8 w-40"
              value={others ? "others" : "here"}
              onValueChange={(v) => setOthers(v === "others")}
              options={[
                { value: "here", label: "This project" },
                { value: "others", label: view === "usage" ? "All projects" : "Unsorted" },
              ]}
            />
          )}
          <Segmented<View>
            aria-label="View"
            value={view}
            onValueChange={(v) => {
              setView(v);
              setOthers(false);
            }}
            items={[{ value: "runs", label: "Runs" }, { value: "usage", label: "Usage" }]}
            className="h-8"
          />
        </>
      }
    >
      <div className="overflow-hidden rounded-lg border border-border bg-surface">
        {error ? (
          <EmptyState title="The history cannot be read">{error}</EmptyState>
        ) : view === "usage" ? (
          <CostDashboard projectPath={others ? null : project?.path ?? null} />
        ) : others ? (
          <RunHistory key="unsorted" rows={unsorted} over />
        ) : (
          <RunHistory key="project" rows={rows} seen={seen} />
        )}
      </div>
    </Page>
  );
}
