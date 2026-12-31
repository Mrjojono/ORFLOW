import { useState, useEffect, memo } from "react";
import { renderMarkdown } from "../../lib/markdown";
import { useAgentStore } from "../../stores/agentStore";
import { useProjectStore } from "../../stores/projectStore";
import { useUIStore } from "../../stores/uiStore";
import { Bot, ChevronLeft, Circle, Eye } from "lucide-react";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { ConfirmDelete } from "../ui/confirm-delete";
import { EmptyState, SheetFooter } from "../ui/sheet";

export default memo(function AgentEditor() {
  const selectedAgent = useAgentStore((s) => s.selectedAgent);
  const saving = useAgentStore((s) => s.saving);
  const saveAgent = useAgentStore((s) => s.saveAgent);
  const deleteAgent = useAgentStore((s) => s.deleteAgent);
  const currentProject = useProjectStore((s) => s.currentProject);
  const openPanel = useUIStore((s) => s.openPanel);
  const [content, setContent] = useState("");
  const [dirty, setDirty] = useState(false);
  const [showPreview, setShowPreview] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  useEffect(() => {
    if (selectedAgent) {
      setContent(selectedAgent.content);
      setDirty(false);
      setConfirmDelete(false);
    }
  }, [selectedAgent]);

  if (!selectedAgent) {
    return (
      <EmptyState icon={<Bot />} title="Select an agent from the library to edit" />
    );
  }

  const handleSave = async () => {
    await saveAgent(selectedAgent.path, content);
    setDirty(false);
    // Refresh agent list
    if (currentProject) {
      useAgentStore.getState().loadAgents(currentProject.path);
    }
  };

  const handleDelete = async () => {
    if (!currentProject) return;
    await deleteAgent(selectedAgent.path, currentProject.path);
    openPanel("library");
  };

  return (
    <div className="flex h-full flex-col">
      {/* Toolbar */}
      <div className="flex shrink-0 items-center gap-1.5 border-b border-border-subtle py-2 pr-3 pl-2">
        <Button variant="ghost" size="icon-sm" onClick={() => openPanel("library")} title="Back to library">
          <ChevronLeft />
        </Button>
        <span className="min-w-0 truncate text-sm font-medium text-foreground">{selectedAgent.name}</span>
        {dirty && <Badge><Circle className="size-1.5 fill-warning text-warning" />unsaved</Badge>}
        <Button variant="ghost" size="sm" aria-pressed={showPreview} onClick={() => setShowPreview(!showPreview)} className="ml-auto">
          <Eye />
          Preview
        </Button>
      </div>

      {/* Text, and what it looks like below */}
      <textarea
        aria-label="Agent instructions"
        value={content}
        onChange={(e) => {
          setContent(e.target.value);
          setDirty(true);
        }}
        onKeyDown={(e) => {
          if ((e.ctrlKey || e.metaKey) && e.key === "s") {
            e.preventDefault();
            if (dirty) handleSave();
          }
        }}
        className="min-h-0 w-full flex-1 resize-none bg-background p-4 font-mono text-xs leading-relaxed text-secondary focus-visible:-outline-offset-2"
        placeholder="Write your agent instructions in Markdown..."
        spellCheck={false}
      />
      {showPreview && (
        <div className="min-h-0 flex-1 overflow-y-auto border-t border-border p-4">
          <div
            className="prose markdown-preview text-sm break-words"
            dangerouslySetInnerHTML={{ __html: renderMarkdown(content) }}
          />
        </div>
      )}

      <SheetFooter>
        <ConfirmDelete
          label="Delete agent"
          question={`Delete ${selectedAgent.name}?`}
          asking={confirmDelete}
          onAsk={setConfirmDelete}
          onConfirm={handleDelete}
        />
        {!confirmDelete && (
          <Button variant="primary" onClick={handleSave} disabled={!dirty || saving}>
            {saving ? "Saving..." : "Save"}
          </Button>
        )}
      </SheetFooter>
    </div>
  );
});
