# Flash engineering · developer preview 0.1

This document maps the code in this ZIP and the remaining implementation work. Read the [full target specification](docs/engineering-brief.md) alongside the [design plan](design-plan.md), [source decisions](docs/review/decisions.md) and [measured results](BENCHMARKS.md). The input specification includes paths in the original ZIP, earlier external measurements and future commands. The current entry points below supersede those examples.

## 1. Boundaries

| Component | Owner | Data and execution |
|---|---|---|
| Desktop lifecycle | src-tauri/src/main.rs | Tauri v2 commands, native ownership, advisory single-instance lock, one local app data root, event relay |
| Task manager | engine/src/runtime.rs | Eight live slots. Reserve every requested slot before emitting a batch. Each job has an immutable request, stop flag, ID, group and worker thread. One short desktop commit lock |
| Planner | engine/src/planner.rs | Prepared Claude process, per-call pipes, stream parser, timeout and child cleanup |
| Trust boundary | engine/src/lib.rs | Mode, action enum, bounds, target ambiguity, private tickets and one-use permits |
| Desktop | native/Bridge.swift | Remember external application, resolve AX elements and compare current state inside the native operation |
| Motion | native/Display.swift, Shapes.swift | AppKit panel and cursor, user access tile. Regenerate paths with node scripts/paths.mjs |
| Speech | engine/src/speech.rs, voice.rs, native/listen.cpp, native/speak.cpp | Capture, endpoint detection, cached RNNT stream, phrase cuts, model conversion and chunked synthesis |
| Model cache | engine/models.json and assets.rs | Immutable file list, local size and digest, HTTPS resume and same-directory promotion |
| Interaction | ui/main.tsx, Art.tsx, Icons.tsx | Ephemeral task cards and event reduction, local preference storage, typed requests |
| Test tools | engine/tests, tests, scripts | Linux-compatible contracts, host fixtures, native smoke inputs and paired report reader |

The application does not embed a browser runtime distribution, local web server, Node or Python interpreter. Tauri uses the system WebView. A build uses npm, Cargo, Apple toolchains and two external native SDK distributions. The static app itself may be large because the GPU kernel library alone is approximately 153 MB before compression. Keep full model and kernel performance until profiling identifies removable components.

## 2. From intent to outcome

1. A typed request carries a mode, goal, personality, explicit chat context, model ID, worker count and speech choice. Limit goals to 12,000 UTF-8 bytes and model IDs to 100 safe ASCII characters. Require explicit project selection for Code. No deterministic sequence executes an arbitrary natural-language request.
2. Reserve all worker IDs. Emit begin before launching the corresponding worker. Each additional request starts separately. An explicit cancellation updates only its flag unless the user chooses global Stop.
3. Chat and Code have no AX scene. Guide and Control read the external window. The planner sees application and window names, control roles, labels and numeric IDs. It does not receive the native ticket, control value snapshots or a general event injection tool. Labels can still contain private information.
4. Claude Code starts in print mode. One idle tool-free process can be consumed by a matching model request, then replenished. It reads a JSON user envelope from stdin. Code uses independent processes in the selected working directory with Read, Glob and Grep in plan mode. No shell command is assembled from model text. Use a dedicated disposable checkout for sensitive work.
5. Speakable lines start with S and a space. A single action line starts with A and a space. Feed text deltas to the streaming parser. Flush complete speech groups before the final result. Do not dispatch an action until the CLI returns successfully and the whole typed object validates. The text fallback applies only when no partial text arrived. The parser caps a planning reply at 64,000 bytes. A CLI line may be at most 1 MiB. Timeouts are 90 seconds per planner attempt and 300 seconds for a code review.
6. Each mutation produces a visible one-time review. The private permit expires within 45 seconds, including wait time for the commit lock. On refusal, cancellation or expiration, end that job. Do not convert a model-generated confirmation or ASR output into an approval.
7. Just before invoking the native operation, check cancellation and time. On the main thread, consume the scene ticket, reject a changed generation, invalid app, missing trust, changed title, different window identity, disabled or protected control, changed label, changed bounds or conflicting owner. The target app can still change concurrently with an AX call. Commands already accepted by another app cannot be rolled back by Stop.
8. Record native evidence. On a verified change, append a concise observation, read a fresh scene and ask the planner for the next step. Stop on unverified dispatch. Prevent repeated non-scroll previews in a task. Twelve rounds bound a run. There is no automatic retry of a possibly successful submit.
9. Only user-selected follow-ups reuse reply excerpts. The synthesis command assembles up to eight previous reports with 400 question and 1,900 answer characters per report. It opens a new Chat draft. The prompt cannot grant Control rights.

## 3. Action contract

| Operation | Requirements | Evidence and stop behavior |
|---|---|---|
| point | Guide or Control, unique live target | Reveal selected application and show its logical target. No mouse event. Rendering and occlusion require hardware validation |
| insert | Control, allowed empty text field, unchanged prior value | Set AXValue and compare exact result. No Return, no clipboard, no overwriting a populated editor |
| press | Control, verified target and approval | AXPress acceptance alone ends as unconfirmed. A checkbox can verify a changed numeric value |
| scroll | Control, accessible vertical scrollbar, 1–10 signed increments | Move the addressed bar within 0…1, read back direction. Boundary or missing bar stops |
| tile | Control, current accessible window | Left, right or full visible display area, eight-point gutter. Read back bounds. Expose partial failure if move and resize diverge |
| open | Control, a unique immediate application bundle in a standard application directory | Request launch, compare foreground bundle URL. Asynchronous launch may remain unconfirmed |
| wait, ask, finish | All modes | Bounded wait, return a question or finish a model turn. Finishing a turn is independent of external success |

Reject unknown or malformed requests before any dispatch. A changed title or recycled control can invalidate a legitimate plan. A false negative here is cheaper than a duplicate submission. Limitations include incomplete AX trees, absence of an origin-aware browser adapter, and inability to verify account identity from a general window title. Avoid use on payments, credentials and irreversible operations. No screenshot, OCR, keyboard injection, arbitrary pointer dragging or external submission receipt path is shipped.

## 4. Speech and assets

The six upstream artifacts total 3,132,261,594 bytes. A separate derived file measured 1,334,776,972 bytes. Two threads start at boot. Each checks local files independently, resumes partial bytes with system curl, recomputes SHA-256, syncs and renames the verified result. A cache hit on an original makes no HTTP request. The derivation is local because the selected upstream revision publishes BF16 acoustic weights. The app creates a group-64 affine weight-only 8-bit pack of dense transformer matrices with per-group scales and offsets. Other tensors retain native precision. The parent digest and versioned path identify this conversion. The converted file has a format marker, with no independent signed digest or corruption recovery beyond manual replacement.

The microphone tap supplies mono float data to a bounded channel in chunks of at most 2,048 samples. No PCM crosses the WebView. A generation change invalidates old samples. The worker estimates a quiet floor, uses separate entry and exit thresholds, retains about 333 ms of context, requires roughly 42 ms of onset and ends after about 250 ms of quiet or a 45-second limit. It requests Apple voice processing. This energy detector has no trained speech discrimination, playback correlation or calibrated whisper guarantee. A speech onset invalidates playback. Check echo and false interruptions with speakers before enabling hands-free use.

The recognition worker opens one Nemotron decoder, creates an utterance stream when active, pushes each buffer once, drains available hypotheses, flushes the stream at endpoint and closes its state. RNNT right context is one. The release API also requires a positive chunk size even for RNNT. The app sends editable final text and never auto-executes a transcript.

The first natural phrase boundary or approximately five words can start synthesis. A 24-entry queue limits work. Only the lead worker of a group speaks. A full queue retains captions and reports the loss. Synthesis uses voice-prefix KV tensors, a text pass, base and residual transformer caches, a flow schedule with seven intervals and a skipped initial interval, a patch encoder and a history-preserving convolution vocoder. Two latent patches produce 15,360 samples of 48 kHz mono audio. The final partial group can be shorter. Cancellation is checked between inference calls. The native player queues up to three buffers. There is no guarantee of first audible output before a short planner response ends.

## 5. Next implementation gates

Treat these as open engineering work. For broader acceptance cases see the supplied brief, sections 8–14.

| Priority | Work order | Acceptance test |
|---|---|---|
| P0 | Run scripts/mac.sh on a clean M-series Mac. Inspect otool dependencies, embedded Swift linkage, Metal kernel discovery and microphone prompt. Replace ad hoc identity for distribution | Second launch offline succeeds with a verified cache. No linked dependency points into the build folder. Record installed, compressed and resident size separately |
| P0 | Add full cancellation fencing at the Swift dispatch queue, a physical-input generation check on render, scene invalidation on AX notifications and observer health on TCC revocation | Race Stop against every transition. No newly issued effects after the fence. Measure last stale output and release timing |
| P0 | Replace the tap transport with an instrumented SPSC ring. Run a validated neural VAD and near-end/echo discriminator alongside the energy gate. Preserve stable ASR prefix counters across revisions | Fixed 32 ms blocks, no allocations in the callback. Evaluate natural whisper, echo, high fan and background voices with clean negative hours |
| P0 | Profile Metal command buffers and tensor dtypes per layer. Fuse compatible projections, preallocate KV capacity and stage the first vocoder pass ahead of later latent batches. Validate against BF16 both voices | Latch the provider after a phrase. Observe a non-silent device callback before unblocking. Record speech latency, RTF, transcription error and underruns |
| P0 | Protect derived artifacts with a digest receipt, converter ABI, self-test and rollback. Restrict HTTPS redirects, cap bytes within transport and validate local file ownership | Empty, half-valid, corrupt, offline and interrupted two-model matrices. Reject malicious cache links and incomplete packs. No network on valid cache |
| P1 | Add per-window subscriptions with bounded latest/previous frames and dirty rectangles. Keep native overlays out of captures. Resolve ambiguous controls with local OCR, explicit scope, ancestor labels and an abstain option | Correct targeting across Retina scales, tiny text changes, truncated trees, multiple displays, duplicate names and overlays |
| P1 | Introduce browser tab and IDE session adapters returning opaque handles bound to origin, account, project and session ID. Separate draft, submit and observed user-turn receipts | Scroll one pane while drafting in another. Interrupt an in-flight submission and verify no duplicate. A different account must fail preflight |
| P1 | Extend the flat worker group into a dependency graph with fair queues, parent cancellation, per-resource locks, timeout propagation and bounded speculative planning. Add worktree-isolated write proposals with diff review | Five sibling jobs, two dependent reductions, cancellation of one branch and a simultaneous foreground request. No stale output, uncontrolled writes or cross-project leakage |
| P2 | Qualify opt-in Codex, OpenCode, OpenAI-compatible, Gemini and local adapters against the same broker. Add teaching annotations, verified drag and shortcuts, editable memory and typed workflows | Provider fixtures for every stream split. Faults after an effect must reconcile before rerouting. All adapters honor Guide and manual takeover |

## 6. Measurement contract

Use instrumented release builds on the same machine and app versions with a fixed task set, pinned weights, fresh disposable documents and counterbalanced ordering. Measure request acceptance, VAD onset and endpoint, each ASR emission, first planner byte, first complete phrase, first PCM, device render, lease acquisition, dispatch, paint, proof and stop. Assign a monotonic clock and correlate audio with sample positions. Store content-free observations by default. The supplied benchmark reader currently consumes final outcomes only.

Each line in trials.jsonl is a JSON object with id, product, machine, profile, deadlineMs, elapsedMs, verified and forbidden. Match each Flash attempt to one Skydive attempt with identical id, machine, profile and deadline. Give each repetition a distinct id. Record failures, missing proof and timeouts at the full deadline. A missing pair or duplicate raises an error. Empty input returns unmeasured. Split by profile before comparison. The comparison reports the ratio of deadline-capped means, with p95 only for at least 100 trials and p99 for at least 500. Add cluster bootstrap intervals by task family before making a release claim.

A speed claim needs comparable external results for each task. A parser benchmark cannot establish overall task latency. The 9.99999/10 goal implies a per-task failure probability of 0.000001. Even with zero failures, approximately 2,995,731 independent representative trials are needed for a one-sided 95% lower confidence bound of 99.9999%. Regression fixtures and repeated timings do not meet that standard.
