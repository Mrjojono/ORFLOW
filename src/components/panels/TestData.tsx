import { useState } from "react";
import { FlaskConical } from "lucide-react";
import { useNodeResult, useStudioRun } from "../../hooks/useStudioRun";
import { addToast } from "../../lib/errorReporter";
import { resultNames } from "../../lib/nodeTypes";
import { getStepResult } from "../../lib/tauri";
import { usePipelineStore } from "../../stores/pipelineStore";
import type { PipelineNode, Sample } from "../../types/pipeline";
import { Button } from "../ui/button";
import { Field } from "../ui/field";
import { Input, Textarea } from "../ui/input";
import { SheetSection } from "../ui/sheet";

/** A result kept with the step, to try what follows without doing its work again. */
export default function TestData({ node }: { node: PipelineNode }) {
  const run = useStudioRun()?.state.run_id;
  const worked = useNodeResult(node.id)?.status === "Success";
  const [reading, setReading] = useState(false);
  const { sample } = node;
  const set = (next: Sample | undefined, key?: string) => usePipelineStore.getState().updateNode(node.id, { sample: next }, key && `sample ${node.id} ${key}`);

  const keepLast = async () => {
    if (!run) return;
    setReading(true);
    try {
      const { output, results } = await getStepResult(run, node.id);
      set({ output, results });
    } catch (e) {
      addToast(String(e), "warning");
    }
    setReading(false);
  };

  const last = worked && (
    <Button size="sm" variant="outline" disabled={reading} onClick={() => void keepLast()}>
      <FlaskConical />
      {sample ? "Replace with the last result" : "Keep the last result"}
    </Button>
  );
  if (!sample) {
    return (
      <SheetSection title="Test data" description="Keep a result here to try the next steps without doing this one again. A normal run does not use it.">
        <div className="flex flex-wrap gap-2">
          {last}
          <Button size="sm" variant="ghost" onClick={() => set({ output: "" })}>Write it</Button>
        </div>
      </SheetSection>
    );
  }
  const names = [...new Set([...resultNames(node), ...Object.keys(sample.results ?? {})])];
  return (
    <SheetSection
      title="Test data"
      description="Given instead of the work of this step, when you ask for it before a run. Saved in the file of the pipeline."
      action={<Button size="xs" variant="ghost" onClick={() => set(undefined)}>Remove</Button>}
    >
      <Field label="Result">
        {(id) => <Textarea id={id} rows={5} className="font-mono text-xs" value={sample.output} onChange={(e) => set({ ...sample, output: e.target.value }, "output")} />}
      </Field>
      {names.map((name) => (
        <Field key={name} label={<span className="font-mono">{name}</span>}>
          {(id) => (
            <Input
              id={id}
              className="font-mono text-xs"
              value={sample.results?.[name] ?? ""}
              onChange={(e) => set({ ...sample, results: { ...sample.results, [name]: e.target.value } }, name)}
            />
          )}
        </Field>
      ))}
      {last && <div>{last}</div>}
    </SheetSection>
  );
}
