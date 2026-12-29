"""Offline UI regression checks on the actual APK. Requires Playwright Chromium."""
from pathlib import Path
import sys
from zipfile import ZipFile
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parent.parent
with ZipFile(root / "target" / ("squeeze-android.apk" if "--release" in sys.argv else "squeeze-android-private.apk")) as apk:
    html = apk.read("assets/mobile.html").decode()

with sync_playwright() as pw:
    browser = pw.chromium.launch()
    page = browser.new_page(reduced_motion="reduce", offline=True)
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.set_content(html)
    page.evaluate("window.Native = {send: msg => window.lastCommand = JSON.parse(msg)}")
    def render(**props):
        page.evaluate("state => window.squeeze.render(state)", dict(state, **props))
        assert not errors, errors

    def fits():
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        overflow = page.evaluate("""() => Array.from(document.querySelectorAll(
            '.bar,section:not(#hero),#title,.item,.stats,#controls,.row,button')).filter(
              el => el.clientWidth && el.scrollWidth > el.clientWidth + 2
            ).map(el => [el.id || el.className,el.textContent.slice(0,35), el.scrollWidth,el.clientWidth])""")
        assert not overflow, (page.viewport_size, overflow)

    el = lambda key: page.locator("#" + key)
    profile = dict(device_id="J-A001B002C0", username="Example_Long_Name_20", tag="abc1", points=125, jobs_done=127,
                   quality=dict(pending=2), week=dict(rank=4, oranges=125),
                   archive=dict(done=18,total=80,lanes={}),
                   history=[dict(type="archive.match",quality="pending",points=0,at=1797889030)])
    state = dict(joined=True, background=True, connected=True, submitted=14,
                 mode="gpu", route="GPU", me=profile, status="Submitted for archive review.")
    for width in (320, 360, 390, 430, 600):
        page.set_viewport_size(dict(width=width, height=800))
        for light in (False, True):
            state["light"] = light
            render(joined=False, me=None)
            assert el("session-help").is_hidden()
            el("restore").click()
            assert page.evaluate("window.lastCommand")==dict(cmd="restore")
            render(restoring=True,me=None)
            assert el("retry-restore").is_visible() and el("start").is_disabled()
            render(joined=False,me=None)
            fits()
            render(running=True, remaining="03:42")
            page.evaluate("document.fonts.ready")
            assert "lock your phone" in el("session-help").inner_text()
            assert "Keep app open" not in page.locator("body").inner_text()
            assert "14 submitted" in el("engine").inner_text()
            assert el("progress").inner_text() == "22.500%"
            assert "J-A001B002C0" in el("device-id").inner_text()
            assert el("pending-count").is_visible()
            fits()
            if len(sys.argv)>1 and not sys.argv[1].startswith("--") and width==360:
                render(running=True, remaining="03:42", me=dict(profile, username=None))
                page.screenshot(path=str(Path(sys.argv[1])/("new-light.png" if light else "new-dark.png")))
            render(running=True, waiting=True)
            assert "Waiting" in el("title").inner_text()
            assert page.locator(".scan").is_hidden()
            render(running=True, route="CPU fallback")
            assert "CPU fallback" in el("engine").inner_text()
            fits()
            render(ended=True, status="This key no longer works.")
            assert el("start").is_hidden() and el("again").is_visible()
            el("again").click()
            assert page.evaluate("window.lastCommand")==dict(cmd="forget")
            fits()
            assert el("update").is_hidden()
            render(version="0.9.3", updateVersion="0.9.4")
            assert el("version").inner_text()=="The Squeeze 0.9.3" and "0.9.4" in el("update").inner_text()
            el("update").click()
            assert page.evaluate("window.lastCommand")==dict(cmd="update")
            fits()
            render(background=False)
            assert "Keep" in el("session-help").inner_text()
            assert el("session-label").inner_text()=="Keep app open"
            assert el("session-caption").inner_text()=="Last session"
            assert el("start").bounding_box()["y"] <= el("timer").bounding_box()["y"] < el("start").bounding_box()["y"]+40
            fits()
            render(me=None)
            el("settings").click()
            assert el("save-name").is_disabled() and el("name").is_disabled()
            render()
            assert el("name").input_value()==profile["username"]
            assert el("issue").is_enabled()
            el("crate").click()
            assert page.evaluate("window.lastCommand")==dict(cmd="pair",value=dict(action="status"))
            page.evaluate("reply => window.pairReply(reply)", dict(crate="C-1", name=None, tag="abc1", owner=True, points=125, pending=None,
                devices=[dict(device="J-A001B002C0", primary=True, self=True, points=125, jobs=127, ref=None)]))
            crate = page.locator("dialog.sq-pair")
            crate.get_by_text("Create pairing code").wait_for()
            assert "J-A001B002C0" in crate.inner_text() and crate.evaluate("e => e.scrollWidth <= e.clientWidth + 2")
            assert page.evaluate("window.squeeze.back()") and crate.is_hidden() and el("crate").is_visible()
            render(me=dict(profile,linked=True))
            assert el("name").is_disabled() and "primary" in el("name-help").inner_text()
            render(me=dict(profile,recovery_ready=True))
            assert "Replace" in el("issue").inner_text()
            assert el("save-name").is_disabled()
            el("name").fill("Testing")
            render()
            assert el("name").input_value()=="Testing" and el("save-name").is_enabled()
            assert el("background").is_checked() and "lock your phone" in el("background-help").inner_text()
            el("background").click()
            assert page.evaluate("window.lastCommand")==dict(cmd="background",value=False)
            assert el("background").is_checked()
            render(background=False)
            assert not el("background").is_checked() and "Keep" in el("background-help").inner_text()
            fits()
            render(running=True)
            assert el("background").is_disabled()
            assert el("issue").is_disabled() and el("crate").is_disabled()
            if len(sys.argv)>1 and not sys.argv[1].startswith("--") and width==360 and not light:
                render(me=dict(profile,username=None), status="Background sessions enabled.")
                el("name").fill("")
                page.screenshot(path=str(Path(sys.argv[1])/"settings-preview.png"),full_page=True)
            el("back").click()
            render(me=dict(profile,quality=dict(pending=0),points=127))
            assert el("pending-count").is_hidden() and el("points").inner_text()=="127"
            el("history").click()
            el("back").click()
            assert not el("pop").evaluate("e=>e.classList.contains('go')")
            el("board").click()
            render(boardData=dict(rows=[dict(rank=4,name=profile["username"],tag="abc1",oranges=125,tier="CPU")]))
            fits()
            el("back").click()
    assert not errors, errors
    browser.close()
    print("Packaged UI passed at five widths in both themes.")
