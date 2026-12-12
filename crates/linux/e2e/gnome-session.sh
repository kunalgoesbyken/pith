#!/bin/sh
set -e
if [ "$PITH_E2E_GNOME" != "1" ]; then
  echo "refusing to run outside the session gnome.sh started" >&2
  exit 1
fi
EXTENSION_SOURCE=crates/linux/src/wayland/compositor/gnome
UUID=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["uuid"])' "$EXTENSION_SOURCE/metadata.json")
INSTALLED="$XDG_DATA_HOME/gnome-shell/extensions/$UUID"
if [ "$PITH_E2E_INSTALL" = "1" ]; then
  mkdir -p "$INSTALLED"
  cp "$EXTENSION_SOURCE/metadata.json" "$EXTENSION_SOURCE/extension.js" "$INSTALLED/"
  gsettings set org.gnome.shell enabled-extensions "['$UUID']"
fi
gnome-shell --wayland --headless --no-x11 --unsafe-mode --virtual-monitor 1280x800 > "$XDG_RUNTIME_DIR/gnome-shell.log" 2>&1 &
shell=$!
trap 'status=$?; kill "$shell" 2>/dev/null; [ -z "$PITH_E2E_SHOTS" ] || { mkdir -p "$PITH_E2E_SHOTS"; cp "$XDG_RUNTIME_DIR/gnome-shell.log" "$PITH_E2E_SHOTS/"; }; [ "$status" -eq 0 ] || cat "$XDG_RUNTIME_DIR/gnome-shell.log" >&2' EXIT
sh crates/linux/e2e/until.sh "gnome-shell on the bus" sh -c 'dbus-send --session --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.NameHasOwner string:org.gnome.Shell | grep -q "boolean true"'
sh crates/linux/e2e/until.sh "wayland socket" sh -c 'ls "$XDG_RUNTIME_DIR"/wayland-[0-9]'
WAYLAND_DISPLAY=$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-[0-9] | head -n 1)")
export WAYLAND_DISPLAY
dbus-update-activation-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE GDK_BACKEND
status=0
python3 "$@" || status=$?
exit "$status"
