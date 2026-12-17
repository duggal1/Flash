#!/bin/bash
# Link the real ring and Swift audio code without opening a hardware device.
set -euo pipefail
cd "$(dirname "$0")/.."
export FLASH_SDK="$PWD/.sdk/stream"
models="${FLASH_MODELS:-$HOME/Library/Application Support/studio.flash.desktop/Models-v1}"
export FLASH_STOP_PCM="${FLASH_STOP_PCM:-$PWD/.sdk/test-speech/stop.pcm}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Runtime also restores reminders and suspended tasks from its root.
export FLASH_MODELS="$work/models"
mkdir "$FLASH_MODELS"
cp -cR "$models/listen" "$FLASH_MODELS/"
clang++ -std=c++20 -fobjc-arc -c native/Input.mm -o "$work/input.o"
swiftc -swift-version 5 -parse-as-library -import-objc-header native/Callbacks.h \
  -emit-library native/Audio.swift "$work/input.o" -lc++ -Xlinker -undefined \
  -Xlinker dynamic_lookup -o "$work/libflash_input.dylib"
cargo build --release --locked --manifest-path engine/Cargo.toml --features native \
  --message-format=json > "$work/artifacts"
python3 - "$work" <<'PY'
import json, pathlib, subprocess, sys
work = pathlib.Path(sys.argv[1])
args = ["rustc", "--edition=2021", "tests/native_input.rs", "-L", str(work),
        "-l", "dylib=flash_input", "-C", "link-arg=-Wl,-export_dynamic", "-o", str(work / "test")]
for line in (work / "artifacts").read_text().splitlines():
    artifact = json.loads(line)
    for file in artifact.get("filenames", []):
        if file.endswith((".rlib", ".dylib")):
            args += ["-L", "dependency=" + str(pathlib.Path(file).parent)]
            name = artifact["target"]["name"]
            if name in ("flash_engine", "serde_json"):
                args += ["--extern", name + "=" + file]
subprocess.run(args, check=True)
PY
"$work/test"
