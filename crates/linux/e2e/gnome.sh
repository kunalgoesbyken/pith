#!/bin/sh
set -e
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
XDG_RUNTIME_DIR=$(mktemp -d)
HOME=$(mktemp -d)
export XDG_RUNTIME_DIR HOME
chmod 700 "$XDG_RUNTIME_DIR"
export XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share" XDG_CACHE_HOME="$HOME/.cache"
export GSETTINGS_BACKEND=keyfile
export XDG_SESSION_TYPE=wayland
export XDG_CURRENT_DESKTOP=GNOME
export XDG_SESSION_DESKTOP=gnome
export GDK_BACKEND=wayland
export PITH_E2E_GNOME=1
status=0
dbus-run-session -- sh crates/linux/e2e/gnome-session.sh "$@" || status=$?
rm -rf "$XDG_RUNTIME_DIR" "$HOME"
exit "$status"
