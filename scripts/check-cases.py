"""Run the 500 requests with effects blocked and no account or microphone."""
import csv
import os
import json
import pathlib
import subprocess
import sys
from collections import Counter
from math import ceil
from statistics import pstdev

base=pathlib.Path(__file__).resolve().parent.parent
with (base / 'USE-CASES.csv').open(newline='') as file:
    rows=list(csv.DictReader(file))
assert [int(row["Case"]) for row in rows] == list(range(1,501))
binary=os.environ.get('FLASH_CASE_BINARY',base/'engine/target/release/examples/cases')
result=subprocess.run([binary],env={**os.environ,'FLASH_HEADLESS_CASES':'1'},
    input=''.join(json.dumps(row)+'\n' for row in rows),text=True,capture_output=True,check=True)
events=[json.loads(line) for line in result.stdout.splitlines()]
assert [e["request"] for e in events]==[r["Spoken request"] for r in rows]
path=base/'docs/results/acceptance'/(sys.argv[1] if len(sys.argv)>1 else 'cases.jsonl')
path.write_text(result.stdout)
times=sorted(r['dispatch_us'] for r in events)
print("requests",len(events),"dispatch_us", {f'p{p}':times[ceil(p*len(times)/100)-1] for p in (50,95,99)}, "sd",round(pstdev(times),2))
print(Counter(e["route"].split("(")[0] for e in events))
print("unfinished",sum(e['unfinished'] for e in events),"verified desktop outcomes",sum(e["verified"] for e in events))
