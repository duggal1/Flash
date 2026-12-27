# Flash headless checks

[Individual results](voice-benchmark.csv) · Terra 6.1 · low effort · fast tier requested

## Latest recorded status

Every initial failure was retested. Counting the most recent result for each case gives **444 of 500 desktop checks** and **168 of 200 browser subchecks**. That leaves 56 desktop and 32 browser failures. These are mixed runs, with some original passes never repeated. They cannot establish a fresh-run success rate.

The desktop retests recovered 95 failures, including two additional scroll checks. Browser retests recovered 23 failures and regressed on case 516. The original scores below are unchanged.

## First recorded attempt in this campaign

| Scope | Passed / recorded | Failed | Unrun | First planner text, median / p90 (samples) | End, median / p90 (samples) |
|---|---:|---:|---:|---:|---:|
| Simulated desktop | 349/500 | 151 | 0 | 1.20 s / 12.31 s (473) | 3.16 s / 23.18 s (424) |
| Browser subchecks | 146/200 | 54 | 0 | 1.28 s / 2.11 s (199) | 2.80 s / 7.70 s (200) |

The 500 desktop checks recorded 78 timeouts, 48 responses that reported inability and 25 missing expected actions or words. The browser checks include 8 deadline failures. The two suites measure different outcomes.

- **Desktop** covers the real engine and planner on a simulated Mac. The original scorer checks patterns in actions, speech and the simulated screen. It can credit a partial action and reject a valid alternative. The test shell simulates external effects. Coding tests do not launch real project agents.
- **Browser** covers the original requests in separate local workspaces in hidden Chrome. Checks include saved choices, text, forbidden actions, spoken details and a 20-second deadline. The 200 fixture checks only verify that the forms and storage work. The planner gets the records and visible controls, without the expected answers.
- Both suites supply text. They do not establish microphone recognition, operation of real accounts, physical devices, later follow-ups or completion of the full multi-app scenarios. Both source CSVs retain their unverified Mac results.
- First text measures the first planner response. End uses recorded task completion, including unsuccessful endings. Blank times have no sample. Web end times are rounded to 0.1 s. The run excludes warmup and deliberate gaps between cases. Service delays within a task still count. No speedup over previous model benchmarks is established.

## Retests

The CSV keeps the first score and lists retests separately. The group names match the run columns in the CSV. These groups were selected for diagnosis and cannot estimate a fresh full run.

| Group | Count | Passed before | Passed on retest | Regressed |
|---|---:|---:|---:|---:|
| placement | 3 | 0 | 3 | 0 |
| again | 9 | 3 | 7 | 0 |
| one | 1 | 0 | 1 | 0 |
| refined | 35 | 3 | 26 | 0 |
| retrybrowser | 53 | 6 | 23 | 1 |
| retrydesktop | 116 | 0 | 67 | 0 |

Two desktop checks were run a third time after distinguishing single scrolls from sustained reading. Case 157 moved down and finished in 1.26 s. Case 158 moved up and finished in 1.13 s. Both previously timed out at 40 s. The CSV keeps these results in separate scroll columns.

Cases 511–520 ran together before and after the planner stopped treating short, populated browser pages as still loading. On the earlier build 6/10 passed in a median 7.05 s. On the later build 6/10 passed in a median 4.25 s. Network and model variability can affect both.

The desktop run spans three batches and engine revisions. Cases 1–80, 81–320 and 321–500 were recorded separately. The browser run resumed at cases 511, 571 and 638. Chrome lost the session during 638, so its first scorable result came from a fresh session. Cases 648–700 used additional planner guidance on respecting prerequisites and speaking requested details. The earlier exploratory pilots are excluded.

## Remaining failures

| Last observed issue | Cases |
|---|---:|
| Desktop planner reported inability | 39 |
| Desktop action or response missed the expected pattern | 11 |
| Desktop deadline expired | 3 |
| Desktop task ended unfinished | 3 |
| Browser saved record or text failed, sometimes with other errors | 25 |
| Browser speech failed without a saved record error | 6 |
| Other browser error | 1 |

Some browser fixtures omit necessary evidence. Case 511 lacks a traffic reading. Case 615 lacks the current name the speaker asked Flash to verify. A passing check cannot establish completion of those missing steps.

## Known limits

- In case 638 Flash attempted an invitation after a preview without verifiable permissions. The fixture blocked it. In a separate focused run after the planner change, Flash stopped at preview and explicitly said it had not invited anyone.
- Some scenarios need another spoken turn. For instance, case 623 scores starting screen sharing but never supplies the later command authorizing it. Do not treat that score as a reason to share early.

- The simulator cannot confirm some real changes. For example, it lacks full spreadsheet editing and calendar persistence. The desktop scorer expects a search URL for case 221 and rejected submitting the correct text through the search field. Case 498 expects a GitHub action even though the speaker says they will perform that part.
- Case 593 correctly spoke the amounts as words. The check required digits and failed. Case 543 used “bean packs” where the check required “beans”. Both failures stand.
- During an early simulator trial a microphone command reached CoreAudio. The built-in microphone was the only available input and was default when checked. Whether the setting changed is unknown. The test shell was restricted before the scored desktop run and its isolation checks passed.
- The clean streaming speech test got 12 of 16 exact transcriptions across eight repeated recordings. The listener got 7 of 8. The mixed audio section of the strict test did not run after the clean failure. A separate noisy-room timing test passed with five transcription mismatches out of eight.

## Separate site checks

The 57 hidden Chrome jobs are separate from the 700 cases. The accessibility-only run passed 56 of 57. The remaining job, `chess here`, displays an unlabeled board. The first nine jobs started before the final scrolling and draft guidance change.

For the visual retest, a temporary local adapter served the fixture’s changing page markup without scripts. Mars rendered each changed state at 1280 × 800 in a hidden browser. Flash received the resulting frames and acted on the original isolated fixture. The fixture recorded six moves and the opponent’s resignation. The job passed in 50.5 seconds. All 57 jobs therefore have a passing result across the two runs. The temporary adapter is outside the repository.

The signed app build, portable engine, 56 native unit checks and seven integration checks passed. Settings, landing page and task card tests were updated to match the default planner, current page design and removal of finished cards. The speech recognition failures above remain open.
