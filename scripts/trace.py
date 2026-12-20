#!/usr/bin/env python3
"""Reads one Flash recording (Settings > Record everything, or FLASH_TRACE=FOLDER).

  trace.py                 the newest recording: what went wrong first, then every task as a timeline
  trace.py FOLDER          that recording
  trace.py FOLDER TASK     one task in full: every message to the planner, its thinking, its whole reply,
                           each line's result and every call to the Mac
  trace.py FOLDER --raw    every event as it was written
  trace.py --stats         every recording together: how fast Flash answers, where the time goes, what
                           fails, which calls are slow, tokens and the load on the Mac
  trace.py FOLDER --stats  the same for one recording

A recording folder holds events.jsonl (one clock, ms since start), pictures/ (what the planner saw),
person.wav (the microphone), flash.wav (Flash's voice, 24 kHz), mac.wav (what the Mac played, when
Flash may hear it), planner-errors.txt and panic.txt after a crash. An empty room is kept as silence.
engine/tests/replay.rs plays person.wav back through hearing.
"""
import json, os, sys
from collections import Counter, defaultdict

HOME = os.path.expanduser("~/Library/Application Support/studio.flash.desktop/Models-v1/recordings")


def newest():
    names = sorted(n for n in os.listdir(HOME) if os.path.isdir(os.path.join(HOME, n))) if os.path.isdir(HOME) else []
    if not names: sys.exit(f"No recordings in {HOME}. Turn on Settings > Record everything, or say 'turn recording on'.")
    return os.path.join(HOME, names[-1])


def load(folder):
    events = []
    with open(os.path.join(folder, "events.jsonl"), errors="replace") as f:
        for line in f:
            try: events.append(json.loads(line))
            except ValueError: events.append({"kind": "broken", "value": line.strip()[:200], "ms": events[-1]["ms"] if events else 0})
    return events


def t(ms): return f"{ms / 1000:8.2f}s"


def short(v, n=160):
    s = v if isinstance(v, str) else json.dumps(v, ensure_ascii=False)
    s = " ".join(s.split())
    return s if len(s) <= n else s[: n - 1] + "…"


def failure(e):
    """Why this event is a failure, or None."""
    k = e.get("kind")
    if k == "mac" and e.get("failed"): return f"mac {e.get('cmd')} failed: {e['failed']}"
    if k == "voice" and e.get("failed"): return f"voice failed: {e['failed']}"
    if k == "line" and (e.get("failed") or e.get("terminal")): return f"line `{e.get('line')}` failed: {short(e.get('result') or e.get('terminal'))}"
    if k == "reply" and e.get("failed"): return f"planner failed: {e['failed']}"
    if k in ("error", "drop", "missed", "audio"): return f"{k}: {short(e.get('value'))}"
    if k in ("retry", "recorder", "broken"): return f"{k}: {short(e.get('why') or e.get('value'))}"
    if k == "end" and isinstance(e.get("value"), dict) and e["value"].get("ok") is False: return f"ended unfinished: {short(e['value'])}"
    if k == "line" and e.get("not_run"): return None
    return None


TALK = {"say", "done", "look", "ignore", "stuck", "private", "guide", "wait", "task", "steer", "remember", "answer", "confirm"}


def requests(events):
    """Each spoken request with its moments, in ms on the recording's clock."""
    found, parents, heard, said = {}, {}, None, None
    for e in events:
        k, v, task, ms = e.get("kind"), e.get("value"), e.get("task", 0), e.get("ms", 0)
        if e.get("private"):
            found.pop(task, None)
            continue
        if k == "heard": heard = e
        elif k == "transcript": said, heard = (v, ms, heard), None
        elif k == "begin" and isinstance(v, dict):
            if v.get("parent"): parents[task] = parents.get(v["parent"], v["parent"])
            elif said and said[0] == v.get("goal"):
                h = said[2] or {}
                # Recordings from before 20 December 2026 do not know when the voice fell silent.
                found[task] = {"task": task, "words": said[0], "exact": "silent_ms" in h, "silent": h.get("silent_ms") or said[1], "ready": said[1], "begin": ms, "asks": 0}
                said = None
        q = found.get(parents.get(task, task))
        if not q: continue
        if k == "ask":
            q.setdefault("ask", ms)
            q["asks"] += 1
        elif k == "reply" and "ask" in q and e.get("first_ms"): q.setdefault("token", q["ask"] + e["first_ms"])
        elif k == "line" and not e.get("not_run") and str(e.get("line", "")).split(" ")[0] not in TALK: q.setdefault("act", ms - (e.get("took") or 0))
        elif k == "voice" and e.get("audible_ms"): q.setdefault("sound", e["audible_ms"])
        elif k in ("end", "error", "drop") and task == q["task"]: q["end"], q["outcome"] = ms, v if k == "end" else k
    for q in found.values():
        first = [q[k] for k in ("act", "sound") if k in q]
        if first: q["first"] = min(first)
    return list(found.values())


STAGES = [("hearing", "silent", "ready", "they fell silent -> words are ready"), ("start", "ready", "begin", "-> a task starts"),
          ("screen", "begin", "ask", "-> the screen is read, the planner is asked"), ("planner", "ask", "token", "-> its first word"),
          ("RESPONSE", "silent", "first", "they fell silent -> first sound or first action"), ("sound", "silent", "sound", "they fell silent -> Flash is heard"),
          ("action", "silent", "act", "they fell silent -> first action"), ("whole", "silent", "end", "they fell silent -> the task is over")]


def gap(q, a, b): return q[b] - q[a] if a in q and b in q else None


def spread(values):
    v = sorted(values)
    at = lambda p: v[min(len(v) - 1, int(len(v) * p))]
    return f"{len(v):6d} {at(.5):9.0f} {at(.95):9.0f} {v[-1]:9.0f}"


def speed(events):
    rows = requests(events)
    if not rows: return
    print("\n== how fast, in ms (~ counts from the transcript, not from silence) ==")
    print(f"{'task':>5} " + "".join(f"{name:>9}" for name, *_ in STAGES) + "  asks  outcome      words")
    for q in rows:
        cells = "".join(f"{'-' if (g := gap(q, a, b)) is None else round(g):>9}" for _, a, b, _ in STAGES)
        print(f"{q['task']:>5}{' ' if q['exact'] else '~'}{cells}  {q['asks']:>4}  {short(q.get('outcome', 'never ended'), 12):12} {short(q['words'], 60)}")


def stats(folders):
    rows, calls, lines, why, broken, tokens, loads, hours = [], defaultdict(list), defaultdict(list), Counter(), Counter(), Counter(), [], 0
    outcomes, unsaid, unclean = Counter(), Counter(), []
    for folder in folders:
        events = load(folder)
        if not events: continue
        hours += max(e.get("ms", 0) for e in events) / 3.6e6
        rows += requests(events)
        if not ended(events): unclean.append(os.path.basename(folder))
        for e in events:
            k = e.get("kind")
            if e.get("private"): continue
            if reason := failure(e): why[short(reason, 130)] += 1
            if k == "mac":
                calls[e.get("cmd")].append(e.get("took") or 0)
                broken[e.get("cmd")] += bool(e.get("failed"))
            elif k == "line" and not e.get("not_run"):
                verb = str(e.get("line", "")).split(" ")[0]
                lines[verb].append(e.get("took") or 0)
                broken["line " + verb] += bool(e.get("failed"))
            elif k == "planner" and isinstance(e.get("usage"), dict):
                tokens["replies"] += 1
                for name in ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens", "output_tokens"): tokens[name] += e["usage"].get(name) or 0
            elif k == "load": loads.append(e)
            elif k == "unsaid": unsaid[e.get("why")] += 1
    for q in rows: outcomes[short(q.get("outcome", "never ended"), 40)] += 1
    print(f"{len(folders)} recordings, {hours:.1f} hours, {len(rows)} spoken requests")
    if unclean: print(f"Never closed (still running, quit by force, or crashed): {', '.join(unclean)}")
    head = f"{'count':>6} {'median':>9} {'95%':>9} {'worst':>9}"
    print(f"\n== how fast, in ms ==\n{'':10}{head}")
    for name, a, b, what in STAGES:
        # Only exact recordings can say how long after silence something came.
        values = [g for q in rows if (a != "silent" or q["exact"]) and (g := gap(q, a, b)) is not None]
        if values: print(f"{name:10}{spread(values)}  {what}")
    print("\n== how requests ended ==")
    for name, n in outcomes.most_common(): print(f"{n:6d}  {name}")
    for title, table, prefix in (("planner lines", lines, "line "), ("calls to the Mac", calls, "")):
        print(f"\n== {title}, most time first, in ms ==\n{'':16}{head}   failed")
        for name, took in sorted(table.items(), key=lambda kv: -sum(kv[1]))[:20]: print(f"{str(name):16}{spread(took)} {broken[prefix + str(name)]:8d}")
    print("\n== failures, most common first ==")
    for reason, n in why.most_common(25): print(f"{n:6d}  {reason}")
    if unsaid:
        print("\n== sentences never spoken ==")
        for reason, n in unsaid.most_common(): print(f"{n:6d}  {reason}")
    if tokens["replies"]:
        print("\n== planner tokens ==\n  " + ", ".join(f"{k} {v:,}" for k, v in tokens.items()))
    if loads:
        print(f"\n== load ==\n{'':16}{head}")
        for name, key in (("Flash CPU %", "cpu"), ("Flash MB", "mb"), ("Mac CPU %", "mac_cpu")): print(f"{name:16}{spread([e.get(key) or 0 for e in loads])}")


def ended(events): return any(e.get("kind") in ("closed", "recorder") for e in events[-50:])


def describe(e, full=False):
    k, v = e.get("kind"), e.get("value")
    if e.get("private"): return f"{k}  (private, veiled)"
    if k == "ask":
        text = e.get("text", "")
        extra = f"  pictures {e['pictures']}" if e.get("pictures") else ""
        meta = f"  fails={e.get('fails')} stuck={e.get('stuck')} repeats={e.get('repeats')}"
        return f"ASK planner{meta}{extra}\n" + (indent(text) if full else "      " + short(text, 300))
    if k == "reply":
        head = f"REPLY first word {e.get('first_ms')} ms, whole {e.get('took')} ms" + (" (cut short)" if e.get("cut") else "")
        body = indent(e.get("text", ""))
        think = e.get("thinking") or ""
        if think: body = indent("thinking: " + (think if full else short(think, 400))) + "\n" + body
        return head + "\n" + body
    if k == "line":
        tag = "FAILED " if e.get("failed") else "not run " if e.get("not_run") else ""
        why = f" ({e['not_run']})" if e.get("not_run") else ""
        res = "; ".join(map(str, e.get("result") or [])) or e.get("terminal") or ""
        return f"{tag}line `{e.get('line')}` {e.get('took')} ms{why} -> {short(res, 300 if full else 160)}"
    if k == "mac":
        if not full and e.get("cmd") in ("level", "reaction", "observe", "frame", "cursor", "card"): return None
        out = e.get("failed") and f"FAILED {e['failed']}" or short(e.get("out"), 300 if full else 100)
        args = {a: b for a, b in (e.get("in") or {}).items() if a != "cmd"}
        return f"mac {e.get('cmd')} {short(args, 200 if full else 80)} {e.get('took')} ms -> {out}"
    if k == "voice":
        heard = f"heard at {e['audible_ms'] / 1000:.2f}s, {e['audible_ms'] - (e.get('queued_ms') or 0)} ms after it was written" if e.get("audible_ms") else "never heard"
        return f"VOICE \"{short(e.get('words'))}\" {heard}, {e.get('seconds', 0):.1f}s long" + (", cut short" if e.get("cut") else "") + (f", FAILED {e['failed']}" if e.get("failed") else "")
    if k == "unsaid": return f"never said \"{short(e.get('words'))}\": {e.get('why')}"
    if k == "shell": return f"shell `{short(e.get('command'), 2000 if full else 160)}` {e.get('took')} ms, {e.get('failed') or 'exit ' + str(e.get('code'))}" + ("\n" + indent(e.get("output", "")) if full else "")
    if k in ("context", "takeover", "code", "control") and v is None:
        rest = {a: b for a, b in e.items() if a not in ("n", "ms", "task", "turn", "kind")}
        return f"{k} {short(rest, 4000 if full else 160)}"
    if k == "planner": return None if not full else f"planner {short(e, 200)}"
    if k == "screen": return None if not full else f"screen {e.get('file')}"
    if k in ("transcript", "partial") and not full and k == "partial": return None
    return f"{k} {short(v, 300 if full else 160)}"


def indent(s): return "\n".join("      " + line for line in str(s).splitlines())


def main():
    args = sys.argv[1:]
    if "--stats" in args:
        args.remove("--stats")
        every = args or [os.path.join(HOME, n) for n in sorted(os.listdir(HOME))] if args or os.path.isdir(HOME) else []
        return stats([f for f in every if os.path.isfile(os.path.join(f, "events.jsonl"))])
    folder = args[0] if args and os.path.isdir(args[0]) else newest()
    rest = args[1:] if args and os.path.isdir(args[0]) else args
    events = load(folder)
    about = next((e.get("value", e) for e in events if e.get("kind") == "session"), {})
    print(f"Recording {folder}")
    if about: print("  " + short(about, 300))
    if rest and rest[0] == "--raw":
        for e in events: print(json.dumps(e, ensure_ascii=False))
        return
    if rest:
        task = int(rest[0])
        for e in events:
            if e.get("task") == task:
                d = describe(e, full=True)
                if d: print(f"{t(e.get('ms', 0))} turn {e.get('turn', 0)}  {d}")
        return

    speed(events)
    if not ended(events): print("\nThis recording was never closed: Flash is still running, was quit by force, or crashed.")
    panic = os.path.join(folder, "panic.txt")
    if os.path.isfile(panic): print("\n== CRASH ==\n" + indent(open(panic, errors="replace").read()[-6000:]))
    by_task = defaultdict(list)
    for e in events: by_task[e.get("task", 0)].append(e)

    fails = [(e, failure(e)) for e in events]
    fails = [(e, why) for e, why in fails if why]
    print(f"\n== {len(fails)} failures ==")
    for e, why in fails: print(f"{t(e.get('ms', 0))} task {e.get('task', 0)}  {why}")
    err = os.path.join(folder, "planner-errors.txt")
    if os.path.isfile(err) and os.path.getsize(err):
        print("\n== planner errors (last lines) ==")
        print(indent("\n".join(open(err, errors="replace").read().splitlines()[-15:])))

    print("\n== what was heard and said ==")
    for e in events:
        if e.get("kind") in ("transcript", "ignored", "voice", "unsaid", "played") and not e.get("private"):
            print(f"{t(e.get('ms', 0))} task {e.get('task', 0)}  " + (describe(e) if e["kind"] in ("voice", "unsaid") else f"{e['kind']}: {short(e.get('value') or e.get('text'), 200)}"))

    for task in sorted(by_task):
        if task == 0: continue
        evs = by_task[task]
        asks = sum(e.get("kind") == "ask" for e in evs)
        span = (evs[-1].get("ms", 0) - evs[0].get("ms", 0)) / 1000
        goal = next((short(e["value"].get("goal"), 120) for e in evs if e.get("kind") == "begin" and isinstance(e.get("value"), dict)), "")
        print(f"\n== task {task}: {goal}  ({span:.1f}s, {asks} planner calls) ==")
        last, same = None, 0
        for e in evs:
            d = describe(e)
            if not d: continue
            # Polling repeats one call many times: show it once with a count.
            key = (e.get("kind"), e.get("cmd"), json.dumps(e.get("in"), sort_keys=True)) if e.get("kind") == "mac" and not e.get("failed") else None
            if key and key == last:
                same += 1
                continue
            if same: print(f"{'':10}  … the same call {same} more times")
            last, same = key, 0
            print(f"{t(e.get('ms', 0))}  {d}")
        if same: print(f"{'':10}  … the same call {same} more times")
    print(f"\nOne task in full: python3 {sys.argv[0]} '{folder}' TASK")


if __name__ == "__main__":
    main()
