# Verification

All of these run headless unless noted.

| Check | Command |
|---|---|
| [Local review](review/README.md) | `npm run review:test` on macOS with Chrome. The isolated live planner, voice and performance runs are separate. |
| Contracts | `npm test` |
| Settings window build | `npm run build` |
| Settings window render | `node scripts/preview.mjs && python3 tests/ui.py` (Playwright Chromium) |
| Portable engine | `cargo test --manifest-path engine/Cargo.toml --locked` |
| Agent loop, memory, sound filter, simulated desktop | `FLASH_SDK=$PWD/.sdk/stream cargo test --manifest-path engine/Cargo.toml --features native` |
| Real planner, pretend desktop | `FLASH_SDK=$PWD/.sdk/stream cargo run --release --manifest-path engine/Cargo.toml --features native --example ask -- SCREEN.jpg 1280 800 < requests.txt` |
| Whole jobs in a hidden Chrome | `cargo build --examples --manifest-path engine/Cargo.toml --features native && tests/web/run.sh NEW_FOLDER [lanes] [name part]` |
| Input ring | `clang++ -std=c++20 -O2 tests/input_queue.cpp -o /tmp/iq && /tmp/iq` |
| Native input delivery, no hardware | `bash tests/native_input.sh` |
| Bundled Nemotron, clean and mixed | `python3 tests/streaming_asr.py` with eight WAVs and ref.txt in .sdk/test-speech. Set `FLASH_MIX_DB=-30,-20,-10` to include the louder stress case. |
| Software echo and interruption | `cargo test --manifest-path engine/Cargo.toml --features native --lib residual_playback -- --ignored --nocapture` with the isolated models below. |
| Conversation controls | `cargo test --manifest-path engine/Cargo.toml --features native --test linked conversation_does -- --ignored --nocapture` with the isolated models below. |
| Recorded interruptions and pause | `ROUNDS=30 cargo test --release --manifest-path engine/Cargo.toml --features native --test stop_latency -- --ignored --nocapture --test-threads=1` with the exports below |

`ask` prints each step with its time. `FLASH_TRACE=FOLDER` records everything, read with `python3 scripts/trace.py FOLDER`.

Real-model tests are ignored by default. They need `FLASH_MODELS` pointing at the model folder, and
`live_input` also needs `FLASH_STOP_PCM`, a mono float32 16 kHz recording of the word "stop":

```sh
export FLASH_SDK="$PWD/.sdk/stream"
export FLASH_STOP_PCM="$PWD/.sdk/test-speech/stop.pcm"
export FLASH_MODELS="$(mktemp -d)"
cp -cR "$HOME/Library/Application Support/studio.flash.desktop/Models-v1/"{listen,speak} "$FLASH_MODELS/"
cargo test --manifest-path engine/Cargo.toml --features native --no-fail-fast -- --include-ignored --test-threads=1 --skip conversational_follow_up_is_voiced --skip five_live_requests
FLASH_BENCH_OPEN=1 cargo test --manifest-path engine/Cargo.toml --features native --test agent -- --nocapture
```

`engine/tests/chain.rs` checks that every step of one planner reply runs, in order, against freshly read controls.

`engine/tests/busy.rs` checks that a new request is answered at once while another task's page takes 3 seconds to open.

`engine/tests/ahead.rs` checks steps written ahead of their screen: a gathered feed, the right post, and a dead button.

The scripted planner in engine/tests/agent.rs checks that four new requests finish during a sustained scroll, a seventh spoken request passes queued work, and group cancellation and partial failure preserve child outcomes. The opt-in live conversation check requires five distinct answers and the parent must finish last. The case scorer rejects missing and duplicate results.

### Whole jobs in a hidden Chrome

57 jobs, one at a time by default. Set the second argument to run more in parallel. The planner is real, so one run proves little: run the suite several times and read every miss with
`python3 scripts/trace.py NEW_FOLDER/NAME.trace`. Besides the sites they cover a Sudoku page, a chess page and a pretend Chess app, pages left open
(`most_tabs`), speech that goes on after a pause, and a post saved while the feed scrolls. The board finder has only met these boards: real chess sites show hidden browsers a bot check.

### All 500 use cases

```sh
cd engine && FLASH_SDK=$PWD/../.sdk/stream cargo build --release --features native --example cases && cd ..
bash tests/cases/run.sh engine/target/release/examples/cases /tmp/cases-1          # everything, LANES=1 by default
bash tests/cases/run.sh engine/target/release/examples/cases /tmp/cases-2 161-180,300
```

The real engine and planner run against a pretend Mac. The score checks recorded actions, words and visible fields against
`expect.txt`. Some cases only check for an action or response. It cannot establish full task completion, real app state,
account changes, microphone input or voice playback. The Mac result column of
`docs/history/use-cases.csv` stays Unverified. It uses the selected planner’s allowance, about 700 planner replies for a full run, and it stops a lane when
the plan's limit is reached. First planner text measures the first reply from the model, including any retry. First result measures the first observed action or feedback. Missing times are excluded from medians.

`worlds.py` is what is on screen, `expect.txt` what must be seen for each case, `before.txt` what was said just before,
`shell` stands in for zsh. `score.py` counts an honest “I couldn't” as not passed, in a count of its own. The simulator in
`engine/examples/cases/` keeps the previous window, mail drafts, calendar edits and spreadsheet rows in memory
for one case. The disposable filesystem, planner sessions and journal can persist across cases in a lane.
The calendar uses the date when the fixtures are generated and a simulated local time of 09:40.
The research papers, quotations and data are fictional. The local search results are a fixed sample.
The `_initial` entries in `worlds.py` set starting conditions such as a paused video or a selected folder.
The test shell supports local Git and checksums. When `/usr/local/bin/node` is installed, `npm test`
runs Node test discovery in the sandbox. No packages are installed. Run `cargo test --manifest-path engine/Cargo.toml
--locked --features native --example cases` to check simulator state changes separately from the planner score.

`python3 tests/cases/isolation.py` checks the disposable shell on macOS. Each lane gets a copy of the small website
in `tests/cases/project` for the project tasks. The examples disable Rex and use a test home and shell.
Code review sessions cannot start from the simulated desktop. Set `FLASH_CASE_INTERVAL_MS=6000` to pace
the next request according to the number of replies in the previous one. The delay between cases is outside the task
clock. Service waits inside a task count toward its deadline. A failed or incomplete run exits nonzero.

### Long-horizon cases 501–700

```sh
FLASH_SDK="$PWD/.sdk/stream" cargo build --locked --manifest-path engine/Cargo.toml --release --features native --example web
python3 tests/horizon/check.py
python3 tests/horizon/run.py /tmp/flash-horizon-1
python3 tests/horizon/run.py /tmp/flash-horizon-2 501 502
```

`check.py` exercises the controls and persistence of all 200 synthetic browser fixtures without a planner. It uses
known answers to check the fixtures. A successful check earns no task passes.

`run.py` gives the planner the original spoken request and a local workspace in hidden Chrome. The expected choices,
required words and prohibited actions stay in the scorer. The browser records what actually changed. Reports include
the batch logs and `results.json`. Jobs in a batch share a warm planner with a fresh page for each case.
The long-horizon suite spaces jobs by default (`FLASH_CASE_INTERVAL_MS=12000` per planner reply).
Set it to 0 to run back to back. Time spent waiting for the planner within a job counts in full.

These checks cover a decision or action from each scenario. They do not exercise the entire workflow, follow-up
conversation, fault variant or external outcome in `docs/history/use-cases-long-horizon.csv`. Leave Mac results unverified.
Run the live suites sequentially since they share the signed-in account's rate and usage limits.

### Seven things at once

```sh
FLASH_SDK=$PWD/.sdk/stream cargo build --release --manifest-path engine/Cargo.toml --features native --example multitask
engine/target/release/examples/multitask "$(mktemp -d)" once gaps quick
```

The real engine and the real planner on a pretend Mac with separate windows. `once` says seven requests in one sentence,
`gaps` says them 2 seconds and then 1 second apart, `quick` 500 ms apart. Opening, reading and switching windows take about as
long as on a real Mac. Results are read from the final windows. The ten-second scroll must send its whole distance exactly once,
and any key, word or scroll that reaches another task's window fails the run. Name a pattern several times for more rounds.
`sorry1500` says "Open Twitter" and 1500 ms later "Oh no, sorry. Open Safari": Safari has to be in front in the end.
`ask`, `web`, `cases` and `multitask` default to Codex GPT-6.1 Terra Fast with low reasoning effort. Set `FLASH_PLANNER=haiku` to use Claude Code. `FLASH_WEB` names the built `web` runner.

`FloatTests.swift` and `HandsTests.swift` compile with `swiftc` together with the native sources they test.

On the real desktop (not headless), a test build hears lines from a file:
`FLASH_FEATURES=trial bash scripts/mac.sh`, then `Flash.app/Contents/MacOS/Flash --try FILE`.
A line starting `@3 ` is said 3 seconds later, beside what is already running.

The isolated `terra` test checks two simultaneous warm sessions, Fast and low effort with a fake Codex process. The `ahead` test includes a press that took effect but timed out before reporting success.

### Reaction and pause checks

Use the installed SDK and model fixture variables above. These checks use no real desktop input. The native motion test does not start capture.

```sh
export WAV="$PWD/.sdk/test-speech"
python3 tests/streaming_asr.py
cargo test --locked --manifest-path engine/Cargo.toml --features native --lib recognition::tests -- --ignored --test-threads=1
cargo test --locked --manifest-path engine/Cargo.toml --features native --lib bench_memory -- --ignored --nocapture
FLASH_BENCH_REACTION=1 cargo test --locked --manifest-path engine/Cargo.toml --features native --test agent -- --nocapture
FLASH_BENCH_SPEECH=1 cargo test --locked --manifest-path engine/Cargo.toml --features native --test live_input -- --ignored --nocapture
cargo test --locked --manifest-path engine/Cargo.toml --features native --lib compare_pause -- --ignored --nocapture
swiftc -O native/{Hands,Picture,ScreenChanges,Press,Chrome}.swift tests/HandsTests.swift -o /tmp/flash-hands-test && /tmp/flash-hands-test
swiftc -O -D FLASH_FRAME_TEST native/Picture.swift native/ScreenChanges.swift tests/ScreenChangesTests.swift -o /tmp/flash-motion-test && /tmp/flash-motion-test
```

See [reaction measurements](../docs/reports/reaction.md) for what these clocks exclude.

### Opt-in live Haiku conversation

Uses the signed-in Claude CLI with a blank journal and synthetic desktop. One test sends two fixed text questions, synthesizes the replies with Phonon and counts non-silent samples without playback. The other asks for five capital cities in one request and checks that each task returns its own answer. Use the SDK variables above and a fresh temporary directory.

```sh
export FLASH_MODELS="$(mktemp -d)"
cp -cR "$HOME/Library/Application Support/studio.flash.desktop/Models-v1/speak" "$FLASH_MODELS/"
cargo test --locked --manifest-path engine/Cargo.toml --features native --test conversation -- --ignored --nocapture
```

### Landing page

Run `npm run site:build`, then `python3 tests/landing.py` with Python Playwright and its Chromium headless shell and WebKit installed. The test serves only the production site on loopback. It checks the white page in light and dark mode, keyboard controls, the looping Mail, Calendar and Notes video and reduced-motion playback, platform availability, voice selection and muted playback, navigation, disclosure and copy controls at five widths. WebKit covers touch targets, safe navigation and scroll effects at four portrait sizes and one landscape size. The two WAV files use the project's Phonon voice worker. They load on demand and the page never opens the microphone.

The four silent loops are React illustrations. With the preview server running, open `/scene.html` for the 15-second meeting workflow or use `?example=finder`, `?example=sketch` or `?example=dictation` for the 12-second feature scenes. Add a `frame` query parameter in seconds to inspect a pose. The site plays the exported 60 FPS videos with native video elements at 2× speed, giving 7.5-second and 6-second loops. Check playback, manual pause, reduced motion and the alternating layout in the production build.

Sounds: `cargo test --features native --lib sounds` (synthetic snaps, claps, knocks, speech, music, and the Mac's own recorded alert sounds) and `--test sounds` (the runtime from microphone blocks to the `(sound snap)` token; links the installed recogniser models into a throwaway folder). `tests/web` job `snap to send` plays snaps into the microphone and checks the real planner sends the open email.
