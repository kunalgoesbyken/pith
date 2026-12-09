#!/bin/sh
set -e
if [ "$PITH_E2E_KDE" != "1" ]; then
  echo "refusing to run outside the session kde.sh started" >&2
  exit 1
fi
SOCKET=pith-kwin
kwin_wayland --virtual --no-lockscreen --width 1280 --height 800 --socket "$SOCKET" > "$XDG_RUNTIME_DIR/kwin.log" 2>&1 &
kwin=$!
trap 'status=$?; kill "$kwin" 2>/dev/null; cp "$XDG_RUNTIME_DIR/kwin.log" "$PITH_E2E_SHOTS/" 2>/dev/null; [ "$status" -eq 0 ] || cat "$XDG_RUNTIME_DIR/kwin.log" >&2' EXIT
sh crates/linux/e2e/until.sh "kwin socket" test -S "$XDG_RUNTIME_DIR/$SOCKET"
sh crates/linux/e2e/until.sh "kwin on the bus" sh -c 'dbus-send --session --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.NameHasOwner string:org.kde.KWin | grep -q "boolean true"'
WAYLAND_DISPLAY=$SOCKET
export WAYLAND_DISPLAY
dbus-update-activation-environment WAYLAND_DISPLAY QT_QPA_PLATFORM=wayland
status=0
python3 "$@" || status=$?
exit "$status"
