from playwright.sync_api import sync_playwright
import os, pathlib

page_url = pathlib.Path("Preview.html").resolve().as_uri()
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.environ.get("CHROMIUM"), headless=True)
    page = browser.new_page(viewport={"width": 400, "height": 500})
    page.goto(page_url)
    speak = page.get_by_role("switch", name="Speak replies")
    was = speak.is_checked()
    speak.click()
    assert speak.is_checked() != was
    page.get_by_role("radio", name="Male", exact=True).click()
    assert page.get_by_role("radio", name="Male", exact=True).is_checked()
    assert page.evaluate("(() => { const g = document.querySelector('.glass'); return g.scrollHeight - g.clientHeight })()") <= 0
    page.goto(page_url + "?step=0")
    page.get_by_role("button", name="Continue").click()
    page.get_by_role("button", name="Skip").click()
    page.get_by_role("button", name="Skip").click()
    page.get_by_role("button", name="Skip").click()
    assert page.get_by_role("switch", name="Speak replies").is_visible()
    browser.close()
print("PASS • settings and onboarding")
