# Features: what Flash has, and what is still missing

Status as of 2026-12-17. "Has" means it is in the code. "Verified" means it was seen working on this Mac (M1, 8 GB, macOS 27.2). Everything else is unverified.

## Has

| Area | Feature | Status |
|---|---|---|
| Voice | Nemotron 3.5 ASR Streaming 0.6B is the sole recognizer. Microphone and captions share one worker. | Headless recordings, isolation, reset and recovery tested |
| Voice | Model-generated sentences, Phonon voices Zoey and Harper, reply speed setting | Verified (no gaps inside sentences in 10 loaded runs) |
| Voice | Stop, hush, mute, pause, dictation handled locally, never by the model | Verified in tests |
| Brain | Claude Code Haiku 5.5, warm session pool, explicit Codex selection | Verified |
| Brain | Repeated requests use current context and a new planner decision | Verified with scripted planner |
| Multitask | Up to 6 requests at once, each with its own session and window, sharing one mouse and keyboard | Verified on the real desktop (5 at once) |
| Multitask | One sentence with several requests is split into parallel tasks; `steer N`, `stop N` | Verified (3-way split in 1.2 s) |
| Multitask | Task windows laid out side by side in a grid; browser pages get their own window beside other tasks | Verified (2×2 grid) |
| Seeing | Screen as text from the accessibility tree (about 30–80 ms), pictures only when asked or every 5th step | Verified |
| Seeing | Chrome and Electron trees switched on automatically | Verified |
| Acting | Clicks, double, right, drag, draw with the mouse, smooth scroll, real-keycode typing, key combos, media keys, hold | Verified for click, scroll, type and key |
| Acting | Open apps, links and System Settings panes; quit; move and resize windows; dark or light mode | Verified for open |
| Acting | Shell commands; AppleScript for any app; screenshots and screen recordings to a file | Verified (screenshot, 20 s recording) |
| Safety | Only spending money or erasing for good asks first; deleting shell commands ask; passwords handed to the person | Verified in tests |
| Finishing | A task ends only after its effect is seen; "I couldn't" replies are sent back up to 3 times | Verified in tests and live |
| Drawing | Hand-drawn overlay: box, circle, arrow, text, pen, fill, blob, ball, brush, spray, glow, paper, see-through colours, 50 colour names | Verified headlessly; diagrams verified live |
| Cursor | Flash's own animated cursor flies to every click and scroll, shows for typing, keys and opening, stays while any task works | Built; the staying part is not yet verified live |
| Reminders | `later` at a time or every so often, survives restarts | Verified in tests |
| Code | 1 to 8 read-only coding agents that stage patch proposals | Verified earlier |
| Voice | Pill face pauses hearing at once and resumes at once, the microphone stays open | Built and unit-tested; not yet tried by hand |
| Voice | The Mac's own sound is heard separately; words a video just said are never a request | Matching rule unit-tested; live YouTube test not done |
| Voice | Live captions and transcripts of what the Mac plays (`captions`, `hear`) | Built; not tested live |
| Memory | Facts about the person (`remember`, `forget`), name from the Mac account | Verified with the real planner, headless |
| Memory | Journal of every request and its result, shown to every new request | Verified with the real planner, headless |
| Memory | Search all memory and history (`recall`) | Unit-tested |
| Personal | Personality presets and the person's own instructions in Settings | Built; settings verified headless |
| Personal | Calendar, reminders and contacts readable through AppleScript | Rules only; not tested |
| Agents | Report on Claude Code and Codex sessions; write their next prompt | Transcript reading unit-tested; live prompt writing not tested |
| Setup | "Allow all": every macOS permission in one go | Built; prompts not tried by hand |
| Look | Seven colour themes in a dropdown | Verified headless (pink, jade, ember) |
| Drawing | Diagrams straight on the live screen; whiteboard only when asked; rounded, bright boxes | Verified live once (Netflix diagram over the Mars window) |
| Replies | 5 to 8 words on average, never more than 20 | Verified on 5 headless requests (6 to 17 words) |

## Implementation status after headless testing

Numbers below refer to the current local-first plan. The previous optional cloud voice item is outside this plan.

| Item | Implemented scope | Remaining evidence or work |
|---|---|---|
| 1–2 | One-use AXPress for exact, unique visible targets. Concurrent engine calls bypass the physical mouse. Page Up, Page Down, Home and End can target an inactive process with one matching window. | Test real apps, inactive windows and input interference. Other keys use the foreground path. |
| 3 | “Show numbers”, “hide numbers”, “press 7” and “press number 7”. Badges expire after 25 seconds. | Limited to enabled, labeled buttons, links, menu buttons and checkboxes. Test live placement and recognition. |
| 4 | Apple Vision reads a requested or periodic picture when the AX list is empty. | Measure OCR accuracy and latency on real windows. |
| 5 | Open | No local pointing model. |
| 6 | Reuse the last identical image encoding locally. Skip consecutive identical pictures within a Claude session. | Text still repeats. AX repaint waits use the remaining portion of 180 ms from action dispatch. |
| 7–8 | Open | Early local recognition stays private until the endpoint. No speculative partial speech execution or general pixel proof. |
| 9 | Prefer the focused window’s display, then the pointer. Discard a requested picture if the known window changes. | Verify display changes, scaling and task isolation with physical displays. |
| 10 | Open | No integrated region capture controls. |
| 11–12 | Added theme, personality and listen-on-launch commands. External key presses, mouse clicks and scrolling interrupt input and block new foreground actions for 600 ms. Settings offers four cursor speeds. | Custom instructions and some setup controls still need the window. Mid-action typing needs testing. |
| 13 | Omit detected secure AX fields and withhold a picture if one was detected. | No app exclusion list or complete screen redaction. Do not rely on it for secrets. |
| 14–15 | Open | Model picker, login service, activation handoff and update channel. |
| 16 | Settings → Memory → History shows new timestamped journal entries from the last day. | Old journal lines lack reliable dates. This is a journal view, not a complete event log. |
| 17 | “Guide me …” allows explanations, pointing and looking only. | Tested with a scripted planner. Live pointing remains unverified. |

## Original priorities

Everything here works with the existing stack: local speech, local voice, Claude Code or Codex, macOS frameworks. Nothing needs a realtime cloud service or an API key.

1. **Click by element, not by pixel.** Press buttons through Accessibility (AXPress) when the target is a known element. Fall back to the mouse only when there is no element. This is faster and immune to windows moving. Re-check the element just before acting, and refuse if something else now covers it.
2. **Act in the background.** For apps that accept it, send keys and AX presses to a task's window without bringing it to the front. Several tasks could then act at the same moment, not in turn.
3. **Numbered marks on screen.** Badges on every clickable thing, so the person can say "press 7" and see what Flash sees.
4. **Text recognition on pictures.** Local OCR when the accessibility tree is empty (games, canvases, remote desktops). The model gets labels with places instead of only a picture.
5. **A small local pointing model** for "click the red button" when there is no text at all.
6. **Changed-only screens.** Send nothing when the screen did not change, and wait for the screen to settle by comparing small thumbnails, not by fixed sleeps.
7. **Start thinking at the pause.** Begin the model call when speech pauses, before the end-of-speech timer runs out, and throw the call away if they keep talking.
8. **Proof of done by pixels.** A step counts only if the screen changed where it acted.
9. **Second display support** (work and draw on the display under the pointer).
10. **Copy a region to the clipboard** and **record a region** as user features.
11. **Settings by voice for everything** in Flash's own window (currently only voice, speed, replies, sensitivity, microphone, pause and dictation).
12. **Typing pauses Flash** like moving the mouse does, with a short grace period for its own tagged events.
13. **Privacy mode:** mask password fields in pictures before they leave the Mac; per-app lists of apps it never looks at.
14. **Model picker for speech** (sizes by RAM) and on-demand downloads with progress.
15. **Launch at login, single-instance hand-off, update channel.**
16. **Session history** of the last 24 hours in settings.
17. **A guide mode** that only points and explains, never acts.

## Latest accessibility changes

See the [current build checks and limitations](desktop-parity.md).

The [control and browser report](accessibility-plan.md) supersedes the earlier badge role list. Exact named button and field commands reject ambiguous matches. Spoken badge numbers from one to ninety-nine and positive digits are accepted. The selected control still has to exist in the current overlay. Common web destinations open through the desktop browser. No realtime API was added.


## Local response optimizations

[Headless measurements and limits](reaction.md) supersede the fixed 180 ms wait and speech timing notes above. Planner-driven actions can wake on a local screen change. Short clean requests can decode during the endpoint pause. Scroll, launches, named buttons and badges now require a planner decision. The app still uses the installed speech models, Claude Code and Codex.
