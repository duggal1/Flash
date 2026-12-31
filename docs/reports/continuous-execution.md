# Continuous execution • December 30

Go ahead for development and isolated measurement. Keep the existing planner, Nemotron and Phonon. Keep the installed app and live accounts untouched. A release requires evidence.

1. Preserve the working tree and baseline speech, task and click measurements. Separate endpoint, decoder, first command, dispatch, receipt and playback.
2. Decouple progress from success claims. Use one interruptible narrator. Bound progress, protect final reports, record delivery failures and keep the hands moving.
3. Reduce interruption delay without cancelling jobs on room noise. Preserve corrections and the shared input lock.
4. Measure supported recognition contexts against both fixed suites. Require final text before actions. Target 10–15 ms finalization and 99% exact commands.
5. Reuse current screen evidence, discard stale work, and constrain planned batches to unique, revalidated targets. Verify every consequential result before continuing.
6. Measure 2,000–4,000 correct taps/min separately from dynamic workflows. Never use throughput to excuse a wrong target.
7. Exercise cancellation, speech overlap, changing layouts, delayed responses and failures. Record failed gates as well as passes. Do not promote synthetic dispatch or prerecorded probes to real application results.

## Development results

Mac arm64, working tree based on b81be89. The optimized binary is in src-tauri/target/release. Neither app bundle was replaced. This is a development measurement, with no live account, microphone, speaker or personal screen involved.

### Recognition

The same resident Nemotron decoder heard 48 prerecorded commands in each mode. Each 16 kHz recording arrived in 20 ms blocks at wall-clock speed. The endpoint test measures lateness relative to the scheduled last detector frame. It excludes the existing 350 ms quiet window, the planner and the action. Case and punctuation are normalized. These recordings also informed timing selection, so this is a regression set.

| Measure | Ordinary finish | Overlap after 200 ms of quiet |
|---|---:|---:|
| Median finalization | 123.06 ms | 3.06 ms |
| p95 | 224.79 ms | 24.02 ms |
| Maximum | 413.34 ms | 110.53 ms |
| Within 15 ms | 0/48 | 43/48 |
| Exact transcripts | 45/48 | 45/48 |

Both modes substituted “brand” for “branch” twice and “All” for “Pull” once. An earlier 150 ms candidate lost a plural. The final threshold preserved the baseline score. One clip triggered replay. All 750 synthetic interrupted pauses preserved every sample. The separate listener dictation test failed on both original and updated code at 6/8. “Approve” became “Approved” and “Type hello world” became “Taipello World”. No corrections were hardcoded. The 99% and p95 latency targets remain open.

### Working while speaking

Real GPT-6.1 Terra, accessibility data from hidden Chrome with intercepted local pages, and real Phonon audio delivered to a silent host. The latest five runs all emitted non-silent progress PCM during active work and non-silent final PCM. The recording case used a simulated attachment. The tests start with text and check each destination and recorded outcome. These are task checks on fixtures, insufficient for a 99% field accuracy estimate.

| Task | Seconds | Planner responses | First progress PCM | First final PCM |
|---|---:|---:|---:|---:|
| X targeted reply | 3.2 | 2 | 60 ms | 77 ms |
| X feed reply | 5.0 | 3 | 119 ms | 186 ms |
| Email reply | 7.9 | 2 | 87 ms | 67 ms |
| Attachment reply | 5.1 | 2 | 29 ms | 83 ms |
| Comment reply | 5.2 | 2 | 65 ms | 69 ms |

The first planner response took 1.025–1.255 seconds across these tasks. Audio times start when each phrase entered the queue. Four final reports used the verified “Done” fallback. Email recovered from one missing field name without typing in the wrong place. The earlier narrated comment run took 16.8 seconds and selected the thread opener first. The new selection logic compares enabled controls before and after typing. Both subsequent runs passed in 4.8 and 5.2 seconds. Planner timing varies between runs.

A separate blocked-speaker test rejected the first audio buffer, then withheld acceptance until Flash completed the seven-screen save workflow. The test verified the selected post, update deduplication and both audio deliveries in order. A worker exiting after the test closed its pipe printed BrokenPipe on one earlier run. The repeat passed cleanly.

### Native checks

The onset detector held output within 18 ms of a sample threshold across 500 variants of a recorded stop at five rates. This excludes microphone buffering and hardware output. A hold preserves the read position. The normal recognizer still decides whether to interrupt. The input bridge test exercised 1,000 lifecycles, sustained holds, overflow and a recorded command. A separate queue test exercised 30,000 ordered blocks. The frame encoder passed 200 synthetic post-action cycles with median 11.75 ms, p95 18.56 ms and maximum 32.89 ms. An overloaded 101-frame burst coalesced into one encode. Live display latency is unmeasured.

The targeting tests exercised 2,500 layout iterations with four assertions each and cancellation or revision changes in 100 batches covering all ten positions. A simulated 4 ms receiver measured 3,282–3,335 clicks/min. This measures dispatch capacity.

The separate Chrome test measured **4,000/4,000 trusted click events on the correct buttons in order** in 101.728 seconds, or 2,359/min. The real Flash scheduler sent 40 batches through the test browser bridge. Each batch traversed the same fixed board of 100 buttons in a non-adjacent order. The clock includes reading the DOM event log after every batch. The initial fixture inherited a page margin and failed at the first receipt. The corrected fixture checks all 100 hit targets before timing starts. This measures a fixed board with predetermined coordinates. It excludes planner decisions, the macOS event path and moving targets.

### Voice under contention

Two final voice stress runs each delivered 327,840/327,840 samples to the test host. Earlier competing runs had synthesis gaps over five seconds. After worker warmup and bounding its default thread count, the two runs had a zero and a 54 ms worst gap. First sound under full CPU load took 353 and 514 ms. Across two ten-sample probes, first non-silent buffers arrived in under 80 ms for 11/20 phrases. The 80 ms target remains open. The interruption suite passed ten checks. The full stop request took 791–810 ms from recorded onset or 380–399 ms after the recorded word ended, separate from the temporary acoustic hold.

### Reproduction

Local evidence is in the ignored .sdk/flight30 directory. See paired2.log, web-confirm, voice3.log, voice4.log, interrupt4.log, dom2.log, screen.log, final4.log, unit5.log, portable5.log and ready.log. The native suite passed 77 tests with 33 opt-in tests skipped by default. The final library rerun passed 70 with 11 ignored including the new browser benchmark, run separately. The portable suite passed 14. Counts overlap. The full opt-in matrix and a live desktop session were not run.

From the repository root with the existing SDK, model assets and both corpus folders available, use a fresh output directory for the browser jobs. The browser workflows consume planner allowance.

```sh
export FLASH_MODELS="$PWD/.sdk/flight30/models" WAV="$PWD/.sdk/test-speech"
export FLASH_STOP_PCM="$WAV/stop.pcm" FLASH_CORPUS="$HOME/Developer/VoiceBaseline"
export FLASH_AX_ONLY=1 FLASH_WEB_NARRATION=1 FLASH_PLANNER=gpt-6.1-terra
export FLASH_REX=/usr/bin/false FLASH_SHELL="$PWD/tests/cases/shell"
cargo test --manifest-path engine/Cargo.toml --locked --features native
cargo test --manifest-path engine/Cargo.toml --locked --features native --lib paired_endpoint_corpus -- --ignored --nocapture
cargo test --manifest-path engine/Cargo.toml --locked --features native --lib browser_grid_receipts -- --ignored --nocapture
cargo test --manifest-path engine/Cargo.toml --locked --features native --test ahead --test speech_stream --test stop_latency -- --include-ignored --test-threads=1 --nocapture
cargo build --manifest-path engine/Cargo.toml --locked --features native --example web
bash tests/web/run.sh .sdk/flight30/web-repeat 1 reply
```
