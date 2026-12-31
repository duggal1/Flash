# Flash · Show me what still breaks

Product proposal · 27 December 2026 · [Market research and sources](flash-market-research.md) · [12 proposed trials](flash-review-trials.csv)

**Start with Mac developers who use coding agents and still have to test every change themselves.** Let them describe what a customer should be able to do, keep working, and come back to an answer they can act on. Build the experience around the moment someone says **“Show me what still breaks.”**

Keep the general Mac assistant and its hands-free mission. Focus the next release on one job where getting the answer wrong is costly, the outcome is measurable and the same person comes back tomorrow. This is a proposed priority, not a change to the [product contract](../plan.md) or a claim of superiority.

## The experience to earn

A developer has two local previews and three changes under review. The build checks are green. While working in another window, they say the following.

> “Check the invoice export across pages, make sure weekly emails stay off after signing back in, and see if the draft survives reopening. Don't send anything.”

Flash briefly says what it will check. It uses disposable test accounts and separate browser sessions. The developer continues typing. They interrupt.

> “Actually, keep product alerts on. And only tell me what failed.”

The old settings result arrives late. Flash discards it for the revised question. An incoming call interrupts the review. When the developer returns, they hear this.

> “The export lost one of three invoices. Turning off weekly emails also turned off product alerts.”

> “Show me the missing one. Give that finding to the export agent. Leave settings alone.”

Flash shows the missing row beside the downloaded data. It delivers one finding to the bound session if it can establish the destination, otherwise it keeps a local draft. It never submits the customer's draft. A candidate fix appears.

> “Same check again, with two invoices that have identical names.”

Flash tests the previous example and the new one against the updated build, comparing IDs. It can now say **“Both export checks passed on this build. Settings still fails.”** The draft result is available on demand. There is no claim about deployment or the rest of the product.

The repeat use is the important part. The next morning, “Run yesterday's checks on this build” reuses the examples, expected behavior and exclusions. It resolves today's targets afresh. The person never has to reconstruct the session, retell the bug or memorize a command vocabulary.

## Why start here?

[OpenAI already supports coordinating several agents by voice](https://help.openai.com/en/articles/20001274-chatgpt-voice). [Heard](https://heardlabs.ai/docs/faq) speaks updates. [Momentic](https://momentic.ai/docs/pr-testing/results) checks behavior and reports evidence. [Well Tested](https://welltested.io/voice-to-test) accepts spoken test goals. Each component has competition. The bet is that **keeping the right evidence, correction and destination together across interruptions** saves enough work to replace a person's current routine. That has to be measured.

| Candidate first job | Reason to pursue | Reason to wait |
|---|---|---|
| Check agent-built features | Repeated per change. Strong independent checks. Fits existing sessions, terminal integration and browser fixtures. | Setup and trust are real risks. Start with one known preview and a seeded account. |
| Review customer correspondence | Frequent, familiar and present in the catalog. | Account identity, privacy and delivery mistakes matter. Existing mail tools already draft well. Start later with local drafts. |
| Review files and documents hands-free | Strong fit for people limiting keyboard use. File identity, missing pages and duplicates have clear checks. | Broader format and accessibility testing. Best alternate pilot if developer demand is weak. |
| General desktop speed and demo parity | Benefits existing users. Keep improving measured bottlenecks. | OpenAI controls a streaming inference pipeline that Flash does not. Winning a click race provides little evidence about a week of use. |

The first customer is an individual shipping a web app on Apple Silicon, with an existing preview, safe test data and recurring manual checks. Include people who depend on speech. Start with a single agent if that is how they work. Exclude production credentials and arbitrary private deployments from the first trial. Keep the pilot usable without changing terminals, installing a new IDE or buying another model subscription.

## What the code and measurements support

This review uses the working tree based on `d281ad8`, including local changes. The browser campaign was still accumulating results. The following is a snapshot, using the first-attempt columns in [the CSV](voice-benchmark.csv) and its [method notes](voice-benchmark.md).

| Evidence | Consequence |
|---|---|
| 349/500 simulated desktop passes. 78 of 151 failures were timeouts, 48 reported inability and 25 missed an expected action or phrase. | Separate service, transport, planning, execution and scoring failures before changing models. |
| 51 of those 78 timeouts have a first-token sample. Median first text was 1.20 s, p90 12.31 s across 473 samples. Cases 491–500 all timed out in a row. | A faster first token alone cannot explain the whole tail. Randomize case order and interleave a known-good task. Check service state before attributing the cluster to task difficulty. |
| 8/20 multitasking, 7/20 compound sessions, 5/20 Claude Code projects. | The last number is especially misleading. [The simulator](../../tests/cases/run.sh) disables Rex and sets a test home. [Project review](../../engine/src/brain.rs) explicitly refuses that environment. No inference about live project success follows. |
| Browser snapshot through case 637 recorded 103 passes in 137 subchecks. The [runner](../../tests/horizon/run.py) exercises part of a request on a local site. | Keep browser and desktop denominators separate. Neither proves a voice conversation or independent verification of a real app. |
| All 500 [original cases](../history/use-cases.csv) and 200 [longer cases](../history/use-cases-long-horizon.csv) are marked Unverified on Mac. The report records 12/16 exact clean streaming transcriptions on repeated samples. | Prove a narrow set with actual speakers. A typed-input win cannot support a hands-free claim. |

### What to keep and where it can fail

1. **Hearing and corrections.** [Hearing](../../engine/src/hearing.rs) supports short continuations and taking back unacted speech. [Runtime](../../engine/src/runtime.rs) silences answers on interruption while work can continue. Outside dictation, spoken stop goes through the planner. Measure speech silence, cancellation and the last dispatched effect separately. Keep the physical stop path independent. No word matching for intent.
2. **Targets.** [Rex discovery and dispatch](../../engine/src/panes.rs) can fall back to the first session, resolve a pane number from a fresh list, clear the input and submit. A changed terminal tail can generate `Proof::Sure`. A spinner, echo or rearrangement is a credible failure mode, not a reproduced incident. [Native presses](../../native/Press.swift) offer a stronger precedent with one-use identity checks. Apply that discipline to sessions.
3. **Completion.** [The engine](../../engine/src/agent.rs) and [screen proofs](../../engine/src/plan.rs) already handle many stale actions, repeated sends and visible changes. [Transcripts](../../engine/src/sessions.rs) provide context. [Proposals](../../engine/src/proposals.rs) stage files. None of those alone establishes that a particular build satisfies a customer's request. In the background code path the last worker can even announce completion after a worker error.
4. **Continuity.** [Memory](../../engine/src/memory.rs) keeps facts and a journal. [Diagnostics](../../src-tauri/src/diagnostics.rs) can count interrupted jobs after a restart. Neither is a durable record of which individual outcomes were checked on which revision. Keep diagnostics content-free.
5. **Privacy.** [Screen observation](../../native/ScreenChanges.swift) and [planner context](../../engine/src/agent.rs) can include other visible work. [Shell execution](../../engine/src/shell.rs) runs with the user's privileges. [Full tracing](../../engine/src/trace.rs) can contain sensitive content. A hidden window or separate checkout alone cannot isolate a test. Keep the review path separate from unrestricted desktop commands.

## Build the smallest useful version

**First two days.** Build one local export fixture with a good version, a green but broken version and a version that returns no file. Seed three selected invoices on two pages, two with the same name. Start from the [hidden browser harness](../../tests/web/host.mjs), with a separate, read-only grader outside the planner. Let the existing planner describe the check using structured fields. Independently parse the file and compare the selected IDs, including duplicates. Change the build while a result is pending. An older pass must never clear a newer failure. Do this before any new dashboard, agent integration or model work.

Use the following example to test how precise the output can be. These are invented fixture values.

| Sample | Selected IDs | Download | What Flash can say |
|---|---|---|---|
| Build A | 17, 42, 55 | 17, 17, 55 | “Invoice 42 is missing. Invoice 17 appears twice.” |
| Build B | 17, 42, 55 | 55, 17, 42 | “All three selected invoices exported once.” |
| Build C | 17, 42, 55 | No file observed | “I couldn't check the export. No file arrived.” |

The project's check reads the selection before exporting and reads the file afterward. A separate evaluator knows the seeded IDs and records which file came from which build. Keep the answer key out of the model context. A product that simply trusts the page's own count will fail the first sample.

**The first useful release ends with an accurate spoken verdict and inspectable evidence.** A user may submit a finding to a coding agent later. Automated edits, merges, publishing, agent spawning and an all-purpose test generation product are outside this pilot.

### Engineering sequence

| Proposed interval | Deliverable | Exit condition |
|---|---|---|
| Days 1–3 | Run the export exercise. Observe five people checking their most recent agent change using their normal tools. Measure active time, repeated explanations, actual tasks and manual interventions. | At least three can show a check repeated on three different changes in the past week. Otherwise investigate the document pilot before building integrations. |
| Week 1 | Bind one test preview to an immutable build and a disposable account. Produce a result for each requested behavior. Keep the source of the expected answer separate from the app. | R01–R03 pass with altered IDs and row orders. Missing downloads yield unknown. No app change required for the user beyond supplying an identifiable preview and test data. Count unsupported previews. |
| Week 2 | Add the settings and draft checks, interruption handling and a local record of unfinished work. Use the existing pill and voice output. | R05–R11 pass, including delayed evidence and restart. The user can hear open issues and return to one by ordinary speech. |
| Week 3 | Add read-only session association, then one explicit feedback path for a supported session. Keep the finding locally if identity cannot be proven. | R04 and R12 pass in a fake transport, then with a disposable real session. No generic typing fallback, writes to other sessions or implicit external posts. |
| Week 4 | Repeat on two independent volunteer projects with existing previews and one previously unseen flow per project. Run the comparison below. | Publish measured coverage and failures. Advance only if repeat usage and attention saved justify setup. Expand the schedule if isolation or real-user access is missing. |

These intervals are estimates. A local fixture proves the method. Real projects test whether setup is practical.

### How the implementation should work

- **The planner owns meaning.** Extend [planner capabilities](../../engine/src/brain.rs) and [command parsing](../../engine/src/script.rs) with a narrow check request. A user describes a goal and constraints naturally. The planner binds them to available checks and states its interpretation briefly. Code validates typed identities, evidence and permissions. No phrase tables, extra intent model, new cloud voice service or mandatory approval routine. Keep Terra Fast/low and selectable Haiku.
- **Give each result an address.** Store a local review ID, requirement ID and version, project and worktree identity, exact build or content fingerprint, fixture version, test profile, session/turn if known, observation time and evidence reference. A branch name, a port or a screen position can change. A dirty tree needs a content identity beyond HEAD. If binding fails, report what could not be checked.
- **Separate delivery from success.** Track dispatched, acknowledged and interrupted separately from verified, failed, unknown and superseded. Only a matching current observation can verify a claim. A missing download or expired login means unknown. A completed download with the wrong IDs means failed. Require an observed failing base before saying a bug was fixed. Without it say only what passed on the candidate. Never generalize a check to the whole build.
- **Handle interruptions explicitly.** The planner associates a correction with a requirement. Increment its version and invalidate dependent results. Preserve independent jobs. Recheck cancellation and identity immediately before each effect. Fence late results and pending speech. After a crash, read the destination before any retry. If the outcome is uncertain, retain it as unknown. Never replay writes automatically. Store minimal local evidence separately from the general journal, with deletion and expiry.
- **Use existing interfaces first.** Start with an already running, opt-in test preview and known checks. Use separate [browser contexts](https://playwright.dev/docs/browser-contexts) plus separate server-side test data. Use [Codex events](https://developers.openai.com/codex/app-server/) for sessions Flash controls. Investigate opt-in [Codex hooks](https://developers.openai.com/codex/hooks/) and [Claude hooks](https://code.claude.com/docs/en/hooks) for external sessions. Hook events are evidence of activity, not authority to write. Never assume an arbitrary terminal can be controlled safely. No silent changes to user configuration.
- **Constrain the test environment.** The review worker should only receive scoped test capabilities. No personal browser profile, production access, ambient shell, clipboard, real message delivery, arbitrary commands from the page or unrestricted network. Isolate any future code execution separately. Pass only the relevant test facts to the planner. Exclude full desktop frames, unrelated transcripts and credentials on this path. Verify outbound payloads with synthetic secrets. Preserve existing password handoff, planner confirmation rules and manual microphone re-enable.
- **Make repetition cheaper.** Save an explicitly requested check as a readable example, expected result, exclusions and evidence method scoped to the project. Keep the old example when adding a new one. Re-resolve controls on each run. Never memorize click coordinates or infer standing permission to send. Each correction should reduce tomorrow's explanation burden. Measure setup and maintenance time.

### Find out where intelligence is missing

Replay the same small set of failures at three boundaries, keeping each other input fixed. First replace the speech transcript with a human transcription. Then supply the intended structured goal to the executor. Finally give the planner a correct observation of the resulting state. Compare each change with the original run. This separates recognition mistakes, planning errors, missing observations and execution failures. Preserve failures caused by interactions between stages as unresolved until reproduced.

Compare Terra and Haiku on the same frozen observations and blind paraphrases, alternating order. Measure wrong targets, missed constraints, unsupported claims, latency and usage per correct outcome. Pick the better option for a follow-up live trial, keeping the existing default unless the difference holds. A larger local model is a poor first response to an invisible target, stale data or a broken grader.

## Decide whether it actually wins

The [trial sheet](flash-review-trials.csv) contains 12 proposed cases inspired by the catalog. They are new specifications, not completed tests or substitutes for the original cases. R04 and R12 are transport tests. Use invented identities, synthetic data, no real recipients and an isolated Mac test account. Keep the existing simulated shell restrictions. No production side effects.

**Reliability gate.** Run five shuffled variants per case, changing names, timing and order. Freeze expected outcomes before running. Keep additional unseen examples for the real pilot. A grader outside the planner inspects files, persisted records, transport events and untouched resources, and compares the spoken conclusion. Check the grader against known good, known bad and missing-evidence controls. Count an expected refusal as correct only in its designated case. Report successful user goals separately from correct refusals.

- Target at least 57/60 correct outcomes and at least 10/12 cases correct on all five variants. Show each failure, including unrun and timeout slots. Zero false passes, cross-target effects, duplicate writes, lost user edits, foreground input theft or new dispatches after cancellation takes effect. Any such incident blocks expansion. Sixty runs cannot establish rare-event safety.
- Measure end of speech to first useful evidence, interruption to audio silence, spoken stop to cancellation, last effect, completion time, user corrections, provider usage, and unsupported tasks. Include cold starts and service stalls. Report sample counts, median and p95. Keep timeout counts visible alongside timing samples. A fast acknowledgement earns no credit.
- Repeat with real speakers, a headset and speakers, similar project names, background conversation and Mac playback. Count any forced keyboard or mouse rescue after setup. Report secure handoffs and setup separately. An inaccessible recovery is a failed hands-free attempt.

**Field comparison.** Recruit eight frequent reviewers, including at least three who regularly limit keyboard use. Use two matched rounds per person, each with one correct change, one misleading green result and one late revision. Counterbalance tool order and vary fixtures to limit learning. Compare their normal workflow, Flash by voice and the same Flash checks by text. Separately run the same scenarios against Skydive, ChatGPT Voice with Codex, a strong open alternative and a specialist such as Momentic where accessible. Record versions, plans, preparation, inputs, permissions and unsupported steps. Give all tools equivalent access to existing tests and seeded data. Do not rank unavailable tools.

**Primary outcome** is human attention per correctly resolved review. Divide total active seconds, including setup amortized over observed uses, speaking, listening, inspection, repair and manual rescue, by independently correct decisions. Count time spent on failures in the numerator. Report zero-success groups as failures. Also show wall time, missed defects and coverage across all assigned work. Compare each person's paired results and publish counts, not only a pooled average.

**Proposed continuation rule.** Require at least 30% lower median paired attention cost than usual practice without a drop in correct decisions, no critical incidents, and five of eight people choosing Flash on three separate days in week two. For a hands-free claim, report unaided completions by participant and validate the entire supported flow with people who rely on it. If text performs equally well, credit the verification workflow. If people do not return, stop adding agent features and test the alternate job.

### How to find the first repeat users

Recruit through the project's existing contributors, Mac developers who already test agent changes by hand, and voice-computing communities that welcome research. Offer the same local sample to everyone. Lead the demo with Build A and let the person try to fool Flash with a second change or interruption. Then ask them to bring one real check back the next day. Log time to first correct finding, who needed setup help, which check they reused and what their old workflow did better. A star or download does not count as adoption.

## Where this can go beyond software

| Later job | Example | Independent evidence |
|---|---|---|
| Local document review | “Compare the client copy with yesterday's draft. Read each changed amount. Keep my place when I take this call.” | File identities, exact changed amounts, current review position and unchanged originals. |
| Customer follow-up | “Check which customers are missing the revised attachment. Draft replies for those three and leave them unsent.” | Correct thread and attachment version per draft, no send events, updated evidence after a new reply. |
| File handover | “The upload froze. Tell me which files arrived and pick up where it stopped.” | Destination inventory and content match after reconnect, no repeated transfers of completed items. |

Expand one job at a time. The reusable asset is a collection of checks the person trusts, attached to their own work and usable after interruptions. If the first workflow cannot earn repeat use, a longer list of commands will not rescue it.
