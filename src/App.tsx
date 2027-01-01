import { useEffect, useRef, memo } from "react";
import { useProjectStore } from "./stores/projectStore";
import { usePipelineStore } from "./stores/pipelineStore";
import { useAgentStore } from "./stores/agentStore";
import { receive, restoreRuns, useRunStore, type RunEvent } from "./stores/runStore";
import { useProviderStore } from "./stores/providerStore";
import { useSettingsStore } from "./stores/settingsStore";
import { spent, useBudgetStore } from "./stores/budgetStore";
import { useTaskStore } from "./stores/taskStore";
import { useTriggerStore } from "./stores/triggerStore";
import { useUIStore } from "./stores/uiStore";
import { startWatching, stopWatching } from "./lib/tauri";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isFinished, type TriggerView } from "./types/run";
import { showRun } from "./lib/actions";
import { folderName, liveRuns } from "./lib/runs";
import { studioRun } from "./hooks/useStudioRun";
import { useKeyboardShortcuts } from "./hooks/useKeyboardShortcuts";
import WelcomeScreen from "./components/WelcomeScreen";
import TopBar from "./components/topbar/TopBar";
import Canvas from "./components/canvas/Canvas";
import SidePanel from "./components/panels/SidePanel";
import Dock from "./components/panels/Dock";
import Sidebar from "./components/Sidebar";
import CommandPalette from "./components/CommandPalette";
import ErrorBoundary from "./components/ErrorBoundary";
import Monitor from "./components/pages/Monitor";
import Projects from "./components/pages/Projects";
import HistoryPage from "./components/pages/HistoryPage";
import Integrations from "./components/pages/Integrations";
import SettingsPage from "./components/pages/SettingsPage";
import { cn } from "./lib/utils";
import BottomBar from "./components/bottombar/BottomBar";
import ToastStack from "./components/Toast";

// Memoize heavy children so they don't re-render when App re-renders
const MemoCanvas = memo(Canvas);
const MemoTopBar = memo(TopBar);
const MemoBottomBar = memo(BottomBar);

const MODULES = { monitor: Monitor, projects: Projects, history: HistoryPage, integrations: Integrations, settings: SettingsPage };

export default function App() {
  const currentProject = useProjectStore((s) => s.currentProject);
  const projectPath = currentProject?.path;
  const projectLoading = useProjectStore((s) => s.loading);
  const loadRecentProjects = useProjectStore((s) => s.loadRecentProjects);
  const detectFromCwd = useProjectStore((s) => s.detectFromCwd);
  const page = useUIStore((s) => s.page);
  const loadSettings = useSettingsStore((s) => s.loadSettings);
  const settings = useSettingsStore((s) => s.settings);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useKeyboardShortcuts();

  // On the document, not on a div: menus and windows are drawn outside of the app's root
  useEffect(() => {
    document.documentElement.dataset.theme = settings.theme;
  }, [settings.theme]);

  useEffect(() => {
    loadRecentProjects();
    detectFromCwd();
    loadSettings();
    void useProviderStore.getState().load();
  }, [loadRecentProjects, detectFromCwd, loadSettings]);

  useEffect(() => useRunStore.getState().setProject(projectPath ?? null), [projectPath]);

  // Settle unsaved changes before the window closes
  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      let leave = await usePipelineStore.getState().leavePipeline().catch(() => true);
      const count = liveRuns(useRunStore.getState().runs).length;
      if (leave && count > 0) {
        const answer = await useUIStore.getState().ask({
          title: count === 1 ? "A run is in progress" : `${count} runs are in progress`,
          message: `Closing the app stops ${count === 1 ? "it" : "them"}. You will be able to resume from the run history.`,
          buttons: [
            { value: "stay", label: "Keep running", style: "primary" },
            { value: "close", label: "Stop and close", style: "danger" },
          ],
        });
        leave = answer === "close";
      }
      if (!leave) event.preventDefault();
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Listen to the engine, then find the runs that did not wait for this window
  useEffect(() => {
    const isNotified = () => !document.hasFocus() && useSettingsStore.getState().settings.notifications_enabled;
    const on = <E extends RunEvent>(name: E["name"], then?: (payload: E["payload"]) => void) =>
      listen<E["payload"]>(name, ({ payload }) => {
        receive({ name, payload } as RunEvent);
        then?.(payload);
      });
    const listeners = [
      on<Extract<RunEvent, { name: "run-update" }>>("run-update", (state) => {
        // It moves its task when it starts and when it ends
        if (state.how?.task) void useTaskStore.getState().load();
        if (!isFinished(state.status)) return;
        if (isNotified() && ["success", "failed", "cancelled"].includes(state.status)) {
          import("./lib/notifications").then((n) => n.notifyRunComplete(state.pipeline_name, state.status)).catch(() => {});
        }
        // It ended while the user was looking at something else
        const { page, projectView, openedTask } = useUIStore.getState();
        const isSeen = (page === "studio" && studioRun()?.state.run_id === state.run_id)
          || (page === "projects" && projectView === "tasks" && !!openedTask && openedTask === state.how?.task);
        if (!isSeen && state.status !== "cancelled") {
          const ended = state.status === "success" ? "is done" : "stopped before the end";
          const level = state.status === "success" ? "info" : "warning";
          const isHere = state.project_path === useProjectStore.getState().currentProject?.path;
          const name = isHere ? state.pipeline_name : `${state.pipeline_name} (${folderName(state.project_path)})`;
          useUIStore.getState().addToast(`${name} ${ended}`, level, () => void showRun(state));
        }
      }),
      on<Extract<RunEvent, { name: "run-update-delta" }>>("run-update-delta", ({ node_result }) => {
        if (node_result?.cost_usd && node_result.finished_at) spent();
      }),
      on("node-log"),
      on("node-log-batch"),
      on("agent-update"),
      on<Extract<RunEvent, { name: "approval-requested" }>>("approval-requested", ({ name }) => {
        if (isNotified()) import("./lib/notifications").then((n) => n.notifyApprovalNeeded(name)).catch(() => {});
      }),
    ];
    listeners.push(listen<TriggerView[]>("triggers-changed", ({ payload }) => useTriggerStore.getState().receive(payload)));
    void restoreRuns(Promise.all(listeners));
    void useBudgetStore.getState().load();
    void useTriggerStore.getState().load(Promise.all(listeners));
    return () => {
      listeners.forEach((p) => p.then((stop) => stop()));
    };
  }, []);

  // Start file watcher and load data when project changes.
  // Use getState() inside the effect so the function refs don't trigger re-runs.
  useEffect(() => {
    if (!projectPath) return;

    const refreshData = () => {
      useAgentStore.getState().loadAgents(projectPath);
      usePipelineStore.getState().loadPipelines(projectPath);
    };

    refreshData();
    void useTaskStore.getState().open(projectPath);
    startWatching(projectPath).catch(() => {});

    // Listen for file changes and refresh (debounced to prevent rapid-fire)
    const unlisten = listen("file-changed", () => {
      if (debounceRef.current) clearTimeout(debounceRef.current);
      debounceRef.current = setTimeout(() => {
        refreshData();
        void usePipelineStore.getState().syncWithDisk();
      }, 500);
    });

    return () => {
      unlisten.then((fn) => fn());
      stopWatching().catch(() => {});
      if (debounceRef.current) clearTimeout(debounceRef.current);
    };
  }, [projectPath]);

  if (projectLoading) {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-background">
        <div className="text-sm text-subtle">Loading...</div>
      </div>
    );
  }

  if (!currentProject) {
    return <WelcomeScreen />;
  }

  const Module = page === "studio" ? null : MODULES[page];
  return (
    <div className="flex h-screen w-screen bg-background">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col">
        <MemoTopBar />
        <div className="relative min-h-0 flex-1">
          {/* Kept as it is, but neither drawn nor reachable, behind another module */}
          <div inert={!!Module} className={cn("absolute inset-0 flex flex-col", Module && "invisible")}>
            <div className="flex min-h-0 flex-1">
              <div className="flex min-w-0 flex-1 flex-col">
                <div className="relative min-h-0 flex-1 overflow-hidden">
                  <MemoCanvas />
                </div>
                <Dock />
              </div>
              <SidePanel />
            </div>
            <MemoBottomBar />
          </div>
          {Module && <ErrorBoundary key={page}><Module /></ErrorBoundary>}
        </div>
      </div>
      <CommandPalette />
      <ToastStack />
    </div>
  );
}
