import { useState } from "react";
import { saveProvider } from "../../lib/tauri";
import type { Provider } from "../../types/provider";
import { Button } from "../ui/button";
import { ConfirmDelete } from "../ui/confirm-delete";
import { Dialog, DialogBody } from "../ui/dialog";
import { ErrorBox, Field } from "../ui/field";
import { Input } from "../ui/input";
import { Select } from "../ui/select";

/** Services whose address is known. */
const KNOWN = [
  { name: "Ollama", address: "http://localhost:11434/v1" },
  { name: "LM Studio", address: "http://localhost:1234/v1" },
  { name: "Mistral", address: "https://api.mistral.ai/v1" },
  { name: "OpenAI", address: "https://api.openai.com/v1" },
  { name: "OpenRouter", address: "https://openrouter.ai/api/v1" },
];

interface ProviderDialogProps {
  /** Without one: a new service. */
  provider?: Provider;
  onClose: () => void;
  onSaved: (id: string) => void;
  onRemove: () => void;
}

/** What is needed to ask a service. A key goes straight to the keychain, and never comes back here. */
export default function ProviderDialog({ provider, onClose, onSaved, onRemove }: ProviderDialogProps) {
  const isClaude = provider?.address === null;
  const [name, setName] = useState(provider?.name ?? "");
  const [address, setAddress] = useState(provider?.address ?? "");
  const [key, setKey] = useState("");
  const [forget, setForget] = useState(false);
  const [asking, setAsking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState("");

  const save = async () => {
    setSaving(true);
    setProblem("");
    try {
      onSaved(await saveProvider({ id: provider?.id, name, address, key: key.trim() || (forget ? "" : undefined) }));
    } catch (e) {
      setProblem(String(e));
      setSaving(false);
    }
  };

  const known = KNOWN.find((k) => k.name === name && k.address === address)?.name ?? "";
  const hasKey = !!provider?.has_key && !forget;
  return (
    <Dialog
      open
      onClose={onClose}
      closeOnOutsideClick={false}
      title={provider ? provider.name : "Add a service"}
      description={isClaude ? "For the LLM steps of every project that do not choose their own key." : "A service that speaks the protocol of OpenAI, on this computer or online."}
      footer={
        <>
          {provider && !isClaude && <ConfirmDelete label="Remove" question="Remove it with its key?" asking={asking} onAsk={setAsking} onConfirm={onRemove} />}
          {!asking && (
            <>
              <Button variant="ghost" onClick={onClose}>Cancel</Button>
              <Button type="submit" form="provider" variant="primary" disabled={saving || (!isClaude && (!name.trim() || !address.trim()))}>{saving ? "Saving…" : "Save and test"}</Button>
            </>
          )}
        </>
      }
    >
      <DialogBody>
        <form id="provider" className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void save(); }}>
          {!provider && (
            <Field label="Service">
              {(id) => (
                <Select
                  id={id}
                  value={known}
                  onValueChange={(v) => {
                    const chosen = KNOWN.find((k) => k.name === v);
                    setName(chosen?.name ?? "");
                    setAddress(chosen?.address ?? "");
                  }}
                  options={[{ value: "", label: "Another one" }, ...KNOWN.map((k) => ({ value: k.name, label: k.name }))]}
                />
              )}
            </Field>
          )}
          {!isClaude && (
            <>
              <Field label="Name">{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}</Field>
              <Field label="Address" hint="Where its API starts: most end with /v1">
                {(id) => <Input id={id} value={address} onChange={(e) => setAddress(e.target.value)} placeholder="https://example.com/v1" className="font-mono text-xs" />}
              </Field>
            </>
          )}
          <Field
            label="Key"
            hint={isClaude ? "Without one, the key or the sign-in of this computer is used." : "Kept in the keychain of your system. A service on this computer often needs none."}
            action={hasKey && <Button type="button" variant="ghost" size="xs" onClick={() => { setForget(true); setKey(""); }}>Remove the key</Button>}
          >
            {(id) => <Input id={id} type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={hasKey ? "Saved. Type another one to replace it" : "None"} />}
          </Field>
          {problem && <ErrorBox>{problem}</ErrorBox>}
        </form>
      </DialogBody>
    </Dialog>
  );
}
