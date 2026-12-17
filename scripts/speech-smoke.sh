#!/bin/bash
# Phonon speaks a command, the local recognizer hears it. No microphone or speaker.
set -euo pipefail
cd "$(dirname "$0")/.."
export FLASH_SDK="${FLASH_SDK:-$PWD/.sdk/stream}"
export FLASH_MODELS="${1:-$HOME/Library/Application Support/studio.flash.desktop/Models-v1}"
export DYLD_LIBRARY_PATH="$FLASH_SDK/lib"
run(){ cargo run --release --locked --features native --manifest-path engine/Cargo.toml --example "$@"; }
run voice_bench voice
run five_goals
