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

No regression is known in voice, recognition, habits, reminders or coding agents. All engine, agent, Node and UI tests pass.
