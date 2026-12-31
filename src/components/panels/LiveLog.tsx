import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useRunStore } from "../../stores/runStore";
import { usePipelineStore } from "../../stores/pipelineStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { useProjectStore } from "../../stores/projectStore";
import { canResume, type ApprovalRequest, type NodeResult, type NodeStatus } from "../../types/run";
import { addToast } from "../../lib/errorReporter";
import { formatDuration } from "../../lib/format";
import { ArrowDown, ChevronRight, ShieldQuestionMark, SquarePlay } from "lucide-react";
import { cn } from "../../lib/utils";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { EmptyState } from "../ui/sheet";
import { Status, StatusIcon } from "../ui/status";
import VirtualLogPane from "./VirtualLogPane";

/** Hook that returns elapsed seconds since `startIso`, ticking every second while active. */
function useElapsed(startIso: string | null | undefined, active: boolean): number | null {
  const [elapsed, setElapsed] = useState<number | null>(null);
  useEffect(() => {
    if (!active || !startIso) {
      setElapsed(null);
      return;
    }
    const start = new Date(startIso).getTime();
    const tick = () => setElapsed(Math.floor((Date.now() - start) / 1000));
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, [startIso, active]);
  return elapsed;
}

function formatElapsed(secs: number): string {
  if (secs < 60) return `${secs}s`;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}m ${s}s`;
}

function formatCost(cost: number): string {
  if (cost < 0.01) return `$${cost.toFixed(4)}`;
  return `$${cost.toFixed(2)}`;
}

/* ── Loop progress indicator ── */

function LoopProgress({ logs, totalCost, loopStartCost }: { logs: string[]; totalCost: number; loopStartCost: number }) {
  // Parse last iteration marker from logs (backward scan avoids array copy + reverse)
  let lastMarker: string | undefined;
  for (let i = logs.length - 1; i >= 0; i--) {
    if (logs[i].startsWith("--- Loop iteration ")) {
      lastMarker = logs[i];
      break;
    }
  }
  if (!lastMarker) return null;

  const match = lastMarker.match(/Loop iteration (\d+)\/(\d+)/);
  if (!match) return null;

  const current = parseInt(match[1]);
  const total = parseInt(match[2]);
  const loopCost = totalCost - loopStartCost;
  const costPerIter = current > 0 ? loopCost / current : 0;
  const estimatedTotal = costPerIter * total;

  return (
    <div className="px-4 pb-2">
      <div className="flex items-center gap-3 text-2xs text-subtle tabular-nums">
        <span className="font-medium text-secondary">Iteration {current}/{total}</span>
        <span>{formatCost(loopCost)} spent</span>
        {current > 1 && (
          <>
            <span>~{formatCost(costPerIter)}/iter</span>
            <span>~{formatCost(estimatedTotal)} est. total</span>
          </>
        )}
      </div>
      <div className="mt-1 h-1 overflow-hidden rounded-full bg-field">
        <div
          className="h-full rounded-full bg-info transition-all duration-300"
          style={{ width: `${Math.min(100, (current / total) * 100)}%` }}
        />
      </div>
    </div>
  );
}

function LogBox({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="rounded-md border border-border bg-background px-2.5 py-2">
      <div className="mb-1 text-2xs font-medium text-subtle">{title}</div>
      {children}
    </div>
  );
}

/* ── Node row sub-component (allows hooks like useElapsed) ── */

interface NodeRowProps {
  nodeId: string;
  name: string;
  result: NodeResult | undefined;
  nodeLogs: string[];
  isActive: boolean;
  isHighlighted: boolean;
  isExpanded: boolean;
  onToggle: (nodeId: string) => void;
  activeLogRef: React.RefObject<HTMLPreElement | null>;
  loopStartCost: number | null;
  totalCost: number;
}

const NodeRow = memo(function NodeRow({ nodeId, name, result, nodeLogs, isActive, isHighlighted, isExpanded, onToggle, activeLogRef, loopStartCost, totalCost }: NodeRowProps) {
  const status: NodeStatus = result?.status ?? "Pending";
  const hasDetails = !!result || nodeLogs.length > 0;
  // A node is "running" based on its own status (covers parallel children too)
  const isRunning = status === "Running";

  // Live-ticking elapsed timer for any running node
  const elapsed = useElapsed(result?.started_at, isRunning);

  return (
    <div className="border-b border-border-subtle" data-node-id={nodeId}>
      {/* Node header - clickable to expand */}
      <div
        onClick={() => hasDetails && onToggle(nodeId)}
        className={cn(
          "flex min-h-9 items-center gap-2 px-3 py-1.5 transition-colors duration-100",
          isHighlighted ? "bg-hover" : isActive && "bg-elevated",
          hasDetails && "cursor-pointer hover:bg-hover",
        )}
      >
        <button
          type="button"
          aria-label={isExpanded ? "Hide details" : "Show details"}
          aria-expanded={isExpanded}
          disabled={!hasDetails}
          onClick={(e) => { e.stopPropagation(); onToggle(nodeId); }}
          className={cn("flex size-4 shrink-0 items-center justify-center rounded-sm text-subtle", !hasDetails && "invisible")}
        >
          <ChevronRight className={cn("size-3.5 transition-transform duration-100", isExpanded && "rotate-90")} />
        </button>
        <StatusIcon status={status} />
        <span className={cn("min-w-0 truncate text-xs font-medium", hasDetails ? "text-foreground" : "text-subtle")}>
          {name}
        </span>
        <span className="ml-auto flex shrink-0 items-center gap-2.5 text-2xs text-subtle tabular-nums">
          {nodeLogs.some((l) => l.includes("Using cached result")) && <Badge>cached</Badge>}
          {result?.attempt && result.attempt > 1 && <span>attempt {result.attempt}</span>}
          {result?.exit_code !== null && result?.exit_code !== undefined && <span>exit: {result.exit_code}</span>}
          {/* Completed duration, or live timer while running */}
          {result?.started_at && result?.finished_at && <span>{formatDuration(result.started_at, result.finished_at)}</span>}
          {isRunning && elapsed != null && <span className="text-info">{formatElapsed(elapsed)}</span>}
          {result?.cost_usd != null && result.cost_usd > 0 && (
            <span className="font-medium text-secondary">{formatCost(result.cost_usd)}</span>
          )}
        </span>
      </div>

      {/* Loop progress indicator */}
      {isRunning && loopStartCost != null && (
        <LoopProgress logs={nodeLogs} totalCost={totalCost} loopStartCost={loopStartCost} />
      )}

      {/* Expanded details */}
      {isExpanded && (
        <div className="flex flex-col gap-2 px-3 pb-3">
          {/* Structured output */}
          {result?.output && status !== "Running" && (
            <LogBox title="Output">
              <pre className="max-h-32 overflow-y-auto font-mono text-2xs leading-relaxed break-words whitespace-pre-wrap text-secondary">
                {result.output}
              </pre>
            </LogBox>
          )}

          {/* Log output */}
          {(nodeLogs.length > 0 || isRunning) && (
            <LogBox title="Logs">
              {nodeLogs.length > 500 ? (
                <VirtualLogPane lines={nodeLogs} isRunning={isRunning} activeLogRef={activeLogRef} />
              ) : nodeLogs.length > 0 && (
                <pre
                  ref={isActive ? activeLogRef : undefined}
                  className={cn(
                    "overflow-y-auto font-mono text-2xs leading-relaxed break-words whitespace-pre-wrap text-muted",
                    isRunning ? "max-h-96" : "max-h-60",
                  )}
                >
                  {nodeLogs.join("\n")}
                </pre>
              )}
              {isRunning && (
                <p className={cn("text-2xs text-subtle", nodeLogs.length > 0 && "mt-1.5")}>
                  {nodeLogs.length === 0
                    ? "Waiting for output..."
                    : "Processing..."}
                </p>
              )}
            </LogBox>
          )}
        </div>
      )}
    </div>
  );
}, (prev, next) =>
  prev.name === next.name &&
  prev.result === next.result &&
  prev.nodeLogs === next.nodeLogs &&
  prev.isActive === next.isActive &&
  prev.isHighlighted === next.isHighlighted &&
  prev.isExpanded === next.isExpanded &&
  prev.loopStartCost === next.loopStartCost &&
  prev.totalCost === next.totalCost
);

/* ── Main LiveLog component ── */

export default memo(function LiveLog() {
  const runState = useRunStore((s) => s.runState);
  const running = useRunStore((s) => s.running);
  const logs = useRunStore((s) => s.logs);
  const approvalRequests = useRunStore((s) => s.approvalRequests);
  const respondToApproval = useRunStore((s) => s.respondToApproval);
  const cancelRun = useRunStore((s) => s.cancelRun);
  const resumeRun = useRunStore((s) => s.resumeRun);
  const currentPipeline = usePipelineStore((s) => s.currentPipeline);
  const settings = useSettingsStore((s) => s.settings);
  const currentProject = useProjectStore((s) => s.currentProject);
  const approvalResponse = useRunStore((s) => s.approvalResponse);
  const loopCostSnapshot = useRunStore((s) => s.loopCostSnapshot);
  const logEndRef = useRef<HTMLDivElement>(null);
  const activeLogRef = useRef<HTMLPreElement>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const [expandedNodes, setExpandedNodes] = useState<Set<string>>(new Set());
  const expandedRunningRef = useRef<Set<string>>(new Set());
  const [highlightedNodeId, setHighlightedNodeId] = useState<string | null>(null);
  const highlightTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Auto-expand any node that transitions to Running (covers parallel children + sequential)
  useEffect(() => {
    if (!runState) return;
    const newRunning: string[] = [];
    for (const [nodeId, result] of Object.entries(runState.node_results)) {
      if (result.status === "Running" && !expandedRunningRef.current.has(nodeId)) {
        newRunning.push(nodeId);
      }
    }
    if (newRunning.length > 0) {
      setExpandedNodes((prev) => {
        const next = new Set(prev);
        for (const id of newRunning) {
          next.add(id);
          expandedRunningRef.current.add(id);
        }
        return next;
      });
    }
  }, [runState]);

  const scrollToLatest = () => {
    // Find the last node that has results or logs, expand and highlight it
    const latestNodeId = [...nodeOrder].reverse().find(
      (id) => runState?.node_results[id] || (logs[id] && logs[id].length > 0),
    );
    if (latestNodeId) {
      setExpandedNodes((prev) => {
        const next = new Set(prev);
        next.add(latestNodeId);
        return next;
      });
      // Highlight with auto-clear after 2s
      setHighlightedNodeId(latestNodeId);
      if (highlightTimerRef.current) clearTimeout(highlightTimerRef.current);
      highlightTimerRef.current = setTimeout(() => {
        setHighlightedNodeId(null);
        highlightTimerRef.current = null;
      }, 2000);
      // Scroll to the node after React re-renders with expanded content
      requestAnimationFrame(() => {
        const el = scrollContainerRef.current?.querySelector(`[data-node-id="${latestNodeId}"]`);
        if (el) {
          el.scrollIntoView({ behavior: "smooth", block: "start" });
        } else {
          logEndRef.current?.scrollIntoView({ behavior: "smooth" });
        }
      });
    } else {
      logEndRef.current?.scrollIntoView({ behavior: "smooth" });
    }
  };

  const toggleExpanded = useCallback((nodeId: string) => {
    setExpandedNodes((prev) => {
      const next = new Set(prev);
      if (next.has(nodeId)) {
        next.delete(nodeId);
      } else {
        next.add(nodeId);
      }
      return next;
    });
  }, []);

  // Build node order from pipeline nodes, then append any sub-pipeline child node IDs
  // NOTE: This must be above the early return so hooks are called in consistent order.
  const { nodeOrder, nodeNames } = useMemo(() => {
    if (!runState) return { nodeOrder: [], nodeNames: {} };
    const pipelineNodeIds = new Set(currentPipeline?.nodes.map((n) => n.id) ?? []);
    const names: Record<string, string> = {};
    currentPipeline?.nodes.forEach((n) => {
      names[n.id] = n.name;
    });

    // Include sub-pipeline child nodes that aren't in the parent pipeline
    const extraNodeIds: string[] = [];
    for (const nodeId of Object.keys(runState.node_results)) {
      if (!pipelineNodeIds.has(nodeId)) {
        extraNodeIds.push(nodeId);
      }
    }
    // Also include nodes with logs but no result yet
    for (const nodeId of Object.keys(logs)) {
      if (!pipelineNodeIds.has(nodeId) && !extraNodeIds.includes(nodeId)) {
        extraNodeIds.push(nodeId);
      }
    }

    const order = [...(currentPipeline?.nodes.map((n) => n.id) ?? []), ...extraNodeIds];
    return { nodeOrder: order, nodeNames: names };
  }, [currentPipeline, runState, logs]);

  const handleExport = async () => {
    if (!runState) return;
    const { generateRunReport } = await import("../../lib/exportReport");
    const report = generateRunReport(runState, logs, currentPipeline);
    await navigator.clipboard.writeText(report);
  };

  // Hide run output when viewing a different pipeline than the one that ran
  const runBelongsToPipeline =
    runState != null &&
    currentPipeline != null &&
    runState.pipeline_name === currentPipeline.name;

  if (!runState || !runBelongsToPipeline) {
    return (
      <EmptyState icon={<SquarePlay />} title="No active run. Click Run to start a pipeline." />
    );
  }

  const answer = (request: ApprovalRequest, approved: boolean) => {
    respondToApproval(request, approved).catch((e) => addToast(String(e), "warning"));
  };

  const handleResume = async () => {
    if (!currentPipeline || !currentProject || !runState) return;
    const cliPath = settings?.claude_cli_path || "claude";
    try {
      if (!(await useProjectStore.getState().ensureTrusted())) return;
      await resumeRun(
        runState.run_id,
        currentPipeline,
        cliPath,
        currentProject.path,
      );
    } catch (e) {
      addToast(`Resume failed: ${e}`, "error");
    }
  };

  const budget = currentPipeline?.max_cost_usd;

  return (
    <div className="flex h-full flex-col">
      {/* Run status header */}
      <div className="flex min-h-12 shrink-0 items-center gap-3 border-b border-border px-4 py-2">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <Status
              status={runState.status}
              label={runState.status === "budget_exceeded" ? "BUDGET EXCEEDED" : runState.status.toUpperCase()}
            />
            <span className="min-w-0 truncate text-xs text-subtle">{runState.pipeline_name}</span>
          </div>
          {runState.total_cost_usd > 0 ? (
            <div className="mt-0.5 text-xs text-subtle tabular-nums">
              <span className="font-medium text-secondary">{formatCost(runState.total_cost_usd)}</span>
              {budget != null && <> / ${budget.toFixed(2)} budget</>}
            </div>
          ) : budget != null && (
            <div className="mt-0.5 text-xs text-subtle tabular-nums">Budget: ${budget.toFixed(2)}</div>
          )}
        </div>
        {!running && runState.status !== "running" && (
          <Button variant="ghost" size="sm" onClick={handleExport} title="Copy run report to clipboard">
            Export
          </Button>
        )}
        {canResume(runState.status) && !running && (
          <Button size="sm" onClick={handleResume}>Resume</Button>
        )}
        {running && (
          <Button variant="danger" size="sm" onClick={() => cancelRun()}>Cancel</Button>
        )}
      </div>

      {/* Approval requests */}
      {approvalRequests.length > 0 && (
        <div className="flex max-h-[60%] shrink-0 flex-col gap-2 overflow-y-auto border-b border-border p-3">
          {approvalRequests.map((request) => (
            <div key={request.request_id} role="group" aria-label={`Approval: ${request.name}`} className="shrink-0 rounded-lg border border-border-strong bg-elevated p-3">
              <div className="flex items-start gap-2 text-sm text-secondary">
                <ShieldQuestionMark className="mt-0.5 size-4 shrink-0 text-warning" />
                <span className="min-w-0 break-words">
                  Approval required for: <strong className="font-semibold text-foreground">{request.name}</strong>
                </span>
              </div>
              {request.command && (
                <div className="mt-2 text-xs text-muted">
                  This command {request.reason}:
                  <pre className="mt-1 max-h-40 overflow-auto rounded-md border border-border bg-background p-2 font-mono text-2xs break-all whitespace-pre-wrap text-secondary">
                    {request.command}
                  </pre>
                </div>
              )}
              <div className="mt-3 flex justify-end gap-2">
                <Button variant="danger" size="sm" onClick={() => answer(request, false)}>Reject</Button>
                <Button variant="primary" size="sm" onClick={() => answer(request, true)}>Approve</Button>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Approval response confirmation */}
      {approvalResponse && approvalRequests.length === 0 && (
        <div className="flex shrink-0 items-center gap-2 border-b border-border-subtle px-4 py-2 text-xs text-secondary">
          <StatusIcon status={approvalResponse === "approved" ? "success" : "failed"} />
          Gate {approvalResponse === "approved" ? "approved" : "rejected"}
        </div>
      )}

      {/* Node results list */}
      <div className="relative flex-1">
        <div ref={scrollContainerRef} className="absolute inset-0 overflow-y-auto pb-14">
          {nodeOrder.map((nodeId) => (
            <NodeRow
              key={nodeId}
              nodeId={nodeId}
              name={nodeNames[nodeId] || runState.node_results[nodeId]?.node_name || nodeId}
              result={runState.node_results[nodeId]}
              nodeLogs={logs[nodeId] || []}
              isActive={runState.current_node === nodeId}
              isHighlighted={highlightedNodeId === nodeId}
              isExpanded={expandedNodes.has(nodeId)}
              onToggle={toggleExpanded}
              activeLogRef={activeLogRef}
              loopStartCost={loopCostSnapshot[nodeId] ?? null}
              totalCost={runState.total_cost_usd}
            />
          ))}
          <div ref={logEndRef} />
        </div>

        {/* Floating scroll-to-latest button */}
        <Button size="sm" onClick={scrollToLatest} className="absolute right-3 bottom-3 z-10 bg-elevated">
          <ArrowDown />
          Latest
        </Button>
      </div>
    </div>
  );
});
