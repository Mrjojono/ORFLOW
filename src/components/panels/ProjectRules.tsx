import { useEffect, useState } from "react";
import { getPolicy, setPolicy } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { addToast } from "../../lib/errorReporter";
import type { Policy, RuleAction } from "../../types/policy";
import { Lock, ShieldCheck, Trash2 } from "lucide-react";
import { Button } from "../ui/button";
import { Field, Hint } from "../ui/field";
import { Input } from "../ui/input";
import { Select } from "../ui/select";
import { SheetSection } from "../ui/sheet";

const ACTIONS: { value: RuleAction; label: string }[] = [
  { value: "allow", label: "Allowed" },
  { value: "ask", label: "Ask me" },
  { value: "block", label: "Blocked" },
];

/** What the open project may do by itself. Each change is saved at once. */
export default function ProjectRules() {
  const project = useProjectStore((s) => s.currentProject);
  const setTrusted = useProjectStore((s) => s.setTrusted);
  const [policy, setShown] = useState<Policy | null>(null);
  const [pattern, setPattern] = useState("");
  const path = project?.path;

  useEffect(() => {
    if (!path) return;
    let current = true;
    getPolicy(path)
      .then((p) => { if (current) setShown(p); })
      .catch((e) => addToast(`Rules cannot be read: ${e}`));
    return () => { current = false; };
  }, [path]);

  if (!project || !policy) return null;

  const save = async (next: Policy) => {
    try {
      await setPolicy(project.path, next);
      setShown(next);
      return true;
    } catch (e) {
      addToast(String(e));
      return false;
    }
  };
  const add = async () => {
    const added = pattern.trim();
    if (!added) return;
    const rules = [...policy.rules.filter((r) => r.pattern !== added), { pattern: added, action: "ask" as const }];
    if (await save({ ...policy, rules })) setPattern("");
  };

  return (
    <SheetSection title={`Rules for ${project.name}`}>
      <div className="flex items-center gap-3 rounded-lg border border-border bg-elevated py-2 pr-2 pl-3">
        {project.trusted
          ? <ShieldCheck className="size-4 shrink-0 text-success" />
          : <Lock className="size-4 shrink-0 text-warning" />}
        <span className="min-w-0 flex-1 text-xs text-secondary">
          {project.trusted ? "This project is trusted: it can run commands." : "Read only: nothing can run."}
        </span>
        <Button
          size="sm"
          variant={project.trusted ? "outline" : "secondary"}
          onClick={() => setTrusted(!project.trusted).catch((e) => addToast(String(e)))}
        >
          {project.trusted ? "Stop trusting" : "Trust"}
        </Button>
      </div>

      <div className="flex flex-col gap-2">
        <Hint>
          Commands of Shell and Git steps. <code>*</code> stands for anything. The strictest rule wins, except that
          “Allowed” overrides “Ask me”. Claude cannot ask during a run: it is refused what is “Ask me” or “Blocked”.
        </Hint>
        {policy.rules.length > 0 && (
          <ul className="divide-y divide-border-subtle rounded-md border border-border bg-field">
            {policy.rules.map((rule, i) => (
              <li key={rule.pattern} className="flex items-center gap-1 py-0.5 pr-0.5 pl-2.5">
                <code className="min-w-0 flex-1 truncate text-xs text-foreground" title={rule.pattern}>{rule.pattern}</code>
                <Select
                  size="sm"
                  aria-label={`Rule for ${rule.pattern}`}
                  value={rule.action}
                  options={ACTIONS}
                  onValueChange={(action) => save({
                    ...policy,
                    rules: policy.rules.map((r, j) => (i === j ? { ...r, action: action as RuleAction } : r)),
                  })}
                  className="w-24 border-transparent bg-transparent"
                />
                <Button
                  variant="ghost"
                  size="icon-sm"
                  aria-label={`Remove the rule for ${rule.pattern}`}
                  onClick={() => save({ ...policy, rules: policy.rules.filter((_, j) => i !== j) })}
                  className="hover:enabled:text-danger"
                >
                  <Trash2 className="!size-3.5" />
                </Button>
              </li>
            ))}
          </ul>
        )}
        <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); void add(); }}>
          <Input
            aria-label="New rule"
            value={pattern}
            onChange={(e) => setPattern(e.target.value)}
            placeholder="docker push"
            className="font-mono text-xs"
          />
          <Button type="submit">Add</Button>
        </form>
      </div>

      <Field
        label="Every other command"
        hint={policy.otherwise === "allow" ? undefined : "Claude, which cannot ask, then runs no command at all, even one that is “Allowed” above."}
      >
        {(id) => (
          <Select
            id={id}
            aria-label="Every other command"
            value={policy.otherwise}
            options={ACTIONS.slice(0, 2)}
            onValueChange={(otherwise) => save({ ...policy, otherwise: otherwise as RuleAction })}
          />
        )}
      </Field>
      <Field label="Claude in AI steps">
        {(id) => (
          <Select
            id={id}
            value={policy.claude_mode ?? ""}
            onValueChange={(mode) => save({ ...policy, claude_mode: (mode || null) as Policy["claude_mode"] })}
            options={[
              { value: "", label: "My Claude settings" },
              { value: "acceptEdits", label: "Can edit files" },
              { value: "plan", label: "Reads only" },
            ]}
          />
        )}
      </Field>
    </SheetSection>
  );
}
