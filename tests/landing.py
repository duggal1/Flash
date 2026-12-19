"""Headless interaction checks for the built Flash website. No screen or mic access."""
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from playwright.sync_api import sync_playwright

class Site(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(Path(__file__).resolve().parents[1] / "site/dist"), **kwargs)

    def handle(self):
        try:
            super().handle()
        except (BrokenPipeError, ConnectionResetError):
            pass  # WebKit can close the video connection mid-stream.

    def log_message(self, *args):
        pass

with ThreadingHTTPServer(("127.0.0.1", 0), Site) as server, sync_playwright() as pw:
    Thread(target=server.serve_forever, daemon=True).start()
    browser = pw.chromium.launch(headless=True, args=["--mute-audio"])
    url = f"http://127.0.0.1:{server.server_port}/"
    for width in (320, 390, 740, 1024, 1440):
        page = browser.new_page(viewport={"width": width, "height": 844}, reduced_motion="reduce" if width <= 390 else "no-preference", color_scheme="dark" if width in (390, 1024) else "light")
        page.set_default_timeout(5000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("response", lambda r: errors.append(r.url) if r.status >= 400 else None)
        page.goto(url)
        page.evaluate("document.fonts.ready")
        assert page.evaluate("document.fonts.check('450 16px Inter')")
        assert page.locator(".brand img").evaluate_all("icons => icons.length === 2 && icons.every(i => i.naturalWidth > 0)")
        assert page.locator(".setup").evaluate("n => getComputedStyle(n).backdropFilter.includes('blur')")
        assert page.locator("#install").evaluate("n => n.offsetWidth === document.documentElement.clientWidth")
        assert page.locator(".computer").is_visible()
        assert page.locator(".wave").count() == 0
        assert not page.locator(".player").is_visible()
        video = page.locator(".demo video")
        page.wait_for_function("document.querySelector('video').readyState >= 1")
        assert video.evaluate("v=>v.loop && v.muted && v.playsInline && v.playbackRate === 2 && Math.abs(v.duration / v.playbackRate - 7.5) < 0.05 && v.videoWidth === 1280 && v.videoHeight === 800")
        assert page.locator(".example-list").count() == 0
        if width <= 390:
            assert video.evaluate("v=>v.paused")
            page.locator(".demo .playback").press("Space")
        page.wait_for_function("document.querySelector('video').currentTime > 0.1")
        if width == 1440:
            video.evaluate("v=>v.currentTime=v.duration-0.25")
            page.wait_for_function("document.querySelector('video').currentTime < 1")
        page.locator(".demo .playback").press("Enter")
        assert video.evaluate("v=>v.paused")
        assert page.evaluate("document.documentElement.scrollWidth === innerWidth"), width
        assert page.evaluate("getComputedStyle(document.querySelector('h1')).fontWeight") == "450"
        assert page.evaluate("getComputedStyle(document.documentElement).backgroundColor") == "rgb(255, 255, 255)"
        assert not page.evaluate("performance.getEntriesByType('resource').some(r=>r.name.endsWith('.wav'))")
        assert page.locator(".actions img").evaluate_all("icons=>icons.length===3 && icons.every(i=>i.naturalWidth>0)")
        assert page.locator(".row, details").evaluate_all("""
            nodes => nodes.every(n => {
                const s = getComputedStyle(n)
                return [s.borderTopStyle, s.borderBottomStyle].includes('dotted')
                    && s.borderLeftStyle === 'none' && s.borderRightStyle === 'none'
            })
        """)
        assert page.locator(".repo, .playback").evaluate_all("""
            nodes => nodes.every(n => {
                const s = getComputedStyle(n)
                return s.borderStyle === 'none'
                    && /^rgb\\((\\d+), \\1, \\1\\)$/.test(s.backgroundColor)
                    && s.backgroundColor !== 'rgb(255, 255, 255)'
            })
        """)
        assert page.locator("nav a:visible").evaluate_all("links=>links.every(a=>a.scrollHeight<=44)")
        page.locator("#listen").click()
        page.wait_for_selector("#listen.speaking")
        page.locator("#listen").click()
        page.wait_for_selector("#listen:not(.speaking)")
        for system in ("Windows", "Linux"):
            button = page.get_by_role("button", name=system + " availability")
            button.press("Enter")
            assert "isn’t available for " + system in page.locator("#caption").text_content()
            button.press("Space")
            assert "Apple silicon" in page.locator("#caption").text_content()
        assert page.locator("#control video").count() == 3
        for index in range(3):
            feature = page.locator(".feature").nth(index)
            clip = feature.locator("video")
            control = feature.locator("button")
            clip.evaluate("v=>v.scrollIntoView({block:'center',behavior:'instant'})")
            page.wait_for_function("i=>document.querySelectorAll('#control video')[i].readyState >= 2", arg=index)
            assert clip.evaluate("v=>v.muted && v.loop && v.playsInline && v.playbackRate === 2 && Math.abs(v.duration / v.playbackRate - 6)<0.05")
            if width <= 390:
                assert clip.evaluate("v=>v.paused")
                control.press("Enter")
            page.wait_for_function("i=>!document.querySelectorAll('#control video')[i].paused", arg=index)
            control.press("Space")
            assert clip.evaluate("v=>v.paused")
            if width >= 1024 and index == 2:
                assert feature.evaluate("(n)=>n.querySelector('video').getBoundingClientRect().left < n.querySelector('h3').getBoundingClientRect().left")
            else:
                assert feature.evaluate("n=>n.querySelector('video').getBoundingClientRect().bottom <= n.querySelector('h3').getBoundingClientRect().top")
        page.get_by_text("Can Flash speak back?").click()
        page.locator("#voices").press("Enter")
        page.keyboard.press("Escape")
        assert page.locator("#voices").evaluate("n=>document.activeElement === n")
        for name in ("Harper", "Zoey"):
            page.locator("#voices").press("Enter")
            page.get_by_role("button", name=name, exact=True).click()
            assert page.locator("#play span").text_content() == f"Hear {name}"
            if width in (390, 1440):
                page.locator("#play").press("Enter")
                page.wait_for_selector("#play.playing")
                page.locator("#play").press("Enter")
                page.wait_for_selector("#play:not(.playing)")
        page.get_by_text("Can Flash speak back?").click()
        page.get_by_role("link", name="Watch demo").click()
        page.wait_for_url(url + "#examples")
        page.locator("summary").nth(1).press("Enter")
        assert page.locator("details").nth(1).evaluate("n=>n.open")
        page.get_by_role("link", name="Get Flash for Mac").click()
        page.wait_for_url(url + "#install")
        assert page.locator("code").text_content().splitlines() == [
            "git clone https://github.com/duggal1/Flash.git",
            "cd Flash", "bash scripts/mac.sh", "open Flash.app",
        ]
        page.locator("#copy").click()
        page.wait_for_function("document.querySelector('#copy').textContent !== 'Copy'")
        assert page.locator("#copy").text_content() in ("Copied", "Selected")
        assert page.evaluate("document.documentElement.scrollWidth === innerWidth")
        assert not errors, errors
        print(width, "passed")
        page.close()
    browser.close()
    webkit = pw.webkit.launch(headless=True)
    for width, height in [(320, 568), (375, 812), (390, 844), (430, 932), (844, 390)]:
        page = webkit.new_page(viewport={"width": width, "height": height}, has_touch=True, is_mobile=True, reduced_motion="reduce")
        page.set_default_timeout(5000)
        page.goto(url)
        nav = page.locator("nav")
        assert nav.evaluate("n => getComputedStyle(n,'::before').opacity === '0'")
        assert page.evaluate("document.documentElement.scrollWidth === innerWidth"), width
        assert page.locator("nav a:visible").evaluate_all("""links=>links.every((a,i)=>{
            const box=a.getBoundingClientRect()
            return box.width >= 44 && box.height >= 44 && box.right <= innerWidth && (!i || box.left >= links[i-1].getBoundingClientRect().right)
        })"""), width
        page.get_by_role("link", name="FAQ").tap()
        page.wait_for_selector("header.floating")
        assert nav.evaluate("""n => {
            const s=getComputedStyle(n,'::before')
            return parseFloat(s.borderRadius)>100 && s.opacity==='1' && (s.backdropFilter || s.webkitBackdropFilter).includes('blur')
        }""")
        assert page.locator('#faq').evaluate('n=>n.getBoundingClientRect().top >= document.querySelector("header").getBoundingClientRect().bottom-1')
        page.locator("nav .brand").tap()
        page.wait_for_selector("header:not(.floating)")
        page.close()
        print("WebKit touch", width, "passed")
    webkit.close()
    server.shutdown()
