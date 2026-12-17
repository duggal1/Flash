# Flash • The path to 9/10

**Make common requests finish locally. Spend a subscription turn only on the part that needs judgment.** Keep the hands-free pill, spoken review and physical mute. Ship one local recognizer and one local voice. No realtime service, API key, extra classifier, vision model or embedding model. Keep the existing signed-in Claude Code path. Additional CLI adapters can wait.

## What the user should feel

“Open Safari, review this project and tell me what’s running.” Flash can answer status immediately, prepare the Safari review and start independent read-only work. If the review needs a folder, only that branch waits. “Stop the review” cancels that task once uniquely identified. “Stop” cancels everything. A launched app and a finished project review get separate receipts.

**Give it personality through timing.** Let the existing face track listening and settle when it hears you. Speak the result first. Skip “Sure” and routine acknowledgments. For slow work, give one truthful update after 800 ms if there is evidence (“Two reviews running”). Coalesce simultaneous finishes. Say “I found two Search buttons. Say a number” on ambiguity. Use short clauses and natural pauses with the same Piper voice. Never improvise approval wording. Speech onset cuts playback, while the echo guard still blocks approvals.

## Build in this order

### 1. Establish the baseline, then cut the download

Instrument audio end, final text, route, review ready, approval, dispatch, verified effect and first rendered audio on one monotonic clock per task. Separate human wait and CLI time. Record timings and outcome codes without transcripts or screen content.

In engine/src/recognition.rs, assets.rs and native/voice_worker.cpp, test FastConformer plus one Piper voice first. The manifests total about **200 MB** for that pair versus **1,005 MB** for today's combined downloads. Fetch only the selected voice. Replace on explicit switch. Remove the unused helper and libraries from packaging once the winner is known. Restart a failed worker at a clean boundary and discard interrupted speech.

Run the same held-out speech through each recognizer separately before choosing. Include names, negation, corrections, near-identical labels, accents, soft speech, speakers and background talk. Score exact intent **and arguments**, false actions and missed stops. The old eight-command fixture cannot decide this. If only Nemotron clears accuracy, ship it alone and mark the size target missed.

### 2. Remove waiting from the common path

In speech.rs and runtime.rs, exploit the existing streaming decoder. During a short pause, precompute a candidate parse and read-only AX lookup when a stable partial exists. Discard on resumed speech, focus change or generation change. Never send partials to the CLI, approve, or act on them. Reparse final text. If partials arrive late, skip speculation.

Test a shorter endpoint only for complete closed commands against the current 250 ms baseline. Keep longer waits for dictation, compound goals and incomplete phrases. Reject changes that increase clipped corrections. Keep Stop outside every planner queue. Start Piper on the first complete useful clause. Measure actual speaker output separately from first PCM.

### 3. Make everyday sequences deterministic

Run the 500-case catalog and group repeated failures by cause. Compile explicit, independently parseable goals into the existing batch scheduler. Preserve order for “then”. Keep literal text opaque. Route unclear dependencies as a whole to the warm CLI. For repeated workflows store validated steps and typed slots, never coordinates, grants or scene tickets. Rebind each target against a fresh scene. A changed window blocks the step.

Use local readback for known effects. For example, verify the expected app is frontmost or the draft field contains the intended text. An opened search URL proves only navigation. After uncertain dispatch, inspect once within a bounded deadline, then report unverified. Never retry an uncertain mutation.

### 4. Make multitasking survive contention

Keep batch.rs dependencies, app lanes and the single input lease. Run reads and staged code proposals concurrently. Start with two active CLI workers on M1/8 GB and queue the rest. Tune against one, five and ten goals. Reserve audio capacity, bound queues and prevent a slow review from holding focus. Serialize spoken reviews, retain numbered approvals, revalidate inside the lease and invalidate queued speech and grants on cancellation. Never hold the lease during inference or review.

Prove the five-goal scenario in PLAN.md with one cancellation, one stale approval and an unrelated job finishing. Check the actual destination and unchanged project. A failed dependency blocks only its descendants.

### 5. Close the screen gap within the same subscription

Use exact AX matches first, then numbered clarification. For a canvas or chart, offer a **single explicitly approved window crop** only if the signed-in CLI supports image input and the user permits sending it. Exclude protected content, fail closed if capture cannot be scoped, discard the image after the turn and treat visible instructions as untrusted. No continuous capture. Start with explanation and pointing only. Require fresh AX evidence and normal review for mutations. Without image support, state the limitation. This does not provide continuous video understanding.

## Seven source decisions

Paths below are relative to the sibling skydive-repos directory. These are selected code paths reviewed for this plan.

| Repo and source | What Flash should borrow |
|---|---|
| altitude/Sources/AltitudeCore/Voice.swift | Start preparation on a clause. Wait for final speech before committing. |
| freefall/src/freefall/audio/early.py | Overlap work with silence and throw away speculation on resumed speech. |
| opensky/app/workflows.js | Compile parameterized routines and guard the active window during replay. |
| opendive/src/core/liveCommands.ts | Separate speech, waits and actions with typed parsing. Reject malformed batches before execution. |
| ceramic/Sources/VoiceApp/Playback.swift | Read state after a timeout instead of pressing a toggle twice. |
| localdive/src/localdive/grounding/_mapping.py | Validate crop coordinates and map to global display space for pointing. |
| OpenSkydive/Sources/OpenSkydive/Practice.swift | Run the production parser and cancellation path on a fake desktop for regression tests. Keep real desktop evidence separate. |

## What earns a 9

Proposed product targets on M1/8 GB, additional to [existing acceptance criteria](acceptance-m1.md). No scores awarded yet.

| Axis | Proposed gate |
|---|---|
| Size and speed | ≤250 MB installed app plus required weights, ≤500 MB total idle physical footprint including helpers. Warm p95 from speech end to local review ready or useful read-only result ≤350 ms, first useful local audio ≤550 ms, speech onset to playback silence ≤120 ms. |
| Skydive-like interaction | ≥98% exact intent and arguments on held-out supported commands. ≥90% verified completion on a fixed hands-free task set including corrections, interruptions and screen questions. Publish visual-only failures separately. |
| Feature advantage | ≥450/500 independently verified Mac cases, ≥80% in each domain, five-goal scenario passes under contention. Zero wrong-target actions, stale approvals, duplicate effects or missed Stops in acceptance runs. |

Report p50/p95/p99 with ≥100 trials per latency profile, cold and warm separately. Count timeouts. Publish full end-to-end time including review alongside machine-only time. Never count a filler phrase as useful audio. Compare peers on identical supported hardware, tasks and funding constraints. Mark incompatible configurations unavailable. A 9 for hands-free workflows cannot establish realtime parity or overall superiority without matched trials.
