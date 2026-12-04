#!/usr/bin/env bash
set -euo pipefail

tag=$1
repo=$2
changelog=$3
template=$4
version=${tag#v}

lines=$(tr -d '\r' < "$changelog")

notes=$(awk -v heading="## [$version]" '
  index($0, "## [") == 1 {
    if (found) exit
    found = $0 == heading || index($0, heading " ") == 1
    next
  }
  found
' <<< "$lines" | sed -e '/./,$!d')

if [ -z "$notes" ]; then
  echo "CHANGELOG.md has no non-empty '## [$version]' section" >&2
  exit 1
fi

compare=$(awk -v key="[$version]:" '$1 == key { print $2; exit }' <<< "$lines")

case "$compare" in
  https://*"$tag") ;;
  *)
    echo "CHANGELOG.md has no link reference '[$version]: <url>' ending in $tag" >&2
    exit 1
    ;;
esac

printf "## What's new\n\n%s\n\n" "$notes"
tr -d '\r' < "$template" | sed -e "s|{{repo}}|$repo|g" -e "s|{{tag}}|$tag|g" -e "s|{{version}}|$version|g"
printf "\n**Full changelog**: %s\n" "$compare"
