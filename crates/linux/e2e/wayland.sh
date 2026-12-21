#!/bin/sh
set -e
unset DISPLAY WAYLAND_DISPLAY XDG_SESSION_TYPE SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
chmod 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless
export WLR_RENDERER=pixman
export WLR_LIBINPUT_NO_DEVICES=1
export GDK_BACKEND=wayland
export PITH_E2E_WAYLAND=1
status=0
dbus-run-session -- sh crates/linux/e2e/wayland-session.sh "$@" || status=$?
rm -rf "$XDG_RUNTIME_DIR"
exit "$status"
