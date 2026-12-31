import { useState, useEffect, useMemo, useRef, memo } from "react";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useDraft } from "../../hooks/useDraft";
import { sameContent } from "../../lib/pipelineDiff";
import { useProjectStore } from "../../stores/projectStore";
import { listSecrets, setSecret, deleteSecret } from "../../lib/tauri";
import { addToast } from "../../lib/errorReporter";
import { KeyRound, Plus, SlidersHorizontal, Trash2 } from "lucide-react";
import { MODEL_OPTIONS } from "../../data/models";
import ValueField, { useResults } from "./ValueField";
import { Button } from "../ui/button";
import { CheckField } from "../ui/checkbox";
import { Field } from "../ui/field";
import { Input, NumberInput, Textarea } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetSection } from "../ui/sheet";

export default memo(function PipelineSettings() {
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const updatePipelineMeta = usePipelineStore((s) => s.updatePipelineMeta);
  const currentProject = useProjectStore((s) => s.currentProject);

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [defaultModel, setDefaultModel] = useState("");
  const [maxCostUsd, setMaxCostUsd] = useState("");
  const [sharedSession, setSharedSession] = useState(false);
  const [variables, setVariables] = useState<[string, string][]>([]);
  const [returns, setReturns] = useState<[string, string][]>([]);
  const results = useResults();
  const [newKey, setNewKey] = useState("");
  const [newValue, setNewValue] = useState("");

  // Secrets state
  const [secrets, setSecrets] = useState<string[]>([]);
  const [newSecretKey, setNewSecretKey] = useState("");
  const [newSecretValue, setNewSecretValue] = useState("");

  // Same reference as long as none of the values shown here changes.
  const saved = useMemo(
    () => currentPipeline ?? undefined,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [
      currentPipeline?.name,
      currentPipeline?.description,
      currentPipeline?.default_model,
      currentPipeline?.max_cost_usd,
      currentPipeline?.shared_session,
      currentPipeline?.variables,
      currentPipeline?.returns,
    ],
  );
  const [loaded, setLoaded] = useState<typeof saved>();

  const parsedCost = parseFloat(maxCostUsd);
  const values = {
    // While it is being replaced, the pipeline keeps its last name
    name: name.trim() || (saved?.name ?? ""),
    description,
    variables: Object.fromEntries(variables.flatMap(([k, v]) => (k.trim() ? [[k.trim(), v]] : []))),
    returns: Object.fromEntries(returns.flatMap(([k, v]) => (k.trim() && v ? [[k.trim(), v]] : []))),
    default_model: defaultModel || undefined,
    max_cost_usd: !isNaN(parsedCost) && parsedCost > 0 ? parsedCost : undefined,
    shared_session: sharedSession,
  };

  const document = usePipelineStore((s) => s.opened);
  const filledFor = useRef<number>(undefined);
  useEffect(() => {
    setLoaded(saved);
    // What was typed here has just been applied: leave the fields as they are
    if (saved && filledFor.current === document && sameContent({ ...saved, ...values }, saved)) return;
    filledFor.current = document;
    if (saved) {
      setName(saved.name);
      setDescription(saved.description);
      setDefaultModel(saved.default_model || "");
      setMaxCostUsd(saved.max_cost_usd != null ? String(saved.max_cost_usd) : "");
      setSharedSession(saved.shared_session ?? false);
      setVariables(Object.entries(saved.variables || {}));
      setReturns(Object.entries(saved.returns || {}));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [saved]);

  useEffect(() => {
    if (!currentProject) return;
    let cancelled = false;
    listSecrets(currentProject.path)
      .then((s) => { if (!cancelled) setSecrets(s); })
      .catch(() => {});
    return () => { cancelled = true; };
  }, [currentProject]);

  /** The list shown is what is really saved, whatever happened. */
  const changeSecrets = async (change: () => Promise<void>): Promise<boolean> => {
    if (!currentProject) return false;
    const done = await change().then(() => true, (e) => { addToast(String(e)); return false; });
    await listSecrets(currentProject.path).then(setSecrets, () => {});
    return done;
  };

  useDraft(loaded === saved ? saved : undefined, values, (changes) => updatePipelineMeta(changes, `settings ${Object.keys(changes)}`));

  if (!currentPipeline) {
    return (
      <EmptyState icon={<SlidersHorizontal />} title="Open a pipeline to configure it" />
    );
  }

  const handleAddVariable = () => {
    if (!newKey.trim()) return;
    setVariables((v) => [...v, [newKey.trim(), newValue]]);
    setNewKey("");
    setNewValue("");
  };

  const handleRemoveVariable = (index: number) => {
    setVariables((v) => v.filter((_, i) => i !== index));
  };

  const handleUpdateVariable = (
    index: number,
    field: "key" | "value",
    val: string,
  ) => {
    setVariables((v) =>
      v.map((pair, i) =>
        i === index
          ? field === "key"
            ? [val, pair[1]]
            : [pair[0], val]
          : pair,
      ),
    );
  };

  return (
    <div className="flex h-full flex-col">
      <SheetBody>
        <SheetSection>
          <Field id="pipeline-name" label="Name">
            {(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}
          </Field>
          <Field label="Description">
            {(id) => (
              <Textarea
                id={id}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                rows={3}
                placeholder="Describe what this pipeline does..."
              />
            )}
          </Field>
        </SheetSection>

        <SheetSection title="Claude">
          <Field label="Default Model" hint="Applied to all AI nodes unless overridden per-node.">
            {(id) => (
              <Select id={id} value={defaultModel} onValueChange={setDefaultModel} options={[{ value: "", label: "(none)" }, ...MODEL_OPTIONS]} />
            )}
          </Field>
          <Field label="Max Cost Budget (USD)" hint="Pipeline stops if total cost exceeds this limit. Leave empty for no limit.">
            {(id) => (
              <NumberInput id={id} min={0} step={0.01} value={maxCostUsd} onChange={(e) => setMaxCostUsd(e.target.value)} placeholder="No limit" />
            )}
          </Field>
          <CheckField
            label="Share the Claude conversation"
            hint="Each AI step continues the conversation of the AI step before it, if both use the same agent. Otherwise it starts fresh and only receives the previous results."
            checked={sharedSession}
            onCheckedChange={setSharedSession}
          />
        </SheetSection>

        <SheetSection
          title="Variables"
          description={<>Use {"${var_name}"} or {"$var_name"} in node instructions to reference variables.</>}
          className="gap-2"
        >
          {variables.map(([key, value], i) => (
            <div key={i} className="flex gap-2">
              <Input
                aria-label="Variable name"
                value={key}
                onChange={(e) => handleUpdateVariable(i, "key", e.target.value)}
                className="w-32 shrink-0 font-mono text-xs"
                placeholder="key"
              />
              <Input
                aria-label={`Value of ${key}`}
                value={value}
                onChange={(e) => handleUpdateVariable(i, "value", e.target.value)}
                className="text-xs"
                placeholder="default value"
              />
              <Button variant="ghost" size="icon" onClick={() => handleRemoveVariable(i)} aria-label={`Remove the variable ${key}`} className="hover:enabled:text-danger">
                <Trash2 className="!size-3.5" />
              </Button>
            </div>
          ))}

          {/* Add new variable */}
          <div className="flex gap-2">
            <Input
              aria-label="New variable name"
              value={newKey}
              onChange={(e) => setNewKey(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleAddVariable();
              }}
              className="w-32 shrink-0 font-mono text-xs"
              placeholder="new key"
            />
            <Input
              aria-label="New variable value"
              value={newValue}
              onChange={(e) => setNewValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleAddVariable();
              }}
              className="text-xs"
              placeholder="default value"
            />
            <Button size="icon" onClick={handleAddVariable} title="Add">
              <Plus />
            </Button>
          </div>
        </SheetSection>

        <SheetSection
          title="Results"
          description="What this pipeline gives to another one that calls it."
          className="gap-2"
        >
          {returns.map(([name, value], i) => {
            const change = (pair: [string, string]) => setReturns((all) => all.map((p, j) => (i === j ? pair : p)));
            return (
              <div key={i} className="flex items-start gap-2">
                <Input
                  aria-label={`Name of result ${i + 1}`}
                  value={name}
                  onChange={(e) => change([e.target.value, value])}
                  className="h-7 w-28 shrink-0 px-2 font-mono text-xs"
                  placeholder="name"
                />
                <ValueField aria-label={`Result ${name || i + 1}`} value={value} onChange={(v) => change([name, v])} results={results} empty="Choose a step…" />
                <Button variant="ghost" size="icon-sm" onClick={() => setReturns((all) => all.filter((_, j) => i !== j))} aria-label={`Remove the result ${name}`} className="shrink-0 hover:enabled:text-danger">
                  <Trash2 className="!size-3.5" />
                </Button>
              </div>
            );
          })}
          <Button size="sm" className="self-start" onClick={() => setReturns((all) => [...all, [all.length ? "" : "result", ""]])}>
            <Plus />
            Add a result
          </Button>
        </SheetSection>

        {currentProject && (
          <SheetSection
            title="Secrets"
            description={
              <>
                Kept in the keychain of your system, never in the project. Write {"$secret.KEY_NAME"} in a step: the value
                is given to its command only, and hidden in the logs.
              </>
            }
            className="gap-2"
          >
            {secrets.length > 0 && (
              <ul className="divide-y divide-border-subtle rounded-md border border-border bg-field">
                {secrets.map((key) => (
                  <li key={key} className="flex items-center gap-2 py-0.5 pr-0.5 pl-2.5">
                    <KeyRound className="size-3.5 shrink-0 text-subtle" />
                    <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground">{key}</span>
                    <span className="text-xs text-subtle">saved</span>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`Delete the secret ${key}`}
                      onClick={() => changeSecrets(() => deleteSecret(currentProject.path, key))}
                      className="hover:enabled:text-danger"
                    >
                      <Trash2 className="!size-3.5" />
                    </Button>
                  </li>
                ))}
              </ul>
            )}

            {/* Add new secret */}
            <div className="flex gap-2">
              <Input
                aria-label="New secret name"
                value={newSecretKey}
                onChange={(e) => setNewSecretKey(e.target.value)}
                placeholder="SECRET_KEY"
                className="w-32 shrink-0 font-mono text-xs"
              />
              <Input
                aria-label="New secret value"
                type="password"
                value={newSecretValue}
                onChange={(e) => setNewSecretValue(e.target.value)}
                placeholder="secret value"
                className="text-xs"
              />
              <Button
                size="icon"
                title="Add"
                onClick={async () => {
                  const key = newSecretKey.trim();
                  if (!key || !newSecretValue) return;
                  if (!(await changeSecrets(() => setSecret(currentProject.path, key, newSecretValue)))) return;
                  setNewSecretKey("");
                  setNewSecretValue("");
                }}
              >
                <Plus />
              </Button>
            </div>
          </SheetSection>
        )}
      </SheetBody>
    </div>
  );
});
