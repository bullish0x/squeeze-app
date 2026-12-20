#!/usr/bin/env python3
"""A stand-in hub for trying the Squeeze app without the real one. Python 3.9+, standard library only.

It hands out two kinds of practice jobs: a link check (one HEAD request to https://example.com/) and, if the
app offers the test model, a short chat through your own Ollama. Results are printed here and then thrown away.

    python dev/mock_hub.py                      # listens on http://127.0.0.1:8787 (this computer only)
    python dev/mock_hub.py --model qwen3:0.6b --tier 2 --port 8787

Then, in another terminal, with a separate settings folder so a real setup is never touched:

    SQUEEZE_CONFIG_DIR=./tmp/config SQUEEZE_DATA_DIR=./tmp/data \\
      cargo run -- setup --hub http://127.0.0.1:8787 --code SQZ-TEST
    SQUEEZE_CONFIG_DIR=./tmp/config SQUEEZE_DATA_DIR=./tmp/data cargo run -- run

See CONTRIBUTING.md for the same steps on Windows.
"""
import argparse
import itertools
import json
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TIERS = ["CPU only", "Small GPU (4-7 GB)", "Mid GPU (8-11 GB)", "Large GPU (12-19 GB)", "Max GPU (20 GB+)"]
TOKEN = "test-token"


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--port", type=int, default=8787)
    ap.add_argument("--model", default="qwen3:0.6b", help="the Ollama model the practice chat jobs use (small is fine)")
    ap.add_argument("--tier", type=int, default=2, choices=range(len(TIERS)), help="the tier this test computer gets")
    opts = ap.parse_args()
    state = {"done": 0, "seconds": 0.0, "last": 0.0}
    ids = itertools.count(1)
    kinds = itertools.cycle(["http.check", "ollama.chat"])

    def me():
        return {"jobs_done": state["done"], "hours_given": round(state["seconds"] / 3600, 2), "tier": opts.tier,
                "tier_label": TIERS[opts.tier], "username": None, "tag": "0001", "badges": [], "streak": 0}

    def needs():
        return {
            "models": [{"model": opts.model, "min_tier": 1, "used_for": "Practice jobs from the mock hub", "digests": []}],
            "ladder": [{"tier": i, "label": label, "adds": [{"label": "Practice chat" if i == 1 else "Check links", "live": True,
                                                              **({"model": opts.model} if i == 1 else {})}] if i <= 1 else []}
                       for i, label in enumerate(TIERS)],
        }

    def next_job(body):
        if body.get("paused") or body.get("fresh"):
            return None
        # One practice job every 10 seconds at most, so the link checks stay polite to example.com.
        if time.monotonic() - state["last"] < 10:
            return None
        state["last"] = time.monotonic()
        offered = {m.get("name") for m in body.get("models") or [] if isinstance(m, dict)}
        for _ in range(2):
            kind = next(kinds)
            job_id = f"job{next(ids)}"
            if kind == "http.check":
                return {"id": job_id, "kind": kind, "lease_seconds": 120, "input": {"url": "https://example.com/"}}
            if opts.model in offered:
                return {"id": job_id, "kind": kind, "model": opts.model, "lease_seconds": 300,
                        "input": {"model": opts.model, "options": {"num_predict": 64},
                                  "messages": [{"role": "user", "content": "In one short sentence: why do oranges make good juice?"}]}}
        return None

    class Handler(BaseHTTPRequestHandler):
        def reply(self, code, value):
            data = json.dumps(value).encode()
            self.send_response(code)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def body(self):
            n = int(self.headers.get("content-length") or 0)
            try:
                return json.loads(self.rfile.read(n) or b"{}")
            except ValueError:
                return {}

        def authed(self):
            if self.headers.get("authorization") == f"Bearer {TOKEN}":
                return True
            self.reply(401, {"error": "unknown key"})
            return False

        def do_GET(self):
            if self.path == "/v1/needs":
                return self.reply(200, needs())
            if not self.authed():
                return None
            if self.path == "/v1/me":
                return self.reply(200, me())
            if self.path == "/v1/runner/catalog":
                return self.reply(200, {"models": []})  # member work (pictures, upscaling) isn't mocked
            return self.reply(404, {"error": "not in the mock hub"})

        def do_POST(self):
            body = self.body()
            if self.path == "/v1/register":
                return self.reply(200, {"token": TOKEN, "tier_label": TIERS[opts.tier]})
            if not self.authed():
                return None
            parts = self.path.strip("/").split("/")
            if self.path == "/v1/jobs/next":
                job = next_job(body)
                if job:
                    print(f"-> {job['id']} {job['kind']}", flush=True)
                    return self.reply(200, {"me": me(), "job": job})
                return self.reply(200, {"me": me(), "job": None, "reason": "no practice job right now", "retry_after": 15})
            if len(parts) == 4 and parts[:2] == ["v1", "jobs"] and parts[3] == "heartbeat":
                return self.reply(200, {})
            if len(parts) == 4 and parts[:2] == ["v1", "jobs"] and parts[3] == "result":
                if "error" not in body:
                    state["done"] += 1
                    state["seconds"] += float(body.get("seconds") or 0)
                print(f"<- {parts[2]} {json.dumps(body)[:300]}", flush=True)
                return self.reply(200, {"ok": True, "completed": "error" not in body, "me": me()})
            if self.path == "/v1/me/name":
                return self.reply(200, {"ok": True})
            return self.reply(404, {"error": "not in the mock hub"})

        def log_message(self, *_):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", opts.port), Handler)
    print(f"Mock hub on http://127.0.0.1:{opts.port}, tier {opts.tier}, practice model {opts.model}. Ctrl+C stops it.", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
