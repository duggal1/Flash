# Desktop reliability and speed

The five-case request started all five workers. One delivered a refusal marked Done. The others were still active when the process crashed during a background Accessibility read of its own WebKit interface. The later request for progress had started as a separate job.

1. Exclude Flash itself from native Accessibility reads, window targets and app launches. Preserve access to the separate guide. Keep only the listening pill, essential notices, captions and confirmations visible during work.
2. Carry the full original assignment into each child. Keep grouped work on the same desktop sequential unless the planner explicitly needs concurrency. Require a verified result for each assignment and preserve failed work for follow-ups. Preserve the existing safeguards around secrets, spending, deletion and completed side effects.
3. Give the planner live and unfinished work as continuation targets. Route additions to the existing task and preserve progress on recovery. Never replay actions automatically after a crash.
4. Check target identity immediately before acting. Remove redundant waits from verified click sequences. Measure correctly dispatched actions per minute independently of model time and report the scope of the result.
5. Exercise the regression cases headlessly, run the release build and verify the signed app. Do not re-run the person’s calendar, messages, account setup or file moves as tests.

## What changed

Flash excludes its own windows from the work it reads and controls. This closes the path identified in the macOS crash report. A separate guide window can still be targeted. The normal task cards stay hidden. The pill, Stop, confirmations, permission requests and captions remain available.

The planner can keep one checklist for a shared guide. It receives each full instruction and the results recorded so far on every turn. Flash rejects same-turn verification after acting and holds completion while items are pending. The planner judges the evidence. If image permission is off, a checklist first gets a fresh Accessibility read. An explicit second request for pixels still goes through macOS permission handling.

A follow-up carries the new instructions to the running task or restores a recent unfinished list. Up to four non-private lists stay in memory. Explicitly stopping everything clears them. Relaunching does not restore them. An unavailable service, required sign-in, denied permission or repeated lack of progress can still leave work unfinished.

## Headless results

- The scripted planner tried to finish early, then verified five results. A second interrupted list resumed with only the outstanding action. The permission regression exercises both Accessibility-only progress and resumption after a required screen grant.
- In two runs the signed-in Terra planner produced all five items from a synthetic guide in 4.20 and 4.60 seconds cold, then 1.65 and 2.08 seconds warm. It selected the existing live task with the new priority in 0.99 and 1.36 seconds. The additional unfinished-task test selected the saved request in 1.30 seconds and retained the unsent-draft instruction. These timings measure planning only.
- An earlier simulation timed out waiting for image permission after the first press. With the fallback, the same sequence requested an image after the first press, then finished all five controls in 4.46 seconds using text. A second run took 9.32 seconds. Each target received exactly one press in both runs.
- Three 100-click grid runs with a simulated 4 ms button hold went from 1,877, 1,877 and 1,880 clicks per minute to 2,124, 2,110 and 2,118. A repeat on the final code measured 2,108, 2,109 and 2,115. Each run checked the target window, coordinates and order. This measures Rust dispatch and pacing. It excludes the model, real macOS hit testing, the receiving app and paint time.

The original five personal tasks, native end-to-end click speed, live crash reproduction and a side-by-side Skydive trial remain unverified.

## Full Disk Access handoff

A recording on December 28 showed 26.02 seconds from task start to failure. The planner opened Settings, gathered one screen, looked up its own bundle path and tried three different ways to add itself. The permissions tab also omitted Full Disk Access from its summary.

The planner now has two direct actions. `flash disk` opens Full Disk Access and the signed app’s own drag tile. `flash permissions` requests the permissions Flash supports. Both report a required macOS approval immediately and stop any additional commands from that reply. The person controls each grant. The app tests effective access to protected directories without reading any files. Only System Settings can confirm the exact switch. An explicit `--request-permissions` launch opens the setup flow for the local build.

The transcript from the recording produced only `flash disk` with Terra in 5.43 seconds cold and 1.85 seconds warm. The request for every permission produced only `flash permissions` in 1.70 seconds. These are planner times, excluding macOS, speech and user approval. A separate scripted test appended a click, a keypress and a false success report after permission commands. None ran.

## Repeated permission prompts

In the next recording Flash asked for approval seven times in 47 seconds. The planner treated unclear speech in front of System Settings as another request for access. Each handoff was recorded as recent work, then passed into future prompts. The early return also skipped the normal marker that prevents the next utterance being joined to a completed action.

Ordinary launches now check the running app's permissions without triggering the bulk request. Setup is explicit. Voice requests reserve one handoff per scope in the running process, including requests already made in Settings. A bulk request following a disk request skips the duplicate disk pane. Pending handoffs leave no new journal entry. Explicit Settings controls can reopen the guide.

In a simulated Settings window Terra ignored two unclear fragments and an isolated affirmation. An unrelated Calendar request still opened Calendar. A scripted planner issued seven disk requests and two bulk requests. The host received one of each and the bulk request excluded the disk pane. Existing journal entries were left untouched.

The first full engine replay still asked for repetition twice because its second pass pressured the planner to reinterpret background speech. The revised second pass preserves the original decision unless the utterance contains a clear request or correction. In the subsequent text replay on a simulated Mac the warm request reached the handoff in 1.22 seconds. The next three inputs produced no speech or actions. The simulated host opened Calendar once for the final request. Timing excludes microphone, actual Settings and authorization.
