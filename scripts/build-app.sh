#!/bin/bash
set -euo pipefail
project_root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$project_root"
binary="${1:-meetlocal}"
case "$binary" in
    meetlocal) name=Meetlocal; plist=Info ;;
    meety-dictate) name="Meety Dictate"; plist=Dictation ;;
    *) echo "Expected meetlocal or meety-dictate" >&2; exit 1 ;;
esac
cargo build --release --locked --bin "$binary"
target_root="$(cargo metadata --no-deps --format-version=1 | python3 -c 'import sys,json; print(json.load(sys.stdin)["target_directory"])')"
mkdir -p dist
stage="$(mktemp -d "$project_root/dist/.build.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
app="$stage/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target_root/release/$binary" "$app/Contents/MacOS/"
# Remove native debug paths before signing the final executable.
xcrun strip -S -x "$app/Contents/MacOS/$binary"
cp "packaging/$plist.plist" "$app/Contents/Info.plist"
if [[ "$binary" == meetlocal ]]; then icon=Meetlocal; else icon=Dictation; fi
cp "packaging/$icon.icns" LICENSE NOTICE.md "$app/Contents/Resources/"
# Bundle the notices from the exact native runtime Cargo resolved.
cargo metadata --locked --offline --format-version=1 --filter-platform aarch64-apple-darwin | python3 -c '
import json, sys
from pathlib import Path
crate = next(p for p in json.load(sys.stdin)["packages"] if p["name"] == "transcribe-cpp-sys")
root = Path(crate["manifest_path"]).parent
for name in ["LICENSE", "THIRD-PARTY-LICENSES.md"]:
    print((root / name).read_text())
' > "$app/Contents/Resources/transcribe-licenses.txt"
cp README.md "$app/Contents/Resources/README.md"
# FoundationModels is an optional OS-provided on-device language model. The
# helper weak-links it and checks macOS/model availability at runtime. Rust
# uses a transcript excerpt if this helper or Apple Intelligence is unavailable.
if [[ "$binary" == meetlocal ]] && xcrun swiftc -parse-as-library -O -target "$(uname -m)-apple-macos14.2" \
    scripts/title-generator.swift -o "$app/Contents/Resources/title-generator"; then
    echo "Built optional on-device title helper"
elif [[ "$binary" == meetlocal ]]; then
    rm -f "$app/Contents/Resources/title-generator"
    echo "FoundationModels helper unavailable; automatic titles use transcript excerpts" >&2
fi
python3 scripts/sign-app.py "$app"
dest="$project_root/dist/$name.app"
if [[ -e "$dest" ]]; then mv "$dest" "$stage/previous.app"; fi
mv "$app" "$dest"
echo "$dest"
