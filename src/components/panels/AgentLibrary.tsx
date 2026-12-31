import { useState, useMemo, memo } from "react";
import { useAgentStore } from "../../stores/agentStore";
import { useProjectStore } from "../../stores/projectStore";
import { useUIStore } from "../../stores/uiStore";
import { logError, addToast } from "../../lib/errorReporter";
import { Bot, Plus, Search } from "lucide-react";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { EmptyState, SheetBody } from "../ui/sheet";

export default memo(function AgentLibrary() {
  const agents = useAgentStore((s) => s.agents);
  const loading = useAgentStore((s) => s.loading);
  const selectAgent = useAgentStore((s) => s.selectAgent);
  const currentProject = useProjectStore((s) => s.currentProject);
  const openPanel = useUIStore((s) => s.openPanel);
  const [search, setSearch] = useState("");
  const [showCreate, setShowCreate] = useState(false);
  const [newName, setNewName] = useState("");

  const filtered = useMemo(() => agents.filter(
    (a) =>
      (a.display_name ?? a.name ?? "").toLowerCase().includes(search.toLowerCase()) ||
      (a.description ?? "").toLowerCase().includes(search.toLowerCase()),
  ), [agents, search]);

  const handleSelect = async (path: string) => {
    await selectAgent(path);
    openPanel("editor");
  };

  const handleCreate = async () => {
    if (!currentProject || !newName.trim()) return;
    const { createAgent } = useAgentStore.getState();
    const defaultContent = `# ${newName.trim()}\n\nDescribe what this agent does.\n`;
    try {
      const path = await createAgent(
        currentProject.path,
        newName.trim(),
        defaultContent,
      );
      setShowCreate(false);
      setNewName("");
      await selectAgent(path);
      openPanel("editor");
    } catch (e) {
      logError(`Agent creation failed: ${e}`, "AgentLibrary");
      addToast(`Agent creation failed: ${e}`);
    }
  };

  return (
    <div className="flex h-full flex-col">
      <div className="flex shrink-0 flex-col gap-2 border-b border-border-subtle p-4">
        <div className="relative">
          <Search className="pointer-events-none absolute top-2 left-2.5 size-4 text-subtle" />
          <Input
            aria-label="Search agents"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search agents..."
            className="pl-8"
          />
        </div>

        {showCreate ? (
          <div className="flex gap-2">
            <Input
              aria-label="Agent name"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              placeholder="Agent name..."
              onKeyDown={(e) => e.key === "Enter" && handleCreate()}
              autoFocus
            />
            <Button
              variant="ghost"
              onClick={() => {
                setShowCreate(false);
                setNewName("");
              }}
            >
              Cancel
            </Button>
            <Button variant="primary" onClick={handleCreate}>Create</Button>
          </div>
        ) : (
          <Button variant="outline" onClick={() => setShowCreate(true)}>
            <Plus />
            New Agent
          </Button>
        )}
      </div>

      {loading ? (
        <EmptyState title="Loading agents..." />
      ) : filtered.length === 0 ? (
        <EmptyState
          icon={<Bot />}
          title={agents.length === 0
            ? "No agents yet. Create your first one!"
            : "No agents match your search."}
        />
      ) : (
        <SheetBody className="p-2">
          {filtered.map((agent) => (
            <button
              key={agent.path}
              onClick={() => handleSelect(agent.path)}
              className="flex w-full items-start gap-2.5 rounded-md px-2 py-2 text-left transition-colors duration-100 hover:bg-hover"
            >
              <Bot className="mt-0.5 size-4 shrink-0 text-subtle" />
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-2 text-sm font-medium text-foreground">
                  <span className="truncate">{agent.display_name ?? agent.name}</span>
                  {agent.origin === "pipeline" && <Badge>pipeline</Badge>}
                </span>
                {agent.description && (
                  <span className="mt-0.5 line-clamp-2 text-xs text-subtle">{agent.description}</span>
                )}
              </span>
            </button>
          ))}
        </SheetBody>
      )}
    </div>
  );
});
