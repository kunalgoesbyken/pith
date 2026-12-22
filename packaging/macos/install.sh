#!/bin/sh
set -eu

repo=https://github.com/kunalgoesbyken/pith
base=${PITH_RELEASE:-$repo/releases/latest/download}
archive=pith-macos-arm64.zip
bundle_id=com.pithtype.pith
apps_dir=${PITH_APPLICATIONS:-$HOME/Applications}
app=$apps_dir/Pith.app
staged=$app.new
agent=$HOME/Library/LaunchAgents/com.pithtype.pith.plist

say() { printf '%s\n' "$*"; }
fail() { say "pith install: $*" >&2; exit 1; }

running() {
  pgrep -x pith >/dev/null 2>&1
}

requirement() {
  codesign -d -r- "$1" 2>/dev/null
}

reset_permissions() {
  say "This build is signed differently from the one it replaces. macOS ties the Accessibility permission to the signature, so the old entry would stay ticked and stop working. Clearing it so macOS asks again."
  for service in Accessibility ListenEvent; do
    tccutil reset "$service" "$bundle_id" >/dev/null 2>&1 || say "Could not clear $service. In System Settings > Privacy & Security, remove Pith from that list and open Pith again."
  done
}

uninstall_pith() {
  if running; then
    pkill -x pith || true
  fi
  rm -rf "$app"
  rm -f "$agent"
  say "Pith is removed. Your settings and model are in ~/Library/Application Support/pith; delete them too if you like."
}

install_pith() {
  [ "$(uname -s)" = Darwin ] || fail "this script is for macOS"
  [ "$(uname -m)" = arm64 ] || fail "only Apple silicon builds exist for now"

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' INT TERM
  say "Downloading Pith"
  curl -fsSL -o "$work/$archive" "$base/$archive"
  curl -fsSL -o "$work/SHA256SUMS" "$base/SHA256SUMS"
  (cd "$work" && grep "  $archive\$" SHA256SUMS | shasum -a 256 -c >/dev/null 2>&1) || fail "the download does not match SHA256SUMS, nothing was installed"

  ditto -x -k "$work/$archive" "$work/unpacked"
  was_running=false
  if running; then
    was_running=true
    pkill -x pith || true
  fi
  previous=
  [ ! -d "$app" ] || previous=$(requirement "$app" || true)
  mkdir -p "$apps_dir"
  rm -rf "$staged"
  mv "$work/unpacked/Pith.app" "$staged"
  xattr -dr com.apple.quarantine "$staged" 2>/dev/null || true
  rm -rf "$app"
  mv "$staged" "$app"
  [ -z "$previous" ] || [ "$previous" = "$(requirement "$app" || true)" ] || reset_permissions

  say "Pith is installed in $app"
  say "Pith is not notarized by Apple. This script checked the download against SHA256SUMS and cleared its quarantine flag, so macOS does not run its own Gatekeeper check on it."
  say "Opening it now. Allow Accessibility for Pith in System Settings > Privacy & Security when macOS asks."
  say "To remove it later, run this script again with --uninstall."
  open "$app"
  [ "$was_running" = false ] || say "The older Pith was restarted."
}

case "${1:-}" in
  --uninstall) uninstall_pith ;;
  "") install_pith ;;
  *) fail "unknown option $1 (use --uninstall to remove Pith)" ;;
esac
