# Changelog

All notable changes to Worknest will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Versions up to 0.2.2 are those of the original project, [jadessoriano/agent-flow](https://github.com/jadessoriano/agent-flow). This project goes on from there.

## [0.3.0-beta.2] - 2027-01-01

### Before you install it

- This is a beta. It was tried on Linux, with a stand-in for Claude Code and for the model services: tell us what happens with the real ones
- Nobody has tried the Windows and macOS packages. They are not signed with a paid certificate, so both systems warn before the first start. On Windows, commands need `bash`, for instance the one of Git

### Which file

| System | File |
|---|---|
| Debian, Ubuntu | `_amd64.deb` |
| Other Linux | `_amd64.AppImage` |
| Windows 10 and 11 | `_x64-setup.exe` |
| macOS on Apple silicon | `_aarch64.dmg` |

The other files are for the updates of the app.

### Changed

- AgentFlow is now called **Worknest**. Your workflows, history, settings and secrets stay where they are
- From 0.3.0-beta.1: on Debian and Ubuntu, the new package replaces the old one, and the app may have to be opened by hand after this update. On Windows, the old one stays next to it: remove AgentFlow from the settings of Windows

### Fixed

- Started from a terminal, the AppImage opens the project of the current folder, as the other packages do

## [0.3.0-beta.1] - 2027-01-01

First version of this project. It has its own identity: it is installed next to the original app, and does not take over its history nor its settings. Workflows are files of your projects, so they are still there; older ones are converted when you open them, after a few questions.

### Before you install it

- This is a beta. It was tried on Linux, with a stand-in for Claude Code and for the model services: tell us what happens with the real ones
- Nobody has tried the Windows and macOS packages. They are not signed with a paid certificate, so both systems warn before the first start. On Windows, commands need `bash`, for instance the one of Git

### Added

- **Steps**: LLM, HTTP Request, Condition, Merge and Wait; explicit Git operations that show what will change; loops that run several items at once or as long as a condition is true; values given to and returned by sub-pipelines; comments and time limits on approvals
- **Triggers**: start at a set time, every few hours or minutes, or when files change, once you allow it on your computer
- **Runs**: several at once in several projects, pause, a single step or a part of a workflow, test data kept in the workflow, resume after a cancellation or a crash
- **Monitor**: what runs in all projects, questions waiting for you, and each agent at work with its task, its tools and its log; stop one step or start it over without touching the others
- **Projects**: a page for each one, with its instructions and documents for AI steps, its secrets, rules, budget, tasks, user feedback and activity
- **History**: search in all the runs, show any of them on its canvas, compare two, run again from one of their steps, see the files that changed
- **Costs**: by project, workflow and model, and budgets that warn at 80% and 100%
- **Model services**: Ollama, LM Studio, Mistral, OpenAI, OpenRouter and any other that speaks the protocol of OpenAI, tested for free from Integrations
- **Updates**: a new version is announced in the sidebar, and installed only when you ask. Its signature is checked, and you are asked before it stops a run

### Changed

- New interface: a sidebar with the studio, the monitor, the projects, the history and the integrations; panels you can resize; a command palette (`Ctrl+K`); compact steps
- A link without a condition now means "after a success". You are asked what to do with those of older files
- Settings of a step are applied as you type, and undone with `Ctrl+Z`
- Workflows with hundreds of steps stay fluid

### Fixed

- Work lost when renaming a workflow, changing project, closing the app, or when another program changed the file
- Steps of a loop or a parallel group that ran twice, failures shown as successes, costs counted twice
- Programs still running after a cancellation, a time limit or the end of the app

### Security

- A project you open can run nothing until you trust it
- Commands such as `git push` or `rm -r` ask first, with rules you can change for each project
- Secrets are kept in the keychain of the system and hidden from logs, results and the history
- Data given to a script is never read as code

## [0.2.2] - 2026-02-22

### Added

- **Undo/redo for node drags** — Ctrl+Z reverts node position changes; undo snapshots captured on drag start and auto-layout
- **Undo/redo for auto-layout** — auto-layout now pushes an undo snapshot before rearranging nodes
- **Latest button in Run Output** — always-visible button scrolls to, expands, and highlights the most recent node with results
- **Memory bounds test suite** — 10 automated tests verify undo stack, run history, log caps, and output stripping hold under stress

### Fixed

- **Run state leaking across pipelines** — Canvas and LiveLog now check `runState.pipeline_name` matches current pipeline before showing results
- **React hooks ordering crash** — moved `useMemo` above early return in LiveLog to prevent "rendered more hooks than previous render" error
- **Undo not restoring node positions** — undo/redo now writes restored positions back to layout cache instead of reading stale cached positions

### Performance

- **Layout cache in-memory caching** — `getCachedLayout` no longer re-parses the entire localStorage JSON on every call; reads from an in-memory cache updated on write
- **Eliminated duplicate cache reads** — Canvas sync effect reuses cached positions from useMemo instead of re-reading layout cache
- **MiniMap color map extracted** — static module-level constant and stable function reference; no per-node allocation per render
- **Run history output stripping** — `stripForHistory()` removes node output strings before storing in history (metadata preserved)
- **Run history cap reduced** — in-memory history capped at 10 (down from 50); DB already persists full history

### Changed

- Removed auto-scroll from LiveLog — replaced with manual "Latest" button (better UX for reviewing completed runs)
- Removed light theme option from Settings (dark-only for now)

## [0.2.1] - 2026-02-22

### Added

- **Per-node model selection** — choose Claude model per node (Opus, Sonnet, Haiku) in the node config panel
- **Output caching** — skip re-execution of nodes whose instructions haven't changed since last successful run
- **Budget limits** — set a max cost per pipeline run; execution halts when the budget is exceeded
- **Cost estimates** — pre-run cost estimation based on historical per-node averages
- **Node output data passing** — reference upstream node output with `{output.NODE_ID}` substitution in downstream instructions
- **Conditional edges** — visual edge labels and configuration for success/failure branching
- **Pipeline settings panel** — configure pipeline-level variables, description, budget, and shared session settings
- **Input prompt modal** — prompt for pipeline inputs with validation before execution

### Performance

- **Database indexes** — added 4 indexes on `run_steps` and `runs` tables for O(log n) lookups on cached steps, costs, and run history
- **WAL mode** — enabled SQLite write-ahead logging with `PRAGMA synchronous=NORMAL` for concurrent read/write
- **Consolidated DB writes** — replaced 4 sequential INSERT/UPDATE calls per node with a single `insert_complete_run_step` call
- **Consolidated usage stats query** — merged 4 scalar queries into 1 with SQL subselects
- **Watch channel cancellation** — replaced 250ms mutex polling with `tokio::sync::watch` channel for zero-cost event-driven cancellation
- **IPC log batching** — buffered stdout/stderr lines and flush every 50ms as `node-log-batch` events instead of per-line IPC
- **Log array optimization** — `push()` instead of spread for per-node log arrays in Zustand store
- **Canvas useMemo simplification** — removed 3 intermediate `useMemo` hooks; compute status/cost/duration directly from `runState` in useEffect
- **NodeRow memoization** — wrapped `NodeRow` with `React.memo` and custom comparator to prevent sibling re-renders
- **Log truncation** — only render last 200 log lines with "N earlier lines hidden" indicator
- **Stable callbacks** — `useCallback` for `toggleExpanded` with `nodeId` prop to preserve `React.memo` benefits
- **BaseNode memoization** — wrapped `BaseNode` with `React.memo` for canvas node render optimization
- **JoinSet for parallel results** — `tokio::task::JoinSet` processes parallel child results in completion order instead of spawn order

### Changed

- Updated app icons
- Improved theme and styling (expanded globals.css with custom properties)
- Enhanced pipeline selector with better UX

## [0.2.0] - 2026-02-21

### Added

- **Pipeline validation** — cycle detection and sub-pipeline reference checks before run
- **Copy/paste nodes** — Ctrl+C/V support on the canvas
- **Desktop notifications** — notify on run completion and approval gates when app is backgrounded
- **Starter templates** — 5 pipeline templates to get started quickly
- **Run history filtering** — filter by status, pipeline, and date
- **Expandable node output** — view full node output in LiveLog panel
- **Onboarding flow** — guided setup for new projects without `.claude/` directory
- **Pipeline diff review** — review changes before saving
- **Comment nodes** — non-executable sticky notes on the canvas
- **Export run reports** — export run history as markdown
- **Light/dark theme toggle** — theme switcher with CSS custom properties
- **Secret variables** — OS keychain integration via `secret.KEY_NAME` syntax
- **Auto-updater** — in-app update banner with signed builds
- **Node output passing** — reference upstream output with `{output.NODE_ID}` substitution
- **Pipeline-agent namespace** — `_pipeline--` prefix prevents naming collisions with manual agents
- **Self-reference protection** — prevents infinite loops from pipeline nodes referencing their own agent
- **Agent origin tracking** — UI badges distinguish pipeline-generated vs manual agents
- **Pipeline rename cleanup** — atomic rename of both JSON and markdown files

### Fixed

- Tauri dev rebuild loop caused by CLAUDE.md files in watched directories
- Updater error spam in development mode
- Welcome screen flash on startup (loading state race condition)
- Updater endpoint URL pointing to wrong repository
- Secrets not injected during resume-from-failure runs

### Changed

- Version bump from 0.1.0 to 0.2.0
- Release workflow now includes signing keys, updater artifacts, and `latest.json` generation

## [0.1.0] - 2026-02-21

### Added

- **Visual Pipeline Builder** — drag-and-drop canvas for designing Claude Code agent pipelines using React Flow
- **Node types** — AI Task, Shell, Git, Parallel, Approval Gate, Sub-Pipeline with color-coded visual styling
- **Pipeline execution engine** — run pipelines with real-time status updates, cancellation support, and retry policies
- **Resume from failure** — re-run failed pipelines from the point of failure with original inputs preserved
- **Token cost tracking** — per-node and per-run cost estimation with USD display on canvas nodes and in run history
- **Cost dashboard** — aggregate usage stats: total cost, top pipelines by cost, top node executions, recent runs
- **Run history** — in-memory and SQLite-persisted run history with deduplication
- **Agent library** — browse, search, and manage Claude Code agent markdown files from `.claude/agents/`
- **Project manager** — open/switch between project directories with file system watcher for live reload
- **Settings panel** — configure Claude CLI path with auto-detection, model selection
- **Error logging system** — persistent file logging (Rust `tauri-plugin-log`), in-app error log viewer with Session/Log File tabs
- **Error reporting** — copy errors to clipboard, copy full log, open pre-filled GitHub issue from error panel
- **Toast notifications** — auto-dismissing toast stack replacing all browser `alert()` calls
- **Execution duration display** — node and pipeline durations shown in LiveLog, RunHistory, Canvas nodes, and Cost Dashboard
- **Error boundary** — React error boundary with crash recovery UI wrapping all panel content
- **Global error handling** — unhandled rejection and uncaught error capture in main entry point
- **Keyboard shortcuts** — configurable shortcuts for common actions
- **Auto-layout** — dagre-based automatic node positioning with layout caching
- **Dark theme** — zinc/violet dark UI built with Tailwind CSS v4
