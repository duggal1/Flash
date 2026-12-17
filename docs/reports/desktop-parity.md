# Desktop parity and mobile site plan

## Scope and release gates

1. Check the bundle separately from source. Build with the existing SDK, verify the signature and embedded native symbols, retain the previous bundle. Keep headless tests isolated from the running desktop.
2. Protect each task’s result. A frame tick is a reason to read again. Reject unchanged Accessibility readback after a direct press even when a different window is animating. Keep the no-repeat rule and test unchanged, unrelated motion, changed control and five concurrent requests.
3. Reduce avoidable work. Bound repaint waiting from dispatch, let cancellation break waits, and avoid full-size image encoding for exact duplicates. Compare the same scripted workload before and after. Measure local stages separately from model and OS time.
4. Harden continuous observation. Scope changes to the selected display and invalidate stale generations on stream loss or display changes. Keep full images on demand, one local stream, and zero capture when idle. No new cloud service.
5. On the landing page keep the layout fixed while a rounded translucent nav appears on scroll. Cover safe areas, touch targets, contrast, reduced motion, compact portrait and landscape. Exercise WebKit and Chromium.
6. Before claiming parity, test end-to-end speech, intervention, receipt accuracy, games, creative tools, concurrent background work and recovery on a real desktop. Use matched machines, tasks and independent observers for the comparison. The 500-case catalog is a test plan, not a result.

The requested headless run covers scripted desktop behavior, native component tests and packaging. It cannot establish live input permissions, delivery to another account, voice accessibility with a real user, or performance versus Skydive. See [hands-free acceptance](hands-free-parity.md) for the remaining trials.

## What shipped locally on December 17

| Area | Implementation | Boundary |
|---|---|---|
| Voice and planning | Local recognition with early decoding, streamed Claude action lines, Codex fallback in Auto, local spoken replies | Neither raw speech nor live video streams to the planner. Screen text and requested pictures can leave the Mac. |
| Observation | Up to 30 fps at 160 × 100 on one display during active work. Prefer the focused window, then the pointer. Discard images if the expected window changes. Drop the single picture cache on stop or idle. | Change detection can miss small differences. The planner still gets discrete observations. |
| Multitasking | Up to six planner tasks. Five simultaneous AX calls exercised in the scripted host. Revalidated one-use targets. Four navigation keys supported for eligible background windows. | One physical mouse and keyboard. Foreground work can switch windows. Background delivery depends on the app. |
| Action feedback | Repaint deadline starts when the action returns. Unchanged Accessibility content after a planner press stops retries, including when another window moves. Checkbox state appears in readback. | Changes elsewhere in an app can still affect readback. A slow control can also trigger a conservative stop. Outcomes require independent checks. |
| Intervention | Monitored human clicks, scrolling and typing interrupt input loops. New foreground input is blocked for 600 ms. Settings exposes Slow, Normal, Fast and Fastest cursor travel. Normal remains the default. | Fastest uses one quarter of the usual travel time. Model and app latency are separate. Physical takeover needs live testing. |
| Site | Safe area spacing, 44 px minimum navbar targets, rounded glass after 16 px of scroll, reduced motion and solid contrast fallbacks | Emulated WebKit touch tests and Chromium layout checks. Physical iPhone testing remains open. |

## Headless evidence

Medians below come from a single M1 with other work running. The scripted desktop now changes its title on successful presses so an unrelated display tick can be tested independently.

| Workload | Before | After |
|---|---:|---:|
| Scripted button request to finish, 16 ms response fixture, nine samples | 18.763 ms | 18.145 ms |
| Repeated scripted planner request, 21 samples | 0.577 ms | 0.873 ms |
| Synthetic 1280 × 800 frame, nine samples, fresh hash and JPEG versus exact comparison | 9.726 ms | 0.150 ms |

The repeated request was slower in this run. The 16 ms fixture dominates the press measurement. Neither is evidence of a general speedup. The image measurement excludes screen acquisition, settling, OCR and network time. The delayed-result test checks that a 240 ms model tail does not start a second repaint wait.

The local Stop recording passed five times. Early and normal recognition matched each other on all eight short recordings and the reference on only five. The errors were “buy” heard as “by”, “approve” heard as “approved” and “type hello” heard as “taipello”. There is no phrase substitution to hide those misses. See [test commands](../../tests/README.md).

## Next acceptance gates

1. Measure speech accuracy across speakers and noise, including interrupted dictation, stop and review phrases. Keep consequential actions gated. Verify alternative input for setup and recovery after a hard mute.
2. Exercise live window ownership with simultaneous tasks, a display disconnect, secure fields and human interruption during a drag. Require zero cross-window deliveries and no stuck keys.
3. Independently inspect final drafts, calendar entries, exported drawings, playlist contents and game state. Mark individual catalog cases only after the expected outcome and fault variant pass.
4. Compare both products on matched tasks and hardware. Report completion rate, incorrect actions and median and p95 times including failed runs. All 500 Mac outcomes remain unverified in the catalog.
