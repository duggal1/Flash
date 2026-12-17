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
| Drawing | `swiftc -O -parse-as-library native/Sketch.swift tests/SketchShots.swift -o /tmp/SketchShots && /tmp/SketchShots LINES.txt OUT/ 1` |
| Input ring | `clang++ -std=c++20 -O2 tests/input_queue.cpp -o /tmp/iq && /tmp/iq` |

`ask` prints each step with its time. `FLASH_SKETCH=FILE` writes the drawing lines it sends, so
`SketchShots` can render them. `FLASH_SHOW_REPLIES=1` prints the planner's raw replies.

Real-model tests are ignored by default. They need `FLASH_MODELS` pointing at the model folder, and
`live_input` also needs `FLASH_STOP_PCM`, a mono float32 16 kHz recording of the word "stop":

```sh
FLASH_SDK=$PWD/.sdk/stream FLASH_MODELS=~/Library/Application\ Support/studio.flash.desktop/Models-v1 \
  cargo test --manifest-path engine/Cargo.toml --features native --test linked -- --ignored --nocapture
```

`FloatTests.swift` and `HandsTests.swift` compile with `swiftc` together with the native sources they test.

On the real desktop (not headless), a test build hears lines from a file:
`FLASH_FEATURES=trial bash scripts/mac.sh`, then `Flash.app/Contents/MacOS/Flash --try FILE`.
A line starting `@3 ` is said 3 seconds later, beside what is already running.
