import { useEffect, useState } from "react";
import { addToast } from "../../lib/errorReporter";
import { setProjectBudget } from "../../lib/tauri";
import { useBudgetStore } from "../../stores/budgetStore";
import { useProjectStore } from "../../stores/projectStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { Field } from "../ui/field";
import { Input } from "../ui/input";
import { SheetSection } from "../ui/sheet";

/** An amount in dollars, saved when the user leaves the field. Empty: no limit. */
function Amount({ id, value, onSave }: { id: string; value: number | null; onSave: (value: number | null) => Promise<unknown> }) {
  const [typed, setTyped] = useState(value?.toString() ?? "");
  useEffect(() => setTyped(value?.toString() ?? ""), [value]);
  const save = () => {
    const text = typed.trim().replace("$", "").replace(",", ".");
    const amount = text ? Number(text) : null;
    if (amount === value) return;
    if (amount !== null && !(Number.isFinite(amount) && amount > 0)) {
      addToast("A budget is an amount above zero. Leave it empty for no limit.", "warning");
      setTyped(value?.toString() ?? "");
      return;
    }
    onSave(amount)
      .then(() => useBudgetStore.getState().load())
      .catch((e) => addToast(String(e)));
  };
  return (
    <div className="relative w-40">
      <span aria-hidden className="absolute inset-y-0 left-2.5 flex items-center text-sm text-subtle">$</span>
      <Input
        id={id}
        inputMode="decimal"
        placeholder="No limit"
        className="pl-6"
        value={typed}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => e.key === "Enter" && save()}
      />
    </div>
  );
}

const WARNS = "You are warned when 80% is spent, then when nothing is left. It stops nothing: to stop a run, set the budget of its pipeline.";

/** For all projects together. */
export default function BudgetSettings() {
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  return (
    <SheetSection title="Budget per Month" description={WARNS}>
      <Field label="All projects together" hint="Each project can have its own, in its page.">
        {(id) => <Amount id={id} value={settings.month_budget_usd} onSave={(month_budget_usd) => updateSettings({ ...settings, month_budget_usd })} />}
      </Field>
    </SheetSection>
  );
}

/** For the open project. */
export function ProjectBudget() {
  const project = useProjectStore((s) => s.currentProject);
  const limit = useBudgetStore((s) => s.budgets).find((b) => b.project_path === project?.path)?.limit_usd ?? null;
  const load = useBudgetStore((s) => s.load);
  useEffect(() => void load(), [load]);
  if (!project) return null;
  return (
    <SheetSection title="Budget per Month" description={WARNS}>
      <Field label="This project">
        {(id) => <Amount id={id} value={limit} onSave={(amount) => setProjectBudget(project.path, amount)} />}
      </Field>
    </SheetSection>
  );
}
