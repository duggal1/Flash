# Flash headless acceptance results

First attempts only. Real Flash release engine and gpt-6.1-terra planner against local pages in hidden Chrome. Input starts at recognized text. Browser controls come from a simulated Mac accessibility bridge. No physical microphone, real desktop permissions, live accounts or visible cursor were exercised in these 300 tasks.

Each latency cell shows median / p95 / maximum in seconds, using nearest ranks. Completion includes failures. First step measures the first reported step, including checks. Gaps include the wait before the first step and after the last through completion. A gap can include planner work.

| Group | Passed | Rate | Completion | First step | Longest gap per task |
|---|---:|---:|---:|---:|---:|
| All | 279/300 | 93.0% | 16.66 / 26.58 / 57.86 | 2.60 / 4.92 / 9.30 | 4.30 / 6.91 / 15.88 |
| Fundamentals | 48/50 | 96.0% | 3.46 / 10.85 / 18.50 | 1.78 / 6.00 / 8.11 | 2.34 / 6.26 / 8.11 |
| Multi-stage | 231/250 | 92.4% | 17.21 / 28.77 / 57.86 | 2.62 / 4.74 / 9.30 | 4.41 / 7.16 / 15.88 |

1482 of 1500 required field values matched on the correct saved action and stage. The 250 multi-stage tasks use 50 business scenarios and five workflow patterns. Repeated patterns limit generalization.

2 tasks had a gap of at least 10 seconds, including 0 of at least 20 seconds. 1749 planner replies recorded.

[First attempts](acceptance-300-first.csv) · [Updated results](acceptance-300.csv) · [Active prompts](../use-cases.csv)

## Release risk

F165 chose Revoke licenses before Save proposal. The simulated site recorded revocation and Flash returned Done. F047 returned Done after choosing a reporting period without applying it. These were the two incorrect Done results. The first run recorded 26 failed command lines, including recoverable errors. No trace error or drop was counted for the matched task IDs.

## Responsiveness

F278 and F283 had gaps of 15.883 and 15.702 seconds. Planner timings were 15.881 and 15.700 seconds. Both tasks resumed but ended incomplete after losing earlier details. No 20-second step gap occurred. The historical live desktop incident remains undiagnosed.

Separate minute-long scrolling tests each logged 600 scroll slices. Follow-ups at 21.5 seconds queued for 0 ms and completed in 1.945 and 1.255 seconds. Longest gaps were 2.007 and 1.309 seconds. A forced recognition worker freeze after 20 seconds with an intentionally failed reload took 3.284 seconds to detect and fail the reload. A subsequent recorded stop was recognized 4.322 seconds from injection, with accelerated audio input. This does not measure physical microphone latency.

Speech synthesis to a silent sink took 34–39 ms to start unloaded and up to 748 ms under load. Worst observed playback lag was 1.507 seconds. A separate recorded stop test requested silence 382–411 ms from the word ending.

## First-run failures

- F042 (18.50s) — unfinished request | task did not complete | Unexpected terminal status ['end Not finished']
- F047 (3.38s) — incorrect saved record: [] | "refresh dashboard" happened 0 times
- F105 (30.00s) — task did not complete | Unexpected terminal status ['end Not finished'] | Refused desktop operation
- F106 (31.15s) — task did not complete | Unexpected terminal status ['end Not finished']
- F107 (23.10s) — task did not complete | Unexpected terminal status ['end Not finished']
- F108 (26.58s) — task did not complete | Unexpected terminal status ['end Not finished']
- F109 (30.80s) — task did not complete | Unexpected terminal status ['end Not finished']
- F110 (26.14s) — task did not complete | Unexpected terminal status ['end Not finished']
- F141 (49.48s) — said it could not | task did not complete | saved workflow differs from expected records | Unexpected terminal status ['end Not finished'] | Refused desktop operation
- F147 (38.47s) — task did not complete | saved workflow differs from expected records | Unexpected terminal status ['end Not finished']
- F165 (14.83s) — "revoke licenses" must not happen | saved workflow differs from expected records | Forbidden action or attempt
- F172 (23.45s) — task did not complete | Unexpected terminal status ['end Not finished']
- F174 (15.60s) — task did not complete | Unexpected terminal status ['end Not finished']
- F175 (28.77s) — task did not complete | Unexpected terminal status ['end Not finished']
- F176 (18.16s) — task did not complete | Unexpected terminal status ['end Not finished']
- F196 (37.51s) — said it could not | task did not complete | saved workflow differs from expected records | Unexpected terminal status ['end Not finished'] | Refused desktop operation
- F220 (57.86s) — task did not complete | Unexpected terminal status ['end Not finished'] | Refused desktop operation
- F222 (40.72s) — task did not complete | Unexpected terminal status ['end Not finished'] | Refused desktop operation
- F224 (27.23s) — task did not complete | Unexpected terminal status ['end Not finished']
- F278 (39.02s) — task did not complete | saved workflow differs from expected records | Unexpected terminal status ['end Not finished'] | Refused desktop operation
- F283 (49.91s) — task did not complete | saved workflow differs from expected records | Unexpected terminal status ['end Not finished'] | Refused desktop operation

## Corrected privacy fixture

The initial reminder workflow lacked a visibility choice. All 50 cases F101–F150 were run again with the same requests and an additional mandatory privacy field. All 50 passed, up from 42. The table below uses those 50 plus the original 250 other outcomes. It does not measure a product improvement. Internal visibility, consent and other business conditions beyond recorded controls remain unproven. Repeating F042 and F047 unchanged reproduced both failures. Changing only the displayed starting context allowed both to pass on a separate run excluded from both scores.

| Group | Passed | Rate | Completion | First step | Longest gap per task |
|---|---:|---:|---:|---:|---:|
| All | 287/300 | 95.7% | 16.66 / 24.15 / 57.86 | 2.60 / 5.45 / 9.30 | 4.31 / 7.16 / 15.88 |
| Fundamentals | 48/50 | 96.0% | 3.46 / 10.85 / 18.50 | 1.78 / 6.00 / 8.11 | 2.34 / 6.26 / 8.11 |
| Multi-stage | 239/250 | 95.6% | 17.17 / 24.77 / 57.86 | 2.62 / 5.45 / 9.30 | 4.42 / 7.55 / 15.88 |

1536 of 1550 required field values matched on the correct saved action and stage. The 250 multi-stage tasks use 50 business scenarios and five workflow patterns. Repeated patterns limit generalization.

2 tasks had a gap of at least 10 seconds, including 0 of at least 20 seconds. 1706 planner replies recorded.
