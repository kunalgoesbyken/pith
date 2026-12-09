#!/bin/sh
set -e
if [ "$PITH_E2E_WAYLAND" != "1" ]; then
  echo "refusing to run outside the session wayland.sh started" >&2
  exit 1
fi
sway -c crates/linux/e2e/sway.conf > "$XDG_RUNTIME_DIR/sway.log" 2>&1 &
sway=$!
trap 'kill "$sway"' EXIT
sh crates/linux/e2e/until.sh "sway" sh -c 'ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock'
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock | head -n 1)
WAYLAND_DISPLAY=$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-[0-9] | head -n 1)")
export SWAYSOCK WAYLAND_DISPLAY
status=0
python3 "$@" || status=$?
if [ "$status" -ne 0 ]; then
  cat "$XDG_RUNTIME_DIR/sway.log" >&2
fi
exit "$status"
