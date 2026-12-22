#!/bin/sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
binary=${1:?usage: build-app.sh <pith binary> <version> <output dir>}
version=${2:?usage: build-app.sh <pith binary> <version> <output dir>}
out=${3:?usage: build-app.sh <pith binary> <version> <output dir>}
identity=${PITH_SIGN_IDENTITY:--}
name=pith-macos-$(uname -m)
app=$out/Pith.app
archive=$out/$name.zip

say() { printf '%s\n' "$*"; }

rm -rf "$app" "$archive"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$binary" "$app/Contents/MacOS/pith"
sed -e "s/{{version}}/$version/g" "$here/Info.plist.in" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null
python3 "$here/../third-party-licenses.py" --target "$(uname -m | sed 's/arm64/aarch64/')-apple-darwin" --output "$app/Contents/Resources/THIRD-PARTY-LICENSES.txt"
install -m 644 "$here/../../LICENSE" "$here/../../THIRD-PARTY-NOTICES.md" "$app/Contents/Resources"
sh "$here/make-icon.sh" "$here/../../assets/pith.ico" "$app/Contents/Resources/Pith.icns"

if [ "$identity" = - ]; then
  say "signing ad-hoc: macOS sees every build as a different app, so the Accessibility grant will not survive an update"
else
  say "signing with $identity"
fi
codesign --force --options runtime --identifier com.pithtype.pith --sign "$identity" "$app"
codesign --verify --strict "$app"
say "designated requirement: $(codesign -d -r- "$app" 2>/dev/null)"

ditto -c -k --keepParent "$app" "$archive"
(cd "$out" && shasum -a 256 "$name.zip" > SHA256SUMS)
say "built $archive"
