> Historical handoff. The [round three results](round-three.md) and [direct execution changes](direct-execution.md) supersede these instructions.

# Handoff: Flash reliability rebuild

You are taking over a half-finished rebuild of Flash, a macOS voice agent. Read `AGENTS.md` first and
follow it. Then read this whole file before you touch anything. `docs/reports/rebuild-plan.md` holds
the original plan. Nothing here is committed. Do not commit or push unless the person asks.

Your job:

1. Finish every item under "Not fixed".
2. Prove every item under "Fixed, never tested for real".
3. Re-run everything under "Fixed and measured" after your changes.
4. Test aggressively. Every claim needs a number or a log line you saw. If you could not measure
   something, write "unmeasured".

## Hard rules for testing: the person is using this Mac right now

- **Everything is headless.** Use fake `Host` implementations, recorded PCM files and the
  scripted-`claude` tests in `engine/tests/`. For the UI, use Chromium or Mars `capture` with `url`
  and `show:false`.
- **Do not touch the person's desktop.** Never launch `Flash.app` visibly. Never run
  `Flash --try` or anything that clicks, types, moves the pointer, focuses windows or opens System
  Settings.
- **Keep their audio as it is.** Never play sound through the speakers (`say`, `afplay`, voice
  previews). Never unmute or change the volume, which is muted right now. Never change system
  appearance or permissions.
- **Measure echo cancellation without the speakers.** Do it offline. Feed the voice-processing unit
  rendered speech plus recorded microphone audio inside a harness, or report it as unmeasured.
- A check that truly needs the real screen goes on a list for the person, with exact steps. You
  do not run it.

## Original issues, as the person reported them (with screenshots)

1. The settings window scrolled and clipped "Code folder". It should be three tabs: General,
   Voice and Permissions, with no scrolling.
2. They wanted Nemotron 3.5 ASR Streaming 0.6B, streaming with cache reuse, resident and
   prewarmed. Moonshine was to be deleted entirely.
3. The microphone captured audio, but speech sometimes never reached the model and disappeared
   silently.
4. Background music, videos and macOS system audio were treated as the person speaking. The
   microphone should be the only input unless they turn system audio on.
5. Flash talked far too much: it narrated every step, used canned acknowledgments and was flirty
   ("Nice, thanks for allowing it, Harshit").
6. Permission prompts were handed off with "Tell me once you've allowed it". The person had to
   say "I did allow it", and that became a *new task card* instead of resuming the task.
7. "Stop" did not stop at once.
8. Execution was slow. The goal is a large measured speedup: no artificial delays, local routing,
   fewer model calls.
9. Speech fragments and video lines ("And a startup I'm just garbage") got conversational
   answers.

## Fixed and measured

These were seen in this session. Re-run them after your changes.

| Issue | What changed | Evidence |
|---|---|---|
| 2 Moonshine removed | `native/moonshine.cpp` and its license deleted. `engine/models.json` has 1 pinned Nemotron gguf plus 5 Phonon files. `assets.rs` `RETIRED` deletes the old files. | `npm test`: 9 of 9 pass. The contract asserts no "moonshine" in the build, the scripts or the recognisers. |
| 2 Nemotron worker | `native/nemotron.cpp`: resident model on Metal, one reused stream per lane (cache kept), 400 ms silence flush plus `force_endpoint` at the end of an utterance, prewarm. | Bundled `Flash.app/Contents/MacOS/FlashASR`: median final 36 ms after speech ends (max 75.5), exact 13/16 on the scratch benchmark. `tests/streaming_asr.py`: 14/16 exact, partials 16/16, ready in 589 ms to 2.7 s. Moonshine baseline: 540 ms total, 10/16. |
| Build | `scripts/mac.sh` fetches the NeMo SDK v0.3.1 (sha pinned) and bundles and signs the dylibs. | `FLASH_FEATURES=trial bash scripts/mac.sh` exits 0. `codesign --verify --deep --strict` passes. 30 MB app. |
| 7 Stop on partials | `hearing.rs` `partial()` stops on the streaming partial "stop" while busy, without waiting for the endpoint. | `engine/tests/stop_latency.rs` (ignored, real model): halt 263 to 288 ms after the word ended, against the transcript at 321 to 592 ms. Only 2 clean rounds, because round 3 exposed the open bug below. |
| 6 New words go to the waiting task | `agent.rs` `Live.waiting`: words go to the newest task waiting on a handoff, not a new card. | `engine/tests/agent.rs` passes. The sign-in case now ends in one task. |
| Tests | — | Native-feature lib: 35 pass, 5 ignored. `tests/agent.rs`: pass. Portable: 11 pass. `npm run build`: ok. |

## Open bug, found last and only half fixed: start here

**Speech can still disappear silently.** `engine/src/pause.rs` makes a speculative early finish
on short clean pauses by calling `ear.push(..., finish=true)`.

- With Moonshine, a finish reset the stream.
- The Nemotron stream is reused and cache-aware, so that early finish **force-endpoints the live
  stream**, which cannot be rolled back.
- If speech resumes, `replay()` pushes the same samples a second time.
- The real endpoint then returns empty, and `finish(None)` drops the utterance with no transcript.

Reproduce it with:

```sh
FLASH_MODELS="$HOME/Library/Application Support/studio.flash.desktop/Models-v1" \
FLASH_STOP_PCM=$PWD/.sdk/test-speech/stop.pcm ROUNDS=15 FLASH_TEST_TRACE=1 \
FLASH_SDK=$PWD/.sdk/stream cargo test --release --manifest-path engine/Cargo.toml \
  --features native --test stop_latency -- --ignored --nocapture
```

Round 3 halts but never emits a transcript.

The intended fix (not yet applied):

1. Delete `engine/src/pause.rs` and its `#[path]` module in `runtime.rs`. Push straight to `ear` in
   `hearing.rs` `listen()`. Drop the `pause.draft()` hunk I added. Nemotron's final already lands
   in about 36 to 73 ms, so speculation gains nothing.
2. In `native/nemotron.cpp` `push`: keep a per-lane `heard` string, updated from every non-empty
   result. At `end`, when the drained results are empty, return `heard`. Clear it after the end.
   An utterance with words must never end empty.
3. In `hearing.rs` `finish(None)` while the utterance showed partials: emit `missed`, never only
   `partial ""`.
4. Update `AGENTS.md`, since its `pause.rs` row goes and `speech.rs` `clean_pause` may become
   unused.
5. Run `stop_latency` for at least 30 rounds with 0 missing transcripts. Add a regression test
   that sends speech, a 150 ms pause and more speech, and asserts a single transcript containing
   both halves.

Also check: `nemotron.cpp` `main` calls `alarm(120)`. Confirm that `serve()` in `decoder.hpp`
clears it with `alarm(0)` before idling, so a resident worker is never killed after 2 minutes.

## Fixed, never tested for real

Each of these needs a headless proof.

| Issue | What changed | What is missing |
|---|---|---|
| 3 and 4 Microphone | `native/Audio.swift` rewritten. A raw `AUVoiceIO` duplex unit gives echo cancellation, noise suppression and AGC. Flash's speech is rendered through the same unit (`AVAudioEngine` manual rendering), so it is the echo reference. It falls back to an input-only HAL unit plus a DefaultOutput speaker. It reopens on device change or `IsRunning` false (debounced, rate-limited). The ring grew to 131072. The engine never drops frames: a gap emits `missed`. | It was only exercised in scratch harnesses: 0 gaps, 10/10 mute cycles, −12.4 dB echo in one raw run, but later echo runs were unreliable because the Mac was muted. **It has never run inside Flash.app.** Needed: a headless harness that links `Audio.swift` and drives `flash_input_push` into `Runtime::audio`. Test device-change rebuild, 1000 open and close cycles, and a forced ring overflow producing `missed`. Echo needs an offline method, otherwise mark it unmeasured. |
| 4 System audio opt-in | `Bridge.swift` no longer starts `room` at launch. It has a `"room"` command. `Runtime::mac_sound`. The settings toggle "Hear the Mac" is off by default and wired through `src-tauri` `settings(mac_sound)` and launch preload. `hear` and `captions` error when off. | `src-tauri` compiled inside `mac.sh`, but the toggle round trip is untested. Add a contract or unit test: off means no tap and `hear` refused; on with no Screen Recording returns the permission error to the UI. |
| 4 Background music | Only voice-processing noise suppression and the planner `ignore` rule. | **Not really solved.** Voice processing does not cancel other apps' audio: another app's speech was heard at +25 dB. Consider an energy or confidence gate, or speaker-distance heuristics. Measure with recorded music mixed into the clips at −10, −20 and −30 dB, offline. |
| 5 and 9 Talking less | `speech.rs` `canned` and `informative`. `agent.rs` holds `say` lines once work started and only speaks them when the request asked for information. `brain.rs` `RULES`: no narration, `ignore` for fragments. `notice()` no longer speaks. `recover` no longer speaks. | Unit tests only. Run the real planner headlessly with `engine/examples/ask.rs` (pretend desktop, `FLASH_SHOW_REPLIES=1`) on at least 40 requests: scroll, open, multi-step, questions, fragments, video lines. Count spoken words per task before and after. Check the personality text cannot produce flirty acknowledgments. |
| 6 Permissions | `agent.rs` `ensure()`: speaks "Turn on X for Flash. I'll continue." once, saves `resume.json`, polls every 250 ms for up to 900 s and resumes the same task. `View.prompt` and `await_prompt` wait out macOS prompts about Flash instead of handing them off. `resume_suspended()` runs at boot. Only an explicit `false` suspends. | One unit test (`macos_prompts_about_flash_are_waited_out_not_handed_off`). Needed: an agent-loop test with a fake host that reports `screen:false`, then flips it to `true` after 1 s. Assert one task card, no `handoff`, resume within 300 ms of the grant, and the original goal continued. Also test `resume.json` across a simulated restart. |
| 8 Local routing | `engine/src/local.rs`: open app or site, volume, media keys and appearance run without the planner, only when no task is live. Anything compound goes to the planner. Failure falls back to the planner. | Unit tests only. Benchmark with the fake desktop: `FLASH_BENCH_OPEN=1` in `tests/agent.rs`, local against planner, at least 25 runs, p50 and p95. Do not run the real `osascript` volume or appearance changes, because they alter the person's Mac. |
| 1 Settings tabs | `ui/main.tsx` and `ui/style.css`: three tabs with a sliding knob, a badge for missing permissions, arrow-key navigation, the tab remembered, and `settings-scroll` removed. | Builds, and the contract passes. **No screenshot yet.** Run `npm run dev` or a static build. Use Mars `capture` with `url`, `show:false`, at 400×720, light and dark, for each tab (`?tab=voice`, `?allowed`, `?loading`). Assert `scrollHeight <= clientHeight` for every panel, and that nothing is clipped. |

## Not fixed

- **Artificial delays** in `engine/src/agent.rs`:
  - the idle 500 ms sleep (around line 777)
  - the 40 ms polls (lines 146 and 742)
  - the up-to-6 s first-line hold while the person is talking (line 817)
  - the 250 ms permission polls are acceptable

  Replace polls with condition variables or channels. Measure request-to-first-action before and
  after with the scripted `claude` (`FLASH_BENCH_REACTION=1`).
- **Failure paths, each needing a test:**
  - the worker killed mid-utterance (must respawn and emit `missed`)
  - a queue gap
  - a rate or device change mid-sentence
  - barge-in (two words over Flash's speech hushes it)
  - a permission revoked mid-task
  - stop during a long glide or typing (`Hands.halt`)
  - 6 parallel tasks plus stop
- **Recognition quality:** "type hello world" comes out as "Thai Pello World". Try `FLASH_NEMO_RIGHT`
  and the flush length, and measure the trade-off. The data so far:

  | Setting | Final latency | Exact |
  |---|---|---|
  | flush 400 | 73 ms | 13/16 |
  | flush 900 | 196 ms | 14/16 |
  | right context 1 | — | 10/16 |
- **Docs:**
  - `AGENTS.md`: Moonshine mentions, the audio pipeline, the `pause.rs` row, the local-routing
    exception to "all requests go through the planner", and opt-in Mac sound.
  - `README.md`, `docs/licenses/THIRD-PARTY.md`, `scripts/readme.py`, `docs/reports/reaction.md`
    and `features.md`.
  - `rebuild-plan.md`, which still says no screenshots were attached.
- **Skydive and real desktop benchmark:** not run, and it must not be run here. Write the exact
  steps for the person instead.
- `Bridge.swift` `check_input` uses `Audio().mic(true)`, which now returns a dictionary. Confirm
  it still reports failures correctly.

## Commands

```sh
cargo test --manifest-path engine/Cargo.toml --locked
FLASH_SDK=$PWD/.sdk/stream cargo test --manifest-path engine/Cargo.toml --features native
npm test && npm run build
FLASH_FEATURES=trial bash scripts/mac.sh            # builds only, do not launch it
python3 tests/streaming_asr.py Flash.app/Contents/MacOS/FlashASR "$HOME/Library/Application Support/studio.flash.desktop/Models-v1/listen"
```

The recorded clips are in `.sdk/test-speech/` (`01.wav` to `08.wav`, `ref.txt`, `stop.pcm`). The
model is in `~/Library/Application Support/studio.flash.desktop/Models-v1/listen/`.

## Definition of done

- Every row above has a measured number or an explicit "unmeasured, needs the real desktop" with
  steps for the person.
- Zero silent utterance losses in 100 or more headless rounds.
- Stop halts in under 300 ms from the end of the word, at p95 over 30 or more rounds.
- No test was weakened. Any changed expectation is explained by a behaviour the person asked for.
- `AGENTS.md` matches the code.
- Report results honestly: what passed, what failed with its output, and what was not measured.
