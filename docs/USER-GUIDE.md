# User guide

- [Install](#install)
- [First workflow](#first-workflow)
- [Every day](#every-day)
- [Updates](#updates)
- [Your data](#your-data)
- [Problems](#problems)

## Install

You need [Claude Code](https://docs.anthropic.com/en/docs/claude-code), installed and signed in, for the AI Task steps. The other steps work without it. Git steps need Git, and Shell steps need bash.

Packages are on the [releases page](https://github.com/Mrjojono/agent-flow/releases) once a version is published. Until then, [run it from source](../README.md#getting-started).

| System | File | State |
|---|---|---|
| Linux, 64-bit Intel or AMD | `.AppImage` or `.deb` | Tried by hand |
| Windows 10 and 11, 64-bit | `-setup.exe` | Built automatically, not tried by hand |
| macOS, Apple silicon | `.dmg` | Built automatically, not tried by hand |

### Linux

**AppImage**, for any distribution about as recent as Ubuntu 24.04. Keep it in a folder where you can write, or it will not be able to update itself:

```bash
chmod +x AgentFlow_*_amd64.AppImage
./AgentFlow_*_amd64.AppImage
```

If it says that FUSE is missing, install `libfuse2` (`libfuse2t64` on Ubuntu 24.04, `fuse2` on Arch).

**Debian, Ubuntu and derivatives**:

```bash
sudo apt install ./AgentFlow_*_amd64.deb
```

When you go by hand from a beta to the final version of the same number, `apt` says that it is a downgrade, because it takes `0.3.0-beta.2` for something newer than `0.3.0`. Accept it. The app does this by itself when it updates.

Secrets need a keychain: GNOME Keyring or KWallet, already there in most desktops.

### Windows

The installer is not signed by a company, so Windows shows "Windows protected your PC". Choose **More info**, then **Run anyway**, if you downloaded it from the page above.

### macOS

Drag the app to Applications. It is not registered with Apple: the first time, macOS refuses to open it. Go to **System Settings > Privacy & Security**, and choose **Open Anyway**.

### Remove it

`sudo apt remove agent-flow`, delete the AppImage, or use the settings of Windows or the Finder. Your workflows stay in your projects, and [your data](#your-data) on your computer until you delete them.

## First workflow

1. **Open a project**: any folder, preferably in Git. AgentFlow only adds a `.claude/` folder to it.
2. **Trust it** if you know who wrote it. Nothing runs before.
3. Start from a **template**, or create a pipeline from the selector in the top bar.
4. **Add steps** from the palette on the left, then link them. Click a step to change its settings on the right. They are applied as you type; `Ctrl+S` saves the file.
5. Press **Run**. You are asked for the inputs, if there are any. An AI step uses your Claude plan or your API key, as Claude Code does.
6. Follow the steps on the canvas. The output is below it, and what needs an answer is in the **Monitor**.

To use the result of a step in a later one, write `{output.step-id}`. The [README](../README.md#passing-data-between-steps) lists what you can write.

## Every day

- **Studio**: draw and run. A single step, or a part of the workflow, can be run alone from the settings of a step.
- **Monitor**: what runs, in all projects, and the questions waiting for you.
- **Projects**: instructions and documents given to the AI steps, secrets, rules, budget, tasks and feedback.
- **History**: past runs, their costs, and how to resume the ones that stopped.
- **Integrations**: Claude Code and other model services. Testing them costs nothing.
- `Ctrl+K` finds a workflow, a page or an action.

Commands such as `git push` or `rm -r` ask first. Change that for each project, in its rules.

## Updates

AgentFlow looks for a new version when it starts, then once a day. It asks GitHub for a small public file, and sends nothing about you or your projects. You can turn this off, or look for a version yourself, in **Settings > Updates**.

When there is one, **Update** appears in the sidebar, or at the bottom of the welcome screen. Nothing is downloaded before you choose **Download and install**. Runs go on during the download. Before the app restarts, you are asked about unsaved changes and runs in progress. If a run has to be stopped, you can resume it from the history.

A package whose signature is not right is refused, and your version stays as it is.

- If you have a beta, you receive the next betas, then the final version. If you have a final version, you never receive a beta.
- With the `.deb`, your system asks for your password.
- A copy built from source, or an extracted AppImage, does not update itself.

## Your data

| What | Where |
|---|---|
| Workflows, agents, instructions of a project | `.claude/` in the project |
| History, tasks, feedback, settings | the data folder below |
| Secrets and keys | the keychain of your system |

| System | Data folder | Log of errors |
|---|---|---|
| Linux | `~/.local/share/io.github.mrjojono.agentflow` | `logs/` inside it |
| macOS | `~/Library/Application Support/io.github.mrjojono.agentflow` | `~/Library/Logs/io.github.mrjojono.agentflow` |
| Windows | `%APPDATA%\io.github.mrjojono.agentflow` | `%LOCALAPPDATA%\io.github.mrjojono.agentflow\logs` |

To keep a copy, close the app and copy the data folder. Do it before you try a beta: an older version may not read what a newer one has written. The results of runs are kept until you choose, in the settings, to delete the old ones.

## Problems

- **Claude Code is not found**: give its path in Integrations, then test it.
- **A step is blocked or asks each time**: see the rules of the project.
- **A secret cannot be saved**: on Linux, check that a keychain is running and unlocked.
- **The update fails**: with an AppImage, check that you can write in its folder. Otherwise download the new version from the releases page; your data is kept.
- **Anything else**: open **Errors** in the studio, and [tell us](https://github.com/Mrjojono/agent-flow/issues) with what it says. Read it first: it can hold names of files of your project.
