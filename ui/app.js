// The Squeeze window. Rust owns the engine, the config and the hub; it pushes the whole state here with
// window.squeeze.render(state) whenever something changes, and this page sends back what the juicer pressed.
(() => {
"use strict";

const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const icon = (id) => `<svg aria-hidden="true"><use href="#i-${id}"/></svg>`;

const TIERS = ["CPU only", "Small", "Mid", "Large", "Max"];
const CAPS = [3000, 4000, 7500, 12000];
const tierCap = (tier, backend) => backend === "metal" ? Math.ceil(CAPS[tier] * 3 / 2) : CAPS[tier];
// First run shows one short screen; How it works opens the full four-step guide.
let guideFull = false;
const guideSteps = () => (guideFull ? GUIDE.length : 1);
const MODE = { ready: 0, starting: 1, "getting ready": 1, "standing by": 2, squeezing: 3, paused: 4, "in line": 5, stopped: 6, join: 2 };
const WORKING = new Set(["starting", "standing by", "squeezing", "in line"]);

function send(cmd, extra = {}) {
  const msg = JSON.stringify({ cmd, ...extra });
  if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(msg);
  else if (window.squeezeMock) window.squeezeMock(JSON.parse(msg));
}

// ---------- helpers carried over from the old window ----------
function tierParts(label) {
  const name = label.split(" (")[0].replace(" GPU", "");
  const range = (label.split("(")[1] || "").replace(")", "").replace("-", "–");
  return [name, range];
}
const tierOfMb = (mb) => (mb >= 19000 ? 4 : mb >= 12000 ? 3 : mb >= 7500 ? 2 : mb >= 4000 ? 1 : 0);
const plural = (n) => (n === 1 ? "1 orange" : `${n} oranges`);
function needsText(range) {
  const d = (range.match(/^\d+/) || [""])[0];
  return d ? `Needs ${d} GB+` : "Needs a bigger card";
}
const FALLBACK_LADDER = ["CPU only", "Small GPU (4-7 GB)", "Mid GPU (8-11 GB)", "Large GPU (12-19 GB)", "Max GPU (20 GB+)"].map((label, tier) => ({ tier, label }));
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
function dayLabel(day, today) {
  if (today - day === 0) return "Today";
  if (today - day === 1) return "Yesterday";
  const d = new Date(day * 86400000);
  return `${MONTHS[d.getUTCMonth()]} ${d.getUTCDate()}`;
}
// Which system the app runs on (from Rust); the browser preview counts as Windows.
const MENU_STEP = {
  windows: "The Squeeze adds itself to your Start menu.",
  macos: "After the Terminal install, The Squeeze lives in ~/.squeeze and can open from ~/Applications.",
  linux: "The Squeeze adds itself to your app menu. The Terminal install also keeps a copy in ~/.squeeze.",
};
function usableMb(mb, backend) {
  return backend === "metal" ? Math.floor((mb || 0) * 2 / 3) : (mb || 0);
}
const shortGpu = (g) => g.replace(/^NVIDIA GeForce |^NVIDIA |^AMD Radeon |^Intel\(R\) /, "");
function hoursText(h) { return h == null ? null : h < 10 ? h.toFixed(1) : String(Math.round(h)); }

// ---------- state ----------
let activityFilter = "all";
let S = null;                 // the last state from Rust
let view = null;              // main | guide | settings
let step = 0;                 // guide step
let lastDone = null;          // session_done seen last, to fire the burst
let localJoinError = "";
let themePref = "";
let shownHead = "", shownDetail = "";
let eventsSig = "";
let settingsBuilt = false;
let settingsSig = "";

const app = $("#app");

// ---------- theme ----------
const mqLight = window.matchMedia("(prefers-color-scheme: light)");
function applyTheme() {
  const pref = (S && S.test && S.test.theme) || themePref || "dark";
  const light = pref === "light" || (pref === "system" && mqLight.matches);
  const want = light ? "light" : "dark";
  if (document.documentElement.dataset.theme !== want) {
    document.documentElement.dataset.theme = want;
    send("theme", { dark: !light });
  }
}
mqLight.addEventListener("change", applyTheme);

// ---------- the press ----------
// The scene is inline SVG in index.html, moved by CSS keyed off data-mode. No runtime, no watermark.
const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
function syncPress() {
  const demo = view === "guide" && (!guideFull || step === 0 || step === 2);
  $("#scene").dataset.mode = demo ? 3 : MODE[S?.state] ?? 0;
}

function burst() {
  if (reduceMotion.matches) return;
  const pop = $("#pop");
  pop.classList.remove("go"); void pop.offsetWidth; pop.classList.add("go");
  const n = $("#t-session");
  n.classList.remove("bump"); void n.offsetWidth; n.classList.add("bump");
}

// ---------- render ----------
function setText(el, text, animate) {
  if (el.textContent === text) return;
  el.textContent = text;
  if (animate) { el.classList.remove("swap"); void el.offsetWidth; el.classList.add("swap"); }
}

function chipWord(st) {
  return { squeezing: "Squeezing", "standing by": "Waiting for work", starting: "Waiting for work", "getting ready": "Getting models",
    paused: "Paused", "in line": "In line", stopped: "Needs attention" }[st] || "Ready";
}

function detailText() {
  const st = S.state, ev = S.events || [];
  if (S.failed) return S.failed;
  if (S.exited) return "The Squeeze stopped unexpectedly. Start it again, or see Help.";
  if (st === "ready") return S.ready_note || "Press Start to add this computer's spare power to the pool. Nothing runs until you do.";
  if (S.progress) return `Downloading ${S.progress[1]}. This happens once.`;
  if (st === "squeezing") {
    const current = {
      "archive.match": "Looking for duplicate posts with this computer's processor.",
      "ocr.rapid": "Reading image text on your CPU.",
      "http.check": "Checking an archived link.",
      "ollama.chat": "Running an archive model job.",
      "ollama.decide": "Reading the chat around an unclear post.",
      "member.image": "Running an image job.",
      "member.upscale": "Running an upscale job.",
    };
    return `${current[S.current_kind] || "Working on an archive job."} Stop any time, or close this window.`;
  }
  if (st === "standing by") {
    const c = S.config || {};
    if (c.squeeze_archive && c.rapid_ocr && ["cpu", "both"].includes(c.mode)) return "Waiting for eligible jobs. CPU image text is configured.";
    if (c.squeeze_archive && c.squeeze_archive_match && ["cpu", "both"].includes(c.mode)) return "Ready to spot duplicate posts and do other jobs. It checks again automatically.";
    if (c.squeeze_archive && ["cpu", "both"].includes(c.mode)) return "Waiting for eligible jobs. Turn on Spot duplicate posts in Settings to get more of them.";
    return "Ready and waiting for jobs that fit this computer.";
  }
  if (st === "in line") {
    const [place, seats] = S.line || [1, 24];
    return `The alpha has ${seats} seats for now, and they're all squeezing. You're #${place} in line, and your seat opens on its own when someone steps away. More seats open in steps as results come in. Keep this window open.`;
  }
  if (st === "paused") { const last = ev[0] ? ev[0].text : ""; return last ? `${last}. It carries on by itself.` : "Paused for now. It carries on by itself."; }
  if (st === "getting ready") {
    const last = ev.find((e) => e.text.startsWith("Getting ready")) || ev[0];
    return last ? `${last.text}. Downloads finish here before any archive work starts.` : "Downloading the models this tier needs before archive work starts.";
  }
  return "Checking Ollama and the model…";
}

const archiveLanes = [
  ["discovery", "Discovery windows"], ["ocr", "Image text"], ["matching", "Duplicate checks"],
  ["links", "Link checks"], ["rapid", "CPU image text"],
];
const contributionKinds = {
  "archive.match": "Duplicate check", "ocr.glm": "Image text", "ocr.rapid": "CPU image text",
  "http.check": "Link check", "discovery.text": "Archive reading", "ollama.chat": "Archive reading",
  "discovery.visual": "Visual reading", "grok.read": "Archive lead review", "review.long": "Archive review",
  "review.deep": "Archive review", "review.context": "Chat reading", member: "Member job", "member.image": "Image job", "member.upscale": "Upscale job",
};
const contributionStates = {
  accepted: "Accepted", pending: "Pending review", returned: "Returned",
  failed: "Failed", direct: "Credited", legacy: "Historical",
};
const count = (value) => Number.isSafeInteger(value) && value >= 0;
const validProgress = (part) => part && count(part.done) && count(part.total) && part.total > 0 && part.done <= part.total;
function progressPercent({done, total}) {
  if (done === total) return "100%";
  const denominator = BigInt(total);
  const units = Math.min(99999, Number((BigInt(done) * 100000n + denominator / 2n) / denominator));
  return done > 0 && units === 0 ? "<0.001%" : `${(units / 1000).toFixed(3)}%`;
}

let page = "overview";
let started = null;
function updateElapsed() {
  const seconds = started == null ? 0 : Math.max(0, Math.floor((performance.now() - started) / 1000));
  $("#blend-elapsed").textContent = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map(n => String(n).padStart(2, "0")).join(":");
}
setInterval(() => { if (started != null && view === "main" && page === "overview") updateElapsed(); }, 1000);

function renderContributionHistory(history) {
  const full = page === "history";
  const filter = $("#blend-filter");
  filter.hidden = !full;
  $("#btn-more").hidden = full;
  $("#blend-title").textContent = full ? "Contribution history" : "Recent contributions";
  const entries = (Array.isArray(history) ? history : []).slice(0, 20).filter(row =>
    row && count(row.at) && row.at <= 8_640_000_000_000 && count(row.points) && count(row.leads) && count(row.findings)
    && (!full || filter.value === "all" || row.quality === filter.value));
  const empty = !Array.isArray(history) ? "Contribution history unavailable." :
    full && filter.value !== "all" ? "No recent contributions match this filter." : "No tracked contributions yet.";
  const html = entries.length ? '<div class="item labels"><span>Job</span><span>Submitted</span><span>Review</span><span>Points</span></div>' +
    entries.slice(0, full ? 20 : 3).map(row => {
      const date = new Date(row.at * 1000);
      const quality = Object.hasOwn(contributionStates, row.quality) ? row.quality : "unknown";
      const name = Object.hasOwn(contributionKinds, row.type) ? contributionKinds[row.type] : "Other job";
      const stamp = date.toLocaleString([], {dateStyle:"short", timeStyle:"short"});
      const minutes = Math.floor((S.now - row.at) / 60);
      const when = !full && minutes >= 0 && minutes < 60 ? (minutes ? minutes + " min ago" : "Just now") : stamp;
      const extra = full ? `<small>${row.leads} leads · ${row.findings} findings</small>` : "";
      return `<div class="item"><b>${esc(name)}${extra}</b><time datetime="${date.toISOString()}" title="${esc(stamp)}">${esc(when)}</time><span class="review ${quality}">${contributionStates[quality] || "Unspecified"}</span><strong>${row.points ? "+" + row.points : "0"}</strong></div>`;
    }).join("") : `<p class="muted">${empty}</p>`;
  const body = $("#blend-list");
  if (body.innerHTML !== html) body.innerHTML = html;
}

function renderProgress(archive) {
  const ok = validProgress(archive);
  const meter = $("#blend-meter");
  meter.hidden = !ok;
  $("#blend-progress").textContent = ok ? progressPercent(archive) : "–";
  $("#blend-count").textContent = ok ? `${archive.done.toLocaleString()} of ${archive.total.toLocaleString()} ${archive.lanes ? "tasks" : "discovery windows"} complete` : "Archive progress unavailable";
  if (ok) {
    meter.max = archive.total;
    meter.value = archive.done;
  }
  const labels = { discovery: "Discovery", ocr: "Image text", matching: "Duplicates", links: "Link checks", rapid: "CPU image text" };
  const lanes = archiveLanes.map(([key, name]) => {
    const part = ok && archive.lanes?.[key];
    const valid = validProgress(part);
    const progress = valid ? `<progress max="${part.total}" value="${part.done}" aria-label="${name}" title="${esc(progressPercent(part))}"></progress>` : "<span></span>";
    const value = valid ? `${part.done.toLocaleString()} / ${part.total.toLocaleString()}` : "–";
    return `<div class="lane"><span>${labels[key]}</span>${progress}<span>${value}</span></div>`;
  }).join("");
  if ($("#blend-lanes").innerHTML !== lanes) $("#blend-lanes").innerHTML = lanes;
}

function showPage(next) {
  page = next;
  document.body.dataset.page = view === "main" && S.state !== "join" ? page : "";
  for (const name of ["overview", "history", "computer"]) {
    $("#btn-" + name).setAttribute("aria-pressed", String(page === name));
  }
}

const jobs = {
  "ocr.rapid": ["Reading image text", "RapidOCR · CPU · Archive"],
  "archive.match": ["Duplicate check", "Looking for posts that repeat the same words"],
  "http.check": ["Checking a link", "Link checks · CPU · Archive"],
  "member.image": ["Creating an image", "Image generation · GPU"],
  "member.upscale": ["Upscaling an image", "Image enhancement · GPU"],
};

function renderMain() {
  const st = S.state;
  const job = st === "squeezing" && jobs[S.current_kind];
  $("#blend-state").textContent = st === "squeezing" ? "Juicing now" : chipWord(st);
  const head = { squeezing: job?.[0] || "Squeezing", "standing by": "Standing by", paused: "Paused", stopped: "Stopped", ready: "Ready", "in line": "In line", "getting ready": "Getting ready" }[st] || "Starting";
  const banner = $("#update-banner");
  if (banner) {
    const up = S.update;
    if (up && up.version) {
      banner.hidden = false;
      const isOpen = $("details", banner)?.open;
      banner.innerHTML = `<span>A new version of The Squeeze is available: <strong>v${esc(up.version)}</strong> (you have v${esc(S.version || "")}).</span>
        <a href="${esc(up.url || "https://gpu.tanggang.life")}" data-open>Get the update</a>
        ${up.how ? `<div class="muted">${esc(up.how)}</div>` : ""}
        ${up.notes ? `<details><summary>Release notes</summary><p class="release-notes">${esc(up.notes)}</p></details>` : ""}`;
      if (isOpen && $("details", banner)) $("details", banner).open = true;
    } else {
      banner.hidden = true;
      banner.textContent = "";
    }
  }
  setText($("#headline"), head, shownHead !== "" && shownHead !== head);
  shownHead = head;
  const detail = job && !S.failed && !S.exited && !S.progress ? job[1] : detailText();
  setText($("#detail"), detail, shownDetail !== "" && shownDetail !== detail);
  shownDetail = detail;
  const meter = $("#meter");
  meter.hidden = !S.progress;
  if (S.progress) $("#meter-fill").style.width = `${Math.max(2, S.progress[0])}%`;

  const me = S.me || {};
  $("#t-session").textContent = S.session_done || 0;
  $("#device-id").textContent = me.device_id ? "Juicer ID · " + me.device_id : "";
  $("#blend-points").textContent = count(me.points) ? me.points.toLocaleString() : "–";
  $("#blend-jobs").textContent = count(me.jobs_done) ? me.jobs_done.toLocaleString() : "–";
  $("#blend-hours").textContent = Number.isFinite(me.hours_given) ? hoursText(me.hours_given) + " h" : "–";
  $("#blend-rank").textContent = count(me.week?.rank) && me.week.rank > 0 ? "#" + me.week.rank : "–";
  renderProgress(me.archive);
  if (WORKING.has(st) || st === "paused") started ??= performance.now();
  else started = null;
  updateElapsed();
  const feedback = $("#receipt");
  const lastReceipt = S.last_receipt ? `Latest submission · ${S.last_receipt}` : "";
  if (feedback.textContent !== lastReceipt) feedback.textContent = lastReceipt;
  feedback.hidden = !S.last_receipt;


  const go = $("#btn-go");
  // The hub refused this key for good, so starting again can't help. A new code can.
  const ended = (S.failed || "").startsWith("This key is no longer active");
  const [label, ic, stop] = ended ? ["Join again", "again", false] : st === "ready" ? ["Start juicing", "play", false] : st === "stopped" ? ["Start again", "again", false] : ["Stop juicing", "stop", true];
  $("#go-label").textContent = label;
  $("use", go).setAttribute("href", `#i-${ic}`);
  go.classList.toggle("stop", stop);
  go.dataset.act = ended ? "forget" : st === "ready" ? "start" : st === "stopped" ? "again" : "stop";

  renderStanding(me);
  renderContributionHistory(me.history);
  const impact = me.impact;
  const quality = me.quality;
  const impactBox = $("#impact");
  impactBox.hidden = !impact && !quality;
  if (impact || quality) {
    const counts = (prefix) => [
      ["jobs", "job"], ["seconds", "hour"], ["leads", "lead"], ["findings", "finding"],
    ].flatMap(([field, label]) => {
      const value = impact?.[prefix + field];
      if (!Number.isFinite(value)) return [];
      const count = field === "seconds" ? hoursText(value / 3600) : value;
      return [`${count} ${label}${Number(count) === 1 ? "" : "s"}`];
    }).join(" · ");
    const week = counts("week_"), total = counts("");
    const types = Array.isArray(impact?.by_type) ? impact.by_type.map(({type, label, jobs}) => `${jobs} ${String(label || type || "").replaceAll("_", " ")}`).join(" · ") : "";
    const review = ["accepted", "pending", "returned"].flatMap((field) =>
      Number.isFinite(quality?.[field]) ? [`${quality[field]} ${field}`] : []).join(" · ");
    const html = `<h2>Contribution</h2>${review ? `<p>Archive review · ${esc(review)}</p>` : ""}${week ? `<p>Last 7 days · ${esc(week)}</p>` : ""}${total ? `<p>Since tracking began · ${esc(total)}</p>` : ""}${types ? `<p>${esc(types)}</p>` : ""}${impact ? '<p class="muted">Tracks recent jobs separately from orange credit. Findings count when your leads support a verified result.</p>' : ""}`;
    if (impactBox.innerHTML !== html) impactBox.innerHTML = html;
  }
}

function renderStanding(me) {
  const box = $("#standing");
  if (!S.me) { box.innerHTML = ""; return; }
  const badges = (me.badges || []).map((b) => b.label).filter(Boolean);
  const streak = me.streak || 0;
  // Who you are on the public board: your name, or "Juicer" when you have none, plus your install tag.
  const who = me.tag ? `<span class="badge who" title="Find yourself on the leaderboard with this">${me.username ? "@" + esc(me.username) : "Juicer"} #${esc(me.tag)}</span>` : "";
  let html = who + badges.map((b) => `<span class="badge"><i></i>${esc(b)}</span>`).join("");
  if (streak > 1) html += `<span class="badge streak">${streak}-day streak</span>`;
  const w = me.week || {}, next = w.next && typeof w.next === "object" ? w.next : null;
  let text;
  if (w.rank === 1) text = `#1 this week with ${w.oranges} oranges. Hold the top spot.`;
  else if (w.rank != null && next) text = `#${w.rank} this week · ${plural(next.gap || 1)} to pass ${next.name ? "@" + esc(next.name) : next.tag ? "Juicer #" + esc(next.tag) : "the juicer ahead"}`;
  else if (w.rank != null) text = `#${w.rank} this week`;
  else if (next) text = `Squeeze ${plural(next.gap || 1)} to join this week's board`;
  else text = "Squeeze an orange to get on this week's board";
  html += `<span class="rank">${text}</span>`;
  if (S.session_done === 0 && me.jobs_done === 0) {
    const guidance = S.state === "ready" ? "Start to take your first archive job" : "Your first submitted job will appear here";
    html += `<span class="rank">First session · ${guidance}</span>`;
  }
  if (me.username == null) html += `<button class="nudge" type="button" data-go="settings">Pick a name for the leaderboard</button>`;
  if (box.innerHTML !== html) box.innerHTML = html;
}

function trackHtml(steps, mine) {
  const segs = steps.map((s, i) => {
    const t = s.tier ?? i;
    const [name, range] = tierParts(s.label || "?");
    const place = t === mine ? "mine" : t < mine ? "below" : "above";
    const short = name === "CPU only" && steps.length >= 5 ? "CPU" : name;
    const nw = (x) => `<span class="nw">${esc(x)}</span>`;
    const need = needsText(range);
    const under = place === "mine" ? `You${range ? " · " + nw(range) : ""}` : place === "below" ? (range ? nw(range) : "Any computer")
      : need.startsWith("Needs ") ? `Needs ${nw(need.slice(6))}` : esc(need);
    return `<div class="seg ${place}"><b>${esc(short)}</b><small>${under}</small></div>`;
  }).join("");
  return `<div class="track" style="grid-template-columns:repeat(${steps.length},1fr)">${segs}</div>`;
}

function runsHtml(steps, mine) {
  let rows = "";
  for (const s of [...steps].reverse().filter((s) => (s.tier || 0) <= mine)) {
    for (const add of s.adds || []) {
      rows += `<div class="run${add.live ? " live" : ""}"><i></i><span>${esc(add.label || "?")}</span><em>${add.live ? "Live" : "Stands by"}</em></div>`;
    }
  }
  const nxt = steps.find((s) => (s.tier || 0) === mine + 1);
  let tail = "";
  if (nxt) {
    const [name, range] = tierParts(nxt.label || "?");
    const adds = (nxt.adds || []).map((a) => a.label).filter(Boolean);
    if (adds.length) tail = `<p class="next">${esc(name)} (${esc(range)}) would add: ${esc(adds.join("; ").toLowerCase())}</p>`;
  }
  return `<div class="runs"><p class="cap">What it runs</p>${rows}${tail}</div>`;
}

function renderRail() {
  const gpu = $("#gpu");
  gpu.hidden = !S.gpu;
  $("#gpu-name").textContent = shortGpu(S.gpu || "");
  gpu.title = S.gpu || "";
  const tiers = $("#tiers");
  const ladder = Array.isArray(S.ladder) ? S.ladder : null;
  let html = ladder && ladder.length && S.tier != null
    ? trackHtml(ladder, S.tier) + runsHtml(ladder, S.tier)
    : `<p class="muted">Checking which tier this computer is…</p>`;
  const archive = S.me?.archive;
  if (validProgress(archive)) {
    const combined = archive.lanes && typeof archive.lanes === "object";
    const noun = combined ? "tracked work items completed" : "discovery windows completed";
    const lanes = archiveLanes.flatMap(([key, name]) => {
      const lane = archive.lanes?.[key];
      return validProgress(lane) ? [`<li><span>${name}</span><span>${lane.done.toLocaleString()} / ${lane.total.toLocaleString()} · ${esc(progressPercent(lane))}</span></li>`] : [];
    }).join("");
    html += `<div class="runs"><h3>Archive progress</h3><p><strong>${esc(progressPercent(archive))}</strong> · ${archive.done.toLocaleString()} of ${archive.total.toLocaleString()} ${noun}</p>
      <progress max="${archive.total}" value="${archive.done}" aria-label="Completed archive work items"></progress>${lanes ? `<ul class="archive-lanes">${lanes}</ul>` : ""}</div>`;
  } else if (archive === null || typeof archive === "object") {
    html += '<p class="muted">Archive progress is unavailable.</p>';
  }
  if (S.hub_health) html += `<p class="muted">Hub · ${esc(S.hub_health)}</p>`;
  if (Array.isArray(S.gpu_usage)) {
    const [load, used, total] = S.gpu_usage;
    html += `<p class="muted">System-wide GPU use · ${load}% · ${(used / 1024).toFixed(1)} / ${(total / 1024).toFixed(1)} GiB VRAM</p>`;
  }
  const timingLabels = { "archive.match": "Duplicate checks", "ocr.rapid": "CPU image text", "http.check": "Link checks", "ollama.chat": "Archive model jobs", "ollama.decide": "Chat reading", "member.image": "Image jobs", "member.upscale": "Upscale jobs" };
  const timings = Array.isArray(S.timings) ? S.timings : [];
  if (timings.length) {
    html += `<div class="runs"><h3>Observed job times</h3>
      <p class="muted">Median processing time from up to 31 successful jobs per type in your latest session. Inputs, model warm-up, and other activity can affect these times.</p>
      ${timings.map(({kind, samples, median_ms}) =>
        `<p>${esc(timingLabels[kind] || kind)} · ${median_ms < 1000 ? `${Math.round(median_ms)} ms` : `${(median_ms / 1000).toFixed(1)} s`} · ${samples} ${samples === 1 ? "sample" : "samples"}</p>`).join("")}</div>`;
  }
  if (S.models && S.models.detail) html += `<p class="muted">${esc(S.models.detail)}</p>`;
  if (tiers.innerHTML !== html) tiers.innerHTML = html;
  renderActivity();
}

function dayOf(at) { return Math.floor((at + (S.utc_offset_min || 0) * 60) / 86400); }

function completedEvent(event) {
  return /^(Squeezed|Job accepted|Job submitted for review)/.test(event.text);
}

function renderActivity() {
  const ev = S.events || [];
  const sig = activityFilter + ":" + ev.length + ":" + (ev[0] ? ev[0].at + ev[0].text : "");
  const today = dayOf(S.now || Date.now() / 1000);
  const todayJobs = ev.filter((e) => dayOf(e.at) === today && completedEvent(e)).length;
  const pill = $("#today");
  const pillHtml = todayJobs === 0 ? "No jobs submitted today" : `<i></i>${todayJobs}${todayJobs >= 200 || (ev.length >= 200 && dayOf(ev.at(-1).at) === today) ? "+" : ""} ${todayJobs === 1 ? "job" : "jobs"} submitted today`;
  if (pill.innerHTML !== pillHtml) pill.innerHTML = pillHtml;
  if (sig === eventsSig) return;
  const prevTop = eventsSig ? eventsSig : null;
  eventsSig = sig;
  const box = $("#activity");
  const filtered = ev.filter((e) => activityFilter === "all" || (completedEvent(e) === (activityFilter === "completed")));
  if (ev.length && !filtered.length) { box.innerHTML = `<p class="empty">No activity matches this filter.</p>`; return; }
  if (!ev.length) { box.innerHTML = `<p class="empty">Nothing yet. Submitted jobs and their initial review status show up here.</p>`; return; }
  const known = new Set($$(".ev", box).map((e) => e.dataset.k));
  let html = "", last = null;
  for (const e of filtered) {
    const d = dayOf(e.at);
    if (d !== last) { html += `<div class="day">${dayLabel(d, today)}</div>`; last = d; }
    const k = e.at + "|" + e.text;
    const fresh = prevTop && !known.has(k) ? " fresh" : "";
    html += `<div class="ev${completedEvent(e) ? " orange" : ""}${fresh}" data-k="${esc(k)}"><time>${esc(e.time)}</time><i></i><span>${esc(e.text)}</span></div>`;
  }
  box.innerHTML = html;
}

// ---------- guide ----------
const GUIDE = [
  ["Your computer joins the Gang's pool", "The Squeeze pools Tang Gang members' spare computers to squeeze big community projects, called jugs. The first jug is the Tang Gang Life Archive.", "What it is"],
  ["Your graphics card sets your tier", "A card with more memory can take on bigger jobs. You get every job at your tier and the ones below it.", "Tiers and jobs"],
  ["Activity is your computer's diary", "A running list of what this computer did, newest first. It stays on this computer.", "Activity"],
  ["Nothing starts until you press Start", "Opening the app never starts work. When you're ready, press Start and this is what happens.", "When you press Start"],
];
const GUIDE_SHORT = ["GM, juicer.", "The Tang Gang's pool of spare computer power. First jug: the Life Archive.", "In short"];
const point = (ic, head, text) => `<div class="point"><div class="ico">${icon(ic)}</div><div><b>${head}</b><span>${text}</span></div></div>`;

function guideBody(n) {
  const me = (S && S.me) || {};
  if (!guideFull) return `<div class="short">${[
    point("drop", "Oranges are small jobs", "Posts, pictures and links from the archive."),
    point("play", "Nothing runs until Start", "Stop any time. Close the window to quit."),
    point("lock", "Reaches out, never in", "It never reads your files."),
  ].join("")}</div>`;
  if (n === 0) return [
    point("chip", "Small archive jobs", "This computer can check links, spot duplicate posts, or help read archived posts and images. Oranges are credit awarded for the work."),
    point("lock", "Nobody can see into your computer", "The app only reaches out: to the Squeeze, to fetch work and hand in results, and to download Ollama and models. Nothing can reach in, and it never reads your files."),
    point("pause", "You decide when", `Nothing runs until you press Start. Stop any time, let it pause for games or on battery, or just close the window.`),
    point("info", "Anonymous by default", "You squeeze without a name. If you like, pick a public name for the weekly leaderboard in Settings."),
  ].join("");
  if (n === 1) {
    const ladder = Array.isArray(S && S.ladder) && S.ladder.length ? S.ladder : FALLBACK_LADDER;
    const mine = S && S.tier != null ? S.tier : tierOfMb(usableMb((S && S.vram_mb) || 0, S && S.backend));
    const all = me.jobs_done != null ? me.jobs_done : 0, hours = hoursText(me.hours_given) ?? "0";
    return `<div class="card" style="padding:16px 18px 14px">${trackHtml(ladder, mine)}
      <div class="legend"><div><span class="sw mine"></span>Your tier, set by how much memory this computer's graphics card has</div>
      <div><span class="sw below"></span>Tiers below yours. This computer takes those jobs too</div>
      <div><span class="sw above"></span>Tiers that need a card with more memory</div></div></div>
      <h3 class="h3">Oranges</h3>
      <div class="minis"><div class="mini"><b>${(S && S.session_done) || 0}</b><span>this session</span></div><div class="mini"><b>${esc(all)}</b><span>all time</span></div><div class="mini"><b>${esc(hours)}</b><span>hours given</span></div></div>
      <p class="muted" style="margin:0">The main screen shows submitted jobs this session and the time you gave. Jobs count separately from oranges credited on the leaderboard. Some results are reviewed before earning credit. Under What it runs, Live means the archive needs that job now, and Stands by means it's ready for when it does.</p>`;
  }
  if (n === 2) {
    const sample = [["14:36", "Squeezed an orange in 41 seconds"], ["14:35", "Squeezed an orange in 38 seconds"],
      ["14:20", "No jobs waiting for this computer. It checks again on its own."], ["14:12", "Downloading the archive's model, one time"], ["14:10", "Joined the Squeeze"]];
    return `<div class="card activity"><div class="day">Today</div>${sample.map(([t, x]) => `<div class="ev${x.startsWith("Squeezed") ? " orange" : ""}"><time>${t}</time><i></i><span>${x}</span></div>`).join("")}</div>
      ${point("dots", "Filled dots are submitted jobs", "Each one is a job this computer finished and handed back, including jobs still in review. Hollow dots are everything else: waiting for work, pauses, one-time downloads.")}
      ${point("lock", "What happened, never what was inside", "Activity says when work ran and how long it took. It doesn't show the jobs themselves, and nothing here leaves this computer.")}
      ${point("sliders", "Yours to keep or clear", "Keep it for 1 to 90 days, or clear it now, under Settings.")}`;
  }
  const items = [
    ["Gets set up, once", "It checks for Ollama, the free app that runs AI models on your computer, and downloads the archive's model if your card can run it. Downloads happen one time."],
    ["Asks for an orange", "It asks the Squeeze for a job that fits your tier. If none is waiting, it stands by and checks again on its own."],
    ["Squeezes it and hands it back", "It runs the job, sends the result to the archive, and takes the next one. Each finished orange shows up in Activity."],
    ["Steps aside when you need it", `Press Stop any time and an unfinished orange goes back for someone else. It can also pause for games and on battery.`],
  ];
  return `<ol class="card numbered" style="margin:0">${items.map(([h, t]) => `<li><b>${h}</b><span>${t}</span></li>`).join("")}</ol>`;
}

function renderGuide(animate) {
  const [head, sum, title] = guideFull ? GUIDE[step] : GUIDE_SHORT;
  const dots = $("#guide-dots");
  dots.hidden = !guideFull; $("#guide-count").hidden = !guideFull;
  if (guideFull && !dots.children.length) {
    dots.innerHTML = GUIDE.map((g, i) => `<button type="button" role="tab" aria-label="Step ${i + 1}: ${g[2]}" data-step="${i}"></button>`).join("");
  }
  $$("button", dots).forEach((b, i) => b.setAttribute("aria-selected", String(i === step)));
  $("#guide-count").textContent = `Step ${step + 1} of ${guideSteps()}`;
  $("#fine").textContent = !guideFull ? "How it works has the details" : step + 1 === guideSteps() ? "You can open this guide again from How it works or Settings" : "Arrow keys work too";
  setText($("#guide-head"), head, animate);
  setText($("#guide-sum"), sum, animate);
  const last = step + 1 === guideSteps();
  $("#guide-next-label").textContent = !last ? "Next" : S && S.state === "join" ? "Got it, let's join" : "Got it";
  $("#guide-back").disabled = step === 0;
  $("#guide-title").textContent = title;
  const pill = $("#guide-pill");
  if (!guideFull) pill.hidden = true;
  else if (step === 2) { pill.hidden = false; pill.textContent = "Example"; }
  else if (step === 1 && S && S.gpu) { pill.hidden = false; pill.innerHTML = `<i></i>${esc(shortGpu(S.gpu))}`; pill.title = S.gpu; }
  else pill.hidden = true;
  const body = $("#guide-body");
  const html = guideBody(step);
  const key = guideFull ? String(step) : "short";
  if (animate || body.dataset.step !== key) {
    body.innerHTML = html; body.dataset.step = key;
    body.classList.remove("enter"); void body.offsetWidth; body.classList.add("enter");
  }
}

function guideGo(n) {
  if (n >= guideSteps()) return closeGuide();
  if (n < 0) return;
  if (n !== step) { step = n; renderGuide(true); syncPress(); }
}
function openGuide() { step = 0; guideFull = true; setView("guide"); }
function closeGuide() { send("guide_done"); step = 0; setView("main"); }

// ---------- settings ----------
function cfg() { return (S && S.config) || null; }
function saveConfig(patch) {
  const c = cfg(); if (!c) return;
  Object.assign(c, patch);
  send("config", { config: c });
  if ("theme" in patch) { themePref = c.theme; applyTheme(); markTheme(); }
}
function markTheme() {
  const t = (cfg() && cfg().theme) || "dark";
  $$(".theme button").forEach((b) => b.setAttribute("aria-checked", String(b.dataset.theme === (t || "dark"))));
}
const sw = (key, on) => `<label class="switch"><input type="checkbox" data-key="${key}"${on ? " checked" : ""}><span></span></label>`;
const row = (t, h, control) => `<div class="row"><div class="txt"><div class="t">${t}</div>${h ? `<div class="h">${h}</div>` : ""}</div>${control}</div>`;

function buildSettings() {
  const c = cfg();
  $("#version").textContent = `Version ${(S && S.version) || ""} · Changes save as you make them`;
  markTheme();
  const cols = $("#settings-cols");
  if (!c) { cols.innerHTML = `<p class="muted">Join the Squeeze first; settings appear once this computer has a code.</p>`; return; }
  const raw = S.vram_mb || 0;
  const vram = usableMb(raw, S.backend);
  const real = tierOfMb(vram);
  const effective = c.vram_cap_mb === 0 ? vram : usableMb(Math.min(c.vram_cap_mb, Math.max(raw, 1)), S.backend);
  const chosen = c.mode === "cpu" ? 0 : tierOfMb(effective);
  const profile = c.vram_cap_mb === 0 ? "full" :
    c.vram_cap_mb === tierCap(1, S.backend) ? "light" :
    c.vram_cap_mb === tierCap(2, S.backend) ? "balanced" : "custom";
  const cardName = (S.gpu || "").split(" · ")[0].replace("NVIDIA GeForce ", "");
  const hint = raw > 0 ? `${esc(cardName)} · ${Math.floor((raw + 512) / 1024)} GiB` : "No graphics card found";
  let opts = `<option value="auto"${(c.vram_cap_mb === 0 || chosen === real) ? " selected" : ""}>Auto (${TIERS[real]})</option>`;
  for (let t = real - 1; t >= 0; t--) opts += `<option value="${t}"${c.vram_cap_mb !== 0 && chosen === t ? " selected" : ""}>${TIERS[t]}</option>`;
  const maxGb = Math.max(2, Math.floor((raw + 512) / 1024));
  const gb = c.vram_cap_mb === 0 ? maxGb : Math.min(maxGb, Math.max(2, Math.floor((c.vram_cap_mb + 512) / 1024)));
  const keepLabel = (d) => (d === 1 ? "1 day" : `${d} days`);
  const keep = [1, 7, 30, 90].map((d) => `<option value="${d}"${c.keep_activity_days === d ? " selected" : ""}>${keepLabel(d)}</option>`).join("");
  const me = S.me || {};
  const tag = me.linked ? " Change your shared name on the primary Juicer." : me.tag ? ` Your tag is #${esc(me.tag)}. Without a name you're listed as Juicer #${esc(me.tag)}.` : "";
  const askHint = chosen < 2 ? "Needs Mid GPU or better, so this computer won't be asked yet" : "While squeezing, write answers for Ask the archive";

  cols.innerHTML = `
  <div>
    <h2>What I squeeze</h2>
    <div class="card rows" id="s-squeeze"></div>
    <h2>When to squeeze</h2>
    <div class="card rows">
      ${row("Start when this computer is idle", "After you press Start, wait for the computer to be idle before sharing.", sw("start_when_idle", c.start_when_idle))}
      ${row("Pause when I come back", "While squeezing, wait until the computer is idle again.", sw("idle_only", c.idle_only))}
      ${row("Wake when archive work arrives", "Check sooner when the Ask connection carries a work hint.", sw("work_notifications", c.work_notifications))}
      ${row("Idle minutes", "How long with no input before idle start or pause.", `<select class="field" id="s-idle-min" aria-label="Idle minutes">${[5, 10, 15, 30, 60].map((m) => `<option value="${m}"${c.idle_minutes === m ? " selected" : ""}>${m} min</option>`).join("")}</select>`)}
      ${row("Squeeze hours", "Local time, e.g. 22-8. Blank means any time.", `<input class="field mono" id="s-hours" placeholder="22-8" spellcheck="false" value="${esc(c.hours || "")}">`)}
      ${row("Jobs per hour", "Completed jobs in the past 60 minutes. 0 means no limit", `<input class="field mono" id="s-max-hour" type="number" min="0" max="500" step="1" value="${c.max_jobs_per_hour || 0}" aria-label="Most jobs per hour">`)}
      ${row("Pause on battery", "Picks up again when you plug in", sw("pause_on_battery", c.pause_on_battery))}
      ${row("Pause for games", "And other full-screen apps", sw("pause_for_games", c.pause_for_games))}
    </div>
    <h2>GPU</h2>
    <div class="card rows">
      ${row("Use", "GPU, CPU, or both. A later hub check-in can refresh this without joining again.", `<select class="field" id="s-mode" aria-label="Use GPU or CPU"><option value="gpu"${c.mode === "gpu" ? " selected" : ""}>GPU</option><option value="cpu"${c.mode === "cpu" ? " selected" : ""}>CPU</option><option value="both"${!c.mode || c.mode === "both" ? " selected" : ""}>Both</option></select>`)}
      ${row("Resource profile", "Light targets Small GPU, Balanced targets Mid GPU, and Full uses the available budget.", `<select class="field" id="s-profile" aria-label="Resource profile">${["Light", "Balanced", "Full", "Custom"].map((label) => `<option value="${label.toLowerCase()}"${profile === label.toLowerCase() ? " selected" : ""}>${label}</option>`).join("")}</select>`)}
      ${row("Tier", hint, `<select class="field" id="s-tier" aria-label="Tier">${opts}</select>`)}
      <div class="row stack">
        <div class="line"><div class="t" style="flex:1">Memory budget for jobs</div><span class="gb" id="s-gb-label">${gb} of ${maxGb} GiB</span></div>
        <input type="range" id="s-gb" min="2" max="${maxGb}" step="1" value="${gb}" aria-label="Memory budget for jobs, in GiB">
        <div class="h" id="s-gb-note"></div>
      </div>
    </div>
    <h2>Help</h2>
    <div class="card rows">
      ${row("App update", `Installed v${esc(S.version || "")}<span id="s-update-status" aria-live="polite"></span>`, `<button class="btn" type="button" id="s-check-update">Check for updates</button>`)}
      <div id="s-update-detail"></div>
      ${row("How The Squeeze works", "What the app does, in four short steps", `<button class="btn hot" type="button" data-go="guide">Open the guide</button>`)}
    </div>
  </div>
  <div>
    <h2>Leaderboard</h2>
    <div class="card rows">
      <div class="row stack">
        <div><div class="t">Your name on the leaderboard</div><div class="h">Public, so not your real name.${tag}</div></div>
        <div class="line"><input class="field" id="s-name"${me.linked ? " disabled" : ""} style="flex:1;min-width:0" maxlength="20" placeholder="3 to 20 letters, numbers or _" spellcheck="false" value="${esc(me.username || "")}"><button class="btn hot" id="s-name-save" type="button" disabled>Save</button></div>
        <div class="msg" id="s-name-msg" role="status"></div>
      </div>
    </div>
    <h2>My Crate</h2>
    <div class="card rows">
      ${row("One crate, all your Juicers", "Combine oranges on the leaderboard. Each device keeps its own history.", `<button class="btn" type="button" id="crate-open">Open My Crate</button>`)}
    </div>
    <h2>Juicer recovery</h2>
    <div class="card rows"><div class="row stack">
      <div class="h">Keep your tag, points, public name and history when you move to a replacement device.</div>
      <button class="btn" type="button" id="issue-open">Create recovery code</button>
    </div></div>
    <h2>Ask answers and Ollama</h2>
    <div class="card rows">
      ${row("Answer Ask questions", askHint, sw("answer_ask", c.answer_ask))}
      ${row("Start Ollama if it isn't running", "Otherwise The Squeeze waits for it", sw("start_ollama", c.start_ollama))}
      ${row("Address", "Empty uses this computer's own", `<input class="field mono" id="s-ollama" placeholder="http://localhost:11434" spellcheck="false" value="${esc(c.ollama || "")}">`)}
    </div>
    <h2>Activity</h2>
    <div class="card rows">
      ${row("Keep activity for", "Kept on this computer only", `<button class="btn" type="button" id="s-clear">Clear now</button><select class="field" id="s-keep" aria-label="Keep activity for">${keep}</select>`)}
    </div>
  </div>`;
  gbNote();
  squeezeSig = "";
  renderSqueeze();
  settingsBuilt = true;
  settingsSig = hardwareSig();
  updateSettings();
}

// ---------- What I squeeze: archive work, and member work once its one-time download is here ----------
let squeezeSig = "";
let confirmKind = null;          // a kind waiting for "Download" after its switch was turned on
const gbOf = (bytes) => { const gb = bytes / 1e9; return gb >= 10 ? `${Math.round(gb)} GB` : gb >= 0.95 ? `${gb.toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`; };
const SQUEEZE_KEY = { image: "squeeze_images", upscale: "squeeze_upscale" };

function kindRow(k, c) {
  const on = !!c[SQUEEZE_KEY[k.name]];
  const inst = k.install;
  const off = (hint) => `<div class="row off"><div class="txt"><div class="t">${esc(k.label)}</div><div class="h">${esc(hint)}</div></div><label class="switch"><input type="checkbox" disabled aria-label="${esc(k.label)}"><span></span></label></div>`;
  if (!k.possible) return off(k.why || "Not on this computer");
  const box = (checked) => `<label class="switch"><input type="checkbox" data-kind="${k.name}"${checked ? " checked" : ""} aria-label="${esc(k.label)}"><span></span></label>`;
  if (inst && inst.running) {
    const pct = inst.total ? Math.min(100, (inst.done / inst.total) * 100) : 0;
    return `<div class="row stack"><div class="line"><div class="txt"><div class="t">${esc(k.label)}</div>
        <div class="h">Downloading ${gbOf(inst.done)} of ${gbOf(inst.total)}. You can keep squeezing.</div></div>
        <button class="btn" type="button" data-cancel="${k.name}">Cancel</button></div>
      <div class="dl" role="progressbar" aria-label="${esc(k.label)} download" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(pct)}"><i style="width:${pct.toFixed(1)}%"></i></div></div>`;
  }
  if (confirmKind === k.name && !k.ready) {
    return `<div class="row stack"><div class="line"><div class="txt"><div class="t">${esc(k.label)}</div>
        <div class="h">Downloads ${gbOf(k.missing)} once: ${esc(k.model)} and the ${esc(k.program)}. Each file is checked before it's used.</div></div>${box(true)}</div>
      <div class="line"><button class="btn hot" type="button" data-download="${k.name}">Download ${gbOf(k.missing)}</button><button class="btn" type="button" data-notnow="${k.name}">Not now</button></div></div>`;
  }
  if (k.ready) {
    const does = k.name === "image" ? "Makes pictures" : "Upscales pictures";
    const hint = on ? `${esc(k.model)}. ${does} for members when there's no archive work${k.hub_open ? "" : " (not open yet)"}`
      : `${esc(k.model)} is downloaded`;
    const remove = on ? "" : `<button class="link-btn quiet" type="button" data-remove="${k.name}">Remove (${gbOf(k.total)})</button>`;
    return `<div class="row"><div class="txt"><div class="t">${esc(k.label)}</div><div class="h">${hint}</div></div>${remove}${box(on)}</div>`;
  }
  const err = inst && inst.error ? `The download stopped: ${esc(inst.error)}. Turn it on to pick up where it left off.` : "";
  return `<div class="row"><div class="txt"><div class="t">${esc(k.label)}</div>
      <div class="h${err ? " err" : ""}">${err || `One-time download: ${gbOf(k.missing)}`}</div></div>${box(false)}</div>`;
}

function renderSqueeze() {
  const el = $("#s-squeeze"); const c = cfg();
  if (!el || !c) return;
  const member = (S && S.member) || [];
  const sig = JSON.stringify([member, c.squeeze_archive, c.squeeze_archive_match, c.mode, c.squeeze_images, c.squeeze_upscale, confirmKind]);
  if (sig === squeezeSig) return;
  squeezeSig = sig;
  const focused = document.activeElement && el.contains(document.activeElement) ? document.activeElement.dataset : null;
  el.innerHTML = row("Archive", "Reading and checking for the Tang Gang Life Archive", sw("squeeze_archive", c.squeeze_archive !== false))
    + `<label class="row"><div><div class="t">Spot duplicate posts</div><div class="h">Uses this computer's processor, with nothing to download. Works when Archive is on and Use is set to CPU or Both.</div></div><span class="switch"><input type="checkbox" aria-label="Spot duplicate posts" data-key="squeeze_archive_match"${c.squeeze_archive_match ? " checked" : ""}><span></span></span></label>`
    + member.map((k) => kindRow(k, c)).join("");
  // Keep the keyboard where it was across redraws.
  if (focused) {
    const key = Object.keys(focused)[0];
    const again = key && el.querySelector(`[data-${key.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase())}="${focused[key]}"]`);
    if (again) again.focus();
  }
}

function gbNote() {
  const c = cfg(); if (!c) return;
  const r = $("#s-gb"); if (!r) return;
  const pct = r.max > r.min ? ((r.value - r.min) / (r.max - r.min)) * 100 : 100;
  r.style.setProperty("--fill", `${pct}%`);
  const raw = S.vram_mb || 0;
  const usable = usableMb(c.vram_cap_mb ? Math.min(raw, c.vram_cap_mb) : raw, S.backend);
  const t = c.mode === "cpu" ? 0 : tierOfMb(usable);
  const budget = S.backend === "metal"
    ? `Apple silicon uses up to two-thirds of this shared memory budget (${(usable / 1024).toFixed(1)} GiB eligible). ` : "";
  $("#s-gb-note").textContent = budget + `${TIERS[t]}. The budget controls which jobs this computer can accept.`;
}

// What the Settings page shows that can arrive after it opens: the graphics card, the tier, the leaderboard tag.
function hardwareSig() { return [S.vram_mb, S.gpu, S.tier, S.me && S.me.tag, !!S.config].join("|"); }

function updateSettings() {
  const updateStatus = $("#s-update-status");
  if (updateStatus) updateStatus.textContent = S.update_status ? ` · ${S.update_status}` : "";
  const release = $("#s-update-detail");
  if (release) {
    const up = S.update;
    const detail = up ? `<div class="row stack"><a class="btn" href="${esc(up.url || "")}" data-open>Open v${esc(up.version)} release</a><span class="h">${esc(up.how || "")}</span>${up.notes ? `<details><summary>Release notes</summary><p class="release-notes">${esc(up.notes)}</p></details>` : ""}</div>` : "";
    if (release.dataset.detail !== detail) {
      release.innerHTML = detail;
      release.dataset.detail = detail;
    }
  }
  if (!settingsBuilt) return;
  renderSqueeze();
  const typing = document.activeElement && document.activeElement.matches("#settings input[type=text], #settings input:not([type]), #settings select");
  if (hardwareSig() !== settingsSig && !typing) {
    const y = $("#settings").scrollTop;
    buildSettings();
    $("#settings").scrollTop = y;
    return;
  }
  const name = $("#s-name");
  if (!name) return;
  const current = (S.me && S.me.username) || "";
  $("#s-name-save").disabled = name.value.trim() === current;
  const m = S.name_msg, msg = $("#s-name-msg");
  msg.textContent = m ? m[1] : "";
  msg.className = "msg" + (m && m[0] ? " ok" : "");
}

document.addEventListener("change", (e) => {
  const t = e.target;
  if (t.id === "blend-filter") { renderContributionHistory(S.me?.history); return; }
  if (t.id === "activity-filter") {
    activityFilter = t.value;
    renderActivity();
    return;
  }
  if (!t.closest("#settings")) return;
  if (t.matches(".switch input[data-kind]")) {
    const k = ((S && S.member) || []).find((x) => x.name === t.dataset.kind);
    if (!k) return;
    if (t.checked && !k.ready) { confirmKind = k.name; renderSqueeze(); return; }   // size first, then Download
    confirmKind = null;
    cfg()[SQUEEZE_KEY[k.name]] = t.checked;
    send("kind", { kind: k.name, on: t.checked });
    renderSqueeze();
    return;
  }
  if (t.matches(".switch input")) {
    const key = t.dataset.key;
    if (key === "squeeze_archive") saveConfig({ squeeze_archive: t.checked });
    else saveConfig({ [key]: t.checked });
  } else if (t.id === "s-profile") {
    const profile = t.value;
    if (profile === "custom") { $("#s-gb").focus(); return; }
    const cap = profile === "full" ? 0 : tierCap(profile === "light" ? 1 : 2, S.backend);
    saveConfig({ vram_cap_mb: cap });
    buildSettings();
  } else if (t.id === "s-tier") {
    saveConfig({ vram_cap_mb: t.value === "auto" ? 0 : tierCap(+t.value, S.backend) });
    buildSettings();
  } else if (t.id === "s-gb") {
    const max = +t.max, gb = +t.value;
    saveConfig({ vram_cap_mb: gb >= max ? 0 : gb * 1024 });
    buildSettings();
  } else if (t.id === "s-idle-min") {
    saveConfig({ idle_minutes: +t.value });
  } else if (t.id === "s-mode") {
    saveConfig({ mode: t.value });
    buildSettings();
  } else if (t.id === "s-hours") {
    saveConfig({ hours: t.value.trim() });
  } else if (t.id === "s-max-hour") {
    saveConfig({ max_jobs_per_hour: Math.max(0, Math.min(500, +t.value || 0)) });
  } else if (t.id === "s-keep") {
    saveConfig({ keep_activity_days: +t.value });
  } else if (t.id === "s-ollama") {
    saveConfig({ ollama: t.value.trim() });
  }
});
document.addEventListener("input", (e) => {
  const t = e.target;
  if (t.id === "s-gb") {
    const max = +t.max;
    $("#s-gb-label").textContent = `${t.value} of ${max} GiB`;
    const pct = max > +t.min ? ((t.value - t.min) / (max - t.min)) * 100 : 100;
    t.style.setProperty("--fill", `${pct}%`);
  } else if (t.id === "s-name") updateSettings();
  else if (t.id === "code") {
    $("#btn-join").disabled = t.value.trim().length < 6;
  }
});
document.addEventListener("keydown", (e) => {
  if (e.target.id === "s-name" && e.key === "Enter" && !$("#s-name-save").disabled) $("#s-name-save").click();
  if (e.target.id === "s-ollama" && e.key === "Enter") e.target.blur();
});

// ---------- views ----------
function setView(v) {
  if (S && S.state === "join" && v === "settings") v = "main";
  const changed = v !== view;
  view = v;
  app.dataset.view = v;
  const join = S && S.state === "join";
  showPage(join ? "overview" : page);
  const main = v === "main", guide = v === "guide", settings = v === "settings";
  $("#stage").hidden = settings;
  $("#words-main").hidden = !main || join;
  $("#words-join").hidden = !main || !join;
  $("#words-guide").hidden = !guide;
  $("#counter").hidden = !main || join;
  $("#join").hidden = !main || !join;
  $("#guide-nav").hidden = !guide;
  $("#standing").hidden = !main || join;
  if (!guide) $("#fine").textContent = join ? "Anonymous · reaches out only, never in" : "Closing this window stops squeezing";
  $("#rail-main").hidden = !main || join;
  $("#rail-join").hidden = !main || !join;
  $("#rail-guide").hidden = !guide;
  $("#settings").hidden = !settings;
  $("#btn-settings").hidden = !main || join;
  $("#btn-guide").hidden = !main;
  $("#btn-skip").hidden = !guide || !guideFull;
  $("#chip").hidden = join;
  if (guide && changed) renderGuide(true);
  if (settings && changed) buildSettings();
  if (!settings) settingsBuilt = false;
  syncPress();
}

window.squeeze = {
  render(state) {
    const first = !S;
    const prevState = S && S.state;
    S = state;
    themePref = (S.config && S.config.theme) || "";
    applyTheme();
    let target = view;
    if (first) {
      const tv = S.test && S.test.view;
      if (tv === "settings") target = "settings";
      else if (tv === "guide") { target = "guide"; guideFull = !!S.test.step; step = Math.min(GUIDE.length, Math.max(1, (S.test.step || 1))) - 1; }
      else if (tv) target = "main";
      else target = S.guide_seen ? "main" : "guide";
    }
    app.dataset.state = S.state;
    $("#chip-text").textContent = S.hub_health === "Connected" ? "Hub connected" : S.hub_health || "Checking hub";
    $("#chip").dataset.connected = String(S.hub_health === "Connected");
    setView(target);
    if (S.state === "join") {
      const err = S.failed || "";
      $("#join-error").textContent = err;
      $("#menu-step").textContent = MENU_STEP[S.os] || MENU_STEP.windows;
      $("#installed-note").hidden = !S.installed_note;
      $("#installed-note").textContent = S.installed_note || "";
      if (prevState !== "join") $("#btn-join").disabled = $("#code").value.trim().length < 6;
    } else {
      renderMain();
      renderRail();
    }
    if (view === "guide") renderGuide(false);
    if (view === "settings") updateSettings();
    const done = S.session_done || 0;
    if (lastDone != null && done > lastDone) burst();
    lastDone = done;
    syncPress();
    document.body.dataset.ready = "1";
  },
};

// ---------- input ----------
document.addEventListener("click", (e) => {
  const tip = e.target.closest(".tip");
  $$(".tip.open").forEach((t) => { if (t !== tip) t.classList.toggle("open", false); });
  if (tip) { tip.classList.toggle("open"); return; }
  const a = e.target.closest("a[data-open], a[href^='http']");
  if (a) { e.preventDefault(); send("open", { url: a.href }); return; }
  const go = e.target.closest("[data-go]");
  if (go) { if (go.dataset.go === "guide") openGuide(); else setView(go.dataset.go); return; }
  const st = e.target.closest("[data-step]");
  if (st) { guideGo(+st.dataset.step); return; }
  // What I squeeze: Download, Not now, Cancel, Remove.
  const b = e.target.closest("[data-download], [data-notnow], [data-cancel], [data-remove]");
  if (b) {
    const d = b.dataset, c = cfg();
    if (d.download) { confirmKind = null; c[SQUEEZE_KEY[d.download]] = true; send("kind", { kind: d.download, on: true }); }
    else if (d.notnow) confirmKind = null;
    else if (d.cancel) { c[SQUEEZE_KEY[d.cancel]] = false; send("kind", { kind: d.cancel, on: false }); }
    else if (d.remove) send("remove_kind", { kind: d.remove });
    squeezeSig = ""; renderSqueeze();
    return;
  }
  const id = e.target.closest("button") && e.target.closest("button").id;
  switch (id) {
    case "btn-theme": saveConfig({theme: document.documentElement.dataset.theme === "light" ? "dark" : "light"}); break;
    case "btn-overview":
    case "btn-computer":
    case "btn-more":
    case "btn-history":
      showPage(id === "btn-more" ? "history" : id.slice(4));
      renderContributionHistory(S.me?.history);
      break;
    case "btn-go": {
      const act = e.target.closest("button").dataset.act;
      if (act === "start" && S.config && S.config.paused) saveConfig({ paused: false });
      send(act);
      break;
    }
    case "btn-guide": openGuide(); break;
    case "btn-settings": setView("settings"); break;
    case "btn-skip": closeGuide(); break;
    case "settings-back": setView("main"); break;
    case "guide-next": guideGo(step + 1); break;
    case "guide-back": guideGo(step - 1); break;
    case "s-check-update":
      $("#s-update-status").textContent = " · Checking for updates…";
      send("check_update");
      break;
    case "s-clear": send("clear_activity"); break;
    case "restore-open": recoveryDialog(true); break;
    case "crate-open":
      window.pairTransport = window.nativePair((data) => send("pair", { data }));
      window.openPairing();
      break;
    case "issue-open": recoveryDialog(false); break;
    case "s-name-save": send("name", { name: $("#s-name").value.trim() }); break;
  }
  const th = e.target.closest(".theme button");
  if (th) saveConfig({ theme: th.dataset.theme });
});

$("#join").addEventListener("submit", (e) => {
  e.preventDefault();
  const code = $("#code").value.trim();
  if (/^SQZR-/i.test(code)) {
    $("#code").value = "";
    recoveryDialog(true);
    $("#recovery-input").value = code;
    return;
  }
  if (code.length < 6) return;
  send("join", { code, archive_matching: $("#join-archive-match").checked });
});

document.addEventListener("keydown", (e) => {
  if (recovery.open) {
    if (e.target.id === "recovery-input" && e.key === "Enter") recoveryConfirm.click();
    return;
  }
  if (view === "guide" && !e.target.closest("input, select, textarea")) {
    if (e.key === "ArrowRight" || e.key === "Enter") { e.preventDefault(); guideGo(step + 1); }
    else if (e.key === "ArrowLeft") { e.preventDefault(); guideGo(step - 1); }
    else if (e.key === "Escape") { e.preventDefault(); closeGuide(); }
  } else if (view === "settings" && e.key === "Escape") setView("main");
});
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea")) e.preventDefault(); });

const recovery = $("#recovery");
const recoveryConfirm = $("#recovery-confirm");
const recoveryClose = $("#recovery-close");
let recoveryTimer;
function recoveryDialog(restore) {
  const input = $("#recovery-input");
  $("#recovery-title").textContent = restore ? "Restore your juicer" : "Create a recovery code";
  $("#recovery-help").textContent = restore
    ? "Enter your single-use recovery code. This moves your juicer here and signs out the previous installation. Review this computer’s settings before starting."
    : "This replaces any previous code. Anyone with the code can take over your juicer. Store it privately in a password manager.";
  input.hidden = !restore;
  input.value = "";
  $("#recovery-note").textContent = "";
  recoveryClose.textContent = "Cancel";
  recoveryConfirm.hidden = false;
  recoveryConfirm.textContent = restore ? "Restore" : "Create code";
  recoveryConfirm.onclick = () => {
    const code = input.value.trim();
    if (restore && !/^SQZR-[0-9A-F]{32}$/i.test(code)) {
      $("#recovery-note").textContent = "Enter the full SQZR recovery code.";
      return;
    }
    input.value = "";
    recoveryClose.disabled = recoveryConfirm.disabled = true;
    $("#recovery-note").textContent = "Contacting the Hub…";
    send(restore ? "restore" : "issue_recovery", {code, archive_matching: $("#join-archive-match").checked});
  };
  recovery.showModal();
}
recovery.oncancel = event => { if (recoveryClose.disabled) event.preventDefault(); };
recoveryClose.onclick = () => recovery.close();
recovery.onclose = () => {
  clearTimeout(recoveryTimer);
  $("#recovery-input").value = "";
  $("#recovery-output").textContent = "";
  $("#recovery-output").hidden = true;
};
window.recoveryResult = ({ok,restore,message}) => {
  recoveryClose.disabled = recoveryConfirm.disabled = false;
  recoveryConfirm.hidden = ok;
  recoveryClose.textContent = ok ? "Done" : "Cancel";
  if (ok && !restore) {
    $("#recovery-output").textContent = message;
    $("#recovery-output").hidden = false;
    $("#recovery-help").textContent = "Save this single-use code now. Never share it.";
    $("#recovery-note").textContent = "This code will be hidden in two minutes.";
    recoveryTimer = setTimeout(() => recovery.close(),120000);
  } else {
    $("#recovery-note").textContent = message;
    if (ok) {
      $("#recovery-input").hidden = true;
      $("#recovery-title").textContent = "Juicer restored";
      $("#recovery-help").textContent = "Your points, public name and history are still yours.";
    }
  }
};

// ---------- start ----------
if (window.ipc && window.ipc.postMessage) send("ready");
else { const s = document.createElement("script"); s.src = "mock.js"; document.body.append(s); }
})();
