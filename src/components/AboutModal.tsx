import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Workflow } from "lucide-react";
import { Dialog, DialogBody } from "./ui/dialog";

const SHORTCUTS = [
  ["Ctrl+S", "Save pipeline"],
  ["Ctrl+Z", "Undo"],
  ["Ctrl+Shift+Z", "Redo"],
  ["Ctrl+C, Ctrl+V", "Copy and paste the selected nodes"],
  ["Ctrl+A", "Select all nodes"],
  ["Ctrl+Click, Shift+Drag", "Select several nodes"],
  ["Enter", "Settings of the focused node"],
  ["Arrows", "Move the selected nodes"],
  ["Space", "Zoom to fit"],
  ["Delete", "Remove what is selected"],
  ["Escape", "Deselect"],
];

interface AboutModalProps {
  open: boolean;
  onClose: () => void;
}

export default function AboutModal({ open, onClose }: AboutModalProps) {
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then(setVersion, () => {});
  }, []);

  return (
    <Dialog open={open} onClose={onClose} icon={<Workflow />} title="About AgentFlow" className="max-w-xl">
      <DialogBody className="flex flex-col gap-6 text-sm">
        {/* What is AgentFlow */}
        <section>
          <h3 className="mb-2 text-sm font-semibold text-foreground">
            What is AgentFlow?
          </h3>
          <p className="text-muted">
            AgentFlow is a desktop application for visually creating, managing,
            and running Claude Code agent pipelines. It provides a drag-and-drop
            canvas for building multi-step workflows from agents and commands,
            all stored as standard files in your project's git repository.
          </p>
        </section>

        {/* Features */}
        <section>
          <h3 className="mb-2 text-sm font-semibold text-foreground">
            Features
          </h3>
          <ul className="flex list-disc flex-col gap-1.5 pl-4 text-muted marker:text-subtle">
            <li>
              <strong className="font-medium text-foreground">Visual Pipeline Builder</strong>{" "}
              — Drag-and-drop nodes onto a canvas to chain AI tasks, shell
              commands, git operations, parallel groups, approval gates, and
              sub-pipelines.
            </li>
            <li>
              <strong className="font-medium text-foreground">Sub-Pipeline Composition</strong>{" "}
              — Nest pipelines inside each other for modular, reusable
              workflows with circular-reference protection.
            </li>
            <li>
              <strong className="font-medium text-foreground">Agent Management</strong>{" "}
              — Browse, create, edit, and delete{" "}
              <code className="rounded-sm bg-hover px-1 py-0.5 text-xs text-secondary">.claude/agents/*.md</code>{" "}
              files with a built-in Markdown editor and live preview.
            </li>
            <li>
              <strong className="font-medium text-foreground">MCP Tool Validation</strong>{" "}
              — Declare required MCP servers per node. Pipelines fail
              immediately if tools are missing — zero tokens wasted.
            </li>
            <li>
              <strong className="font-medium text-foreground">Cost Estimation & Tracking</strong>{" "}
              — See estimated costs before running and real-time per-node
              cost breakdown during execution.
            </li>
            <li>
              <strong className="font-medium text-foreground">Resume from Failure</strong>{" "}
              — When a pipeline fails, resume from where it left off with
              all prior context and inputs preserved.
            </li>
            <li>
              <strong className="font-medium text-foreground">Run History</strong>{" "}
              — Every pipeline run is persisted locally. Review past results,
              costs, and re-run from history.
            </li>
            <li>
              <strong className="font-medium text-foreground">Git-Native Storage</strong>{" "}
              — Agents and pipelines are plain files in your repo. Share them
              with your team via normal git push/pull.
            </li>
            <li>
              <strong className="font-medium text-foreground">Smart CLI Detection</strong>{" "}
              — Auto-detects Claude Code CLI across nvm, bun, Homebrew,
              Claude Desktop, snap, and system paths.
            </li>
            <li>
              <strong className="font-medium text-foreground">Simple & Advanced Modes</strong>{" "}
              — Simple Mode offers friendly labels and form-based config for
              beginners. Advanced Mode unlocks variable syntax, loops, and
              parallel execution.
            </li>
            <li>
              <strong className="font-medium text-foreground">Template Gallery</strong>{" "}
              — Start from pre-built templates for common workflows like code
              review, bug fixing, testing, and documentation generation.
            </li>
            <li>
              <strong className="font-medium text-foreground">Guided Setup</strong>{" "}
              — First-run wizard detects your Claude CLI, checks
              authentication, and sets up your project automatically.
            </li>
            <li>
              <strong className="font-medium text-foreground">Multi-Project Support</strong>{" "}
              — Open any project directory. Recent projects are remembered for
              quick switching.
            </li>
            <li>
              <strong className="font-medium text-foreground">Auto-Generated Agents</strong>{" "}
              — Pipelines auto-generate compatible{" "}
              <code className="rounded-sm bg-hover px-1 py-0.5 text-xs text-secondary">.md</code>{" "}
              files so Claude Code works without this app.
            </li>
          </ul>
        </section>

        {/* Privacy & Security */}
        <section>
          <h3 className="mb-2 text-sm font-semibold text-foreground">
            Privacy & Security
          </h3>
          <ul className="flex list-disc flex-col gap-1.5 pl-4 text-muted marker:text-subtle">
            <li>
              <strong className="font-medium text-foreground">No data collection.</strong>{" "}
              AgentFlow does not collect, transmit, or store any telemetry,
              analytics, or usage data. By itself, it only asks GitHub once a day
              whether there is a new version, which you can turn off in the settings.
            </li>
            <li>
              <strong className="font-medium text-foreground">Not an AI/LLM.</strong>{" "}
              This app is a management layer only. It reads and writes local
              files, and when you run a pipeline, it spawns your local Claude
              Code CLI as a child process. The app itself contains no AI model.
            </li>
            <li>
              <strong className="font-medium text-foreground">Fully local.</strong>{" "}
              All data stays on your machine. Settings are stored in your OS
              app data directory. Agents and pipelines live in your git repo.
            </li>
            <li>
              <strong className="font-medium text-foreground">Open file formats.</strong>{" "}
              Agents are Markdown files. Pipelines are JSON files. No
              proprietary formats or lock-in.
            </li>
          </ul>
        </section>

        {/* How it works */}
        <section>
          <h3 className="mb-2 text-sm font-semibold text-foreground">
            How It Works
          </h3>
          <p className="text-muted">
            AgentFlow sits between you and your existing Claude Code setup. When
            you run a pipeline, it validates MCP tool requirements, estimates
            costs, then executes each step by either spawning the{" "}
            <code className="rounded-sm bg-hover px-1 py-0.5 text-xs text-secondary">claude</code>{" "}
            CLI (for AI tasks) or running shell commands directly. Sub-pipelines
            are resolved and executed inline with circular-reference protection.
            Your authentication, MCP servers, skills, and configuration are all
            handled by Claude Code — AgentFlow just orchestrates the sequence.
          </p>
        </section>

        {/* Keyboard shortcuts */}
        <section>
          <h3 className="mb-2 text-sm font-semibold text-foreground">
            Keyboard Shortcuts
          </h3>
          <dl className="grid grid-cols-2 gap-x-6 gap-y-1.5 text-xs text-muted">
            {SHORTCUTS.map(([keys, action]) => (
              <div key={keys} className="flex items-center justify-between gap-2">
                <dt>{action}</dt>
                <dd>
                  <kbd className="rounded-sm border border-border bg-field px-1.5 py-0.5 font-sans text-2xs text-secondary">{keys}</kbd>
                </dd>
              </div>
            ))}
          </dl>
        </section>

        {/* Version */}
        <div className="flex flex-col gap-1 border-t border-border-subtle pt-4 text-xs text-subtle">
          <p>AgentFlow {version} — Built with Tauri, React, and TypeScript</p>
          <p>
            An independent fork of jadessoriano/agent-flow. Copyright (c) 2026 Jade Soriano.
            MIT License: the whole text comes with the app.
          </p>
        </div>
      </DialogBody>
    </Dialog>
  );
}
