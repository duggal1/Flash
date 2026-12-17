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

![Flash onboarding and the full settings window in Flash pink, illustrated from the 400 × 720 interface](docs/art/preview.svg)

## Why I built Flash

I built Flash for people who can’t reach for a mouse when a voice command gets stuck. Take a page with three **Reply** buttons. Which one did you mean?

Say **“Show numbers”**, then **“Press seven.”** Flash checks that the control is still in place and uncovered before pressing it. If the page has changed, you can ask for fresh numbers.

## Try it

| Say | What happens |
| --- | --- |
| “Open up Gmail” | Flash opens the link in Chrome when installed, then checks the page. |
| “Focus field Subject” | Flash looks for one exact match and checks that the field received focus. |
| “Guide me through this window” | Flash can point and explain while you stay in control. |
| “Draw a diagram on a whiteboard” | Flash draws shapes, labels and arrows on a native overlay. |
| “Stop” | Flash stops the work. Say “Mute microphone” to close the audio input. |

Each task has its own card. You can stop one task while the others continue. Flash can plan up to six at once. Actions that need the physical mouse or keyboard take turns.

## How it works

![Local speech recognition feeds a Rust task engine. Free-form requests go to Claude Code or Codex. Native macOS controls act and check the result. Phonon speaks replies locally.](docs/art/architecture.svg)

**On your Mac** · Nemotron transcribes speech, with FastConformer as a fallback. Rust handles commands like “Stop” and “Show numbers” locally. Swift can press controls through macOS Accessibility without moving the pointer. Apple Vision can read text when the control list is empty. Phonon speaks the reply.

**When a task needs planning** · For “Find the invoice in my inbox,” Flash can send the transcript, screen text, screenshots and saved context to Claude Code or Codex. Flash carries out each step on your Mac and checks the result.

Speech needs no realtime voice API. You can inspect your local memory and history files in **Settings → Memory**.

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
