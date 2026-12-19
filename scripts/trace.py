#!/usr/bin/env python3
"""Reads one Flash recording (Settings > Record everything, or FLASH_TRACE=FOLDER).

  trace.py                 the newest recording: what went wrong first, then every task as a timeline
  trace.py FOLDER          that recording
  trace.py FOLDER TASK     one task in full: every message to the planner, its thinking, its whole reply,
                           each line's result and every call to the Mac
  trace.py FOLDER --raw    every event as it was written

A recording folder holds events.jsonl (one clock, ms since start), pictures/ (what the planner saw),
person.wav (the microphone, 16 kHz), flash.wav (Flash's
voice, 24 kHz) and planner-errors.txt. engine/tests/replay.rs plays person.wav back through hearing.
"""
import json, os, sys
from collections import defaultdict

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
    if k == "line" and (e.get("failed") or e.get("terminal")): return f"line `{e.get('line')}` failed: {short(e.get('result') or e.get('terminal'))}"
    if k == "reply" and e.get("failed"): return f"planner failed: {e['failed']}"
    if k in ("error", "drop"): return f"{k}: {short(e.get('value'))}"
    if k in ("retry", "recorder", "broken"): return f"{k}: {short(e.get('why') or e.get('value'))}"
    if k == "end" and isinstance(e.get("value"), dict) and e["value"].get("ok") is False: return f"ended unfinished: {short(e['value'])}"
    if k == "line" and e.get("not_run"): return None
    return None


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
    if k == "planner": return None if not full else f"planner {short(e, 200)}"
    if k == "screen": return None if not full else f"screen {e.get('file')}"
    if k in ("transcript", "partial") and not full and k == "partial": return None
    return f"{k} {short(v, 300 if full else 160)}"


def indent(s): return "\n".join("      " + line for line in str(s).splitlines())


def main():
    args = sys.argv[1:]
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
        if e.get("kind") in ("transcript", "say", "spoken", "speak"):
            print(f"{t(e.get('ms', 0))} task {e.get('task', 0)}  {e['kind']}: {short(e.get('value'), 200)}")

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
