# Flash acceptance run

Run from the Flash root on a Mac configured for the native engine, signed-in planner and hidden Chrome. This suite consumes planner quota. Keep the generated logs private. A trace can include page text, planner requests, paths and command output.

```bash
set -e
umask 077
mkdir -p .sdk/acceptance
run=$(mktemp -d "$PWD/.sdk/acceptance/run.XXXXXX")
export FLASH_SDK="$PWD/.sdk/stream"
cargo build --release --manifest-path engine/Cargo.toml --features native --locked --example web
python3 tests/acceptance/generate.py "$run"
BATCH=1 python3 tests/acceptance/batch.py "$run/first" "$run/jobs.json" {1..25}
BATCH=5 python3 tests/acceptance/batch.py "$run/second" "$run/jobs.json" {26..50}
BATCH=6 python3 tests/acceptance/batch.py "$run/hard" "$run/jobs.json" {51..300}
python3 tests/acceptance/report.py "$run" "$run/report"
```

The first 25 use existing browser tasks. The next 25 require correct choices and saved outcomes. Each remaining case requires three ordered saves, six or seven correct values and avoidance of forbidden actions. Scenario facts and option order vary deterministically. The harness resets page data between requests and reuses Flash across each batch. These are synthetic workflows. The visible UI, ASR, actual services, macOS authorization and physical input devices need separate checks.

The generator reads the 700 requirements in docs/history and emits source-review.csv by domain. The new catalog is a redesign, so the disposition describes scope and does not establish one-to-one coverage. The Mac result stays unverified.

Each batch has a log, input, per-case results and an events.jsonl trace. To reproduce failures, use a fresh output directory and pass case numbers as arguments. Preserve first attempts. The report refuses incomplete runs. A performance gap can reflect planning, feedback or actions. Inspect the trace before diagnosing a hang.
