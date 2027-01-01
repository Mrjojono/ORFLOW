import { useState, useEffect, useMemo, memo } from "react";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useSettingsStore } from "../../stores/settingsStore";
import type { PipelineNode } from "../../types/pipeline";
import { getSetting, isKnownType, isShown, nodeType, withSettings, type NodeField } from "../../lib/nodeTypes";
import { Check, MousePointerClick, Plus } from "lucide-react";
import { Button } from "../ui/button";
import { CheckField } from "../ui/checkbox";
import { ConfirmDelete } from "../ui/confirm-delete";
import { ErrorBox, Field } from "../ui/field";
import { Input, NumberInput } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";
import { NodeIconTile } from "../canvas/nodes/NodeIcons";
import { HelpIcon } from "../HintOverlay";
import { useDraft } from "../../hooks/useDraft";
import { sameContent } from "../../lib/pipelineDiff";
import RunPartMenu from "./RunPartMenu";
import SettingField from "./SettingField";
import TestData from "./TestData";
import TriggerSwitch from "./TriggerSwitch";

const TIMEOUT_OPTIONS = [
  { label: "None", value: 0 },
  { label: "1 min", value: 60 },
  { label: "5 min", value: 300 },
  { label: "15 min", value: 900 },
  { label: "30 min", value: 1800 },
];

const names = (text: string) => text.split(",").map((s) => s.trim()).filter(Boolean);

/** Lists are typed as text, with commas. */
const shown = (field: NodeField, value: unknown) =>
  field.input.kind === "list" ? ((value as string[] | undefined) ?? []).join(", ") : value;
const saved = (field: NodeField, value: unknown) =>
  field.input.kind === "list" ? names(String(value ?? "")) : value;

export default memo(function NodeConfig() {
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const selectedNodeId = usePipelineStore((s) => s.selectedNodeId);
  const selectedCount = usePipelineStore((s) => s.selectedNodeIds.length);
  const updateNode = usePipelineStore((s) => s.updateNode);
  const removeNode = usePipelineStore((s) => s.removeNode);
  const isSimple = useSettingsStore((s) => s.local.mode) === "simple";

  const node = useMemo(
    () => currentPipeline?.nodes.find((n) => n.id === selectedNodeId),
    [currentPipeline?.nodes, selectedNodeId],
  );
  const kind = nodeType(node?.type ?? "");

  const [name, setName] = useState("");
  /** What the type of the step asks for, by key. */
  const [settings, setSettings] = useState<Record<string, unknown>>({});
  const [inputs, setInputs] = useState("");
  const [outputs, setOutputs] = useState("");
  const [retryMax, setRetryMax] = useState(0);
  const [retryDelay, setRetryDelay] = useState(0);
  const [timeout, setTimeout_] = useState(0);
  const [confirmDelete, setConfirmDelete] = useState(false);
  /** The node the fields above were filled from. */
  const [loadedNode, setLoadedNode] = useState<PipelineNode>();

  const getUpdates = (node: PipelineNode): Partial<PipelineNode> => ({
    ...withSettings(node, Object.fromEntries(kind.fields.map((f) => [f.key, saved(f, settings[f.key])]))),
    name,
    inputs: names(inputs),
    outputs: names(outputs),
    retry: retryMax > 0 ? { max: retryMax, delay: retryDelay } : undefined,
    timeout: timeout > 0 ? timeout : undefined,
  });

  useEffect(() => {
    setLoadedNode(node);
    if (!node) return;
    // What was typed here has just been applied: leave the fields as they are, a comma may be half way
    if (loadedNode?.id === node.id && sameContent({ ...node, ...getUpdates(node) }, node)) return;
    setName(node.name);
    setSettings(Object.fromEntries(nodeType(node.type).fields.map((f) => [f.key, shown(f, getSetting(node, f.key))])));
    setInputs(node.inputs.join(", "));
    setOutputs(node.outputs.join(", "));
    setRetryMax(node.retry?.max ?? 0);
    setRetryDelay(node.retry?.delay ?? 0);
    setTimeout_(node.timeout ?? 0);
    setConfirmDelete(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [node]);

  const loaded = loadedNode === node;
  useDraft(
    loaded ? node : undefined,
    node ? getUpdates(node) : null,
    (changes) => node && updateNode(node.id, changes, `node ${node.id} ${Object.keys(changes)}`),
  );

  // Steps whose results this one can use
  const upstreamNodes = useMemo(() => {
    const from = new Set(currentPipeline?.edges.filter((e) => e.to === node?.id).map((e) => e.from));
    return currentPipeline?.nodes.filter((n) => from.has(n.id)) ?? [];
  }, [currentPipeline?.edges, currentPipeline?.nodes, node?.id]);

  if (!node) {
    return (
      <EmptyState
        icon={<MousePointerClick />}
        title={selectedCount > 1 ? `${selectedCount} steps selected: move, copy or delete them together` : "Select a node on the canvas to configure it"}
      />
    );
  }

  const set = (key: string, value: unknown) => setSettings((all) => ({ ...all, [key]: value }));
  const handleDelete = () => removeNode(node.id);

  const isNote = kind.role === "note";
  // Not in place of an answer, which only the user gives
  const takesSample = isKnownType(node.type) && kind.role === "step" && !kind.asks && (!isSimple || !!node.sample);
  // The other groups have no time limit of their own
  const hasTimeout = kind.role === "step" || kind.repeats;
  const fields = kind.fields.filter((f) => isShown(f, (key) => settings[key]));
  const main = fields.filter((f) => !f.advanced);
  const advanced = isSimple ? [] : fields.filter((f) => f.advanced);
  const target = isNote ? undefined : main.find((f) => f.input.kind === "text" || f.input.kind === "code");
  const targetText = target ? String(settings[target.key] ?? "") : "";

  const settingField = (field: NodeField) => (
    // The key: nothing half typed in a control may reach another step
    <SettingField
      key={`${node.id} ${field.key}`}
      field={field}
      node={node}
      value={settings[field.key]}
      onChange={(value) => set(field.key, value)}
      isSimple={isSimple}
    />
  );

  return (
    <div className="flex h-full flex-col">
      <SheetBody>
        <SheetSection>
          <div className="flex items-center gap-2.5">
            <NodeIconTile type={node.type} />
            <div className="min-w-0 flex-1">
              <div className="text-xs font-medium text-secondary">{isSimple ? kind.friendly_label : kind.label}</div>
              {!isSimple && <div className="truncate font-mono text-2xs text-subtle">{node.id}</div>}
            </div>
            <RunPartMenu node={node} />
          </div>
          {!isKnownType(node.type) && (
            <ErrorBox>This version of AgentFlow does not know this kind of step. Its settings are kept as they are.</ErrorBox>
          )}

          <Field label="Name">
            {(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}
          </Field>

          {isSimple && target && upstreamNodes.length > 0 && (
            <div className="flex flex-col gap-1.5">
              <div className="flex min-h-5 items-center gap-1.5 text-xs font-medium text-muted">
                Use output from
                <HelpIcon text="Insert a reference to a previous step's output into the text below." />
              </div>
              <div className="flex flex-wrap gap-1.5">
                {upstreamNodes.map((un) => {
                  const ref = `{output.${un.id}}`;
                  const used = targetText.includes(ref);
                  return (
                    <Button
                      key={un.id}
                      type="button"
                      variant={used ? "secondary" : "outline"}
                      size="sm"
                      onClick={() => !used && set(target.key, targetText ? `${targetText}\n${ref}` : ref)}
                    >
                      {used ? <Check /> : <Plus />}
                      {un.name}
                    </Button>
                  );
                })}
              </div>
            </div>
          )}

          {main.map(settingField)}
          {kind.starts && <TriggerSwitch wanted={fields.length > 1} />}
        </SheetSection>

        {advanced.length > 0 && <SheetSection title="Options">{advanced.map(settingField)}</SheetSection>}

        {!isSimple && !isNote && (
          <SheetSection title="Data">
            <Field label="Inputs">
              {(id) => (
                <Input id={id} value={inputs} onChange={(e) => setInputs(e.target.value)} placeholder="comma-separated input names" />
              )}
            </Field>
            <Field label="Outputs">
              {(id) => (
                <Input id={id} value={outputs} onChange={(e) => setOutputs(e.target.value)} placeholder="comma-separated output names" />
              )}
            </Field>
          </SheetSection>
        )}

        {(kind.retries || hasTimeout) && (
          <SheetSection title="Execution">
            {kind.retries && isSimple && (
              <CheckField
                id="simple-retry"
                label="Retry on failure"
                help={<HelpIcon text="If this step fails, retry it automatically up to 3 times." />}
                checked={retryMax > 0}
                onCheckedChange={(checked) => {
                  setRetryMax(checked ? 3 : 0);
                  setRetryDelay(checked ? 5 : 0);
                }}
              />
            )}
            {kind.retries && !isSimple && (
              <fieldset>
                <legend className="mb-1.5 text-xs font-medium text-muted">Retry Policy</legend>
                <div className="grid grid-cols-2 gap-3">
                  <Field label={<span className="font-normal">Max attempts</span>}>
                    {(id) => <NumberInput id={id} min={0} value={retryMax} onChange={(e) => setRetryMax(Number(e.target.value))} />}
                  </Field>
                  <Field label={<span className="font-normal">Delay (sec)</span>}>
                    {(id) => <NumberInput id={id} min={0} value={retryDelay} onChange={(e) => setRetryDelay(Number(e.target.value))} />}
                  </Field>
                </div>
              </fieldset>
            )}
            {hasTimeout && (
              <Field label={`${kind.repeats ? "Time limit for each turn" : "Timeout"}${isSimple ? "" : " (seconds)"}`}>
                {(id) =>
                  isSimple ? (
                    <Select
                      id={id}
                      value={String(timeout)}
                      onValueChange={(v) => setTimeout_(Number(v))}
                      options={[
                        ...TIMEOUT_OPTIONS,
                        ...(TIMEOUT_OPTIONS.some((o) => o.value === timeout) ? [] : [{ label: `${timeout} s`, value: timeout }]),
                      ].map((o) => ({ value: String(o.value), label: o.label }))}
                    />
                  ) : (
                    <NumberInput id={id} min={0} value={timeout} onChange={(e) => setTimeout_(Number(e.target.value))} placeholder="0 = no timeout" />
                  )
                }
              </Field>
            )}
          </SheetSection>
        )}
        {takesSample && <TestData key={node.id} node={node} />}
      </SheetBody>

      <SheetFooter>
        <ConfirmDelete label="Delete node" question="Delete this node?" asking={confirmDelete} onAsk={setConfirmDelete} onConfirm={handleDelete} />
      </SheetFooter>
    </div>
  );
});
