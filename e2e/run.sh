#!/usr/bin/env bash
# Drive the real app, as a user would: e2e/run.sh [suite…]. Linux, see README.md.
# Each suite has its own copy of the app, home folder, screen and ports: several run at once,
# and none touches the data, the keychain or the Claude account of the user.
here=$(cd "$(dirname "$0")" && pwd)
app=${APP:-$here/../src-tauri/target/debug/agent-flow}
out=${OUT:-${XDG_CACHE_HOME:-$HOME/.cache}/agentflow-e2e}
SIDE_BY_SIDE="save engine style security nodes links nav history runs logic actions triggers reference agents past project tasks providers journey"
ALONE="canvas big long many" # they measure times
AT_ONCE=${AT_ONCE:-8}

[ -x "$app" ] || { echo "Build the app first: npx tauri build --debug --no-bundle"; exit 1; }
for tool in WebKitWebDriver xvfb-run xdotool import dbus-run-session gnome-keyring-daemon python3; do
  command -v $tool > /dev/null || { echo "Missing: $tool"; exit 1; }
done

failed=$(mktemp); trap 'rm -f "$failed"' EXIT
run() { # name, number
  local d="$out/$1" port=$((4700 + $2 * 10)) screen=$((300 + $2 * 10)) ports="" k=0
  rm -rf "$d"; mkdir -p "$d/views" "$d/images" "$d/bin"
  cp "$here"/*.py "$here"/with-keychain.sh "$d"; cp "$app" "$d/bin/agent-flow"
  for p in 4777 4888 4999 4666 4555 4333 4222 4111 4112 4011; do ports+="s/$p/$((port + k))/g;"; k=$((k + 1)); done
  sed -i "s#@APP@#$d/bin/agent-flow#g; s#@SUITE@#$d#g; s/af-ckeys/af-keys-$2/g; s/@SCREEN@/$screen/; $ports" "$d"/*.py "$d/with-keychain.sh"
  case $1 in
    security | providers | journey) bash "$d/with-keychain.sh" "$1" ;;
    *) (cd "$d" && timeout 130 xvfb-run -n "$screen" -s "-screen 0 1400x900x24" python3 -u "$1.py") ;;
  esac > "$d/out.log" 2>&1
  local code=$?
  echo "$1: $(grep -cE '(^|s )ok  ' "$d/out.log") ok, $(grep -cE '(^|s )FAIL' "$d/out.log") failed"
  [ $code = 0 ] || { echo "$1" >> "$failed"; grep -E "FAIL|Error:" "$d/out.log" | cut -c1-300; echo "  see $d/out.log and $d/views"; }
  rm -rf "$d/bin"
}

side=" ${*:-$SIDE_BY_SIDE $ALONE} "; alone=""
for name in $ALONE; do [[ $side == *" $name "* ]] && { side=${side/" $name "/ }; alone+=" $name"; }; done
i=0
for name in $side; do
  i=$((i + 1)); run "$name" $i &
  (( i % AT_ONCE )) || wait
done
wait
for name in $alone; do i=$((i + 1)); run "$name" $i; done
[ ! -s "$failed" ]
