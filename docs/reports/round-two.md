# Round two execution plan

1. Trace recorded stop through the real listener. Compare endpoint events with partials and cancellation. Remove speculative finalization and verify repeated stops and a mid-command pause.
2. Verify worker recovery, audio discontinuities and opt-in system sound. Keep capture and playback hardware untouched.
3. Inspect task waits, permission resumption and narration. Exercise scripted hosts and measure reaction times.
4. Check settings dimensions in isolated browsers. Rebuild, verify signing and run contracts, engine tests and streaming benchmarks. Record gaps separately from measured outcomes.

## Findings and evidence, 17 December 2026

**Headless evidence only.** The rebuilt 30 MB trial bundle passed deep strict signing verification. No visible Flash session, physical microphone, speaker output, desktop input or privacy changes were used.

### Hearing

The original listener halted at 276, 262 and 180 ms. The third transcript never arrived. Removing speculative finish and keeping the last nonempty hypothesis still lost round four with no partial at all. Reusing a force-ended decoder across commands was unsafe on these recordings. The replacement keeps Nemotron and Metal resident, maintains the streaming cache within each utterance and closes the decoder stream once at the real endpoint. The worker clears its startup alarm before waiting for input.

- [Stop timings](round-two-stop.csv) cover 30 real-time repetitions of one recording at 16 kHz. All 30 tasks halted and emitted the correct transcript. The harness reports the upper middle sample as median. Halt took 212 ms, p95 257 ms, maximum 277 ms. Final transcript took 644 ms, p95 736 ms, maximum 1,160 ms. The clock starts at delivery of the block containing the last loud sample. The stop target is the fake host's halt call. Physical cursor and speaker latency remain unknown.
- A separate unpaced run produced 100/100 correct stop transcripts. Two repetitions separated by 150 ms yielded one “stop stop” transcript. No replay of the prefix. These repetitions establish repeatability on one speaker, not accuracy across speakers.
- A strong hint for stop and type inserted false words into other commands. The final microphone lane uses only a smaller stop hint. Two bundled runs each produced 16/16 partials and 12/16 exact normalized finals on eight clips played twice. Final block medians were 146.2 and 159.5 ms. Warmup took 3.18 and 1.59 s. This regresses from the handoff's 13–14 exact and 36 ms figure on a different harness. “Type hello world” and “Approve two zero five” remain wrong. Neither error is remapped to a command.
- The 131,072-sample ring could deliver more than the 65,536-sample bridge limit. Delivery now uses blocks of at most 4,096. The old overflow test passed a length larger than its source allocation after the capacity increase. It now uses a full-size buffer and also drains an entire full queue. The C++ wrap, gap and concurrent order checks passed.
- Run `bash tests/native_input.sh` to link Audio.swift and the actual native ring to Rust. 1,000 alternating 16/48 kHz ring lifecycles passed. Forced overflow reached a missed event and the next recording transcribed correctly. No AudioUnit was opened. The native display previously discarded missed events.
- Worker death and restart, independent audio lanes, rate changes, decoder reset, synthetic two-word barge-in, silent synthesis, and mock microphone reconnect passed. The debug cold-start test twice timed out during SHA verification. Optimizing sha2 in the engine development profile retained full verification and brought the checksum to 834 ms with the first transcript at 2.75 s. The unchanged release test passed at 3.87 s.

### Execution

- [40 requests](round-two-planner.csv) used the signed-in planner and local routes with a simulated desktop. All 15 questions received replies. All 18 execution requests emitted actions with zero reply words. All seven fragments were ignored. Total reply words dropped from 214 to 112 between the first and last passes. These are model text events, not an acoustic measurement. The intermediate pass ignored a direct Notes command. The final pass emitted both actions. A scripted test separately forces an incorrect ignore and checks the bounded recheck.
- Across 25 calls each on a scripted fake host, “open safari” dispatched locally in 73 µs at p50 and 151 µs at p95. “open safari and wait” through the scripted planner took 542 µs and 996 µs. This compares distinct paths to the same first action, about 7.4× at p50. It excludes application launch. No measured 100× end-to-end improvement.
- A one-second simulated Screen Recording denial resumed on the original card 8.1 ms after the grant in one run. Polling is still 250 ms. Separate tests covered a saved goal on restart, disabled and denied system audio, six concurrent tasks stopped together and a waiting task receiving the next utterance. Relaunch restores the goal, not a full planner session. A single resume file cannot represent concurrent suspensions.
- Portable tests passed 11/11. Native library tests passed 34 with four ignored by default. The scripted agent integration, two separately enabled recognition tests and four linked worker checks passed. UI contracts passed 9/9. The headless settings and onboarding test passed, including the system audio preference across reload. All three tabs fit at 400 × 720 for light and dark, default, loading and allowed states. A six-panel Mars render was inspected. The original screenshots were unavailable.

### Unmeasured gates

Use a dedicated Mac session with a disposable document and no personal accounts. Compare Flash and Skydive on the same tasks. [A hands-on Skydive report](https://www.techradar.com/ai-platforms-assistants/chatgpt/i-gave-chatgpt-skydive-control-of-my-mac-and-used-photoshop-without-touching-my-keyboard-it-was-as-wild-as-it-sounds) informed the focus on multi-step work and clear failure reporting. No live comparison was made.

1. Run Flash --check-input with microphone permission. Record callback count, maximum gap and first-to-last duration. Switch inputs mid-command and verify that no truncated command executes. Repeat after unplugging the active device.
2. In TextEdit, dictate a sentence with a pause and interrupt a long typing action and a cursor glide. Record time to last emitted key, cursor movement and audio sample. Verify that listening resumes without reopening the mic.
3. Revoke Screen Recording on the test account, ask for a visual inspection, restore access and confirm one completed task without a verbal acknowledgement. Repeat across a relaunch and with two concurrent tasks.
4. With system audio off, play music, spoken video and Flash's own voice separately. Repeat with a person speaking over each. Measure false actions, missed requests and echo attenuation. Test recorded mixtures at −10, −20 and −30 dB. Enable system audio, verify captions, then disable and confirm that the tap closes. Other applications' sound reaching the physical mic is still unresolved.
5. Compare request-to-first-action and verified completion on opening Notes, scrolling a document, and creating a note containing two requested lines. Score the visible result, number of corrections and unnecessary spoken words. A headless mock cannot establish a product score.
