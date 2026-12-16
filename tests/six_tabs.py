"""Use the signed dispatcher and native URL resolver with a disposable offline browser."""
import asyncio
import json
import os
from pathlib import Path
import statistics
import subprocess
import time
from playwright.async_api import async_playwright

root=Path(__file__).resolve().parents[1]
binary=root/'Flash.app/Contents/MacOS/Flash'
expected={
    'https://github.com/', 'https://www.youtube.com/', 'https://chatgpt.com/',
    'https://docs.google.com/', 'https://drive.google.com/', 'https://www.wikipedia.org/',
}
sentence="Could you open GitHub, YouTube, ChatGPT, Google Docs, Google Drive and Wikipedia?"
def dispatch():
    row={'Case':'six','Spoken request':sentence}
    run=subprocess.run([binary],input=json.dumps(row)+'\n',capture_output=True,text=True,check=True,
                       timeout=5,env={**os.environ,'FLASH_HEADLESS_CASES':'1'})
    answer=json.loads(run.stdout)
    assert answer['error'] is None and not answer['unfinished'],answer
    effects=[event for event in answer['events'] if event['kind']=='blocked_effect']
    assert len(effects)==6,answer
    urls=[effect['destination'] for effect in effects]
    assert set(urls)==expected,urls
    return urls

async def run():
    async with async_playwright() as api:
        browser=await api.chromium.launch(executable_path=os.environ.get('CHROMIUM','/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'),headless=True)
        context=await browser.new_context(service_workers='block')
        requests=[]
        async def isolated(route):
            url=route.request.url
            if url not in expected:
                await route.abort()
                return
            requests.append(url)
            await route.fulfill(status=200,content_type='text/html',body='<title>Test destination</title><main>Offline fixture</main>')
        await context.route('**/*',isolated)
        async def tab(url):
            page=await context.new_page()
            response=await page.goto(url,timeout=5000)
            assert response and response.ok
            assert page.url==url and await page.title()=='Test destination'
            return page
        timings=[]
        for i in range(5):
            requests.clear()
            start=time.perf_counter()
            urls=dispatch()
            ready=time.perf_counter()
            pages=await asyncio.gather(*(tab(url) for url in urls))
            assert set(requests)==expected and len(requests)==6
            assert len(context.pages)==6 and {p.url for p in context.pages}==expected
            ms=round((time.perf_counter()-start)*1000,3)
            timings.append(ms)
            print(json.dumps(dict(run=i+1,dispatcher_process_ms=round((ready-start)*1000,3),six_tabs_ms=ms,urls=urls)),flush=True)
            await asyncio.gather(*(page.close() for page in pages))
        print(json.dumps(dict(n=len(timings),p50=statistics.median(timings),p95=max(timings),p99=max(timings),sd=statistics.pstdev(timings))))
        await browser.close()
        assert max(timings)<3000
asyncio.run(run())
