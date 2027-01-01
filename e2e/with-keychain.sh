#!/usr/bin/env bash
# A private session bus and keychain: the user's own are never touched.
export SUITE=${1:-security} XDG_RUNTIME_DIR=$(mktemp -d -t af-ckeys-XXXX) KEYS=$(mktemp -d -t af-ckeys-XXXX)
stop() { for p in $(pgrep -u "$USER" -f 'portal|gvfs|at-spi|keyring'); do tr '\0' '\n' < /proc/$p/environ 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR" && kill $p; done; }
trap 'stop; rm -rf "$XDG_RUNTIME_DIR" "$KEYS"' EXIT
timeout -k 5 100 dbus-run-session -- bash -c '
  printf temporaire | XDG_DATA_HOME=$KEYS gnome-keyring-daemon --unlock --components=secrets >/dev/null
  xvfb-run -a -n @SCREEN@ -s "-screen 0 1400x900x24" python3 -u @SUITE@/$SUITE.py'
