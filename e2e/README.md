# The real app, driven as a user would

```bash
npx tauri build --debug --no-bundle
e2e/run.sh              # everything, about eight minutes
e2e/run.sh journey runs # some suites
```

Linux only: it drives the webview of the app (`WebKitWebDriver`, in `webkitgtk`) on a screen that is
not shown. It also needs `xvfb-run`, `xdotool`, `import` (ImageMagick), `dbus-run-session` and
`gnome-keyring-daemon`. `APP=<path>` tests another build, `OUT=<folder>` keeps the results elsewhere
than in `~/.cache/agentflow-e2e`: for each suite, `out.log` and the pictures in `views/`.

Nothing real is used: each suite has an empty home folder, a fake `claude`, fake services on this
computer and, for those that need secrets, a temporary keychain.

- `journey.py`: a first day on a blank machine, from the choice of a folder to the app closed and opened again.
- `big.py`: a history of 20,000 runs. `long.py`: 400,000 lines of output, a loop of 1,000 turns.
  `many.py`: 200 runs in a row. They measure times, as `canvas.py` does, so they run alone.
- The others each cover one part of the app. `engine.py` and `logic.py` hold the helpers.
