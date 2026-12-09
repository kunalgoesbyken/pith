#!/bin/sh
set -eu

name=${1:-Pith Signing}
out=${2:-pith-signing.p12}
password=${PITH_CERT_PASSWORD:?set PITH_CERT_PASSWORD to the password for the .p12}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cat > "$work/openssl.cnf" <<CONF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $name
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
CONF

openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -config "$work/openssl.cnf" \
  -keyout "$work/key.pem" -out "$work/cert.pem" 2>/dev/null
openssl pkcs12 -export -inkey "$work/key.pem" -in "$work/cert.pem" \
  -name "$name" -out "$out" -passout "pass:$password"
printf '%s\n' "wrote $out for \"$name\". Keep it: the same certificate on every release keeps the Accessibility grant."
