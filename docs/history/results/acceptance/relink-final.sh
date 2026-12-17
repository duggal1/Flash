#!/bin/bash
set -euo pipefail
export FLASH_SDK="$PWD/.sdk/stream"
export MACOSX_DEPLOYMENT_TARGET=14.0
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
npm run tauri -- build --no-bundle
stage=$(mktemp -d "$PWD/.sdk/verified.XXXXXX")
echo "$stage" >/tmp/flash-release-path
cp -cR Flash.app "$stage/"
app="$stage/Flash.app"
cp src-tauri/target/release/flash "$app/Contents/MacOS/Flash"
for f in FlashASR FlashInput FlashVoice; do
 cp "$FLASH_SDK/$f" "$app/Contents/MacOS/$f"
 codesign --force --sign - "$app/Contents/MacOS/$f"
done
codesign --force --sign - "$app"
codesign --verify --strict --deep --verbose=2 "$app"
python3 - "$app" <<'PY'
import os,sys,ctypes
libc=ctypes.CDLL(None,use_errno=True)
if libc.renamex_np(os.fsencode(sys.argv[1]),b"Flash.app",2):
 raise OSError(ctypes.get_errno(),"Cannot swap verified build")
PY
codesign --verify --strict --deep --verbose=1 Flash.app
du -sh Flash.app
ls -l Flash.app/Contents/MacOS
