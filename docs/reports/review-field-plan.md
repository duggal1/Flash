# How to measure whether Flash earns repeat use

No participants have been enrolled. This is a protocol and a blank data collector. The [automated tests](flash-review-trials.csv) cannot measure human attention, accessibility or preference.

## Before recruiting

Run the local [three-build exercise](../review.md) yourself. Follow the [engineering gate](review-execution.md) before inviting anyone to use their own project. If the gate fails, keep the exercise on disposable samples. Stop a session immediately on a wrong destination, unintended effect, false verification, erased user edit or input sent after cancellation.

Find five people who regularly review AI-written changes. Ask each to demonstrate the **last** review with their usual setup. Record how they knew the right version was running, what they checked by hand and which steps they repeated. Ask to see the other two most recent occasions they repeated that check. Count demonstrations rather than opinions. If fewer than three people can demonstrate three uses in seven days, revisit the document comparison job in the [product plan](flash-product-plan.md).

Use this invitation only in spaces that welcome user research, after getting authorization to contact people.

> I'm studying how Mac developers verify changes made by coding tools. Could you show me one recent change you checked by hand, then try a disposable local example using text and voice? Please leave customer data and credentials out. You can stop at any point.

Obtain permission for the observation. Don't capture the screen, conversations or private projects by default. Show which descriptions and requests reach the signed-in planner. Offer text input and a physical stop control. Ask the participant which accommodations work for them.

## Independent project check

Get two independently maintained volunteer projects with local previews and known test data. For each, use one previously unseen behavior. Have the owner write down a passing state, a subtle break and the independent check before exposing the project to Flash. Keep the oracle outside the preview. Record preparation and maintenance time, unsupported components, help requested and time to first correct finding. Changing the verifier to accommodate a project makes it development data. Reserve a new behavior for evaluation.

## Matched comparison

Enroll eight frequent reviewers. At least three should regularly limit keyboard use. Give each person two rounds containing a correct change, a misleading success and a revision mid-check for **each** method. Use the person's usual workflow, voice and text. Freeze expected evidence for six variants per scenario in advance. Make variants comparable in size and difficulty. The assignment file varies method order, scenario order and examples. Keep the person scoring the evidence unaware of the method when possible.

```sh
python3 tests/review/field.py prepare /tmp/flash-field
python3 tests/review/field.py score /tmp/flash-field
```

The first command creates a new directory with 144 assignments in `cases.csv` and eight anonymous IDs in `people.csv`. It refuses an existing directory. The second command requires a complete sheet. Store filled sheets privately outside the repository. Use a local participant key kept separately. The analysis does not require real names.

| Column | Recording rule |
|---|---|
| First seven assignment columns | Preserve exactly. Each row belongs to one person, round, method and scenario. |
| `speak_s`, `listen_s`, `inspect_s`, `repair_s`, `other_active_s` | Non-overlapping active seconds. Include typing, manual rescue and time spent on failures. Count simultaneous activities once. |
| `wall_s` | Start of request to a correct or incorrect decision, refusal or the same predeclared limit for all tools. Include unattended waits. |
| `correct` | 1 only when the independently established answer and the person's final choice agree, including all requirements and the correct version. A refusal to attempt an assigned supported task earns 0. |
| `missed_defect`, `unsupported`, `incident` | Separate 0 or 1 per field. An unverified answer is distinct from a false success. Include unintended actions, loss of input and crossed cancellation boundaries as incidents. |
| `rescued`, `secure_handoff` | 1 for a forced manual rescue or an intentional personal authentication step respectively. Keep each visible in the hands-free results. |
| Per-method setup and keyboard fields | Include seconds spent preparing the actual checks, permissions and repair of setup under each method just once. Use 1 or 0 for `limits_keyboard` with consent. |
| `days_chose_flash_week2` | Distinct days during the second week the person freely chose Flash for a real review, 0 through 7. Never infer use from installs. |

Repeat with the person's usual microphone, headset and speakers where feasible. With consent, include background conversation and system audio in separately marked repetitions. For each interruption, time the first word to audio silence, end of spoken stop to the recorded cancellation barrier and last observed effect. Record power mode, versions, network access, unexpected speech, corrections, setup help and what the participant thought was already done. Preserve failures. Report sample count, median and 95th percentile per condition.

## Interpretation

For each participant and method, add setup and all active seconds, then divide by correct outcomes. A group with no correct outcomes fails. For each person calculate one minus the ratio of voice cost to usual cost. Use the median across all eight people. Review the text outcome separately. If voice and text perform equally well, attribute the improvement to the checks until better evidence exists.

Continue only at 30% or greater median paired attention savings, at least as many correct decisions as the usual method, no critical incident and at least five people returning on three separate days in week two. Publish per-person results, missed defects, availability and manual rescues. The script rejects incomplete assignments. Inspect the results for individual harms even if the aggregate rule passes.

Run a separate external comparison when comparable access is available. Include Skydive, ChatGPT Voice with Codex, an open computer-use tool and a specialist such as Momentic. Record plan, model, tool version, preparation, permissions, synthetic data access and unsupported steps. Give every tool equivalent starting information and existing test access. Do not rank unavailable products. A result for this local sample alone cannot establish superiority.
