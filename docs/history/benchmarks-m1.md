# M1 acceptance run

[Release criteria](acceptance-m1.md) · [Raw results](results/m1) · [Scoring](scripts/score-voice.mjs)

**Acceptance remains open.** Apple M1, 8,589,934,592 bytes RAM, arm64 release builds. Tests ran on a working machine with other processes and memory pressure. The table shows milliseconds as p50 / p95 / p99, using nearest rank. At n=3 both tail values are simply the worst observed run. No minimum sample requirement is waived.

|Component|n|Nemotron + Caramel|FastConformer 80 ms + Piper|
|---|---:|---:|---:|
|Recognizer open including verification|3|2804 / 2946 / 2946|1729 / 2029 / 2029|
|Both models open including parallel verification|3|8856 / 9926 / 9926|2190 / 2386 / 2386|
|First synthesis to first PCM|3|1525 / 2139 / 2139|130 / 266 / 266|
|Resident synthesis to first PCM|6|617 / 781 / 781|102 / 152 / 152|
|Decoder flush after explicit end|24|139 / 226 / 248|60 / 116 / 135|
|Input consumed before first partial|24 attempted|580 / 740 / 740|760 / 920 / 920 (21 partials)|

New process, existing files, OS caches uncontrolled. The original standalone Metal load measured 23,143 ms on the first trial and 261 and 257 ms on repeats. Paired runs used the warmed shader cache. Loading excludes AVAudioEngine, WebKit, initial inference and physical I/O. The isolated decoder consumes 20 ms frames faster than real time. A 320 ms lead was supplied to the candidate to match runtime context. Original runs had zero lead, and the extra original run with 320 ms had the same 6/8 exact and 3/33 word errors. Candidate isolated results had 6/8 exact and 5/33 errors. Stop produced only a final in all three candidate runs. The source endpoint detector waits for 250 ms of quiet, so even instantaneous decoding cannot meet 80 ms from last speech. A shorter wait needs separate pause and false-cut validation. No actions use partials.

**Real-time replay** used identical recordings, 400 ms leading silence and 600 ms trailing silence through the real Rust detector and dispatcher. The desktop was sealed, the provider disabled and voice playback off. Original 5/8 exact, candidate 6/8, both 4 word edits in 33 reference words. The original process hit a Metal assertion at teardown after logging the eight results. Candidate detected Stop, requested Safari, dispatched page down, typed into the fake host and rejected an expired review. It still misheard the milk instruction and “summarize”. The 480 ms alternative scored 5/8 with eight edits. This small development set is unsuitable for population accuracy estimates.

Verification remains mandatory on each open. The engine now uses ARM SHA-256 acceleration and much smaller artifacts. The first PCM callback follows synthesis of the current phrase. The application streams phrases, not individual neural audio frames. The benchmark overlaps local ASR and TTS with ten reserved worker threads parsing a command every 10 ms. It does not measure ten cloud sessions. The 1,000-run 512-sample VAD microbenchmark gave 1,125 / 1,167 / 1,167 ns. A synthetic stationary noise regression covers five sample rates. No recorded whisper or noise WER, live Bluetooth, cloud, desktop, visual reaction, real app cold startup or OSWorld pass is claimed.


## Phonon voice and six-task run, December 16, 2026

M1, 8 GB, warm caches, small samples. Not acceptance evidence.

|Measure|n|Result|
|---|---:|---|
|Voice ready in standby, signed app|3|269, 474, 614 ms|
|Same check on the final build, just after compiling|3|569, 705, 1468 ms|
|First audio after text|3|10.4 to 12.4 ms|
|Synthesis time / audio length|3|0.06 to 0.07|
|Preview request to first audio|1|19 ms|
|Stop to silence|1|3 ms|
|Six tasks from one sentence, live Claude, isolated pages|1|6 of 6, no approval prompts|
|Recorded commands matched exactly|8|6 of 8|
|Catalog requests dispatched, effects blocked|500|500. Zero desktop outcomes verified|

## Packaging and regressions

The ad hoc signature passed `codesign --verify --deep --strict --verbose=2 Flash.app`. The executable measured 6,748,368 bytes using `stat -f %z Flash.app/Contents/MacOS/Flash`. The bundle occupied 63,780 KiB using `du -sk Flash.app`. The previous installed executable was 9,132,208 bytes and its bundle occupied 194 MiB. The two bundled inference dylibs alone total 39,211,088 bytes, so the 10 MB target requires a different runtime build. External weights and tokens total 263,189,602 bytes.

A separate [packaging check](results/m1/bundle-check.jsonl) loaded the signed bundle's Frameworks and Resources with FLASH_SDK unset. Both models opened in 2,945 ms and all eight files decoded. This is a headless component test. The Mac app and physical audio devices were not launched. Both Piper voices produced finite PCM in the smoke test. The recognizer returned “hullo this is a test” and “hello this is a test” for the two voices.

[Before and after test output](results/m1/regression-results.txt) covers false listening, polite launches, spoken digit identity and stationary noise. The previous engine marked the mic live without samples and misparsed “two zero zero” as 20. There were 26 passing Rust tests including the model-dependent tests, and five passing Node tests. The 10,000 generated digit sequences are one property test.

## Reproduction

Run from Flash. WAV points at the local eight-file fixture folder with ref.txt and mono PCM16 16 kHz WAVs. The file digests are in results/m1/recordings.sha256. The recordings are external and the original scratch directory may expire. Use the original source backup and original SDK for the before run, copying the paired and replay examples into that engine. Use a separate target directory to prevent collisions. Original model files can coexist with the candidate.

```sh
export WAV=/private/tmp/claude-501/s/155526121752/scratchpad/wav
export FLASH_MODELS="$HOME/Library/Application Support/studio.flash.desktop/Models-v1"
export FLASH_SDK="$PWD/.sdk/stream"
export DYLD_LIBRARY_PATH="$FLASH_SDK/lib"
export FLASH_STOP_PCM=/tmp/flash-stop.pcm
cargo build --release --features native --examples --manifest-path engine/Cargo.toml --locked
for i in 1 2 3; do PAD=320 engine/target/release/examples/paired; done
engine/target/release/examples/replay
engine/target/release/examples/bench
cargo test --release --features native --manifest-path engine/Cargo.toml --locked -- --include-ignored
bash scripts/speech-smoke.sh
npm test
node scripts/score-voice.mjs
bash scripts/mac.sh
```

Original runs used the same paired executable source with PAD unset, the previous SDK at .sdk and the pre-change engine. The first separate model timing used the original voice_bench hash and ear stages. The new scorer reads saved traces and rejects missing or unmatched command IDs.

---

# Voice edition verification

Linux x86-64. The [Rust tests](results/tests.txt) include a simulated nine-worker fan-out, single-task cancellation, cancellation of the remaining eight workers, review replay rejection and a subsequent request. This measures fixture processes only. The [real recording](results/stop.txt) passed through Nemotron to Stop with a simulated desktop. The buffered CPU run took 7.05 seconds from injection, too slow for an emergency control. [Both model groups loaded](results/native-link.txt). The Mac app, live Claude, the 500 acceptance requests and comparative performance remain unverified.

[Node](results/node.txt) · [UI](results/ui.txt) · [Build](results/web.txt)

## Current Rust microbenchmarks

1,000 release samples each. Nanoseconds, excluding model latency and OS effects. [Raw data](results/micro.jsonl)

| Case | p50 | p95 |
|---|---:|---:|
| stop-parse | 70 | 80 |
| five-goal-parse | 2084 | 2394 |
| parser-1024-8byte | 4990 | 8336 |
| parser-8192-8byte | 37640 | 145262 |
| parser-32768-8byte | 154169 | 562615 |
| vad-512 | 982 | 1012 |

The following speech experiments are retained from the earlier build.

## Native speech experiments

Both groups were fetched in parallel from the pinned Hugging Face revisions. Original files were hashed. The Nemotron Q8 file and Caramel BF16 acoustic, vocoder and voice files matched published LFS digests. Tokenizer and config were hashed locally. No ready-made third-party INT8 file was assumed. The acoustic packer converted eligible dense layers to 8-bit affine groups and wrote 1,334,776,972 bytes. Source and derived weights stay outside the ZIP.

The first ASR startup failed on a zero chunk size. Setting the required positive field while retaining RNNT right context one enabled streaming. The first combined Linux executable crashed during GGUF parsing. NeMo and MLX exposed incompatible ELF symbols. The Linux build now pins NeMo's GGML dependency first and the combined test passed without a preload. macOS uses separate dynamic libraries and requires its own validation.

### Recognition

Five Freefall fixtures were converted to mono float32 at 16 kHz and pushed in 512-sample blocks through tests/asr.cpp. One observed run with OMP_NUM_THREADS=2 and passive waiting is below. Elapsed time includes the decoder's final flush, excluding load. The recordings were supplied faster than real time.

| Fixture | Duration s | Wall ms | Final result |
|---|---:|---:|---|
| en_stop | 0.525 | 6,298 | stop |
| en_open_type | 2.188 | 8,909 | open the notes fixture and tie pello |
| en_fast | 0.876 | 4,370 | No transcript |
| silence | 1.500 | 9,166 | No transcript |
| cough | 1.350 | 4,121 | No transcript |

The expected longer phrase ended with “type hello.” The substitution and fast-speech miss are material failures. No accuracy claim is justified. The [two-thread log](results/asr-threads2.txt) and [default run](results/asr-default.txt) show high variance during concurrent work. This was not a controlled thread-count comparison.

### Synthesis

The input to the female voice was “Hello, this is Flash.” The C++ speech test used the published tokenizer's IDs, seed 697, group-64 weight conversion, 48 kHz mono output, and the same neural inference implementation as the application. It bypassed the desktop audio device and live LLM.

- Model load and first conversion took 19.518 s.
- The first 15,360 non-silent samples arrived after 157.618 s of inference.
- Seven chunks yielded 99,840 samples or 2.08 s of audio. Total synthesis time was 1,059.983 s. Wall time divided by audio duration was about 509.6. The target is ≤0.8. The Linux CPU result misses the target by a large margin.
- [Listen to the generated audio](results/hello.wav). After WAV conversion and resampling, Nemotron returned “uh hello this is flash” in 6.990 s. The extra initial word is unresolved. One round trip cannot establish voice fidelity. [TTS log](results/tts.txt) and [recognition log](results/roundtrip.txt).

## Ambitions still unmeasured

| Requirement | Status |
|---|---|
| 100× faster than actual Skydive, 1,000× on selected Altitude stages | No paired data. [Comparison reader](scripts/compare.mjs) is provided |
| 9.99999/10 task accuracy | No held-out desktop trial corpus, real device receipts or defensible score |
| Smallest signed binary | No signed build comparison. The SDK Metal kernel library by itself exceeds 150 MB before compression. ZIP size only measures source and reports |
| Full-duplex voice during live generation | Phrase callbacks and synthetic streaming tested separately. No live audible overlap, echo or interruption result |
| Apple Silicon CPU/GPU, memory, battery and 120 Hz presentation | No device measurements |
| Browser, editor and terminal parity | No verified multiwindow or interactive terminal benchmark. Read-only code workers are separate CLI processes |

Run protocols and open release gates are in [engineering.md](engineering.md). Do not use the tiny samples above to estimate product scores.

## Startup comparison, 2026-12-16 evening

M1, 8 GiB, macOS 27.2. Three alternating pairs per metric, original 22:10 bundle first, no cache flush. Times in ms. Each column lists runs in order.

| Milestone | Original | Revised |
| --- | --- | --- |
| Launch request to on-screen pill | 3389 / 1402 / 3004 | 490 / 1334 / 1976 |
| Spawn to Piper ready | 2195 / 1211 / 1159 | 951 / 768 / 817 |
| Spawn to FastConformer ready | 1813 / 817 / 826 | 1016 / 834 / 957 |
| Spawn to Nemotron ready | 1332 / 853 / 831 | 1085 / 872 / 987 |
| Spawn to all three ready | 2195 / 1211 / 1159 | 1085 / 872 / 987 |

The launch test requested a fresh nonactivating instance via NSWorkspace and polled on-screen window metadata for that PID's 444 × 860 panel. It stopped the instance at detection. This measures visibility, not first successful click or command. The older first-sized-window metric includes auxiliary panels and is not comparable.

The separate headless test timed --prewarm through receipt of the last readiness event. Both voices must load, and the configured voice must synthesize. Two FlashVoice processes now share the work, one per voice. Their additional memory cost was not isolated. A separate scripts/check-prewarm.py run passed all three cohort and probe checks with internal all-ready times of 2270 / 1799 / 821 ms. Load and cache effects are substantial. Both ASR medians increased slightly in the paired sample.

Input remains unreliable. In three alternating --check-input pairs the original passed 0/3 and the revision 1/3 (1026 ms to first callback). Two additional pairs with 3 s gaps, revised first, passed 0/2 and 1/2 respectively for original and revised (843 ms on the successful revised run). Both reported authorized. No mic speedup established. Neither the 500 ms nor 100× goal passed.

## Settings and early pill presentation, 2026-12-16

Three runs per build on the same M1. Previous means the parallel Piper release immediately above. New means the release presenting the native pill between Tauri build and run. Times in ms. No cache purge. Concurrent development activity and varying system load limit precision.

| Metric | Previous | New | Median ratio |
| --- | --- | --- | --- |
| Fresh launch to visible pill | 2351 / 2178 / 2052 | 2052 / 883 / 1124 | 1.94× |
| Standby activation to visible pill | 1172 / 1377 / 262 | 559 / 196 / 171 | 5.97× |
| Spawn to all model events | 2671 / 1024 / 1730 | 2221 / 1179 / 1735 | 1.00× |

Fresh launch used the same NSWorkspace panel visibility check as above. Fresh and model runs alternated builds. Standby ran in separate batches, new first. The standby clock begins after all three readiness events, before spawning the signaling executable. New standby preparation alone took 2434 / 1901 / 1594 ms. Use the canonical case-sensitive spelling of the executable path (pwd -P). Three initial attempts with the lowercase project path failed the peer identity check. No peer checks were relaxed.

New --check-input passed 3/3, first callback 1149 / 729 / 759 ms, maximum gap under 14 ms. Earlier failures remain unresolved. No claim of sustained reliability, click latency, end-to-end command completion or 10× performance.
