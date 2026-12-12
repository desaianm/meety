#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/release-env.sh
./scripts/build-app.sh
./scripts/build-dictation.sh
version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' packaging/Info.plist)"
image="Meety-$version-apple-silicon.dmg"
stage="$(mktemp -d "$PWD/dist/.image.XXXXXX")"
chmod 755 "$stage"
trap 'rm -rf "$stage"' EXIT
for name in "Meetlocal.app" "Meety Dictate.app"; do
    app="$stage/$name"
    ditto --norsrc "dist/$name" "$app"
    codesign --verify --strict --deep "$app"
    plist="$app/Contents/Info.plist"
    [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" == "$version" ]]
    bin="$app/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$plist")"
    lipo "$bin" -verify_arch arm64
    if LC_ALL=C grep -aFq "$HOME/" "$bin"; then echo "Found a local home path in $name" >&2; exit 1; fi
    if otool -L "$bin" | tail -n +2 | grep -vE '^[[:space:]]+(/System/|/usr/lib/)'; then
        echo "Unexpected runtime dependency in $name" >&2; exit 1
    fi
done
cp "packaging/Start Here.html" "$stage/"
cp LICENSE "$stage/License.txt"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname "Meety $version" -srcfolder "$stage" "dist/$image"
hdiutil verify -quiet "dist/$image"
cd dist
shasum -a 256 "$image" > "$image.sha256"
cat "$image.sha256"
