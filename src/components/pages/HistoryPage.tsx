import { useState } from "react";
import { useProjectStore } from "../../stores/projectStore";
import { useRunStore } from "../../stores/runStore";
import { useUIStore, type HistoryView } from "../../stores/uiStore";
import { PERIODS, type Period } from "../../lib/period";
import type { RunFilter } from "../../types/run";
import CostDashboard from "../panels/CostDashboard";
import RunHistory from "../panels/RunHistory";
import { Page } from "../ui/page";
import { Select } from "../ui/select";
import { EmptyState } from "../ui/sheet";
import { Segmented } from "../ui/tabs";
import RunPanel from "./RunPanel";

type Whose = "here" | "all" | "unsorted";

export default function HistoryPage() {
  const project = useProjectStore((s) => s.currentProject);
  const error = useRunStore((s) => s.historyError);
  const view = useUIStore((s) => s.historyView);
  const setView = useUIStore((s) => s.setHistoryView);
  const [whose, setWhose] = useState<Whose>("here");
  const [period, setPeriod] = useState<Period>("all");

  const here = project?.name ?? "this project";
  // Runs without a project have no costs of their own to show: those of all projects count them
  const shown = view === "usage" && whose === "unsorted" ? "here" : whose;
  const places = { here, all: "all projects", unsorted: "no known project: made before the app recorded it" };
  const filter: RunFilter["whose"] = shown === "here" ? { project: project?.path ?? "" } : shown;
  return (
    <div className="absolute inset-0 flex">
      <div className="relative min-w-0 flex-1">
        <Page
          title="History"
          description={view === "runs" ? `Every run of ${places[shown]}` : `What AI steps have cost in ${places[shown]}`}
          actions={
            <Segmented<HistoryView>
              aria-label="View"
              value={view}
              onValueChange={setView}
              items={[{ value: "runs", label: "Runs" }, { value: "usage", label: "Usage" }]}
              className="h-8 w-40"
            />
          }
        >
          {error ? (
            <div className="rounded-lg border border-border bg-surface">
              <EmptyState title="The history cannot be read">{error}</EmptyState>
            </div>
          ) : (
            <>
              <div className="mb-3 flex gap-2">
                <Select
                  aria-label="Project"
                  className="w-40"
                  value={shown}
                  onValueChange={(v) => setWhose(v as Whose)}
                  options={[
                    { value: "here", label: "This project" },
                    { value: "all", label: "All projects" },
                    ...(view === "runs" ? [{ value: "unsorted", label: "Unsorted" }] : []),
                  ]}
                />
                <Select aria-label="Period" className="w-40" value={period} onValueChange={(v) => setPeriod(v as Period)} options={PERIODS} />
              </div>
              {view === "usage" ? (
                <CostDashboard projectPath={shown === "here" ? project?.path ?? null : null} period={period} />
              ) : (
                <RunHistory whose={filter} period={period} />
              )}
            </>
          )}
        </Page>
      </div>
      <RunPanel />
    </div>
  );
}
