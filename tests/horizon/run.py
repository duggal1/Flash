"""Run browser subchecks in isolated groups with the real planner and original utterances."""
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from jobs import jobs, root

out = Path(sys.argv[1]).resolve()
out.mkdir(mode=0o700)
selected = set(map(int, sys.argv[2:]))
suite = list(jobs())
if selected:
    suite = [j for j in suite if int(j['name'][5:]) in selected]
    if len(suite) != len(selected):
        sys.exit('Choose case numbers from 501 to 700')
env = dict(os.environ, FLASH_REX='/usr/bin/false', FLASH_AX_ONLY='1',
           FLASH_SHELL=str(root / 'tests/cases/shell'), FLASH_STEPS='1')
env.setdefault('FLASH_CASE_INTERVAL_MS', '12000')
binary = Path(os.getenv('FLASH_WEB', root / 'engine/target/release/examples/web')).resolve()
results = {}
for i in range(0, len(suite), 10):
    batch = suite[i:i+10]
    name = batch[0]['name']
    path = out / (name + '.json')
    path.write_text(json.dumps(batch))
    with (out / (name + '.log')).open('w') as log:
        run = subprocess.run([binary, path], cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT)
    output = (out / (name + '.log')).read_text()
    rows = re.findall(r'^(PASS|FAIL) (case-\d+) ([\d.]+)s ', output, re.M)
    if [r[1] for r in rows] != [j['name'] for j in batch[:len(rows)]]:
        sys.exit(f'Missing or duplicate results in {log.name}')
    for status, case, duration in rows:
        results[case] = dict(passed=status=='PASS', seconds=float(duration))
    (out / 'results.json').write_text(json.dumps(results, indent=2))
    if run.returncode not in (0, 1) or len(rows) != len(batch) or 'Codex limit:' in output or 'hit your usage limit' in output:
        sys.exit(f'Incomplete batch {name}. Check {log.name}')
    if run.returncode and all(row[0] == "PASS" for row in rows):
        sys.exit(f'Runner failed after scoring {name}. Check {log.name}')
    print(f"{sum(r['passed'] for r in results.values())}/{len(results)} browser subchecks passed", flush=True)

sys.exit(0 if all(r['passed'] for r in results.values()) else 1)
