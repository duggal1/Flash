"""Keep Flash alive across successive requests to catch loss of responsiveness."""

import concurrent.futures
import json
import os
import pathlib
import signal
import subprocess
import sys
import threading

root = pathlib.Path(__file__).resolve().parents[2]
out = pathlib.Path(sys.argv[1]).resolve()
out.mkdir(mode=0o700)
jobs = json.loads(pathlib.Path(sys.argv[2]).read_text())
selected = set(map(int, sys.argv[3:]))
if selected:
    jobs = [j for j in jobs if int(j["name"][1:]) in selected]
    assert len(jobs) == len(selected)
assert len({j["name"] for j in jobs}) == len(jobs) > 0
stop = threading.Event()


def batch(items):
    if stop.is_set():
        return
    name = items[0]["name"]
    path = out / (name + ".json")
    path.write_text(json.dumps(items))
    env = dict(
        os.environ,
        FLASH_AX_ONLY="1",
        FLASH_REX="/usr/bin/false",
        FLASH_SHELL=str(root / "tests/cases/shell"),
        FLASH_STEPS="1",
        FLASH_TRACE=str(out / (name + ".trace")),
        FLASH_PLANNER="gpt-6.1-terra",
    )
    log = out / (name + ".log")
    with log.open("w") as handle:
        child = subprocess.Popen(
            [root / "engine/target/release/examples/web", path],
            stdout=handle,
            stderr=subprocess.STDOUT,
            env=env,
            cwd=root,
            start_new_session=True,
        )
        try:
            child.wait(timeout=820)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGTERM)
            try:
                child.wait(6)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait()
    output = log.read_text(errors="replace")
    rows = [
        json.loads(line[8:])
        for line in output.splitlines()
        if line.startswith("METRICS ")
    ]
    assert [r["name"] for r in rows] == [j["name"] for j in items[: len(rows)]]
    for r in rows:
        r.update(batch=name, exit=child.returncode)
        (out / (r["name"] + ".result")).write_text(json.dumps(r))
        print(r["name"], r["elapsed"], r["errors"][:2], flush=True)
    if child.returncode not in (0, 1) or len(rows) != len(items):
        print("Incomplete batch", name, child.returncode, flush=True)
        stop.set()


size = int(os.getenv("BATCH", "6"))
with concurrent.futures.ThreadPoolExecutor(
    max_workers=int(os.getenv("LANES", "3"))
) as pool:
    list(pool.map(batch, [jobs[i : i + size] for i in range(0, len(jobs), size)]))
if stop.is_set():
    sys.exit(2)
