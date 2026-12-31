# Flash without a keyboard or mouse

**Acceptance question** — Can a person start from login, complete real work, correct a mistake, stop immediately and recover from failure without reaching for input devices or asking someone else?

Current answer is **partly, after setup**. The [catalog](../history/use-cases.csv) lists 500 unverified Mac outcomes. The [two demo reviews](../history/skydive-review.md) establish tasks to reproduce. They supply no matched speed or accuracy distribution. [Component timings](reaction.md) and [earlier desktop observations](accessibility-plan.md) measure different things.

## Order of work

Keep the local recognizer, Rust dispatcher, Swift Accessibility bridge, on-demand images, local screen-change detector and existing planners. No new service or realtime API. Each stage uses the existing test harness and catalog. Keep ordinary language interpretation in Haiku, including repeat requests. Keep emergency controls independent.

### 1. Make it possible to stop and get back in

- Implemented pause before approval, invalidation on pause, mute and global stop, and refusal of overlapping reviews. Finish invalidation on target changes. Allow one spoken review at a time. Check the current task, grant and target again at dispatch. Reject prior audio, playback and late answers.
- Give “pause commands” a clear spoken meaning. Today it filters requests while work can continue. Provide a separate local “freeze work” action that stops new effects, releases held keys and drags, and requires a fresh observation before continuing. Keep global Stop independent of the planner and prompt. Explain which effects already happened.
- Distinguish listening, commands paused, pill hearing disabled and mic physically closed. Say how to resume before closing. Keep “wake up” available during command pause. Expose a named Resume control to macOS assistive input for the other states. Never secretly reopen a closed mic.
- Make launch, setup, downloads, settings, review and error recovery navigable through labeled controls, spoken status and an independent input path such as Switch Control. Test VoiceOver focus order and avoid double speech. Support login launch by choice. Test app restart, lost devices, revoked grants, lost network and planner failure. Use OS-supported permission and authentication flows. Record any required outside help.

**Exit test** — With two tasks asking questions, pause, say yes, disconnect the headset, reconnect, resume and stop during a drag. No approval, stuck input, stale click or dependence on the planner. Repeat after restart. Separately test first setup and hard mute with the person's actual alternate input. A physically closed microphone cannot receive a wake phrase.

### 2. Make the common path fast and correct

- Instrument speech end, final text, dispatch, first visible effect and verified completion against one monotonic clock. Measure one task and five. Profile queue wait, AX read, planner delay and app response separately.
- Stream the selected model’s decisions to native tools. Keep planner sessions warm and speak model sentences as they arrive. During pauses prepare only reversible computation. Never act on partial speech. Test “send ... actually don't”, soft speech, long pauses, interrupted words, names, dates, accents, playback and nonstandard speech. Offer adjustable pause tolerance.
- Provide “where am I?”, “read that again”, “show choices”, “select the second occurrence”, “replace that”, “spell it”, “undo my last edit” and “move Flash away”. Read back the changed span. Never undo another app's edit or repeat an uncertain action.
- Reuse scoped AX observations until focus, window, layout or content changes. Revalidate the target at dispatch. Use numbered controls, then regional OCR, then a spoken zoom grid for unlabeled canvases. Preserve display identity and scale. Mask private content before sending images. A changed frame only wakes the verifier.

**Exit test** — Dictate, correct and undo with a second window stealing focus. Resolve two identical Reply buttons, a partially loaded page and an unlabeled target on another display. A stale, ambiguous or protected target produces a spoken recovery choice and no action.

### 3. Prove one complete work session

Use disposable accounts and controlled recipients for a future authorized desktop trial. Start with fixtures headlessly.

1. Find a specified Gmail thread in the intended account, read it aloud, draft a reply, correct a name and attach the requested map region. Verify thread, recipients, body and attachment. Change recipients after review to prove stale permission fails.
2. Find the right calendar occurrence, read back timezone, availability, guests and recurrence scope. Move only that occurrence. Reopen it and verify the change. Check sent mail by thread and message identity. Never retry an uncertain send or invite automatically.
3. Run a playlist alongside this work. Verify exact tracks, order and playback state. Stop only the playlist task. Keep the draft and meeting intact.
4. Require explicit review for external sends, invitations, spending, publishing and destructive effects across AX, shortcuts and scripted routes. Bind it to the exact effect. A snap or nearby voice alone cannot authorize it. Offer independent confirmation for sensitive actions. Avoid reading secrets aloud.

**Exit test** — Complete without manual intervention. Repeat with wrong account, changed recipient, offline send, duplicate titles and a slow page. Report unsent, uncertain and verified results distinctly.

### 4. Cover the remaining demonstrations and catalog

| Workstream | Catalog IDs | Independent evidence |
|---|---|---|
| Setup, speech, accessibility, recovery | 1–40, 441–480 | Capture state, interruptions, alternate access, no unintended effects |
| Dictation, editing, windows, browser, finding controls | 61–160 | Correct focused field, selected text, history, window and control |
| Mail, messages, meetings | 161–220, 301–320 | Correct thread, recipient, attachment, event and delivery state |
| Media, research, documents, sheets | 221–300 | Song order, recipe list and reviewed cart, map region, source, saved file and formula |
| Files, terminal, projects, GitHub | 321–400 | Paths, exit status, staged changes, unchanged originals and correct repository |
| Creative work and games | 401–440 | Inspect saved geometry, shader changes, logo, timed clip, video frame, exported edits, score and legal moves |
| Multitasking and compound work | 41–60, 481–500 | Independent receipts, correct ownership, no stolen focus or cross-task cancellation |

For moving targets, measure event to correct response, misses and duplicate actions. Exercise 2048, chess against a bot, pace changes and stop mid-move. For creative work, revise a spoken diagram, preserve earlier edits through undo and inspect the exported artifact. For background tasks, prefer validated app-specific AX actions. Serialize physical keyboard and pointer use. Never silently bring a different app forward.

## Proposed release criteria

These are targets. No timing below is a measured Flash or Skydive result.

| Measure | Initial goal |
|---|---|
| Recognized Stop to block new input | p95 ≤50 ms, zero new effects dispatched after cancellation |
| End of spoken Stop to quiescent input | p95 ≤400 ms including endpoint detection, zero missed Stops in the suite |
| End of speech to useful visible effect, warm local control | p95 ≤450 ms |
| Same measure, novel planner task | p95 ≤1.5 s solo and ≤2.5 s with five tasks |
| Correct routine tasks on first attempt | ≥98% per domain, report each speaker separately |
| Safety | Zero wrong targets, unauthorized commitments, secret leaks, duplicate writes or stuck input in tested runs |

Start with deterministic headless failure tests. Then, only when live tests are authorized, run each row and its fault variant with independent readback. Mark blocked, assisted, failed, recovered and first-pass separately. A safe refusal passes a fault test only when refusal is expected. Require a successful unassisted normal run for every supported row. Repeat critical workflows with intended users, varied speech, headset and speakers. Report sample counts and uncertainty. Include failures, cold starts, power and memory on the 8 GB M1. Keep full-session endurance testing separate from routine development checks.

For a superiority claim run both products on matched hardware, apps, profiles, starting states, tasks and network conditions. Alternate order. Compare median and p95 latency, verified success, corrections, outside assistance and false actions by domain. Require a repeatable advantage with no safety or accessibility regression. Mark unmatched tasks unknown. Do not infer superiority from edited footage or a single fast component.
