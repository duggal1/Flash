# AGENTS.md

The map for anyone changing Flash. Keep it current when the architecture changes.

## Rules that do not change

0. **Nothing decides what a person meant except the planner.** No phrase tables, word lists, instant routes or regexes on
   their words or on the planner's words. The only words matched in code are “stop”, “stop talking” and “stop the voice” (`control.rs`).
1. The planner is **Claude Code Haiku 5.5** at low effort, with Codex available only by explicit selection. No realtime cloud
   voice service, no API keys. Everything runs on the existing stack.
2. **Never ask the person anything**, except before spending money or erasing for good. The planner judges that and writes
   `confirm`. No code checks it. Passwords are handed to the person (`handoff`), never typed.
3. A task is **done only when its result was seen**. Never stop halfway.
4. One microphone, opened once. “Stop” ends work, never the microphone. The pill face pauses
   hearing without closing the microphone, so resuming is instant.
5. Speak short sentences as they arrive. Give the requested detail without canned acknowledgments.
6. Flash’s cursor shows whenever it works, never in the settings window.
7. **Measure or say it is unmeasured.** Never weaken a test, fake a result or claim what was not seen.
   Test headlessly by default.

## How a request flows

```
Mic ─ native/Audio.swift ─ Input.mm ring ─ flash_sample ─ Runtime::audio
        └─ engine/src/hearing.rs: endpointing, Nemotron 3.5 ASR Streaming 0.6B, echo checks
              └─ control.rs: stop, stop talking
              └─ everything else ─ agent.rs: unbounded speech and child queues, hardware-sized concurrency with a reserved speech slot and event-driven wakeups
                    ├─ brain.rs: a warm Claude session per task (pool), streaming replies
                    ├─ script.rs: one command per line, run as soon as each line is complete
                    ├─ memory.rs: facts + journal added to every new request
                    └─ Host::native(JSON) ─ src-tauri ─ flash_call ─ native/Bridge.swift
                          ├─ Hands.swift: read the screen (accessibility tree), act, windows
                          ├─ Sketch.swift: drawing overlay on the live screen
                          └─ Display/FloatView/Cursor: pill, task cards, Flash's cursor
Opt-in Mac sound ─ native/Room.swift (system audio tap) ─ flash_sound ─ room.rs
        └─ Nemotron system audio stream ─ “was that the video?” check, captions, `hear`
Speech out ─ hearing.rs phrases ─ FlashVoice (speech-worker, Phonon) ─ Audio.play
```

## Engine (`engine/`, crate `flash-engine`)

| File | Owns |
|---|---|
| `runtime.rs` | `Runtime` state, `Host` trait, microphone state (`mic`, `deaf`), stop/hush, settings |
| `hearing.rs` | The ear and speaker threads, queued model replies, own-voice and Mac-sound filtering |
| `vision.rs`, `tracking.rs` | Solid colour regions from a frame, proof that the clicked spot itself changed, and repeated clicks on one moving marker from a single planner reply. Flash stops on any ambiguity. |
| `recognition.rs` | Resident Nemotron worker, isolated command, confirmation and system audio streams, recovery after worker loss |
| `room.rs` | The Mac’s own sound: lazy recogniser, recent lines, captions, `replayed()` |
| `agent.rs` | Task threads, shared mouse and keyboard (`grab`/`free`), window homes and tiling, done rules, steering. The second streamed task line starts the first two workers. Sustained scrolling yields input every 100 ms and defers automatic tiling until the last scroll finishes. Parents release their session and slot before joining child outcomes. A cancelled parent also cancels queued children. One task line beside steps of its own also starts a child. Physical input is FIFO. |
| `brain.rs` | Planner rules (`RULES`), session pool (`SPARES`, `KEEP`, `ROTATE`), `prepare` (opens sessions while a sentence is still being spoken, sends nothing, extras leave after `IDLE`), explicit Codex selection, personality |
| `plan.rs` | Steps written before their screen exists: following the new window, `press NAME near WORDS`, `gather`, and `prove`, which checks a finished request against the live screen without a planner call |
| `script.rs` | The command language and its parser |
| `memory.rs` | `memory.txt` facts and `journal.txt` history; `remember`, `forget`, `recall` |
| `sessions.rs` | Reads Claude Code and Codex transcripts for `agents` |
| `shell.rs` | `run` inside the macOS read-only sandbox, `change` without any limit |
| `control.rs` | “Stop” (also “stop talking”, “stop the voice”), the only matched words. It ends the voice and all work together, on the partial transcript |
| `speech.rs`, `voice.rs`, `metal.rs` | Endpointing, phrase chunking, immediate streaming and one finish per utterance, resident worker protocol |
| `assets.rs`, `proposals.rs` | Model downloads with pinned checksums; staged code proposals |

Commands the planner can send (see `RULES` in `brain.rs` for the exact wording): `open`, `quit`,
`click`, `double`, `right`, `move`, `drag`, `draw`, `scroll`, `type`, `key`, `hold`, `window`,
`appearance`, `point`, `sketch`, `run`, `change`, `say`, `confirm`, `handoff`, `wait`, `look`,
`done`, `ignore`, `task`, `steer`, `stop`, `later`, `code`, `flash`, `hear`, `captions`, `agents`,
`remember`, `forget`, `recall`, `press`, `gather`.

One reply plans the whole request. `private` keeps a request out of the journal when the planner hears a password in it. `answer` passes on a yes or no. `press` finds its
control by name when its turn comes, so it may target a page nobody has seen yet. Numbers from a list never may.
`gather N` scrolls and reads N screens in one step. `say` and `done` are held until `prove` has seen the result; otherwise
the planner gets the new screen. `done` with no step and no words is refused, and the card
says “Not finished” after two refusals. That is a check on facts, never on wording.

The planner can emit `badges`, `badge`, `button`, `field` and `wheel` for standalone Accessibility actions (`shortcuts.rs`).
One reply may hold a whole form: field, type, field, type, button. Every control after the first is
read again (`still_there`) and used only if the same role, name and place still match exactly once.
A field's focus is confirmed by native code, so typing may follow it. After a button only another
checked control may follow. Typing and keys wait until the planner has seen the result.
`button`, `field` and `badge` end a task only when no other step follows them.
The model's `guide` line locks the remaining task to point, say, look and done. The user wording alone does not enforce this. The first exact click on a
supported control uses a private snapshot key. Native code consumes the key before checking
identity, window, label, frame, visibility and enabled state. A refused press must never fall
through to a physical click. The shared input lock still covers foreground actions. A separate
navigation path handles four keys in single-window background apps. Real app support is unverified.

## Native (`native/`)

| File | Owns |
|---|---|
| `Bridge.swift` | `flash_call` JSON router, global input monitor, launch-time setup |
| `Hands.swift` | Screen reading, clicking, typing, scrolling, opening, window focus and tiling. readWindow binds background AX reads to a PID and window without touching the foreground display transform. scrollSlice rechecks the window, geometry and hit target. |
| `ScreenChanges.swift` | ScreenCaptureKit motion markers and asynchronous encoding during visual tasks. One pending buffer replaces older work. The planner receives the latest valid encoded frame at decision boundaries. Capture timestamps, window identity and display revisions guard against stale observations. Protected reads and shutdown clear the stream. `observe` starts it with the first spoken words, never while a password field has focus. It stays up through every task and ends after 60 unused seconds, or at once on stop. |
| `Picture.swift` | One in-memory encoded picture. Reuse requires the same display, dimensions, row stride and exact bytes. Clear on observation shutdown. |
| `Press.swift` | One-use AXPress targets, hit testing and the 25-second numbered overlay |
| `Sketch.swift` | The drawing overlay. `offscreen` renders without a window for tests |
| `Cursor.swift` | Flash’s cursor; `holding` keeps it up while any task works |
| `Display.swift`, `FloatView.swift`, `Glass.swift`, `Shapes.swift` | Pill, task cards, captions card, glass rendering; `Shapes.swift` is generated by `scripts/paths.mjs` |
| `Display.swift` `Setup` | Setup helpers: glide beside System Settings, drag Flash.app into a privacy list, move a downloaded copy into Applications |
| `Audio.swift`, `Input.mm`, `InputQueue.hpp` | Duplex VoiceProcessingIO only, bounded ring delivery and device recovery |
| `Room.swift` | Opt-in system audio tap of every app except Flash (macOS 14.2+) |
| `Permissions.swift` | “Allow all”: every macOS permission Flash can use |
| `nemotron.cpp`, `decoder.hpp` | One resident model, isolated cache-aware streams per utterance and lane |

Swift calls into Rust through `native/Callbacks.h`; symbols match by name only, so rename both sides.

## App shell and settings

`src-tauri/src/diagnostics.rs` records bounded local timings and interrupted task IDs, without request text, screen contents or voice samples. A restart reports interruptions without automatically replaying those tasks. Permission handoffs have a separate resume path.

`src-tauri/src/main.rs` owns the runtime, the Tauri commands (`boot`, `settings`, `setup_action`,
`choose`, `preview_voice`, …) and the C callbacks. `trial.rs` (feature `trial`) hears lines from a
file on the real desktop for end-to-end runs: `Flash --try FILE`. `ui/main.tsx` is the whole
General, Voice and Permissions tabs and setup flow (`ui/Setup.tsx` holds the setup scenes): planner, theme, personality and instructions, voice, sensitivity, permissions,
memory, code folder.

## Build and test

```sh
bash scripts/mac.sh                                    # Flash.app (FLASH_FEATURES=trial for the test runner)
npm test && npm run build                              # contracts + settings UI
cargo test --manifest-path engine/Cargo.toml --locked  # portable engine
FLASH_SDK=$PWD/.sdk/stream cargo test --manifest-path engine/Cargo.toml --features native
```

All 500 use cases on a pretend Mac: `tests/cases/run.sh BINARY NEW_FOLDER [cases]`, see `tests/README.md`. Headless runs that
use the planner must set `FLASH_SHELL=tests/cases/shell`, so no command it writes reaches the real Mac.

Headless real-model check: `engine/examples/ask.rs` runs the real planner against a pretend
desktop (`FLASH_SKETCH`, `FLASH_ITEMS`, `FLASH_SHOW_REPLIES`). Headless drawing check:
`tests/SketchShots.swift` renders sketch lines to PNG frames. See `tests/README.md`.

## Docs

`docs/plan.md` product contract · `docs/principles.md` working culture · `docs/use-cases.csv`
500 requirements (none proven end to end) · `docs/reports/` failures, regressions, features and
handoff · `docs/history/` superseded designs and old measurements, provenance only.
