import { useEffect, useState, type ReactNode } from "react";
import { Check, Globe, MessageCircleQuestionMark, Plus, Server, Sparkles, TriangleAlert } from "lucide-react";
import { useProviderStore } from "../../stores/providerStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { addToast } from "../../lib/errorReporter";
import { removeProvider, testProvider, testRuntime, turnIntegration } from "../../lib/tauri";
import type { Provider, Runtime } from "../../types/provider";
import { Button } from "../ui/button";
import { ErrorBox, Field } from "../ui/field";
import { Input } from "../ui/input";
import { Block, Page } from "../ui/page";
import ProviderDialog from "./ProviderDialog";

/** What a test found. `null`: in progress. */
type Result = { ok: boolean; text: string } | null;

const load = () => useProviderStore.getState().load();

async function turn(id: string, on: boolean) {
  await turnIntegration(id, on).catch((e) => addToast(String(e)));
  await load();
}

function Line({ icon, title, on = true, actions, children }: { icon: ReactNode; title: string; on?: boolean; actions?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-start gap-3">
      <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border bg-hover text-muted [&_svg]:size-4">{icon}</div>
      <div className="min-w-0 flex-1">
        <h3 className="text-sm font-semibold text-foreground">
          {title}
          {!on && <span className="ml-2 text-xs font-normal text-subtle">Turned off</span>}
        </h3>
        <div className="mt-0.5 text-xs text-subtle">{children}</div>
      </div>
      {actions && <div className="flex shrink-0 items-center gap-1">{actions}</div>}
    </div>
  );
}

function Outcome({ result }: { result: Result | undefined }) {
  if (result === undefined) return null;
  return (
    <p role="status" className="mt-2 flex items-start gap-2 text-xs text-muted">
      {result && (result.ok ? <Check className="mt-0.5 size-3.5 shrink-0 text-success" /> : <TriangleAlert className="mt-0.5 size-3.5 shrink-0 text-warning" />)}
      <span className="min-w-0 break-words">{result ? result.text : "Testing…"}</span>
    </p>
  );
}

const Turn = ({ id, name, on }: { id: string; name: string; on: boolean }) => (
  <Button type="button" variant="ghost" size="sm" aria-label={`Turn ${on ? "off" : "on"} ${name}`} onClick={() => void turn(id, !on)}>{on ? "Turn off" : "Turn on"}</Button>
);

function Agent({ runtime }: { runtime: Runtime }) {
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.updateSettings);
  const detectCli = useSettingsStore((s) => s.detectCli);
  const saved = settings.claude_cli_path ?? "";
  const [path, setPath] = useState(saved);
  const [result, setResult] = useState<Result>();
  useEffect(() => setPath(saved), [saved]);

  const test = async () => {
    setResult(null);
    try {
      const { version, signed_in } = await testRuntime(runtime.id);
      const access = {
        yes: "signed in",
        no: `but nobody is signed in. In a terminal: ${runtime.how_to_sign_in}`,
        unknown: "it does not say if someone is signed in",
      }[signed_in];
      setResult({ ok: signed_in !== "no", text: `Version ${version}, ${access}` });
    } catch (e) {
      setResult({ ok: false, text: String(e) });
    }
  };
  const save = async () => {
    try {
      await updateSettings({ ...settings, claude_cli_path: path.trim() || null });
      await test();
    } catch (e) {
      addToast(`Save failed: ${e}`);
    }
  };
  const detect = async () => {
    setResult(null);
    try {
      if (await detectCli()) await test();
      else setResult({ ok: false, text: `${runtime.name} was not found. Install it with: ${runtime.how_to_install}` });
    } catch (e) {
      setResult({ ok: false, text: String(e) });
    }
  };

  return (
    <form className="px-4 py-4" onSubmit={(e) => { e.preventDefault(); void save(); }}>
      <Line
        icon={<Sparkles />}
        title={runtime.name}
        on={runtime.on}
        actions={
          <>
            <Button type="button" variant="ghost" size="sm" aria-label={`Test ${runtime.name}`} onClick={() => void test()}>Test</Button>
            <Turn {...runtime} />
          </>
        }
      >
        Does the work of the AI steps, with your own account
      </Line>
      <div className="mt-4 pl-11">
        <Field label="Path of the program">
          {(id) => (
            <div className="flex gap-2">
              <Input id={id} value={path} onChange={(e) => setPath(e.target.value)} placeholder={`/usr/bin/${runtime.program}`} className="font-mono text-xs" />
              <Button type="button" variant="outline" onClick={() => void detect()} disabled={result === null}>Detect</Button>
              <Button type="submit" disabled={path.trim() === saved}>Save</Button>
            </div>
          )}
        </Field>
        <Outcome result={result} />
      </div>
    </form>
  );
}

function Service({ provider, result, onTest, onEdit }: { provider: Provider; result: Result | undefined; onTest: () => void; onEdit: () => void }) {
  const { id, name, address, has_key, exposed, on } = provider;
  return (
    <div className="px-4 py-4">
      <Line
        icon={address === null ? <MessageCircleQuestionMark /> : <Server />}
        title={name}
        on={on}
        actions={
          <>
            <Button type="button" variant="ghost" size="sm" aria-label={`Test ${name}`} disabled={result === null} onClick={onTest}>Test</Button>
            <Button type="button" variant="ghost" size="sm" aria-label={`Edit ${name}`} onClick={onEdit}>Edit</Button>
            <Turn id={id} name={name} on={on} />
          </>
        }
      >
        {address === null ? (
          <>{has_key ? "With the key saved here" : "With the key or the sign-in of this computer"}. Billed apart from a claude.ai plan.</>
        ) : (
          <><span className="font-mono break-all">{address}</span>{has_key && ", with a key"}</>
        )}
        {exposed && <p className="mt-1 text-warning">Its key is sent without encryption: anyone on this network can read it.</p>}
        <Outcome result={result} />
      </Line>
    </div>
  );
}

export default function Integrations() {
  const { providers, runtimes, problem } = useProviderStore();
  /** What is being edited. `new`: a service to add. */
  const [edited, setEdited] = useState<Provider | "new" | null>(null);
  const [results, setResults] = useState<Record<string, Result>>({});
  useEffect(() => void load(), []);

  const test = async (id: string) => {
    const show = (result: Result) => setResults((all) => ({ ...all, [id]: result }));
    show(null);
    try {
      const count = (await testProvider(id)).length;
      show({ ok: count > 0, text: count > 0 ? `It answers, with ${count} model${count > 1 ? "s" : ""}` : "It answers, but has no model yet" });
      await load();
    } catch (e) {
      show({ ok: false, text: String(e) });
    }
  };

  return (
    <Page title="Integrations" description="What AgentFlow works with on this computer, for all projects.">
      {problem && <ErrorBox className="mb-6">{problem}</ErrorBox>}
      <Block title="Agents">{runtimes.map((r) => <Agent key={r.id} runtime={r} />)}</Block>
      <Block
        title="Models"
        action={<Button size="sm" variant="outline" onClick={() => setEdited("new")}><Plus />Add a service</Button>}
      >
        {providers.map((p) => <Service key={p.id} provider={p} result={results[p.id]} onTest={() => void test(p.id)} onEdit={() => setEdited(p)} />)}
      </Block>
      <Block title="Other services">
        <div className="px-4 py-4">
          <Line icon={<Globe />} title="Any service with an API or a webhook" actions={<span className="text-xs text-muted">With the step HTTP Request</span>}>
            Its keys stay in the secrets of the project. A project can block an address, or have it confirmed, with a rule
            such as <span className="font-mono">POST https://example.com/*</span>.
          </Line>
        </div>
      </Block>
      {edited && (
        <ProviderDialog
          provider={edited === "new" ? undefined : edited}
          onClose={() => setEdited(null)}
          onSaved={(id) => { setEdited(null); void load(); void test(id); }}
          onRemove={async () => {
            await removeProvider((edited as Provider).id).catch((e) => addToast(String(e)));
            setEdited(null);
            await load();
          }}
        />
      )}
    </Page>
  );
}
