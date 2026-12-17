# Flash

A voice-first agent that uses your Mac for you. Talk, and it opens, clicks, types, scrolls,
draws and finishes the job, several jobs at once, each in its own window. It was built for
people who cannot use a keyboard: after one setup, everything works by voice.

Speech recognition and the voice run on the Mac. Claude Code (Haiku) plans each step, with
Codex as an automatic fallback. There is no realtime cloud voice service and no API key.

> Development build for Apple Silicon. Ad-hoc signed and not notarized.
> See [docs/reports](docs/reports) for what works, what fails and what is next.

## What it does

| | |
|---|---|
| **Hands-free** | One microphone, always open. Tap the face to stop hearing instantly, tap again to listen instantly. “Stop” ends work, never the microphone. |
| **Many tasks at once** | Up to six requests run in parallel, each with its own planner session and its own window, laid out side by side. One sentence with several requests is split by itself. “Stop 2” or a correction steers one task. |
| **Uses the whole Mac** | Clicks, scrolls, typing, keys, drags, windows, apps, links, AppleScript, shell commands, screenshots, screen recordings and settings. One “Allow all” asks macOS for every permission. |
| **Finishes the job** | A task ends only when its result is seen on screen. It never asks questions, except before spending money or erasing something for good. Passwords are always handed to you. |
| **Draws on the screen** | Diagrams and pictures drawn live on top of whatever is open: boxes, arrows, text, brush strokes, airbrush, glows and see-through colours. Say “on a whiteboard” for a clean sheet. |
| **Remembers you** | Your name, people, preferences and routines, plus a journal of everything you did together. “What did we do yesterday?” and “when is mom’s birthday?” just work. Both are plain text files you can open and edit. |
| **Personal** | Pick a personality (friendly, flirty, calm, witty, direct) and add your own instructions. Replies stay short: 5 to 8 words on average, never more than 20. |
| **Ignores your videos** | Flash hears the Mac’s own sound separately, so a YouTube video is never taken for you talking. Ask, and it shows live captions or transcribes what was said. |
| **Watches your agents** | “Check my agents” reports what each Claude Code and Codex session finished. “Prompt that” reads the session and writes its next prompt. |
| **Themes** | Flash pink, Ember, Citrine, Jade, Lagoon, Iris and Graphite recolour the settings, the pill and the cursor. |

## Build

Requires macOS 14.2 or later on Apple Silicon, the Xcode command line tools, Rust and Node 22.12 or later.
Sign in to Claude Code (and optionally Codex) first.

```sh
bash scripts/mac.sh        # builds Flash.app
open Flash.app
```

`bash scripts/mac.sh dmg` also makes a drag-install image. Set `FLASH_SIGN_IDENTITY` to sign with
your own key. On first launch Flash downloads about 1 GB of checksum-pinned speech models into
`~/Library/Application Support/studio.flash.desktop/Models-v1`.

## Test

```sh
npm test && npm run build                                   # contracts and the settings window
cargo test --manifest-path engine/Cargo.toml --locked       # portable engine
FLASH_SDK=$PWD/.sdk/stream cargo test --manifest-path engine/Cargo.toml --features native   # the agent loop, simulated desktop
```

Everything above is headless. [tests/README.md](tests/README.md) covers the real-model and drawing checks.

## Layout

```
engine/        Rust core: hearing, planning, tasks, memory, safety (crate flash-engine)
src-tauri/     App shell: owns the engine, bridges to Swift, settings commands
native/        Swift and C++: screen reading, input, drawing overlay, pill, audio, speech workers
speech-worker/ Phonon text to speech worker
ui/            Settings window (React)
scripts/       Build, packaging and code generation
tests/         Contract, UI and native harnesses
docs/          Plan, principles, reports and history
```

[AGENTS.md](AGENTS.md) is the detailed map for anyone, human or agent, changing the code.

## Privacy

Speech is decoded on the Mac. Requests, what is on screen and your memory file go to the planner
you chose. The Mac’s own sound is recognised locally and kept in memory for two minutes only.
Nearby speech can trigger commands: there is no speaker check. Memory lives in
`memory.txt` and `journal.txt` in the folder above. Settings → Memory opens them.

## License

[MIT](LICENSE). Third-party components keep their own licenses: see
[docs/licenses/THIRD-PARTY.md](docs/licenses/THIRD-PARTY.md).
