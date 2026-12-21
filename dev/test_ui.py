"""Offline desktop UI smoke checks. Run with python dev/test_ui.py chromium webkit.

Requires the Playwright Python package and the selected browser binaries.
Loads ui/mock.js only. No local engine, membership or Hub access is needed.
"""
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

URL = (Path(__file__).resolve().parents[1] / "ui" / "index.html").as_uri()


def check(browser):
    page = browser.new_page(viewport={"width": 1060, "height": 760})
    page.set_default_timeout(3000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.route("http**://**/*", lambda route: route.abort())

    def load(query):
        page.goto(URL + "?" + query)
        assert not errors, errors
        page.wait_for_selector("body[data-ready='1']")

    def expect(selector, text):
        actual = page.locator(selector).inner_text()
        assert text in actual, (selector, actual, text)

    load("state=squeezing&kind=ocr.rapid&credit&history&cpu&named=1&impact&theme=dark")
    expect("#headline", "Reading image text")
    expect("#blend-points", "36")
    expect("#blend-progress", "10.776%")
    assert page.locator("#blend-lanes progress").count() == 5
    assert page.locator("#blend-list .pending").count() == 1
    page.click("#btn-more")
    page.select_option("#blend-filter", "pending")
    assert page.locator("#blend-list .item:not(.labels)").count() == 1
    page.evaluate("mockReview()")
    expect("#blend-list", "No recent contributions")
    page.select_option("#blend-filter", "accepted")
    assert page.locator("#blend-list .accepted").count() == 2
    page.click("#btn-overview")
    expect("#blend-points", "37")
    expect("#blend-progress", "10.862%")
    expect("#blend-count", "126")
    assert page.locator("#blend-meter").evaluate("m => m.value === 126 && m.max === 1160")
    page.click("#btn-theme")
    assert page.locator("html").get_attribute("data-theme") == "light"
    page.click("#btn-computer")
    assert page.is_visible("#tiers")
    page.click("#btn-settings")
    assert page.is_visible("#settings")
    page.click("#settings-back")
    page.click("#btn-overview")
    page.click("#btn-go")
    expect("#headline", "Ready")
    page.click("#btn-go")
    page.wait_for_function("document.querySelector('#app').dataset.state === 'squeezing'")
    page.evaluate("mockOrange()")
    expect("#blend-points", "37")
    page.click("#btn-guide")
    page.click("#guide-next")
    page.click("#btn-skip")
    assert page.is_visible("#btn-go")
    load("state=join")
    assert page.is_visible("#btn-join") and not page.is_visible("#btn-overview")
    page.evaluate("() => {window.squeezeMock = msg => window.command = msg.cmd}")
    page.click("#restore-open")
    page.fill("#recovery-input", "invalid")
    page.click("#recovery-confirm")
    expect("#recovery-note", "full SQZR")
    assert not page.evaluate("window.command")
    page.fill("#recovery-input", "SQZR-" + "0" * 32)
    page.click("#recovery-confirm")
    assert page.evaluate("window.command") == "restore"
    assert not page.input_value("#recovery-input")
    page.evaluate("window.recoveryResult({ok:true,restore:true,message:'Restored'})")
    expect("#recovery-title", "Juicer restored")
    page.click("#recovery-close")
    load("view=settings")
    page.evaluate("() => {window.squeezeMock = msg => window.command = msg.cmd}")
    page.click("#issue-open")
    page.click("#recovery-confirm")
    assert page.evaluate("window.command") == "issue_recovery"
    page.evaluate("window.recoveryResult({ok:true,restore:false,message:'test-only'})")
    expect("#recovery-output", "test-only")
    page.click("#recovery-close")
    page.wait_for_function("!document.querySelector('#recovery-output').textContent")
    load("first")
    expect("#blend-points", "0")
    expect("#blend-progress", "–")
    assert not page.is_visible("#blend-meter")
    load("state=standing+by&metal&credit")
    expect("#blend-count", "discovery windows")
    assert not errors, errors
    page.close()


if __name__ == "__main__":
    with sync_playwright() as api:
        for engine in sys.argv[1:] or ["chromium"]:
            browser = getattr(api, engine).launch()
            try:
                check(browser)
                print(engine, "passed")
            finally:
                browser.close()
