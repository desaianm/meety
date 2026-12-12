#!/bin/bash
# Build both apps with a stable local identity. Never replace a running install.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname -s)-$(uname -m)" != Darwin-arm64 ]]; then
    echo "Use an Apple silicon Mac and a native terminal." >&2; exit 1
fi
for tool in python3 cargo cmake xcrun; do
    command -v "$tool" >/dev/null || { echo "Missing $tool. See README.md for prerequisites." >&2; exit 1; }
done
xcrun --find swiftc >/dev/null
xcodebuild -version >/dev/null || { echo "Install full Xcode and select it under Xcode → Settings → Locations → Command Line Tools." >&2; exit 1; }
dest="${1:-/Applications}"
mkdir -p "$dest"
[[ -w "$dest" ]] || { echo "Try ./scripts/install.sh \"\$HOME/Applications\"" >&2; exit 1; }
apps=("Meetlocal.app" "Meety Dictate.app")
for app in "${apps[@]}"; do
    if [[ -e "$dest/$app" ]]; then
        echo "Quit both apps and move $dest/$app aside before installing. Your library stays in Application Support." >&2
        exit 1
    fi
done
if [[ -z "${MEETLOCAL_SIGN_IDENTITY:-}" ]]; then python3 scripts/setup-signing.py; fi
./scripts/build-app.sh
./scripts/build-dictation.sh
for app in "${apps[@]}"; do
    ditto "dist/$app" "$dest/$app"
    codesign --verify --strict --deep "$dest/$app"
done
echo "Installed both apps in $dest. Open Meetlocal first and choose Download Nano."
