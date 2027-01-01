import { formatCost, formatMoment } from "../../lib/format";
import { useState, useEffect } from "react";
import type { PipelineVariables, Pipeline } from "../../types/pipeline";
import { nodeType } from "../../lib/nodeTypes";
import { estimateRun, type RunEstimate } from "../../lib/tauri";
import { describePart } from "../../lib/runPart";
import { lastRunOf } from "../../lib/runs";
import { useProjectStore } from "../../stores/projectStore";
import { useBudgetStore } from "../../stores/budgetStore";
import type { Earlier } from "../../stores/uiStore";
import { describeBudget, levelOf } from "../../lib/budgets";
import { StatusIcon } from "../ui/status";
import type { How, Part } from "../../types/run";
import type { Task } from "../../types/task";
import { fillFromTask, taskText } from "../../lib/tasks";
import { Play } from "lucide-react";
import { Button } from "../ui/button";
import { CheckField } from "../ui/checkbox";
import { Dialog, DialogBody, DialogFooter } from "../ui/dialog";
import { Field } from "../ui/field";
import { Input, Textarea } from "../ui/input";

interface InputPromptProps {
  open: boolean;
  pipeline: Pipeline | null;
  variables: PipelineVariables;
  /** What to run, if it is not the whole pipeline. */
  part: Part | null;
  /** The run whose results are used. None: the last one. */
  after: Earlier | null;
  /** The task it works on. */
  task: Task | null;
  onRun: (inputs: Record<string, string>, how: How) => void;
  onCancel: () => void;
}

export default function InputPrompt({
  open,
  pipeline,
  variables,
  part,
  after,
  task,
  onRun,
  onCancel,
}: InputPromptProps) {
  const varKeys = Object.keys(variables);

  // Compute root node inputs: inputs on nodes that have no incoming edges
  // and are not children of a parallel group.
  // These are the "entry point" values the user needs to provide.
  const rootInputKeys = (() => {
    if (!pipeline) return [];
    const targetNodeIds = new Set(pipeline.edges.map((e) => e.to));
    // Collect all child IDs of parallel/loop groups — they're implicitly connected
    const parallelChildIds = new Set<string>();
    for (const node of pipeline.nodes) {
      if (nodeType(node.type).has_children && node.children) {
        for (const cid of node.children) parallelChildIds.add(cid);
      }
    }
    const rootNodes = pipeline.nodes.filter(
      (n) => !targetNodeIds.has(n.id) && !parallelChildIds.has(n.id),
    );
    const keys = new Set<string>();
    for (const node of rootNodes) {
      for (const inp of node.inputs) {
        // Skip inputs that are already pipeline variables
        if (!(inp in variables)) {
          keys.add(inp);
        }
      }
    }
    return [...keys];
  })();

  const [values, setValues] = useState<Record<string, string>>(() => {
    const init: Record<string, string> = {};
    varKeys.forEach((k) => {
      init[k] = variables[k] || "";
    });
    rootInputKeys.forEach((k) => {
      init[k] = "";
    });
    return init;
  });

  const [estimate, setEstimate] = useState<RunEstimate | null>(null);
  const [costLoading, setCostLoading] = useState(true);

  const project = useProjectStore((s) => s.currentProject?.path);
  const budgets = useBudgetStore((s) => s.budgets);
  const low = budgets.filter((b) => levelOf(b) !== "fine" && (!b.project_path || b.project_path === project));

  const [samples, setSamples] = useState(false);
  // To try a part, what was kept for that is what one wants
  useEffect(() => setSamples(!!part), [open, part]);

  useEffect(() => {
    if (!open || !pipeline) return;
    let cancelled = false;
    setCostLoading(true);
    estimateRun(pipeline, useProjectStore.getState().currentProject?.path ?? "", { part: part ?? undefined, samples })
      .then((est) => { if (!cancelled) setEstimate(est); })
      .catch(() => { if (!cancelled) setEstimate(null); })
      .finally(() => { if (!cancelled) setCostLoading(false); });
    return () => { cancelled = true; };
  }, [open, pipeline, part, samples]);

  // Reset values when variables or pipeline change
  useEffect(() => {
    const init: Record<string, string> = {};
    Object.keys(variables).forEach((k) => {
      init[k] = variables[k] || "";
    });
    rootInputKeys.forEach((k) => {
      init[k] = "";
    });
    if (task) Object.assign(init, fillFromTask(Object.keys(init), task));
    for (const [k, value] of Object.entries(after?.inputs ?? {})) if (k in init) init[k] = value;
    setValues(init);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [variables, pipeline, after, task]);

  if (!open) return null;

  // Use backend estimate for node counts and cost projections
  const sampleCount = estimate?.sample_count ?? 0;
  const aiCount = estimate?.ai_node_count ?? 0;
  const shellCount = estimate?.shell_node_count ?? 0;
  const subPipelineCount = pipeline
    ? pipeline.nodes.filter((n) => nodeType(n.type).role === "group" && !nodeType(n.type).has_children).length
    : 0;
  const otherCount = (estimate?.other_node_count ?? 0) - subPipelineCount;

  const requiredTools = pipeline
    ? [...new Set(
        pipeline.nodes
          .filter((n) => n.requires_tools?.length)
          .flatMap((n) => n.requires_tools!)
      )]
    : [];

  const avgAiCost = estimate?.avg_ai_cost ?? null;
  const hasEstimate = estimate?.estimated_low != null;
  const estimatedLow = estimate?.estimated_low ?? null;
  const estimatedHigh = estimate?.estimated_high ?? null;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onRun(values, {
      part: part ?? undefined,
      after: (part && pipeline && (after?.run ?? lastRunOf(pipeline))) || undefined,
      task: task?.id,
      samples: (samples && sampleCount > 0) || undefined,
    });
  };

  const runButtonLabel = (() => {
    if (hasEstimate && estimatedLow !== null) {
      return `Run ~${formatCost(estimatedLow)}+`;
    }
    return "Run";
  })();

  const hasFields = rootInputKeys.length > 0 || varKeys.length > 0;
  const field = (key: string, placeholder: string, autoFocus = false) => (
    <Field
      key={key}
      label={<span className="font-mono">{key}</span>}
      action={task && !values[key] && <Button type="button" size="xs" variant="ghost" onClick={() => setValues((v) => ({ ...v, [key]: taskText(task) }))}>Use the task</Button>}
    >
      {(id) => {
        const props = {
          id,
          value: values[key] || "",
          onChange: (e: { target: { value: string } }) => setValues((v) => ({ ...v, [key]: e.target.value })),
          placeholder,
          autoFocus,
        };
        // A single line would lose the others
        return props.value.includes("\n") ? <Textarea rows={5} {...props} /> : <Input {...props} />;
      }}
    </Field>
  );
  const isTold = !task || Object.values(values).some((value) => value.includes(task.title));

  const counts = [
    aiCount > 0 && `${aiCount} AI node${aiCount !== 1 ? "s" : ""}`,
    shellCount > 0 && `${shellCount} shell node${shellCount !== 1 ? "s" : ""}`,
    subPipelineCount > 0 && `${subPipelineCount} sub-pipeline${subPipelineCount !== 1 ? "s" : ""}`,
    otherCount > 0 && `${otherCount} other`,
  ].filter(Boolean);

  return (
    <Dialog
      open
      onClose={onCancel}
      closeOnOutsideClick={false}
      icon={<Play />}
      title={part ? "Run a Part" : "Run Pipeline"}
      description={task && !part ? `“${pipeline?.name}” will work on “${task.title}”.` : part && pipeline ? describePart(pipeline, part) : hasFields ? "Provide inputs and variables before starting." : "Ready to run this pipeline."}
      className="max-w-md"
    >
      <form onSubmit={handleSubmit} className="flex min-h-0 flex-col">
        <DialogBody className="flex flex-col gap-5">
          {/* Pipeline inputs (root node entry-point data) */}
          {rootInputKeys.length > 0 && (
            <section className="flex flex-col gap-3">
              <h3 className="text-xs font-semibold text-foreground">Pipeline Inputs</h3>
              {rootInputKeys.map((key, i) => field(key, `Enter ${key}...`, i === 0))}
            </section>
          )}
          {/* Pipeline variables (global substitutions) */}
          {varKeys.length > 0 && (
            <section className="flex flex-col gap-3">
              {rootInputKeys.length > 0 && <h3 className="text-xs font-semibold text-foreground">Variables</h3>}
              {varKeys.map((key) => field(key, variables[key] || `Enter ${key}...`))}
            </section>
          )}

          {!isTold && (
            <p className="text-xs text-subtle">
              This pipeline is not told what the task is.{" "}
              {hasFields ? "Put it in one of these fields" : "Add a variable named “task” in its settings, then write $task in a step"} if it needs to know.
            </p>
          )}
          {part && part.extent !== "until" && (
            <p className="text-xs text-subtle">The steps before are not run again: {after ? `their results of ${formatMoment(after.started_at)} are used` : "their last results are used"}.</p>
          )}
          {sampleCount > 0 && (
            <CheckField
              label={`Use the test data of ${sampleCount} ${sampleCount === 1 ? "step" : "steps"}`}
              hint="They give the result that you kept, without doing their work."
              checked={samples}
              onCheckedChange={setSamples}
            />
          )}

          {/* Cost Estimate Section */}
          {pipeline && (
            <section className="rounded-lg border border-border bg-elevated px-4 py-3 text-xs text-subtle">
              <h3 className="font-medium text-muted">Cost Estimate</h3>
              {costLoading ? (
                <p className="mt-1">Calculating...</p>
              ) : aiCount === 0 && subPipelineCount === 0 ? (
                <p className="mt-1 text-sm text-foreground">No AI nodes — this run is free</p>
              ) : (
                <div className="mt-1 flex flex-col gap-1">
                  {hasEstimate && estimatedLow !== null && estimatedHigh !== null ? (
                    <>
                      <p className="text-sm font-semibold text-foreground tabular-nums">
                        Estimated: {formatCost(estimatedLow)} – {formatCost(estimatedHigh)}
                      </p>
                      <p>
                        Based on avg {formatCost(avgAiCost!)}/AI node
                        {subPipelineCount > 0 ? " (top-level only)" : ""}
                      </p>
                    </>
                  ) : aiCount === 0 && subPipelineCount > 0 ? (
                    <p className="text-sm text-foreground">Cost depends on sub-pipeline contents</p>
                  ) : (
                    <p className="text-sm text-foreground">No estimate yet — first AI run</p>
                  )}
                  <p>{counts.join(" · ")}</p>
                  {subPipelineCount > 0 && <p>Sub-pipelines may contain additional AI nodes not reflected in the estimate</p>}
                  {requiredTools.length > 0 && <p>Requires MCP: {requiredTools.join(", ")}</p>}
                  {estimate?.max_cost_usd != null && (
                    <p className="text-muted">Budget cap: {formatCost(estimate.max_cost_usd)}</p>
                  )}
                  {low.map((budget) => (
                    <p key={budget.project_path} className="flex items-center gap-1.5 text-secondary">
                      <StatusIcon status="budget_exceeded" />
                      {describeBudget(budget)}
                    </p>
                  ))}
                </div>
              )}
            </section>
          )}
        </DialogBody>

        <DialogFooter>
          <Button type="button" variant="ghost" onClick={onCancel}>Cancel</Button>
          <Button type="submit" variant="primary">{runButtonLabel}</Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
