#!/usr/bin/env bash
# Tests secrets against a real keychain, in a temporary session: yours is not touched.
# Linux only. Needs dbus-run-session and gnome-keyring-daemon.
set -euo pipefail
cd "$(dirname "$0")/../src-tauri"
cargo test -p agentflow-core --lib --no-run
XDG_DATA_HOME="$(mktemp -d)"
XDG_RUNTIME_DIR="$(mktemp -d)"
export XDG_DATA_HOME XDG_RUNTIME_DIR
trap 'rm -rf "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR"' EXIT
timeout 60 dbus-run-session -- bash -c '
  printf temporary | gnome-keyring-daemon --unlock --components=secrets >/dev/null
  cargo test -p agentflow-core --lib -- --ignored a_secret_is_saved_read_back_and_deleted'
