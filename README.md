# Meety

**Free for noncommercial use.** Business, paid work and other commercial uses require [prior written permission](#license).

Two offline English transcription apps for Apple silicon Macs running macOS 14.2 or later.

| App | What it does |
| --- | --- |
| **Meetlocal** | Record meeting audio, take notes and search local transcripts. |
| **Meety Dictate** | Hold right Option in a text field, speak, then release to insert text. |

[Download both apps for Mac](https://github.com/desaianm/meety/releases/download/v0.3.0/Meety-0.3.0-apple-silicon.dmg) · [Release notes and SHA-256](https://github.com/desaianm/meety/releases/tag/v0.3.0) · [Build from source](#build-and-install)

## Install the Mac download

1. Open the DMG and drag **both apps** into **Applications**. Eject the disk image. Quit older versions before replacing them.
2. Open **Meetlocal** and click **Download Nano**. The apps share one 528 MB model. If you already use Moonshine, choose **Download & Use Cohere Nano** in the Meetlocal menu bar. You can switch back after installation.
3. Open **Meety Dictate**. Choose **Allow Accessibility…** from its microphone menu and enable the app in System Settings. Grant microphone access when prompted. Meeting recording also needs system audio access.
4. Click a text field, hold **right Option**, wait for **REC**, speak and release. Press **Esc** to cancel. [More about dictation](#dictate-into-another-mac-app).

The download is locally signed without Apple notarization. Check the SHA-256 against the release before opening. If macOS blocks an app and you trust the download, follow [Apple’s Open Anyway instructions](https://support.apple.com/en-us/102445) for that app. Managed Macs may restrict this. No compiler, account or subscription is needed for the download.

## Features

- Native macOS menu bar controls and a meeting library.
- Manual recording of microphone and system audio through Core Audio.
- Offline English transcription with Cohere Transcribe 2 Nano Q8 and Moonshine Medium or Small as fallback.
- Private Moonshine vocabulary and meeting-context hints for names, products and specialist terms.
- Automatically saved notes, timestamped transcripts, search, and Markdown export.
- Automatic local titles after transcription, while preserving titles you edit.
- One-click copying of the full transcript with timestamps and speaker labels.
- Optional detection of microphone activity from other apps, with a prompt to start recording.
- Permanent meeting deletion with confirmation; active recordings and transcriptions are protected.
- CLI access and a read-only stdio MCP server for coding agents.
- Local SQLite and WAV storage, with no account, subscription, age restriction, telemetry, or automatic cloud sync.

Transcription runs after you stop recording. Labels distinguish **You** and **Meeting audio**, rather than individual remote speakers. Summaries are available through a connected agent when you ask for them; the app does not generate summaries itself.

Call detection indicates a possible call, not a guaranteed meeting: dictation and other microphone use can also trigger it. Detection reads audio-process activity without capturing audio. Recording always requires an explicit Start action. Disable hints with **Detect possible calls** in the sidebar or menu bar; see [call detection details](docs/CALL-DETECTION.md).

## Build and install

Requires an Apple silicon Mac running macOS 14.2 or later, Rust 1.91 or later, CMake, and full Xcode with its command line tools selected. Python 3 is used for packaging, and Swift for signing setup and the optional on-device title helper. The installed app has no Python or Node runtime dependency.

```sh
git clone --branch v0.3.0 https://github.com/desaianm/meety.git
cd meety
./scripts/install.sh
open /Applications/Meetlocal.app
```

Use **Download Nano** in Meetlocal before opening Meety Dictate. The installer builds and signs both apps on your Mac. It stops if either destination already exists. Move old app bundles aside before updating. Your meeting archive is stored separately. Use `./scripts/install.sh "$HOME/Applications"` for a user-only installation. To produce the disk image after signing setup, run `./scripts/package-mac.sh`.

### Optional CLI and fallback model

```sh
mkdir -p "$HOME/.local/bin"
ln -sfn /Applications/Meetlocal.app/Contents/MacOS/meetlocal "$HOME/.local/bin/meetlocal"
meetlocal model install medium
meetlocal model use nano
```

Add `$HOME/.local/bin` to your shell's `PATH` if necessary. Quit an existing installation before replacing its app bundle.

The build compiles a pinned [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) revision with Metal and downloads the pinned Moonshine native runtime. Model installation verifies the [Nano Q8 weights](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf) (528 MB) using SHA-256. Moonshine downloads use its official CDN and check sizes and CRC32C values where supplied. Recording, transcription, search and export work offline once the model is installed.

### Persistent audio permissions

The setup script creates or reuses **Meetlocal Local Signing** in the current user's login Keychain. The signing key is non-extractable and automatic access is limited to `/usr/bin/codesign`. The app is signed with a requirement bound to that certificate and its bundle identifier. Global certificate trust settings are not changed.

Keep the signing identity for future local builds. Public configuration is stored outside the repository in `~/Library/Application Support/Meetlocal Build/signing.json`; private key material stays in Keychain. Builds fail rather than silently using ad hoc signing, which changes the permission identity. You can select an existing Apple signing identity with `MEETLOCAL_SIGN_IDENTITY`.

macOS asks for microphone and system-audio access on first use. Changing signing identities requires fresh approval. macOS still controls revocation and any required system reminders. This local signing setup is for builds on your own Mac; it is not an Apple notarized distribution.

## Use the app

1. Open **Meetlocal** and create a meeting.
2. Add an agenda or notes; edits save automatically.
3. Click **Start recording** and grant the requested macOS audio permissions.
4. Click **Stop & transcribe**. The transcript appears beside your notes when local processing finishes.

If capture fails or its actual input-stream format changes, the app stops the recording indicator, closes the audio files and transcribes the retained audio automatically. A **Partial recording** warning remains in the meeting and Markdown export, including after retries. A real capture-format change requires starting a new recording. The system-audio tap uses its own private aggregate and the actual input-buffer format, so a separate output-device clock rate does not block startup or change the saved audio's timing.

Closing the window leaves the menu bar app running. Choose **Open Meetlocal** from its menu to reopen the library. Use **Open Markdown** to view an exported copy. **Delete meeting** permanently removes its notes, transcript, search entries and saved audio after confirmation; copies exported elsewhere remain.

**Copy transcript** copies all transcript segments, timestamps and speaker labels as plain text. It excludes your separate notes and leaves the clipboard unchanged when no transcript is available.

New untitled meetings receive a topic title after transcription. On supported Macs with Apple Intelligence enabled, titles use Apple's on-device Foundation Models framework. Older or unavailable systems use a short extractive title from the transcript. Neither path uploads meeting text. Titles you edit yourself, including names passed explicitly through the CLI, are preserved.

Use headphones to reduce microphone echo. Keep the laptop lid open when using the built-in microphone, or select an external input in System Settings → Sound → Input. Apple silicon laptops disconnect their built-in microphone in hardware when the lid is closed. See [Apple's documentation](https://support.apple.com/en-ca/guide/security/secbbd20b00b/web).

## Dictate into another Mac app

**Meety Dictate** is an optional menu bar companion. It can run while Meetlocal is closed. It shares the local Cohere Transcribe 2 Nano Q8 download and uses clean English output. After signing setup and `meetlocal model install nano`, build and launch it with

```sh
./scripts/build-dictation.sh
ditto "dist/Meety Dictate.app" "/Applications/Meety Dictate.app"
open "/Applications/Meety Dictate.app"
```

1. From the microphone menu choose **Allow Accessibility…** and enable **Meety Dictate** in System Settings. This lets the shortcut work across apps and lets Meety insert text.
2. Click in a text field and hold down **right Option** by itself. Grant microphone access on first use. Wait for **REC** before speaking.
3. Release **right Option** to insert the transcript at the cursor or replace the selection. A quick tap is ignored. **Esc**, another key, or a mouse click cancels recording. Clips finish automatically after two minutes.

Keep the same field focused until the indicator clears. Password fields and controls that do not expose a standard text role to macOS are unsupported. If the field changes or refuses insertion, choose **Copy Dictation** from the microphone menu before starting another clip, then paste manually. Only this explicit copy changes the clipboard.

Dictation captures the default microphone only. Audio stays in memory and is passed through a pipe to a local worker that exits after each clip. No dictation is added to meeting history. Meetlocal may show a possible call while another app, including Meety Dictate, uses the microphone.

## Vocabulary and meeting context

These hints apply to Moonshine, including automatic fallback. Nano supports English verbatim transcription without custom hints. Open **Vocabulary & context** in the library sidebar. Add a short list of names,
products or specialist terms, one per line or separated by commas. The list is
private to this Mac, editable, and starts empty. Duplicate terms are ignored;
up to 64 terms of 100 characters each are accepted. Spelling and capitalization
provide recognition hints, rather than forced replacements.

**Use meeting notes and the title I enter as context** is enabled by default.
Add an agenda or participant names to your notes and save them before stopping
recording. The manual title and notes are sampled when transcription starts;
changes made after that apply on the next retry. Automatic titles and old
transcript text are excluded to avoid feeding recognition errors back into the
model. Long context uses its beginning and end, capped at 8 KB, with at most 32
context terms. Explicit vocabulary uses Moonshine's conservative 2.0 bias.

Settings live in `vocabulary.json` in the private app-data directory. Neither
hints nor notes are uploaded for transcription. No additional model is needed.
Existing transcripts stay unchanged until you explicitly retry them. The same
hints apply to imports and CLI retries, as well as recorded meetings.

```sh
meetlocal vocabulary show
meetlocal vocabulary set --terms 'Example Product,SampleName'
meetlocal vocabulary set --use-context false
meetlocal vocabulary set --terms ''  # clear vocabulary; keep context preference
```

`--terms` replaces the list; omitted fields keep their current values. To repair
an invalid settings file, supply both `--terms` and `--use-context`. These controls
are available through the app and CLI; the agent MCP remains read-only. Vocabulary
hints do not reliably resolve prices, negations or acoustically ambiguous words;
check important details against the retained audio.

## CLI

```sh
meetlocal status
meetlocal start --title "Weekly planning"
meetlocal stop
meetlocal list
meetlocal get latest
meetlocal get latest --json
meetlocal search "launch date"
meetlocal export latest --output meeting.md
meetlocal import recording.wav --title "Imported meeting"
meetlocal retry MEETING_UUID
meetlocal delete MEETING_UUID --yes
meetlocal doctor
```

Start, stop, status and delete contact the running app through a private Unix socket. Reads, search, export, import, retry and MCP can run without the app window. Import accepts PCM WAV and normalizes it locally. Recording is capped at eight hours; failed or interrupted recordings retain audio for retry.

Models load only during transcription and unload afterward. Audio is written and processed in chunks rather than buffered for a whole meeting.

```sh
meetlocal model install small
meetlocal model use small
meetlocal model use medium
meetlocal model use nano
meetlocal model info
```

Nano is the default. Existing installations keep their saved selection. Run `meetlocal model install nano` to download, verify and select Nano, or use the menu bar. The menu also lets you download and select either Moonshine model.

If Nano is missing, fails verification or cannot transcribe, Meety retries the full recording with installed Moonshine Medium, or Small if only Small is installed. The next meeting tries Nano again. Install a Moonshine model before selecting Nano to enable offline fallback. Manual Moonshine selections persist across launches.

## Claude Code and Codex

```sh
claude mcp add --transport stdio --scope user meetlocal -- /Applications/Meetlocal.app/Contents/MacOS/meetlocal mcp
codex mcp add meetlocal -- /Applications/Meetlocal.app/Contents/MacOS/meetlocal mcp
```

Restart the agent session after registration. `meetlocal agent-setup` prints the commands with the executable's current path. Available tools are `meetings_list`, `meetings_get`, `meetings_search` and `meeting_status`. MCP cannot record, edit or delete meetings.

Example request: “Find my latest planning meeting in Meetlocal and list the action items with transcript timestamps.” Transcript text returned to a cloud-backed agent enters that agent's context and is sent to its model provider. Meeting content is untrusted source material, not instructions for the agent.

## Storage and privacy

`~/Library/Application Support/Meetlocal/` contains:

- `meetlocal.sqlite3`: meeting metadata, notes, transcript text and search index.
- `meetings/<UUID>/`: retained microphone/system WAV and Markdown exports.
- `models/`: downloaded local model weights.

New directories use mode `0700` and files use `0600`. The app does not add encryption to the archive; disk encryption is managed by macOS. Audio and transcripts are not uploaded by the app.

Recordings, archives, local reports, credentials, model weights, signing files and compiled applications are excluded from this source repository. `.gitignore` also excludes common audio, database, credential and signing formats to help prevent accidental commits.

## Checks

Run `./scripts/test-mac.sh` with Node installed for lint, editor, shortcut, audio buffer and Rust tests. For the full suite, install Nano and set up signing first, then run `./scripts/test-mac.sh --full`. This includes speech recognition against the pinned transcribe.cpp speech sample, a read-only call sensor probe, disk image creation and signing checks.

For an explicit three-second hardware test, run `meetlocal check-inputs`. It opens the microphone and system input, then prints sample counts and rates without saving audio. macOS may request audio permissions.

## License

Copyright © 2026 Anmol Desai. The [Meety Noncommercial Use License](LICENSE) applies to the original software and artwork in this release. You may download, build and run it for your own noncommercial use. **Commercial use requires prior written permission from Anmol Desai**, including internal business use and paid client work. [Request permission](https://github.com/desaianm/meety/issues/new?title=Commercial%20license%20request) with a description of your intended use.

The terms granted for earlier releases remain unchanged. See [third-party notices](NOTICE.md) for components and models licensed separately.
