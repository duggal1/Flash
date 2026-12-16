"""Check the built bundle without starting a UI, accessing the mic or calling Claude."""
import json
import pathlib
import subprocess
import time
import tempfile
import statistics

root=pathlib.Path(__file__).resolve().parent.parent
binary=root/"Flash.app/Contents/MacOS/Flash"
def bench():
    with tempfile.TemporaryFile(mode='w+') as log:
        started=time.monotonic()
        app=subprocess.Popen([binary,'--prewarm'],stdout=log,stderr=log)
        try:
            warm={}
            while len(warm)<3:
                time.sleep(.05)
                log.seek(0)
                output=log.read()
                if app.poll() is not None or time.monotonic()-started>45:
                    raise RuntimeError(output[-1200:])
                for line in output.splitlines():
                    if line.startswith('{') and 'prewarmed' in line:
                        row=json.loads(line)
                        warm[row['prewarmed']]=row['ms']
            assert set(warm)=={'Nemotron','FastConformer','Piper'}
            assert 'Dormant model event' not in output
            latencies=[]
            for _ in range(10):
                t=time.monotonic()
                subprocess.run([binary,'--probe-standby'],check=True,timeout=3)
                latencies.append((time.monotonic()-t)*1000)
            assert app.poll() is None
            table=subprocess.check_output(['ps','-axo','pid,ppid,rss,pcpu,comm'],text=True)
            resident=[]
            for line in table.splitlines()[1:]:
                pid,ppid,rss,cpu,name=line.strip().split(None,4)
                if app.pid in (int(pid),int(ppid)):
                    resident.append(dict(name=pathlib.Path(name).name,rss_kib=int(rss),cpu=float(cpu)))
            assert {p['name'] for p in resident}=={'Flash','FlashASR','FlashVoice','FlashInput'},resident
            print(json.dumps(dict(ready_ms=warm,probe_ms=latencies,processes=resident)),flush=True)
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=3)
for _ in range(3):
    bench()
