import { useState, useEffect, memo } from "react";
import { usePipelineStore } from "../../stores/pipelineStore";
import { exitsOf } from "../../lib/nodeTypes";
import { ArrowRight, MousePointerClick } from "lucide-react";
import { ConfirmDelete } from "../ui/confirm-delete";
import { Field } from "../ui/field";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";

/** Before the id of a branch, to tell it from a condition. */
const BRANCH = "branch:";

export default memo(function EdgeConfig() {
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const selectedEdgeId = usePipelineStore((s) => s.selectedEdgeId);
  const updateEdge = usePipelineStore((s) => s.updateEdge);
  const removeItems = usePipelineStore((s) => s.removeItems);

  const edge = currentPipeline?.edges.find((e) => e.id === selectedEdgeId);

  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => setConfirmDelete(false), [selectedEdgeId]);
  const condition = edge?.condition || "success";
  const value = edge?.output !== undefined ? BRANCH + edge.output : condition;

  if (!edge) {
    return (
      <EmptyState icon={<MousePointerClick />} title="Select an edge on the canvas to configure it" />
    );
  }

  const sourceNode = currentPipeline?.nodes.find((n) => n.id === edge.from);
  const targetNode = currentPipeline?.nodes.find((n) => n.id === edge.to);

  const exits = sourceNode ? exitsOf(sourceNode) : [];
  const branch = exits.find((e) => e.id === edge.output);
  const change = (value: string) =>
    updateEdge(edge.id, value.startsWith(BRANCH) ? { output: value.slice(BRANCH.length), condition: undefined } : { condition: value, output: undefined });

  const handleDelete = () => removeItems([], [edge.id]);

  return (
    <div className="flex h-full flex-col">
      <SheetBody>
        <SheetSection>
          {/* What the link connects */}
          <div className="rounded-lg border border-border bg-elevated p-3">
            <div className="flex items-center gap-2 text-sm font-medium text-foreground">
              <span className="min-w-0 truncate">{sourceNode?.name || edge.from}</span>
              <ArrowRight className="size-3.5 shrink-0 text-subtle" />
              <span className="min-w-0 truncate">{targetNode?.name || edge.to}</span>
            </div>
            <div className="mt-0.5 truncate font-mono text-2xs text-subtle">{edge.id}</div>
          </div>

          <Field
            label="Condition"
            hint={
              branch
                ? `The next step only runs if "${branch.name}" is chosen.`
                : condition === "failure"
                ? "The next step only runs if this one fails."
                  : condition === "always"
                    ? "The next step runs even if this one fails. Useful for cleaning up."
                    : "The next step only runs if this one succeeds."
            }
          >
            {(id) => (
              <Select
                id={id}
                value={value}
                onValueChange={(v) => v !== value && change(v)}
                options={[
                  ...exits.map((e) => ({ value: BRANCH + e.id, label: e.name, hint: "branch" })),
                  { value: "success", label: exits.length ? "Whatever the branch" : "On success (default)" },
                  { value: "failure", label: "On failure" },
                  { value: "always", label: "Always" },
                ]}
              />
            )}
          </Field>
        </SheetSection>
      </SheetBody>

      <SheetFooter>
        <ConfirmDelete label="Delete edge" question="Delete this edge?" asking={confirmDelete} onAsk={setConfirmDelete} onConfirm={handleDelete} />
      </SheetFooter>
    </div>
  );
});
