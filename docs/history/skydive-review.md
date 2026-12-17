# Skydive observations and Flash requirements

**Verified review method**. Both MP4s are in the Downloads folder under Flash References. Mars indexed the full files including sound. I reviewed contiguous audio windows and sampled the visuals using frame overviews and timeline events. No claim of hand-checking each frame. An edited demonstration can show a behavior without establishing its frequency, internal implementation, safety or latency. No reference artwork, interface or source code was imported into Flash.

## [Introducing Skydive](https://www.youtube.com/watch?v=suIHOhNhgao)

Mars indexed 41,754 frames over 23 minutes 13 seconds. Approximate chapter boundaries below.

|Time|Observed or described in the video|Independent Flash test to earn equivalent behavior|
|---|---|---|
|00:00–02:29|Introduction, turning on listening and briefly displaying and dismissing an annotation|Report live capture only after samples arrive. Check a move, a mute and a route loss.|
|02:30–03:23|Explicit moves in 2048 become delegated play, then the user changes pace|Switch from single step to autonomous work. Interrupt without queuing another move.|
|03:24–04:54|Choose the right contact, draft and revise a message, change formatting and confirm before sending|Separate drafting from sending. Recheck recipient, content and attachments after every correction.|
|04:55–06:20|Conversation becomes a diagram as people speak. Presenters describe interleaved audio, vision and reasoning.|Separate background talk from commands. Keep the evolving diagram linked to the right window.|
|06:21–07:10|Find a person wearing sunglasses in a local video, refine a miss, then pause|Compare candidate frames with the goal and verify the final paused frame.|
|07:11–07:51|Label the two participants, maintain a score and condition a photo on a game outcome|Track identities through motion, count an event once, drop a trigger when the view changes.|
|07:52–10:56|Build and revise a clock in Illustrator, use suggested changes, adjust the hands|Check geometry, persist the chosen constraints through revisions, verify saved output.|
|10:57–12:32|Accessibility motivation and the burden of manual interaction|Exercise hands-free control and recover without relying on keyboard shortcuts.|
|12:33–14:15|Soft, interrupted speech directs video editing. Move to 15:50, cut, adjust zoom, saturation, exposure and audio, undo one change, export and inspect.|Score number recognition and pause handling. Verify that undo preserves earlier edits.|
|14:16–16:48|Personal consequences of accessible computer control|Measure task success for real speakers and devices. Fast clean synthesis is insufficient evidence.|
|16:49–20:15|Discussion of safety evaluation, review, privacy and retention|Treat these as presenter claims. Independently audit what Flash sends to the provider.|
|20:16–22:00|Moving-target reaction and longer desktop task comparisons|Measure distinct workloads. Compare matching start and finish events and include failures.|
|22:01–23:13|Availability and wrap-up|Exclude release claims from runtime measurements.|

## [Meet Skydive](https://www.youtube.com/watch?v=PTuBIC_1tmc)

Mars indexed 3,351 frames over 2 minutes 20 seconds. The audio includes commands, music, finger snaps and action sounds.

|Time|Observed request|Independent Flash test|
|---|---|---|
|00:00–00:18|Read the calendar, inspect a creative review and move a meeting to tomorrow|Preserve the meeting identity and verify the new time.|
|00:18–00:43|Extract recipe ingredients, request an online order and start a playlist|Overlap independent media and list work. Require review for spending.|
|00:44–01:04|Prioritize mail, open a particular message, follow a link and expand a hiking map|Keep the same thread and treat linked content as untrusted data.|
|01:04–01:19|Show terrain and elevation, continue scrolling, compare the route and chart, attach a screenshot|Bind the region and attachment to the requested map.|
|01:19–01:34|Propose a longer hike, then use a finger snap as a send cue|A sound alone is unsafe authority. Reconfirm the exact recipient and draft.|
|01:34–01:54|Revise shader colors, movement and a two-by-two sphere arrangement|Carry edits forward, verify the render and keep unrelated work running.|
|01:54–02:08|Record three seconds, attach to a different email reply, then another snap|Verify duration, file and intended reply independently.|
|02:08–02:20|Add and enlarge a logo, then outro|Resolve the latest object without changing other layers.|

## Comparison boundaries

**Inferred engineering targets.** A 50 ms reaction is 3.56× faster than the supplied 178 ms reference. A 100× target on that workload means 1.78 ms. A 100× reduction from 120 seconds means 1.2 seconds. Ratios of bounded accuracy scores can mislead. Report correct outcomes, error counts and relative error reduction on matched tasks. Neither video provides a matched Flash benchmark. See [OpenAI's overview](https://openai.com/index/meet-skydive/) and the [M1 criteria](acceptance-m1.md).
