# AgentFlow

Visual pipeline builder and runner for Claude Code agents.

## Project Structure

```
agent-flow/
├── src/                    # React frontend (TypeScript)
│   ├── components/
│   │   ├── canvas/         # React Flow canvas, BaseNode, NodeIcons, NodeConfig
│   │   ├── panels/         # SidePanel, LiveLog, RunHistory, CostDashboard, ErrorLog, AgentLibrary, Settings
│   │   ├── ui/             # Shared controls: Button, Field, Input, Select, Dialog, Sheet, Menu, Status...
│   │   ├── topbar/         # TopBar, PipelineSelector
│   │   ├── bottombar/      # BottomBar
│   │   ├── Toast.tsx       # Toast notification stack
│   │   ├── ErrorBoundary.tsx
│   │   └── WelcomeScreen.tsx
│   ├── stores/             # Zustand state management
│   │   ├── pipelineStore.ts
│   │   ├── runStore.ts
│   │   ├── agentStore.ts
│   │   ├── projectStore.ts
│   │   ├── settingsStore.ts
│   │   ├── uiStore.ts
│   │   └── errorLogStore.ts
│   ├── types/              # TypeScript type definitions
│   ├── lib/                # Utilities (tauri.ts, format.ts, errorReporter.ts, autoLayout.ts)
│   └── hooks/              # Custom React hooks
├── src-tauri/              # Rust backend (Tauri v2)
│   └── src/
│       ├── lib.rs          # Plugin registration, command handlers
│       ├── main.rs         # Entry point
│       ├── executor.rs     # Run commands (start, resume, cancel, approvals) and run state
│       ├── runner.rs       # Runs the steps: scheduling, groups, sub-pipelines, sessions, costs
│       ├── graph.rs        # Execution order, link conditions, retry links (no I/O)
│       ├── process.rs      # Child processes: output, timeout, cancel, whole-tree kill
│       ├── files.rs        # Atomic writes and backups
│       ├── shell.rs        # Gives data to bash scripts without turning it into code
│       ├── policy.rs       # Allowed, to confirm, blocked
│       ├── secrets.rs      # System keychain, hiding values
│       ├── text.rs         # UTF-8-safe cuts: never slice a string by bytes
│       ├── pipeline_engine.rs  # Pipeline CRUD, agent markdown generation
│       ├── db.rs           # SQLite persistence (runs, costs, usage stats)
│       ├── agent_manager.rs    # Agent file management
│       ├── project_manager.rs  # Open projects, trust, limits on paths
│       ├── git_watcher.rs  # File system watcher for live reload
│       ├── settings.rs     # App settings, CLI detection
│       └── error_log.rs    # Log file reading/export commands
└── docs/plans/             # Design documents
```

## Tech Stack

- **Frontend**: React 19, TypeScript, Tailwind CSS v4, Zustand, React Flow (@xyflow/react)
- **Backend**: Rust, Tauri v2, SQLite (sqlx), tokio
- **Build**: Vite 7, tauri-cli

## Key Patterns

- **Tauri IPC**: Frontend calls Rust via `invoke()` from `@tauri-apps/api/core`. Backend exposes `#[tauri::command]` functions.
- **State management**: Zustand stores with actions that call Tauri commands. No Redux.
- **Error handling**: Use `logError()` / `logWarning()` from `src/lib/errorReporter.ts` + `addToast()` from `uiStore`. Never use `alert()` or `confirm()`: Tauri makes `confirm()` async, so it is always truthy. Ask with `useUIStore.getState().ask()`.
- **Saving**: every pipeline write goes through `save_pipeline` (Rust), other files through `files::write_atomic`. Side panels declare unapplied edits with `useDraft`.
- **Links**: no condition means `success`; `failure` and `always` are explicit. A step waits for all its entries. Children of loop/parallel only run through their group.
- **Data in scripts**: never paste a value into a command. `shell::prepare` turns `{output.x}` into an environment variable; anything new a script can refer to goes through `runner::references`.
- **Secrets**: `secrets.rs` only. Values go to a step's environment, never to a text, and every output passes through `Secrets::hide`.
- **Projects**: a command that takes a path starts with `project_manager::check`, `check_file` or `check_trusted` (to run anything). The window has no right on files: go through Rust.
- **Rules**: `policy.rs` decides if a command runs, asks or is blocked. Claude gets the same rules through `claude_args`.
- **Starting a run**: only through `requestRun()` (`src/lib/requestRun.ts`).
- **Markdown**: only through `renderMarkdown()` (`src/lib/markdown.ts`).
- **Processes**: always start them with `process::run`, so cancelling and quitting stop everything they started.
- **Claude sessions**: resumed by id, only when `shared_session` is on. Never use `--continue`.
- **Approvals**: several can wait at once, each identified by `request_id`.
- **Styling**: Tailwind utility classes on the tokens of `src/styles/globals.css` (`bg-surface`, `text-muted`, `border-border`...). The default Tailwind palette is removed: `zinc-800` or `violet-500` do nothing. Flat colours only: no gradient, no glow, no violet. One orange `primary` per area, everything else neutral; status colours only on an icon, a dot or a short text.
- **Controls**: only through `src/components/ui/` (Radix behaviour, shadcn/ui way of writing): no native `<select>`, checkbox or bare `<button>` with its own colours. Icons come from `lucide-react`. No Radix component inside a canvas node.
- **Pipeline data**: JSON files in `.claude/pipelines/`. Agent markdown in `.claude/agents/`. Both are git-trackable.

## Development

```bash
npm install              # Install frontend dependencies
npm run tauri dev        # Start dev server with hot reload
npm run tauri build      # Production build
npx tsc --noEmit         # Type-check frontend
cd src-tauri && cargo check  # Type-check backend
npm run test:keychain    # Secrets against a real, temporary keychain (Linux)
```

## Node Types

All node types are defined in `src/types/pipeline.ts` (`NODE_TYPE_META`):

- **ai-task** — Run a prompt with Claude CLI
- **shell** — Execute a shell command
- **git** — Git operations
- **parallel** — Run children simultaneously
- **loop** — Iterate over items, running children per item (supports `$LOOP_ITEM`, `$LOOP_INDEX`, `$LOOP_COUNT`)
- **approval-gate** — Pause for manual approval
- **sub-pipeline** — Reference another pipeline
- **comment** — Annotation node (no execution)

## Canvas Features

- **Edge routing**: Backward edges and edges blocked by intermediate nodes are auto-rerouted via lane assignment (`computeRouteOffsets` in `Canvas.tsx`)
- **Synthetic edges**: Loop/parallel parent→child connections are auto-generated dashed edges. Handle selection is position-aware (closest pair of left/right handles)
- **Hover focus**: Hovering a node highlights it + parent + children + siblings + direct edge neighbors; all other nodes/edges dim. Uses `af-dimmed`/`af-highlighted` CSS classes
- **Handle styling**: Connected handles (`af-handle-connected`), unconnected (`af-handle-subtle`), and group child handles (`af-handle-child`) have distinct visual states defined in `globals.css`

## Conventions

- Node types are defined in `src/types/pipeline.ts` (`NODE_TYPE_META`)
- All Tauri command wrappers live in `src/lib/tauri.ts`
- Duration formatting uses `formatDuration()` / `formatMs()` from `src/lib/format.ts`
- Cost formatting: `$X.XX` for >= $0.01, `$X.XXXX` for < $0.01
