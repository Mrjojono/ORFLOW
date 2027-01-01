# AgentFlow

Build, run and supervise workflows of AI agents, on your own machine.

AgentFlow is a desktop app. You draw a workflow on a canvas, mixing [Claude Code](https://docs.anthropic.com/en/docs/claude-code) agents with shell commands, Git, loops and human approvals. Then you run it and watch every step live.

![A workflow on the canvas: plan, write the code, run the checks, review, commit](docs/images/canvas.png)

> **Beta.** Expect changes, and keep your projects in Git. See [Status](#status) and [Security](#security).

> **Credits.** AgentFlow started from [jadessoriano/agent-flow](https://github.com/jadessoriano/agent-flow) by Jade Soriano, under the MIT licence. It is now developed on its own.

## Download

**[Get the latest version](https://github.com/Mrjojono/agent-flow/releases)** for [Linux](docs/USER-GUIDE.md), Windows or macOS (Apple silicon). Nobody has tried the Windows and macOS packages yet: [tell us](https://github.com/Mrjojono/agent-flow/issues) how it goes.

## What it does

### Draw a workflow

| Step | Role |
|---|---|
| **Trigger** | Says when the workflow starts: when you press Run, at a set time, every few hours or minutes, or when files change |
| **AI Task** | Gives instructions to Claude Code, with the agent and model of your choice |
| **Shell** | Runs a bash command |
| **LLM** | Asks a model one question, without access to your files: sort, summarise, extract. Claude, or a model of another service, on your computer or online. Its answer can be split into named parts |
| **HTTP Request** | Calls an API or a webhook, and takes what you need from the answer |
| **Git** | Commits, creates a branch, pulls, pushes... after showing you what will change. Or runs any Git command |
| **Parallel** | Runs several steps at the same time |
| **Condition** | Compares results and takes one of several branches |
| **Merge** | Brings branches back together, with their results |
| **Loop** | Repeats steps for each item of a list, several at once if you want, or as long as a condition is true |
| **Approval Gate** | Waits for you to approve or reject, with a comment and a time limit |
| **Wait** | Waits for a given time before the next step |
| **Sub-pipeline** | Calls another workflow, gives it values and gets its results |
| **Comment** | A note, never executed |

Links say what happens next: on success (the default), on failure, or always. Steps can have a time limit and several attempts, and pass their results on.

![The settings of a step: instructions, agent, model](docs/images/step.png)

### Run it and stay in control

- Follow the state, logs, duration, tokens and cost of each step live.
- Answer approvals, several at once if needed.
- Cancel at any time: everything the run started is stopped.
- Pause a run: the step in progress ends, the next ones wait.
- Run a single step, or up to a step, or from a step, with the results of the last run. Keep a result as test data to try the rest without paying for it again.
- Resume a run that failed, was cancelled or was cut short, even by a crash. Finished steps are not run again.
- Run several workflows at once, in several projects. You choose how many; the others wait for their turn.
- Set a budget for a pipeline: the run stops when it is exceeded. Set one for the month: you are warned at 80%, then when it is used up.
- Search the whole history, see when each step ran and which files changed, compare two runs, and run again from any step.

A workflow with a trigger starts by itself only after you turn it on, on this computer, while AgentFlow is open. A project you download never starts anything by itself, and the steps that ask still wait for you.

![A run waiting for an approval before committing](docs/images/approval.png)

### Know what needs you

The monitor shows what runs in all your projects, the questions that wait for your answer, and the workflows that a problem stopped, with the step to look at. Each agent at work has its line: what it is doing, for how long, and how much it has read. Open it to see its task, the tools it uses and its log, then stop it or start it over without touching the others. The settings of a step and the output of a run stay visible side by side, in panels you can resize. `Ctrl+K` finds a workflow, a page or an action.

![The monitor: a question waiting, two projects running at once](docs/images/monitor.png)

![One agent at work: its task, its tools and its log](docs/images/agent.png)

### Give each project its context

Each project has its page: what runs, what it costs, its tasks, its workflows and its latest activity. Write there the instructions that every AI step must follow, and list the documents that help to work on it. Claude Code receives the list and opens what it needs; an LLM step receives the instructions, and the documents if you ask for them. A step can also be told nothing. Secrets, rules and the budget of the month are on the same page.

![The page of a project](docs/images/project.png)

### From a request to a result

Keep what users say about a project, and turn it into tasks, as a board or as a list. Have a workflow work on a task: a variable named `task` receives its text. The result, the cost and the files changed stay with the task, which then waits for you to check it. Only you can say that it is done. Tasks and feedback are kept on your computer, not in the folder of the project.

![The tasks of a project, one of them with the result of its run](docs/images/tasks.png)

### Keep track of costs

Each run is recorded on your machine, with its results and what it cost, according to Claude Code or to the public prices of the API. The history and the costs are those of the project that is open; costs can also be seen for all projects together. Any past run can be shown again on its canvas, with its logs. They stay on your disk until you choose, in the settings, to delete the old ones.

![Cost per workflow, per step and per run](docs/images/usage.png)

### Choose your models

Integrations shows what AgentFlow can use on your computer, and tests it without paying for anything: Claude Code, the Claude API, and the services you add, such as Ollama or LM Studio on your computer, Mistral, OpenAI or OpenRouter online. Their models then appear in the list of every LLM step. Keys stay in the keychain of your system, and each of these services can be turned off.

### Keep your files

Workflows are JSON files and agents are standard Claude Code Markdown files. Both live in your project's `.claude/` folder, so you can commit them and share them with your team. The previous version of a workflow is kept at each save, and changes made by another program, such as a `git pull`, are detected.

## Status

| Sprint | Goal | State |
|---|---|---|
| 0 | Foundations, automated tests | Done |
| 1 | Never lose data | Done |
| 2 | An engine that tells the truth | Done |
| 3 | Security: secrets, permissions, commands | Done |
| 4 | New interface, inspired by n8n | Done |
| 5 | An engine that is easy to extend | Done |
| 6 | Several projects and runs at once | Done |
| 7 | New steps: logic, HTTP and LLM calls, triggers | Done |
| 8 | Agent monitor, history and budgets | Done |
| 9 | Project hub: context, tasks, feedback | Done |
| 10 | Agents and model services (GitHub, webhooks, n8n and MCP come after 1.0) | In progress |
| 11 | Quality, release | First beta published, 1.0 after real use |

Details are in the [sprint plan](docs/audit/09-sprint-plan.md) and the [audit](docs/audit/08-recommendations.md) (in French). Packages are on the [releases page](https://github.com/Mrjojono/agent-flow/releases). They are betas: the app is tried on Linux only, and nobody has tried the Windows and macOS packages yet. What changed since the original project is in the [changelog](CHANGELOG.md).

## Getting Started

The [user guide](docs/USER-GUIDE.md) explains how to install AgentFlow, make a first workflow, update the app and find your data. What follows is to run it from source.

### Prerequisites

- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) 1.94.1+
- [Claude Code CLI](https://docs.anthropic.com/en/docs/claude-code) installed and authenticated
- System dependencies for Tauri:
  - **Linux**: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libgtk-3-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libdbus-1-dev`
  - **macOS**: Xcode Command Line Tools
  - **Windows**: [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), WebView2

### Installation

```bash
git clone https://github.com/Mrjojono/agent-flow.git
cd agent-flow
npm install
```

### Development

```bash
# Start dev server with hot reload
npm run tauri dev
```

This launches both the Vite dev server (frontend) and the Tauri Rust backend with hot reload.

### Production Build

```bash
npm run tauri build
```

Outputs platform-specific installers in `src-tauri/target/release/bundle/`:
- **Linux**: `.deb`, `.AppImage`
- **macOS**: `.dmg`
- **Windows**: `.exe`

A copy built this way does not update itself. [RELEASING.md](docs/RELEASING.md) says how versions are signed and published.

### Checks

```bash
npx tsc --noEmit                      # frontend types
npm test                              # frontend tests
npm run test:keychain                 # secrets, in a temporary keychain (Linux)
npm run bench:canvas                  # canvas speed at 50 to 500 nodes (needs Chromium)
cd src-tauri && cargo clippy --workspace && cargo test --workspace
```

Tests of known bugs are marked `it.fails` (TypeScript) or `#[should_panic(expected = "BUG …")]` (Rust). They pass while the bug exists; fixing it means removing the mark.

## Usage

1. **Open a project**: any folder. AgentFlow creates `.claude/` in it if needed.
2. **Create a pipeline** from the selector in the top bar, or start from a template.
3. **Add steps** from the palette on the left and link them. Click a step or a link to change its settings.
4. **Run** with the button in the top bar. You are asked for the inputs, if there are any.
5. **Resume** from the output, the monitor or the history if the run stopped before its end.

### Passing data between steps

| Write | To get |
|---|---|
| `{output.step-id}` | The result of a previous step |
| `{input.name}` | An input asked before the run |
| `$NAME` | A variable of the pipeline |
| `$LOOP_ITEM`, `$LOOP_INDEX`, `$LOOP_COUNT` | The current item, its position and the number of items |
| `{output.step-id.name}` | One named part of a result: of an LLM or HTTP step, for instance |
| `$secret.NAME` | A secret saved in the page of the project or in the Variables panel |

A step waits for the results it mentions, even without a link to them.

In Shell and Git steps, this data is given by the environment and never read as code. Quote it as you would any variable: `git commit -m "{output.plan}"`. To run a variable that holds a whole command, write `eval "$NAME"`.

In an HTTP step, a result cannot leave its place in the address or in the JSON that is sent. If a result chooses the server itself, you are asked first.

## Security

- **Trust.** A project you open for the first time can be read, but nothing runs in it until you say that you trust it.
- **Confirmations.** `git push`, recursive deletions, deployments and a few others show you the command and wait for your answer. Change the rules in the page of each project: allowed, ask me, blocked. Claude Code gets the same rules, and is refused what would need an answer.
- **Model services** belong to your computer: a pipeline can name one, never say where it is, so a downloaded project cannot send your key elsewhere.
- **Secrets** are kept in the keychain of your system. Only the steps that name a secret receive it, it is never sent to a model by an LLM step nor to another server than the one you wrote, and its value is hidden in the logs and in the history.

The rules prevent accidents. They do not stop a script written to get around them, and a step that runs has all your rights: only trust projects whose author you trust.

## File format

```
your-project/
  .claude/
    agents/                     # Claude Code agents
      test-writer.md
      _pipeline--release.md     # Generated: lets Claude Code run the pipeline without the app
    agentflow.json              # Instructions, documents and usual model, for AI steps
    pipelines/
      release.pipeline.json     # The pipeline itself
```

```json
{
  "format": 2,
  "name": "release",
  "description": "Test, then publish",
  "version": "1.0.0",
  "variables": { "BRANCH": "main" },
  "nodes": [
    {
      "id": "test", "name": "Run tests", "type": "shell",
      "instructions": "npm test",
      "retry": { "max": 3, "delay": 5 },
      "position": { "x": 100, "y": 200 }
    },
    {
      "id": "notes", "name": "Write the notes", "type": "ai-task",
      "instructions": "Write the release notes since the last tag of $BRANCH.",
      "position": { "x": 400, "y": 200 }
    }
  ],
  "edges": [{ "id": "e1", "from": "test", "to": "notes" }]
}
```

## Architecture

```
┌──────────────────────────────────────────────────────────┐
│                      Tauri App                           │
│                                                          │
│  ┌────────────────────────────────────────────────────┐  │
│  │                React Frontend                      │  │
│  │                                                    │  │
│  │  Canvas (React Flow)  │  Side Panels (config,      │  │
│  │  always visible       │  logs, library, history)   │  │
│  │                       │                            │  │
│  └───────────┬───────────┴────────────────────────────┘  │
│              │ Tauri IPC (invoke / events)                │
│  ┌───────────▼────────────────────────────────────────┐  │
│  │                Rust Backend                        │  │
│  │                                                    │  │
│  │  Agent Manager    Pipeline files     Runner        │  │
│  │  (CRUD .md)       (save, backup)     (graph, CLI)  │  │
│  │                                                    │  │
│  │  Git Watcher      Run History        Error Log     │  │
│  │  (live reload)    (SQLite)           (file log)    │  │
│  └────────────────────────────────┬───────────────────┘  │
└───────────────────────────────────┼──────────────────────┘
                                    ▼
                             Claude Code CLI
                             (child process)
```

AI Task steps go through Claude Code, with your own settings, MCP servers and skills. LLM steps call the Claude API directly, with a key saved in the secrets of the project or in Integrations, or the key or sign-in of your computer. The API is billed apart from a claude.ai plan. They can also ask another service that speaks the protocol of OpenAI: what it costs is then shown as unknown.

## Tech Stack

| Layer | Technology |
|-------|-----------|
| Desktop shell | [Tauri v2](https://v2.tauri.app/) (Rust) |
| Frontend | React 19, TypeScript, [Tailwind CSS v4](https://tailwindcss.com/) |
| State management | [Zustand](https://github.com/pmndrs/zustand) |
| Flow editor | [@xyflow/react](https://reactflow.dev/) (React Flow) |
| Database | SQLite via [sqlx](https://github.com/launchbadge/sqlx) |
| Async runtime | [Tokio](https://tokio.rs/) |
| Build tool | [Vite 7](https://vite.dev/) |

## Contributing

1. Create a branch and make your changes. [CLAUDE.md](CLAUDE.md) describes the code and its conventions.
2. Run the [checks](#checks).
3. Open a pull request. The checks and the Linux, Windows and macOS builds run automatically.

## License

[MIT License](LICENSE), copyright (c) 2026 Jade Soriano.

The author of the [original project](https://github.com/jadessoriano/agent-flow) is not involved in this one: report problems [here](https://github.com/Mrjojono/agent-flow/issues).
