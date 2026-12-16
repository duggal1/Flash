#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Requires an Apple Silicon Mac"; exit 1; }
for t in xcrun cargo npm node; do command -v "$t" >/dev/null || { echo "Missing $t"; exit 1; }; done
export FLASH_SDK="$PWD/.sdk/stream"
export MACOSX_DEPLOYMENT_TARGET=14.0
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
mkdir -p "$FLASH_SDK"/{lib,include}
fetch(){
 local file="$FLASH_SDK/$1"
 if ! echo "$2  $file" | shasum -a 256 -c - >/dev/null 2>&1; then
 curl -q -fL --proto '=https' --proto-redir '=https' --retry 3 "$3" -o "$file"
 fi
 echo "$2  $file" | shasum -a 256 -c -
}
nemo=nemo-speech-0.3.1-macos-aarch64-metal
fetch ../nemo.tgz 97f776f7dfb2c17c591105b1fab5125908ce7ac235d8d34fe0193e47595df326 "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/$nemo.tar.gz"
(
 cd "$FLASH_SDK"
 tar xf ../nemo.tgz "$nemo/include" "$nemo/lib" "$nemo/share"
 cp -R "$nemo/include/nemo_speech" include/
 for name in ggml-base.0 ggml-cpu.0 ggml-blas.0 ggml-metal.0 ggml.0 llama-common.0 llama.0 nemo_speech_asr nemo_speech_asr_c.2 nemo_speech_speechlm nemo_speech_text_normalization; do
   cp -L "$nemo/lib/lib$name.dylib" lib/
 done
 ln -sf libnemo_speech_asr_c.2.dylib lib/libnemo_speech_asr_c.dylib
)
release=https://github.com/k2-fsa/sherpa-onnx/releases/download
sdk=sherpa-onnx-v1.12.23-osx-universal2-shared
fetch "$sdk.tar.bz2" 396be5ea5bfd22c37f939f94bf3dbfcb5a953aa1cd13b4453c4f799eb128578d "$release/v1.12.23/$sdk.tar.bz2" &
sdk_pid=$!
fetch ryan.tar.bz2 08d0522884652402b32d6995d9df776e85c7451a333fabe97e9e4635faf568ac "$release/tts-models/vits-piper-en_US-ryan-low.tar.bz2" &
voice_pid=$!
fetch vits-piper-en_US-lessac-low.tar.bz2 8fb427b8637334072ee5723d72fa418c45bfdd4b7deebeacdf2938662618c1cb "$release/tts-models/vits-piper-en_US-lessac-low.tar.bz2"
wait "$sdk_pid"
wait "$voice_pid"
(
 cd "$FLASH_SDK"
 tar xf "$sdk.tar.bz2" "$sdk/include" "$sdk/lib/libsherpa-onnx-c-api.dylib" "$sdk/lib/libonnxruntime.1.23.2.dylib"
 cp -R "$sdk/include/" include/
 for name in libsherpa-onnx-c-api.dylib libonnxruntime.1.23.2.dylib; do
   lipo -thin arm64 "$sdk/lib/$name" -output "lib/$name"
   codesign -fs - "lib/$name"
 done
 tar xf ryan.tar.bz2 vits-piper-en_US-ryan-low/{espeak-ng-data,tokens.txt,MODEL_CARD}
 tar xf vits-piper-en_US-lessac-low.tar.bz2 vits-piper-en_US-lessac-low/{tokens.txt,MODEL_CARD}
 mkdir -p speech
 cp -R vits-piper-en_US-ryan-low/espeak-ng-data speech/
 for voice in ryan lessac; do
   cp "vits-piper-en_US-$voice-low/tokens.txt" "speech/$voice.txt"
   cp "vits-piper-en_US-$voice-low/MODEL_CARD" "speech/$voice-card.txt"
 done
)
if [[ "${1:-}" == "sdk" ]]; then exit 0; fi
if [[ ! -x node_modules/.bin/tauri ]]; then npm ci --no-audit --no-fund; fi
node scripts/paths.mjs
cargo test --manifest-path engine/Cargo.toml --locked
if [[ "${1:-}" == "dev" ]]; then exec npm run tauri -- dev; fi
npm run tauri -- build --no-bundle
# Sign the complete release off to the side. Preserve the last verified
# bundle if a helper, dylib or the final signature fails.
release_dir=$(mktemp -d "$PWD/.sdk/verified.XXXXXX")
bundle="$release_dir/Flash.app/Contents"
mkdir -p "$bundle"/{MacOS,Resources,Frameworks}
cp "$FLASH_SDK/FlashASR" "$FLASH_SDK/FlashInput" "$FLASH_SDK/FlashVoice" "$bundle/MacOS/"
cp src-tauri/target/release/flash "$bundle/MacOS/Flash"
mkdir -p "$bundle/Resources/Licenses"
cp -R docs/licenses/* "$bundle/Resources/Licenses/"
cp -R "$FLASH_SDK/speech" "$bundle/Resources/"
cp src-tauri/icons/icon.icns "$bundle/Resources/"
cp node_modules/@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2 "$bundle/Resources/InstrumentSans.woff2"
cp -R "$FLASH_SDK/$nemo/share/licenses/nemo-speech" "$bundle/Resources/"
cp src-tauri/Info.plist "$bundle/Info.plist"
for kv in CFBundleExecutable:Flash CFBundleDisplayName:Flash CFBundleName:Flash CFBundleIdentifier:studio.flash.desktop CFBundlePackageType:APPL CFBundleShortVersionString:0.1.0 CFBundleVersion:1 LSMinimumSystemVersion:14.0 CFBundleIconFile:icon.icns; do
 /usr/libexec/PlistBuddy -c "Add :${kv%%:*} string ${kv#*:}" "$bundle/Info.plist"
done
for f in "$FLASH_SDK"/lib/*.dylib;do
 if [[ ! -L "$f" ]];then cp "$f" "$bundle/Frameworks/"; fi
done
identity="${FLASH_SIGN_IDENTITY:--}"
for f in "$bundle"/Frameworks/*.dylib;do codesign --force --sign "$identity" "$f";done
codesign --force --sign "$identity" "$bundle/MacOS/FlashASR"
codesign --force --sign "$identity" "$bundle/MacOS/FlashInput"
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
