import { useEffect, useState, type ReactNode } from "react";
import { Braces, Plus, Trash2 } from "lucide-react";
import type { AnswerPart } from "../../lib/nodeTypes";
import type { Result } from "../../lib/results";
import { listSecrets } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { useUIStore } from "../../stores/uiStore";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "../ui/menu";
import { Select } from "../ui/select";

const small = "h-7 px-2 text-xs";

function RemoveButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <Button type="button" variant="ghost" size="icon-sm" className="shrink-0 hover:enabled:text-danger" aria-label={label} onClick={onClick}>
      <Trash2 className="!size-3.5" />
    </Button>
  );
}

function AddButton({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <Button type="button" variant="ghost" size="xs" className="self-start" onClick={onClick}>
      <Plus />
      {children}
    </Button>
  );
}

type Pair = [name: string, value: string];

const toObject = (pairs: Pair[]) => Object.fromEntries(pairs.filter(([name]) => name.trim()).map(([name, value]) => [name.trim(), value]));

interface PairsFieldProps {
  name: string;
  value: Record<string, unknown>;
  onChange: (value: Record<string, string>) => void;
  /** The names are those of results. */
  gives: boolean;
}

/** Texts that have a name. A line without a name yet stays on screen, not in the file. */
export function PairsField({ name, value, onChange, gives }: PairsFieldProps) {
  const [pairs, setPairs] = useState<Pair[]>(() => Object.entries(value).map(([k, v]) => [k, String(v)]));
  const kept = JSON.stringify(value);
  useEffect(() => {
    // Changed from elsewhere: undo, for instance
    setPairs((now) => (JSON.stringify(toObject(now)) === kept ? now : Object.entries(JSON.parse(kept) as Record<string, unknown>).map(([k, v]) => [k, String(v)])));
  }, [kept]);
  const change = (next: Pair[]) => {
    setPairs(next);
    onChange(toObject(next));
  };
  return (
    <div className="flex flex-col gap-1.5">
      {pairs.map(([key, text], i) => {
        const set = (pair: Pair) => change(pairs.map((p, j) => (i === j ? pair : p)));
        return (
          <div key={i} className="flex items-center gap-1.5">
            <Input aria-label={`${name}: name ${i + 1}`} value={key} onChange={(e) => set([e.target.value, text])} placeholder={gives ? "id" : "X-Name"} className={`${small} w-28 shrink-0 font-mono`} />
            <Input aria-label={`${name}: value of ${key || i + 1}`} value={text} onChange={(e) => set([key, e.target.value])} placeholder={gives ? "items.0.id" : "value"} className={`${small} font-mono`} />
            <RemoveButton label={`Remove ${key || `line ${i + 1}`}`} onClick={() => change(pairs.filter((_, j) => i !== j))} />
          </div>
        );
      })}
      <AddButton onClick={() => setPairs([...pairs, ["", ""]])}>{gives ? "Add a result" : "Add a line"}</AddButton>
    </div>
  );
}

interface ShapeFieldProps {
  value: AnswerPart[];
  onChange: (value: AnswerPart[]) => void;
  types: { value: string; label: string }[];
}

/** The parts of an answer. */
export function ShapeField({ value, onChange, types }: ShapeFieldProps) {
  return (
    <div className="flex flex-col gap-2">
      {value.map((part, i) => {
        const set = (updates: Partial<AnswerPart>) => onChange(value.map((p, j) => (i === j ? { ...p, ...updates } : p)));
        return (
          <div key={i} role="group" aria-label={`Part ${part.name || i + 1}`} className="flex flex-col gap-1 rounded-md border border-border bg-elevated p-2">
            <div className="flex items-center gap-1.5">
              <Input aria-label={`Name of part ${i + 1}`} value={part.name} onChange={(e) => set({ name: e.target.value })} placeholder="category" className={`${small} font-mono`} />
              <Select size="sm" aria-label={`Type of part ${i + 1}`} className="w-32 shrink-0" value={part.type ?? ""} onValueChange={(type) => set({ type: type || undefined })} options={types} />
              <RemoveButton label={`Remove part ${part.name || i + 1}`} onClick={() => onChange(value.filter((_, j) => i !== j))} />
            </div>
            <Input aria-label={`What part ${i + 1} holds`} value={part.about ?? ""} onChange={(e) => set({ about: e.target.value || undefined })} placeholder="What it holds, e.g., bug, idea or question" className={small} />
          </div>
        );
      })}
      <AddButton onClick={() => onChange([...value, { name: "" }])}>Add a part</AddButton>
    </div>
  );
}

const ADD = "\0add";

/** One of the secrets of the project, by its name: its value never comes to the window. */
export function SecretField({ id, value, onChange, required }: { id: string; value: string; onChange: (value: string) => void; required: boolean }) {
  const project = useProjectStore((s) => s.currentProject?.path);
  const [names, setNames] = useState<string[]>();
  useEffect(() => {
    if (!project) return;
    let shown = true;
    listSecrets(project).then((list) => shown && setNames(list), () => {});
    return () => { shown = false; };
  }, [project]);
  const lost = value && names && !names.includes(value);
  return (
    <Select
      id={id}
      value={value}
      onValueChange={(v) => (v === ADD ? useUIStore.getState().openPanel("pipelineSettings") : onChange(v))}
      options={[
        { value: "", label: required ? "Choose a secret…" : "None" },
        ...(names ?? []).map((name) => ({ value: name, label: name })),
        ...(lost ? [{ value, label: `${value} (not saved on this computer)` }] : []),
        { value: ADD, label: "Add a secret…" },
      ]}
    />
  );
}

/** Puts the result of a step where the cursor is. */
export function InsertResult({ target, value, onChange, results }: { target: string; value: string; onChange: (value: string) => void; results: Result[] }) {
  if (results.length === 0) return null;
  const insert = (ref: string) => {
    const field = document.getElementById(target) as HTMLInputElement | HTMLTextAreaElement | null;
    const start = field?.selectionStart ?? value.length;
    onChange(value.slice(0, start) + ref + value.slice(field?.selectionEnd ?? start));
  };
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button type="button" variant="ghost" size="xs"><Braces />Insert a result</Button>
      </MenuTrigger>
      <MenuContent align="end">
        {results.map((r) => <MenuItem key={r.ref} onSelect={() => insert(r.ref)}>{r.label}</MenuItem>)}
      </MenuContent>
    </Menu>
  );
}
