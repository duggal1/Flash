# Rebuild plan, December 17

The original screenshots were unavailable in the handoff. See [round two](round-two.md) for headless checks and remaining gaps.

## Root causes found in the code

| Symptom | Root cause |
|---|---|
| Speech disappears | `hearing.rs` throws away a whole utterance in six places without saying so. (1) If Flash stops talking while the person is mid-sentence, `echo && !speaking` resets the utterance. (2) Any frame older than 3 s marks `lost_audio` and drops everything until 250 ms of quiet. (3) A full queue increments `mic_gen`, which drops the utterance. (4) A ring-buffer gap (`InputQueue`) increments `mic_gen` and drops the utterance. (5) While Flash speaks, every transcript except a control word is ignored. (6) `room::replayed` drops text whenever the Mac is playing sound and the words overlap. |
| Background music and own voice | `Audio.swift` uses plain capture with no echo cancellation or noise suppression. Speaker and microphone run on separate engines, so macOS has no echo reference. The software filter guesses from word overlap. |
| System audio always captured | `Bridge.swift` starts `Room` (a global process tap) at launch, unconditionally. |
| Slow, buffered ASR | Moonshine is wrapped in a 640 ms batching buffer (`voice.rs`). The final block costs 114 ms. Nemotron was removed in `f3bf77e`. |
| Talks too much | The `RULES` require a spoken result after every desktop task and progress updates. Every error and every notice is spoken (`notice()`, `start()` on `Err`). Nothing distinguishes conversation from execution. |
| Permissions need babysitting | A missing permission returns a text failure to the model, which says it aloud and ends the task. Nothing waits for the grant or resumes. |
| Stop is slow | “Stop” is recognised only after the 250 ms endpoint plus a full final decode. Nothing reacts to a partial transcript. |
| Slow execution | Every request, even “open Safari” or “volume up”, costs at least two planner round trips: the action, then a turn to say it worked. Fixed sleeps remain: 500 ms idle, a 6 s hold while talking, and 40 ms queue polling. |
| Cluttered settings | One scrolling column with 14 rows and two panes in a fixed 400 × 720 window. |

## Execution plan

1. **Nemotron 3.5 ASR Streaming 0.6B, native streaming only.** Bring back `native/nemotron.cpp` as a two-lane worker on the shared `decoder.hpp` protocol: microphone and Mac sound. Keep one resident recognizer with Metal. Warm it with silence before reporting ready. Each lane keeps one stream open, and `force_endpoint` ends each utterance so the encoder cache is reused. Push every capture block immediately, with no batching buffer. Measure stream reuse against reopening and keep whichever is faster and correct. Remove Moonshine entirely.
2. **Microphone pipeline.** Use one duplex `AVAudioEngine` with Apple voice processing: echo cancellation, noise suppression and AGC. Flash's speech plays through the same engine, so it is the echo reference. Turn off ducking of other audio. A configuration change restarts the same engine instead of dropping it. If voice processing cannot run, fall back to raw capture and report it. Every lost utterance becomes a visible “missed” event, never silence. Remove the echo reset, stale-frame drop and replay filter as silent drop paths.
3. **System audio is opt-in.** Add a “Hear the Mac's sound” setting, off by default. `captions on` and `hear` require it and report the setting as the blocker.
4. **Instant stop.** Check partial transcripts. A standalone “stop”, “cancel” or “never mind” fires the stop path at once: speech epoch, `Audio.silence`, `Hands.halt` (which cancels any glide mid-move), planner interrupt and pending lines. It never waits for the endpoint or the planner. Measure from the end of the audio to halt.
5. **Talk less.** The engine enforces a speech policy. A conversational turn (no action ran) speaks its answer. An execution turn speaks only the final result when it carries information, a blocker, a confirmation question or a handoff. Progress lines, canned acknowledgments and repeats are shown on the card but not spoken. Notices are shown, not spoken. Rewrite `RULES` to match.
6. **Permission suspend and resume.** Native failures carry a structured `permission` field. The task suspends, its card shows what is needed, and System Settings opens to that pane. The task polls every 250 ms and re-runs the same step once macOS reports the grant, without asking for a spoken confirmation.
7. **Local routing and fewer planner turns.** Unambiguous whole requests run locally in milliseconds and are verified: open an installed app or a URL, volume, mute, media keys, scrolling and Mac appearance. Everything else goes to the planner. Remove the artificial sleeps. This changes the AGENTS.md rule “all ordinary requests go through the planner”, which the request now overrides.
8. **Settings in three tabs: General, Voice, Permissions.** No scrolling at 400 × 720, the same glass identity and a clearer hierarchy.
9. **Evidence.** Benchmarks before and after: ASR latency and accuracy on the eight fixture recordings, stop latency, local route against planner latency, and measured echo suppression on this Mac's hardware. Failure-path tests cover worker death, queue overflow, a device change, barge-in, a revoked permission and stop during a glide. Unmeasured items are labelled unmeasured.
