# Flash release criteria on M1 with 8 GB

Targets supplied by the product owner. The extreme column is the goal. Missing evidence never passes. A latency gate needs all three nearest-rank quantiles (p50, p95, p99), with p95 at or below budget and at least 100 observations per profile for acceptance. This sample rule is a measurement convention, not a claim of statistical confidence. Count failures and timeouts. Report fresh process separately from first device boot, warm resident service and warm OS cache. Never flush the user's disk cache. Repeat with both speech models resident, the planner ready, one task and ten independent tasks. Hold audio, commands, hardware, display settings, grants, scoring and fault conditions fixed. Preserve raw event times.

|Metric|Initial|Extreme|
|---|---:|---:|
|Executable|5 MB|1 MB|
|App excluding models|20 MB|10 MB|
|Cold startup|200 ms|80 ms|
|Warm startup|80 ms|20 ms|
|Idle RAM excluding models|80 MB|30 MB|
|Idle CPU|0.5%|0.1%|
|Animation|60 FPS|120 FPS|
|Event dispatch|1 ms|100 µs|
|Microphone activation|20 ms|5 ms|
|VAD per frame|2 ms|0.5 ms|
|First ASR partial|200 ms|100 ms|
|Speech endpoint to final|200 ms|80 ms|
|Speakable text to first PCM|250 ms|100 ms|
|Interruption to silent output|50 ms|20 ms|
|Whisper WER|10%|<5%|
|Noise WER|15%|<5%|
|Capture|10 ms|3 ms|
|Frame difference|1 ms|0.1 ms|
|Cropped OCR|15 ms|5 ms|
|Accessibility lookup|10 ms|2 ms|
|Local grounding|100 ms|30 ms|
|Input dispatch|2 ms|0.5 ms|
|Post-action verification|30 ms|10 ms|
|Visual reaction|100 ms|50 ms|
|Cloud reasoning to first action|800 ms|300 ms|
|Local cancellation|20 ms|5 ms|
|Correct click targets|99%|99.99%|
|Intent accuracy|95%|99%|
|Complete tasks|90%|99%|
|Automatic recovery|90%|99%|
|Independent tasks|4|10|
|Agent dispatch|10 ms|1 ms|
|OSWorld 2.1 task|60 s|12 s|

Time launch from process start to usable interaction and report first valid mic frame separately. Measure ASR from annotated acoustic onset and offset. Include buffering and endpoint wait. Require click identity and observed effect, never just a successful input call. Measure visual reaction from the displayed stimulus to the first correct observed action. Keep prompts, screen state and user approvals paired. The supplied 178 ms and 120 s references imply 3.56× and 10× at the extreme thresholds. Only a paired run on matching tasks can establish a win.

Use independent checks and fault variants from USE-CASES.csv. The 500 rows are a catalog. A generated digit grammar test does not count as desktop coverage. Keep held-out speakers, real whispers, background sources, accents and devices separate from development fixtures. WER is total token edits divided by total reference tokens. Report exact matches as well. A voice-only pass cannot certify the desktop or overall accuracy.


## Additional throughput and accuracy gates

- Require at least 1,000 verified target clicks in a measured minute, including target changes and result checks. The average budget is 60 ms per successful cycle. Show misses, duplicate effects, failed sessions and confirmation mode. Report browser fixtures and actual desktop results separately.
- For six independent requests, verify all six intended outcomes within three seconds, including the slowest. Time the complete request separately from dispatch and synthetic worker startup.
- Evaluate low-volume speech separately from actual whispers. Report clean, whispered and noisy word error rates, exact commands and unsafe actions. A fault variant needs its own check.
- Relaunch with the microphone granted, denied, and revoked. Test a Bluetooth route change during speech. Never call a graph live until a nonempty frame arrives.
- Score every CSV row by its independent check. A successful parse, app launch request, provider response or synthetic receipt is insufficient.
