"""Report paired browser samples from browser-bench.ts, without planner latency."""
import json
import sys
from collections import defaultdict
from statistics import median

from results import samples


groups = defaultdict(dict)
for line in open(sys.argv[1]):
    row = json.loads(line)
    t = (row["key"], row["i"])
    group = groups[row["name"]]
    if t in group:
        raise ValueError(f"Repeated sample {t}")
    group[t] = row

for name, group in groups.items():
    for case in sorted({key for key, i in group}):
        rows = [row for (key, i), row in group.items() if key == case]
        print(name, case, "work", samples(r["work"] for r in rows), "setup",
              samples(r["setup"] for r in rows), "serial", samples(r["setup"] + r["work"] for r in rows))

if "reference" in groups:
    current = groups["current"]
    prior = groups["reference"]
    if set(current) != set(prior):
        raise ValueError("Unpaired browser run")
    gains = [prior[t]["work"] - r["work"] for t, r in current.items()]
    print("Paired wins", sum(g > 0 for g in gains), "/", len(gains), "median saved ms", round(median(gains), 1))
