import { ShieldQuestionMark } from "lucide-react";
import { useRunStore } from "../../stores/runStore";
import { addToast } from "../../lib/errorReporter";
import type { ApprovalRequest } from "../../types/run";
import { Button } from "../ui/button";

/** Questions of a run, each with its own answer. `where`: which run it is, if several are shown. */
export default function Approvals({ requests, where }: { requests: ApprovalRequest[]; where?: string }) {
  const respond = useRunStore((s) => s.respondToApproval);
  const answer = (request: ApprovalRequest, approved: boolean) => {
    respond(request, approved).catch((e) => addToast(String(e), "warning"));
  };
  return (
    <div className="flex flex-col gap-2">
      {requests.map((request) => (
        <div key={request.request_id} role="group" aria-label={`Approval: ${request.name}`} className="shrink-0 rounded-lg border border-border-strong bg-elevated p-3">
          <div className="flex items-start gap-2 text-sm text-secondary">
            <ShieldQuestionMark className="mt-0.5 size-4 shrink-0 text-warning" />
            <span className="min-w-0 break-words">
              Approval required for: <strong className="font-semibold text-foreground">{request.name}</strong>
              {where && <span className="block text-xs text-subtle">{where}</span>}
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
  );
}
