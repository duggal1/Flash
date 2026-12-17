#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Requires an Apple Silicon Mac"; exit 1; }
for t in xcrun cargo npm node; do command -v "$t" >/dev/null || { echo "Missing $t"; exit 1; }; done
export FLASH_SDK="$PWD/.sdk/stream"
export MACOSX_DEPLOYMENT_TARGET=14.0
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
mkdir -p "$FLASH_SDK"
fetch(){
 local file="$FLASH_SDK/$1"
 if ! echo "$2  $file" | shasum -a 256 -c - >/dev/null 2>&1; then
 curl -q -fL --proto '=https' --proto-redir '=https' --retry 3 "$3" -o "$file"
 fi
 echo "$2  $file" | shasum -a 256 -c -
}
sdk=moonshine-voice-macos-arm64
fetch "$sdk.tar.gz" 809555a4e2c9a6972c0960a4cbf08b95121763ca17bce69f817adaac3b804fd0 "https://github.com/moonshine-ai/moonshine/releases/download/v0.1.6/$sdk.tar.gz"
tar -xzf "$FLASH_SDK/$sdk.tar.gz" -C "$FLASH_SDK" "$sdk/include/moonshine-c-api.h" "$sdk/lib/libmoonshine.a"
# One worker streams both Phonon voices. Weights download at runtime.
CARGO_INCREMENTAL=0 cargo build --release --locked --manifest-path speech-worker/Cargo.toml
cp speech-worker/target/release/flash-voice "$FLASH_SDK/FlashVoice.new"
mv "$FLASH_SDK/FlashVoice.new" "$FLASH_SDK/FlashVoice"
if [[ "${1:-}" == "sdk" ]]; then exit 0; fi
if [[ ! -x node_modules/.bin/tauri ]]; then npm ci --no-audit --no-fund; fi
node scripts/paths.mjs
cargo test --manifest-path engine/Cargo.toml --locked
if [[ "${1:-}" == "dev" ]]; then exec npm run tauri -- dev; fi
npm run tauri -- build --no-bundle ${FLASH_FEATURES:+--features "$FLASH_FEATURES"}
# Sign the complete release off to the side. Preserve the last verified
# bundle if a helper, dylib or the final signature fails.
release_dir=$(mktemp -d "$PWD/.sdk/verified.XXXXXX")
bundle="$release_dir/Flash.app/Contents"
mkdir -p "$bundle"/{MacOS,Resources,Frameworks}
cp "$FLASH_SDK/FlashASR" "$FLASH_SDK/FlashVoice" "$bundle/MacOS/"
cp src-tauri/target/release/flash "$bundle/MacOS/Flash"
mkdir -p "$bundle/Resources/Licenses"
cp -R docs/licenses/* "$bundle/Resources/Licenses/"
cp src-tauri/icons/icon.icns "$bundle/Resources/"
cp node_modules/@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2 "$bundle/Resources/InstrumentSans.woff2"
cp src-tauri/Info.plist "$bundle/Info.plist"
for kv in CFBundleExecutable:Flash CFBundleDisplayName:Flash CFBundleName:Flash CFBundleIdentifier:studio.flash.desktop CFBundlePackageType:APPL CFBundleShortVersionString:0.1.0 CFBundleVersion:1 LSMinimumSystemVersion:14.0 CFBundleIconFile:icon.icns; do
 /usr/libexec/PlistBuddy -c "Add :${kv%%:*} string ${kv#*:}" "$bundle/Info.plist"
done
# macOS ties approvals to the signature. One fixed identity keeps them across rebuilds.
local_identity=$(security find-identity -p codesigning | awk '/"Flash Local Development"/ {print $2; exit}')
identity="${FLASH_SIGN_IDENTITY:-${local_identity:--}}"
codesign --force --sign "$identity" "$bundle/MacOS/FlashASR"
codesign --force --sign "$identity" "$bundle/MacOS/FlashVoice"
codesign --force --sign "$identity" "$release_dir/Flash.app"
codesign --verify --deep --strict "$release_dir/Flash.app"
python3 - "$release_dir/Flash.app" <<'PYTHON'
import ctypes, os, sys
if not os.path.lexists("Flash.app"):
    os.rename(sys.argv[1], "Flash.app")
elif os.path.isdir("Flash.app") and not os.path.islink("Flash.app"):
    libc=ctypes.CDLL(None,use_errno=True)
    if libc.renamex_np(os.fsencode(sys.argv[1]),b"Flash.app",2):
        raise OSError(ctypes.get_errno(),"Cannot swap verified build")
    print("Previous bundle retained in",sys.argv[1])
else:
    raise RuntimeError("Unexpected destination for Flash.app")
PYTHON
codesign --verify --deep --strict Flash.app
du -sh Flash.app
echo "Built $PWD/Flash.app"
if [[ "${1:-}" == "dmg" ]]; then
 stage=$(mktemp -d)
 trap 'rm -rf "$stage"' EXIT
 ditto Flash.app "$stage/Flash.app"
 ln -s /Applications "$stage/Applications"
 hdiutil create -volname Flash -srcfolder "$stage" -format UDZO -o Flash.dmg
fi
