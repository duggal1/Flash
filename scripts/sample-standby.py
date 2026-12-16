"""Sample an already dormant release. Never launch the UI or begin capture."""
import json
from pathlib import Path
import subprocess
import time

binary = Path(__file__).resolve().parents[1] / 'Flash.app/Contents/MacOS/Flash'
def probe():
    subprocess.run([binary, '--probe-standby'], check=True, timeout=3)

def sample():
    lines = subprocess.check_output(['ps', '-axo', 'pid,ppid,rss,time,comm'], text=True).splitlines()[1:]
    rows = {}
    for line in lines:
        fields = line.split(None, 4)
        if len(fields) != 5:
            continue
        pid, parent, rss, elapsed, path = fields
        if 'Flash.app/Contents/MacOS/' not in path:
            continue
        seconds = 0.
        for part in elapsed.split(':'):
            seconds = seconds * 60 + float(part)
        rows[int(pid)] = dict(parent=int(parent), name=Path(path).name, rss_kib=int(rss), cpu_s=seconds)
    mains = [pid for pid, r in rows.items() if r['name'] == 'Flash']
    assert len(mains) == 1, mains
    cohort = {pid:r for pid,r in rows.items() if pid == mains[0] or r['parent'] == mains[0]}
    assert sorted(r['name'] for r in cohort.values()) == ['Flash', 'FlashASR', 'FlashInput', 'FlashVoice']
    return cohort

probe()
start = time.monotonic()
for i in range(21):
    if i:
        time.sleep(max(0, start+i-time.monotonic()))
    snapshot = sample()
    if i == 0:
        original = snapshot.keys()
    assert snapshot.keys() == original
    print(json.dumps(dict(t=time.monotonic()-start, processes=snapshot)), flush=True)
probe()
