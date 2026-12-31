import { useEffect, useState } from "react";
import { getPolicy, setPolicy } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { addToast } from "../../lib/errorReporter";
import type { Policy, RuleAction } from "../../types/policy";

const ACTIONS: [RuleAction, string][] = [["allow", "Allowed"], ["ask", "Ask me"], ["block", "Blocked"]];
const FIELD = "rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-xs text-zinc-200 focus:border-violet-500 focus:outline-none";

function ActionSelect({ label, value, onChange, choices = ACTIONS }: {
  label: string;
  value: RuleAction;
  onChange: (action: RuleAction) => void;
  choices?: [RuleAction, string][];
}) {
  return (
    <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value as RuleAction)} className={FIELD}>
      {choices.map(([action, name]) => <option key={action} value={action}>{name}</option>)}
    </select>
  );
}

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
    <div>
      <h3 className="mb-1.5 text-sm font-medium text-zinc-300">Rules for {project.name}</h3>
      <div className="mb-3 flex items-center justify-between gap-2 text-xs text-zinc-400">
        <span>{project.trusted ? "This project is trusted: it can run commands." : "Read only: nothing can run."}</span>
        <button
          onClick={() => setTrusted(!project.trusted).catch((e) => addToast(String(e)))}
          className="shrink-0 rounded bg-zinc-700 px-2 py-1 text-zinc-300 hover:bg-zinc-600"
        >
          {project.trusted ? "Stop trusting" : "Trust"}
        </button>
      </div>

      <p className="mb-2 text-xs text-zinc-500">
        Commands of Shell and Git steps. <code>*</code> stands for anything. The strictest rule wins, except that
        “Allowed” overrides “Ask me”. Claude cannot ask during a run: it is refused what is “Ask me” or “Blocked”.
      </p>
      <ul className="flex flex-col gap-1.5">
        {policy.rules.map((rule, i) => (
          <li key={rule.pattern} className="flex items-center gap-1.5">
            <code className="min-w-0 flex-1 truncate text-xs text-zinc-200">{rule.pattern}</code>
            <ActionSelect
              label={`Rule for ${rule.pattern}`}
              value={rule.action}
              onChange={(action) => save({ ...policy, rules: policy.rules.map((r, j) => (i === j ? { ...r, action } : r)) })}
            />
            <button
              aria-label={`Remove the rule for ${rule.pattern}`}
              onClick={() => save({ ...policy, rules: policy.rules.filter((_, j) => i !== j) })}
              className="rounded px-1 text-xs text-zinc-500 hover:text-red-400"
            >
              x
            </button>
          </li>
        ))}
      </ul>
      <form className="mt-2 flex gap-1.5" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <input
          aria-label="New rule"
          value={pattern}
          onChange={(e) => setPattern(e.target.value)}
          placeholder="docker push"
          className={`${FIELD} min-w-0 flex-1 font-mono`}
        />
        <button type="submit" className="rounded bg-zinc-700 px-2 py-1 text-xs text-zinc-300 hover:bg-zinc-600">Add</button>
      </form>

      <label className="mt-3 flex items-center justify-between gap-2 text-xs text-zinc-400">
        Every other command
        <ActionSelect
          label="Every other command"
          value={policy.otherwise}
          choices={ACTIONS.slice(0, 2)}
          onChange={(otherwise) => save({ ...policy, otherwise })}
        />
      </label>
      <label className="mt-2 flex items-center justify-between gap-2 text-xs text-zinc-400">
        Claude in AI steps
        <select
          value={policy.claude_mode ?? ""}
          onChange={(e) => save({ ...policy, claude_mode: (e.target.value || null) as Policy["claude_mode"] })}
          className={FIELD}
        >
          <option value="">My Claude settings</option>
          <option value="acceptEdits">Can edit files</option>
          <option value="plan">Reads only</option>
        </select>
      </label>
    </div>
  );
}
