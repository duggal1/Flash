"""Summarize raw headless evidence. Never infer a desktop outcome from a dispatch."""
import json
from math import ceil
from pathlib import Path
from statistics import pstdev
from collections import Counter
import re

results=Path(__file__).resolve().parents[1]/'docs/results/acceptance'
def rows(name):
    return [json.loads(s) for s in (results/(name+'.jsonl')).read_text().splitlines()]
def metrics(ns):
    values=sorted(ns)
    return dict(n=len(values),sd=round(pstdev(values),4),**{f'p{q}':round(values[ceil(len(values)*q/100)-1],4) for q in (50,95,99)})
def show(key,value):
    print(key,json.dumps(value))
checks=re.findall(r'test result: ok. (\d+) passed; (\d+) failed; (\d+) ignored;', (results/'final-tests.log').read_text())
assert checks and 'FAILED' not in (results/'final-tests.log').read_text()
show('native_tests',dict(zip(('passed','failed','ignored'),(sum(map(int,v)) for v in zip(*checks)))))
for stem in ('minute-batches','label-minute'):
    *batches,total=rows(stem)
    assert sum(b['correct'] for b in batches)==total['hits']
    assert all(b['errors']==0 and b['framed'] for b in batches)
    show(stem,total)
    for q in ['p50','p95','p99']:
        times=[b['round_ms'][q] for b in batches]
        show(stem+'_'+q+'_ms_range',[min(times),max(times)])
for stem in ['six-tabs','six-tabs-final']:
    if (results/(stem+'.jsonl')).exists():
        *runs,reported=rows(stem)
        assert len(runs)==reported['n']
        assert all(len(set(r['urls']))==6 for r in runs)
        show(stem+'_ms',metrics(r['six_tabs_ms'] for r in runs))
for stem in ['prewarm','standby-final']:
    if (results/(stem+'.jsonl')).exists():
        starts=rows(stem)
        assert len(starts)==3
        show(stem+'_ready_ms',metrics(max(r['ready_ms'].values()) for r in starts))
        show(stem+'_probe_ms',metrics(t for r in starts for t in r['probe_ms']))
        show(stem+'_sum_rss_kib',metrics(sum(p['rss_kib'] for p in r['processes']) for r in starts))
for stem in ['cases-initial','release-cases','final-cases']:
    if not (results/(stem+'.jsonl')).exists():continue
    cases=rows(stem)
    assert [int(r['case']) for r in cases]==list(range(1,501))
    show(stem+'_dispatch_us',metrics(r['dispatch_us'] for r in cases))
    show(stem+'_counts',dict(verified=sum(r['verified'] for r in cases),unfinished=sum(r['unfinished'] for r in cases),routes=Counter(r['route'].split('(')[0] for r in cases)))
for stem in ['micro','final-micro']:
    for item in rows(stem):
        if item['case'] in ('stop-parse','five-goal-parse','vad-512'):show(stem+'_'+item['case']+'_ns',metrics(item['samples']))
session=json.loads((results/'session.json').read_text())
assert session['framed'] and session['ms']>=60000 and session['errors']==0
assert session['attempts']==session['correct']>=session['withinMinute']>=1000
show('single_session',session)
samples=rows('standby-idle')
assert len(samples)==21 and all(r['processes'].keys()==samples[0]['processes'].keys() for r in samples)
def cpu(s):
    return sum(p['cpu_s'] for p in s['processes'].values())
show('standby_rss_kib',metrics(sum(p['rss_kib'] for p in s['processes'].values()) for s in samples))
show('standby_average_cpu_percent_one_core',100*(cpu(samples[-1])-cpu(samples[0]))/(samples[-1]['t']-samples[0]['t']))
show('standby_cpu_percent_one_core',metrics(100*(cpu(b)-cpu(a))/(b['t']-a['t']) for a,b in zip(samples,samples[1:])))
destinations=rows('destinations-final')
assert [r['case'] for r in destinations]==list(range(121,129))
assert all(r['isolated'] for r in destinations)
import csv
cases=rows('final-cases')
with (results.parents[2]/'USE-CASES.csv').open(newline='') as file:
    requirements=list(csv.DictReader(file))
assert len(requirements)==len(cases)==500
with (results/'use-case-audit.csv').open('w',newline='') as file:
    writer=csv.writer(file)
    writer.writerow(['Case','Domain','Spoken request','Route','Dispatch µs','Effects blocked','Errors','Independent check','Fault variant','Offline navigation verified','Desktop verified'])
    urls={r['case']:r['url'] for r in destinations}
    for req,c in zip(requirements,cases):
        assert [req[k] for k in ('Case','Spoken request','Domain','Independent check','Fault variant')]==[c[k] for k in ('case','request','domain','oracle','fault')]
        blocked=[e for e in c['events'] if e['kind']=='blocked_effect']
        errors=[e['value'] for e in c['events'] if e['kind']=='error']
        if c['error']: errors.append(c['error'])
        url=urls.get(int(c['case']))
        if url: assert [e['destination'] for e in blocked]==[url]
        writer.writerow([c['case'],c['domain'],c['request'],c['route'].split('(')[0],c['dispatch_us'],len(blocked),' | '.join(map(str,errors)),c['oracle'],c['fault'],url,c['verified']])
