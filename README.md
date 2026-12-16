# Flash • Voice edition

Apple Silicon Mac source build. No dashboard. The settings window starts hidden. Click the Flash face to toggle listening, the square to stop work or the gear for settings. Preview.html is an offline settings preview only.

## Build

Use macOS 14 or later, Xcode command line tools, current Rust and Node 22.12 or later. Sign in to Claude Code for reasoning. From this folder run

```sh
bash scripts/mac.sh
open Flash.app
```

The build defaults to ad hoc signing. Set `FLASH_SIGN_IDENTITY` to a code signing identity fingerprint to sign the app and its libraries with that key. Pass dmg to the script for a drag-install image. The local build is not notarized. The English speech build downloads about 1.01 GB of checksum-pinned weights outside the app. Nemotron 3.5 Q8 uses Metal. FastConformer can start listening on the CPU while Metal warms up and take over after a worker failure. Each decoder swap waits for an utterance boundary. The two Piper voices synthesize complete phrases as the reply arrives. The archived model files are left alone during upgrades. Check the voice model cards in the bundle before distribution, including the noncommercial restriction on the Ryan dataset. The default Claude model alias is haiku. Change it in settings if needed. A running CLI process does not verify your account.

## Optional standby

Run `Flash.app/Contents/MacOS/Flash --prewarm` in a separate process to keep speech workers resident before opening the app. It reserves memory until Flash exits. It does not start capture, a planner session, a window or an account request. Opening the same executable normally signals the dormant process to start the desktop. Use `Flash.app/Contents/MacOS/Flash --probe-standby` to check its private socket without starting the desktop. The socket accepts a one-byte probe or activation from the same executable. Each new standby still verifies the files before loading the workers. No login item is installed.

`Flash.app/Contents/MacOS/Flash --check-input` reports permission state and counts live callbacks for 1.5 seconds only when already authorized. It never asks for permission or forwards audio to recognition. Exit status 1 means the check did not establish continuous capture.

## First use

Use the microphone and app control rows in settings. Drag the installed app from the helper into Accessibility and enable it. Approve the macOS microphone prompt. The input stays open while commands are paused. Say “mute microphone” to close it, then use the Flash face to re-enable it. Disable Listen on launch to keep it closed on restart.

- Say “open Chrome, Notes, Safari, Calendar, Maps and Music” for independent launches. Dependencies and complex goals use the planner.
- Say “point to Save”, “focus the message box” or “click Export” for an exact label in the active window. A press still needs review. Similar labels are never guessed.
- Say “use the other voice”, “turn spoken replies off”, “turn spoken replies on”, “increase noise rejection” or “lower the microphone threshold”.
- Say “open Chrome”, “open GitHub”, “search YouTube for Buzz Knowledge”, “open Gmail” or “open X messages”.
- Say “show numbers”, then “focus number five”, “press number five” or “point to number five”. Use the number on the desired control. Review changes with “approve seven” or “reject seven” using the current review number. Never approve an unclear or truncated action. Scroll inside the card for the full preview. With just one pending review you can say “approve” or “reject” by itself.
- Say “start dictation” in an editable field, then “finish dictation”. Try “read selection”, “next field”, “scroll down”, “go back”, “press left” or “jump”. “Terminal draft git status” requests a reviewed line. Enter is a separate reviewed key.
- Select a trusted folder in settings. Try “spawn five Claude Code agents to rebuild the Mars homepage new task open Gmail new task open YouTube”. Say “show proposals” to inspect staged output. Agents can read project material and propose changes. They do not overwrite your project.
- Say “list tasks”, “stop task three”, “repeat task four”, “tell task four make it shorter”, “pause commands”, “resume listening” or “stop”. Stop keeps the microphone available. Use the square if speech is slow.

## Privacy and limits

Speech decoding is local. Unrecognized commands can send transcripts, recent replies, window labels and visible accessible text to Claude. Nearby speech can trigger commands. There is no speaker authentication. Use a headset, avoid secrets and test with disposable destinations. Project selection is not a filesystem sandbox. Proposals and the remembered project path live under ~/Library/Application Support/studio.flash.desktop/Models-v1. Settings can forget the folder.

See [measured results and gaps](docs/flash-status.md). This is a development build. macOS integration, physical input, real Claude, reliable game control and unattended multi-app completion remain unverified. The 500 cases are requirements. See PLAN.md, USE-CASES.csv, engineering.md and BENCHMARKS.md.
