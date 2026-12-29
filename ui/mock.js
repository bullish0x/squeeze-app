// Browser-only stand-in for the Rust side, for looking at the window without building the app.
// Not embedded in the app. Open ui/index.html?state=squeezing&theme=light&view=settings&step=2
(() => {
  const q = new URLSearchParams(location.search);
  const now = Math.floor(Date.now() / 1000);
  const ev = (ago, text) => { const at = now - ago; const d = new Date(at * 1000); return { at, time: d.toTimeString().slice(0, 5), text }; };
  const ladder = [
    { tier: 0, label: "CPU only", adds: [{ label: "Check archived links", live: true }] },
    { tier: 1, label: "Small GPU (4-7 GB)", adds: [{ label: "Read text in pictures", live: true }] },
    { tier: 2, label: "Mid GPU (8-11 GB)", adds: [{ label: "Read archived posts", live: true }, { label: "Answer Ask questions", live: false }] },
    { tier: 3, label: "Large GPU (12-19 GB)", adds: [{ label: "Describe videos", live: false }] },
    { tier: 4, label: "Max GPU (20 GB+)", adds: [{ label: "Long threads in one go", live: false }] },
  ];
  const state = {
    configured: true, state: q.get("state") || "ready", failed: null, exited: false, progress: null,
    events: [ev(60, "Squeezed an orange in 41 seconds"), ev(130, "Squeezed an orange in 38 seconds"), ev(900, "No oranges waiting for this computer. It checks again on its own."),
      ev(1500, "Squeezing with qwen3.5:9b-q4_K_M"), ev(90000, "Stopped"), ev(91000, "Squeezed an orange in 44 seconds"), ev(200000, "Joined the Squeeze as Mid GPU (8-11 GB)")],
    session_done: +(q.get("done") || 2), now,
    me: { device_id: "J-3BE600148F", linked: !!q.get("linked"), points: 832, jobs_done: 184, hours_given: 6.4, tier: 2, username: q.get("named") ? "pulpfiction" : null, tag: "4821",
      badges: [{ label: "Founding juicer" }], streak: 4, week: { rank: 7, oranges: 31, next: { gap: 3, name: "zestlord" } } },
    ladder, tier: 2, gpu: "NVIDIA GeForce RTX 3080 · 10 GB", vram_mb: 10240, line: null,
    config: { hub: "https://gpu.tanggang.life", token: "x", name: "", mode: "both", max_jobs_per_hour: 0, idle_only: false, idle_minutes: 10, hours: "",
      paused: false, start_when_idle: false, pause_on_battery: true, pause_for_games: true, vram_cap_mb: 0, start_ollama: true, ollama: "",
      keep_activity_days: 7, theme: q.get("theme") || "", answer_ask: true, squeeze_archive: true, squeeze_images: q.get("member") === "ready", squeeze_upscale: false },
    // ?member=ready|downloading|error shows "What I squeeze" in that state.
    member: [
      { name: "image", label: "Images", possible: true, hub_open: true, model: "Z-Image Turbo", ready: q.get("member") === "ready", missing: 7704727603, total: 7704727603, program: "image runner (CUDA)",
        ...(q.get("member") === "downloading" ? { install: { done: 2310000000, total: 7704727603, running: true, error: null } } : {}),
        ...(q.get("member") === "error" ? { install: { done: 0, total: 7704727603, running: false, error: "the download stopped. Try again to pick up where it left off" } } : {}) },
      { name: "upscale", label: "Upscaling", possible: true, hub_open: true, model: "Real-ESRGAN x4plus", ready: false, missing: 45474481, total: 45474481, program: "upscaler" },
      { name: "3d", label: "3D models", why: "Coming later" },
    ],
    version: "0.9.0", installed_note: null, guide_seen: !q.get("view") || q.get("view") !== "guide", name_msg: null, utc_offset_min: -new Date().getTimezoneOffset(), backend: "cuda", models: { state: "match", detail: "Models match the archive." },
    test: { view: q.get("view") || "", step: +(q.get("step") || 1), theme: "" },
  };
  if (q.has("timings")) state.timings = [{kind: "http.check", samples: 11, median_ms: 326}, {kind: "ollama.chat", samples: 6, median_ms: 23580}];
  if (q.has("credit")) {
    state.me.points = 36;
    state.me.quality = { accepted: 12, pending: 1, returned: 2 };
    state.me.archive = { done: 6820, total: 9125 };
    if (q.has("history")) {
      state.me.archive = {done: 125, total: 1160, lanes: {
        discovery:{done:90,total:1000}, ocr:{done:10,total:80}, rapid:{done:6,total:40}, matching:{done:11,total:20}, links:{done:8,total:20}
      }};
      state.me.history = [
        {at:now-20,type:"archive.match",quality:"pending",points:0,leads:0,findings:0},
        {at:now-180,type:"ocr.glm",quality:"accepted",points:2,leads:1,findings:0},
        {at:now-3700,type:"http.check",quality:"returned",points:0,leads:0,findings:0}
      ];
    }
    state.last_receipt = "Job submitted for review · 0 oranges credited · up to 3 oranges if accepted";
    state.events.unshift(ev(20, "Job submitted for review · 0 oranges credited · up to 3 oranges if accepted · 5 s"));
  }
  if (q.has("first")) { state.me.jobs_done = 0; state.me.points = 0; state.session_done = 0; }
  if (q.has("impact")) state.me.impact = { jobs: 24, seconds: 3960, leads: 3, findings: 1, week_jobs: 10, week_seconds: 1260, week_leads: 2, week_findings: 1, by_type: [{ type: "links", jobs: 24 }] };
  if (q.has("metal")) Object.assign(state, { gpu: "Apple M4 · 24 GiB", vram_mb: 24576, backend: "metal", tier: 3 });
  state.hub_health = "Connected";
  state.current_kind = q.get("kind") || "";
  if (q.has("cpu")) {
    Object.assign(state, { tier:0, gpu:"", vram_mb:0, backend:"cpu" });
    Object.assign(state.config, { mode:"cpu", squeeze_archive_match:true, rapid_ocr:true });
  }
  if (q.has("update")) state.update = { version: "0.9.1", url: "https://github.com/bullish0x/squeeze-app/releases/latest", notes: "More reliable result delivery", how: "Open the release page for the Windows installer." };
  if (state.state === "join") { state.configured = false; state.config = null; state.me = null; state.events = []; }
  if (state.state === "in line") state.line = [3, 24];
  if (state.state === "stopped") state.failed = "Ollama didn't answer on this computer. Start it again, or see Help.";
  if (state.state === "paused") state.events.unshift(ev(5, "Paused while a game is running"));
  if (state.state === "starting") state.progress = [38, "qwen2.5vl:7b"];
  const push = () => window.squeeze.render(JSON.parse(JSON.stringify(state)));
  window.squeezeMock = (m) => {
    if (m.cmd === "start" || m.cmd === "again") { state.state = "starting"; state.failed = null; push(); setTimeout(() => { state.state = "squeezing"; push(); }, 1500); }
    else if (m.cmd === "stop") { state.state = "ready"; state.events.unshift(ev(0, "Stopped")); push(); }
    else if (m.cmd === "config") { state.config = m.config; push(); }
    else if (m.cmd === "name") { state.me.username = m.name || null; state.name_msg = [true, m.name ? `Saved. You're @${m.name} #4821 on the board.` : "Name removed. You're Juicer #4821 on the board."]; push(); }
    else if (m.cmd === "check_update") { state.update_status = state.update ? "Update available" : "You are up to date"; push(); }
    else if (m.cmd === "clear_activity") { state.events = []; push(); }
    else if (m.cmd === "join") { state.state = "getting ready"; push(); setTimeout(() => { state.state = "ready"; state.configured = true; state.ready_note = "Ollama and the archive model are ready. Press Start when you want this computer to squeeze."; push(); }, 800); }
    else if (m.cmd === "open") console.log("open", m.url);
    else if (m.cmd === "kind") {
      const k = state.member.find((x) => x.name === m.kind);
      state.config[m.kind === "image" ? "squeeze_images" : "squeeze_upscale"] = m.on;
      if (m.on && !k.ready) {
        k.install = { done: 0, total: k.missing, running: true, error: null };
        const tick = setInterval(() => { if (!k.install || !k.install.running) return clearInterval(tick); k.install.done += k.missing / 12;
          if (k.install.done >= k.missing) { clearInterval(tick); delete k.install; k.ready = true; k.missing = 0; } push(); }, 400);
      } else if (!m.on && k.install) delete k.install;
      push();
    } else if (m.cmd === "remove_kind") { const k = state.member.find((x) => x.name === m.kind); k.ready = false; k.missing = k.total; push(); }
  };
  window.mockReview = () => {
    const me = state.me;
    const row = me?.history?.find(r => r.quality === "pending");
    if (!row) return;
    row.quality = "accepted"; row.points = 1;
    me.quality.pending--; me.quality.accepted++; me.points++;
    me.archive.done++; me.archive.lanes.matching.done++;
    push();
  };
  window.mockOrange = () => { state.session_done++; state.events.unshift(ev(0, `Squeezed an orange in ${30 + Math.floor(Math.random() * 20)} seconds`)); state.now = Math.floor(Date.now() / 1000); push(); };
  push();
  if (q.get("auto")) setInterval(window.mockOrange, 6000);
})();
