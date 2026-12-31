import { Plus, Trash2 } from "lucide-react";
import type { Branch, Rule, Rules, Test } from "../../lib/nodeTypes";
import type { Result } from "../../lib/results";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import ValueField from "./ValueField";

interface RulesFieldProps {
  /** Said before the name of each control, to tell apart those of several branches. */
  name: string;
  value: Rules;
  onChange: (value: Rules) => void;
  tests: Test[];
  results: Result[];
}

const removed = "shrink-0 hover:enabled:text-danger";

/** A condition: what to look at, how, and what to compare it with. */
export function RulesField({ name, value, onChange, tests, results }: RulesFieldProps) {
  const empty: Rule = { value: "", test: tests[0].id };
  const rules = value.rules?.length ? value.rules : [empty];
  const change = (i: number, updates: Partial<Rule>) => onChange({ ...value, rules: rules.map((r, j) => (i === j ? { ...r, ...updates } : r)) });
  return (
    <div className="flex flex-col gap-2">
      {rules.length > 1 && (
        <Select
          size="sm"
          aria-label={`${name}: how to combine`}
          value={value.any ? "any" : ""}
          onValueChange={(v) => onChange({ ...value, any: v === "any" })}
          options={[{ value: "", label: "All of these are true" }, { value: "any", label: "At least one of these is true" }]}
        />
      )}
      {rules.map((rule, i) => {
        const test = tests.find((t) => t.id === rule.test);
        const label = `${name}, condition ${i + 1}`;
        return (
          <div key={i} className="flex flex-col gap-1">
            <div className="flex items-start gap-1">
              <ValueField
                aria-label={`${label}: value`}
                value={String(rule.value ?? "")}
                onChange={(v) => change(i, { value: v })}
                results={results}
                empty="Choose what to look at…"
              />
              {rules.length > 1 && (
                <Button variant="ghost" size="icon-sm" className={removed} aria-label={`Remove ${label}`} onClick={() => onChange({ ...value, rules: rules.filter((_, j) => i !== j) })}>
                  <Trash2 className="!size-3.5" />
                </Button>
              )}
            </div>
            <div className="flex gap-1">
              <Select
                size="sm"
                aria-label={`${label}: test`}
                className={test?.with === false ? undefined : "w-36 shrink-0"}
                value={rule.test}
                onValueChange={(v) => change(i, { test: v })}
                options={tests.map((t) => ({ value: t.id, label: t.label }))}
              />
              {test?.with !== false && (
                <Input
                  aria-label={`${label}: compared with`}
                  value={String(rule.with ?? "")}
                  onChange={(e) => change(i, { with: e.target.value })}
                  className="h-7 px-2 text-xs"
                />
              )}
            </div>
          </div>
        );
      })}
      <Button type="button" variant="ghost" size="xs" className="self-start" onClick={() => onChange({ ...value, rules: [...rules, empty] })}>
        <Plus />
        Add a condition
      </Button>
    </div>
  );
}

interface BranchesFieldProps {
  value: Branch[];
  onChange: (value: Branch[]) => void;
  tests: Test[];
  otherwise: string;
  results: Result[];
}

/** The ways out of a step, in the order in which they are tried. */
export function BranchesField({ value, onChange, tests, otherwise, results }: BranchesFieldProps) {
  const add = () => {
    const names = new Set(value.map((b) => b.name));
    let n = value.length + 1;
    while (names.has(`Branch ${n}`)) n++;
    // Never an id used before: a link could still refer to it
    onChange([...value, { id: `b${Date.now().toString(36)}`, name: `Branch ${n}`, rules: [{ value: value[0]?.rules?.[0]?.value ?? "", test: tests[0].id }] }]);
  };
  return (
    <div className="flex flex-col gap-2">
      {value.map((branch, i) => (
        <div key={branch.id} role="group" aria-label={`Branch ${branch.name}`} className="flex flex-col gap-2 rounded-md border border-border bg-elevated p-2">
          <div className="flex items-center gap-1">
            <Input
              aria-label={`Name of branch ${i + 1}`}
              value={branch.name}
              onChange={(e) => onChange(value.map((b) => (b === branch ? { ...b, name: e.target.value } : b)))}
              className="h-7 px-2 text-xs font-medium"
            />
            {value.length > 1 && (
              <Button variant="ghost" size="icon-sm" className={removed} aria-label={`Remove branch ${branch.name}`} onClick={() => onChange(value.filter((b) => b !== branch))}>
                <Trash2 className="!size-3.5" />
              </Button>
            )}
          </div>
          <RulesField
            name={branch.name}
            value={branch}
            onChange={(rules) => onChange(value.map((b) => (b === branch ? { ...b, ...rules } : b)))}
            tests={tests}
            results={results}
          />
        </div>
      ))}
      <div className="rounded-md border border-dashed border-border px-2 py-1.5 text-xs text-muted">
        <span className="font-medium text-secondary">{otherwise}</span>: when none of them is true
      </div>
      <Button type="button" size="sm" className="self-start" onClick={add}>
        <Plus />
        Add a branch
      </Button>
    </div>
  );
}
