import { useState, useEffect, memo } from "react";
import { flushDraft, usePipelineStore } from "../../stores/pipelineStore";
import { useDraft } from "../../hooks/useDraft";
import { ArrowRight, MousePointerClick } from "lucide-react";
import { Button } from "../ui/button";
import { ConfirmDelete } from "../ui/confirm-delete";
import { Field } from "../ui/field";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";

export default memo(function EdgeConfig() {
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const selectedEdgeId = usePipelineStore((s) => s.selectedEdgeId);
  const updateEdge = usePipelineStore((s) => s.updateEdge);
  const removeEdge = usePipelineStore((s) => s.removeEdge);

  const edge = currentPipeline?.edges.find((e) => e.id === selectedEdgeId);

  const [condition, setCondition] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [loadedEdge, setLoadedEdge] = useState<typeof edge>();

  useEffect(() => {
    setLoadedEdge(edge);
    if (edge) {
      setCondition(edge.condition || "");
      setConfirmDelete(false);
    }
  }, [edge]);

  useDraft(
    loadedEdge === edge ? edge : undefined,
    { condition: condition || undefined },
    (changes) => edge && updateEdge(edge.id, changes),
  );

  if (!edge) {
    return (
      <EmptyState icon={<MousePointerClick />} title="Select an edge on the canvas to configure it" />
    );
  }

  const sourceNode = currentPipeline?.nodes.find((n) => n.id === edge.from);
  const targetNode = currentPipeline?.nodes.find((n) => n.id === edge.to);

  const handleDelete = () => {
    removeEdge(edge.id);
  };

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
              condition === "failure"
                ? "The next step only runs if this one fails."
                : condition === "always"
                  ? "The next step runs even if this one fails. Useful for cleaning up."
                  : "The next step only runs if this one succeeds."
            }
          >
            {(id) => (
              <Select
                id={id}
                value={condition || "success"}
                onValueChange={setCondition}
                options={[
                  { value: "success", label: "On success (default)" },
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
        {!confirmDelete && <Button variant="primary" onClick={flushDraft}>Apply Changes</Button>}
      </SheetFooter>
    </div>
  );
});
