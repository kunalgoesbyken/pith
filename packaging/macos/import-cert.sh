#!/bin/sh
set -eu

p12=${1:?usage: import-cert.sh <p12 file>}
password=${PITH_CERT_PASSWORD:?set PITH_CERT_PASSWORD}
keychain=${PITH_KEYCHAIN:-pith-signing.keychain-db}
keychain_password=$(uuidgen)

security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$p12" -k "$keychain" -P "$password" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain" login.keychain-db
security find-identity -p codesigning "$keychain" | sed -n 's/.*"\(.*\)".*/\1/p' | head -n 1
