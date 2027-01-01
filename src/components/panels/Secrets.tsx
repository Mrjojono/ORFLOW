import { useEffect, useState } from "react";
import { KeyRound, Plus, Trash2 } from "lucide-react";
import { addToast } from "../../lib/errorReporter";
import { deleteSecret, listSecrets, setSecret } from "../../lib/tauri";
import { useProjectStore } from "../../stores/projectStore";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { SheetSection } from "../ui/sheet";

/** The secrets of the open project, by name: a value never comes back to the window. */
export default function Secrets() {
  const path = useProjectStore((s) => s.currentProject?.path);
  const [names, setNames] = useState<string[]>([]);
  const [name, setName] = useState("");
  const [value, setValue] = useState("");

  useEffect(() => {
    if (!path) return;
    let current = true;
    listSecrets(path).then((list) => { if (current) setNames(list); }, () => {});
    return () => { current = false; };
  }, [path]);

  if (!path) return null;

  /** The list shown is what is really saved, whatever happened. */
  const change = async (action: () => Promise<void>) => {
    const done = await action().then(() => true, (e) => { addToast(String(e)); return false; });
    await listSecrets(path).then(setNames, () => {});
    return done;
  };
  const add = async () => {
    const key = name.trim();
    if (!key || !value || !(await change(() => setSecret(path, key, value)))) return;
    setName("");
    setValue("");
  };

  return (
    <SheetSection
      title="Secrets"
      description="Kept in the keychain of your system, for this project only, and never written in it. Write $secret.KEY_NAME in a step: the value is given to its command only, and hidden in the logs."
      className="gap-2"
    >
      {names.length > 0 && (
        <ul className="divide-y divide-border-subtle rounded-md border border-border bg-field">
          {names.map((key) => (
            <li key={key} className="flex items-center gap-2 py-0.5 pr-0.5 pl-2.5">
              <KeyRound className="size-3.5 shrink-0 text-subtle" />
              <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground">{key}</span>
              <span className="text-xs text-subtle">saved</span>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={`Delete the secret ${key}`}
                onClick={() => void change(() => deleteSecret(path, key))}
                className="hover:enabled:text-danger"
              >
                <Trash2 className="!size-3.5" />
              </Button>
            </li>
          ))}
        </ul>
      )}
      <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <Input aria-label="New secret name" value={name} onChange={(e) => setName(e.target.value)} placeholder="SECRET_KEY" className="w-32 shrink-0 font-mono text-xs" />
        <Input aria-label="New secret value" type="password" value={value} onChange={(e) => setValue(e.target.value)} placeholder="secret value" className="text-xs" />
        <Button type="submit" size="icon" title="Add"><Plus /></Button>
      </form>
    </SheetSection>
  );
}
