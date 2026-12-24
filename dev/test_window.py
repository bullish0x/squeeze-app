#!/usr/bin/env python3
"""Windows only: opens and closes the real app window in many ways and checks that it is always gone afterwards.

    python dev/test_window.py target/debug/squeeze.exe [newer.exe]

Do not run this on a computer someone is using: windows open and close by themselves, and it needs every other
copy of The Squeeze closed. GitHub runs it on every pull request. With a second, newer build it also checks that
an older download opens the installed newer app and never replaces it.
"""
import ctypes
import hashlib
import json
import os
import shutil
import subprocess as sp
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

user = ctypes.windll.user32
seen = []


class Hub(BaseHTTPRequestHandler):
    """Never has a job. Remembers when an app hands its place back."""

    def reply(self):
        body = self.rfile.read(int(self.headers.get("content-length") or 0))
        if b'"leave":true' in body:
            seen.append("leave")
        out = b'{"job":null,"retry_after":2,"reason":"nothing waiting"}'
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    do_GET = do_POST = reply

    def log_message(self, *a):
        pass


server = ThreadingHTTPServer(("127.0.0.1", 0), Hub)
threading.Thread(target=server.serve_forever, daemon=True).start()


def windows(pid):
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def each(h, _):
        owner = ctypes.c_ulong()
        user.GetWindowThreadProcessId(ctypes.c_void_p(h), ctypes.byref(owner))
        if owner.value == pid and user.IsWindowVisible(ctypes.c_void_p(h)):
            box = (ctypes.c_long * 4)()
            user.GetWindowRect(ctypes.c_void_p(h), box)
            found.append((h, box[2] - box[0]))
        return True

    user.EnumWindows(each, None)
    return found


def copies():
    out = sp.run(["tasklist", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout.lower()
    return [line for line in out.splitlines() if "squeeze" in line]


def settings():
    folder = tempfile.mkdtemp(prefix="squeeze-test-")
    with open(folder + "/config.json", "w") as f:
        json.dump(dict(hub=f"http://127.0.0.1:{server.server_port}", token="test-token", name="t", max_jobs_per_hour=0,
                       idle_only=False, idle_minutes=10, hours="", paused=False, mode="cpu", squeeze_archive_match=True,
                       pause_for_games=False, answer_ask=False), f)
    open(folder + "/guide-seen", "w").write("1")
    return folder


def start(exe, folder, **env):
    return sp.Popen([exe, "--window"], env={**os.environ, "SQUEEZE_CONFIG_DIR": folder, "SQUEEZE_DATA_DIR": folder, **env})


def window_of(app, seconds=40):
    """The app's main window. Its notice that another copy is running is much smaller."""
    until, found = time.time() + seconds, []
    while time.time() < until:
        found = windows(app.pid)
        for handle, width in found:
            if width > 700:
                return handle
        time.sleep(0.05)
    app.kill()
    raise SystemExit(f"FAILED: the app's window did not open. Windows seen: {found}, still running: {app.poll()}")


def check(name, wait=3.0, juicing=False, minimized=False, limit=6.0, **env):
    assert not copies(), "another copy is open: " + str(copies())
    seen.clear()
    if juicing:
        env["SQUEEZE_TEST_START"] = "1"
    app = start(exe, settings(), SQUEEZE_NO_INSTALL="1", **env)
    handle = window_of(app)
    if minimized:
        user.ShowWindow(ctypes.c_void_p(handle), 6)
    time.sleep(wait)
    began = time.time()
    user.PostMessageW(ctypes.c_void_p(handle), 0x10, 0, 0)
    while app.poll() is None and time.time() - began < 15:
        time.sleep(0.02)
    took = time.time() - began
    if app.poll() is None:
        app.kill()
    time.sleep(0.3)
    left = copies()
    ok = took < limit and not left and (not juicing or "leave" in seen)
    print(f"{'ok    ' if ok else 'FAILED'} {name}: closed in {took:.1f} s{', left ' + str(left) if left else ''}", flush=True)
    return ok


def old_download(newer):
    home = tempfile.mkdtemp(prefix="squeeze-home-")
    installed = os.path.join(home, "Programs", "TangGangSqueeze", "TheSqueeze.exe")
    os.makedirs(os.path.dirname(installed))
    shutil.copy(newer, installed)
    digest = lambda: hashlib.sha256(open(installed, "rb").read()).hexdigest()
    before = digest()
    app = start(exe, settings(), LOCALAPPDATA=home)
    until = time.time() + 40
    while app.poll() is None and time.time() < until:
        time.sleep(0.2)
    time.sleep(2)
    opened = sp.run(["tasklist", "/fi", "imagename eq TheSqueeze.exe", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout
    ok = app.poll() == 0 and before == digest() and "TheSqueeze.exe" in opened
    print("ok    " if ok else "FAILED", "an old download opens the newer installed app and leaves it alone", flush=True)
    sp.run(["taskkill", "/f", "/im", "TheSqueeze.exe"], capture_output=True)
    if app.poll() is None:
        app.kill()
    return ok


exe = os.path.abspath(sys.argv[1])
repeat = int(os.environ.get("REPEAT", "1"))
results = []
for _ in range(repeat):
    results += [check("ready"), check("minimized", minimized=True), check("juicing", wait=8, juicing=True)]
    results += [check(f"right after opening +{i * 0.25:.2f} s", wait=i * 0.25) for i in range(8)]
results.append(check("stuck while closing", limit=11, SQUEEZE_TEST_STUCK="1"))
if len(sys.argv) > 2:
    results.append(old_download(os.path.abspath(sys.argv[2])))
if os.environ.get("LONG"):
    results.append(check("open for a while", wait=float(os.environ["LONG"])))
print(f"{sum(results)} of {len(results)} passed")
sys.exit(not all(results))
