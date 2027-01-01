# Worknest

Visual pipeline builder and runner for Claude Code agents.

## Project Structure

```
worknest/
├── src/                    # React frontend (TypeScript)
│   ├── components/
│   │   ├── canvas/         # React Flow canvas, BaseNode, NodeIcons, NodeConfig
│   │   ├── pages/          # One per module: Monitor, Projects, HistoryPage, Integrations, SettingsPage
│   │   ├── panels/         # SidePanel (right of the canvas), Dock (below it), and what they and the pages show
│   │   ├── ui/             # Shared controls: Button, Field, Input, Select, Dialog, Sheet, Menu, Status...
│   │   ├── topbar/         # TopBar, PipelineSelector
│   │   ├── bottombar/      # BottomBar
│   │   ├── Sidebar.tsx, CommandPalette.tsx
│   │   ├── Toast.tsx       # Toast notification stack
│   │   ├── ErrorBoundary.tsx
│   │   └── WelcomeScreen.tsx
│   ├── stores/             # Zustand state management
│   │   ├── pipelineStore.ts
│   │   ├── runStore.ts
│   │   ├── agentStore.ts
│   │   ├── projectStore.ts
│   │   ├── taskStore.ts
│   │   ├── settingsStore.ts
│   │   ├── uiStore.ts
│   │   └── errorLogStore.ts
│   ├── types/              # TypeScript type definitions
│   ├── lib/                # Utilities (tauri.ts, actions.ts, format.ts, errorReporter.ts, autoLayout.ts)
│   └── hooks/              # Custom React hooks
├── src-tauri/
│   ├── core/src/           # `worknest-core`: the whole engine, without Tauri
│   │   ├── engine.rs       # Runs in progress and in line: start, resume, cancel, answer, show; `Events` trait
│   │   ├── journal.rs      # Everything that happens in a run, in `runs/<id>.jsonl`
│   │   ├── runner.rs       # Scheduling, attempts, history, sessions, costs
│   │   ├── graph.rs        # Execution order, link conditions, retry links (no I/O)
│   │   ├── models.rs       # Prices and full names of the models asked directly
│   │   ├── nodes/          # One file per kind of step, and the registry (`mod.rs`)
│   │   ├── how.rs          # How a run was asked for: cause, part, test data
│   │   ├── triggers.rs     # Pipelines that start by themselves; `schedule.rs`: when, `watch.rs`: which files changed
│   │   ├── rules.rs        # Comparisons used by conditions and loops
│   │   ├── step.rs         # What a kind of step can use: texts, commands, questions, children
│   │   ├── work.rs         # What an AI step does while it works: tools, tokens read, model
│   │   ├── runtimes/       # Programs that do the work of an agent: the common interface, Claude Code, where they are
│   │   ├── providers/      # Services that give models, on this computer: keys, test, the protocol of OpenAI (`chat.rs`)
│   │   ├── process.rs      # Child processes: output, timeout, cancel, whole-tree kill
│   │   ├── shell.rs        # Gives data to bash scripts without turning it into code
│   │   ├── policy.rs       # Allowed, to confirm, blocked
│   │   ├── secrets.rs      # System keychain, hiding values
│   │   ├── brief.rs        # What AI steps are told about a project: instructions, documents, usual model
│   │   ├── tasks.rs        # Tasks of a project, feedback of its users, activity
│   │   ├── projects.rs     # Open projects, trust, limits on paths
│   │   ├── pipelines.rs    # Pipeline files, agent markdown
│   │   ├── formats.rs      # Numbered changes of the file format, questions for older files
│   │   ├── files.rs        # Atomic writes and backups
│   │   ├── text.rs         # UTF-8-safe cuts: never slice a string by bytes
│   │   ├── migrations.rs   # Numbered changes of the database, copied before
│   │   └── db.rs           # SQLite persistence (projects, runs, questions, costs)
│   └── src/                # The app: thin `#[tauri::command]` wrappers around the core
│       ├── executor.rs, pipeline_engine.rs, project_manager.rs, secrets.rs, providers.rs
│       ├── agent_manager.rs    # Agent file management
│       ├── git_watcher.rs  # File system watcher for live reload
│       ├── settings.rs     # App settings
│       ├── updates.rs      # New versions: looked for, downloaded, installed, each time asked
│       ├── links.rs        # The only pages that can be opened in the browser
│       └── error_log.rs    # Log file reading/export commands
├── e2e/                    # The real app, driven by its webview: one file per suite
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
- **Saving**: every pipeline write goes through `save_pipeline` (Rust), other files through `files::write_atomic`. Side panels declare what they hold with `useDraft`.
- **Engine**: no Tauri in `core`, and no name of a step type outside `core/src/nodes/`: ask the manifest (`role`, `ai`, `commands`...).
- **Scheduling**: a step starts as soon as everything it needs is over, including the results it mentions. It only sees results of steps that lead to it.
- **File format**: changing what a file means or can hold = a new `Change` at the end of `CHANGES` in `formats.rs`. A question without an answer keeps the old number; a newer file is never saved or run.
- **Database**: changing a table = a new step at the end of `MIGRATIONS` (`migrations.rs`), never an edit of an older one. Reading costs must not go through `log_output`: `idx_run_steps_run` covers them.
- **Calling a pipeline**: `pipeline_ref` holds its `id`; a name still works in older or imported files. Find it with `load_called()` (Rust) or `calledPipeline()` (interface), show its name.
- **Links**: no condition means `success`; `failure` and `always` are explicit. A step waits for all its entries. Children of loop/parallel only run through their group. What can be linked is decided in `src/lib/links.ts`, from `entry` and `exit` of each type.
- **Ways out**: a type with several declares them with `exits()`. A link keeps the one it leaves by in `output`; removing a branch removes its links (`withoutLostExits`).
- **Comparisons**: only through `rules.rs`. What cannot be decided (a text compared as a number) is an error, never false.
- **How a run was asked for**: `How` goes with the request, the state and the history. A partial run (`part`) takes the results of the run `after`; `graph::select` says which steps are concerned. Test data (`sample` of a step) only counts with `how.samples`, never for an approval nor for the step that was asked for.
- **Triggers**: the file says when, the table `triggers` says if: never put that decision in the project. One step at most has `starts`. `Triggers::tick(now)` does everything, so tests give it the time. What changes while a run of the project is in progress never starts another one.
- **Pause**: `run.wait_while_paused()` before a step or an attempt starts. Time limits use `run.now()`, which stops meanwhile. The state is `paused` only in memory: the database says `running`.
- **Results in settings**: `step.setting()` fills them. A step that did not run gives an empty result; a name that does not exist is an error.
- **Turns at the same time**: each has its own `lane`, so that results and logs are not mixed (`Run.lanes`).
- **Data in scripts**: never paste a value into a command. `shell::prepare` turns `{output.x}` into an environment variable; anything new a script can refer to goes through `step::references`.
- **Data outside of scripts**: `step.place()` puts references in a text one by one, so that each is encoded for its place (address, JSON). Anything that acts outside asks `step.permit()` first.
- **Named results**: `Outcome.results` gives `{output.step.name}`. Fixed names are in the `results` of the manifest, the others come from `Pairs { gives }` and `Shape` fields; the interface lists them with `resultNames()`.
- **Models**: a price or a new model goes in both `core/src/models.rs` and `src/data/models.ts`. A cost that is not known stays unknown, never zero. Tests use the mock client of the SDK, never the real API.
- **Secrets**: `secrets.rs` only (keys of services: `providers`). Values go to a step's environment, never to a text, and every output passes through `Secrets::hide`.
- **Projects**: a command that takes a path starts with `projects::check`, `check_file` or `check_trusted` (to run anything). The window has no right on files: go through Rust.
- **What AI steps know of the project**: `.claude/worknest.json` (or `agentflow.json`, its name before), only through `brief.rs`, read once per run (`run.brief`). A kind of step takes it with `step.brief(usual share)` and must include it in `task()`, so that a changed instruction runs the step again. Documents never leave the project, even by a link. A file that cannot be read fails the AI steps, and is never overwritten.
- **Changing project**: `projectStore` empties everything of the one before (`forget()`): a new store about a project must be added there. What is typed is saved with the path of the project it was typed in.
- **Page of a project**: `showProject(view)`. Its secrets, rules and budget are there; the settings only hold what concerns all projects.
- **Tasks**: in the database, never in the folder of the project: feedback can be private. Every query takes the project. A run made for a task has `how.task`: asking for it puts the task in progress, its success puts it to check; only the user says it is done. Partial runs and test data change nothing.
- **Text of a task in a run**: fills the variables `task`, `task_title` and `task_details`. It can come from anyone, so variables changed for a run are given as data (`context.given`), never run as commands without asking.
- **Changing tasks in the interface**: through `taskStore`, which saves one change after the other, then reads again. Wait for `tasksSaved()` before using what was just typed.
- **Rules**: `policy.rs` decides if a command runs, asks or is blocked. Claude gets the same rules through `claude_args`: nobody can answer it, so what asks is refused, and if every other command asks, it has no command at all.
- **Several runs**: `Engine` keeps them in a line, up to `max_runs` at once and never the same pipeline of a project twice. Anything about a run takes its id. Lock the line before a run, never the other way.
- **Events of a run**: only through `run.journal`, which numbers, keeps and shows them, and always while holding the run when its state changes: `live()` relies on it. After a reload, `restoreRuns()` takes the views, then applies the events that follow them.
- **Runs in the interface**: `runStore.runs`, by id. The studio shows the one of the open pipeline: `useStudioRun()`, `useStudioRunning()`, or `studioRun()` outside of a component. Other pages use `liveRuns()`, for all projects.
- **Agents**: nothing outside `core/src/runtimes/` knows how an agent is started or speaks. Another one = a `Runtime` (its command, its `Reader`, its sign-in) added to `all()`. Testing one never asks a model anything.
- **Services of models**: `service/model` in `model` of an LLM step; without a `/`, it is Claude. What is known of a service (address, key, turned off) belongs to this computer, never to a project: a pipeline only names it. A key is kept under the server it was given for (`key_of`), never follows to another one, and is never redirected. The key of the Claude API comes back as a `Key`: pass through `hide()` what the API says. What a service says goes through `Access::told` (errors) or `hide_in_answer`, before any cut. Go through `run.providers`.
- **Turning off**: `providers.check_on(id, name)` before an agent or a service is used.
- **Work of an agent**: what it says goes through the `Reader` of its runtime, which gives lines for the log and `Progress` items. `run.progress()` adds them to the `Work` of the step, sent by `agent-update` and rebuilt from the journal. Tokens written and the cost are only known at the end: show them as unknown before. The interface reads it with `src/lib/agents.ts`.
- **Stopping one step**: `engine.stop_step(run, step, again)`. A kind of step that waits for something listens to `step.cancel`, never to the run's. What needs a stopped step does not run; the rest of the run goes on, then ends as `cancelled`, so that it can be resumed. Ask `problem()`, not `status == Failed`, to know if what follows may run.
- **Publishing**: `docs/RELEASING.md`. The version is written by `scripts/release.mjs set`, never by hand; the list of packages that the app reads is checked there too.
- **Starting a program from an AppImage**: `process::run` or `process::leave_image`, otherwise it inherits the libraries of the image.
- **After a crash**: `Engine::recover()`, once at startup. It stops what the unfinished steps left running, found by `AGENTFLOW_STEP` in their environment (Linux only).
- **Starting a run**: only through `requestRun(part?)` (`src/lib/requestRun.ts`).
- **Navigation**: `uiStore.page` is the module shown, changed with `goTo()`. The studio stays mounted but `inert` behind the others: anything that listens to the whole window must check `page === "studio"`. `openPanel()` shows settings on the right, `openDock()` what happens, below; both go to the studio.
- **Shared actions**: what several places can ask for (save, open, resume...) is in `src/lib/actions.ts`, and in the command palette.
- **Looking in the history**: `search_runs(filter, limit)` reads all of it, page by page: the last run shown (`after`) is where the next page starts. `persistedHistory` only keeps the last 50, for the monitor and the last results.
- **Costs by model**: `Outcome.models` says what each model cost in a step, `models::share` makes it add up to the total, the table `model_costs` keeps it. An empty model is one that was not recorded.
- **Files of a run**: `watch::Picture` lists the files of the project before and after, without those git ignores. The difference includes what others changed meanwhile: say so. Saved after the end of the run, then told by the event `run-files`.
- **Budgets of a month**: for all projects in the settings, for one in `projects.month_budget_usd`. They warn (`budgetStore`, `lib/budgets.ts`), they never stop a run: `max_cost` of a pipeline does.
- **Running again from a step of an old run**: `runAgainFrom()`, which gives `requestRun` the run whose results are used.
- **History**: `list_runs` and `get_usage_stats` take the project. For the first, none means the runs made before projects were recorded; for the second, all projects. `runStore.setProject()` empties and reloads it. `Engine::past()` gives a whole run back, with its logs. `clean()` removes results and logs, never the runs.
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
cd src-tauri && cargo test --workspace  # Backend tests
e2e/run.sh [suite...]    # The real app, driven as a user would (Linux, see e2e/README.md)
npm run test:keychain    # Secrets against a real, temporary keychain (Linux)
```

## Node Types

To add one: write `core/src/nodes/<name>.rs`, add it to `all()` in `mod.rs`, then run `UPDATE_NODE_TYPES=1 cargo test -p worknest-core interface` to refresh the list used by the tests of the interface. The palette, the settings panel, the canvas and the checks before a run read it from `list_node_types`:

- **trigger** — Say when the pipeline starts: `config.when` (nothing, `day`, `hours`, `minutes`, `files`)
- **ai-task** — Give a task to an agent (`runtimes::usual()`, Claude Code)
- **llm** — Ask a model, through the Claude API (`anthropic` crate) or another service (`providers::chat`), without tools or files: `config.answer` lists the parts of a structured answer, each one a result
- **shell** — Execute a shell command
- **http** — Call an address: `config.pick` takes parts of a JSON answer as results
- **git** — `config.operation` (status, diff, log, commit, branch, switch, pull, push), or a hand-written command without one. Those that change something ask, unless `config.unattended`
- **parallel** — Run children simultaneously
- **condition** — Take the first branch whose rules are true, or `else` (`config.branches`)
- **merge** — Go on after branches, with the list of their results or the first one (`config.gather`)
- **loop** — Run children for each item, `config.at_once` at a time, or while `config.while` is true (supports `$LOOP_ITEM`, `$LOOP_INDEX`, `$LOOP_COUNT`)
- **approval-gate** — Pause for manual approval; the comment is its result, even after a rejection
- **sub-pipeline** — Run another pipeline: `config.inputs` gives its variables, its `returns` gives `{output.step}` and `{output.step.name}`
- **comment** — Annotation node (no execution)
- **wait** — Wait for a given time (`config.seconds`)

## Canvas

- **From pipeline to drawing**: `src/lib/canvasGraph.ts`, without React. A step or a link that did not change keeps the same object: keep it so, or everything is drawn again. `npm run bench:canvas` must stay under 50 ms per state change at 500 steps.
- **State of a run**: never in the nodes. Each step and link reads its own with `useNodeResult(id)`. Progress events go through `receiveDelta()` and `receiveLogs()`, applied once per image, and always before any other event of the run.
- **Size of a step**: known in advance (`heightOf()` in `autoLayout.ts`: one row more per way out), and its handles are declared in `canvasGraph.ts`, so nothing is measured and steps out of view are not drawn. Under the zoom `FAR`, only the icon and the name are.
- **Selection**: `selectedNodeIds` in `pipelineStore`; `selectedNodeId` is the only one, or null. Panels show one item.
- **Undo**: each store action calls `remember()` once. With a key, calls in a row are undone together. Positions are part of it.
- **Settings of a step**: applied after a pause by `useDraft`, with no button. A panel fills its fields again only when they differ from the step.
- **Links around steps**: `routeLinks()` picks a lane for those that go back or are blocked. Links between a group and its children are made on the way (`_synth_…`) and are not in the file.
- **Hover**: `af-focus` on the canvas dims everything; only what is linked gets `af-lit`.

## Names

The app was called AgentFlow until 0.3.0-beta.1. What finds the data of its users keeps that name, and must not change without moving the data: the identifier of `tauri.conf.json` (data folder), `agentflow.db`, the entries of the keychain (`agentflow:...`), `AGENTFLOW_STEP`, the keys of `localStorage`. Everything that is shown says Worknest.

## Conventions

- No name of a step type in the interface: ask `nodeType(type)` (`src/lib/nodeTypes.ts`). Settings are drawn by `SettingField`, from the fields of the type
- All Tauri command wrappers live in `src/lib/tauri.ts`
- Duration formatting uses `formatDuration()` / `formatMs()` from `src/lib/format.ts`
- Cost formatting: `$X.XX` for >= $0.01, `$X.XXXX` for < $0.01
