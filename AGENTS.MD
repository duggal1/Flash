# AGENTS.md — Flash codebase map & agent instructions

> Generated 2026-12-16 from a 7-agent exploration (5 code/docs readers + 2 measurement
> agents run against the existing built binary). Keep this file current when architecture changes.
> On this case-insensitive filesystem `AGENTS.md` and the old `AGENTS.MD` stub are the same file.

## Read first (in this order)

`engineering.md` → `PLAN.md` → `BENCHMARKS.md` → `DELUSIONAL.md` → `USE-CASES.csv` → this file.
Then `README.md` and `docs/acceptance-m1.md`.

Trust hierarchy when docs conflict: **measured evidence in `BENCHMARKS.md` (top M1 section) and
code > `engineering.md`/`README.md` prose > historical docs** (`docs/previous-engineering.md`,
`docs/engineering-brief.md`, retained Linux-era half of `BENCHMARKS.md`). Historical docs are
provenance only — their models, numbers, and phase gates are superseded (see §11).

## 1. What Flash is

**Flash (Voice edition)** is a voice-first, hands-free computer-use agent for macOS on Apple
Silicon: a floating pill, local speech recognition, a closed local command grammar for common
actions, a Claude Code planner for everything else, accessibility-tree grounding with mandatory
human review for mutations, local Piper text-to-speech replies, and optional parallel Claude Code
project agents whose edits are staged as reviewable proposals (never written to the project).

- Product surface: click the pill face to toggle listening, square to stop, gear for settings.
  The Tauri settings window starts hidden; conversation UI is the native Swift pill, not React.
- Target floor: Apple M1 / 8 GB (see `docs/acceptance-m1.md`). macOS 14+, arm64 only.
- Bundle identity: `studio.flash.desktop`. Models live outside the app in
  `~/Library/Application Support/studio.flash.desktop/Models-v1` (~1.005 GB pinned downloads,
  4.4 GB on disk on the dev machine including caches/other artifacts).

### Honest status (do not overclaim)

- `BENCHMARKS.md`: **"Acceptance remains open."**
- `README.md`: *"This is a development build. macOS integration, physical input, real Claude,
  reliable game control and unattended multi-app completion remain unverified. The 500 cases are
  requirements."*
- `USE-CASES.csv`: **500/500 rows `Mac result = Unverified`** (`Desktop verified=False` ×500 in
  `docs/results/acceptance/use-case-audit.csv`; routing was exercised, desktop completion was not).
- Measured evidence covers component latencies on one M1/8 GB at tiny n (n=3–24), an 8-command
  ASR fixture, headless bundle checks, and isolated Chromium/route-only audits. No whisper/noise
  population WER, live Bluetooth, cloud, desktop, visual-reaction, real-app cold-start, or OSWorld
  pass is claimed anywhere.
- Known doc gap: `README.md` links `docs/flash-status.md`, which **does not exist**.

### Hard product rules (from `PLAN.md` / `engineering.md` / code — never violate)

1. After permission prompts the person can keep hands off the keyboard; recognition starts
   locally as soon as authorized + warm. No hidden capture, no simulated approvals, no synthetic
   completion.
2. Three capture states stay distinct: actively capturing / commands paused (input physically
   open) / micclosed ("mute microphone" physically closes; re-enable requires the pill face).
3. Stop, pause, resume, settings, status, dictation-escape live **outside** the LLM.
   Synthesized speech never confirms an effect.
4. Never approve an unclear/truncated action; similar labels are never guessed; a dispatched
   action is not a completed task; an opened URL proves nothing about the destination task.
5. Project-folder selection is **not** a sandbox; code agents only write staged proposals.
6. No speaker authentication — nearby speech can trigger commands. Avoid secrets; use a headset.

## 2. Architecture at a glance

```
Mic (AVAudioEngine, voice processing, Swift Audio.swift)
  └─ ObjC++ AVAudioSinkNode → InputQueue (32768-float SPSC ring, native/Input.mm)
       └─ flash_sample() ──► Rust: Runtime::audio()            [src-tauri/src/main.rs]
             ├─ Detector (endpointing, speech.rs) ──► partial/transcript events
             ├─ Recognition ──► resident helper subprocesses (native-endian framed PCM):
             │     FlashASR   (nemotron.cpp,   NeMo Speech, Metal)   [primary]
             │     FlashInput (listen.cpp,    sherpa-onnx FastConformer) [bootstrap/fallback]
             └─ hear_captured() ──► commands::parse() closed grammar (engine/src/commands.rs)
                   ├─ local: stop/mute/pause/dictation/settings/numbers/labels/keys/launches…
                   └─ free-form ──► Claude planner Session (engine/src/planner.rs)
                         │  S/D/A line protocol → ONE validated Action, review gate, Permit
                         └─► Host::native(JSON) ──► flash_call() ──► Swift Desktop.handle
                               ├─ scene/apply: Accessibility snapshot + fail-closed revalidation
                               ├─ direct: web allowlist / launch / type / terminal / key
                               └─ event: pill cards, beacon cursor, number badges
TTS: planner deltas ──► Phrases chunker ──► FlashVoice helper (voice_worker.cpp, Piper)
     ──► pcm() ──► flash_play() (≤3 queued buffers) ──► Audio.play() on the capture engine
Code mode: Claude (Read/Glob/Grep, plan mode) ──► one unified diff
     ──► proposals::save() ──► <root>/Proposals/<id>/ {review.txt, changes.patch, preview/}
```

Ownership split: **Rust engine** = dispatch, planning, gating, supervision (portable, no macOS
deps). **Tauri shell** (`src-tauri/src/main.rs`) = owns `Runtime`, implements the `Host` trait,
CLI modes, single-instance lock. **Swift/ObjC++** (`native/`) = all AppKit UI, AX tree
query/act, app/URL opening, audio graph, global hotkeys. **React** (`ui/`) = only the
setup wizard + settings window. Cross-language FFI is JSON strings one way
(`flash_call`/`flash_release`/`flash_play`) and C callbacks the other (`native/Callbacks.h`);
symbols match by name only — rename on one side breaks the link.

## 3. Repository map

| Path | What it is |
|---|---|
| `engine/` | Rust crate `flash-engine` (portable core + native helpers build). §4 |
| `src-tauri/` | Tauri 2 shell: `src/main.rs`, `src/prewarm.rs`, `build.rs`, `tauri.conf.json`, `Info.plist`, `capabilities/main.json`. §5 |
| `native/` | Swift (`Bridge/Display/FloatView/Audio/Glass/Shapes.swift`) + ObjC++ (`Input.mm`, `InputQueue.hpp`, `Callbacks.h`) + C++ worker sources (`nemotron.cpp`, `listen.cpp`, `speak.cpp`, `voice_worker.cpp`, `decoder.hpp`). §5 |
| `ui/` | React 19 + TS frontend: `main.tsx` (entire app), `Words.tsx` (animated word text), `style.css`. §6 |
| `public/` | Source assets copied verbatim by Vite: `logo.svg`, `cursor.png`, `cursor-2x.png`, `cursor.svg`, `cursors.json` (last two unused by TS/CSS; consumed by `scripts/paths.mjs` codegen) |
| `scripts/` | `mac.sh` build/packaging; `paths.mjs` codegen; `preview.mjs`; check/score harnesses. §8 |
| `tests/` | Node contract tests, Python browser harnesses, Swift/C++ manual harnesses. §8 |
| `docs/` | Engineering history, M1 acceptance criteria, Skydive review, licenses, `review/` (reference-tree inventory), `results/` (227 evidence files). §11 |
| Root docs | `README.md` (user/build), `PLAN.md`, `engineering.md`, `BENCHMARKS.md`, `DELUSIONAL.md`, `HANDOFF.md`, `USE-CASES.csv`, `SHA256SUMS` (**stale** — see §12) |
| Generated/ignored | `.sdk/` (FLASH_SDK + tarballs + test corpus, ~754 MB `stream/`), `dist/` (Vite out), `Flash.app/` (78 MB signed bundle), `engine/target/`, `src-tauri/target/`, `node_modules/`. `Flash.dmg` is the `mac.sh dmg` output and is **not** gitignored; `src-tauri/gen/` also not ignored |

Git state at time of writing: repo root is the **parent** dir (`/Users/harshitduggal/side-projects`);
branch `master` has **zero commits** and the whole `Flash/` directory is untracked. Nothing is
"checked in" yet; `.gitignore` statements above are intent. There is no CI.

## 4. Rust engine (`engine/`, crate `flash-engine` 0.1.0, edition 2021, rust ≥1.85)

Deps are only `serde`/`serde_json`/`sha2`. Concurrency is `std::thread` + `mpsc` + atomics.
Feature `native = []` gates `runtime`+`voice` modules, `commands::launches()`, and six examples.
Errors are `Result<T, String>` throughout. Self-description (`engine/src/lib.rs:1`): *"Portable
parts of Flash. Desktop authority lives behind a separate bridge."*

### 4.1 Per-file

| File | Responsibility / key items |
|---|---|
| `src/lib.rs` (230 LOC) | Core types: `Target`, `Scene` (`ticket` is `#[serde(skip_serializing)]` — never leak to planner), `Action` (tagged `op`: `Batch/Focus/Point/Press/Insert/Scroll/Open/Tile/Wait/Finish/Ask`), `Mode{Route,Chat,Guide,Control,Code}`, `Request::validate()`, `Action::preview()` gating, `Permit` (single-use, 45 s expiry, rechecks stop at commit), `Jobs` (≤16 live workers) |
| `src/runtime.rs` (792) | `trait Host{emit, native, pcm}`; `Runtime` — task ledger (40 rows), planner loop `run`, ear/speaker threads in `setup_voice`, audio ingest (512-sample frames, 1024-deep channel; full ⇒ generation bump invalidates queue). Path-includes `batch.rs`, `supervisor.rs`, `recognition.rs`, `capture.rs`, `grounding.rs` |
| `src/supervisor.rs` (576) | Shared voice/text dispatcher `hear_captured`; review protocol (`review`/`decide`/`approve`); direct/numbered/terminal scheduling; voice anti-replay tests |
| `src/commands.rs` (718) | Closed local grammar `parse(text, dictating, paused) -> Command`; `expand()` batch limits (1–10 tasks, Σagents ≤15); `split()`; `number()` (digits + English words); `WEB` (17 aliases), `APPS` (15); native-only `launches()` deterministic multi-launch extraction |
| `src/planner.rs` (247) | Tool-free Claude CLI transport (`locate()`: `~/.local/bin/claude`, `/opt/homebrew/bin`, `/usr/local/bin`); strict `S`/`D`/`A` line protocol (`Stream`, 64 kB cap, exactly one `A` JSON action, invalid ⇒ nothing executes); `Session` consumed by `plan()` (90 s timeout, 300 s code); `RULES` prompt declares prior answers/labels untrusted data |
| `src/proposals.rs` (183) | Staged text-only proposals under `<root>/Proposals/<nanos>-<id>/`; `materialize()` rejects >16 files, dot-components, backslashes/colons, non-whitelisted extensions (js/ts/css/html/md/rs/py/swift/…), symlinks, renames, stale context; `save()` always writes `review.txt`+`changes.patch` |
| `src/speech.rs` (144) | `Detector` endpointing (adaptive floor, broadband-whiteness test; onset ~42 ms voiced, end 250 ms quiet or 45 s max; threshold `3.8 − 2.25·sensitivity`) + `Phrases` TTS chunker (speak complete phrases only) |
| `src/recognition.rs` (233) | Dual-decoder manager: races Nemotron (primary) vs FastConformer (bootstrap) loaders in parallel; late primary installed only at utterance boundaries; primary death mid-utterance discards the utterance (never executes suffix), latches to FastConformer until next boundary; noisy-tail finish = tail non-final + 160 ms silent step |
| `src/capture.rs` (75) | Heartbeat monitor: 320 ms live / 1200 ms dead deadlines, reconnect ≤3× via host `mic{on}`, then error + `set_capture(false)` |
| `src/grounding.rs` (123) | Exact-label controls without planner: normalized exact match, unique id, role whitelist per kind (`point_label` any, `activate_label` buttons/links/checks, `focus_label` text fields), requires `complete==true` scene |
| `src/batch.rs` (235) | Route-batch coordinator: `D`-row dependencies (backwards edges only, validated), per-app lanes serialize same-app Guide/Control groups, jobs reserved atomically (≤16), `launch_group` for deterministic launches |
| `src/assets.rs` (141) | Model install/verify under `<root>/<role>/`: exact size + streaming SHA-256, symlinks rejected, curl download to `.part` with resume (`--continue-at -`), atomic rename, percent notify. `listen`→`nemotron.json`, `speak`→`models.json`, bootstrap FastConformer = `models.json` listen role |
| `src/metal.rs` (165) | Resident helper client: length-prefixed native-endian framing (ASR `[len,rate,op]`+f32 PCM, op 0 data/1 end/2 reset; TTS `[len,male,text]`, replies ≤1600 f32 samples, non-finite ⇒ error) |
| `src/voice.rs` (74) | `Ear` (FlashASR/Nemotron, `fast()`=FlashInput/FastConformer) and `Voice` (FlashVoice; resources from `$exe/../Resources/speech` else runtime `$FLASH_SDK/speech`) facades |
| `build.rs` (46) | With `native` + `FLASH_SDK`: compiles `FlashASR`/`FlashVoice`/`FlashInput` from `../native/*.cpp` (`clang++ -std=c++20 -O3`, rpath `@executable_path/../Frameworks`) into `$FLASH_SDK/`. Without `FLASH_SDK` it **panics** — use `scripts/mac.sh` |
| `models.json` / `nemotron.json` | SHA-256-pinned downloads: FastConformer int8 set (263 MB total with 2 Piper voices) + Nemotron 3.5 ASR streaming 0.6B Q8 GGUF (742,090,464 B). ≈1.005 GB total |

### 4.2 Dispatch precedence (order is load-bearing — `commands::parse`)

Wake-prefix strip → exact stop/mute/wake/pause/dictation-end (**before** the pause gate) →
paused ⇒ ignore → dictating ⇒ literal text → polite-prefix normalization (open/launch only) →
exact local phrases (settings, numbers, proposals, status, voice prefs, bare approve/reject) →
numbered forms (`stop task N`, `approve N`, `press number N`; unparseable ⇒ ignore) →
`terminal draft …`, `type …`/`dictate …` literal, `tell task N …` → multi-goal markers
(` new task `, `and/then/also/while/,`) ⇒ free-form to planner (never locally pieced) →
`point to/click/focus <label>` exact-label local (guards: ≤88 chars, no ordinals/conditionals) →
known-site `web`, guarded app `launch`, `search <site> for …` → shortcut whitelist (scroll,
tabs, keys…) → mode prefixes (`ask…`, `guide me…`, `control…`, `review project…`,
`spawn <1..8> claude code agents…`) → fallback `Free(text)` to planner.

### 4.3 Safety invariants (all fail-closed)

- **Review gate:** every desktop mutation except `Point` needs a `Permit` + spoken review
  ("Review number N. Say approve or reject…", 45 s expiry, single-use). Voice approval cannot
  consume a review created after the utterance started (capture-time check incl. pre-roll);
  bare approve/reject requires exactly one pending review. Review numbers share the job-id serial.
- **Action preview:** mutations only in `Control` mode (+ `Point` in `Guide`); targeted actions
  need a non-empty scene ticket; duplicate ids or duplicate role+label ⇒ rejected; `Insert`
  ≤8000 B no NUL; `Scroll` |1–10|.
- **Unconfirmed ≠ repeat:** unverified Press/Open sets `unresolved`, never auto-repeats;
  `Wait` >6 ⇒ error; duplicate preview ⇒ blocked; 32-step continuations re-review.
- **Echo/anti-replay:** TTS playback <700 ms before utterance ⇒ only Stop/Hush/Mute/Pause pass.
  `hush()` bumps speech epoch (kills queued speech) — distinct from `stop()`.
- **Planner:** exactly one `A` action; `D` rows route-only, pre-`A`, backwards edges;
  code mode gets Read/Glob/Grep in plan mode, cwd = trusted project, one diff out.
- Threading: one `lease` lock serializes all desktop mutations; `dispatch` makes job
  reservation atomic vs stop; direct-action channel depth 32, speaker channel 24, audio 1024.
- `Scene.ticket` never serializes to the planner. Caps that silently truncate: ledger 40 rows,
  reply accumulation 16 kB, run-loop history ~12 observations, follow-up context = last 3
  Route/Chat replies ≤1400 chars each.

### 4.4 Public API consumed by Tauri

`Runtime::new(Arc<dyn Host>, root)`; lifecycle `warm/configure/settings/restore/forget/choose/
proposals`; voice `start_voice("listen"|"speak")/microphone/toggle/audio/hear/resume_after_grant`;
tasks `submit(Request)->Vec<u64>/approve/hush/stop(Option<u64>)`. Event kinds emitted:
`begin/status/delta/receipt/end/error/review/dismiss/audio` per task, plus global
`mic/level/partial/transcript/notice/dictating/paused/project/claude/capture/prepared/
recognizer/listen/speak/voice_setting` (id 0). Root layout: `<root>/listen`, `<root>/speak`,
`<root>/trusted-folder`, `<root>/Proposals/`.

Env vars: `FLASH_SDK` (build-time **and** compile-time-baked via `env!` in `metal.rs` **and**
runtime for speech resources — two mechanisms, one name), `FLASH_MODELS`/`FLASH_STOP_PCM`
(examples/tests only; the library never reads them), `WAV`/`PAD`/`REPLAY_PROFILE` (examples),
`HOME` (planner locate; sealed tests/examples remove it).

## 5. Tauri shell + native macOS (`src-tauri/`, `native/`)

### 5.1 Wiring

- Rust→Swift: one JSON-in/JSON-out C function. `call(Value)` → `flash_call(CString)` → parse
  `strdup`'d JSON; top-level `"failure"` ⇒ `Err`; null ⇒ `"Native bridge failed"`.
  Swift `@_cdecl("flash_call"|"flash_release"|"flash_play")` in `native/Bridge.swift`.
  **Unhandled Swift cmds fall through to `return true`** — a typo'd command silently succeeds.
- Swift→Rust: 8 `#[no_mangle]` callbacks (`native/Callbacks.h`): `flash_open`, `flash_close`,
  `flash_toggle`, `flash_stop`, `flash_cancel(id)`, `flash_answer(grant,allow)`,
  `flash_mic_allowed`, `flash_sample(p,n,rate)` (guarded non-null, n≤65536). Note header says
  `intptr_t`, Rust says `usize` — same on arm64 LP64, keep in sync by hand.
- `src-tauri/build.rs` order: compile `native/Input.mm` (ObjC++, `-fobjc-arc`) → `Input.o`
  linked raw; `swiftc` static lib `libFlashMac.a` from `Display Glass FloatView Bridge Audio
  Shapes.swift` (exact order, `-import-objc-header Callbacks.h`); link frameworks AppKit/
  AVFoundation/CoreAudio/CoreGraphics/ApplicationServices/QuartzCore/Foundation; `tauri_build`
  **last**. `rerun-if-changed=../native` — any edit under `native/` (even unbuilt `.cpp`)
  rebuilds everything. Target floor `arm64-apple-macosx14.0` everywhere.

### 5.2 Tauri commands (registered in `main.rs`; all return `Result`, `state()` errors "Still launching" until boot)

| Command | Args → effect |
|---|---|
| `boot` | `model` → first call restores runtime, starts pill ("Preparing voice"), replays buffered transfers, notifies `BOOT`; every call `warm(model)`, returns `{access, mic}` permissions |
| `say` | `text` → `Runtime.hear` |
| `submit` | `Request` → `Vec<u64>` task ids |
| `approve` | `grant, allow` → `Runtime.approve` |
| `stop` | `id: Option<u64>` → `Runtime.stop` |
| `microphone` | `on: bool` → engine mic toggle (**name collision**: `setup_action("microphone")` opens the Settings pane instead) |
| `settings` | `male, sensitivity, spoken, color, motion, model, personality, autostart` → configure + engine settings + Swift `appearance` |
| `setup_action` | `name` ∈ `forget/proposals/close/quit/hush` handled in Rust; `permissions/access/reveal/microphone` forwarded to Swift verbatim; else error |
| `choose` | → `String` project path (engine `Runtime.choose` → host `choose` → Swift `NSOpenPanel`) |

Events to frontend: `"flash"` (raw engine `{id,kind,value}` **except** kinds
`delta|partial|level|transcript|status` and `prepared`, which never cross to WebKit) and
`"visibility"` (bool). While dormant (prewarm), `capture` events block on `BOOT` then drop;
not-ready `listen`/`speak` events are buffered and replayed at `boot`.

### 5.3 CLI modes (strict order in `main()`)

1. `FLASH_HEADLESS_CASES=1` env → sealed acceptance harness (cases.rs `#[path]`-included),
   no runtime/Tauri. Used by `scripts/check-cases.py`, `tests/six_tabs.py`.
2. `--check-input` → PROBE counters (samples counted, never retained), Swift `check_input`,
   prints merged JSON, exit 1 unless ≥2 callbacks, span ≥950 ms, max_gap ≤320 ms, no failure.
   Never prompts, never forwards audio to recognition.
3. `--probe-standby` → 1-byte (`?`/`+` → `!`) socket probe (§5.4). No lock taken.
4. `--prewarm` → dormant: flock `.owner` (0600, held for life), bind `.wake` socket, create
   Runtime, `start_voice(listen+speak)`, block — **no WebKit, window, mic, or planner**.
5. Normal launch → same lock/runtime/voice start, then Tauri. Verifies
   `app_local_data_dir()/Models-v1` equals the hardcoded root
   `$HOME/Library/Application Support/studio.flash.desktop/Models-v1` (in `prewarm.rs`),
   else errors. Close button hides the window (never quits); quit is `setup_action("quit")`.

### 5.4 Standby security

`.owner` advisory `flock` (also serializes model conversion). `.wake` unix socket, mode 0600,
500 ms timeouts; peer verified by `getpeereid` uid == euid, `LOCAL_PEERPID` > 0, and
`proc_pidpath` byte-equal to `current_exe`. A normal (non-dormant) first instance never binds
`.wake`, so waking it fails and logs "Flash is already running". Second `--prewarm` wakes the
first and exits. No user commands or audio ever cross the socket.

### 5.5 Swift layer per file

| File | Responsibility |
|---|---|
| `Bridge.swift` (403) | FFI entry + `Desktop` router; AX snapshot/apply/direct engine; web/launch destinations; global hotkey monitors (Esc→stop, Cmd+Opt+F→settings; any input/app-switch bumps generation, hides beacon+numbers) |
| `Display.swift` (742) | `Beacon` animated cursor (300×300 non-activating panel, arced flight, mist dissolve); `Liquid`/`Fluid` spring rendering (stiffness 230/190); `FloatModel` card state machine (max 6 cards, done expire 12 s); `Capsule` pill panel 444×860 (starts `ignoresMouseEvents`, glass-only hit-testing via `aim()`); `AccessHelper` Accessibility guide (docks beside Settings window info; drag disabled on macOS ≥27.3); `NumberHints` badges (29×21 px, original scene ids, auto-clear 25 s) |
| `FloatView.swift` (314) | Pill+card drawing; real invisible `NSButton` hit controls; face=mic toggle, gear (hover only)=settings, square (while running)=stop; review cards show Approve/Reject beads; card heights 104/166/212 |
| `Audio.swift` (96) | One `AVAudioEngine` per mic session (rebuilt fresh — stale Bluetooth formats); voice-processing input → ObjC++ sink; 16 kHz mono playback on same engine; `play()` queues ≤3 buffers (further `flash_play` returns false = dropped chunk); generation token invalidates stale completions |
| `Glass.swift` (66) | Synthetic frosted edge-light (`GlassLight.paint`: mask + separable box blur). **Never reads screen pixels** — there is no screenshot code anywhere in the Swift slice |
| `Shapes.swift` (103) | `cursorPath` Béziers (arrow/point/open/closed) + `flashSVG` lightning-face string. **Generated**: `scripts/paths.mjs` rewrites this tracked file from `public/cursors.json`+`public/logo.svg` on every build |
| `Input.mm`/`InputQueue.hpp` | `AVAudioSinkNode` + 32768-float SPSC ring; overflow/oversize/invalid buffer permanently closes the route ("A gap invalidates the route"); delivery on serial QoS queue, teardown on main thread |

Grounding discipline (fail-closed): scene BFS capped 96 nodes/0.55 s, role whitelist,
`safe()` excludes secure/protected/disabled/hidden; snapshots are one-shot UUID tickets,
TTL 140 s, max 32. Apply revalidates generation, age, app liveness, window identity
(`CFEqual` + title + bounds), label/role/bounds, then acts and verifies by readback.
`insert` only into a field empty at snapshot and still empty. `type` excludes Terminal/iTerm2
and requires a length-0 caret; `terminal` requires a ≤45 s focus token and never sends Enter.
Web destinations are a fixed HTTPS allowlist; values ≤1024 chars.

Config: single 400×500 hidden transparent window (`visible:false`, `center:true`,
titleBar Overlay, min=max size), CSP locked to `self`+ipc, `macOSPrivateApi:true`,
`minimumSystemVersion 14.0`, no `signingIdentity`, no entitlements file anywhere.
`capabilities/main.json` grants only window show/focus/drag + event listen/unlisten.
`Info.plist` carries only the mic usage string; bundle id/version/min-version are injected
by `scripts/mac.sh` at packaging. TCC grants key off bundle identity + signature, so changing
signing identity can reset mic/Accessibility prompts.

## 6. Frontend (`ui/`, React 19 + TS + Vite 7, no router/state-lib/CSS framework)

Entry: `index.html` → `/ui/main.tsx`. **No `vite.config.*`** — Vite defaults (root `index.html`,
`public/` verbatim, `dist/` out). `tsconfig` includes only `ui/`, strict, `jsx: react-jsx`.
No `StrictMode`. `Preview.html` is a generated single-file offline snapshot
(`node scripts/preview.mjs` inlines `dist/`; cursor CSS still points at `/cursor.png` so the
custom cursor silently falls back under `file://`).

The entire frontend is one `App` component with two branches switched by `step`
(`step >= 0` = setup wizard, `step === -1` = settings) in one window. **The pill, cards,
review beads, proposals view, and number overlays are not in TS at all** — they are the Swift
`FloatView`. Do not look for face/square/gear in `ui/` (zero hits).

- **Setup** (`main.tsx:106-151`): 168×168 liquid "drop" (logo, or switch preview on step 2;
  `.tide` download fill while models load), animated `Words` heading/line, steps
  0 Talk → 1 mic Allow → 2 Accessibility Open Settings → 3 "Say Open Safari" heard-test → Done
  (`flash.ready=true`, closes to pill). Auto-advances 800 ms after each grant. `?step=`,
  `?allowed`, `?loading` URL params drive preview mode only (ignored when Tauri).
- **Settings** (`main.tsx:169-232`): toggles Listen-on-launch + Speak-replies, Female/Male
  segmented voice, Sensitivity slider (0–100, default 70, pointer-capture drag, arrow keys
  ±1, Shift ±10), Microphone/App-control permission rows, Code folder Choose/Change,
  footer error + Quit. Fixed-but-sent with no UI: `color #fa428d`, `motion 1`, `model haiku`,
  `personality` (comment: *"Settings with no control in the window stay fixed"*). A 48px
  `.drag` overlay (`data-tauri-drag-region`) sits at the top; `.glass` pads below it.
- `Words.tsx` (47 LOC): imperative DOM word animations (removed words lift out & blur;
  `prefers-reduced-motion` ⇒ instant swap). Used only in setup.
- `style.css` (118 LOC): plain global CSS; CSS variables light/dark; `.glass` is a near-opaque
  tinted slab — **no `backdrop-filter`** despite the name; no width breakpoints (fixed-size
  window by design); `prefers-reduced-motion/transparency/contrast` handled.

Frontend↔Rust contract (exhaustive): invokes `settings{...fixed,...prefs}` (init + 130 ms
debounced on change, also writes `localStorage['flash.voice']`), `boot{model}` → `Access`,
`setup_action{name}` (`permissions` polled every 700 ms setup / 2200 ms settings while visible;
`microphone`/`access`/`close`/`quit`), direct `microphone{on:true}` (setup only — distinct
path from `setup_action 'microphone'`), `choose` → path string. Listens: `'flash'`
(`{id,kind,value}`; kinds `begin/listen/mic/voice_setting/project/error` — note `voice_setting`
handles `spoken/male/sensitivity` but **not** `autostart`; `'error'` with truthy `id` is dropped)
and `'visibility'` (bool, gates polling). In browser/preview, `go()` makes every native call a
silent no-op; only local state + `localStorage` work. `project` is never persisted locally.

## 7. Measured baseline — 2026-12-16 evening (existing binary, no rebuild)

Binary `Flash.app/Contents/MacOS/Flash`: **6,838,176 bytes**, mtime 2026-12-16 22:10 +0530,
`codesign --verify --deep --strict` OK. Machine: Apple M1, 8 GiB, macOS 27.2 (26B123), models
pre-downloaded (4.4 GB). **Caveats that apply to every number below:** load average 4–7 at batch
start, spiking to ~19–22 during warm-up runs (parallel agents on this 8 GiB box); n=5 launch
class / n=3 warm-up / n=27 probes; "cold" = first batch after ≥3 s quiet — **no cache purge**,
so dyld/page/Metal caches were already warm. Treat as under-load working figures, not idle-machine
or true cold-cache numbers. Raw records:
`/private/var/folders/…/T/opencode/flash-baseline-open/{results.jsonl,summary.txt}` and
`…/flash-baseline-warm/{measure_warm.py,results.json}` (outside the repo; regenerate, don't trust forever).

### 7.1 Binary open (normal launch, SIGTERM exit; ms, median [min–max])

| Metric | Cold (n=5) | Warm (n=5) |
|---|---:|---:|
| spawn → main process alive (kill0 ≈ exec return) | 1.83 [1.43–10.97] | 2.00 [1.51–2.93] |
| spawn → all helpers present (FlashASR/Voice/Input) | 833 [791–1611] | 975 [673–1310] |
| spawn → first CG window (0×0 placeholder, layer 0) | 851 [573–3707] | 1224 [530–2267] |
| spawn → first sized window (any layer; may be aux beacon/guide) | 2116 [1186–4802] (n=4) | 2294 [1309–3308] |
| SIGTERM → main exit | 100 [76–109] | 87 [73–113] |
| SIGTERM → whole group gone | 624 [76–670] | 230 [104–773] |

No clear cold/warm separation (medians overlap; warm nominally slower). The first CG window is
a 0×0 hidden Tauri window — neither "first CG" nor "first sized" is proven to be the moment the
main desktop becomes visible; first-sized is often an auxiliary window (376×360 guide or
300×300 beacon). Poll granularity: ps ~25–76 ms, CGWindowList ~50–123 ms.

### 7.2 Standby activation (`--prewarm`, then normal launch signals it)

- Prewarm → helpers all present: median 1583 ms [1251–1634] (n=5).
- Launcher process exits in ~14 ms; activation → first CG window median 1163 ms
  [941–1904]; → first sized window median 2031 ms [1662–3126]. **Standby pre-warms models; it
  does not skip Tauri/WebKit/window startup.**
- No window exists while dormant (verified every cycle).

### 7.3 Model warm-up (`--prewarm`; ms from exec, binary-reported `prewarmed` in parens)

| Run | Nemotron | FastConformer | Piper | Cohort complete | First probe success | All-ready (max) |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 3788 (3560) | 3192 (2961) | 3640 (3410) | 2152 | 417 | 3788 |
| 2 | 1410 (1394) | 1832 (1816) | 2409 (2393) | 789 | 148 | 2409 |
| 3 | 1656 (1645) | 1611 (1594) | 1935 (1923) | 747 | 14 | 1935 |
| **Median** | **1656** | **1832** | **2409** | **789** | **148** | **2409** |

Piper ready last in all runs. **Probe-success ≠ ready:** the `.wake` socket binds before
workers load (median first success 148 ms, range 14–417 ms). Cohort-complete also precedes
readiness. Run 1 was not a cold-cache measurement (sibling launched the binary <1 min earlier).

### 7.4 Probe latency (`--probe-standby`, incl. process exec)

Pooled n=27: median **8.4–9.9 ms**, min ~7.2–8.0, max 82.9 (first sample per standby is
consistently elevated 38–83 ms; samples 2–9 are ~8–12 ms).

### 7.5 Mic input check (`--check-input`, already-authorized, never prompts)

3/3 trials exit 0: `{"accessibility":true,"callbacks":136–140,"microphone":3,…}`,
span ≈1.44–1.48 s (the intended 1.5 s), max gap ≤14 ms. `first_ms` (750 / 2289 / 787) is the
binary's internal probe clock — a proxy for time-to-first-callback, not exec-based.
`microphone:3` + callbacks-only-when-authorized ⇒ **inference: 3 = authorized**.
This measures input-line liveness only — **not** speech-recognition latency.

### 7.6 Memory at idle (1 s after window)

`footprint` physical totals (Flash/ASR/Voice/Input): pilot 877 MB (32/325/277/243),
cold-1 958, warm-1 1015, standby-active 787. FlashASR stable ~320–370 MB; Voice/Input volatile.
**RSS is unreliable here** (pressure/compressor: e.g. Voice RSS 4.9 MB despite loaded models);
standby `ps` RSS totals 601–740 MiB across snapshots decayed under pressure. Prefer `footprint`.

### 7.7 Historical benchmark context (`BENCHMARKS.md`, M1 acceptance run — trust over §7 where they conflict on method)

Recognizer open incl. verification: Nemotron+Caramel 2804 ms vs FastConformer+Piper candidate
1729 ms (n=3). First synthesis→first PCM: 1525 vs 130 ms. Decoder flush after explicit end:
139 vs 60 ms (n=24). 8-command/33-word fixture: original 6/8 exact (3 word errors), candidate
6/8 (5 errors); realtime replay 5/8 vs 6/8 — *"unsuitable for population accuracy estimates"*.
Packaging: executable 6,748,368 B (older build), two inference dylibs alone 39,211,088 B forced
abandoning the 10 MB target; endpoint detector's 250 ms quiet wait alone exceeds the 80 ms
aspiration. Newer acceptance summaries: isolated Chromium DOM-label test 3,597/3,597 in 60 s
(≈3,596/min — DOM labels + automated approvals, **not** live desktop); six-tabs p50 246 ms (n=5).

## 8. Build, test, verify — exact commands

Prereqs: macOS 14+, Apple Silicon, Xcode CLT (`xcrun`), current Rust, Node ≥22.12.
Builds mutate a tracked file: `scripts/mac.sh` runs `node scripts/paths.mjs` which regenerates
`native/Shapes.swift` from `public/cursors.json` + `public/logo.svg` before compiling.

```sh
cd /Users/harshitduggal/side-projects/Flash

bash scripts/mac.sh            # full release build → Flash.app (ad-hoc signing default)
bash scripts/mac.sh sdk        # SDK only (checksummed NeMo/sherpa/Piper data → .sdk/stream)
bash scripts/mac.sh dev        # tauri dev (after portable-test gate)
bash scripts/mac.sh dmg        # + Flash.dmg in repo root
FLASH_SIGN_IDENTITY=<fingerprint> bash scripts/mac.sh   # signed instead of ad-hoc "-"
open Flash.app
```

`mac.sh` pipeline: Darwin/arm64 + tool checks → checksum-pinned SDK downloads into
`.sdk/stream` (NeMo Speech 0.3.1 Metal, sherpa-onnx 1.12.23, Piper voice data; fail-closed
`shasum -c`, lipo-thinned + ad-hoc resigned) → `npm ci` if needed → `paths.mjs` codegen →
`cargo test --manifest-path engine/Cargo.toml --locked` (portable gate) →
`tauri build --no-bundle` → hand-assembled bundle (main binary + 3 helpers + dylibs +
licenses + speech resources + font + Info.plist keys via PlistBuddy) → sign dylibs/helpers/
bundle → `codesign --verify --deep --strict` → atomic `renamex_np` swap preserving the previous
verified bundle under `.sdk/verified.*`. Speech **weights** (~1 GB) are not fetched by mac.sh;
they download at runtime per `engine/models.json`+`nemotron.json` pins. Build is **not notarized**.

Portable/CI-shaped checks (fast, no hardware):

```sh
npm test                                        # node --test tests/*.test.mjs (bridge + contracts)
npm run build                                   # tsc --noEmit (ui/ only) + vite build → dist/
node scripts/preview.mjs && python3 tests/ui.py # needs Playwright Chromium ($CHROMIUM); 400×500 checks
cargo test --manifest-path engine/Cargo.toml --locked          # portable Rust suite (37 integration + 10 unit)
```

Native Rust suite (needs `mac.sh sdk` first; simulated Host — no desktop/mic):

```sh
FLASH_SDK="$PWD/.sdk/stream" cargo test --manifest-path engine/Cargo.toml --locked --features native
# Ignored, real-models tests (need FLASH_MODELS=<Models-v1> + FLASH_STOP_PCM mono f32le 16k "stop"):
FLASH_SDK="$PWD/.sdk/stream" FLASH_MODELS=~/Library/Application\ Support/studio.flash.desktop/Models-v1 \
  cargo test --manifest-path engine/Cargo.toml --locked --features native --test linked -- --ignored --nocapture
# same shape: --test live_input / early_mic / reconnect
```

Post-build headless verification against the built bundle:

```sh
python3 scripts/check-prewarm.py     # 3× --prewarm + probe-standby; cohort == {Flash,FlashASR,FlashVoice,FlashInput}
FLASH_SDK="$PWD/.sdk/stream" cargo build --release --features native --manifest-path engine/Cargo.toml \
  --example cases --example target_driver
python3 scripts/check-cases.py final-cases.jsonl          # 500 CSV rows → dispatch_us stats (writes docs/results/acceptance/)
python3 tests/case_destinations.py final-cases.jsonl      # cases 121–128 in isolated browsers
python3 tests/six_tabs.py                                 # 6-tab dispatcher, asserts max <3000 ms
node tests/click-rate.mjs 500 --frames                    # or scripts/click-minute.mjs (≥1000/min assert)
./scripts/speech-smoke.sh                                 # TTS→ASR round-trip (tests/{tts,asr}.cpp + native/*.cpp)
python3 scripts/acceptance-summary.py                     # final gate; only with full evidence set; writes use-case-audit.csv
shasum -a 256 -c docs/results/acceptance/corpus.sha256     # fixture pin (from repo root)
clang++ -std=c++20 -O2 tests/input_queue.cpp -o /tmp/flash-input-queue && /tmp/flash-input-queue
```

Manual/no-runner tests: `tests/FloatTests.swift` (compile with `swiftc` + native Swift sources;
stubs Rust callbacks, draws offscreen) — no documented command exists. `scripts/compare.mjs`
is the paired-benchmark library (fail-closed validation; p95 needs n≥100, p99 n≥500).

Test coverage map: portable Rust (`commands` 10, `contracts` 17, `wire` 1 + src unit tests) runs
anywhere (wire needs a fake `claude` in `$HOME/.local/bin` — sealed tests mutate `HOME`, one per
binary by design); native Rust (`parallel` 3, `supervisor` 1, `voice_controls` 1) needs SDK +
simulated host; ignored tests need real models/PCM. Node tests are source-contract greps only
(no runtime behavior; they also pin `models.json` = 6 artifacts, HF 40-hex revs, 64-hex sha256).
Python harnesses intercept all navigation / block effects (never real destinations).
**Not covered by automation:** physical mic/Bluetooth behavior, live-desktop AX actions,
live Claude account — those need manual runs on the Mac.

Engine examples (`cargo run --release --features native --example <name>`, most need
`FLASH_MODELS`): `voice_bench` (hash/ear/piper stage timings), `paired` (ASR+TTS parallel over
WAV corpus), `replay` (real Runtime, sealed host, realtime PCM; `REPLAY_PROFILE=clean|low|noise`),
`endpoint_probe` (flush-delay sweep), `five_goals` (synthetic TTS→ASR→parse), `cases`
(headless 500-case dispatcher printing `verified:false`), `target_driver` (stdin/stdout isolated
grounding driver for click-rate), `bench` (portable micro-bench).

## 9. Voice surface (what users say — `README.md` §First use, `commands.rs`)

- Launch/search by voice: "open Chrome/Notes/Safari/Calendar/Maps/Music", "open GitHub",
  "search YouTube for …", "open Gmail/X messages"; multi-destination in one utterance fans
  out deterministically (2–10) without the planner.
- Grounding: "point to Save", "focus the message box", "click Export" (exact label only);
  "show numbers" then "focus/press/point to number five"; review via "approve seven"/
  "reject seven" (bare approve/reject only with exactly one pending review).
- Dictation: "start dictation" in an editable field … "finish dictation"; "read selection",
  "next field", "scroll down", "press left", "jump"; "type …" literal; "terminal draft …"
  is a reviewed line (Enter is a separate reviewed key).
- Control/meta: "mute microphone", "pause commands", "resume listening", "stop",
  "stop task three", "repeat task four", "tell task four …", "list tasks",
  "use the other voice", "turn spoken replies off/on", "increase noise rejection",
  "lower the microphone threshold", "show proposals".
- Code agents: "spawn five Claude Code agents to rebuild the Mars homepage new task open Gmail
  new task open YouTube" — read-only review, staged proposals only.

## 10. Working rules for agents (from `DELUSIONAL.md` — project culture, binding)

1. **Be delusional in ambition, ruthless about reality.** Try 3 fundamentally different
   approaches before calling a blocker; report 80% as 80%.
2. **Measure or shut up.** Baseline/profile/ceiling before optimizing; report before/after with
   exact command, hardware, variance. Label every claim **verified / inferred / guess**.
3. **Preserve every feature.** Never delete features or degrade UX to hit a number; no silent
   tradeoffs.
4. **Zero shortcuts.** Never weaken assertions, skip tests, hardcode outputs, or fake
   benchmarks. An honest failure beats a fake pass.
5. **Kill the bug class.** Regression test failing before/passing after; name the invariant;
   prefer property tests (cf. the 10,000-sequence digit property test).
6. **Be relentlessly agentic** on reversible in-scope choices; stop only before
   destructive/public-API/spending acts.
7. **Prove everything.** Try to break your own work. `HANDOFF.md` standing rules: never count a
   dispatched action as a completed task; preserve user data; avoid real sends/purchases/deletions.

Acceptance results workflow: most harnesses print JSONL to stdout and the operator redirects
into `docs/results/acceptance/`; only `check-cases.py` and `acceptance-summary.py` write files
directly. Fixture corpora are pinned external to the repo (`.sdk/test-speech/`, verify via
`corpus.sha256` / `m1/recordings.sha256`).

## 11. Docs inventory — current vs historical

| Doc | Status |
|---|---|
| `README.md` | **Current** user/build doc. Links missing `docs/flash-status.md` (gap). |
| `PLAN.md` ("Flash 0.2 • Voice first") | **Current** product contract + 6-step delivery order + five-goal acceptance session + perf gates. No checkboxes — implemented-vs-verified must be read from `engineering.md`/`BENCHMARKS.md`. Closing rule: *"The 500-case catalog is a set of requirements, never a pass count."* |
| `engineering.md` ("Voice runtime") | **Current & superseding.** 6-point runtime description. Line 3: previous engineering + original briefs are historical only. |
| `BENCHMARKS.md` | **Current top (M1) section; second half retained Linux/Caramel-era experiments** (labelled "retained from the earlier build"). n=3 ⇒ p95=p99=worst run. Caramel RTF ≈510 disaster belongs to history, not this build. |
| `DELUSIONAL.md` | **Current** working manifesto (§10 above). Not a spec. |
| `HANDOFF.md` | **Current.** Continue on M1/8 GB; verified-narrowly list; routing-only caveat for the 500; next steps = full Rust suite, mic/AX grants, Bluetooth/interruption/spoken five-goal validation through the installed binary. |
| `USE-CASES.csv` | **Current as requirements.** 500 rows = 25 domains × 20; columns `Case,Domain,Spoken request,Independent check,Fault variant,Mac result`; all `Unverified`. Executed mapping is `docs/results/acceptance/use-case-audit.csv` (routing only). |
| `docs/acceptance-m1.md` | **Current criteria = owner-supplied aspirations** ("Initial" vs "Extreme" columns, e.g. executable 5 MB→1 MB, cold startup 200→80 ms, ≥1000 verified clicks/min). Rules: ≥100 obs/profile for a latency gate, failures count, *"Missing evidence never passes."* No row is claimed met. |
| `docs/skydive-review.md` | Current intent reference (Skydive video teardown → inferred targets). Inference only, no matched benchmark. |
| `docs/THIRD-PARTY.md` + `docs/licenses/` | **Current distribution constraints** (§12). |
| `docs/engineering-brief.md` | **Historical/superseded.** Original brief (7 reference trees, Caramel-INT8 plan, 9.99999/10 + 100×/1000× targets, Haiku→Terra reasoning order). Intent/provenance only. |
| `docs/previous-engineering.md` | **Historical** (0.1 preview: Caramel-only, 3.13 GB artifacts, P0–P2 gates, 2,995,731-trial math). |
| `docs/review/decisions.md` + CSVs | Historical-provenance inventory of 7 donor trees (1,661 files) + 7 fail-closed design decisions (still-useful rationale). Static readings, not executed donors. |
| `docs/results/**` (227 files) | Evidence base: `acceptance/` (200, current M1) + `m1/` (15) + top-level (12, Linux-era historical). Summary files that matter: `acceptance/summary.txt`, `scores.txt`, `runtime-scores.jsonl`, `use-case-audit.csv`, `protocol.txt`, `m1/regression-results.txt`. |

## 12. Gotchas & distribution blockers

- **`SHA256SUMS` (repo root) is stale**: 39 mismatches + 4 listed files deleted
  (`ui/Art.tsx`, `ui/ModelRow.tsx`, `ui/glass.js`, `ui/pixels.js`); ~270 present files unlisted.
  No script generates it. Regenerate before gating on it; use `corpus.sha256` instead meanwhile.
- **No weights ship in the app.** Nemotron (HF, pinned rev `ea30d66…`, OpenMDW terms per brief) and
  FastConformer/Piper (`engine/models.json` pins) download at runtime. Archived model files are
  left alone on upgrade.
- **Piper Ryan voice is a distribution blocker**: check both voice model cards in the bundle
  (`docs/licenses/` + `$FLASH_SDK/speech/*-card.txt`) — the Ryan dataset carries a
  **noncommercial restriction**. Do not distribute commercially until cleared.
- **Claude is not bundled** (independent install + user account required; default alias `haiku`;
  a running CLI process does not verify the account). Before publishing: dependency license
  audit over `package-lock.json` + both `Cargo.lock`s, Apple signing review; build is ad-hoc
  signed and **not notarized**. Caramel notices (`docs/licenses/Caramel-*.txt`, Apache-2.0,
  credit Cloudy) must be preserved if that retired port is ever reused; Instrument Sans is SIL OFL 1.1.
- **`FLASH_SDK` triple role** (build-time compile, compile-time `env!` bake-in, runtime resource
  lookup) — changing SDK path requires a rebuild. Helpers must sit beside the executable as
  `FlashASR`/`FlashInput`/`FlashVoice`; dev/test binaries (name not ending `Flash`) fall back
  to the baked SDK path, the real app does not.
- **First voice start downloads eagerly**: `listen` pulls Nemotron (742 MB) + FastConformer
  (~136 MB) in parallel; `speak` pulls both Piper voices (~126 MB). Don't start voice roles in
  tests without pre-seeded models.
- **Signing is entirely outside Tauri** (`tauri build --no-bundle` + hand assembly in `mac.sh`);
  no entitlements, no `--options runtime`. Identity changes reset TCC prompts.
- **Threading hazards:** Swift `Desktop.handle` is mostly `main.sync` from arbitrary threads
  (`event` is deliberately async); Rust `flash_sample` runs on the audio delivery thread —
  it must stay allocation/JSON/model-free (ring push copies into a preallocated buffer).
- **`microphone` name collision** (engine toggle vs Settings-pane opener) — keep straight.
- **Build mutates source:** `paths.mjs` rewrites tracked `native/Shapes.swift` every build.
- **`stop` is overloaded:** `stop(None)` = stop-all + hush + clear numbers + end dictation +
  pill hide; `stop(Some(id))` mutes one task. Grammar must check Stop/Mute/Wake/Pause before
  the pause gate. `hush()` ≠ `stop()`.
- **`Session::plan` consumes the session;** warm spares hide spawn latency for non-code only.
  Code `prompt()` indexes an 8-entry focus array — agent counts >8 would panic (validation caps at 8).
- **`metal.rs` transmutes `&[f32]` to bytes** for the wire — framing is native-endian by contract.

## 13. Quick orientation for common tasks

| Task | Where to start |
|---|---|
| Change a spoken phrase / local control | `engine/src/commands.rs` (`parse` precedence §4.2) + `engine/src/supervisor.rs` dispatch + tests in `engine/tests/commands.rs` |
| Change planner behavior | `engine/src/planner.rs` (`RULES`, `Stream` protocol, timeouts) — protocol errors must stay fail-closed |
| Change review/grounding safety | `engine/src/lib.rs` (`preview`/`Permit`), `supervisor.rs` review protocol, `grounding.rs`, Swift revalidation in `native/Bridge.swift` |
| Change pill/cards/beacon UI | `native/Display.swift` + `FloatView.swift`; logic tests in `tests/FloatTests.swift` (manual compile) |
| Change settings window | `ui/main.tsx` + Rust command surface in `src-tauri/src/main.rs` — both sides of every invoke |
| Change models/pins | `engine/models.json` / `nemotron.json` + `assets.rs`; `tests/contracts.test.mjs` pins the format (exactly 6 entries, 40-hex rev, 64-hex sha) |
| Change packaging/signing | `scripts/mac.sh` (Tauri bundle config is intentionally minimal) |
| Run full verification | §8 command ladder; record JSONL into `docs/results/acceptance/`; finish with `scripts/acceptance-summary.py` when the full evidence set exists |
