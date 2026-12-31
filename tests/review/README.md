# Review verification

Use macOS, Node 22+, Chrome in Applications and a checkout with `npm ci` completed. Run from the repository root. Use a fresh output path for every campaign. These commands exercise temporary projects and hidden browser contexts. They never attach to a personal browser profile. Keep real user data out of this suite.

## Local checks

```sh
npm test
npm run review:test
python3 tests/review/field_test.py
python3 tests/review/results_test.py
python3 tests/cases/isolation.py
```

The review suite builds the worker and settings interface, drives the compiled UI through a test Tauri bridge, checks static and HTTP previews, changes the build during a request, loses a receipt, invalidates a browser, tries malformed plans and checks that rejected inputs cannot cause writes. It runs the [twelve scenarios](../../docs/reports/flash-review-trials.csv) with an authored test decision. This isolates the verifier. It provides no planner accuracy measurement.

The Rust boundary test uses a scripted, tool-free process, a temporary HOME and a real local static page. It also checks what crossed the planner and trace boundaries. Build the native dependencies first with `bash scripts/mac.sh`.

```sh
export FLASH_SDK="$PWD/.sdk/stream"
cargo test --locked --manifest-path engine/Cargo.toml --features native --test review -- --ignored
```

After `npm run review:test` and `bash scripts/mac.sh`, run `python3 tests/review/package_test.py` to check the actual packaged worker on both documented samples. It starts the disposable servers and an isolated copy of the pricing project, then checks a saved repeat and a deliberately broken discount. These are direct worker decisions and incur no model calls.

The separate process receiver test uses an invented identity. Inside a Codex session, set `FLASH_SESSION_TEST=1` for that test to bind its disposable local receiver to the current session instead. The scoped packet is consumed inside the test. It does not open another agent, message a person, or modify any real session.

## Frozen browser and planner runs

```sh
root=$(mktemp -d)
export FLASH_PLANNER=gpt-6.1-terra FLASH_CASE_INTERVAL_MS=2850
bash tests/review/run.sh "$root/controls" control 5
bash tests/review/run.sh "$root/live" warm,cold 5
python3 tests/review/results.py "$root/live" --gate --csv "$root/results.csv"
```

The shell runner freezes a release Rust driver, a packaged worker, the fixture generator and the grader in a private directory. It records the source revision and SHA-256 files, validates the compiled inputs before scoring and checks frozen files again after the run. Do not edit the launcher while a shell is reading it. The command exits nonzero on any failed trial. The schedule precedes the results. The report keeps every scheduled slot, including missing and failed ones. Output files include the synthetic requests, decisions, and timestamps. The CSV omits the requests and replies.

The report's `--gate` option is only for the full Terra text test. It requires all 120 scheduled slots, the expected request and startup counts on successful trials, the requested model settings, zero forbidden desktop calls, at least 57 successes and ten perfect families per condition. Inspect every failure manually for a critical incident even if the numeric threshold passes. A result file with missing rows cannot pass.

The third argument gives the number of seeds per case. The optional fourth is a comma-separated case list such as `R06,R07`. Seeds 0 through 4 use distinct paraphrases, IDs and delay/order variants. Further seeds reuse the phrasing. The headless host refuses all ordinary desktop effects, the shell is the simulator and Rex is disabled. The worker and server use synthetic data. Each slot starts a fresh driver. R10 starts a second one after losing the receipt.

- **Warm** waits for a real rehearsal and browser readiness before the request. Preparation time is reported separately.
- **Cold** waits for a driver process to exist, then starts a new planner transport and browser with the first request. No model rehearsal is allowed. Server-side caches are uncontrolled. Later turns can be warm.
- **Control** submits an authored decision directly to the same workspace. No inference runs.
- The evaluator checks the model, effort, tier and actual warm state on the live Terra path, then compares individual results with server state, emitted speech, source CSV bytes and a receiver log. A requested stop cannot count if settings are already gone. An absent receiver must keep the finding local.
- The server writes a copy of the exact response bytes for the independent test reader. Product code reads the actual browser download stream. R09 watches all contacts with an unrelated ephemeral server. R04/R12 use synthetic session identifiers with real one-use sockets. The separate Rust tests cover shuffled Rex block identities and changed foreground programs. None of this certifies arbitrary terminals or a real person's unsent text.

## Replay recorded decisions after worker changes

Run `node tests/review/dist/tests/review/replay.js "$root/live/out"` after compiling with `node_modules/.bin/tsc -p tests/review`. This reads a local completed campaign, validates model metadata, pairs every decision with the identical test request and starts fresh servers and browsers. Only the recorded decision goes to the worker. Missing, unused or invalid decisions fail the replay. A replay measures the executor and grader only. Keep the original live run for planner accuracy, transport and timing.

## Speech and interruptions

Use an isolated local model directory with `listen` and `speak`. The runner clones these into disposable APFS homes without carrying over user data. The Mac's output device, microphone and system volume are untouched.

```sh
export FLASH_MODELS="$root/models"
mkdir "$FLASH_MODELS"
cp -cR "$HOME/Library/Application Support/studio.flash.desktop/Models-v1"/{listen,speak} "$FLASH_MODELS/"
FLASH_REVIEW_SPEECH=harper bash tests/review/run.sh "$root/spoken" warm,cold 1
FLASH_REVIEW_SPEECH=zoey bash tests/review/run.sh "$root/interrupt" warm,cold 1 R06,R07
python3 tests/review/results.py "$root/spoken"
```

The release driver generates a spoken request through Phonon and feeds it to the actual engine in 20 ms blocks at microphone pace. The recognizer is the local Nemotron worker. Verdict audio goes to a silent PCM sink. The timing origin is the final synthesized sample above the input threshold. Startup and speaking the request are outside that interval. The planner connection can warm while a person speaks. Hardware latency, correctness of pronunciation, loudspeaker echo and real human interruptions remain separate measurements.

`first` is the first planner text, `plan` is the complete decision, `start` is the accepted check batch and `observed` is the first independently inspected result. `elapsed` ends at the task result. `barrier` is the worker's stop event. `lastWrite` is the final recorded pre-dispatch marker for an HTTP POST in that request. Neither measures remote acceptance. `endpoint` is recognizer-to-request timing from end of speech, `pcm` the first synthesized speech and `verdict` the first non-progress speech. Timing summaries give sample count, median and nearest-rank p95. Missing markers remain missing. Inspect failures alongside timings.

## Frozen decision comparison

```sh
python3 tests/review/intent.py "$root/planners" --models gpt-6.1-terra haiku
```

This separate experiment requires both planners signed in. Omit the model list to exercise only Terra. It uses the built review example with `--decide`, no host and no execution. Twenty-four synthetic observations include similar names, exclusions, unrelated requests, recovery and one permitted feedback target. The file of expectations is written before either planner runs. Only the context field is sent. Order alternates for each pair. Compare decisions, effort and latency. A correct decision on a frozen observation cannot establish a browser outcome.

## Browser cost

```sh
node tests/review/dist/tests/review/browser-bench.js "$root/browser.jsonl" 10
python3 tests/review/browser-results.py "$root/browser.jsonl"
```

For paired results set `FLASH_REFERENCE` to an earlier compiled tree containing `review/workspace.js` and its dependencies. The benchmark alternates order between implementations. It checks every outcome, CSV count and write count. Each round runs a single export, a preference, a draft and a mixed batch. Include preparation in a serial comparison. Only compare post-planning work separately when preparation can overlap real inference.

The [field study](../../docs/reports/review-field-plan.md) is separate. A passing simulator does not authorize a customer-facing claim.
