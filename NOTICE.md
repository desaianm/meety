# Meety notices

Copyright © 2026 Anmol Desai. The original software and icons in this distribution are covered by the [Meety Noncommercial Use License](LICENSE). The icon source is in `scripts/icons.swift`.

Third-party software retains its respective terms. The application bundles include the transcribe.cpp license and its third-party notices in `Contents/Resources/transcribe-licenses.txt`. Rust dependency versions and sources are recorded in `Cargo.lock`. The optional downloaded models are separate from the disk image.

- [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) provides local Nano inference.
- [Cohere Transcribe 2 Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) is downloaded as [Q8 GGUF weights](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf).
- [Moonshine](https://github.com/moonshine-ai/moonshine) and [moonshine-rs](https://github.com/ghchinoy/moonshine-rs) provide optional fallback transcription.
