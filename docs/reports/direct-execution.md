# Direct execution

Flash runs standalone local commands on its resident worker. A failed dispatch or missing verification ends the original card with an error. Flash does not repeat that action through a planner. Requests outside local routing still use the selected planner.

Settings offers Claude Code and Codex. Legacy Auto preferences migrate to Claude. Claude errors during warmup, task execution and code review propagate to the caller. A failed request is never reissued through Codex. The comparisons against Auto in [round three](round-three.md) describe the earlier implementation.

Microphone capture requires VoiceProcessingIO. If it cannot start, Flash reports the failure and leaves capture off. Speaker-only output remains available. Device recovery retries the same protected input path. A device that only supports raw capture cannot be used.

## Regression coverage

- `engine/tests/direct.rs` runs isolated CLI fixtures that return quota errors and record any provider switches. The host then rejects an open command and checks the error and task ID.
- `tests/ui.py` loads legacy Auto preferences, checks both remaining planner options and verifies persistence after reload.
- `tests/contracts.test.mjs` rejects a raw HAL capture path. This is a source check. It cannot verify an actual audio device.
