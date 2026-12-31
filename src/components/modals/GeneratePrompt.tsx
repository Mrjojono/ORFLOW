import { useState } from "react";
import type { Pipeline } from "../../types/pipeline";
import { generatePipeline } from "../../lib/tauri";
import { useSettingsStore } from "../../stores/settingsStore";
import { useProjectStore } from "../../stores/projectStore";
import { Loader, Sparkles } from "lucide-react";
import { Button } from "../ui/button";
import { Dialog, DialogBody } from "../ui/dialog";
import { ErrorBox, Hint } from "../ui/field";
import { Textarea } from "../ui/input";

interface GeneratePromptProps {
  open: boolean;
  onGenerated: (pipeline: Pipeline) => void;
  onCancel: () => void;
}

export default function GeneratePrompt({
  open,
  onGenerated,
  onCancel,
}: GeneratePromptProps) {
  const [prompt, setPrompt] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const settings = useSettingsStore((s) => s.settings);
  const currentProject = useProjectStore((s) => s.currentProject);

  const canGenerate = prompt.trim().length > 0 && !loading && !!currentProject;

  const handleGenerate = async () => {
    if (!canGenerate) return;
    setLoading(true);
    setError(null);
    try {
      if (!(await useProjectStore.getState().ensureTrusted())) return;
      const pipeline = await generatePipeline(
        prompt.trim(),
        settings.claude_cli_path || "claude",
        currentProject!.path,
      );
      setPrompt("");
      onGenerated(pipeline);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && canGenerate) {
      e.preventDefault();
      handleGenerate();
    }
  };

  return (
    <Dialog
      open={open}
      onClose={() => !loading && onCancel()}
      closeOnOutsideClick={false}
      icon={<Sparkles />}
      title="Generate Pipeline"
      description="Describe your pipeline in plain English and Claude will create it."
      footer={
        <>
          <Button
            variant="ghost"
            onClick={() => {
              if (!loading) {
                setPrompt("");
                setError(null);
                onCancel();
              }
            }}
            disabled={loading}
          >
            Cancel
          </Button>
          <Button variant="primary" onClick={handleGenerate} disabled={!canGenerate}>
            {loading ? <Loader className="animate-spin" /> : <Sparkles />}
            {loading ? "Generating..." : "Generate"}
          </Button>
        </>
      }
    >
      <DialogBody>
        <Textarea
          aria-label="Pipeline description"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          onKeyDown={handleKeyDown}
          placeholder="e.g., Lint the code with eslint, run unit tests with pytest, if tests pass deploy to staging via SSH..."
          rows={6}
          disabled={loading}
          autoFocus
        />
        <Hint className="mt-1.5">Ctrl+Enter to generate</Hint>
        {error && <ErrorBox className="mt-3">{error}</ErrorBox>}
      </DialogBody>
    </Dialog>
  );
}
