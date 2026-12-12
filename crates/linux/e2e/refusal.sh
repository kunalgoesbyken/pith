#!/bin/sh
set -e
unset DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
chmod 700 "$XDG_RUNTIME_DIR"
weston --backend=headless --socket=wl-weston > "$XDG_RUNTIME_DIR/weston.log" 2>&1 &
weston=$!
trap 'kill "$weston"; rm -rf "$XDG_RUNTIME_DIR"' EXIT
sh crates/linux/e2e/until.sh "weston" test -S "$XDG_RUNTIME_DIR/wl-weston"
reason=$(WAYLAND_DISPLAY=wl-weston XDG_CURRENT_DESKTOP=niri "$1")
echo "$reason"
echo "$reason" | grep -q "Pith cannot run on niri"
echo "$reason" | grep -q "zwlr_layer_shell_v1"
echo "$reason" | grep -q "github.com/kunalgoesbyken/pith/issues"
