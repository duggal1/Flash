# Flash speed and accuracy plan

Borrow three ideas from Benson at [9a0fb22](https://github.com/kenveroworks/benson/tree/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis). Keep Flash’s existing streamed command lines. No extra model call to pick tools.

**Planner instruction**

> Emit only necessary computer actions. Skip narration. Verify the result before claiming completion.

## 1. Trim the action list first

[Benson’s OfferedActions](https://github.com/kenveroworks/benson/blob/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis/Brain/OfferedActions.swift) removes disabled operations and their unused fields, then caches the remaining schema. Apply that to the command descriptions in `engine/src/brain.rs`. Keep a stable prefix for each permission and capability set. Update it when those capabilities change. Never select tools by matching words in the request.

Keep primary actions like `open`, `press`, `fill`, `key`, `scroll` and `look` concise. Keep confirmation, password handoff, cancellation and proof rules intact. Leave every available ability reachable, including actions on a window that has yet to open. Preserve spoken start and finish updates separately from the action list.

For “search this page for invoices”, use one `fill` when the search field and submit control are known. Skip separate focus, typing, click and screenshot calls. Measure calls saved. A shorter cached prompt alone may save little.

## 2. Overlap planning with the pause

[Benson drafts during silence](https://github.com/kenveroworks/benson/blob/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis/Audio/WakeAndSTTManager.swift#L3584) and [checks the screen again](https://github.com/kenveroworks/benson/blob/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis/Brain/JarvisOrchestrator.swift#L3816). Flash already warms sessions while listening. First test taking a read-only snapshot during the pause. If more overlap is worthwhile, try one buffered draft after 150 ms of quiet on an idle session. Never speak, act or write memory from a draft.

Only reuse it after final recognition, echo rejection and an exact transcript, window, screen revision and task match. Discard the session on correction, interruption or mismatch. Exclude dictation, confirmations and protected input. A remote draft would send unfinished speech to the planner, so keep it off unless explicitly authorized. With Flash’s 350 ms endpoint, the nominal head start is 200 ms.

## 3. Verify the target, then move on

Combine [PressCheck](https://github.com/kenveroworks/benson/blob/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis/Hands/PressCheck.swift), [SettleDetector](https://github.com/kenveroworks/benson/blob/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis/Hands/SettleDetector.swift) and [ScreenReceipt](https://github.com/kenveroworks/benson/blob/9a0fb229ac033f340ba0c99bd085bf192a0ec423/Sources/Jarvis/Hands/ScreenReceipt.swift) in Flash’s existing `prove` path. Wake on a relevant control change. Preserve brief success or failure messages. Ignore unrelated animation. Retry only when the first press definitely did nothing. When uncertain, reread before acting. Test delayed sends, disappearing banners, moving video and stale controls.

## Decision rule

Compare one change at a time on identical headless tasks. Track median and p95 from speech end to first useful action and verified completion, plus model turns, timeouts, wrong targets, duplicate sends and false successes. Keep a change only if latency improves without lowering verified completion or adding unsafe actions.

## Step 1 results

The local Flash.app build passed signature verification. Terra 6.1 Fast with low reasoning effort is the default and the saved planner on this Mac. Two sessions rehearse concurrently. Flash checks for dead processes every 15 seconds without periodic model requests. The local screen read starts during a pause. Remote drafts remain off.

**Screen comparison improved.** On an Apple M1, the median for 220 shifted rows fell from 233 to 28 microseconds. Unchanged rows fell from 124 to 0.73 microseconds. For 12 shifted rows it was essentially flat at 1.61 versus 1.62 microseconds. This measures only the Rust comparison. Each figure comes from 11 alternating batches of 250 comparisons in release mode.

**Planner speed is unresolved.** Four synthetic launch requests ran three times per version through the real Terra planner, without desktop actions. The baseline already included parallel warmup. Median time to first text was 1.33 s before and 1.54 s after, counting replies only. The baseline returned 12 of 12 with one 29.12 s wait. The final version returned 11 of 12 with one 28.02 s timeout. All returned destinations were correct, including all three requests to open Twitter or whatever. The runs included varying machine load. These samples do not establish an end-to-end speed or accuracy gain.

**Checks.** The portable tests, 56 active native library tests, six focused integrations, nine UI contracts and two Swift checks passed. A separate recorded dictation check recognized seven of eight clips on both the baseline commit and this version. Both heard “Type hello world” as “Taipello World.” The 500-case run and live desktop verification remain outside Step 1.
