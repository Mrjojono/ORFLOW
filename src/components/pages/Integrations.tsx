import { useEffect, useState, type ReactNode } from "react";
import { Check, Globe, MessageCircleQuestionMark, Sparkles } from "lucide-react";
import { useSettingsStore } from "../../stores/settingsStore";
import { addToast, logWarning } from "../../lib/errorReporter";
import { detectClaudeCliDetailed } from "../../lib/tauri";
import { Button } from "../ui/button";
import { Field } from "../ui/field";
import { Input } from "../ui/input";
import { Block, Page } from "../ui/page";

function ClaudeCode() {
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const saved = settings.claude_cli_path ?? "";
  const [path, setPath] = useState(saved);
  const [detecting, setDetecting] = useState(false);
  const [found, setFound] = useState<{ version: string | null; source: string | null } | null>(null);
  useEffect(() => setPath(saved), [saved]);

  const save = async (next: string) => {
    try {
      await updateSettings({ ...settings, claude_cli_path: next.trim() || null });
    } catch (e) {
      addToast(`Save failed: ${e}`);
    }
  };

  const detect = async () => {
    setDetecting(true);
    setFound(null);
    try {
      const result = await detectClaudeCliDetailed();
      if (result.path) {
        setFound({ version: result.version, source: result.source });
        setPath(result.path);
        await save(result.path);
      } else {
        logWarning("Claude CLI not found during detection", "Integrations");
        addToast("Claude CLI not found. Install it with: npm install -g @anthropic-ai/claude-code", "warning");
      }
    } catch (e) {
      addToast(`Detection failed: ${e}`);
    } finally {
      setDetecting(false);
    }
  };

  return (
    <form className="px-4 py-4" onSubmit={(e) => { e.preventDefault(); void save(path); }}>
      <div className="mb-4 flex items-center gap-3">
        <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border bg-hover text-muted"><Sparkles className="size-4" /></div>
        <div className="min-w-0 flex-1">
          <h2 className="text-sm font-semibold text-foreground">Claude Code</h2>
          <p className="text-xs text-subtle">Runs the AI steps, with your own account</p>
        </div>
        <span className="text-xs text-muted">{saved ? "Configured" : "Not configured"}</span>
      </div>
      <Field label="Path of the program" hint="Detect finds it and checks that it starts.">
        {(id) => (
          <div className="flex gap-2">
            <Input id={id} value={path} onChange={(e) => setPath(e.target.value)} placeholder="/usr/bin/claude" className="font-mono text-xs" />
            <Button type="button" variant="outline" onClick={() => void detect()} disabled={detecting}>{detecting ? "Detecting…" : "Detect"}</Button>
            <Button type="submit" disabled={path.trim() === saved}>Save</Button>
          </div>
        )}
      </Field>
      {found && (
        <p className="mt-3 flex items-center gap-2 text-xs text-muted">
          <Check className="size-3.5 shrink-0 text-success" />
          {[found.version && `Version ${found.version}`, found.source && `found via ${found.source}`].filter(Boolean).join(", ")}
        </p>
      )}
    </form>
  );
}

function Service({ icon, title, used, children }: { icon: ReactNode; title: string; used: string; children: ReactNode }) {
  return (
    <div className="flex items-start gap-3 px-4 py-4">
      <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border bg-hover text-muted">{icon}</div>
      <div className="min-w-0 flex-1">
        <h2 className="text-sm font-semibold text-foreground">{title}</h2>
        <p className="mt-0.5 text-xs text-subtle">{children}</p>
      </div>
      <span className="shrink-0 text-xs text-muted">With the step {used}</span>
    </div>
  );
}

export default function Integrations() {
  return (
    <Page title="Integrations" description="What AgentFlow works with.">
      <Block><ClaudeCode /></Block>
      <Block>
        <Service icon={<MessageCircleQuestionMark className="size-4" />} title="Claude API" used="LLM">
          Save a key in the secrets of a project, in the settings of one of its pipelines, then choose it in the step. Without
          one, the step uses the key or the sign-in of this computer. It is billed apart from a claude.ai plan.
        </Service>
        <Service icon={<Globe className="size-4" />} title="Any service with an API or a webhook" used="HTTP Request">
          Its keys stay in the secrets of the project. A project can block an address, or have it confirmed, with a rule
          such as <span className="font-mono">POST https://example.com/*</span>.
        </Service>
      </Block>
    </Page>
  );
}
