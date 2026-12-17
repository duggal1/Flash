# Flash reliability verification · 17 December 2026

**Release decision — still open.** The available tests run in memory or against an isolated desktop host. They cannot establish physical echo attenuation, pointer latency, live application success, or a Skydive comparison.

## Speech

The worker uses Nemotron 3.5 ASR Streaming 0.6B on Metal with one set of weights. Context hints apply to individual command words. Spoken digits stay verbatim. System sound has no command hints. While a confirmation is pending, only “stop” gets a hint. The listener selects the context once at speech onset. There is no transcript replacement or offline pass.

- The [listener transcript log](round-three-speech.csv) contains all eight references plus four unrelated sentences synthesized in each of two Phonon voices. The eight recorded commands passed through endpoint detection and streaming recognition into a test host in dictation mode. All eight matched after normalization. Both “Type hello world” and “Approve two zero five” were correct. All eight conversational probes finished without a control action or an interim stop or hush.
- The clean worker improved from 12/16 to 16/16, with 16/16 partials. At −20 dB relative to speech RMS the signed worker got 8/8 utterances right and stayed silent on the instrumental-only control. This set has eight distinct recordings played twice. It was used for tuning, so its score is a regression measure. It cannot estimate accuracy for unfamiliar microphones or people.
- In the SDK worker, mixing a synthetic instrumental track at −30 dB relative to speech RMS gave 8/8 correct. At −10 dB it gave 7/8. “Buy milk” became “by milk.” The instrumental input alone yielded no words. These mixtures went straight to recognition, bypassing microphone hardware and endpoint detection. The stricter check can be reproduced with `FLASH_MIX_DB=-30,-20,-10 python3 tests/streaming_asr.py`.
- A simulated residual echo used the real Harper preview at 0.1 amplitude. Nemotron returned “Hi, I'm Harper. Tell me what you need and I'll get it done”. Flash emitted an ignored event with reason “Flash's own voice” and recognized the independent stop that followed. An exact phrase repeated by a person during playback can still be mistaken for echo.
- Required audio-unit setup failures can no longer be cleared by successful optional settings. Flash checks the bypass flag before claiming voice processing. Physical capture, acoustic attenuation, lyrics, external speakers and Bluetooth routing remain untested.
- The native ring completed 1,000 alternating lifecycles, surfaced an overflow, then recognized stop. An initial test timed out during concurrent model loads. Two later runs passed, including one with cloned models. The exact cause of the timeout remains unproven. The first tests used the installed model directory, where runtime startup writes the reminders file. It contained an empty list after testing. The native input script now clones the model into a disposable runtime directory.

## Interruption

Competing command hints caused a partial “Sto” followed by “Stop” one encoder step later. In the rejected configuration the upper median was 509 ms over 30 stops. Removing competing S-initial hints restored a complete early word. A partial “Sto” still cannot cancel a task.

The [ten measured stops](round-three-stop.csv) all halted a busy simulated task before its final transcript. Upper median was 199 ms to halt versus 618 ms to final. Worst halt was 298 ms. The clock starts at delivery of the 512-sample block containing the last loud sample. A subsequent run after the cancellation changes measured 179, 174 and 178 ms. A separate unpaced test recognized all 100 repetitions and a 150 ms pause between two stops preserved both words. All stop repetitions reuse one recording.

A stop invalidates audio captured before cancellation and local actions already waiting. The active job is flagged before native calls. The native input loop wakes on a condition signal. In 20 headless trials, halt to return from a simulated five-second cursor glide took 0.033 ms at the upper median, 0.056 ms at p95 and 0.068 ms maximum. A drag released its button without emitting further drag events. AppKit accepted a complete string including emoji and an interrupted string ending at “hello”. Tests redirected generated events into memory and an offscreen text view. They did not drive the physical pointer.

One preview run under concurrent load missed the two-second first-audio target. A second reached the first buffer in 1.05 s but took 697 ms to clear the preview after silence. The runtime now clears the preview on cancellation and checks the speech generation on both sides of each PCM submission. In the final paired model suite, the first buffer arrived at 422 ms and the stop event cleared the preview in 40 µs. The simulated speaker accepted no subsequent audio from the cancelled phrase. This measures software notification latency, not the last sound at a physical speaker. Startup latency under prolonged contention remains uncertain.

## Execution

[Raw routing measurements](round-three-routing.csv) cover five repetitions each of opening Safari, Notes, Calendar, TextEdit and Calculator. The 25 targets and Done results matched in each run. Units below are microseconds from request entry.

| Route | First action p50 | First action p95 | End p50 | End p95 |
| --- | ---: | ---: | ---: | ---: |
| Auto with local routing bypassed | 4,592,715 | 12,231,802 | 10,062,293 | 22,443,051 |
| Local thread per action | 168 | 530 | 181 | 550 |
| Persistent serial worker | 47 | 143 | 54 | 153 |

A temporary debug build of `engine/examples/ask.rs` recorded microseconds, used a temporary state folder and forced only the first run past the local router. Claude reported a usage limit. Auto used the Codex fallback. The three runs were sequential with uncontrolled background load. The fake host returned “In front” for an open action. The timing excludes ASR, actual app launch, screen rendering and real window verification.

Bypassing a network planner exceeded 100× for this narrow comparison. The incremental improvement over the existing local path was **3.6×** for median dispatch. No product-wide 100× result was measured.

## Verification record

The trial-enabled Flash.app passed deep strict signature verification. Its bundled FlashASR SHA-256 was `fbef931fd77338c1311e37aacc249116de1e6eba31a3e3837707c75632ec8d3a`. The median final block took 71.5 ms on clean recordings. This excludes endpoint detection.

The regular native suite passed 37 tests and left 20 opt-in checks out of that run. The separate eight-test voice run passed speech recognition, residual echo, independent mic and room streams, decoder death and recovery, rate changes, negative controls, preview cancellation and warming both voices. Separate first-command, raw PCM, reconnect, repeated-stop and paced-stop tests passed. All nine UI contracts passed. The signed-in Claude conversation test and extended synthesis load benchmarks were outside this focused rerun.

## Remaining evidence

No isolated interactive Mac or VM was configured. The requested headless boundary excludes live cursor movement, microphone and speaker use, and opening other apps on this desktop. [OpenAI's Skydive description](https://community.openai.com/t/meet-skydive-use-your-computer-at-the-speed-of-thought/1431315) informed the interruption benchmark. No direct performance result was inferred from it. The physical acceptance protocol is in [round two](round-two.md). Headless commands are in [tests/README.md](../../tests/README.md).
