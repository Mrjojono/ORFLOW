import { ChevronDown, Play } from "lucide-react";
import { useStudioRunning } from "../../hooks/useStudioRun";
import { canRunPart, PARTS } from "../../lib/runPart";
import { requestRun } from "../../lib/requestRun";
import { usePipelineStore } from "../../stores/pipelineStore";
import type { PipelineNode } from "../../types/pipeline";
import { Button } from "../ui/button";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "../ui/menu";

/** Runs only a part of the pipeline, chosen from this step. */
export default function RunPartMenu({ node }: { node: PipelineNode }) {
  const running = useStudioRunning();
  const possible = usePipelineStore((s) => !!s.currentPipeline && canRunPart(s.currentPipeline, node));
  if (!possible) return null;
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="outline" disabled={running} title={running ? "This pipeline is already running" : "Run a part of the pipeline"}>
          <Play />
          Run
          <ChevronDown className="!size-3 text-subtle" />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        {PARTS.map(({ extent, label }) => (
          <MenuItem key={extent} onSelect={() => void requestRun({ extent, step: node.id })}>{label}</MenuItem>
        ))}
      </MenuContent>
    </Menu>
  );
}
