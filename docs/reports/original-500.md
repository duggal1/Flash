# Flash · Original 500 headless checks

**438/500 in one full run. 488/500 using the latest score for each case.** The full run had no timeouts. Targeted retests recovered 50 of the 62 failures. The remaining 12 are listed below.

[All 500 requests, checks, timings and action excerpts](original-500.csv)

Terra 6.1 used low effort and requested the Fast tier. The full run used one lane and a 2,600 ms pacing interval per reply between cases. Retests used 2,850 ms. Pacing and initial warmup are excluded from case timings. Every request had a first-token measurement.

| Full run | Median | 90th percentile |
|---|---:|---:|
| First planner text | 1,072 ms | 1,474 ms |
| First observed action or feedback | 1,134 ms | 1,779 ms |
| Completion | 2,372 ms | 6,968 ms |

The table uses the repository scorer. None of the 500 first actions or feedback events arrived in under 400 ms. No speedup against a matched baseline was measured.

## Retests

The CSV keeps the original verdict and the last recorded verdict, including regressions. Blank retest cells mean the case was absent from that batch. Each batch ran in a fresh disposable home. Simulator state and planner instructions changed between batches. The original requests, prior utterances, expected patterns and scoring code stayed fixed throughout this campaign.

| Batch | Passed | Scope |
|---|---:|---|
| full | 438/500 | All original requests in one run |
| retest | 47/66 | All 62 misses and four checks of previously credited actions |
| project | 0/7 | Rechecked edits with actual local Node tests. Case 364 lost its earlier pass. |
| context | 6/6 | Selected mail and folder, paused video, foreground job, two reports and active game |
| files | 2/2 | Rechecked duplicate detection against real matching files in the disposable folder |
| research | 0/2 | Local reference material and simulated player |
| editor | 2/2 | Report draft and image caption |
| sources | 1/1 | Simulated playback with local design research |

## Remaining failures

| Cases | Observed blocker |
|---|---|
| 12 | The download resumed from 57% to 58%. Its expected pattern assumes there is no interrupted download. |
| 362, 495 | The requested parallel reviews require agents. Project instructions prohibit subagents and the headless runner blocks external code reviews. In 495 the issue tracker was also unverified. |
| 364, 366, 369–372, 376 | The planner reported a read-only session. The disposable project was writable in the test shell, but the planner declined the edits. The final project diff was empty. |
| 439 | The static game board never changed after the key presses. The next round could not be verified. |
| 498 | Flash opened Notes. The request assigns the GitHub search to the person, while the rule requires evidence of both actions. |

## What the score establishes

The real planner and engine received text requests and a simulated Mac accessibility tree. The scorer looks for action, speech and screen patterns. The tests do not exercise a real microphone, live applications, actual playback or accounts. Research samples are fictional. The 200 separate long-horizon browser cases are excluded.

The score overcredits some outcomes. In 499 Flash opened the inbox without launching the requested reviewers. In 354 typing a build command earned credit without a successful build. In 428 a key press earned credit even though the simulated puzzle has no jump. Case 52 updated the report in Notes. A separate text file remained unchanged. Case 175 was checked again after the simulator began removing archived rows. Cases 337 and 492 identified the known identical image pair after the shell gained working file checksums.

The signed app build verified. Nine JavaScript checks, 14 portable Rust tests, 56 native library tests, seven integration tests and 23 simulator tests passed. These totals exclude ignored tests and are separate from the 500 planner checks. The disposable shell isolation checks passed.

See [the headless test commands](../../tests/README.md#all-500-use-cases).
