# Review execution plan

Baseline b81be89 · [Product decision](flash-product-plan.md) · [Trial sheet](flash-review-trials.csv) · [Latency plan](review-latency.md)

## Deliverable

A developer chooses a code folder and explicitly enters a review session. Speech and text then go to the selected planner with only the available checks, preview names and review state. No ordinary desktop actions in this mode. Flash runs the chosen checks against isolated local previews, reports observations, saves the evidence on this Mac and can direct a failed check to a waiting session. The person can leave review and use ordinary Flash again.

### Build order

1. Build a reusable local browser worker with a bounded, declarative contract. Pin preview identity, profile, build and fixture before each run. Collect independent observations of downloads, DOM state and readback after reopening. Distinguish unavailable evidence from a disproven expectation.
2. Save minimal evidence and outstanding operations atomically. Preserve independent results when one requirement changes. Invalidate by revision and ignore older replies. Make recovery read-only. Prevent repeated writes and unacknowledged sends.
3. Give review its own short, tool-free planner context. Keep the existing local ear, speech queue, stop button and planner selection. Keep user intent in the planner. Code only validates the protocol and measurements. Never look for phrases in the person's request.
4. Provide a one-use feedback channel bound to an existing session. Preserve unsent findings locally. Never type into the foreground or open another agent. Harden normal Rex targeting separately.
5. Integrate into Settings and the packaged app. Test real local pages, independent fault controls, warm and cold planner runs, cancellation, malformed input, browser loss, privacy and restart. Record failures and denominators.

### Acceptance

Use the twelve trial definitions with five varied seeds each. Keep expected answers in the evaluator. Record model selection, timing and the result of the independent check. A refusal counts as successful only where the trial expects it. Report coverage apart from accuracy. Any false verification, misdirected delivery, duplicate write or crossed cancellation boundary is a release blocker. Require at least 57/60 and 10/12 consistent families before expansion.

The field trial requires willing participants and their own projects. A simulated participant, another copy of our own fixture or a scripted opinion does not meet it. Keep external distribution, account changes and real customer communications outside the automated tests.
