# Where to remove the wait

## Evidence from Skydive

[OpenAI's technical overview](https://openai.com/index/meet-skydive/) attributes the gain to continuous desktop video during actions, streamed audio tokens, inference work and the control software. Its reported 17× and 26× are comparisons with earlier ChatGPT computer use on a seeing-to-clicking task. Its separate OSWorld 2.1 measurement is roughly two minutes against eleven. Neither is a target latency for a completed spoken request.

The [Terra system card, section 10](https://deploymentsafety.openai.com/gpt-6-1-terra/introducing-skydive) describes two levels of synchronous safeguards. [Skydive controls](https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows) distinguish model speed from action speed. The public material does not specify their frame cadence, model topology, dispatch protocol or a supported way to use that live harness inside Flash.

## Implementation hypotheses

- Keep the existing [Codex app-server](https://developers.openai.com/codex/app-server/) connections. Request gpt-6.1-terra, low effort, Fast service. Count startup, rehearsal and provider waits separately. A process being alive alone does not prove a warm inference connection.
- Overlap a browser launch and planner warmup. Use one headless process and [fresh contexts](https://playwright.dev/docs/browser-contexts) for each run. Keep test data isolated on the server too. Run independent checks concurrently. Report evidence as soon as it is independently verified.
- Give the planner a short capability inventory with stable identifiers. Send no page scripts, screens, personal history, raw downloads or answer key. A complete, validated decision precedes any browser action. Do not ask an extra model to classify an intent.
- In ordinary desktop mode, spend waits on state changes or a measured absence of change. Keep stale-target checks and explicit service backoff. Do not trade an apparent speedup for extra sends, a weaker test or fewer supported actions.

## Experiments

Use separate synthetic homes, a disabled Rex and the repository's simulated shell. Compare the same desktop cases on the same machine before and after. Report first text, first action and end times, plus missing samples. Record warm and cold application runs for review. Cold begins with a fresh worker and planner process, with no rehearsal. Warm starts after a real model response and browser readiness. Neither flushes provider-side caches. Keep failed runs and handoffs. Measure synthetic input separately from local speech and physical audio. No claims about competitors without matched runs.
