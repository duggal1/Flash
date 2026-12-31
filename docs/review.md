# Let Flash check a change

Flash can check an export, a preference or a draft in an isolated local preview. Speak or type a request. The planner picks from checks you define. Flash reports which behavior it could verify on which build and shows the evidence. Your regular browser stays available.

Review is an opt-in development feature for **trusted local projects and disposable test data**. A project must provide a check file. Preview support is limited to the formats below. Results cover only the selected examples.

## Try three builds

Use a Mac with Google Chrome in Applications, Node 22 or newer in Homebrew, /usr/local or nvm, and a signed-in supported planner. From a checkout with dependencies installed, run the sample.

```sh
npm run review:sample
```

1. In Flash Settings, open General. Beside Code folder choose the printed folder. In a Mac file chooser, Shift–Command–G takes a path. Select **Review**. Leave the sample running.
2. Ask “Compare the selected invoice export across all three builds.” The sample uses three rows across two pages. Two customers have the same name.
3. Ask “Show me what went wrong on candidate.” Inspect the row counts.
4. Ask “Save the candidate and control export checks for later.” Then “Run my saved checks and just tell me what failed.”
5. Choose **Close review** to return to ordinary Mac control. Control-C stops the sample servers. They use temporary folders and ephemeral local ports.

| Sample | What happened | Expected result |
|---|---|---|
| candidate | 17, 17, 55 | Failed. 42 is missing and 17 appears twice. |
| control | 55, 42, 17 | Verified. Every selected ID appears once. |
| unavailable | No download | Unknown. A button press cannot verify a file. |

The same sample has preferences and draft checks. Try “On control, turn off weekly emails, keep product alerts on, and verify the draft survives reopening without sending.” A new context reads the saved state. The test server gives each operation separate test data. It has no real delivery service.

## Try a static project

```sh
npm run review:sample -- --pricing
```

This copies an existing small site and its [check definition](../tests/review/examples/price.json) to a temporary folder. Select that folder. Ask “Does a group of six get the admission discount?” Flash fills five, clicks the increment button and checks that the page shows six visitors and a total of $48. To test a regression in the **temporary copy**, change the discount threshold in price.js from `>= 6` to `> 6`. Refresh Review and ask “Only recheck what changed.” It should now report a failed total.

For your own static site put `flash.review.json` at the root of the selected folder. List each asset by relative name in `sites[].files`, including index.html. Set `directory` to the build folder or `.`. Flash reads only the listed site files and uses their names and exact bytes for the build ID. Changing an uncommitted file changes that ID. Pages see a private origin. No server is started. Hidden paths, symlinks, hard-linked files, server writes, remote dependencies and unlisted resources are unsupported. Each file must fit in 4 MiB and the combined snapshot in 16 MiB.

## Attach a running test preview

Use a dedicated disposable service at 127.0.0.1. The [sample server](../tests/review/fixture.ts) implements the protocol. A normal development server needs an adapter that identifies the build, scopes data and exposes independent readback. Connecting an arbitrary localhost URL is intentionally unsupported.

Here is a complete check definition for the settings example. Replace the example identities and port with the actual values. Keep expected outcomes in the check definition, independent of what the app says happened.

```json
{
  "version": 1,
  "project": "orders",
  "previews": [
    {"id": "candidate", "port": 46372, "build": "build-12", "profile": "test-user", "fixture": "prefs-1"}
  ],
  "checks": [
    {
      "id": "weekly",
      "title": "Weekly email",
      "goal": "Weekly summaries stay off when I return. Keep delivery alerts enabled.",
      "steps": [
        {"op": "open", "path": "/settings"},
        {"op": "check", "selector": "#weekly", "checked": false},
        {"op": "click", "selector": "#save", "response": "/api/settings"},
        {"op": "reopen", "path": "/settings"}
      ],
      "writes": ["/api/settings"],
      "expect": [
        {"kind": "checked", "selector": "#weekly", "label": "After reopening", "equals": false},
        {"kind": "record", "path": "/api/status", "field": ["weekly"], "label": "Stored summary setting", "equals": false},
        {"kind": "record", "path": "/api/status", "field": ["alerts"], "label": "Stored delivery alerts", "equals": true}
      ]
    }
  ]
}
```

**Server contract**

- Serve `GET /.well-known/flash-review` as a JSON object containing exactly `project`, `build`, `profile` and `fixture`. Return the current immutable build ID in `X-Flash-Build` on **every** response, including downloads and errors. Derive this from the served build. Never echo a caller-supplied ID as proof. Reject requests to an unexpected build or profile before any effect.
- Verify the incoming `X-Flash-Project`, `X-Flash-Build`, `X-Flash-Profile` and `X-Flash-Fixture`. Use `X-Flash-Operation` to initialize and find an isolated disposable record. Require the same ID on later reads. Use an idempotency check per operation and route. Seed distinct positive and negative data. Retain interrupted operations long enough to reconcile them. The server owns expiry of its data.
- Keep GET requests read-only. Only named POST routes corresponding to a specific click are allowed. Provide a separate JSON record endpoint for durable state. A fresh browser context uses the same disposable operation. This exercises a fresh session against the test server. It does not test a live login provider.
- These headers are labels for test routing. They provide no authentication. Never expose a production capability through the adapter. Do not give the preview real credentials, outbound delivery, financial access or a route to a shared database. The worker cannot prove a server's internal isolation or the truth of a dishonest fixture.

The [contract](../review/contract.ts) accepts opening and reopening paths, waiting for a visible element, filling, clicking, setting a checkbox and downloading. Use unambiguous selectors. CSV checks must capture the selected IDs before downloading, usually with `capture` set to `data-id`. File comparison counts each ID, including leading zeros and repeated entries. Other checks read exact text, values, checked state or nested JSON fields. A mismatch fails. A missing field, missing file, stale identity or inaccessible page is unknown.

Use small check lists. The file limit is 256 KiB. The planner inventory is limited to 32 KiB. Run at most 12 checks per request, three at once. Each running check has a 20-second limit. Responses and files are capped at 4 MiB, POST bodies at 256 KiB. The preview worker limits the number and total size of requests. Redirects, popups, service workers and WebSockets are unsupported.

## Interrupt or resume

Speaking over Flash cuts off its speech. The planner decides what the new request means. Use the Stop button to cancel work immediately, or name one check to stop and leave the others running. A request already accepted by a service may still complete. If the result is unknown after a write, ask Flash to read it back. It uses the original operation and read-only checks. A changed build requires new evidence. A superseded result cannot clear a newer finding.

Use “Save these checks” to remember a selection or “Add the draft example to my saved checks” to extend it. The readable example, expectations and exclusions stay in the project file. Flash saves references and fingerprints. A changed example must be reviewed again. A fresh build can run the same unchanged example. Saving a check never grants standing permission to send a finding.

## Give one failure to an existing coding session

This step is optional. Run the receiver **from the selected project inside the intended existing session**, before asking Flash to check the build. Supply an identifier unique to that turn. The receiver needs the session environment variable `CODEX_THREAD_ID` or `CLAUDE_CODE_SESSION_ID`. The following example assumes a build in Applications.

```sh
node /Applications/Flash.app/Contents/Resources/review/receive.js candidate/export review-turn-01
```

A checkout can use its absolute path to `review/dist/receive.js` after `npm run review:build`. Once the receiver is waiting, ask Flash to check the candidate. If it fails, explicitly ask to send that finding to its agent. The receiver prints a compact record with the check and build, failed expectation indices and methods, and counts where applicable. Its receipt confirms acceptance by that local process. It establishes neither a model response nor a fix.

Flash binds the finding to the exact waiting receiver. The channel expires after 15 minutes or one delivery. If absent, replaced, stale or ambiguous, the finding stays local. An uncertain receipt prevents automatic repeat delivery. The receiver trusts the local OS account and the session information supplied by its caller. A malicious process running as that same user is outside the trust model. No agent is started, terminal input cleared, or text typed into a window by Review.

## Data and limits

The signed-in planner receives the request, project and check identifiers, descriptions, build IDs, evidence labels and types, prior selections and result states. Keep descriptions and identifiers free of sensitive data. The review request path omits screenshots, full files, raw records, expected values, scripts, personal history and ordinary desktop tools. Local speech uses Flash's existing models. A model can still choose the wrong check. Only attach previews on which every declared check is safe to run.

Evidence stays under Flash's model directory in `reviews/`. It includes timestamps, status, fingerprints, operation IDs, counts and a limited view of selected IDs. Unexpected unselected IDs and draft bodies stay out of the ledger. Old observations expire after seven days as reviews open or save. Saved check references persist. **Clear review history** removes the current project's local results and saved references after confirmation. It cannot remove copies already accepted by a receiver, data stored by the planner provider or records on a preview server.

Read the [measurement plan](reports/review-latency.md), [test procedure](../tests/review/README.md) and [field comparison](reports/review-field-plan.md) before drawing conclusions about real-world performance.
