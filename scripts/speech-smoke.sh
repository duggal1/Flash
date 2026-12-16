#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
dir="${1:-$HOME/Library/Application Support/studio.flash.desktop/Models-v1}"
sdk="${FLASH_SDK:-$PWD/.sdk/stream}"
out=$(mktemp -d)
echo "Working directory: $out"
cxx="${CXX:-c++}"
export DYLD_LIBRARY_PATH="$sdk/lib"
export OMP_NUM_THREADS=2 OMP_WAIT_POLICY=PASSIVE
opts=(-O2 -std=c++20 "-I$sdk/include" "-L$sdk/lib" "-Wl,-rpath,$sdk/lib")
"$cxx" "${opts[@]}" tests/tts.cpp native/speak.cpp -lsherpa-onnx-c-api -o "$out/tts"
"$cxx" "${opts[@]}" tests/asr.cpp -lsherpa-onnx-c-api -o "$out/asr"
cd "$out"
./tts "$dir/speak" "$sdk/speech"
./asr "$dir/listen" hello.f32
./tts "$dir/speak" "$sdk/speech" male
./asr "$dir/listen" hello.f32
