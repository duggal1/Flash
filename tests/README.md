# Verification

All of these run headless unless noted.

| Check | Command |
|---|---|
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

`engine/tests/ahead.rs` checks steps written ahead of their screen: a gathered feed, the right post, and a dead button.

The scripted planner in engine/tests/agent.rs checks that four new requests finish during a sustained scroll, a seventh spoken request passes queued work, and group cancellation and partial failure preserve child outcomes. The opt-in live conversation check requires five distinct answers and the parent must finish last. The case scorer rejects missing and duplicate results.

### Whole jobs in a hidden Chrome

49 jobs, about 3 minutes with 4 lanes. The planner is real, so one run proves little: run the suite several times and read every miss with
`python3 scripts/trace.py NEW_FOLDER/NAME.trace`. Besides the sites they cover a Sudoku page, a chess page and a pretend Chess app, pages left open
(`most_tabs`), speech that goes on after a pause, and a post saved while the feed scrolls. The board finder has only met these boards: real chess sites show hidden browsers a bot check.

### All 500 use cases

```sh
cd engine && FLASH_SDK=$PWD/../.sdk/stream cargo build --release --features native --example cases && cd ..
bash tests/cases/run.sh engine/target/release/examples/cases /tmp/cases-1          # everything, about 7 minutes
bash tests/cases/run.sh engine/target/release/examples/cases /tmp/cases-2 161-180,300
```

The real engine and the real planner run against a pretend Mac. This proves that a request is understood and planned and that
the words and steps are right. It proves nothing about real apps, accounts, hearing or the voice, so the Mac result column of
`docs/use-cases.csv` stays Unverified. It uses the Claude plan: about 700 planner replies for a full run, and it stops a lane when
the plan's limit is reached.

`worlds.py` is what is on screen, `expect.txt` what must be seen for each case, `before.txt` what was said just before,
`shell` stands in for zsh. `score.py` counts an honest “I couldn't” as not passed, in a count of its own. Menus in
`examples/cases.rs` list all their entries, never only the one a case needs.

### Seven things at once

```sh
FLASH_SDK=$PWD/.sdk/stream cargo build --release --manifest-path engine/Cargo.toml --features native --example multitask
engine/target/release/examples/multitask "$(mktemp -d)" once gaps quick
```

The real engine and the real planner on a pretend Mac with separate windows. `once` says seven requests in one sentence,
`gaps` says them 2 seconds and then 1 second apart, `quick` 500 ms apart. Opening, reading and switching windows take about as
long as on a real Mac. Results are read from the final windows. The ten-second scroll must send its whole distance exactly once,
and any key, word or scroll that reaches another task's window fails the run. Name a pattern several times for more rounds.

`FloatTests.swift` and `HandsTests.swift` compile with `swiftc` together with the native sources they test.

On the real desktop (not headless), a test build hears lines from a file:
`FLASH_FEATURES=trial bash scripts/mac.sh`, then `Flash.app/Contents/MacOS/Flash --try FILE`.
A line starting `@3 ` is said 3 seconds later, beside what is already running.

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
