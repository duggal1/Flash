# Handoff for the next model (GPT-6.3 Astra)

You take over Flash, a voice agent that controls this Mac for people who cannot use a keyboard. Read `AGENTS.md` first (it has a section on the parallel task design), then `failures.md`, `regressions.md` and `features.md`.

## Rules that do not change

- The planner stays **Claude Code Haiku 5.5** at low effort. Do not swap it for another model. Free OpenCode models may be used only as outside tester agents.
- **Never ask the person anything** except before spending money or erasing for good. Passwords are always handed to the person.
- A request is **done only when seen done**. Never stop halfway.
- **Several requests run at once**, each in its own window, laid out side by side.
- Flash's custom cursor is its body. It shows whenever Flash works and never in the settings window.
- **Test headlessly** by default: the `ask` example (real model, pretend desktop), `tests/SketchShots.swift` for drawings, engine tests. Use the real desktop only when a change cannot be checked any other way.
- If something does not work after a fair try, **stop and write it down** here rather than piling on patches.

## Current handoff

Read the [feature status](features.md#implementation-status-after-headless-testing) and [measurements](failures.md#follow-up-measurements) before the original list below. The current build has direct AX presses, numbered controls, model-directed app launches, OCR, a guide restriction, partial background navigation and a corner pill. The drawing grammar accepts `sketch pet 640 400 520 dog honey` and `cat` in place of `dog`. It draws a stylized portrait. Five fixture renders do not establish realism.

Still open are matched live timings, five real windows, speech-pause planning, verified outcomes, playlist authentication and five distinct saved videos, a strong chess game, and the live permission, audio and overlay checks. No end-to-end results have been added to the 500-case catalog.

## Original work list

1. **Realistic drawings.** Haiku cannot paint a convincing animal from raw coordinates (see failures.md). Try something fundamentally different, for example a small library of parametric shapes (animal bodies, trees, people) the model fills in with a few numbers, or vector art from a local model. Measure with headless renders of the same 5 requests before and after. Do not bring back the medium-effort painter, which was worse.
2. **Speed of the first action.** Start the model call at the speech pause (see features.md item 7), and press elements through Accessibility instead of moving the mouse (item 1). Report before and after with n ≥ 20.
3. **True parallel acting.** Background keys and AX presses per window (features.md item 2), so tasks stop waiting for each other.
4. **Finish the two open live tasks:** a YouTube playlist of five videos (needs the person signed in to Google), and a chess game against a strong engine (chess.com locks those bots. lichess.org lets anyone play a Stockfish level without an account).
5. **Task cards:** move them to a corner so they never cover windows or drawings.
6. **Live checks for the new parts:** play a YouTube video and talk over it (only your words should run), "captions on", the pill face pause, "Allow all" on a fresh account, and "prompt that" with a Claude Code window open.
7. **Verify live, once,** with a screen recording: the cursor staying visible through a task, the brush tools on the real overlay, and the Apple Events prompt.

## How to build and test

```sh
cd /Users/harshitduggal/side-projects/Flash
FLASH_SDK=$PWD/.sdk/stream cargo test --manifest-path engine/Cargo.toml --features native   # engine + agent loop
npm test && npm run build                                                                      # contracts + settings UI
swiftc -O -parse-as-library native/Sketch.swift tests/SketchShots.swift -o /tmp/SketchShots   # headless drawing
FLASH_SKETCH=out.lines FLASH_ITEMS=items.txt engine/target/release/examples/ask blank.jpg 1280 800 < requests.txt
FLASH_FEATURES=trial bash scripts/mac.sh   # test build; Flash.app --try FILE hears each line ("@3 words" is said 3 s later beside running tasks)
```

`FLASH_SHOW_REPLIES=1` prints the model's raw replies.

## Accessibility follow-up

Use headless tests only until the owner changes that instruction. The visible Chrome probe is opt-in. Read the [plan and evidence](accessibility-plan.md) before interpreting window or control timings. The workspace build does not update the installed app.
