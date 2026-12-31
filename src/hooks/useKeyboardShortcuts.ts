import { useEffect } from "react";
import { flushDraft, usePipelineStore } from "../stores/pipelineStore";
import { useUIStore } from "../stores/uiStore";
import { requestRun } from "../lib/requestRun";
import { exportPipelineFile } from "../lib/tauri";
import { addToast } from "../lib/errorReporter";

/** Everything that already answers to Space when it has the focus. */
const SPACE_CONTROLS =
  "button, a[href], select, summary, [role=combobox], [role=checkbox], [role=switch], [role=radio], [role=tab], [role=menuitem], [role=option], [role=dialog]";

export function useKeyboardShortcuts() {
  const savePipeline = usePipelineStore((s) => s.savePipeline);
  const selectedNodeId = usePipelineStore((s) => s.selectedNodeId);
  const removeNode = usePipelineStore((s) => s.removeNode);
  const selectNode = usePipelineStore((s) => s.selectNode);
  const undo = usePipelineStore((s) => s.undo);
  const redo = usePipelineStore((s) => s.redo);
  const copyNode = usePipelineStore((s) => s.copyNode);
  const pasteNode = usePipelineStore((s) => s.pasteNode);
  const closePanel = useUIStore((s) => s.closePanel);
  const triggerFitView = useUIStore((s) => s.triggerFitView);

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      const isMod = e.ctrlKey || e.metaKey;
      const { page, commandsOpen, setCommandsOpen, panelOpen, closeDock } = useUIStore.getState();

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

      // Delete/Backspace — delete selected node (handled by React Flow)
      // We don't override here since React Flow's deleteKeyCode handles it

      // Ctrl+C — copy node (guarded against input/textarea focus)
      if (
        isMod &&
        e.key === "c" &&
        !(e.target instanceof HTMLInputElement) &&
        !(e.target instanceof HTMLTextAreaElement) &&
        !(e.target instanceof Element && e.target.closest("[role=combobox]"))
      ) {
        if (selectedNodeId) {
          e.preventDefault();
          copyNode();
          return;
        }
      }

      // Ctrl+V — paste node (guarded against input/textarea focus)
      if (
        isMod &&
        e.key === "v" &&
        !(e.target instanceof HTMLInputElement) &&
        !(e.target instanceof HTMLTextAreaElement) &&
        !(e.target instanceof Element && e.target.closest("[role=combobox]"))
      ) {
        e.preventDefault();
        pasteNode();
        return;
      }

      // Ctrl+Z — undo
      if (isMod && e.key === "z" && !e.shiftKey) {
        e.preventDefault();
        undo();
        return;
      }

      // Ctrl+Shift+Z or Ctrl+Y — redo
      if (isMod && ((e.key === "z" && e.shiftKey) || e.key === "y")) {
        e.preventDefault();
        redo();
        return;
      }

      // Ctrl+E — export pipeline
      if (isMod && e.key === "e") {
        e.preventDefault();
        flushDraft();
        const { currentPipeline } = usePipelineStore.getState();
        if (currentPipeline) {
          exportPipelineFile(currentPipeline).catch((e) => addToast(`Export failed: ${e}`));
        }
        return;
      }
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [
    selectedNodeId,
    savePipeline,
    removeNode,
    selectNode,
    closePanel,
    triggerFitView,
    undo,
    redo,
    copyNode,
    pasteNode,
  ]);
}
