#!/bin/sh
set -eu

ico=${1:?usage: make-icon.sh <ico file> <output icns>}
out=${2:?usage: make-icon.sh <ico file> <output icns>}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
iconset=$work/Pith.iconset
mkdir "$iconset"

python3 - "$ico" "$work/base.png" <<'PY'
import struct
import sys

data = open(sys.argv[1], "rb").read()
count = struct.unpack("<H", data[4:6])[0]
frames = []
for index in range(count):
    entry = data[6 + 16 * index : 22 + 16 * index]
    width, _, _, _, _, _, size, offset = struct.unpack("<BBBBHHII", entry)
    frame = data[offset : offset + size]
    if frame.startswith(b"\x89PNG"):
        frames.append((width or 256, frame))
open(sys.argv[2], "wb").write(max(frames)[1])
PY

render() { sips -z "$1" "$1" "$work/base.png" --out "$iconset/$2.png" >/dev/null; }
render 16 icon_16x16
render 32 icon_16x16@2x
render 32 icon_32x32
render 64 icon_32x32@2x
render 128 icon_128x128
render 256 icon_128x128@2x
render 256 icon_256x256
iconutil -c icns "$iconset" -o "$out"
