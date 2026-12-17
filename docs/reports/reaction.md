> Historical measurements. See [round two](round-two.md) for the current listener.

# Faster interaction without a realtime API

## Voice latency after the Moonshine migration

Headless M1 measurements on December 17, with both versions using the same local Moonshine and Phonon files. The Rust test harness used the debug profile and optimized speech workers. For input we alternated the paths in new, old, old, new order, with five warm repetitions per group. For output we ran the old path followed by the new one. The comparison build restored per-block input, default thread count and fixed output buffering in a separate test tree.

| Median | Before | After |
|---|---:|---:|
| Process a recorded “stop” at 16 kHz, 10 runs | 141.1 ms | 136.0 ms |
| Process the same clip upsampled to 48 kHz, 10 runs | 140.0 ms | 138.9 ms |
| Submit a reply to first non-silent PCM buffer, 10 phrases | 113.0 ms | 61.4 ms |

Audio was fed as fast as possible in 512-sample blocks. The input measurement includes the final transcript. The output measurement ends in a silent test sink. Neither measures live microphone latency, hardware playback, planner latency or desktop actions. Machine load varies. These figures do not establish a 10× overall speedup.

The input stream now batches 20 blocks at 16 kHz or 60 at 48 kHz per 640 ms Moonshine update. Ending speech flushes immediately. A reset drops queued audio. Both early and normal endpointing produced the same transcripts on all eight recordings, with six exact matches after normalization. “Approve two zero five” and “Type hello world” still failed. A separate sequential comparison saw 48 kHz input regress from 137 to 316 ms under variable load. The alternating test showed little difference overall. Only input buffering before inference consistently improved, from 600.5 to 6 microseconds at 48 kHz.

Phonon defaults to four synthesis threads. An initial run under CPU load during compilation had an 18 ms gap inside a sentence. Flash now buffers 750 ms instead of 250 ms when generating the first 250 ms takes over 125 ms. The rerun delivered all 327,840 samples without gaps inside sentences. First audio took 594 ms and the pause between the first two sentences was 287 ms.

With the local model and fixture environment set, run `cargo test --locked --manifest-path engine/Cargo.toml --features native --test linked --test speech_stream bench_voice -- --ignored --test-threads=1 --nocapture`. The silence timing covers buffering only, before reset or inference.

## Moonshine migration, December 17

The only speech recognizer is [Moonshine Streaming Medium English](https://huggingface.co/moonshine-ai/moonshine-streaming-medium). The [v0.1.6 native catalog](https://github.com/moonshine-ai/moonshine/blob/v0.1.6/core/moonshine-model-catalog.cpp) supplies the quantized INT8 files. Downloaded sizes and CRC32C checksums matched the upstream registry. Flash pins each file by SHA-256. The optional timestamp decoder is omitted. Microphone input and system captions use separate streams in the same worker. If the worker fails, the current utterance is discarded and only Moonshine can restart.

One M1 run used eight 16 kHz recordings twice, with 300 ms leading and 250 ms trailing silence, fed in 512-sample chunks without real-time sleeps. The order was primary, replacement, fallback. All three produced partials on every run. Times exclude the planner, app, microphone and system audio. Readiness includes one silent warmup. Run `python3 tests/streaming_asr.py` with the local fixtures for the current worker.

| Measured | Previous primary | Previous fallback | Moonshine |
|---|---:|---:|---:|
| Weight files, decimal MB | 742.1 | 136.9 | 269.3 |
| Worker ready, one run, ms | 1112 | 1301 | 1215 |
| Median processing per clip, ms | 552.7 | 288.3 | 454.0 |
| Median final block, ms | 73.3 | 64.1 | 113.9 |
| Normalized exact matches with fixed padding | 10/16 | 10/16 | 10/16 |
| Resident memory after replay, KiB | 302704 | 343744 | 706960 |

Storage dropped by 609.7 MB for recognition. Resident memory varied substantially with host load and paging. There is no measured RAM saving. The slower final block matters for short requests. The separate Flash endpoint detector with its normal pre-roll scored 6/8 for Moonshine versus 5/8 previously. Early decoding agreed with the normal endpoint on all eight. “Approve two zero five” and “Type hello world” were still wrong. These eight examples are too few to claim general accuracy. Headless tests also verified recording isolation, 48 kHz playback input, reset, interruption and restart. Earlier ASR results below describe the previous release.

Both signed copies passed strict verification and contained identical helpers. A separate replay against the installed worker in Applications produced partials on all 16 clips and 10 exact matches. Median processing was 382.0 ms per clip and 80.9 ms for the last block. Readiness took 2111.5 ms on that launch. The app itself was not opened.

## Plan

1. Measure the existing press → next observation → finish path on a scripted desktop with a known response delay. Separate that timing from speech, inference and real desktop latency.
2. Adapt Freefall's change detection to one small, local ScreenCaptureKit stream. Start on demand during desktop work, exclude Flash and the pointer, discard pixels after sampling and stop when idle. Keep full images on demand. A changed frame is a wakeup, never proof of success.
3. Use the observation as a freshness marker for coordinate actions. Reject a major change and discard dependent steps until the model sees a fresh view. Preserve direct Accessibility revalidation and serialized physical input.
4. Keep Claude Code and Codex. Preserve streaming, session reuse and image deduplication. Measure input contention, observation, planner and dispatch separately. Avoid redundant waits and work during model generation.
5. Apply Opensky's early local decoding during a short pause to the existing streaming recognizer. Never act on tentative text. Invalidate on resumed speech, noise, interruption, device change or dropped audio.
6. Compare the same headless workload, check unchanged and interrupted cases, run speech fixtures and compile the native app. Report limitations separately. No new service, model or visible test.

## Implementation

The macOS bridge requests a single 160 × 100 display stream at up to 60 fps while the planner needs the screen and permission is available. It excludes Flash, the cursor and audio. Only the latest luma samples and two revision counters stay in the detector. Full-resolution images still use the existing explicit picture route. Idle, halt, a sole handoff and a detected protected field stop the stream. A missing permission falls back to Accessibility and a bounded wait.

Changes above 0.2% wake a waiting task. Changes above 18% invalidate a coordinate plan. The input lock is released before the repaint wait. The 180 ms budget starts when the action returns, so a slow model reply can consume the wait. An unchanged Accessibility view after a direct planner press stops that task even if unrelated motion woke it. An early wake allows one final check at the deadline. The screen signal is shared across the selected display. An unrelated video can wake it or invalidate a step, and a slow app can take longer than the timeout. A tiny change may be missed. The new guard does not establish application-level success.

The Claude CLI still streams completed action lines while generating more text. A cold session now carries its context in the first real request, avoiding a separate greeting exchange. The warm pool remains. The Codex fallback still consumes completed replies. No new servers or credentials. Timing events separate feedback, input lock, reading, first token, step handling and whole reply. Step handling overlaps the reply and may include waits.

The recognizer can finalize short utterances at 125 ms of clean quiet with silent right context. The result stays private until the original endpoint. A continuation discards it and replays the retained audio once. The prefix is capped at three seconds. Incomplete phrases, echo and noise bypass the early path when detected. A pause inside a phrase can add replay cost. No microphone or planner audio is streamed to a realtime service.

## Headless comparison on Apple Silicon

Base revision 0551f1e with timing instrumentation. Debug builds. Small samples, measured separately.

| Workload | Before median | After median | Observations |
|---|---:|---:|---|
| Typed request through scripted AX press, second planner turn and task end | 192.310 ms | 22.820 ms | Nine warm runs per build. Simulated host returns a change after 16 ms when queried. The old code always waited 180 ms. |
| Endpoint block submitted to transcript received for recorded Stop | 44.750 ms | 0.081 ms | Five paced warm runs per build after one warmup. Real local recognizer. Excludes the silence gate and the rest of the command. |
| Exact normalized transcripts | 5/8 | 5/8 | All eight outputs agreed between paths. Fixtures 03, 05 and 07 differed from the references. |

Raw samples in microseconds, sorted.

```
press before   184924 187084 188234 192073 192310 192809 193070 195871 196164
press after     19568  21463  22221  22315  22820  22941  22942  22996  23474
stop before     39911  42333  44750  95134 108152
stop after         64     67     81     82  13887
```

The 8.43× press result depends on the artificial host response. The speech result moves computation earlier. Neither measures total voice-to-pixel latency. No live capture, physical scroll, live provider, signed bundle, five-window performance or Skydive comparison was tested. Retest these on a permitted desktop before making a product speed claim.

## Sources

The design draws on Freefall's change-gated frame loop and Opensky's early local transcription and scroll shortcut. Flash implements these ideas in Swift and Rust. Neither reference tree was modified. Freefall's extra decision backend, Python service, provider catalog and live audio sessions are outside this implementation.

## Request overhead

Flash shares one successful date lookup per minute. The first request in a minute still pays for the lookup. A timezone change can take up to a minute to appear in memory. Prompt assembly reads the last 8 KiB of the journal and falls back to the full file if it cannot recover 16 complete lines. Full recall and history still use the complete journal.

Warm debug medians in microseconds with one warmup and 21 samples per operation.

| Operation | Previous | Updated | Ratio |
|---|---:|---:|---:|
| Prepare prompt memory, 16 entries | 1565 | 47.750 | 32.8× |
| Prepare prompt memory, 10,000 entries | 1839.667 | 55.292 | 33.3× |
| Append journal entry | 1533.584 | 49.833 | 30.8× |

For the scripted agent comparison, two temporary builds differed only in memory.rs. Both included the existing motion wakeup and the updated agent loop. Ran previous, updated, updated, previous. The first pair overlapped other build activity. Pooled medians include both orders.

| Typed request through end event | Previous | Updated | Ratio |
|---|---:|---:|---:|
| Learned play/pause, 42 repetitions per build | 2.314 ms | 0.268 ms | 8.63× |
| Scripted button press, 18 repetitions per build | 22.5705 ms | 19.6235 ms | 1.15× |

Learned command medians varied from 3.491 to 0.140 ms in the first pair and 1.689 to 0.559 ms in the reversed pair. The button fixture retains a 16 ms response delay. No speech, live AX, provider network, audio playback or application launch is included. Native scan savings were not timed.

## Model-directed conversation

This revision retires local request shortcuts and learned command replay. The earlier comparisons above describe prior builds. Existing habits files stay untouched. Every ordinary request, including repeats, uses the selected model. Speech controls, dictation, credential guards and approval checks remain local. Guide mode is enforced after the model emits `guide`. Correctly recognizing the user's request for guidance now depends on the model.

Two headless runs used the real Claude Code CLI pinned to `claude-haiku-5-5` at low effort with the local Phonon worker. Empty test memory, synthetic desktop, no mic, no playback. The first request starts with a cold planner and loaded voice. The second follows the first. Time from typed input to first non-silent audio buffer in milliseconds.

| Exchange | Run 1 | Run 2 |
|---|---:|---:|
| Capital of Japan → Tokyo | 2071 | 2408 |
| Which country is that city in → Japan | 1048 | 1179 |

A prior attempt requested an image on the follow-up. The test blocked that request. The prompt now directs the model to use conversational context first. Both measured runs answered without an image request. The model can still request a screen image in production.

The final scripted agent benchmark measured median dispatch of Open Safari at 0.428 ms (25), a simulated button through completion at 20.695 ms (9, includes 16 ms simulated response) and repeated play/pause through key dispatch receipt at 0.402 ms (21). The earlier model-only implementation spent 19.923 ms on the latter waiting for a second observation and planner turn. Native media keys now report key dispatch only. Playback state is unknown. The retired replay route was faster at 0.268 ms. Scripted planner timings exclude real inference. No matched Skydive run or universal speedup is established.

## Planner request transport

The Claude CLI receives the same newline-delimited JSON through a buffered write. A release-mode test alternated the old formatter and the buffered writer into a local pipe 62 times each, using 150 quoted control labels per request. Median elapsed time was 40.291 µs before and 10.625 µs after. P95 was 81.042 µs and 44.292 µs. This isolates serialization and writing. It excludes the network, model, desktop, recognition and speech.

Run `cargo test --release --locked --manifest-path engine/Cargo.toml --features native --lib planner_pipe -- --ignored --nocapture` with the SDK environment in the test guide. An experimental smaller playback cushion gave a slower first buffer under load (534 ms versus 393 ms in single runs). The existing 6,000-sample cushion is retained.
