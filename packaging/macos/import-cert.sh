#!/bin/sh
set -eu

p12=${1:?usage: import-cert.sh <p12 file>}
password=${PITH_CERT_PASSWORD:?set PITH_CERT_PASSWORD}
keychain=${PITH_KEYCHAIN:-pith-signing.keychain-db}
keychain_password=$(uuidgen)

security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$p12" -k "$keychain" -P "$password" -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain" login.keychain-db

valid_identity() {
  security find-identity -v -p codesigning "$keychain" | sed -n 's/.*"\(.*\)".*/\1/p' | head -n 1
}

identity=$(valid_identity)
if [ -z "$identity" ]; then
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  security find-certificate -p "$keychain" > "$work/cert.pem"
  sudo security add-trusted-cert -d -r trustRoot -p codeSign -k /Library/Keychains/System.keychain "$work/cert.pem" >/dev/null
  identity=$(valid_identity)
fi
[ -n "$identity" ] || { echo "import-cert: no valid code signing identity in $keychain" >&2; exit 1; }
printf '%s\n' "$identity"
