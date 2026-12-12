#!/bin/sh
set -e
if [ "$PITH_E2E_GNOME" != "1" ]; then
  echo "refusing to run outside the session gnome.sh started" >&2
  exit 1
fi
shell=
start_shell() {
  gnome-shell --wayland --headless --no-x11 --unsafe-mode --virtual-monitor 1280x800 >> "$XDG_RUNTIME_DIR/gnome-shell.log" 2>&1 &
  shell=$!
  sh crates/linux/e2e/until.sh "gnome-shell on the bus" sh -c 'dbus-send --session --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.NameHasOwner string:org.gnome.Shell | grep -q "boolean true"'
  sh crates/linux/e2e/until.sh "wayland socket" sh -c 'ls "$XDG_RUNTIME_DIR"/wayland-[0-9]'
  WAYLAND_DISPLAY=$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-[0-9] | head -n 1)")
  export WAYLAND_DISPLAY
  dbus-update-activation-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE GDK_BACKEND
}
stop_shell() {
  kill "$shell" 2>/dev/null || true
  wait "$shell" 2>/dev/null || true
  rm -f "$XDG_RUNTIME_DIR"/wayland-[0-9] "$XDG_RUNTIME_DIR"/wayland-[0-9].lock
  unset WAYLAND_DISPLAY
}
trap 'status=$?; kill "$shell" 2>/dev/null; [ -z "$PITH_E2E_SHOTS" ] || { mkdir -p "$PITH_E2E_SHOTS"; cp "$XDG_RUNTIME_DIR/gnome-shell.log" "$PITH_E2E_SHOTS/"; }; [ "$status" -eq 0 ] || tail -n 200 "$XDG_RUNTIME_DIR/gnome-shell.log" >&2' EXIT
neighbour="$XDG_DATA_HOME/gnome-shell/extensions/other@example.com"
mkdir -p "$neighbour"
printf '%s\n' '{"uuid":"other@example.com","name":"Other","description":"another extension that must survive","shell-version":["45","46","47","48","49","50","51"]}' > "$neighbour/metadata.json"
printf '%s\n' "import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';" 'export default class Other extends Extension {}' > "$neighbour/extension.js"
gsettings set org.gnome.shell enabled-extensions "['other@example.com']"
gsettings set org.gnome.shell disabled-extensions "['pith@pithtype.com']"
start_shell
python3 "$@" --phase install
stop_shell
gsettings get org.gnome.shell enabled-extensions
gsettings get org.gnome.shell disable-user-extensions
start_shell
python3 "$@" --phase run
