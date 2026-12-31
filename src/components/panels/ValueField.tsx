import { useMemo, useState } from "react";
import { usePipelineStore } from "../../stores/pipelineStore";
import type { PipelineNode } from "../../types/pipeline";
import { allResults, resultsFor, type Result } from "../../lib/results";
import { Input } from "../ui/input";
import { Select } from "../ui/select";

/** Results that can be chosen: those before a step, or all those of the pipeline. */
export function useResults(node?: PipelineNode): Result[] {
  const pipeline = usePipelineStore((s) => s.currentPipeline);
  const pipelines = usePipelineStore((s) => s.pipelines);
  return useMemo(() => {
    if (!pipeline) return [];
    return node ? resultsFor(pipeline, node, pipelines) : allResults(pipeline, pipelines);
  }, [pipeline, pipelines, node]);
}

interface ValueFieldProps {
  "aria-label": string;
  value: string;
  onChange: (value: string) => void;
  results: Result[];
  /** What an empty value means. */
  empty: string;
}

const TEXT = "\0text";

/** The result of a step, chosen by its name, or any text. */
export default function ValueField({ value, onChange, results, empty, ...aria }: ValueFieldProps) {
  const [typing, setTyping] = useState(false);
  const chosen = results.some((r) => r.ref === value);
  const isText = !chosen && (typing || value !== "");
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-1">
      <Select
        size="sm"
        {...aria}
        value={isText ? TEXT : value}
        onValueChange={(v) => {
          setTyping(v === TEXT);
          onChange(v === TEXT ? value : v);
        }}
        options={[
          { value: "", label: empty },
          ...results.map((r) => ({ value: r.ref, label: r.label })),
          { value: TEXT, label: "Text or variable…" },
        ]}
      />
      {isText && (
        <Input
          aria-label={`${aria["aria-label"]}: text`}
          value={value}
          onChange={(e) => {
            setTyping(true);
            onChange(e.target.value);
          }}
          placeholder="$variable, or any text"
          className="h-7 px-2 font-mono text-xs"
        />
      )}
    </div>
  );
}
