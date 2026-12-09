#!/bin/sh
set -e
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
chmod 700 "$XDG_RUNTIME_DIR"
export XDG_SESSION_TYPE=wayland
export XDG_CURRENT_DESKTOP=KDE
export QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1
export QT_ACCESSIBILITY=1
export KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
export KWIN_XKB_DEFAULT_KEYMAP=1
export XKB_DEFAULT_LAYOUT=us
export GDK_BACKEND=wayland
export PITH_E2E_KDE=1
status=0
dbus-run-session -- sh crates/linux/e2e/kde-session.sh "$@" || status=$?
rm -rf "$XDG_RUNTIME_DIR"
exit "$status"
