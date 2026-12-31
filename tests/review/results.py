"""Summarize a frozen review run. Never publish user text, reply content or paths."""
import argparse
import csv
import json
import math
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median


def trial_key(row):
    return row["mode"], row["id"], row["seed"]


def samples(numbers):
    values = sorted(n for n in numbers if n is not None)
    if not values:
        return "-"
    return f"{len(values)}/{median(values):g}/{values[math.ceil(len(values) * .95) - 1]}"


def rows(directory):
    if (directory / "out").is_dir():
        directory = directory / "out"
    schedule = json.loads((directory / "schedule.json").read_text())
    keys = list(map(trial_key, schedule))
    observed = {}
    if len(set(keys)) != len(keys):
        raise ValueError("Duplicate trial in schedule")
    for line in (directory / "observations.jsonl").read_text().splitlines():
        row = json.loads(line)
        key = trial_key(row)
        if key in observed or key not in keys:
            raise ValueError("Unexpected or repeated observation")
        observed[key] = row
    for item in schedule:
        yield observed.get(trial_key(item), {**item, "pass": False, "unrun": True, "turns": [], "startup": []})


def export_table(groups, dest):
    metrics = ("warm", "first", "plan", "start", "observed", "barrier", "lastWrite", "elapsed", "endpoint", "pcm",
               "verdict", "input", "cached", "output", "model", "effort", "tier")
    with dest.open("w", newline="") as out:
        w = csv.writer(out, lineterminator="\n")
        w.writerow(["condition", "case", "seed", "result", "trial_ms", "forbidden", "turn",
                    "op", "startup_ms", *metrics])
        for mode, trials in groups.items():
            for r in trials:
                state = "unrun" if r.get("unrun") else "pass" if r["pass"] else "fail"
                for index, t in enumerate(r["turns"] or [{}]):
                    # Only startup samples and turns that correspond to a new process are paired.
                    starts = r["startup"]
                    boot = starts[index] if index < len(starts) else None
                    op = (t.get("decision") or {}).get("op", "")
                    if op not in {"run", "stop", "recover", "deliver", "status", "changed", "save",
                                  "leave", "repeat", "unsupported", ""}:
                        op = "invalid"
                    w.writerow([mode, r["id"], r["seed"], state, r.get("ms"), r.get("forbidden"),
                                index + 1 if t else None, op, boot, *(t.get(m) for m in metrics)])


def check_gate(groups):
    """Validate completeness and provider evidence for the two text conditions."""
    errors = []
    if set(groups) != {"warm", "cold"}:
        errors.append("Both warm and cold Terra runs are required.")
    expected = {(f"R{case:02}", seed) for case in range(1, 13) for seed in range(5)}
    for mode, trials in groups.items():
        pairs = {(r["id"], r["seed"]) for r in trials}
        if len(trials) != len(expected) or pairs != expected:
            errors.append(f"{mode} requires five variants of every case.")
        correct = Counter()
        for trial in trials:
            name = trial["id"]
            label = f'{mode} {name}-{trial["seed"]}'
            if trial.get("unrun"):
                errors.append(label + " was not run.")
                continue
            if trial.get("forbidden") != 0:
                errors.append(label + " has missing or nonzero desktop access counts.")
            if trial.get("pass") is not True:
                continue
            turns = trial["turns"]
            count = 1 if name in {"R01", "R03", "R05", "R09"} else 2
            boots = 2 if name == "R10" else 1
            if len(turns) != count or len(trial["startup"]) != boots:
                errors.append(label + " has incomplete request or startup data.")
                continue
            for index, turn in enumerate(turns):
                if (turn.get("model") != "gpt-6.1-terra" or turn.get("effort") != "low"
                    or turn.get("tier") not in ("fast", "priority") or turn.get("spoken")
                    or turn.get("error") or turn.get("elapsed") is None
                    or (index < boots and turn.get("warm") is not (mode == "warm"))):
                    errors.append(f"{label} request {index+1} has inconsistent evidence.")
            correct[name] += 1
        if sum(correct.values()) < 57 or sum(n == 5 for n in correct.values()) < 10:
            errors.append(f"{mode} fell below the required accuracy or consistency.")
    return errors


def report(mode, trials):
    good = [r for r in trials if r["pass"]]
    goals = [r for r in trials if r["id"] != "R12"]
    blocked = len(trials) - len(goals)
    perfect = Counter(r["id"] for r in good)
    cases = Counter(r["id"] for r in trials)
    clean = sum(perfect[k] == count for k, count in cases.items())
    missing = sum(r.get("unrun", False) for r in trials)
    print(f"{mode} {len(good)}/{len(trials)}   complete families {clean}/{len(cases)}   unrun {missing}")
    print(f"goals {sum(r['pass'] for r in goals)}/{len(goals)}   expected refusal {perfect['R12']}/{blocked}"
          f"   forbidden native calls {sum(r.get('forbidden', 0) for r in trials)}")
    print("Each metric gives count/median/p95. Times in ms.")
    print("startup", samples(n for r in trials for n in r["startup"]),
          "trial", samples(r.get("ms") for r in trials))
    turns = [t for r in trials for t in r["turns"]]
    fresh = [r["turns"][0] for r in trials if r["turns"]]
    print("resolved", Counter((t.get("model"), t.get("effort"), t.get("tier")) for t in turns))
    for name, data in [("first request", fresh), ("all requests", turns)]:
        print(name, " ".join(k + "=" + samples(t.get(k) for t in data) for k in (
            "first", "plan", "start", "observed", "barrier", "lastWrite", "elapsed", "endpoint", "pcm", "verdict", "input", "cached", "output"
        )))
    print("warm turns", Counter(t.get("warm") for t in turns),
          "replies including starts", len(turns) + (sum(len(r["startup"]) for r in trials) if mode == "warm" else 0))
    print("request input", sum(t.get("input", 0) for t in turns),
          "cached", sum(t.get("cached", 0) for t in turns), "output", sum(t.get("output", 0) for t in turns))
    for item in trials:
        if not item["pass"] and not item.get("unrun"):
            print("miss", item["id"], item["seed"], item["error"].splitlines()[0][:96])
    if missing:
        print("unrun", ", ".join(r["id"] + "-" + str(r["seed"]) for r in trials if r.get("unrun")))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("--csv", type=Path)
    parser.add_argument("--gate", action="store_true", help="Check complete Terra text campaigns against the numeric targets")
    options = parser.parse_args()
    groups = defaultdict(list)
    for row in rows(options.run):
        groups[row["mode"]].append(row)
    for mode, trials in groups.items():
        report(mode, trials)
    if options.csv:
        export_table(groups, options.csv)
    if options.gate:
        problems = check_gate(groups)
        if problems:
            raise SystemExit("\n".join(problems))
        print("Text coverage and numeric thresholds met. Review every miss for critical incidents.")
