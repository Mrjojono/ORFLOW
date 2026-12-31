import { useEffect, useRef, memo } from "react";
import { useProjectStore } from "./stores/projectStore";
import { usePipelineStore } from "./stores/pipelineStore";
import { useAgentStore } from "./stores/agentStore";
import { useRunStore } from "./stores/runStore";
import { useSettingsStore } from "./stores/settingsStore";
import { useUIStore } from "./stores/uiStore";
import { startWatching, stopWatching } from "./lib/tauri";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { RunState, RunStateDelta, NodeLogEvent, NodeLogBatchEvent, ApprovalRequest } from "./types/run";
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
  const handleRunUpdate = useRunStore((s) => s.handleRunUpdate);
  const handleRunDelta = useRunStore((s) => s.handleRunDelta);
  const handleNodeLog = useRunStore((s) => s.handleNodeLog);
  const handleNodeLogBatch = useRunStore((s) => s.handleNodeLogBatch);
  const handleApprovalRequest = useRunStore((s) => s.handleApprovalRequest);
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
  }, [loadRecentProjects, detectFromCwd, loadSettings]);

  useEffect(() => useRunStore.getState().setProject(projectPath ?? null), [projectPath]);

  // Settle unsaved changes before the window closes
  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      let leave = await usePipelineStore.getState().leavePipeline().catch(() => true);
      if (leave && useRunStore.getState().running) {
        const answer = await useUIStore.getState().ask({
          title: "A run is in progress",
          message: "Closing the app stops it. You will be able to resume it from the run history.",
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

  // Listen for executor events
  useEffect(() => {
    const unlisteners = [
      listen<RunState>("run-update", (e) => {
        handleRunUpdate(e.payload);
        // Desktop notification when run completes (only when app is backgrounded)
        const s = e.payload.status;
        if ((s === "success" || s === "failed" || s === "cancelled") && !document.hasFocus()) {
          const notifEnabled = useSettingsStore.getState().settings.notifications_enabled;
          if (notifEnabled) {
            import("./lib/notifications").then(({ notifyRunComplete }) => {
              notifyRunComplete(e.payload.pipeline_name, s);
            }).catch(() => {});
          }
        }
      }),
      listen<RunStateDelta>("run-update-delta", (e) => handleRunDelta(e.payload)),
      listen<NodeLogEvent>("node-log", (e) => handleNodeLog(e.payload)),
      listen<NodeLogBatchEvent>("node-log-batch", (e) => handleNodeLogBatch(e.payload)),
      listen<ApprovalRequest>("approval-requested", (e) => {
        handleApprovalRequest(e.payload);
        // Desktop notification for approval gates
        if (!document.hasFocus()) {
          const notifEnabled = useSettingsStore.getState().settings.notifications_enabled;
          if (notifEnabled) {
            import("./lib/notifications").then(({ notifyApprovalNeeded }) => {
              notifyApprovalNeeded(e.payload.name);
            }).catch(() => {});
          }
        }
      }),
    ];
    return () => {
      unlisteners.forEach((p) => p.then((fn) => fn()));
    };
  }, [handleRunUpdate, handleRunDelta, handleNodeLog, handleNodeLogBatch, handleApprovalRequest]);

  // Start file watcher and load data when project changes.
  // Use getState() inside the effect so the function refs don't trigger re-runs.
  useEffect(() => {
    if (!projectPath) return;

    const refreshData = () => {
      useAgentStore.getState().loadAgents(projectPath);
      usePipelineStore.getState().loadPipelines(projectPath);
    };

    refreshData();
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
