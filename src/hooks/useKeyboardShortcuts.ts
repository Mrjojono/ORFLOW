import { useProjectStore } from "../stores/projectStore";
import { useEffect } from "react";
import { flushDraft, usePipelineStore } from "../stores/pipelineStore";
import { useUIStore } from "../stores/uiStore";
import { requestRun } from "../lib/requestRun";
import { exportPipelineFile } from "../lib/tauri";
import { addToast } from "../lib/errorReporter";

/** Everything that already answers to Space when it has the focus. */
const SPACE_CONTROLS =
  "button, [role=button], .react-flow__node, .react-flow__edge, a[href], select, summary, [role=combobox], [role=checkbox], [role=switch], [role=radio], [role=tab], [role=menuitem], [role=option], [role=dialog]";

const isTyping = (target: EventTarget | null) =>
  target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement ||
  (target instanceof Element && !!target.closest("[role=combobox], [role=dialog]"));

export function useKeyboardShortcuts() {
  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      const isMod = e.ctrlKey || e.metaKey;
      const { page, commandsOpen, setCommandsOpen, panelOpen, closePanel, closeDock, triggerFitView } = useUIStore.getState();

      if (isMod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandsOpen(!commandsOpen);
        return;
      }
      // The others act on the canvas: not when another page hides it
      if (page !== "studio") return;

      // Escape — close the settings, then the output
      if (e.key === "Escape") {
        if (e.defaultPrevented) return; // it closed a menu or a window above the panel
        e.preventDefault();
        if (panelOpen) closePanel();
        else closeDock();
        return;
      }

      // Ctrl+R — run pipeline
      if (isMod && e.key === "r") {
        e.preventDefault();
        void requestRun();
        return;
      }

      // Space — zoom to fit (when not focused on input)
      if (
        e.key === " " &&
        !isMod &&
        !(e.target instanceof HTMLInputElement) &&
        !(e.target instanceof HTMLTextAreaElement) &&
        !(e.target instanceof Element && e.target.closest(SPACE_CONTROLS))
      ) {
        e.preventDefault();
        triggerFitView();
        return;
      }

      // Copy, paste, select all: steps, unless a text is being edited or is selected
      if (isMod && !isTyping(e.target) && ["c", "v", "a"].includes(e.key)) {
        const { currentPipeline, selectedNodeIds, copyNodes, pasteNodes, select } = usePipelineStore.getState();
        if (e.key === "c" && (!selectedNodeIds.length || window.getSelection()?.toString())) return;
        e.preventDefault();
        if (e.key === "c") copyNodes();
        if (e.key === "v") pasteNodes();
        if (e.key === "a") select(currentPipeline?.nodes.map((n) => n.id) ?? []);
        return;
      }

      // Ctrl+Z — undo
      if (isMod && e.key === "z" && !e.shiftKey) {
        e.preventDefault();
        usePipelineStore.getState().undo();
        return;
      }

      // Ctrl+Shift+Z or Ctrl+Y — redo
      if (isMod && ((e.key === "z" && e.shiftKey) || e.key === "y")) {
        e.preventDefault();
        usePipelineStore.getState().redo();
        return;
      }

      // Ctrl+E — export pipeline
      if (isMod && e.key === "e") {
        e.preventDefault();
        flushDraft();
        const { currentPipeline } = usePipelineStore.getState();
        const project = useProjectStore.getState().currentProject;
        if (currentPipeline && project) {
          exportPipelineFile(project.path, currentPipeline).catch((e) => addToast(`Export failed: ${e}`));
        }
        return;
      }
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);
}
