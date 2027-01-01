import { useEffect, useMemo, useState } from "react";
import { Eye, Pencil } from "lucide-react";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useAgentStore } from "../../stores/agentStore";
import type { PipelineNode } from "../../types/pipeline";
import { calledPipeline, MISSING_PIPELINE } from "../../lib/calledPipeline";
import { branchesOf, nodeType, type AnswerPart, type NodeField, type Rules } from "../../lib/nodeTypes";
import { MODEL_OPTIONS, modelName } from "../../data/models";
import { modelChoices } from "../../lib/providers";
import { useProjectStore } from "../../stores/projectStore";
import { useProviderStore } from "../../stores/providerStore";
import type { Result } from "../../lib/results";
import { InsertResult, PairsField, SecretField, ShapeField } from "./ListFields";
import { BranchesField, RulesField } from "./RulesField";
import ValueField, { useResults } from "./ValueField";
import { Button } from "../ui/button";
import { CheckField, Checkbox } from "../ui/checkbox";
import { Field, Hint } from "../ui/field";
import { Input, NumberInput, Textarea } from "../ui/input";
import { Select } from "../ui/select";

interface ControlProps<T = string> {
  id: string;
  value: T;
  onChange: (value: unknown) => void;
  field: NodeField;
}

interface SettingFieldProps {
  field: NodeField;
  node: PipelineNode;
  value: unknown;
  onChange: (value: unknown) => void;
  /** The simple mode has no preview. */
  isSimple: boolean;
}

/** The control for one setting of a step, chosen from what its type says of it. */
export default function SettingField({ field, node, value, onChange, isSimple }: SettingFieldProps) {
  const [preview, setPreview] = useState(false);
  const { input } = field;
  const results = useResults(node);
  const text = value === undefined || value === null ? "" : String(value);

  if (input.kind === "switch") {
    return (
      <CheckField
        id={`setting-${field.key}`}
        label={field.label}
        hint={field.help}
        checked={value === true}
        onCheckedChange={(checked) => onChange(checked)}
      />
    );
  }
  if (input.kind === "steps") {
    return <Steps field={field} node={node} chosen={Array.isArray(value) ? value : []} onChange={onChange} />;
  }

  if (input.kind === "several") {
    const chosen = Array.isArray(value) ? (value as string[]) : [];
    return (
      <div className="flex flex-col gap-1.5" role="group" aria-label={field.label}>
        <div className="text-xs font-medium text-muted">{field.label}</div>
        <div className="flex flex-wrap gap-1">
          {input.options.map((o) => {
            const on = chosen.includes(o.value);
            // In the order of the choices, not of the clicks
            const next = input.options.map((x) => x.value).filter((v) => (v === o.value ? !on : chosen.includes(v)));
            return <Button key={o.value} type="button" size="sm" variant={on ? "secondary" : "outline"} aria-pressed={on} className={on ? "border-border-strong" : "text-subtle"} onClick={() => onChange(next)}>{o.label}</Button>;
          })}
        </div>
        {field.help && <Hint>{field.help}</Hint>}
      </div>
    );
  }

  if (["rules", "branches", "arguments", "pairs", "shape"].includes(input.kind)) {
    return <Conditions field={field} node={node} value={value} onChange={onChange} results={results} />;
  }

  const props = { value: text, onChange, field };
  const canPreview = input.kind === "text" && !isSimple;
  // The simple mode has its own buttons for that
  const takesResults = ["text", "code", "line"].includes(input.kind) && !isSimple && !preview;
  return (
    <Field
      id={`setting-${field.key}`}
      label={field.label}
      hint={field.help}
      action={
        (canPreview || takesResults) && (
          <>
            {takesResults && <InsertResult target={`setting-${field.key}`} value={text} onChange={onChange} results={results} />}
            {canPreview && (
              <Button type="button" variant="ghost" size="xs" onClick={() => setPreview(!preview)}>
                {preview ? <Pencil /> : <Eye />}
                {preview ? "Edit" : "Preview"}
              </Button>
            )}
          </>
        )
      }
    >
      {(id) => {
        switch (input.kind) {
          case "text":
            return canPreview && preview ? <Preview text={text} /> : <TextArea id={id} {...props} />;
          case "code":
            return <TextArea id={id} {...props} code />;
          case "number":
            return <Num id={id} {...props} min={input.min} max={input.max} />;
          case "choice":
            return <Select id={id} value={text} onValueChange={onChange} options={input.options} />;
          case "separator":
            return <Separator id={id} {...props} />;
          case "agent":
            return <Agent id={id} {...props} />;
          case "model":
            return <Model id={id} {...props} />;
          case "anymodel":
            return <AnyModel id={id} {...props} />;
          case "pipeline":
            return <OtherPipeline id={id} {...props} />;
          case "secret":
            return <SecretField id={id} value={text} onChange={onChange} required={field.required} />;
          case "line":
            return <Input id={id} value={text} onChange={(e) => onChange(e.target.value)} placeholder={field.placeholder} className="font-mono text-xs" />;
          case "list":
            return <Input id={id} value={text} onChange={(e) => onChange(e.target.value)} placeholder={field.placeholder} />;
        }
      }}
    </Field>
  );
}

function TextArea({ id, value, onChange, field, code }: ControlProps & { code?: boolean }) {
  return (
    <Textarea
      id={id}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      rows={6}
      className={code ? "font-mono text-xs" : undefined}
      placeholder={field.placeholder}
    />
  );
}

function Preview({ text }: { text: string }) {
  // Loaded on first use: most sessions never open the preview
  const [html, setHtml] = useState("");
  useEffect(() => {
    let shown = true;
    import("../../lib/markdown").then((m) => shown && setHtml(m.renderMarkdown(text)));
    return () => { shown = false; };
  }, [text]);
  return (
    <div
      className="markdown-preview min-h-30 w-full overflow-y-auto rounded-md border border-border bg-field px-2.5 py-1.5 text-sm"
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}

function Num({ id, value, onChange, field, min, max }: ControlProps & { min: number; max: number }) {
  // A variable is allowed where the file has one: a number field would erase it.
  if (value !== "" && Number.isNaN(Number(value))) {
    return <Input id={id} value={value} onChange={(e) => onChange(e.target.value)} className="font-mono" />;
  }
  return (
    <NumberInput
      id={id}
      min={min}
      max={max}
      value={value}
      placeholder={field.placeholder}
      onChange={(e) => onChange(e.target.value === "" ? undefined : Number(e.target.value))}
      onBlur={(e) => {
        // What the field holds now, not what it held when it was last drawn
        const typed = e.target.value;
        onChange(typed === "" ? undefined : Math.min(max, Math.max(min, Number(typed))));
      }}
    />
  );
}

const SEPARATORS = [
  { value: "newline", label: "Newline" },
  { value: "comma", label: "Comma" },
  { value: "space", label: "Space" },
  { value: "tab", label: "Tab" },
];

function Separator({ id, value, onChange }: ControlProps) {
  const [custom, setCustom] = useState(false);
  const known = !custom && (value === "" || SEPARATORS.some((o) => o.value === value));
  return (
    <>
      <Select
        id={id}
        value={known ? value || "newline" : "custom"}
        onValueChange={(v) => {
          setCustom(v === "custom");
          onChange(v === "custom" ? "" : v);
        }}
        options={[...SEPARATORS, { value: "custom", label: "Custom" }]}
      />
      {!known && (
        <Input
          aria-label="Custom separator"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          placeholder="e.g., || or ; or any delimiter"
          className="font-mono"
        />
      )}
    </>
  );
}

function Agent({ id, value, onChange }: ControlProps) {
  const agents = useAgentStore((s) => s.agents);
  const path = usePipelineStore((s) => s.currentPipelinePath);
  // The agent made from this very pipeline would run itself
  const others = useMemo(() => {
    const own = path?.split(/[\\/]/).pop()?.replace(".pipeline.json", "").toLowerCase();
    if (!own) return agents;
    return agents.filter((a) => {
      const name = a.name.toLowerCase();
      const isOwn = name === own || name === `_pipeline--${own}`;
      return !isOwn && !(a.origin === "pipeline" && a.display_name?.toLowerCase() === own);
    });
  }, [agents, path]);
  return (
    <Select
      id={id}
      value={value}
      onValueChange={onChange}
      options={[
        { value: "", label: "None (use instructions only)" },
        ...others.map((a) => ({
          value: a.name,
          label: a.display_name ?? a.name,
          hint: a.origin === "pipeline" ? "pipeline" : undefined,
        })),
      ]}
    />
  );
}

function useDefaultModel() {
  const ofPipeline = usePipelineStore((s) => s.currentPipeline?.default_model);
  const ofProject = useProjectStore((s) => s.about?.brief.model);
  const inherited = ofPipeline || ofProject;
  return { value: "", label: inherited ? `Default (${modelName(inherited)})` : "Default" };
}

function Model({ id, value, onChange }: ControlProps) {
  return <Select id={id} value={value} onValueChange={onChange} options={[useDefaultModel(), ...MODEL_OPTIONS]} />;
}

const TYPED = "\0typed";

function AnyModel({ id, value, onChange }: ControlProps) {
  const providers = useProviderStore((s) => s.providers);
  const usual = useDefaultModel();
  const [typed, setTyped] = useState(false);
  if (typed) {
    return (
      <Input
        id={id}
        autoFocus
        value={value}
        onChange={(e) => onChange(e.target.value.trim())}
        onBlur={() => setTyped(false)}
        placeholder="claude-opus-5-6 or service/model"
        className="font-mono text-xs"
      />
    );
  }
  return (
    <Select
      id={id}
      value={value}
      onValueChange={(v) => (v === TYPED ? setTyped(true) : onChange(v))}
      options={[usual, ...modelChoices(providers, value), { value: TYPED, label: "Type its name…" }]}
    />
  );
}

function OtherPipeline({ id, value, onChange }: ControlProps) {
  const pipelines = usePipelineStore((s) => s.pipelines);
  const current = usePipelineStore((s) => s.currentPipelinePath);
  const called = calledPipeline(pipelines, value);
  return (
    <Select
      id={id}
      value={called ? called.id ?? called.name : value}
      onValueChange={onChange}
      options={[
        { value: "", label: "Select a pipeline..." },
        ...(value && !called ? [{ value, label: MISSING_PIPELINE }] : []),
        ...pipelines.filter((p) => p.path !== current).map((p) => ({ value: p.id ?? p.name, label: p.name })),
      ]}
    />
  );
}

/** Settings made of several controls, which can use the results of the steps before. */
function Conditions({ field: { label, help, input }, node, value, onChange, results }: Pick<SettingFieldProps, "field" | "node" | "value" | "onChange"> & { results: Result[] }) {
  return (
    <div className="flex flex-col gap-1.5" role="group" aria-label={label}>
      <div className="text-xs font-medium text-muted">{label}</div>
      {input.kind === "rules" && (
        <RulesField name={label} value={(value as Rules | undefined) ?? { rules: [] }} onChange={onChange} tests={input.tests} results={results} />
      )}
      {input.kind === "branches" && (
        <BranchesField value={branchesOf(value)} onChange={onChange} tests={input.tests} otherwise={input.otherwise.label} results={results} />
      )}
      {input.kind === "pairs" && <PairsField name={label} value={(value as Record<string, unknown> | undefined) ?? {}} onChange={onChange} gives={input.gives} />}
      {input.kind === "shape" && <ShapeField value={Array.isArray(value) ? (value as AnswerPart[]) : []} onChange={onChange} types={input.types} />}
      {input.kind === "arguments" && <Arguments node={node} value={(value as Record<string, unknown> | undefined) ?? {}} onChange={onChange} />}
      {help && <Hint>{help}</Hint>}
    </div>
  );
}

function Arguments({ node, value, onChange }: { node: PipelineNode; value: Record<string, unknown>; onChange: (value: unknown) => void }) {
  const pipelines = usePipelineStore((s) => s.pipelines);
  const results = useResults(node);
  const variables = calledPipeline(pipelines, node.pipeline_ref ?? "")?.variables ?? {};
  // Those it no longer has are shown too: they have to be emptied before it can run
  const names = [...new Set([...Object.keys(variables), ...Object.keys(value)])];
  if (names.length === 0) return <p className="text-xs text-subtle">{node.pipeline_ref ? "It has no variables." : "Choose the pipeline first."}</p>;
  const set = (name: string, text: string) => {
    const { [name]: _, ...others } = value;
    onChange(text === "" ? others : { ...others, [name]: text });
  };
  return (
    <div className="flex flex-col gap-1.5">
      {names.map((name) => (
        <div key={name} className="flex items-start gap-2">
          <span className="w-24 shrink-0 truncate pt-1.5 font-mono text-xs text-secondary" title={name}>{name}</span>
          <ValueField
            aria-label={`Value of ${name}`}
            value={String(value[name] ?? "")}
            onChange={(text) => set(name, text)}
            results={results}
            empty={!(name in variables) ? "No longer exists" : variables[name] ? `Usual value (${variables[name]})` : "Nothing"}
          />
        </div>
      ))}
    </div>
  );
}

interface StepsProps {
  field: NodeField;
  node: PipelineNode;
  chosen: string[];
  onChange: (value: unknown) => void;
}

function Steps({ field, node, chosen, onChange }: StepsProps) {
  const nodes = usePipelineStore((s) => s.currentPipeline?.nodes);
  const choices = (nodes ?? []).filter((n) => n.id !== node.id && (!nodeType(n.type).has_children || chosen.includes(n.id)));
  return (
    <div className="flex flex-col gap-1.5" role="group" aria-label={field.label}>
      <div className="text-xs font-medium text-muted">{field.label}</div>
      <div className="max-h-44 overflow-y-auto rounded-md border border-border bg-field p-1">
        {choices.map((n) => (
          <label key={n.id} className="flex cursor-pointer items-center gap-2 rounded-sm px-1.5 py-1 hover:bg-hover">
            <Checkbox
              checked={chosen.includes(n.id)}
              onCheckedChange={(on) => onChange(on === true ? [...chosen, n.id] : chosen.filter((c) => c !== n.id))}
            />
            <span className="min-w-0 flex-1 truncate text-xs text-secondary">{n.name}</span>
            <span className="text-2xs text-subtle">{nodeType(n.type).label}</span>
          </label>
        ))}
        {choices.length === 0 && <p className="px-1.5 py-1 text-xs text-subtle">No other nodes in pipeline</p>}
      </div>
      {field.help && <Hint>{field.help}</Hint>}
    </div>
  );
}
