# Regressions

Things that worked before a change and worked worse after it, and what was done. 2026-12-17.

| Change | What got worse | Evidence | Action |
|---|---|---|---|
| Separate picture painter (same Haiku model, medium effort, painter-only prompt) | Pictures became unrecognisable lumps (dog, cat) instead of simple but readable drawings | Headless renders of the same requests before and after | **Removed.** Pictures use the normal session again |
| Holding the mouse and keyboard for a task's whole reply | A task whose model kept writing blocked every other task, which deadlocked when another task needed to steer it | Agent test hung at the steering step | **Fixed:** the hands are held for one step or one look only |
| Global "windows moved" counter | Every task's clicks were refused whenever any window moved, so the playlist task gave up | Live run: "The other windows keep moving, so I can't click reliably" | **Fixed:** only tasks whose own window moved re-read |
| Unbounded speech queue | The old preview test expected under one second of queued audio | `linked.rs` preview test failed | **Test updated** to check that stop silences everything at once |
| Done needs a fresh look after actions | Simple app-opening requests now cost one more model reply (about 1 s) before the card says Done. The action itself is not slower | Agent test and live runs | **Kept on purpose.** Learned habits still finish instantly |
| Only money and erasing ask | Send, post, sign-in and terminal commands now run without asking. That is intended, but it is less safe | `caution.rs` tests | **Kept on purpose**, at the owner's request |

## Follow-up checks

- The 180 ms repaint wait now runs before acquiring the input lock. A failed window restore stops the step.
- The integration fixture previously accepted Done after an unavailable app or forbidden command. Both now require an error if the next reply claims completion without further action.
- A stale press must produce no mouse fallback and no dependent typing. A guide-mode test sends a prohibited click and verifies explanation only.
- Removing repeated screen text broke the planner context check. Full text is retained. Identical picture suppression stays within a single task and session.
- The onboarding test skipped the new permissions step. It now exercises that step and opens the history view.
- The original test limits planner session starts to eight in the original workload. A five-way burst increased demand. The reuse check remains on the original workload and a separate barrier requires five overlapping calls. One initial test timed out without a confirmed cause. Subsequent repeated runs passed.
- A loaded run delivered all 327,840 speech samples but paused 541 ms after “On it.” Reusing the matching cached acknowledgement exposed a separate 7 ms gap inside the following sentence. Each synthesized phrase now buffers its own first 6,000 samples or its whole length if shorter. Three repeat runs delivered all samples, no mid-sentence gaps and 385, 86 and 4 ms pauses between sentences. The original 500 ms and stop thresholds remain unchanged. One helper logged a broken pipe after the test passed during teardown.

## Chrome and settings follow-up

- The committed settings redesign added a native popover while the old test prohibited every window effect. The test now checks the exact effect on the one hidden settings window and retains the ban on native blur in the pill. Node passed 9 of 9.
- The first isolated open returned a window without a verified page. The new-instance path now supplies the URL as a Chrome argument. A subsequent isolated check observed a Google sign-in redirect.
- A short scan could miss duplicate names. Exact commands now reject incomplete scans. Field values stay separate from the label used for matching. The new checks cover duplicates, partial names and field selection.
