# Stop speaking within 50 ms

28 December 2026 · Plan and baseline · Apple M1, 8 GB · No runtime change

When a person starts speaking, Flash should immediately pause its own voice. In Review, also pause new preview writes so a correction can arrive safely. Only the planner decides which work to cancel. A request like “stop this one and leave export running” must preserve the export.

## Before and target

Times in milliseconds. Targets are proposed release criteria. The only measured alternative so far is the rejected detector experiment below.

| Measurement | Before | Target |
|---|---:|---:|
| Speech onset to host silence request, 10 ms input blocks | 798 median, 791–811 | Early pause reaches the renderer within 35 ms |
| Same, 32 ms input blocks | 797.5 median, 794–804 | Report separately if the device cannot fit the budget |
| Speech onset to audible silence | Unmeasured | Under 50 ms on each supported route |
| Speech onset to Review worker holding new writes | Unmeasured | Under 50 ms, including queue delay |
| End of speech to selected Review cancellation | 2,532 warm, 2,107 cold, one each | Measure separately from the hold. No wrong cancellations |
| First Review request complete, warm, median / p95 | 2,007 / 3,148 | 1,600 / 2,800 |
| First Review request complete, cold, median / p95 | 4,378 / 6,795 | 3,800 / 5,900 |

The [interruption test](../../engine/tests/stop_latency.rs) feeds the same recorded word eight times per block size at 16 kHz, after each block is captured. The first and last samples above 0.02 in magnitude mark the word for measurement only. It uses the real local speech models and a simulated speaker. The old test started the clock at word end and handed over whole buffers at their start. Neither software measurement includes device latency.

The [Review results](review-results.md) use `gate-v2` for text requests, 60 per mode, and `voice3` for spoken R07. Both R07 stop commands were follow-ups on live connections. Warm and cold describe how the scenarios began. Warm startup itself took 3,706 ms at the median. Keep startup in the full-session comparison.

## Why the pause must happen earlier

[Hearing](../../engine/src/hearing.rs) waits for a non-echo partial transcript before it asks for silence. The current recognizer advances in 560 ms steps. Keep its accuracy settings. Waiting for a word already spends the entire budget.

I tested changing the [detector](../../engine/src/speech.rs) attack from about 42 ms to 20 ms in isolation. Eight clean fixtures, each shifted through ten 1 ms alignments, used 10 ms blocks and default sensitivity. These are sample-clock delays from clip start to detector activation. They exclude the renderer and device. The 80 alignments are repeated inputs, not independent speakers.

| Detector | Median / p95 | Under 50 ms | False starts on 25 ms noise bursts |
|---|---:|---:|---:|
| Current | 48 / 83 | 52/80 | 0/80 |
| Shorter attack | 18 / 53 | 72/80 | 80/80 |

Reject that change. The short bursts used the noisy-room generator's low-pass noise scaled by 0.6, with no speech. Both detectors also fired on sudden fan noise. A detector start alone is unsafe evidence for cancelling a task.

The [noisy-room test](../../engine/tests/noisy_room.rs) now follows WAV chunks. The supplied files start PCM at byte 4,096. Reading from byte 44 injected metadata and shifted the noise mixture. The corrected run scored **6/8** exact, median endpoint 494.5 ms, worst 891 ms. “Approve” became “Approved” and “hello” became “Pello”. Preserve the old 7/8 as historical data and compare future changes on identical decoded inputs.

## Implementation order

1. **Measure the actual path.** Timestamp capture, input delivery, possible speech, first zeroed render buffer, worker hold, recognized speech and cancellation against one monotonic clock. Count missing events. Use [Audio.swift](../../native/Audio.swift) and [Input.mm](../../native/Input.mm). Measure real capture and render sizes before selecting a budget. Aim for 20 ms of input evidence including capture, 5 ms for delivery and detection, 10 ms to the next render, 10 ms already buffered and 5 ms margin.
2. **Pause speech reversibly.** Use the existing echo-processed mic stream on the input delivery queue, ahead of recognizer waits. Test a lightweight speech activity check against the negative controls first. Set one atomic pause flag. In the render callback, zero every channel without pulling the player while paused. Keep locks, allocations, inference and messages off the callback. Bound queued speech. On echo or noise, resume the same phrase. On confirmed speech, invalidate stale audio through the existing speech generation before releasing the pause. Test timeout, device change, playback races and microphone shutdown.
3. **Protect Review independently.** Move the existing [write hold](../../engine/src/reviews.rs) earlier, even while Flash is quiet. Transfer it to the recognized request without a gap. Recheck the [hold generation](../../review/interruptions.ts) immediately before dispatch. Let reads finish. An already dispatched write needs readback. A pause cannot retract it. Keep explicit Stop immediate and independent of speech recognition.
4. **Shorten verified Review work.** In the [per-request data](review-trials-results.csv), median first planner text took 1,146 ms warm and 3,475 ms cold. Finishing the decision after first text took only 71 / 80 ms. Work after the decision took another 670 / 691 ms at the median. First instrument session acquisition, context preparation, browser navigation, verification and readback separately. Compare interactive startup with the current benchmark. Try overlapping planner preparation with worker opening after project validation. Keep the existing fresh browser contexts, full decision checks and result verification. Keep only changes that improve matched end-to-end times.

## Acceptance

- Run 1,000 interruptions across different speakers, quiet starts, noise, echo, repeated interruptions, speech synthesis load and concurrent Review. Include separate noise-only controls. Report p50, p95, p99, worst, missed speech and false pauses per hour. Require zero stale audio, wrong cancellations or writes through a held barrier. Reject any increase in false pauses against the matched baseline.
- Verify the speaker path with calibrated loopback for built-in, wired and Bluetooth routes separately. Count every delay of 50 ms or more. Claim a strict pass only for a route with zero misses in the measured sample. A silent test host cannot prove this.
- Repeat the [frozen Review suite](../../tests/review/README.md) on Terra low/Fast with 60 warm and 60 cold text cases and 24 spoken scenarios. Retain every failure and compare startup, first observed result, spoken verdict and full completion under matched load. Require 120/120 and 24/24 with no duplicate writes or false passes. Compare noisy transcripts separately.

A 1,000× improvement would allow about 2 ms for the entire warm Review request. The measured planner alone takes over a second at the median. The priority is giving the speaker control immediately while useful work continues.
