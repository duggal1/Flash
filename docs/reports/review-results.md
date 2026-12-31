# Flash review test results

28 December 2026 · Apple M1, 8 GB, macOS 27.2 · Working tree based on b81be89

[How to try it](../review.md) · [Per-request results](review-trials-results.csv) · [Frozen cases](flash-review-trials.csv) · [Reproduce](../../tests/review/README.md) · [Latency design](review-latency.md) · [Field protocol](review-field-plan.md)

## Decision

**Measurement update** · The [interruption baseline](interruption-plan.md) measures from speech onset and corrects the noisy-room WAV reader. The corrected noisy-room run scored 6/8 exact. The original runs below retain their historical timings and scores.

Keep Review opt-in for trusted, disposable previews. Both complete text runs met the proposed accuracy threshold. Its cases exercise real local Chrome pages, deliberately broken servers, drafts, downloads, interruption, restart and one-use feedback. The person still has to supply a check definition. The tests do not establish that ordinary developers will invest that effort, that the workflow is hands-free, or that it beats Skydive.

## Complete text benchmark

The first complete frozen run (`gate-v2`) had **60/60 correct warm and 60/60 correct cold**. Each mode covered all 12 cases on five variants each. All 200 scored planner requests reported gpt-6.1-terra, low effort and priority service. The warm driver also performed 65 setup rehearsals, including restarts. The provider may reuse prompt caches in either condition.

There were 55 correct non-refusal scenarios and five correct refusals per condition. Five of the 55 included identifying a changed build as unverified. Five others required read-only recovery after a lost acknowledgement. A correct result can be a finding that the application failed. No forbidden host calls, false passes, duplicate saves or wrong receivers showed up in this run. All 120 slots completed without a timeout. The launcher file changed during execution and the outer shell exited with a parse error after printing 120/120. The frozen runtime checksums were rechecked separately. Subsequent launches used a fixed copy of the shell program.

| Time in ms | Warm n | Median | p95 | Cold n | Median | p95 |
|---|---:|---:|---:|---:|---:|---:|
| Setup before accepting input | 65 | 3,706 | 4,804 | 65 | 4 | 16 |
| First planner text | 60 | 1,146 | 1,802 | 60 | 3,475 | 4,338 |
| Decision complete | 60 | 1,234 | 1,857 | 60 | 3,546 | 4,428 |
| First observed result | 55 | 1,931 | 3,071 | 55 | 4,302 | 6,794 |
| First request complete | 60 | 2,007 | 3,148 | 60 | 4,378 | 6,795 |
| Full scenario including startup and follow-ups | 60 | 7,008 | 11,687 | 60 | 5,589 | 8,602 |

First-request times start at submission. A warm request follows a real planner reply and browser setup. Cold setup above means only that the driver is ready. Its first request includes connecting to the planner and starting Chrome. A person who opens Review and waits for warmup pays that cost. The full-scenario row shows why a faster warm response does not necessarily save time on a one-off job. Five overlapping requirement revisions (R06) per mode had no separate first observation for the original request. Missing times are excluded from that metric. Medians are rounded here and p95 uses nearest rank.

Including follow-ups, all 100 warm turns reused a session. Of 100 turns in cold scenarios, 65 began cold and 35 were follow-ups on an existing session. Provider reports for those 200 requests total 1,658,924 input tokens, including 1,581,202 cached, and 3,285 output tokens. These numbers exclude rehearsals, unsuccessful starts and any unreported provider work.

## Failure record and reruns

- `live1` ended 18/24. Four workspace routing errors prevented execution. Both R04 deliveries failed because the same check had different serialized key orders. Canonical identity hashing fixed this.
- `gate-v1` stopped after 44 of 120 slots. Thirty-four passed. Five valid draft requests were declined. Five decisions were rejected after a concurrent rebuild changed the worker reached through a symlink. The remaining 76 were unrun. The planner now gets explicit test scope and evidence types. The runner resolves the actual executable, packages the worker alongside it and checks the frozen files.
- `gate-v2` is the complete measurement above. It predates the browser preparation and spoken interruption changes. Its 120 cases are independent of the following stress run.
- `gate-final` was a second run under mixed load, including native tests, compilation and local Chrome trials. After the initial 80 scenarios, the remaining 19 warm and 21 cold slots ran separately against the same frozen runtime. The resumed portion passed 40/40. We checked the runtime hashes and matched all 120 keys to the original schedule in order, without substituting reruns. **Both conditions passed 60/60**, including 55 non-refusals and five expected refusals each. All 200 turns reported Terra low priority. There were zero forbidden host calls. The [numeric gate](../../tests/review/results.py) passed both completed campaigns.
- `control-final` supplied authored decisions to the executor during other native, compiler and browser work. It scored 59/60. R12 seed 3 returned unknown after 12 seconds when a failed draft was expected. The original record does not isolate the exact cause. Opening a fresh tab and closing the previous one had counted against the 3.5-second preview deadline. Those operations now run under the overall visit cap. A rejected save with matching pre-existing data also remains unverified through readback. The resulting `control-release` rerun passed all 60 browser scenarios, with a median 1,703 ms and p95 3,229 ms per scenario including setup. The current worker was tested this way with authored decisions. The two live text runs predate the final timeout and rejected-save changes.

| Second run under load | Warm median / p95 | Cold median / p95 | Samples per condition |
|---|---:|---:|---:|
| First planner text | 1,351 / 2,278 ms | 4,955 / 7,610 ms | 60 |
| First observation | 2,422 / 4,699 ms | 5,616 / 9,818 ms | 55 |
| First request complete | 2,515 / 4,857 ms | 5,657 / 9,141 ms | 60 |
| Full scenario | 10,310 / 15,167 ms | 7,533 / 13,023 ms | 60 |
| Stop request to worker cancellation | 1,574 / 2,309 ms | 1,405 / 1,788 ms | 5 |

The second run used 1,671,938 reported input tokens including 1,540,569 cached, and 3,305 output tokens on scored turns. Timings include changes in both load and provider performance. The runs cannot isolate either cause.

I then [replayed](../../tests/review/README.md#replay-recorded-decisions-after-worker-changes) all 200 decisions recorded in `gate-v2` against the final worker. Each compiled worker module matched the copy in Flash.app. All 120 scenarios passed with new browser state and fresh disposable servers. The replay verifies the final executor with the recorded choices. It supplies no new inference, model latency or speech samples.

The CSV uses one row per request, plus rows for missing slots and browser-only controls. Count distinct run, condition, case and seed tuples for scenarios. Trial time repeats on multi-request rows. Empty markers mean unobserved. The different revisions, loads and input methods should not be pooled. Each test uses a fresh profile. Neither account caches nor machine load were reset.

## Speech and corrections

Local Phonon generated requests at microphone pace. Nemotron decoded them and the planner selected actions. The engine returned speech to a silent buffer. Time starts at the last audible input sample, excluding fixture synthesis, speaking time, model load and device latency. The cold connection could make progress while the request was spoken.

| Run | Correct scenarios | Turns | Exact transcript after case and punctuation normalization | End of speech to request, median / p95 | End of speech to verdict audio, median / p95 |
|---|---:|---:|---:|---:|---:|
| Zoey smoke, warm | 3/3 | 3 | 2/3 | 391 / 399 ms | 2,321 / 2,709 ms, n=3 |
| Harper, warm and cold | 22/24 | 40 | 34/40 | 373 / 419 ms | 1,968 / 6,752 ms, n=38 |
| Harper interruption retest | 4/4 | 8 | 8/8 | 371 / 401 ms | 2,012 / 6,985 ms, n=6 |
| Harper full rerun, warm and cold | 24/24 | 40 | 34/40 | 408 / 471 ms | 2,946 / 10,313 ms, n=38 |

The full rerun (`voice3`) passed all 12 warm and 12 cold scenarios. Each of the 40 requests used Terra low/Fast. Six instances of “saved draft” became “save draft” with the same successful task outcomes. The two R07 cancellations took 2,532 ms warm and 2,107 ms cold from end of speech. No settings POST was dispatched. The independent export finished in both cases. This run overlapped other stress tests and compilation. Median completion was 2,792 ms and p95 was 8,006 ms across all 40 turns. There is no measured speed improvement here.

Both initial R07 runs missed the cancellation check. The planner selected the right stop, but the browser deadline expired while the person was still speaking. Flash now holds new preview writes on partial speech and while a decision is pending. Short network deadlines discount that interval. A 20-second visit cap remains. In the R06/R07 retest the weekly setting stayed untouched on both stops, the export survived and the worker recorded cancellation 1,550 ms warm and 1,282 ms cold after speech ended. A later full run used a separate headless driver with the packaged worker. The driver stubs the hardware, settings and desktop.

A separate noisy-room test used eight recorded phrases with generated noise. Initially five transcripts differed and two split. Excluding pre-roll from the no-word budget removed the splits in the rerun. Three still differed, including “buy” becoming “by” and “type” becoming “tight”. The median endpoint at this stage was 444 ms, worst 1,102 ms. The timing test now averages both middle measurements for even samples. The old 100-command test initially failed when an earlier fragment was included in the next raw transcript. Each final now reports one segment while the planner and pill retain the joined request. All 100 repetitions passed and a pair separated by 150 ms stayed together.

The new default gives Nemotron six frames of right context instead of three. No hints or substitutions were added. The exact same noisy recordings scored **7/8** twice. “Buy” and “type” were correct. “Approve two zero five” still became “Approved two zero five”. The first repeat measured 470 ms median and 1,073 ms worst. With the default compiled into the worker the median was 469.5 ms and worst 1,081 ms. Shorter pre-roll and high-pass filtering did not resolve the remaining error. Offline probes with two additional noise seeds scored 7/8 and 6/8 with six frames versus 6/8 and 7/8 with three. This improvement on the original recording set did not generalize to every noise pattern.

With three frames, across eight barge-ins, the software issued silence 172–209 ms after the word ended, median 183 ms. With six frames the first eight ranged from 340 to 386 ms, median 352 ms. One subsequent run under concurrent recognition failed the 600 ms limit once at 645 ms. A repeat while the spoken review test was still running passed all eight, 350–392 ms. An isolated run passed eight more at 349–375 ms, median 354 ms. Across the four six-frame runs, 31/32 met the 600 ms target. These times measure the software silence command and exclude device latency. The linked input test exercised 1,000 alternating ring lifecycles and caught overflow. Recognition, input and synthesis tests used no physical device. Three synthesis checks passed. Warm time to first non-silent output was 84 ms median, 113 ms p95 across ten phrases. Under eight busy CPU threads all 327,840 samples arrived. The first sound took 635 ms and one pause between phrases lasted 369 ms. No mid-phrase gaps were measured. The separate raw synthesis test generated 9.72 seconds of speech at 2.4–2.7 times playback speed under that load.

## Speed experiment

In 40 alternating browser pairs, preparing a fresh empty context during planning reduced the work left after planning in 36 pairs. Median paired saving was 94 ms. The separate preparation costs roughly 100 ms and serial work was sometimes slower. This is a browser measurement. No action on a project starts from partial planner output. A small planner probe also reduced input from 12,028 to 7,890 tokens by excluding unrelated skill instructions. Neither measurement establishes an end-to-end speed advantage over another tool.

## Verification and gaps

The workspace Flash.app built and passed deep, strict signature verification. Its worker matched the packaged control worker byte for byte. Both documented sample tests passed through the app's worker. The pricing example changed from verified to failed after an edit. Repeating the saved invoice comparison retained the missing ID and duplicate finding. A separate receiver process scoped to the current Codex thread accepted one synthetic packet across concurrent and repeated deliveries. It returned three selected, three downloaded, one missing and one extra. This confirms local receipt only. No instruction went to another agent.

The nine original JavaScript contracts, 38 review tests, 14 portable Rust tests, 67 enabled native engine tests, one opt-in Rust review test, five field scoring tests and five benchmark scoring tests passed. The local kit also passed its disposable-home isolation check. The settings tests use a headless webview substitute and a test bridge. The actual settings window, microphone and personal desktop were never driven.

The older desktop baseline covered 32 simulated tasks, all passed, median first action 1,069 ms and median completion 1,220 ms. We did not repeat the general desktop sample. There is no matched desktop speedup or model ranking. No claim is made about all 500 desktop cases or the 200 long-horizon scenarios.

The separate [frozen intent test](../../tests/review/intent.py) ran all 24 prompts on Terra low/Fast. All 24 matched the expected structured decision, including five unsupported requests. Median / p95 first text was 1,402 / 2,065 ms. Median / p95 full decision was 1,504 / 2,326 ms. The run used 269,023 input tokens, 262,684 cached, and 387 output tokens. Claude Code reported a signed-in Pro account but refused subscription access during warmup. Haiku has zero observations. No provider was substituted.

No independent volunteer projects, human attention measurements, physical headset or speaker tests, or matched competitor runs were available. ChatGPT was installed. [Skydive works on visible desktop content](https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows), and no isolated headless Skydive interface was available. No reviewer was contacted. The field protocol and empty collector retain these requirements. The release decision still depends on results from consenting reviewers.
