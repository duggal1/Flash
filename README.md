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

## Personalize Flash

In **General → Theme**, choose Sky, Flash pink, Orange, Citrine, Jade, Blue, Iris or Graphite. The theme follows the cursor and floating controls. In **Voice**, select Juniper, Everly, Bryony, Zoey or Harper and press Preview. Speech runs locally after the voice files download.

Version 0.3 switches the previous pink and Zoey defaults to Sky and Juniper once. You can switch back at any time.

## How it works

![Local speech recognition feeds a Rust task engine. Free-form requests go to Claude Code or Codex. Native macOS controls act and check the result. Phonon speaks replies locally.](docs/art/architecture.svg)

- **Local** — [Nemotron 3.5 ASR Streaming 0.6B](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) recognition, Phonon voice synthesis, emergency controls and desktop actions run on your Mac.
- **Remote** — Codex GPT-6.1 Terra with Fast and low reasoning effort is the default for new installations. Two sessions rehearse in parallel using the signed-in account. Outside dictation and local stop controls, Flash sends requests and recent context to the selected planner. When Screen Recording is allowed, Flash starts observing the display during speech and encodes frames locally. The planner can receive the latest full frame and screen text at each decision. Other visible windows can appear in these frames. Close sensitive content before starting a task. Flash never switches planners on failure.
- **Parallel** — Up to six workers can plan at once, with an extra slot for spoken requests. They share the mouse and keyboard. Long scrolls yield to other tasks. A group waits for all its children before reporting the outcome.

> Flash is a development build. Nearby voices can trigger commands. Flash can run any shell command and send messages. Only the planner decides when to ask first, no code blocks it. Keep credentials out of requests and supervise sensitive work.

## Check a local build

Open **General → Code folder → Review** to use voice or text with a test preview. Ask Flash to check an invoice export, a saved preference or an unsent draft. Inspect the result for the exact build, revise a requirement and repeat saved checks. Review uses a separate planner session and a hidden Chrome instance. The project supplies a `flash.review.json` file.

[Try the three-build example and set up your own project](docs/review.md). The sample requires Chrome and Node 22 or newer. Use disposable data.

## Performance

### Browser benchmarks

Flash completed **279 of 300 tasks on the first attempt**. The suite starts with 50 everyday requests, then tests 50 business scenarios across five workflows. A multi-stage task might require choosing an eligible account, routing a signed document and reserving a private review slot. The test checks the records the browser saved and flags forbidden actions.

![First attempts. Fundamentals passed 48 of 50 with a 3.46 second median. Multi-stage tasks passed 231 of 250 with a 17.21 second median. Overall success was 93%, median completion 16.66 seconds and p95 26.58 seconds.](docs/art/benchmarks.svg)

The release engine used `gpt-6.1-terra` in hidden Chrome against local pages with simulated macOS accessibility controls. Timing starts at recognized text and includes failed tasks. The median first step took **2.60 seconds**. The longest gap between reported steps was **15.88 seconds**, almost entirely spent waiting for the planner. Live desktop and microphone performance remain unverified by this suite.

**Two tasks incorrectly reported success.** Flash selected a date range without refreshing a dashboard and revoked simulated licenses while preparing a proposal. No live accounts were affected.

The original reminder fixture lacked a privacy control. After adding one, all 50 reminder cases passed on rerun. Using those runs with the other 250 original results gives 287/300. The chart preserves the original score.

[Full report](docs/reports/acceptance-300.md) · [First attempts](docs/reports/acceptance-300-first.csv) · [Run the suite](tests/acceptance/README.md) · [Regenerate the SVG with Python](scripts/benchmarks.py)

### Voice response time

In two headless conversations with live Haiku and local Phonon, the first non-silent audio reached the test sink in **2.07–2.41 seconds** for the first question and **1.05–1.18 seconds** for the follow-up. These are [typed-input measurements](docs/reports/reaction.md#model-directed-conversation) on one Mac. Microphone and speaker latency are excluded.

In earlier desktop runs, a new request took **0.85–1.1 seconds** to reach its first action after speech. With four or five tasks running, steps took **2–4 seconds**. Those timings still need a fresh end-to-end comparison.

[Measurements and failures](docs/reports/failures.md) · [Browser checks](docs/reports/accessibility-plan.md) · [Regressions](docs/reports/regressions.md)

## Get started

Use an Apple Silicon Mac with macOS 14.2 or later, Xcode Command Line Tools, Rust and Node.js 22.12 or later. Sign in to Codex, or select Claude Code in Settings.

```sh
git clone https://github.com/duggal1/Flash.git
cd Flash
bash scripts/mac.sh
open Flash.app
```

First launch downloads about 807 MB of checksum-verified speech models. Follow setup to grant microphone, Accessibility and Screen Recording permissions. Try **“Open Safari”** first.

The development build is not notarized. Use `bash scripts/mac.sh dmg` for a disk image or set `FLASH_SIGN_IDENTITY` to sign with your own key.

### Opening a downloaded copy

A Flash.app built on your own Mac opens normally. A copy downloaded from someone else isn’t notarized, so macOS warns that it can’t check it for malicious software. To open it:

1. Drag **Flash** into **Applications**.
2. Open Flash. When macOS says it can’t be opened, choose **Done**.
3. Open **System Settings → Privacy & Security**, scroll to **Security**, choose **Open Anyway** next to Flash, then enter your password.

You only do this once. Or run `xattr -dr com.apple.quarantine /Applications/Flash.app` in Terminal instead of steps 2 and 3. If Flash runs from Downloads or its disk image, setup offers to move it into Applications and reopens it there. Approvals last only for a copy in Applications.

Setup then shows each privacy list it needs. Flash moves beside System Settings, and you turn Flash on in each list. If Flash isn’t in a list, drag the Flash tile from setup into it.

<details>
<summary><strong>Development and headless tests</strong></summary>

| Source | Responsibility |
| --- | --- |
| [site](site) | Flash landing page. Run `npm run site` to preview, or `npm run site:build` to build into `site/dist`. |
| [engine](engine) | Rust task loop, voice routing, planning and memory |
| [native](native) | macOS controls, floating pill and audio |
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
