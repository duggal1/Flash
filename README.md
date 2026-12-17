<p align="center">
  <img src="public/logo.svg" alt="" width="84" height="84">
</p>
<h1 align="center">Flash</h1>
<p align="center"><strong>Use your Mac by voice.</strong><br>
Open apps, press buttons, dictate text and follow several tasks at once.</p>
<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="#how-it-works">Architecture</a> ·
  <a href="#performance">Performance</a> ·
  <a href="docs/reports/features.md">Feature status</a>
</p>

![Flash setup and selected voice controls](docs/art/preview.svg)

I built Flash for people who need to use a Mac without reaching for a mouse or keyboard.

- **“Open Gmail”** opens your inbox or the sign-in page.
- **“Show numbers”** labels controls. Say **“Press seven”** to choose one.
- **“Guide me”** lets Flash point and explain.
- **“Stop”** ends the work. **“Mute microphone”** closes the audio input.

## How it works

![Local speech recognition feeds a Rust task engine. Free-form requests go to Claude Code or Codex. Native macOS controls act and check the result. Phonon speaks replies locally.](docs/art/architecture.svg)

- **Local** — Speech recognition, spoken replies and common commands run on your Mac.
- **Remote** — Claude Code or Codex may receive transcripts, screenshots and saved context for complex requests.
- **Parallel** — Up to six tasks can plan at once. They share the mouse and keyboard.

> Flash is a development build. Nearby voices can trigger commands. Flash can run shell commands and send messages without another confirmation. Keep credentials out of requests and supervise sensitive work.

## Performance

![On an M1, the median time to dispatch Open Safari fell from 3.396 ms with a scripted planner to 0.263 ms with local routing.](docs/art/dispatch.svg)

For **“Open Safari”**, local routing cut median dispatch time from **3.396 ms to 0.263 ms** in a simulated desktop test. This isolates command routing and excludes speech recognition, network time and Safari startup.

In earlier desktop runs, a new request took **0.85–1.1 seconds** to reach its first action after speech. With four or five tasks running, steps took **2–4 seconds**. Those timings still need a fresh end-to-end comparison.

[Measurements and failures](docs/reports/failures.md) · [Browser checks](docs/reports/accessibility-plan.md) · [Regressions](docs/reports/regressions.md)

## Get started

Use an Apple Silicon Mac with macOS 14.2 or later, Xcode Command Line Tools, Rust and Node.js 22.12 or later. Sign in to Claude Code or Codex for free-form requests.

```sh
git clone https://github.com/duggal1/Flash.git
cd Flash
bash scripts/mac.sh
open Flash.app
```

First launch downloads about 1 GB of checksum-verified speech models. Follow setup to grant microphone, Accessibility and Screen Recording permissions. Try **“Open Safari”** first.

The development build is not notarized. Use `bash scripts/mac.sh dmg` for a disk image or set `FLASH_SIGN_IDENTITY` to sign with your own key.

<details>
<summary><strong>Development and headless tests</strong></summary>

| Source | Responsibility |
| --- | --- |
| [engine](engine) | Rust task loop, voice routing, planning and memory |
| [native](native) | macOS controls, floating pill, drawing and audio |
| [speech-worker](speech-worker) | Local voice synthesis |
| [src-tauri](src-tauri) | Desktop shell and Swift bridge |
| [ui](ui) | React setup and settings |

After the first build, run the checks from the repository root.

```sh
npm test && npm run build
cargo test --manifest-path engine/Cargo.toml --locked
FLASH_SDK="$PWD/.sdk/stream" cargo test --manifest-path engine/Cargo.toml --features native
```

Regenerate the illustrations with `uv run scripts/readme.py`. See the [test guide](tests/README.md), [codebase map](AGENTS.md) and [project documentation](docs/README.md).

</details>

[MIT license](LICENSE) · [Third-party notices](docs/licenses/THIRD-PARTY.md)
