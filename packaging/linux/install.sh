#!/bin/sh
set -eu

repo=https://github.com/kunalgoesbyken/pith
base=${PITH_RELEASE:-$repo/releases/latest/download}
archive=pith-linux-x86_64.tar.gz
bin_dir=${XDG_BIN_HOME:-$HOME/.local/bin}
data_dir=${XDG_DATA_HOME:-$HOME/.local/share}
config_dir=${XDG_CONFIG_HOME:-$HOME/.config}
binary=$bin_dir/pith
entry=$data_dir/applications/pith.desktop
icon=$data_dir/icons/hicolor/scalable/apps/pith.svg
autostart=$config_dir/autostart/pith.desktop

say() { printf '%s\n' "$*"; }
fail() { say "pith install: $*" >&2; exit 1; }

fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$2" "$1"
  else
    fail "needs curl or wget"
  fi
}

desktop_quoted() {
  printf '"%s"' "$(printf '%s' "$1" | sed -e 's/\\/\\\\\\\\/g' -e 's/["`$]/\\\\&/g' -e 's/%/%%/g')"
}

running() {
  command -v pgrep >/dev/null 2>&1 && pgrep -x pith >/dev/null 2>&1
}

uninstall_pith() {
  rm -f "$binary" "$entry" "$icon"
  if [ -f "$autostart" ] && grep -qF "$(desktop_quoted "$binary")" "$autostart"; then
    rm -f "$autostart"
  fi
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$data_dir/applications" || true
  if running; then
    say "Pith is still running until you quit it from the tray."
  fi
  say "Pith is removed. Your settings are in $config_dir/pith and the model in $data_dir/pith; delete them too if you like."
}

install_pith() {
  [ "$(uname -s)" = Linux ] || fail "this script is for Linux"
  [ "$(uname -m)" = x86_64 ] || fail "only x86_64 builds exist for now"
  command -v sha256sum >/dev/null 2>&1 || fail "needs sha256sum"

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' INT TERM
  say "Downloading Pith"
  fetch "$base/$archive" "$work/$archive"
  fetch "$base/SHA256SUMS" "$work/SHA256SUMS"
  (cd "$work" && grep "  $archive\$" SHA256SUMS | sha256sum -c --status) || fail "the download does not match SHA256SUMS, nothing was installed"
  tar -xzf "$work/$archive" -C "$work"
  unpacked=$work/pith-linux-x86_64

  mkdir -p "$bin_dir" "$(dirname "$entry")" "$(dirname "$icon")"
  install -m 755 "$unpacked/pith" "$binary.new"
  mv -f "$binary.new" "$binary"
  install -m 644 "$unpacked/pith.svg" "$icon"
  exec_line="Exec=$(desktop_quoted "$binary") --allow-accessibility"
  while IFS= read -r line; do
    case $line in
      Exec=*) printf '%s\n' "$exec_line" ;;
      *) printf '%s\n' "$line" ;;
    esac
  done < "$unpacked/pith.desktop" > "$entry"
  chmod 644 "$entry"
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$data_dir/applications" || true

  say "Pith is installed in $binary"
  say "Open Pith from your app menu. To remove it later, run this script again with --uninstall."
  if running; then
    say "An older Pith is running. Quit it from the tray and open Pith again to use this version."
  fi
  if [ "${XDG_SESSION_TYPE:-}" = wayland ]; then
    say "This is a Wayland session. Pith works on GNOME, KDE Plasma, sway and Hyprland. On GNOME run '$binary --install-gnome-extension' once, then log out and back in. Other desktops need an X11 (Xorg) session."
    if ! command -v dbus-send >/dev/null 2>&1; then
      say "On sway and Hyprland Pith also needs dbus-send, from the dbus package (dbus-tools on Fedora)."
    fi
  fi
}

case "${1:-}" in
  --uninstall) uninstall_pith ;;
  "") install_pith ;;
  *) fail "unknown option $1 (use --uninstall to remove Pith)" ;;
esac
