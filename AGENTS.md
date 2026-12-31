# AGENTS.md

The map for anyone changing Flash. Keep it current when the architecture changes.

## Rules that do not change

0. **Nothing decides what a person meant except the planner.** No phrase tables, word lists, instant routes or regexes on
   their words or on the planner's words. The only word matched in code is the “stop” that ends dictation (`control.rs`).
1. The planner is **Codex GPT-6.1 Terra** on Fast with low reasoning effort by default. Claude Code Haiku 5.5 remains selectable. No realtime cloud
   voice service, no API keys. Everything runs on the existing stack.
2. **Never ask the person anything**, except before spending money or erasing for good. The planner judges that and writes
   `confirm`. No code checks it. Passwords are handed to the person (`handoff`), never typed.
3. A task is **done only when its result was seen**. Never stop halfway: opened is not used, typed is not sent. `done` is a claim, and the planner checks
   every part of their words against the new screen before it counts. After three failed ways it gets one last, different one.
4. One microphone, opened once. Any word from the person silences Flash at once (`interrupt`) and ends an answer that is only talk; work goes on. The pill face pauses
   hearing without closing the microphone, so resuming is instant.
5. One voice for all tasks: one finishes talking before the next begins (`Floor` in `hearing.rs`), and no task repeats what another said. Speak short sentences as they arrive: one when work starts, one when it ends. Give the requested detail without canned acknowledgments.
6. Flash’s cursor shows whenever it works, never in the settings window.
7. **Measure or say it is unmeasured.** Never weaken a test, fake a result or claim what was not seen.
   Test headlessly by default.

## How a request flows

```
Mic ─ native/Audio.swift ─ Input.mm ring ─ flash_sample ─ Runtime::audio
        └─ engine/src/hearing.rs: endpointing, Nemotron 3.5 ASR Streaming 0.6B, echo checks
              └─ interrupt: their first word silences Flash
              ├─ explicit Review mode only ─ reviews.rs ─ planner ─ review_worker.rs ─ review/worker.ts
              └─ ordinary requests ─ agent.rs: unbounded speech and child queues, hardware-sized concurrency with a reserved speech slot and event-driven wakeups
                    ├─ brain.rs: a warm planner session per task (pool), streaming replies
                    ├─ script.rs: one command per line, run as soon as each line is complete
                    ├─ memory.rs: facts + journal added to every new request
                    └─ Host::native(JSON) ─ src-tauri ─ flash_call ─ native/Bridge.swift
                          ├─ Hands.swift: read the screen (accessibility tree), act, windows
                          └─ Display/FloatView/Cursor: pill, task cards, Flash's cursor
Opt-in Mac sound ─ native/Room.swift (system audio tap) ─ flash_sound ─ room.rs
        └─ Nemotron system audio stream ─ “was that the video?” check, captions, `hear`
Speech out ─ hearing.rs phrases ─ FlashVoice (speech-worker, Phonon) ─ Audio.play
```

## Engine (`engine/`, crate `flash-engine`)

| File | Owns |
|---|---|
| `runtime.rs` | `Runtime` state, `Host` trait, microphone state (`mic`, `deaf`), stop/hush, settings |
| `reviews.rs`, `review_worker.rs`, `review_rules.txt` | Scoped planner, ordered decisions, review generations, selective cancellation, private recording interval and child worker protocol |
| `panes.rs` | Ordinary Rex access. Bind the observed session, window, block and foreground process. Recheck before input. Output changes alone cannot establish success. No Rex access in Review. |
| `hearing.rs` | The ear and speaker threads. A sentence ends after 350 ms of quiet, judged against the room and their own voice, or 1.1 s after its last new word when sound goes on. Going on within 2.5 s takes the first half back (`take_back`), unless it already acted, and runs both as one request. Pre-roll gives the decoder context and does not advance the silence budget. A transcript event has the final segment in `value` and the full resumed request in `request`. Queued model replies, own-voice and Mac-sound filtering |
| `vision.rs`, `tracking.rs` | Solid colour regions from a frame, proof that the clicked spot itself changed, and repeated clicks on one moving marker from a single planner reply. Flash stops on any ambiguity. |
| `recognition.rs` | Resident Nemotron worker, isolated command, confirmation and system audio streams, recovery after worker loss |
| `room.rs` | The Mac’s own sound: lazy recogniser, recent lines, captions, `replayed()` |
| `agent.rs` | Task threads, shared mouse and keyboard (`grab`/`free`), window homes and tiling, done rules, steering. The second streamed task line starts the first two workers. Sustained scrolling yields input every 100 ms and defers automatic tiling until the last scroll finishes. It also holds still while a newer request is working on that window (`wanted`), so “save this one” means the one they see. A `wheel` ends a request only together with `done`. A new request takes its first look without waiting for the hands (`glance`), so a page that is slow to open in one task never holds up another. Windows are laid out again only when the set of them changed (`tiled`). Parents release their session and slot before joining child outcomes. A cancelled parent also cancels queued children. One task line beside steps of its own also starts a child. Physical input is FIFO. |
| `checklist.rs` | The planner lists shared work with `item`, records per-item evidence with `verified N TEXT` after an observation, and steers a live task. `steer N TEXT` also restores one of four unfinished non-private lists in this process. Explicit global stop clears them. |
| `brain.rs` | Planner rules (`RULES`), session pool (`SPARES`, `KEEP`, `ROTATE`), `prepare` (opens and greets sessions while a sentence is still being spoken, extras leave after `IDLE`). A session whose reply held hidden thinking keeps thinking on every later reply, which doubles the wait, so it is never reused: a spare takes over in the middle of the task with what was written so far. Codex runs as warm `codex app-server` sessions in the same pool (`codex exec` cost 5 to 7 s a reply), without the person's own Codex hooks, notifications and tool servers |
| `plan.rs` | Steps written before their screen exists: following the new window, `press NAME near WORDS`, `gather`, and `prove`, which checks a finished request against the live screen without a planner call |
| `chess.rs` | The whole rules of chess (perft-checked), verified on-demand Stockfish 19 Lite (stockfish.rs, requires Node), an optional absolute FLASH_UCI_ENGINE override (uci.rs) with the Mac’s chess engine as fallback, and `chess`: Chess.app through its named squares, or a board found in the picture by its stripes, played to the end of the game without a planner call |
| `script.rs` | The command language and its parser. A bare `cmd+r` is that key, and `open -a Safari` is `open Safari` |
| `memory.rs` | `memory.txt` facts and `journal.txt` history; `remember`, `forget`, `recall` |
| `sessions.rs` | Reads Claude Code and Codex transcripts for `agents` |
| `sounds.rs` | Sounds that are not words: an encoder (a sharp sound becomes an 18-byte code of spectrum shape, decay and length) and a streaming ear on the microphone that finds sharp, short sounds and names the nearest learned one, or none. `sound NAME` learns from one example (`sounds.txt`); afterwards each one reaches the planner as their words `(sound NAME)`. Never while Flash speaks, while paused or while dictating. What it means is the planner's (`remember`) |
| `trace.rs` | The flight recorder: `Traced` wraps the host, `note` and `think` add the planner's side |
| `shell.rs` | `run`: the person's whole shell, with no sandbox, at their request. Only the planner's `confirm` stands before spending or erasing for good |
| `control.rs` | The “stop” that ends dictation. Outside dictation, “stop” goes to the planner |
| `speech.rs`, `voice.rs`, `metal.rs` | Endpointing, phrase chunking, immediate streaming and one finish per utterance, resident worker protocol |
| `assets.rs`, `proposals.rs` | Model downloads with pinned checksums; staged code proposals |

Commands the planner can send (see `RULES` in `brain.rs` and the available tasks, pending question and Mac audio state in `agent.rs`): `open`, `quit`,
`click`, `double`, `right`, `move`, `drag`, `draw`, `scroll`, `type`, `key`, `hold`, `window`,
`arrange`, `appearance`, `point`, `fill`, `split`, `tabs`, `tab`, `shot`, `film`, `attach`, `sound`, `menu`, `stuck`, `run` (`change` is the same), `progress`, `say`, `confirm`, `handoff`, `wait`, `look`,
`done`, `ignore`, `item`, `verified`, `task`, `steer`, `stop`, `later`, `code`, `flash`, `hear`, `captions`, `agents`,
`remember`, `forget`, `recall`, `press`, `gather`, `add`, `close`, `search`, `talk`, `tap`, `grid`, `python`, `chess`, `sudoku`.

**Shared work.** A single list stays in one task while moving between apps. Unverified items prevent ordinary completion. `task` still runs independent work concurrently. Hide ordinary task cards by default (`FloatModel.showTaskDeck`), keeping the pill, approvals and captions. Flash must never traverse its own AX tree from worker threads. Coordinate clicks require a hit in the expected window.

**Pages.** Flash remembers the tabs it opened (`Runtime::pages`). A task goes on in its own tab, the next request in the last one on the
same site, and only `add` keeps another one open. `split` moves what is there and opens only what is missing. `close mine` closes Flash's own pages, never theirs.

**Claims.** `talk` is an answer, `say` is a report of work. A `say` with no work behind it in the whole request goes back to the planner once (`returned`)
and is not heard. An address that fills something in (`draft`) never proves itself: a mail that only opened was once called sent. `attach` waits for a
cursor in a text and looks for the attachment afterwards. Lines written after the point where a reply stopped are listed as not run.

**Sending once.** Words entered with Return or a button are kept with their time (`entered`). While they still stand in their box a slow site is sending them: another Send, Return or `done` waits for that first (`still_sending`), so nothing goes twice, and words already in the box are never typed again. `done` with words still in the box is refused, after 2 s when a send button stands beside it (Return only made a new line), otherwise after the slow-site wait. `fill` counts as sent when the words show on the page, the page announces it, or the box let go of them with nothing new said; `TEXT\n` sends with Return.
**Rows and menus.** `press X near WORDS` goes back to where `gather` saw those words, scrolls to find them, and hovers the row when its buttons only show under the pointer. A second identical press is the site's "are you sure", and is skipped when none came. A menu choice made earlier in the request is never made again (`chosen`); steps that worked are listed to the planner as done (`worked`). A word that only labels choices, like Size, is not a failure. Proof (`prove`): a control that renamed itself or a page that announces the press ("Added to cart") finishes a request; a row that vanished or a box that emptied is reported, and the planner still checks the rest of their words. A failed press check keeps up to three brief new lines for the planner. A browser-reported host vetoes a matching title on an unrelated site.
**Answering.** A request that ends without a word from Flash ends with one: "Done.", "I couldn't finish that." or the error. A new request removes every finished card; only work still running stays beside it.

**Scrolling for them** uses `wheel N` followed by `done` for one motion. Sustained reading uses one `scroll X Y -240 80`. It waits one line: with more steps behind it the planner was looking for something, so it is not run. When they speak,
the page holds still and the planner is told which post is in the middle and what its controls are (`middle`). `gather` at the end of a page it read before starts again from the top.

**Games.** `sudoku` reads the board from the screen list, solves it here and fills it. `chess` plays to the end. `tap` and `grid` press many places without reading in between.

**Speed.** Every message ends in `brain::FORM`, and two sessions warm in parallel with one rehearsal each on Terra or two each on Claude, so replies are commands and not prose. A reply that thinks for more than
1500 tokens or 6 s without a word is cut and asked again (`Brooding`). A warm first text turn with a spare can switch sessions once after 3 s without output. A Codex retry notification lets the original turn wait up to 65 s from dispatch for its first token. A usage-limit error ends the request. The desktop checks idle processes every 15 s and replaces dead ones without sending keepalive prompts. Words that follow within 2.5 s of a request that already works are steered into it (`going_on`).

One reply plans the whole request. `private` keeps a request out of the journal when the planner hears a password in it. `answer` passes on a yes or no. `press` finds its
control by name when its turn comes, so it may target a page nobody has seen yet. Numbers from a list never may.
`gather N` scrolls and reads N screens in one step. `fill FIELD | TEXT | BUTTON` finds the box, types, sends and sees it go. Words this request typed that are no longer in any box were sent: `fill` never sends them again.
`split A | B | C` opens each address, app or open tab (`tab APP WINDOW TAB`, moved, not copied) in its own window, tiled; `split tabs` does the front window's tabs. `shot` (window, `screen` or X Y W H) and `film SECONDS` save to the Desktop through `screencapture`; `attach` (alone: the last shot or film) puts a file on the clipboard and pastes it where the cursor is. `tabs` lists every browser tab with its place and `tab APP WINDOW TAB` brings that one forward; the planner chooses, code never matches words to tabs (JavaScript for Automation through `run`'s shell, so headless runs never reach the real browser). `menu File > Export` runs a menu bar command without opening the menu.
A name that is not in view is looked for down the page, and the page goes back up if it is not there. An open macOS menu is listed first
in `read`, and is closed before a shortcut, scroll or open, which it would swallow. `say` and `done` are held until `prove` has seen the result; otherwise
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

### Speech and action timing

- Short commands can finish one speculative decoder pass after 200 ms of quiet. The normal 350 ms decision still gates dispatch. A resumed sentence replays the buffered samples once. Dictation, questions, damaged input and speech over Flash keep the ordinary decoder path. Measure `asr_ready_ms` from the endpoint frame and report the silence window separately.
- `SpeechOnset.hpp` can pause native output without consuming queued samples. The hold expires unless sustained speech extends it. Only the recognizer confirms an interruption.
- `progress` is an ongoing activity. A parent can enqueue one update every eight seconds. If the planner skips it, selected actions can describe their work without reading content aloud. Final speech supersedes pending progress. The speaker worker records accepted non-silent PCM separately from enqueue success. Actions never wait for audio.
- For `fill` with a named submit button, check the draft and the button label. Compare the previous controls when names repeat. Recheck the live target before acting. A failed named match must never fall back to Return. Guarded grid dispatch checks the window and revision on every tap. See [measurements](docs/reports/continuous-execution.md).

### Recovery during long tasks

- `pipe.rs` bounds parent pipe transfers in `brain.rs` and `metal.rs`. Discard a broken stream. A notification is not planner progress. `recognition.rs` retries failed recognizer startup on the next utterance boundary. Never dispatch a damaged partial transcript.
- `Input.mm` counts valid callbacks even in silence. `Audio.swift` watches that counter and reopens stalled input on its control queue. `Hands.swift` bounds remote window reads and the number that can remain outstanding.
- `agent.rs` releases execution capacity for cancelled and waiting tasks. `runtime.rs` orders activity changes under the task lock. `Bridge.swift` ignores late indicator updates on the main queue.
- `hearing.rs` prepares the standard completion silently in the selected voice. After readiness, it renders fixed action descriptions only while the speech queue is idle. Progress must still be current when playback starts. See [recovery measurements](docs/reports/stall-recovery.md) and `tests/web/recovery.json`.

## Local project review

In Settings, choose a code folder, then explicitly select Review. `review_action` in Tauri routes to the engine. `ui/Reviews.tsx` displays the project, versioned evidence, text requests, stop, clear and close. The microphone stays on its usual path. A separate warm planner receives the check inventory and review state. No intent detection by code. Regular desktop commands, screen observation, history and general flight recording are excluded from the review request path. A normal request uses the desktop again only after closing review.

`review/contract.ts` validates the project manifest. `static.ts` fingerprints selected static files. `preview.ts` mediates scoped loopback requests. `browser.ts` uses one headless browser and fresh contexts. `evidence.ts` compares independent expectations. `workspace.ts` joins those results to revisions and cancellation. `ledger.ts` persists local evidence and saved references. `channel.ts` and `receive.ts` support a single explicit finding to an already waiting receiver. No ordinary terminal fallback. A write with an unknown outcome requires readback. Never infer success from a receipt.

Build the worker with `npm run review:build`. The desktop build packages it using `scripts/package-review.mjs`. See [project setup](docs/review.md) and [verification](tests/review/README.md). Run `npm run review:test` on a Mac with Chrome for the isolated fixtures.

## Native (`native/`)

| File | Owns |
|---|---|
| `Bridge.swift` | `flash_call` JSON router, global input monitor, launch-time setup |
| `Hands.swift` | Screen reading, clicking, typing, scrolling, opening, window focus and tiling. readWindow binds background AX reads to a PID and window without touching the foreground display transform. scrollSlice rechecks the window, geometry and hit target. |
| `ScreenChanges.swift` | ScreenCaptureKit motion markers and asynchronous encoding during visual tasks. One pending buffer replaces older work, and it is encoded only when something read a picture in the last two seconds or asks now. The planner receives the latest valid encoded frame at decision boundaries. Capture timestamps, window identity and display revisions guard against stale observations. Protected reads and shutdown clear the stream. `observe` starts it with the first spoken words, never while a password field has focus. After 150 ms of quiet, `prepare_read` can read the UI locally. Only the first look can consume that complete read within 350 ms and only on the same unchanged, unprotected window. No partial transcript goes to the planner. It stays up through every task and ends after 60 unused seconds, or at once on stop. |
| `Picture.swift` | One in-memory encoded picture. Reuse requires the same display, dimensions, row stride and exact bytes. Clear on observation shutdown. |
| `Press.swift` | One-use AXPress targets, hit testing and the 25-second numbered overlay. An uncertain press pauses the batch for inspection |
| `Cursor.swift` | Flash’s cursor; `holding` keeps it up while any task works |
| `Display.swift`, `FloatView.swift`, `Glass.swift`, `Shapes.swift` | Pill, task cards, captions card, glass rendering; `Shapes.swift` is generated by `scripts/paths.mjs` |
| `Display.swift` `Setup` | Setup helpers: glide beside System Settings, drag Flash.app into a privacy list, move a downloaded copy into Applications |
| `Audio.swift`, `Input.mm`, `InputQueue.hpp`, `SpeechOnset.hpp` | Duplex VoiceProcessingIO only, bounded ring delivery and device recovery |
| `Room.swift` | Opt-in system audio tap of every app except Flash (macOS 14.2+) |
| `Permissions.swift` | `flash disk` opens Full Disk Access. `flash permissions` requests supported grants. macOS handles approval. Voice setup runs once per scope per launch. Settings stays available for manual retries. Normal launches only check permissions. Pending approvals stay out of journal history. Directory probes test effective access without reading contents. They cannot certify the Full Disk Access switch. |
| `nemotron.cpp`, `decoder.hpp` | One resident model, isolated cache-aware streams per utterance and lane |

Swift calls into Rust through `native/Callbacks.h`; symbols match by name only, so rename both sides.

## App shell and settings

**Flight recorder** (`trace.rs`): Settings › Record everything, “turn recording on”, or `FLASH_TRACE=FOLDER`. One folder per session in `Models-v1/recordings/` (0700, never leaves the Mac, pruned past 2 GB or when less than 1 GB of disk is free, old sound and pictures first, stops when the disk is nearly full): `events.jsonl` holds every event, every native call with its input, output or failure and time, when their voice fell silent and when Flash was heard (`heard`, `voice`), every sentence never said and why (`unsaid`), full command output, settings and buttons, the load on the Mac every 5 s, every message to the planner with its pictures, the planner's thinking and whole reply, and each line's result or why it did not run, all on one clock; `pictures/` holds what the planner saw (no extra screenshots: they compete with the work); `person.wav` and `flash.wav` are the two voices, `mac.wav` is what the Mac played if Flash may hear it (an empty room takes no space); `panic.txt` is a crash inside Flash, and a recording without a `closed` event was never closed; `planner-errors.txt` is claude's stderr. A `private` request and the 10 s before it are veiled and their sound wiped. **Read it with `python3 scripts/trace.py [FOLDER [TASK]]`**: failures first, the time each stage took, then each task as a timeline. `--stats` adds up every recording: response times, slow calls, failures, tokens, load. `tests/web/run.sh` records every job (`OUT/NAME.trace`). `engine/tests/replay.rs` plays a `person.wav` back through hearing. `src-tauri/src/diagnostics.rs` records bounded local timings and interrupted task IDs, without request text, screen contents or voice samples. A restart reports interruptions without automatically replaying those tasks. Permission handoffs have a separate resume path.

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
desktop (`FLASH_ITEMS`, `FLASH_TRACE`). Whole jobs: `tests/web/run.sh NEW_FOLDER` gives the real planner a real
hidden Chrome with local copies of YouTube, X, Amazon and Gmail (`tests/web/sites.html`), and scores what the site recorded.
For cases 501–700 in `docs/history/use-cases-long-horizon.csv`, `python3 tests/horizon/run.py NEW_FOLDER` exercises
one part of each request in an isolated browser with the planner. `python3 tests/horizon/check.py` validates only
the synthetic fixtures. Neither verifies the complete conversation, fault recovery or external outcome.

## Docs

`docs/plan.md` product contract · `docs/principles.md` working culture · `docs/use-cases.csv`
300 active cases (see tests/acceptance) and 700 archived requirements · `docs/reports/` failures, regressions, features and
handoff · `docs/history/` superseded designs and old measurements, provenance only.
