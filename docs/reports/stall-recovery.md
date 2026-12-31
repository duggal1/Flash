# Flash development performance and stall recovery

30 December 2026 · macOS · local working tree based on `b81be89`

The development build recovered from deliberately stopped helpers and kept working through two minute-long browser runs. The original desktop incident remains unconfirmed. The saved trace stops around a window read without a clean shutdown. It does not identify what blocked. The installed app was left alone.

## Long tasks and follow-ups

Each run used GPT-6.1 Terra, an isolated hidden Chrome instance and a local feed. The input was a typed request to scroll for a minute. At about 21.5 seconds another request asked Flash to bookmark the middle post and keep scrolling. The check counted actual scroll events, verified the bookmark and checked both job outcomes.

| Trial | Scroll events | First to last event | Follow-up queue | Follow-up execution | Original job |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 600 | 64.45 s | 1 ms | 1.577 s | 65.8 s |
| 2 | 600 | 64.48 s | 3 ms | 1.282 s | 66.5 s |

Each run produced one bookmark. These cases exercise scheduling, browser actions and the planner. They do not exercise a physical microphone, macOS overlay visibility or a live social account.

## Failure tests

- Suspended the actual Nemotron helper after 20 seconds, made the first reload fail, then supplied fresh speech. The blocked call returned within the 10 s test limit. The incomplete turn was discarded and the next command decoded correctly. Also checked worker death, independent input lanes and late malformed replies.
- Blocked a planner pipe with a 2 MB write and tested an incomplete reply followed by continuous notifications. Both stalled sessions terminated within the asserted deadlines. Writes have a three-second limit. Subsequent planner output must make progress to extend a turn.
- Delayed the activity indicator and filled scheduler slots with waiting tasks. A new command ran both during the wait and immediately after cancellation. Activity revisions protect the cursor from late hide requests.
- Blocked two window inspections in a constrained Swift test, checked 2,000 excess requests and verified recovery. Production reads have a two-second deadline and at most eight outstanding inspections. A timeout releases the caller. It cannot cancel an already blocked system call.
- Exercised 1,000 input cycles, missing callbacks, silent buffers, render errors, resumed data, overflow, interruption and residual echo. Valid silent input keeps the heartbeat alive. The microphone watchdog reacts after two seconds without valid callbacks. The audio tests used injected buffers and silent sinks.
- Forced a speaker reopen during the first progress buffer and finished the job while the buffer was rejected. The first accepted speech was the final confirmation. No old update was replayed.

## Performance

| Measure | Earlier development run | Updated development run |
| --- | ---: | ---: |
| Time for 4,000 verified browser presses | 101.728 s | 69.028 s |
| Verified presses per minute | 2,359 | 3,477 |
| Median recognition after endpoint | 3.06 ms | 3.50 ms |
| 95th percentile after endpoint | 24.02 ms | 12.29 ms |
| Exact command recognition | 45/48 | 45/48 |
| Separate listener check | 6/8 | 6/8 |

The fixed grid was 1.47× faster. Each press was checked in order. Guarded dispatch measures the interval between starts and still rechecks cancellation, target window and revision. A named submit control must match the current draft and live button. Flash returns to the planner sooner when the requested button is missing and does not press Return as a substitute.

The paired recognition run used 48 synthesized commands. Both paths used the same Nemotron model. In the same run, ordinary decoding took 116.05 ms median after the endpoint versus 3.50 ms with speculative decoding. That optimization already existed in the previous build. Both still wait for 350 ms of silence. The updated run had 46/48 within 15 ms after the endpoint and a 114.35 ms maximum. This is not end-to-end latency.

Exact recognition remains 93.75%. Both paths substituted “brand” for “branch” twice and “All” for “Pull” once. The separate listener test failed because “Approve” became “Approved” and “Type hello world” became “Taipello World”. No model weights or phrase-specific corrections were added.

## Terminal comparison

Twenty allowlisted commands, ten shuffled rounds after warmup, same zsh pseudoterminal harness. Medians include each parser separately and the full parser-to-terminal round trip. The Flash harness links this checkout. Peer parsers use the local baseline checkouts.

| Parser | Parse µs | Round trip ms | Correct |
| --- | ---: | ---: | ---: |
| Flash development | 3.65 | 0.156 | 200/200 |
| DeskDive | 3.67 | 0.167 | 200/200 |
| Open Voice Cursor | 58.85 | 0.227 | 200/200 |
| NanoSkydive | 41.92 | 0.244 | 200/200 |
| Benson | 44.33 | 0.260 | 200/200 |

Flash completed this narrow round trip 1.57× as fast as NanoSkydive. The comparison excludes speech, reasoning, screen perception, startup and desktop execution. It says nothing about the full commercial Skydive app.

## Speech during execution

Actions and speech run on separate workers. The blocked-speaker test forced the first output submission to fail and held the second submission until the simulated feed had advanced seven screens and the job ended. The host then received the progress and final speech in order. The test now waits for both synthesis acknowledgements before teardown.

One stressed run missed the original 700 ms final speech deadline. Flash now warms its existing voice with the actual standard acknowledgement. A second failure occurred when generating a progress update took 3.7 s and it expired. Flash now uses idle time after readiness to synthesize its five fixed action descriptions. Incoming speech preempts this work at the next chunk. Only completed audio for the same words and voice is reused. A delayed update that has not started playback is discarded when the job ends. Variable responses are still synthesized on demand.

The stress harness initially recorded a 560 ms gap at a sentence boundary. The new buffering logic accounts for audio still playing from the previous sentence. Two retests delivered 327,840 of 327,840 samples each. One had no gap and one had an 11.3 ms sentence gap. First sound took 277 and 469 ms respectively under eight CPU load threads. These are simulated speaker timings. Neither measures physical sound reaching a listener.

### Final voice and workflow retest

The last eight-thread speech run delivered all 327,840 samples without an underrun. First sound took 701 ms. Ten dynamic spoken phrases had a median first non-silent buffer of 94 ms. Cold speech and CPU contention remain significant.

All five final reply tasks passed with real GPT-6.1 Terra and Phonon, typed requests and local browser fixtures. Each task produced the expected action at the right destination, a progress buffer during work and a completion buffer. The recording attachment was simulated. No messages were sent externally.

| Task | Elapsed |
| --- | ---: |
| Reply to Jonas | 4.7 s |
| Reply in feed | 5.9 s |
| Email reply | 7.5 s |
| Recording reply | 10.8 s |
| Reply to a comment | 4.8 s |

All ten fixed phrases came from the selected voice's prepared audio. First non-silent buffers reached the silent test host in under 1 ms from enqueue at millisecond resolution. This excludes preparation, existing playback and hardware latency. The earlier development median for the five workflows was 5.1 s. The final median was 5.9 s under concurrent build and test load. This sample does not demonstrate faster end-to-end tasks, a 100× speedup, or 99% accuracy.

The optimized app build succeeded. The default native suite passed 82 tests and skipped 37 opt-in tests. Fourteen portable tests, nine JavaScript checks and ten additional interruption and microphone checks passed. The separate listener accuracy test remained red. The installed build was neither replaced nor launched.

## Reproduction and evidence

Use the existing development model directories and a machine configured for the Flash test suite. The model and planner tests are opt-in. The web runner requires the local test shell and an isolated browser. Run the examples from the repository root.

```sh
cargo test --manifest-path engine/Cargo.toml --features native --locked
cargo test --manifest-path engine/Cargo.toml --features native --locked --lib runtime::recognition::tests -- --ignored --test-threads=1
cargo test --manifest-path engine/Cargo.toml --features native --locked --lib finished_progress -- --ignored
cargo test --manifest-path engine/Cargo.toml --features native --locked --test speech_stream -- --ignored --nocapture --test-threads=1
cargo test --manifest-path engine/Cargo.toml --features native --locked --test ahead -- --ignored
cargo test --manifest-path engine/Cargo.toml --features native --locked --lib paired_endpoint_corpus -- --ignored --nocapture
cargo test --manifest-path engine/Cargo.toml --features native --locked --lib commands_through_listener -- --ignored --nocapture
cargo test --manifest-path engine/Cargo.toml --features native --locked --lib browser_grid_receipts -- --ignored --nocapture
bash tests/native_input.sh
cargo build --manifest-path engine/Cargo.toml --features native --locked --example web
export FLASH_AX_ONLY=1 FLASH_PLANNER=gpt-6.1-terra FLASH_SHELL="$PWD/tests/cases/shell" FLASH_REX=/usr/bin/false
engine/target/debug/examples/web tests/web/recovery.json
FLASH_WEB_NARRATION=1 bash tests/web/run.sh "$(mktemp -d)/replies" 1 reply
```

Local evidence is in the ignored `.sdk/flight30/recovery/` directory. See `current.log`, `current-stress.log`, `current-release.log`, `long.trace`, `minute.trace`, `refault.log`, `native.log`, `hands.log`, `dom.log`, `paired.log`, `dictation.log`, `terminal.csv`, `restress.log`, `laststress.log`, `idle.log`, `release-ahead.log` and `readyweb/`. Earlier results are in [continuous execution](continuous-execution.md). Test counts overlap. The opt-in matrix was run selectively.
