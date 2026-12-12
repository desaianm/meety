#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
for test in scripts/test-*.cjs; do node "$test"; done
mkdir -p test-artifacts
for test in tests/*.m; do
    output="test-artifacts/$(basename "$test" .m)-test"
    xcrun clang -fobjc-arc -Wall -Werror -mmacosx-version-min=14.2 -framework AppKit -framework ApplicationServices \
        -framework CoreAudio -framework AVFoundation -framework AVFAudio "$test" -o "$output"
    "$output"
    echo "$test passed"
done
if [[ "${1:-}" == --full ]]; then
    source scripts/release-env.sh
    root="$(cargo metadata --locked --offline --format-version 1 --filter-platform aarch64-apple-darwin | python3 -c '
import json,sys
from pathlib import Path
print(next(Path(p["manifest_path"]).parent for p in json.load(sys.stdin)["packages"] if p["name"]=="transcribe-cpp-sys"))')"
    export MEETY_JFK_WAV="$root/samples/jfk.wav"
    cargo test --locked --release -- --include-ignored
    ./scripts/package-mac.sh
    python3 scripts/test-signing.py
else
    cargo test --locked
fi
