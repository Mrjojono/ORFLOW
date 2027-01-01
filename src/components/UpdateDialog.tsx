import { useEffect, useState } from "react";
import { Download } from "lucide-react";
import { useUpdateStore } from "../stores/updateStore";
import { Button } from "./ui/button";
import { Dialog, DialogBody } from "./ui/dialog";
import { ErrorBox, Hint } from "./ui/field";

/** What the author wrote about the new version. It comes from the network: drawn as any text of someone else. */
function Notes({ text }: { text: string }) {
  const [html, setHtml] = useState("");
  useEffect(() => {
    let shown = true;
    import("../lib/markdown").then((m) => shown && setHtml(m.renderMarkdown(text)));
    return () => {
      shown = false;
    };
  }, [text]);
  return <div className="prose markdown-preview text-sm break-words" dangerouslySetInnerHTML={{ __html: html }} />;
}

/** What is new, and the only place from which a version is installed. */
export default function UpdateDialog() {
  const { found, step, percent, error, open, setOpen, install } = useUpdateStore();
  if (!found) return null;
  const working = step === "downloading" || step === "installing";
  const label = {
    idle: "Download and install",
    checking: "Download and install",
    downloading: percent === null ? "Downloading..." : `Downloading ${percent}%`,
    installing: "Installing...",
    installed: "Restart",
  }[step];

  return (
    <Dialog
      open={open}
      onClose={() => setOpen(false)}
      icon={<Download />}
      title={`AgentFlow ${found.version}`}
      description={step === "installed" ? "Installed. It is used after a restart." : "A new version is available"}
      footer={
        <>
          <Button variant="ghost" onClick={() => setOpen(false)}>{working ? "Hide" : "Later"}</Button>
          <Button variant="primary" onClick={() => void install()} disabled={step !== "idle" && step !== "installed"}>{label}</Button>
        </>
      }
    >
      <DialogBody className="flex flex-col gap-4">
        {found.notes ? <Notes text={found.notes} /> : <p className="text-sm text-muted">Its author did not say what changes.</p>}
        {error && <ErrorBox>{error}</ErrorBox>}
        <Hint>The app restarts at the end. You are asked first if a run is in progress.</Hint>
      </DialogBody>
    </Dialog>
  );
}
