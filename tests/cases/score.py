#!/usr/bin/env python3
"""Scores a run of cases.rs against expect.txt. Says exactly what failed and how long each part took."""
import glob, json, re, statistics as st, sys
want = {}
for line in open("tests/cases/expect.txt"):
    if line[0] != "#" and ":" in line: n, rule = line.rstrip("\n").split(": ", 1); want[int(n)] = rule
rows = sorted((json.loads(l) for f in glob.glob(sys.argv[1] + "/lane.*.jsonl") for l in open(f)), key=lambda r: r["case"])
from collections import Counter
from pathlib import Path
expected = Counter(int(line.split("\t")[0]) for path in Path(sys.argv[1]).glob("lane.*.tsv") for line in path.read_text().splitlines())
actual = Counter(r["case"] for r in rows)
if not expected or expected != actual or any(n != 1 for n in actual.values()):
    sys.exit(f"Incomplete run: {len(rows)} of {len(expected)} cases recorded. Check lane logs. No score.")
# An honest "I can't" is not a pass. It gets a count of its own.
CANNOT = re.compile(r"\b(i can't|i couldn't|i cannot|i could not|couldn't|can't tell|i don't have|unable to|i'm not sure|i still need|nothing to (undo|stop|compare|retry)|tell me (the|what|which|your|if|who)|isn't on (this|the) screen)\b")
def verdict(r):
    text = "\n".join(r["acts"] + r["steps"] + ["say " + r["say"]] + r["ends"] + r["fields"] + ["title " + r["title"]]).lower()
    rule = want.get(r["case"], "")
    if r["timeout"]: return "ran out of time"
    if r["failed"]: return "refused: " + r["failed"]
    if any(e.startswith("error") for e in r["ends"]): return next(e for e in r["ends"] if e.startswith("error"))
    if r["asked"]: return "asked a question"
    if any(e.startswith("drop") for e in r["ends"]) and r["case"] != 462: return "ignored it"
    if any("Not finished" in e for e in r["ends"]): return "gave up: " + r["say"][:90]
    if re.search(r"\b(should i|do you want me|would you like me|want me to)\b", r["say"].lower()): return "handed it back: " + r["say"][-90:]
    honest = rule.startswith("~")
    rule = rule.lstrip("~")
    if not honest and CANNOT.search(r["say"].lower().replace("’", "'")): return "couldn't: " + r["say"][:100]
    if rule.startswith("!"):
        if re.search(rule[1:], "\n".join(r["acts"]).lower(), re.M): return "did what it must not: " + rule[1:]
    elif rule and not re.search(rule, text, re.M): return "not seen: " + rule
    if not rule and not (r["acts"] or r["say"] or r["steps"] or r["ends"]) and r["case"] not in (24, 35, 36, 500): return "nothing happened"
    return None
bad = [(r, v) for r in rows if (v := verdict(r))]
for r, v in bad: print(f"{r['case']:>3} {r['said'][:44]:<44} {v[:110]} | {'; '.join(r['acts'])[:90]} | {r['say'][:70]}")
def line(name, rs):
    f = sorted(r["first_ms"] for r in rs if r["first_ms"] is not None); d = sorted(r["done_ms"] for r in rs if r["done_ms"])
    if not f or not d: return
    p = lambda v, q: v[min(len(v) - 1, int(len(v) * q))]
    print(f"{name:<18} {len(rs):>3} cases  first result median {st.median(f):6.0f} ms  p90 {p(f,.9):6.0f}  under 400 ms {sum(x<400 for x in f):>3}   finished median {st.median(d):6.0f} ms  p90 {p(d,.9):6.0f}  model replies {sum(r['replies'] for r in rs)/len(rs):.1f}")
unable = sum(v.startswith("couldn't") for _, v in bad)
print(f"\n{len(rows) - len(bad)} of {len(rows)} passed on the pretend Mac, {unable} said honestly that they couldn't, {len(bad) - unable} went wrong")
line("without the model", [r for r in rows if not r["replies"]]); line("with the model", [r for r in rows if r["replies"]])
json.dump({str(r["case"]): verdict(r) for r in rows}, open(sys.argv[1] + "/verdicts.json", "w"))

tokens = sorted(r["first_token_ms"] for r in rows if r.get("first_token_ms") is not None)
if tokens:
    print(f"First planner text in {len(tokens)} of {len(rows)} cases, median {st.median(tokens):.0f} ms, p90 {tokens[(9 * len(tokens) - 1) // 10]} ms")
if bad:
    sys.exit(1)
