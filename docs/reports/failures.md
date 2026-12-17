# Failures

Everything that did not work, was slow, or was only half done, as seen on this Mac (M1, 8 GB, macOS 27.2) on 2026-12-17. Numbers are from single runs unless a count is given.

## Follow-up measurements

On the M1, 25 typed “open Safari” requests per version with habits cleared, a scripted planner and a fake desktop measured median time to dispatch of 3.396 ms before and 0.263 ms after the local route. Nearest-rank p95 was 4.917 ms and 2.046 ms. These are debug engine timings, excluding speech, real inference and Safari startup. The cloud and five-window latencies below remain open. Reproduce with the command in [tests](../../tests/README.md).

Five simulated presses reached the native boundary concurrently. Real accessibility delivery remains unmeasured. The pill now starts at the upper right and narrower screens use fewer window columns. Overlap remains possible. Five offscreen portrait fixtures rendered without rejected shapes. Realism and diagram correctness remain open.

## Original speed measurements

- **First action after speech: about 0.85 to 1.1 s with one task**, almost all of it the model's first token (measured about 850 ms on Anthropic's side). The 100× target (under 100 ms) is not met for new requests. At the time, only learned habits replayed instantly (under 1 ms).
- **With 4 to 5 tasks at once, each step takes 2 to 4 s.** The model's first token rose to 1.1 to 3.2 s per reply under that load, and one look took 7.8 s while other tasks held the hands.
- **Pictures cost 1.3 to 1.5 s per reply** instead of 0.8 s, growing to 2.2 to 3.9 s by the 8th picture.
- **Opening a page waits up to 2.5 s** for its title, and up to 5 s for a new browser window.
- **Splitting a single request into one task wastes one model round trip** (about 1.2 to 1.5 s). The split is now refused, but the round trip is still spent.

## Tasks that did not finish

- **YouTube playlist of five videos:** first attempt saved one video, then said it "hadn't got there yet". The retry hit a Google password prompt and was handed to the person. Not proven.
- **chess.com bot at about 2000:** the bots near 2000 (Xavier 1900, Manuel 2100) show Unlock on this account. Flash tried their pages directly and could not start a game. It also asked "Want me to start with Pablo?", which breaks the never-ask rule.
- **Gmail, first live run:** an old learned reply ("I can't read the emails from here yet") was replayed. Fixed: such replies are never replayed now.
- **Twitter, first live run:** opened the feed and ended without scrolling. Fixed: opening a page never ends a request unseen.
- **The tester agents (OpenCode, free models):** tasks 1 and 4 failed on the old build (see above). Testing them through OpenCode was stopped.

## Drawing

- **Realistic animals are poor.** Six attempts at "a golden retriever in a park" gave 1, 12, 13, 35, 37 and 62 lines. The best looks like a cartoon dog; most look like lumps. A separate painter at medium effort made it worse (see regressions.md) and was removed.
- **The model sometimes writes drawing lines without `sketch`.** These were thrown away silently. Fixed: bare shape lines are drawn.
- **The model sometimes writes "..." in place of points** or invents shapes ("tail"). Those lines are not drawn.
- **Diagrams:** good, but layout is the model's guess. Arrows sometimes start at the wrong box (Netflix: the "video chunks" arrow left Queues, not the CDN).
- **Flash's own task cards sit over the middle of the screen** and cover part of a drawing.

## Multitasking

- **Re-laying out windows moves other tasks' windows.** Their next click is refused ("your window was resized"), costing a re-read. The playlist task gave up once because of this before the message was softened.
- **Windows left over from earlier work are not part of the grid** and can sit on top of task windows.
- **Chrome windows have a minimum width**, so a 3-across grid on a 1440-point screen overlaps slightly.
- **Tasks take turns with one mouse.** Two tasks never act at the same instant.

## Live run, 2026-12-17 12:49 (architecture on screen)

- The diagram was drawn over the live screen in about 6.5 s from the request (14 shapes). Verified in the screen recording.
- **The planner's first reply misread the screen.** A picture of an earlier diagram was open in another app, and it said the sketch was "already on screen" before drawing a new one. That cost one extra reply.
- **The system audio permission prompt appeared over the drawing.** Launched from a terminal, macOS credits the prompt to the terminal instead of Flash.
- **The task card covers the top middle of the screen,** over the diagram's title.
- **The test runner closes Flash a few seconds after the last task,** which removes the drawing. That is the test runner, not the app.

## Not tested yet

- Hearing the Mac's own sound with a real YouTube video playing, and the captions card.
- The pill face's instant pause by hand.
- "Allow all" prompts on a fresh account.
- Writing a prompt into a live Claude Code window.

## Other

- **Spoken "Want me to…" questions** still happen when a task cannot finish.
- **Not tested live:** the cursor staying visible through a whole task, the Apple Events permission prompt, the new brush tools on the real overlay, the last two builds' changes on the real desktop.
- **The 500 use cases:** none is proven end to end.

## Combined workspace verification

The final headless native suite passed 38 tests with the model fixtures enabled. The portable suite passed 10 tests. Settings built and the Chromium onboarding and history flow passed. The queue, Swift hands and floating-card harnesses passed. The Tauri debug binary linked. The Node suite passed 8 of 9 checks. The settings configuration gained a native popover effect during concurrent work, conflicting with the existing prohibition in `tests/bridge.test.mjs`. Neither the check nor the setting was removed. Physical input, live services and signed release acceptance remain open.

## Latest headless verification

The native engine passed 40 checks including local speech fixtures and a simulated desktop. The portable suite passed 10 checks. The Node contract suite passed all nine after aligning the settings check with the committed popover. Headless Chromium setup and settings, Swift control and card checks, the C++ input queue, settings build and Tauri debug build passed. No signed app was replaced. The earlier [visible Chrome measurements](accessibility-plan.md) do not establish a general speedup. A 200–300× improvement remains unverified.
