# Flash planner verification

December 16, 2026 · Apple Silicon Mac · local development build

The 78 MB app passed strict recursive signature verification. The signed binary ran the sealed catalog dispatcher. Subscription checks ran the Rust engine with desktop access disabled.

| Check | Observed result |
|---|---|
| Live rejection | Claude reported the weekly limit. Auto switched to signed-in GPT-6.1 Terra. |
| Background probes | Claude rejected in 2.22 and 2.28 s. Terra returned in 4.17 and 4.34 s. No probe speech or task events. |
| First answer after probes | Both arithmetic responses were correct. First text arrived in 3.91 and 3.40 s. |
| Terra grounding | Correct unique target. Asked for clarification on duplicate buttons in a synthetic window. |
| CLI fixtures | One retry on quota, sticky selection, manual overrides, no retry on partial or malformed output. |
| Rust and Node | 44 standard native-feature tests and 7 Node tests passed. Optional subscription and model tests are separate. |
| Local speech | 6/8 exact normalized transcripts. Misheard “approve” and “type hello world”. A first-command test timed out under load and passed in isolation. Decoder recovery, linked speech, Stop PCM and reconnect tests passed. |
| Headless Chromium | Eight isolated destinations, six simultaneous tabs over five runs (median 231 ms), settings persistence, onboarding, focus rejection, checkbox state, stale and duplicate controls and no repeated unconfirmed press passed. Tests used offline pages and a test adapter. |
| Signed dispatcher | All 500 requests returned. Median dispatch 14 µs, p95 20 µs. Desktop effects were blocked. Zero full desktop outcomes verified by this run. |

Speech downloads remain about 1 GB. Screenshot input, physical game controls and end-to-end account operations remain unverified. The 9/10 release target remains open.
