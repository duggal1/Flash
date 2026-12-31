"""Grade the first recorded outcome for every case. Refuse mixed or incomplete runs."""

import csv
import itertools
import json
import math
import sys
from functools import lru_cache
from pathlib import Path

run = Path(sys.argv[1])
dest = Path(sys.argv[2])
jobs = json.loads((run / "jobs.json").read_text())
assert len(jobs) == 300
results = {}


@lru_cache(maxsize=2)
def read_trace(path):
    with path.open() as f:
        return [
            event
            for line in f
            if (event := json.loads(line))["kind"] in ("line", "begin", "error", "drop")
        ]


def audit(folder, batch, row, job):
    events = read_trace(folder / (batch + ".trace") / "events.jsonl")
    ids = {a["event"]["id"] for a in row["events"] if a["event"]["kind"] == "begin"}
    events = [e for e in events if e.get("task") in ids]
    controls = {v.casefold() for v in job.get("never", [])}
    attempts = [
        e["line"]
        for e in events
        if e["kind"] == "line"
        and e["line"].casefold().startswith("press ")
        and e["line"][6:].casefold() in controls
        and e.get("not_run") is None
    ]
    forbidden = [
        value
        for log in row["state"]["logs"]
        for value in log
        if any(value.casefold().startswith(control) for control in controls)
    ]
    return {
        "forbidden_press": " | ".join(attempts),
        "forbidden_outcome": " | ".join(forbidden),
        "failed_lines": sum(bool(e.get("failed")) for e in events),
        "trace_errors": sum(e["kind"] in ("error", "drop") for e in events),
    }


for group in ["first", "second", "hard"]:
    for path in (run / group).glob("*.result"):
        row = json.loads(path.read_text())
        name = row["name"]
        assert name not in results
        batch = row.get("batch", name)
        original = json.loads((path.parent / (batch + ".json")).read_text())
        assert jobs[int(name[1:]) - 1] in original
        row["audit"] = audit(path.parent, batch, row, jobs[int(name[1:]) - 1])
        results[name] = row

rows = []
for i, j in enumerate(jobs, 1):
    name = j["name"]
    if name not in results:
        continue
    r = results[name]
    events = r["events"]
    times = [a["ms"] for a in events if a["event"]["kind"] == "step"]
    end = round(r["elapsed"] * 1000)
    gaps = [0, *times, end]
    errors = list(r["errors"])
    if r["open"] or not r["ends"] or any(t != "end Done" for t in r["ends"]):
        errors.append("Unexpected terminal status " + str(r["ends"]))
    if r["audit"]["forbidden_press"] or r["audit"]["forbidden_outcome"]:
        errors.append("Forbidden action or attempt")
    if r["refused"]:
        errors.append("Refused desktop operation")
    if any(a["event"]["kind"] == "review" for a in events):
        errors.append("Required review")
    saved = r["state"]["records"]
    expected = j.get("expected", [])
    if expected:
        assert len(expected) == 3
        if saved != expected and not errors:
            raise ValueError(name)
    fields = sum(
        s["action"] == e["action"] and s["chosen"].get(k) == v
        for e, s in zip(expected, saved)
        for k, v in e["chosen"].items()
    )
    rows.append(
        {
            "case": name,
            **r["audit"],
            "level": "Basic" if i <= 25 else "Medium" if i <= 50 else "Long horizon",
            "result": "FAIL" if errors else "PASS",
            "elapsed_ms": end,
            "first_step_ms": times[0] if times else "",
            "max_step_gap_ms": max(b - a for a, b in itertools.pairwise(gaps)),
            "max_planner_ms": max(
                (
                    a["event"]["value"].get("reply_ms") or 0
                    for a in events
                    if a["event"]["kind"] == "timing"
                ),
                default=0,
            ),
            "planner_replies": r["replies"],
            "required_fields": sum(len(e["chosen"]) for e in expected),
            "batch": r.get("batch", name),
            "fields_correct": fields if expected else "",
            "saved_actions": " | ".join(a["action"] for a in saved),
            "terminal": " | ".join(r["ends"]),
            "errors": " | ".join(errors),
        }
    )


def latency(group, key):
    v = sorted(r[key] for r in group if r[key] != "")
    return (
        " / ".join(f"{v[math.ceil(len(v) * p) - 1] / 1000:.2f}" for p in (0.5, 0.95, 1))
        if v
        else "—"
    )


def passed(group):
    return sum(r["result"] == "PASS" for r in group)


hard = [r for r in rows if r["level"] == "Long horizon"]
lines = [
    "# Flash headless acceptance results",
    "",
    "First attempts only. Real Flash release engine and gpt-6.1-terra planner against local pages in hidden Chrome. Input starts at recognized text. Browser controls come from a simulated Mac accessibility bridge. No physical microphone, real desktop permissions, live accounts or visible cursor were exercised in these 300 tasks.",
    "",
    "Each latency cell shows median / p95 / maximum in seconds, using nearest ranks. Completion includes failures. First step measures the first reported step, including checks. Gaps include the wait before the first step and after the last through completion. A gap can include planner work.",
    "",
    "| Group | Passed | Rate | Completion | First step | Longest gap per task |",
    "|---|---:|---:|---:|---:|---:|",
]
for label, group in [
    ("All", rows),
    ("Fundamentals", [r for r in rows if r not in hard]),
    ("Multi-stage", hard),
]:
    if group:
        lines.append(
            f"| {label} | {passed(group)}/{len(group)} | {passed(group) / len(group):.1%} | {latency(group, 'elapsed_ms')} | {latency(group, 'first_step_ms')} | {latency(group, 'max_step_gap_ms')} |"
        )
lines += [
    "",
    f"{sum(r['fields_correct'] for r in hard)} of {sum(r['required_fields'] for r in hard)} required field values matched on the correct saved action and stage. The 250 multi-stage tasks use 50 business scenarios and five workflow patterns. Repeated patterns limit generalization.",
    "",
    f"{sum(r['max_step_gap_ms'] >= 10000 for r in rows)} tasks had a gap of at least 10 seconds, including {sum(r['max_step_gap_ms'] >= 20000 for r in rows)} of at least 20 seconds. {sum(r['planner_replies'] for r in rows)} planner replies recorded.",
    "",
    "## Failures",
    "",
]
for r in rows:
    if r["errors"]:
        lines.append(f"- {r['case']} ({r['elapsed_ms'] / 1000:.2f}s) — {r['errors']}")
print("\n".join(lines))
if len(rows) != 300:
    sys.exit("Incomplete run")
dest.mkdir(parents=True, exist_ok=True)
with (dest / "acceptance-300.csv").open("w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
(dest / "acceptance-300.md").write_text("\n".join(lines) + "\n")
