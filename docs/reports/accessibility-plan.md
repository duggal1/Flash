# Visible desktop control

## Scope and evidence

The five reference trees contain 1,423 text files with 449,070 lines, including 141 Markdown files. This is a machine scan of UTF-8 text including tests, fixtures and packaging. Keyword matches establish leads for review. They do not prove equivalent behavior.

| Reference | Relevant behavior | Source reviewed |
|---|---|---|
| Ceramic | Voice choices, focus identity, protected text, recovery, playback and schedules | Guide.md, Accessibility.swift, Focus.swift |
| Freefall | Direct AX, app-directed keys, selection, drag, key releases, inspection and private capture | README.md, AX.swift, Executor.swift |
| OpenSkydive | Exact labels, guidance, validation before acting, voice interruption | docs/GUIDE.md, MacDesktop.swift |
| Opensky | Local browser commands, text tools, numbered controls, pointer drift and workflows | docs/commands.md, app/controls/mac.js |
| Opendive | Named targets, numbering, changed frames and desktop permissions | README.md, docs/linux.md, src/electron/main.ts |

## Order of work

1. Route exact spoken app and web requests locally. Use a normal visible Chrome window. Distinguish a launch, a visible destination, an authentication redirect and a finished task.
2. Match exact labels once per current window. Revalidate identity, bounds and hit target. Reject duplicates and protected controls. Support field focus, menu and radio controls. Keep the mouse for unsupported targets.
3. Keep multi-step requests with the planner. Require correct account, thread, recipient and post-send evidence for Gmail. Check organizer, calendar, attendees, time zone and saved event for scheduling. Never use these examples as instructions to send or invite.
4. Preserve keyboard, hold, drag, scroll, game and stop paths. Test game outcomes only in an isolated visible game. Do not claim a win from key delivery.
5. Measure dispatch, visible window and verified result separately. Use visible, isolated real windows. Report failures and do not infer planner speed from shortcut latency.
6. Track remaining gaps separately, including recorded workflows, pointer tolerance, field readback, visual grounding, protected-region masking and recovery. Keep local speech and the existing planner.

## Implementation and observations

Exact app and site requests bypass the first planner call. A web launch still requires a fresh observation. A browser window without a verified result cannot establish a completed workflow. Flash prefers installed Chrome for web links and falls back to the system browser. Local speech and the existing planner remain in place.

For example, say “open up Gmail”, “open Google Calendar”, “show numbers”, “press number seven”, “click button Reply” or “focus field Subject”. A named control requires a complete scan and a unique full label. Numbered controls cover enabled, labeled fields, tabs, radio buttons, menu items, popup buttons and disclosure triangles where macOS exposes them. Focus is checked after setting it. A dispatched press is reported separately from completion.

### Visible isolated checks before the headless-only request

| Check | Observation |
|---|---|
| Chrome and Gmail, first attempt | Window after 957 ms. Destination unverified. |
| Explicit new-window URL with a separate profile | Window after 2,011 ms. Google sign-in redirect and Gmail title by 2,959 ms. |
| First Gmail AX traversal | 223, 180 and 180 ms. Counts varied from 66 to 73. All three scans incomplete. |
| Calendar with batched AX metadata | Window after 1,258 ms. Service or sign-in title by 3,103 ms. Initially 10 controls. Later 31 controls in three complete reads taking 129, 66 and 62 ms. |

These are native helper observations from unsigned-in profiles. The two pages have different contents and cannot establish a speed ratio. The tests never accessed an inbox, submitted a message or saved an event. A complete traversal can still describe an unfinished page.

### Remaining work

Live account selection, sending, calendar invitations, playlist creation, game outcomes, simultaneous input across real apps, drawing fidelity, stable page readiness, end-to-end voice latency and five-task latency remain unverified. Planner instructions for these workflows do not guarantee correct completion. The five-tree inventory did not establish exhaustive feature parity. See [feature status](features.md) for the remaining scope.
