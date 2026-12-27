from playwright.sync_api import sync_playwright
import os, pathlib

page_url = pathlib.Path("Preview.html").resolve().as_uri()
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.environ.get("CHROMIUM"), headless=True)
    page = browser.new_page(viewport={"width": 400, "height": 720})
    page.goto(page_url)
    for width, height in [(350, 680), (480, 780), (400, 720)]:
        page.set_viewport_size({"width": width, "height": height})
        for tab in ["voice", "permissions", "general"]:
            page.locator("#tab-" + tab).click(position={"x": 6, "y": 15})
            panel = page.get_by_role("tabpanel")
            assert panel.get_attribute("aria-labelledby") == "tab-" + tab
            assert panel.evaluate("el => getComputedStyle(el).opacity === '1'")
            assert page.locator("#tab-" + tab).evaluate("el => el.scrollWidth <= el.clientWidth")
        page.locator(".tabs .badge").click()
        assert page.locator("#tab-permissions").get_attribute("aria-selected") == "true"
        for key, tab in [("Home", "general"), ("End", "permissions"), ("ArrowRight", "general")]:
            page.keyboard.press(key)
            assert page.locator("#tab-" + tab).evaluate("el => el === document.activeElement && el.ariaSelected === 'true'")
    planner = page.get_by_role("button", name="Planner:")
    assert planner.inner_text() == "Codex · 6.1 Terra"
    page.evaluate("localStorage.setItem('flash.voice', JSON.stringify({model:'auto'}))")
    page.reload()
    assert planner.inner_text() == "Codex · 6.1 Terra"
    cursor = page.get_by_role("button", name="Cursor speed:")
    assert cursor.inner_text() == "Normal"
    for label, duration in [("Fastest", 0.25), ("Slow", 2), ("Fast", 0.5), ("Normal", 1)]:
        cursor.click()
        page.get_by_role("option", name=label, exact=True).click()
        page.wait_for_function("v => JSON.parse(localStorage.getItem('flash.voice') || '{}').motion === v", arg=duration)
        page.reload()
        assert cursor.inner_text() == label
    for model, label in [("haiku", "Claude Code"), ("gpt-6.1-terra", "Codex · 6.1 Terra")]:
        planner.click()
        assert page.get_by_role("option").count() == 2
        page.get_by_role("option", name=label, exact=True).click()
        page.wait_for_function("model => JSON.parse(localStorage.getItem('flash.voice') || '{}').model === model", arg=model)
        page.reload()
        assert planner.inner_text() == label
    page.get_by_role("tab", name="Voice").click()
    mac = page.get_by_role("switch", name="Hear the Mac")
    assert not mac.is_checked()
    mac.click()
    page.wait_for_function("JSON.parse(localStorage.getItem('flash.voice')).macSound === true")
    page.reload()
    assert mac.is_checked()
    mac.click()
    speak = page.get_by_role("switch", name="Speak replies")
    was = speak.is_checked()
    speak.click()
    assert speak.is_checked() != was
    voice = page.get_by_role("button", name="Voice:")
    assert voice.inner_text() == "Zoey"
    voice.click()
    assert page.get_by_role("option").all_inner_texts() == ["Zoey", "Harper"]
    page.get_by_role("option", name="Harper").click()
    assert page.get_by_role("button", name="Preview Harper").is_enabled()
    page.wait_for_function("JSON.parse(localStorage.getItem('flash.voice')).voice === 'harper'")
    page.reload()
    assert voice.inner_text() == "Harper"
    page.goto(page_url + "?loading")
    assert page.get_by_role("button", name="Preview Harper").is_disabled()
    assert page.get_by_text("Downloading voice and hearing · 57%").is_visible()
    assert page.get_by_role("progressbar").is_visible()
    page.goto(page_url)
    assert page.evaluate("(() => { const g = document.querySelector('.glass'); return g.scrollHeight - g.clientHeight })()") <= 0
    page.get_by_role("tab", name="Permissions").click()
    for name in ["Microphone", "App control", "Screen"]:
        assert page.locator(".row", has_text=name).get_by_role("button", name="Allow").is_visible()
    page.get_by_role("tab", name="General").click()
    page.get_by_role("button", name="History").click()
    assert page.get_by_text("Last 24 hours").is_visible()
    page.get_by_role("button", name="Back").click()
    page.goto(page_url + "?step=0")
    page.get_by_role("button", name="Continue").click()
    for head in ["Turn on the microphone", "Allow app control", "Let Flash see the screen", "Give Flash the whole Mac", "Say “Open Safari”"]:
        page.wait_for_function("t => document.querySelector('h1').innerText.replace(/\\s+/g, ' ').includes(t)", arg=head)
        page.get_by_role("button", name="Skip").click()
    page.get_by_role("tab", name="Voice").click()
    assert page.get_by_role("switch", name="Speak replies").is_visible()
    browser.close()
print("PASS • settings and onboarding")
