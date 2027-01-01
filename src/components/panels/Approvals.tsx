import { useState } from "react";
import { ShieldQuestionMark } from "lucide-react";
import { useRunStore } from "../../stores/runStore";
import { addToast } from "../../lib/errorReporter";
import type { ApprovalRequest } from "../../types/run";
import { Button } from "../ui/button";
import { Textarea } from "../ui/input";

/** Questions of a run, each with its own answer. */
export default function Approvals({ requests }: { requests: ApprovalRequest[] }) {
  return (
    <div className="flex flex-col gap-2">
      {requests.map((request) => <Approval key={request.request_id} request={request} />)}
    </div>
  );
}

const clock = (time: string) => new Date(time).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

/** `where`: which run it is, if several are shown. `onShow`: to look at that run first. */
export function Approval({ request, where, onShow }: { request: ApprovalRequest; where?: string; onShow?: () => void }) {
  const respond = useRunStore((s) => s.respondToApproval);
  const [comment, setComment] = useState("");
  const answer = (approved: boolean) => {
    respond(request, approved, comment.trim() || undefined).catch((e) => addToast(String(e), "warning"));
  };
  return (
    <div role="group" aria-label={`Approval: ${request.name}`} className="shrink-0 rounded-lg border border-border-strong bg-elevated p-3">
      <div className="flex items-start gap-2 text-sm text-secondary">
        <ShieldQuestionMark className="mt-0.5 size-4 shrink-0 text-warning" />
        <span className="min-w-0 break-words">
          Approval required for: <strong className="font-semibold text-foreground">{request.name}</strong>
          {where && <span className="block text-xs text-subtle">{where}{request.asked_at && `, asked at ${clock(request.asked_at)}`}</span>}
        </span>
        {onShow && <Button size="xs" variant="outline" className="ml-auto" onClick={onShow}>Show</Button>}
      </div>
      {request.message && (
        <p className="mt-2 max-h-40 overflow-y-auto text-sm break-words whitespace-pre-wrap text-secondary">{request.message}</p>
      )}
      {request.command && (
        <div className="mt-2 text-xs text-muted">
          This command {request.reason}:
          <pre className="mt-1 max-h-40 overflow-auto rounded-md border border-border bg-background p-2 font-mono text-2xs break-all whitespace-pre-wrap text-secondary">
            {request.command}
          </pre>
        </div>
      )}
      {request.comment && (
        <Textarea
          aria-label={`Comment for ${request.name}`}
          rows={1}
          value={comment}
          onChange={(e) => setComment(e.target.value)}
          placeholder="Comment, given to the next steps (optional)"
          className="mt-2 text-xs"
        />
      )}
      {/* Always in sight, however long what is above */}
      <div className="sticky bottom-0 -mx-3 -mb-3 flex items-center justify-end gap-2 rounded-b-lg bg-elevated p-3">
        {request.until && (
          <span className="mr-auto min-w-0 text-xs text-subtle">
            Without an answer by {clock(request.until)}, it is {request.silence_approves ? "approved" : "rejected"}.
          </span>
        )}
        <Button variant="danger" size="sm" onClick={() => answer(false)}>Reject</Button>
        <Button variant="primary" size="sm" onClick={() => answer(true)}>Approve</Button>
      </div>
    </div>
  );
}
