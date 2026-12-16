"""Check individual CSV browser goals with intercepted responses and isolated history."""
from pathlib import Path
import os
import json
import sys
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

expected = {
    121:"https://github.com/", 122:"https://mail.google.com/mail/u/0/#inbox",
    123:"https://www.youtube.com/", 124:"https://x.com/",
    125:"https://chatgpt.com/", 126:"https://docs.google.com/",
    127:"https://drive.google.com/", 128:"https://www.wikipedia.org/",
}
base=Path(__file__).resolve().parents[1]
rows={int(r['case']):r for r in map(json.loads,(base/'docs/results/acceptance'/sys.argv[1]).read_text().splitlines())}
with sync_playwright() as api:
    browser=api.chromium.launch(executable_path=os.environ.get("CHROMIUM","/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),headless=True)
    profile=browser.new_context(service_workers='block')
    other=browser.new_context(service_workers='block')
    def route(req):
        if req.request.url.split('#')[0] in {url.split('#')[0] for url in expected.values()}:
            req.fulfill(content_type='text/html',body='<title>Isolated origin</title>')
        else:
            req.abort()
    profile.route("**/*",route)
    other.route("**/*",lambda request:request.abort())
    original=other.new_page()
    for i,goal in expected.items():
        effects=[e['destination'] for e in rows[i]['events'] if e['kind']=='blocked_effect']
        assert effects == [goal],rows[i]
        target=profile.new_page()
        cdp=profile.new_cdp_session(target)
        baseline=cdp.send('Page.getNavigationHistory')
        assert [e['url'] for e in baseline['entries']]==['about:blank']
        assert target.goto(effects[0]).ok
        assert target.url==goal and target.title()=='Isolated origin'
        assert target.evaluate('location.origin')=='https://'+urlsplit(goal).netloc
        history=cdp.send('Page.getNavigationHistory')
        assert history['currentIndex']==1 and history['entries'][0]==baseline['entries'][0],history
        assert [e['url'] for e in history['entries']]==['about:blank',goal],history
        assert target.evaluate('history.length')-len(baseline['entries'])==1
        assert original.url=='about:blank' and len(other.pages)==1
        assert len(profile.pages)==i-120
        print(json.dumps({"case":i,"url":target.url,"tabs":len(profile.pages),"isolated":True}))
    browser.close()
