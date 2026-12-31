#!/bin/bash
# Isolate a matched set of the engine, shipped review worker, fixtures and grader.
set -eu -o pipefail
cd "$(dirname "$0")/../.."
if [ $# -lt 1 ]; then
  echo 'run.sh NEW_OUTPUT_DIR [warm,cold] [5] [R01,R04]' >&2
  exit 2
fi
mkdir -m 700 "$1"
dest="$(cd "$1" && pwd -P)"
shift
export FLASH_SHELL="$PWD/tests/cases/shell" FLASH_REX=/usr/bin/false FLASH_SDK="$PWD/.sdk/stream"
unset FLASH_TRACE
if [ -z "${FLASH_PLANNER:-}" ]; then export FLASH_PLANNER=gpt-6.1-terra; fi
shasum -a 256 review/*.ts engine/src/*.rs engine/examples/review.rs engine/examples/review/*.rs engine/src/review_rules.txt tests/review/*.ts tests/review/run.sh package-lock.json > "$dest/inputs.sha256"
CARGO_INCREMENTAL=0 cargo build --locked --manifest-path engine/Cargo.toml --features native --release --example review
npm run review:build
node_modules/.bin/tsc -p tests/review
app="$dest/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp engine/target/release/examples/review "$app/MacOS/review"
if [[ -n "${FLASH_REVIEW_SPEECH:-}" ]]; then
  mkdir -p "$app/Frameworks"
  cp "$FLASH_SDK"/{FlashASR,FlashVoice} "$app/MacOS/"
  for file in "$FLASH_SDK"/lib/*.dylib; do
    if [[ ! -L "$file" ]]; then cp "$file" "$app/Frameworks/"; fi
  done
fi
node scripts/package-review.mjs "$app/Resources/review"
cp -R tests/review/dist "$dest/runner"
cp review/package.json "$dest/runner/package.json"
ln -s "$app/Resources/review/node_modules" "$dest/node_modules"
git rev-parse HEAD > "$dest/revision.txt"
shasum --status -c "$dest/inputs.sha256"
(
  cd "$dest"
  find Contents runner -type f -print0 | xargs -0 shasum -a 256 > runtime.sha256
  export FLASH_TEST_DRIVER="$app/MacOS/review"
  node runner/tests/review/bench.js "$dest/out" "$@" || result=$?
  shasum --status -c runtime.sha256
  exit "${result:-0}"
)
