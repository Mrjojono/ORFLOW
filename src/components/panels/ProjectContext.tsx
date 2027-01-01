import { useEffect, useRef, useState } from "react";
import { FileText, FilePlus2, FileX2, Trash2 } from "lucide-react";
import { MODEL_OPTIONS } from "../../data/models";
import { addToast } from "../../lib/errorReporter";
import { useProjectStore } from "../../stores/projectStore";
import type { Brief } from "../../types/project";
import { Button } from "../ui/button";
import { ErrorBox, Field } from "../ui/field";
import { Input, Textarea } from "../ui/input";
import { Select } from "../ui/select";
import { SheetSection } from "../ui/sheet";

const PAUSE = 400;

/** A text that is saved when the user pauses, leaves the field or the page. */
function useSavedText(saved: string, save: (text: string) => void) {
  const [text, setText] = useState(saved);
  const latest = useRef({ text, saved, save });
  latest.current = { text, saved, save };
  const given = useRef(saved);
  const flush = () => {
    const { text, save } = latest.current;
    if (text === given.current) return;
    given.current = text;
    save(text);
  };
  useEffect(() => {
    // Changed elsewhere, while nothing was being typed here
    if (latest.current.text === given.current && saved !== given.current) {
      given.current = saved;
      setText(saved);
    }
  }, [saved]);
  useEffect(() => {
    const timer = setTimeout(flush, PAUSE);
    return () => clearTimeout(timer);
  }, [text]);
  useEffect(() => flush, []);
  return { value: text, onChange: (e: { target: { value: string } }) => setText(e.target.value), onBlur: flush };
}

function About({ path, about, onSave }: { path: string; about: string; onSave: (about: string) => void }) {
  return <Input aria-label={`When to read ${path}`} placeholder="When is it useful?" className="h-7 text-xs" {...useSavedText(about, onSave)} />;
}

function Instructions({ text, onSave }: { text: string; onSave: (text: string) => void }) {
  return (
    <Textarea
      aria-label="Instructions"
      rows={9}
      placeholder="e.g., This is an online shop, in TypeScript. Write in French. Never change the files of the payment folder."
      {...useSavedText(text, onSave)}
    />
  );
}

/** What AI steps are told about the project. Each change is saved at once. */
export default function ProjectContext({ path }: { path: string }) {
  const about = useProjectStore((s) => s.about);
  const loadBrief = useProjectStore((s) => s.loadBrief);
  const saveBrief = useProjectStore((s) => s.saveBrief);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    loadBrief().then(() => setError(null), (e) => setError(String(e)));
  }, [loadBrief]);

  if (error) return <div className="p-4"><ErrorBox>{error}</ErrorBox></div>;
  if (!about) return null;

  const { brief, missing, has_claude_md } = about;
  const save = (changes: Partial<Brief>) => void saveBrief(path, changes).catch((e) => addToast(String(e)));
  // From the latest list, not from the one that was on screen when the user started to type
  const change = (edit: (documents: Brief["documents"]) => Brief["documents"]) =>
    save({ documents: edit(useProjectStore.getState().about?.brief.documents ?? brief.documents) });

  const add = async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const chosen = await open({ multiple: true, defaultPath: path });
    if (chosen?.length) change((all) => [...all, ...chosen.map((file) => ({ path: file, about: "" }))]);
  };

  return (
    <>
      <SheetSection
        title="Instructions"
        description="Given to every AI step of this project, after its own. They are in the folder of the project: whoever has it can read them, so keep keys in the secrets."
      >
        <Instructions text={brief.instructions} onSave={(instructions) => save({ instructions })} />
        {has_claude_md && <p className="text-xs text-subtle">Claude Code also reads the CLAUDE.md of this project by itself. LLM steps do not.</p>}
      </SheetSection>

      <SheetSection
        title="Documents"
        description="Files of the project that help to work on it. Claude Code receives the list, and opens those it needs. An LLM step only receives them, whole, if you ask for it in the step."
        action={<Button size="sm" variant="outline" onClick={() => void add().catch((e) => addToast(String(e)))}><FilePlus2 />Add files</Button>}
      >
        {brief.documents.length === 0 ? (
          <p className="text-xs text-subtle">None yet.</p>
        ) : (
          <ul className="divide-y divide-border-subtle rounded-md border border-border">
            {brief.documents.map((d) => {
              const isMissing = missing.includes(d.path);
              const Icon = isMissing ? FileX2 : FileText;
              return (
                <li key={d.path} data-document={d.path} className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] items-center gap-2 py-1 pr-1 pl-2.5">
                  <span className="flex min-w-0 items-center gap-2 text-xs" title={d.path}>
                    <Icon className={isMissing ? "size-3.5 shrink-0 text-warning" : "size-3.5 shrink-0 text-subtle"} />
                    <span className="min-w-0 truncate font-mono text-secondary">{d.path}</span>
                    {isMissing && <span className="shrink-0 text-warning">not found</span>}
                  </span>
                  <About path={d.path} about={d.about} onSave={(text) => change((all) => all.map((x) => (x.path === d.path ? { ...x, about: text } : x)))} />
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`Remove ${d.path} from the documents`}
                    onClick={() => change((all) => all.filter((x) => x.path !== d.path))}
                    className="hover:enabled:text-danger"
                  >
                    <Trash2 className="!size-3.5" />
                  </Button>
                </li>
              );
            })}
          </ul>
        )}
      </SheetSection>

      <SheetSection title="Usual Model">
        <Field label="Model" hint="For AI steps, when neither they nor their pipeline choose one.">
          {(id) => (
            <Select
              id={id}
              value={brief.model ?? ""}
              onValueChange={(model) => save({ model: model || null })}
              options={[{ value: "", label: "The one of Claude Code, or Opus 5.6 for an LLM step" }, ...MODEL_OPTIONS]}
            />
          )}
        </Field>
      </SheetSection>
    </>
  );
}
