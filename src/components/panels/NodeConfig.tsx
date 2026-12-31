import { useState, useEffect, useMemo, memo } from "react";
import { flushDraft, usePipelineStore } from "../../stores/pipelineStore";
import { useAgentStore } from "../../stores/agentStore";
import { useSettingsStore } from "../../stores/settingsStore";
import type { NodeType, PipelineNode, RetryPolicy } from "../../types/pipeline";
import { NODE_TYPE_META } from "../../types/pipeline";
import { Check, Eye, MousePointerClick, Pencil, Plus } from "lucide-react";
import { Button } from "../ui/button";
import { CheckField, Checkbox } from "../ui/checkbox";
import { ConfirmDelete } from "../ui/confirm-delete";
import { Field, Hint } from "../ui/field";
import { Input, NumberInput, Textarea } from "../ui/input";
import { Select } from "../ui/select";
import { EmptyState, SheetBody, SheetFooter, SheetSection } from "../ui/sheet";
import { NodeIconTile } from "../canvas/nodes/NodeIcons";
import { MODEL_OPTIONS } from "../../data/models";
import { HelpIcon } from "../HintOverlay";
import { useDraft } from "../../hooks/useDraft";

const isSubPipeline = (type: string) => type === "sub-pipeline";
const isComment = (type: string) => type === "comment";
const isCodeNode = (type: string) => type === "shell" || type === "git";
const isLoop = (type: string) => type === "loop";
const isParallelOrLoop = (type: string) => type === "parallel" || type === "loop";

const SEPARATORS = [
  { value: "newline", label: "Newline" },
  { value: "comma", label: "Comma" },
  { value: "space", label: "Space" },
  { value: "tab", label: "Tab" },
];

const TIMEOUT_OPTIONS = [
  { label: "None", value: 0 },
  { label: "1 min", value: 60 },
  { label: "5 min", value: 300 },
  { label: "15 min", value: 900 },
  { label: "30 min", value: 1800 },
];

export default memo(function NodeConfig() {
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const selectedNodeId = usePipelineStore((s) => s.selectedNodeId);
  const updateNode = usePipelineStore((s) => s.updateNode);
  const removeNode = usePipelineStore((s) => s.removeNode);
  const selectNode = usePipelineStore((s) => s.selectNode);
  const agents = useAgentStore((s) => s.agents);
  const pipelines = usePipelineStore((s) => s.pipelines);
  const mode = useSettingsStore((s) => s.local.mode);
  const isSimple = mode === "simple";

  const node = useMemo(
    () => currentPipeline?.nodes.find((n) => n.id === selectedNodeId),
    [currentPipeline?.nodes, selectedNodeId],
  );
  const nodeId = node?.id;

  const [name, setName] = useState("");
  const [instructions, setInstructions] = useState("");
  const [inputs, setInputs] = useState("");
  const [outputs, setOutputs] = useState("");
  const [agent, setAgent] = useState("");
  const [requiresTools, setRequiresTools] = useState("");
  const [pipeline_ref, setPipelineRef] = useState("");
  const [retryMax, setRetryMax] = useState(0);
  const [retryDelay, setRetryDelay] = useState(0);
  const [timeout, setTimeout_] = useState(0);
  const [model, setModel] = useState("");
  const [loopModel, setLoopModel] = useState("");
  const [cache, setCache] = useState(false);
  const [children, setChildren] = useState<string[]>([]);
  const [loopSeparator, setLoopSeparator] = useState("newline");
  const [maxIterations, setMaxIterations] = useState(100);
  const [loopTimeout, setLoopTimeout] = useState(0);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [showPreview, setShowPreview] = useState(false);
  const [simpleRetry, setSimpleRetry] = useState(false);
  /** The node the fields above were filled from. */
  const [loadedNode, setLoadedNode] = useState<PipelineNode>();

  // Loaded on first use: most sessions never open the preview
  const [render, setRender] = useState<((text: string) => string) | null>(null);
  useEffect(() => {
    if (showPreview && !render) import("../../lib/markdown").then((m) => setRender(() => m.renderMarkdown));
  }, [showPreview, render]);

  // Compute upstream nodes for "Use output from" dropdown
  const edges = currentPipeline?.edges;
  const nodes = currentPipeline?.nodes;
  const upstreamNodes = useMemo(() => {
    if (!edges || !nodes || !nodeId) return [];
    const incomingEdges = edges.filter((e) => e.to === nodeId);
    const upstreamIds = new Set(incomingEdges.map((e) => e.from));
    return nodes.filter((n) => upstreamIds.has(n.id));
  }, [edges, nodes, nodeId]);

  // Eligible nodes for parallel/loop children checkboxes
  const nodeType = node?.type;
  const eligibleChildNodes = useMemo(() => {
    if (!nodes || !nodeId || !nodeType || !isParallelOrLoop(nodeType)) return [];
    return nodes.filter(
      (n) => n.id !== nodeId && n.type !== "parallel" && n.type !== "loop",
    );
  }, [nodes, nodeId, nodeType]);

  // Filtered agents (exclude self-referencing pipeline agents)
  const pipelinePath = usePipelineStore((s) => s.currentPipelinePath);
  const filteredAgents = useMemo(() => {
    const safeName = pipelinePath?.split(/[\\/]/).pop()?.replace(".pipeline.json", "").toLowerCase();
    return agents.filter((a) => {
      if (!safeName) return true;
      const aNameLower = a.name.toLowerCase();
      if (aNameLower === `_pipeline--${safeName}`) return false;
      if (aNameLower === safeName) return false;
      if (a.origin === "pipeline" && (a.display_name ?? "").toLowerCase() === safeName) return false;
      return true;
    });
  }, [agents, pipelinePath]);

  useEffect(() => {
    setLoadedNode(node);
    if (node) {
      setName(node.name);
      setInstructions(node.instructions);
      setAgent(node.agent || "");
      setPipelineRef(node.pipeline_ref || "");
      setRequiresTools((node.requires_tools ?? []).join(", "));
      setInputs(node.inputs.join(", "));
      setOutputs(node.outputs.join(", "));
      setRetryMax(node.retry?.max ?? 0);
      setRetryDelay(node.retry?.delay ?? 0);
      setTimeout_(node.timeout ?? 0);
      setModel(node.model || "");
      setLoopModel(node.loop_model || "");
      setCache(node.cache || false);
      setChildren(node.children ?? []);
      setLoopSeparator(node.loop_separator || "newline");
      setMaxIterations(node.max_iterations ?? 100);
      setLoopTimeout(node.loop_timeout ?? 0);
      setConfirmDelete(false);
      setShowPreview(false);
      setSimpleRetry((node.retry?.max ?? 0) > 0);
    }
  }, [node]);

  const previewHtml = useMemo(() => {
    if (!instructions) return "";
    if (node && isCodeNode(node.type)) {
      const escaped = instructions
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");
      return `<pre class="code-preview"><code>${escaped}</code></pre>`;
    }
    return render ? render(instructions) : "";
  }, [instructions, node, render]);

  const getUpdates = (node: PipelineNode): Partial<PipelineNode> => {
    let effectiveRetryMax = retryMax;
    let effectiveRetryDelay = retryDelay;
    if (isSimple) {
      effectiveRetryMax = simpleRetry ? 3 : 0;
      effectiveRetryDelay = simpleRetry ? 5 : 0;
    }
    const retry: RetryPolicy | undefined =
      effectiveRetryMax > 0 ? { max: effectiveRetryMax, delay: effectiveRetryDelay } : undefined;

    const toolsList = requiresTools
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);

    return {
      name,
      instructions,
      agent: agent || undefined,
      pipeline_ref: pipeline_ref || undefined,
      inputs: inputs
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      outputs: outputs
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      requires_tools: toolsList.length > 0 ? toolsList : undefined,
      retry,
      timeout: timeout > 0 ? timeout : undefined,
      model: model || undefined,
      loop_model: isLoop(node.type) && loopModel ? loopModel : undefined,
      cache: cache || undefined,
      children: isParallelOrLoop(node.type) ? children : undefined,
      loop_separator: isLoop(node.type) ? loopSeparator : undefined,
      max_iterations: isLoop(node.type) ? Math.max(1, Math.min(1000, maxIterations || 100)) : undefined,
      loop_timeout: isLoop(node.type) && loopTimeout > 0 ? loopTimeout : undefined,
    };
  };

  useDraft(
    loadedNode === node ? node : undefined,
    node ? getUpdates(node) : null,
    (changes) => node && updateNode(node.id, changes),
  );

  if (!node) {
    return (
      <EmptyState icon={<MousePointerClick />} title="Select a node on the canvas to configure it" />
    );
  }

  const meta = NODE_TYPE_META[node.type as NodeType];

  const handleDelete = () => {
    removeNode(node.id);
    selectNode(null);
  };

  const insertOutputRef = (nodeId: string) => {
    const ref = `{output.${nodeId}}`;
    if (!instructions.includes(ref)) {
      setInstructions((prev) => (prev ? `${prev}\n${ref}` : ref));
    }
  };

  const getInstructionLabel = () => {
    if (isSimple) {
      if (node.type === "ai-task") return "What should this step do?";
      if (node.type === "shell") return "Command to run";
      if (node.type === "git") return "Git command";
      if (isLoop(node.type)) return "Items to loop over";
      return "Instructions";
    }
    if (isCodeNode(node.type)) return "Command";
    if (isLoop(node.type)) return "Items Source";
    return "Instructions";
  };

  const getInstructionPlaceholder = () => {
    if (isSimple) {
      if (node.type === "ai-task") return 'Describe what Claude should do, e.g., "Review the code for bugs and suggest fixes"';
      if (node.type === "shell") return "e.g., npm test";
      if (node.type === "git") return "e.g., git add -A && git commit";
      return "Describe what this step should do...";
    }
    if (node.type === "shell") return "e.g., npm test";
    if (isLoop(node.type)) return "{output.upstream-node} or one item per line";
    return "Describe what this step should do...";
  };

  const comment = isComment(node.type);
  const aiTask = node.type === "ai-task";

  return (
    <div className="flex h-full flex-col">
      <SheetBody>
        <SheetSection>
          {/* Node type */}
          <div className="flex items-center gap-2.5">
            <NodeIconTile type={node.type as NodeType} />
            <div className="min-w-0">
              <div className="text-xs font-medium text-secondary">
                {isSimple ? meta.friendlyLabel : meta.label}
              </div>
              {!isSimple && <div className="truncate font-mono text-2xs text-subtle">{node.id}</div>}
            </div>
          </div>

          <Field label="Name">
            {(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}
          </Field>

          {/* Comment mode: show only text area */}
          {comment && (
            <Field label={isSimple ? "Note" : "Comment Text"}>
              {(id) => (
                <Textarea
                  id={id}
                  value={instructions}
                  onChange={(e) => setInstructions(e.target.value)}
                  rows={6}
                  placeholder="Write your comment or note here..."
                />
              )}
            </Field>
          )}

          {/* Sub-pipeline selector */}
          {isSubPipeline(node.type) && (
            <Field label="Pipeline" hint="Executes the selected pipeline with full orchestration">
              {(id) => (
                <Select
                  id={id}
                  value={pipeline_ref}
                  onValueChange={setPipelineRef}
                  options={[
                    { value: "", label: "Select a pipeline..." },
                    ...pipelines
                      .filter((p) => p.name !== currentPipeline?.name)
                      .map((p) => ({ value: p.name, label: p.name })),
                  ]}
                />
              )}
            </Field>
          )}

          {/* "Use output from" (Simple Mode only) */}
          {isSimple && !comment && !isSubPipeline(node.type) && upstreamNodes.length > 0 && (
            <div className="flex flex-col gap-1.5">
              <div className="flex min-h-5 items-center gap-1.5 text-xs font-medium text-muted">
                Use output from
                <HelpIcon text="Insert a reference to a previous step's output into the instructions below." />
              </div>
              <div className="flex flex-wrap gap-1.5">
                {upstreamNodes.map((un) => {
                  const used = instructions.includes(`{output.${un.id}}`);
                  return (
                    <Button key={un.id} type="button" variant={used ? "secondary" : "outline"} size="sm" onClick={() => insertOutputRef(un.id)}>
                      {used ? <Check /> : <Plus />}
                      {un.name}
                    </Button>
                  );
                })}
              </div>
            </div>
          )}

          {/* Instructions (hidden for sub-pipeline and comment nodes) */}
          {!isSubPipeline(node.type) && !comment && (
            <Field
              label={getInstructionLabel()}
              help={isSimple && <HelpIcon text="Tell Claude what to do. Be specific about the expected output." />}
              action={
                !isSimple && (
                  <Button type="button" variant="ghost" size="xs" onClick={() => setShowPreview((p) => !p)}>
                    {showPreview ? <Pencil /> : <Eye />}
                    {showPreview ? "Edit" : "Preview"}
                  </Button>
                )
              }
            >
              {(id) =>
                showPreview && !isSimple ? (
                  <div
                    className="markdown-preview min-h-30 w-full overflow-y-auto rounded-md border border-border bg-field px-2.5 py-1.5 text-sm"
                    dangerouslySetInnerHTML={{ __html: previewHtml }}
                  />
                ) : (
                  <Textarea
                    id={id}
                    value={instructions}
                    onChange={(e) => setInstructions(e.target.value)}
                    rows={isSimple ? 5 : 7}
                    className={isSimple ? undefined : "font-mono text-xs"}
                    placeholder={getInstructionPlaceholder()}
                  />
                )
              }
            </Field>
          )}
        </SheetSection>

        {/* Loop and parallel groups */}
        {isParallelOrLoop(node.type) && currentPipeline && (
          <SheetSection title={isLoop(node.type) ? "Loop" : "Group"}>
            <div className="flex flex-col gap-1.5">
              <div className="text-xs font-medium text-muted">Children</div>
              <div className="max-h-44 overflow-y-auto rounded-md border border-border bg-field p-1">
                {eligibleChildNodes.map((n) => (
                  <label key={n.id} className="flex cursor-pointer items-center gap-2 rounded-sm px-1.5 py-1 hover:bg-hover">
                    <Checkbox
                      checked={children.includes(n.id)}
                      onCheckedChange={(checked) =>
                        setChildren(checked === true ? [...children, n.id] : children.filter((c) => c !== n.id))
                      }
                    />
                    <span className="min-w-0 flex-1 truncate text-xs text-secondary">{n.name}</span>
                    <span className="text-2xs text-subtle">{NODE_TYPE_META[n.type].label}</span>
                  </label>
                ))}
                {eligibleChildNodes.length === 0 && (
                  <p className="px-1.5 py-1 text-xs text-subtle">No other nodes in pipeline</p>
                )}
              </div>
              <Hint>
                {isLoop(node.type)
                  ? "Nodes to execute for each iteration"
                  : "Nodes to execute in parallel"}
              </Hint>
            </div>

            {isLoop(node.type) && !isSimple && (
              <>
                <Field label="Separator" hint="How to split the items source into individual items">
                  {(id) => (
                    <>
                      <Select
                        id={id}
                        value={SEPARATORS.some((o) => o.value === loopSeparator) ? loopSeparator : "custom"}
                        onValueChange={(v) => setLoopSeparator(v === "custom" ? "" : v)}
                        options={[...SEPARATORS, { value: "custom", label: "Custom" }]}
                      />
                      {!SEPARATORS.some((o) => o.value === loopSeparator) && (
                        <Input
                          aria-label="Custom separator"
                          value={loopSeparator}
                          onChange={(e) => setLoopSeparator(e.target.value)}
                          placeholder="e.g., || or ; or any delimiter"
                          className="font-mono"
                        />
                      )}
                    </>
                  )}
                </Field>

                <Field label="Max Iterations" hint="Safety limit to prevent runaway loops">
                  {(id) => (
                    <NumberInput id={id} min={1} max={1000} value={maxIterations} onChange={(e) => setMaxIterations(Number(e.target.value))} />
                  )}
                </Field>

                <Field label="Loop Model" hint="Override the model used for all child nodes in this loop">
                  {(id) => (
                    <Select
                      id={id}
                      value={loopModel}
                      onValueChange={setLoopModel}
                      options={[{ value: "", label: "(use child/pipeline default)" }, ...MODEL_OPTIONS]}
                    />
                  )}
                </Field>
              </>
            )}
          </SheetSection>
        )}

        {/* AI tasks */}
        {aiTask && (
          <SheetSection title="Claude">
            <Field
              label="Agent"
              help={isSimple && <HelpIcon text="Choose a pre-configured Claude agent, or leave blank for the default." />}
              hint={
                !isSimple &&
                (agent
                  ? `Will run: claude --agent ${agent} --print "..."`
                  : "Will run: claude --print \"...\"")
              }
            >
              {(id) => (
                <Select
                  id={id}
                  value={agent}
                  onValueChange={setAgent}
                  options={[
                    { value: "", label: "None (use instructions only)" },
                    ...filteredAgents.map((a) => ({
                      value: a.name,
                      label: a.display_name ?? a.name,
                      hint: a.origin === "pipeline" ? "pipeline" : undefined,
                    })),
                  ]}
                />
              )}
            </Field>

            <Field
              label="Model"
              help={isSimple && <HelpIcon text="Pick which AI model to use. Haiku is fastest, Opus is most capable." />}
              hint={
                !isSimple &&
                (model
                  ? `Will use: --model ${model}`
                  : currentPipeline?.default_model
                    ? `Uses pipeline default: ${currentPipeline.default_model}`
                    : "Uses default model")
              }
            >
              {(id) => (
                <Select
                  id={id}
                  value={model}
                  onValueChange={setModel}
                  options={[{ value: "", label: "(default)" }, ...MODEL_OPTIONS]}
                />
              )}
            </Field>

            {/* Required MCP Tools (advanced mode only) */}
            {!isSimple && (
              <Field
                label="Required MCP Tools"
                hint="Comma-separated MCP server names. Pipeline will fail before running if any are missing."
              >
                {(id) => (
                  <Input id={id} value={requiresTools} onChange={(e) => setRequiresTools(e.target.value)} placeholder="e.g., mcp-atlassian, github-mcp" />
                )}
              </Field>
            )}

            <CheckField
              id="cache-output"
              label="Cache output"
              hint="Reuse result if instructions haven't changed"
              checked={cache}
              onCheckedChange={setCache}
            />
          </SheetSection>
        )}

        {/* Data (advanced mode only) */}
        {!isSimple && !comment && (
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

        {/* Retry and timeout — Simple Mode: a box and a list, Advanced Mode: numbers */}
        {!comment && (
          <SheetSection title="Execution">
            {isSimple ? (
              <>
                <CheckField
                  id="simple-retry"
                  label="Retry on failure"
                  help={<HelpIcon text="If this step fails, retry it automatically up to 3 times." />}
                  checked={simpleRetry}
                  onCheckedChange={(checked) => {
                    setSimpleRetry(checked);
                    setRetryMax(checked ? 3 : 0);
                    setRetryDelay(checked ? 5 : 0);
                  }}
                />
                <Field label="Timeout">
                  {(id) => (
                    <Select
                      id={id}
                      value={String(TIMEOUT_OPTIONS.some((o) => o.value === timeout) ? timeout : 0)}
                      onValueChange={(v) => setTimeout_(Number(v))}
                      options={TIMEOUT_OPTIONS.map((o) => ({ value: String(o.value), label: o.label }))}
                    />
                  )}
                </Field>
              </>
            ) : (
              <>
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

                <Field label={isLoop(node.type) ? "Per-Iteration Timeout (seconds)" : "Timeout (seconds)"}>
                  {(id) => (
                    <NumberInput id={id} min={0} value={timeout} onChange={(e) => setTimeout_(Number(e.target.value))} placeholder="0 = no timeout" />
                  )}
                </Field>

                {isLoop(node.type) && (
                  <Field label="Total Loop Timeout (seconds)" hint="Maximum wall-clock time for all iterations combined">
                    {(id) => (
                      <NumberInput id={id} min={0} value={loopTimeout} onChange={(e) => setLoopTimeout(Number(e.target.value))} placeholder="0 = no limit" />
                    )}
                  </Field>
                )}
              </>
            )}
          </SheetSection>
        )}
      </SheetBody>

      <SheetFooter>
        <ConfirmDelete label="Delete node" question="Delete this node?" asking={confirmDelete} onAsk={setConfirmDelete} onConfirm={handleDelete} />
        {!confirmDelete && <Button variant="primary" onClick={flushDraft}>Apply Changes</Button>}
      </SheetFooter>
    </div>
  );
});
