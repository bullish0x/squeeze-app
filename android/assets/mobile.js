"use strict";
(() => {
  const $ = id => document.getElementById(id);
  const show = (id, yes) => { $(id).hidden = !yes; };
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  function replay(el, name) {
    if (!el || reduced.matches || document.hidden || !el.getClientRects().length) return;
    el.classList.remove(name);
    void el.offsetWidth;
    el.classList.add(name);
  }
  // A hidden panel must not replay a submission or credit when reopened.
  const effects = {pop:"go", bump:"bump", arrive:"fresh", slidein:"enter", settle:"swap"};
  document.addEventListener("animationend", event => {
    const effect = effects[event.animationName];
    if (effect) event.target.classList.remove(effect);
  });
  const text = (id, value) => {
    const el = $(id);
    if (el.textContent === String(value)) return;
    el.textContent = value;
    if (id === "title" || id === "engine") replay(el,"swap");
  };
  const send = (cmd, value) => window.Native.send(JSON.stringify({cmd, value}));
  const bind = (id, action) => $(id).addEventListener("click", action);
  const nameChanged = () => $("name").value.trim() !== (state.me?.username || "");
  function nameControls() {
    const locked = !state.me || state.me.linked || state.busy || state.running;
    $("name").disabled = !!locked;
    $("save-name").disabled = !!locked || !nameChanged();
  }
  const valid = n => Number.isSafeInteger(n) && n >= 0;
  const number = n => valid(n) ? n.toLocaleString() : "–";
  const rank = n => valid(n) && n > 0 ? "#" + n : "–";
  const progress = p => p && valid(p.done) && valid(p.total) && p.total > 0 && p.done <= p.total;
  const identity = (name, tag) => (name ? "@" + name : "Juicer") + (tag ? " #" + tag : "");
  const make = (tag, value, style) => {
    const node = document.createElement(tag);
    if (value != null) node.textContent = value;
    if (style) node.className = style;
    return node;
  };
  const laneNames = [
    ["discovery", "Discovery"], ["ocr", "Image text"], ["rapid", "CPU image text"],
    ["matching", "Duplicate posts"], ["links", "Link checks"]
  ];
  const statuses = {pending:"Pending",accepted:"Accepted",returned:"Returned",failed:"Failed",direct:"Credited",legacy:"Historical"};
  let state, page = "home", lastProfile = "";

  function archive(data) {
    const ready = progress(data);
    show("meter", ready);
    if (ready) {
      const {done, total} = data;
      const percent = Math.min(99.999, Math.round(done * 100000 / total) / 1000);
      text("progress", done === total ? "100%" : done && !percent ? "<0.001%" : percent.toFixed(3) + "%");
      text("count", number(done) + " of " + number(total) + (data.lanes ? " tasks complete" : " discovery windows complete"));
      $("meter").max = total;
      $("meter").value = done;
    } else {
      text("progress", "–");
      text("count", "Archive progress unavailable");
    }
    $("lanes").replaceChildren(...laneNames.map(([key, label]) => {
      const row = make("div", null, "lane"), v = ready && data.lanes?.[key];
      const bar = make(progress(v) ? "progress" : "span");
      if (progress(v)) {
        bar.max = v.total;
        bar.value = v.done;
        bar.setAttribute("aria-label", label);
      }
      row.append(make("span", label), bar, make("span", progress(v) ? number(v.done) + " / " + number(v.total) : "–"));
      return row;
    }));
  }

  function entries(data) {
    const all = page === "history";
    text("history-heading", all ? "Contribution history" : "Recent contributions");
    show("filters", all);
    show("history", !all);
    const rows = Array.isArray(data) ? data.filter(r => r && (!all || $("filter").value === "all" || r.quality === $("filter").value)) : [];
    const list = rows.slice(0, all ? 20 : 3).map(r => {
      const item = make("div", null, "item"), job = make("div");
      job.append(make("b", r.type === "archive.match" ? "Duplicate check" : "Archive job"));
      if (valid(r.at) && r.at > 0 && r.at <= 8640000000000)
        job.append(make("time", new Date(r.at * 1000).toLocaleString([], {month:"short", day:"numeric", hour:"numeric", minute:"2-digit"})));
      const quality = Object.hasOwn(statuses, r.quality) ? r.quality : "pending";
      item.append(job, make("span", statuses[quality], "review " + quality), make("strong", (r.points > 0 ? "+" : "") + number(r.points)));
      return item;
    });
    if (!list.length) list.push(make("p", !Array.isArray(data) ? "History unavailable." : data.length ? "No matches for this filter." : "Your first job will appear here."));
    $("entries").replaceChildren(...list);
  }

  function standings(data) {
    const week = state.me?.week;
    const ranked = valid(week?.rank) && week.rank > 0;
    text("my-score", ranked ? "Your place · " + rank(week.rank) + " · " + number(week.oranges) + " pts" : "Your place · Unranked");
    if (!week) text("my-score", "Your place · Unavailable");
    const rows = Array.isArray(data?.rows) ? data.rows : null;
    $("standings").replaceChildren(...(rows?.length ? rows.map(r => {
      const item = make("div", null, "item"), who = make("div");
      who.append(make("b", identity(r.name, r.tag)), make("small", r.tier || "–"));
      item.append(make("strong", rank(r.rank)), who, make("strong", number(r.oranges) + " pts"));
      return item;
    }) : [make("p", rows ? "No points yet this week." : "Waiting for standings…")]));
  }

  function render(s) {
    const prev = state;
    const joined = !!s.joined, running = !!s.running;
    if (state && joined !== state.joined) {
      $("name").value = $("code").value = "";
      $("filter").value = "all";
      page = "home";
      window.scrollTo(0, 0);
      lastProfile = "";
    }
    state = s;
    const home = page === "home", full = page === "history", me = s.me;
    document.documentElement.dataset.theme = s.light ? "light" : "dark";
    document.body.classList.toggle("running", running);
    $("theme").querySelector("use").setAttribute("href", s.light ? "#i-moon" : "#i-sun");
    $("theme").setAttribute("aria-label", s.light ? "Switch to dark mode" : "Switch to light mode");
    const connected = !!s.connected && s.matchingOpen !== false;
    text("hub", s.checking ? "Checking Hub" : connected ? "Hub connected" : s.connected ? "No jobs open" : "Hub offline");
    $("hub").classList.toggle("online", connected);
    show("update", !!s.updateVersion);
    text("update", s.updateVersion ? "Get The Squeeze " + s.updateVersion : "");
    text("version", s.version ? "The Squeeze " + s.version : "");
    show("hero", home);
    show("back", !home);
    show("welcome", !joined);
    show("settings", joined);
    show("board", joined);
    show("preferences", page === "settings");
    show("weekly", page === "board");
    show("contribution", home && joined);
    show("recent", joined && (home || full));
    show("breakdown", home && joined);
    show("controls", joined);
    show("mini", running && !home);
    show("start", !running && !s.ended);
    show("again", !running && !!s.ended);
    $("again").disabled = !!s.busy;
    show("stop", running);
    show("get-code", !s.testing);
    show("test", s.testing);
    show("mode", !running && !s.ended);
    for (const id of ["settings", "board"]) $(id).setAttribute("aria-pressed", String(page === id));
    for (const id of ["join","forget","code","restore"]) $(id).disabled = s.busy || running;
    $("crate").disabled = $("issue").disabled = !me || s.busy || running;
    text("issue", me?.recovery_ready ? "Replace recovery code" : "Create recovery code");
    text("recovery-note", running ? "Stop this session to manage your code." :
      me?.recovery_ready ? "A single-use code is active. Replace it if you lost your copy." :
      "Save a single-use code before reinstalling or changing phones. It restores this juicer without an email address.");
    if (page === "settings") {
      if (!prev?.me || $("name").value === (prev.me.username || "")) $("name").value = me?.username || "";
      nameControls();
      text("name-help", me?.linked ? "Change the shared name on your primary Juicer." : me ? "Shown as " + identity(me.username, me.tag) +
        ". Use 3–20 letters, numbers or underscores. Clear and save to show only your tag." :
        "Waiting for your Hub profile…");
    }
    $("start").disabled = !!s.busy || !!s.restoring || s.safe === false;
    show("retry-restore", joined && s.restoring);
    $("retry-restore").disabled = !!s.busy || !!s.fetching;
    $("mode").value = s.mode || "auto";
    text("timer", s.remaining || "05:00");
    text("remaining", s.remaining || "05:00");
    const unsafe = joined && s.unsafe;
    const background = joined && s.background === true;
    $("background").checked = background;
    $("background").disabled = !!s.busy || running;
    show("session-mode", joined);
    $("session-mode").classList.toggle("foreground", !background);
    text("session-label", background ? "Background on" : "Keep app open");
    const help = background
      ? "You can switch apps or lock your phone. Tap Stop in the notification to end the session."
      : "Keep The Squeeze open. Switching apps or locking your phone stops the session.";
    text("background-help", help);
    text("background-note", running ? "Stop this session to change the setting." :
      background ? "On · You start each five-minute session." : "Off · Background sessions require notifications.");
    show("session-help", joined && page !== "settings");
    text("session-help", help);
    text("session-caption", !running && s.submitted > 0 ? "Last session" : "This session");
    const waiting = running && s.waiting;
    document.body.classList.toggle("waiting", !!waiting);
    text("state", !joined ? "Welcome" : unsafe ? "On hold" : s.ended ? "Signed out" : waiting ? "In queue" : running ? "Juicing now" : "Ready");
    text("title", !joined ? "GM,\njuicer." : unsafe ? "Juicing\non hold" : s.ended ? "Join\nagain" : waiting ? "Waiting for\nwork" : running ? "Spotting\nduplicates" : "Ready to\njuice");
    const engine = running && s.route || (s.mode === "gpu" ? "GPU" : "CPU");
    text("engine", !joined ? "Spot duplicate posts" : engine + (running && s.submitted && engine !== "CPU fallback" ?
      " · " + number(s.submitted) + " submitted" : " · Archive"));
    $("status").classList.toggle("warning", !!unsafe);
    text("status", unsafe || s.status || "");
    text("battery", s.batteryText || "");
    const signature = JSON.stringify([me, s.submitted, page, page === "board" ? s.boardData : null]);
    if (signature === lastProfile) return;
    lastProfile = signature;
    text("points", number(me?.points));
    text("device-id", me?.device_id ? "Juicer ID · " + me.device_id : "");
    text("identity", me ? identity(me.username, me.tag) : "");
    text("jobs", number(me?.jobs_done));
    text("submitted", number(s.submitted));
    const pending = me?.quality?.pending;
    show("pending-count", valid(pending) && pending > 0);
    text("pending-count", number(pending) + (pending === 1 ? " job" : " jobs") + " awaiting archive review");
    text("rank", rank(me?.week?.rank));
    archive(me?.archive);
    entries(me?.history);
    if (home && joined && prev?.joined) {
      if (s.submitted > prev.submitted) {
        replay($("pop"),"go");
        replay($("submitted"),"bump");
      }
      if (valid(prev.me?.points) && me?.points > prev.me.points) replay($("points"),"bump");
      if (me?.history?.[0]?.at !== prev.me?.history?.[0]?.at ||
          me?.history?.[0]?.quality !== prev.me?.history?.[0]?.quality) {
        replay($("entries").firstElementChild,"fresh");
      }
    }
    if (page === "board") standings(s.boardData);
    else $("standings").replaceChildren();
  }

  function navigate(next) {
    document.querySelectorAll(".go,.bump,.fresh,.enter,.swap").forEach(el =>
      el.classList.remove("go","bump","fresh","enter","swap"));
    if (page === "board" && next !== "board") send("board",false);
    page = next;
    if (next === "settings") $("name").value = state.me?.username || "";
    window.scrollTo(0,0);
    render(state);
    replay($(({home:"hero",board:"weekly",history:"recent",settings:"preferences"})[next]),"enter");
    if (next === "board") send("board",true);
    else if (next === "history") send("refresh");
  }
  const back = () => {
    const crate = document.querySelector("dialog.sq-pair[open]");
    if (crate) { crate.close(); return true; }
    if (page === "home") return false;
    navigate("home");
    return true;
  };
  bind("back", back);
  for (const id of ["settings","board","history"]) bind(id, () => navigate(page === id ? "home" : id));
  bind("theme", () => send("theme", !state.light));
  bind("join", () => send("join", $("code").value.trim()));
  bind("restore", () => send("restore"));
  bind("retry-restore", () => send("restore"));
  bind("crate", () => {
    window.pairTransport = window.nativePair(data => send("pair", data));
    window.openPairing();
  });
  bind("issue", () => send("issue"));
  bind("get-code", () => send("getCode"));
  $("name").oninput = nameControls;
  bind("save-name", () => send("name", $("name").value.trim()));
  bind("forget", () => send("forget"));
  bind("again", () => send("forget"));
  bind("update", () => send("update"));
  bind("start", () => send("start"));
  bind("stop", () => send("stop"));
  bind("stop-mini", () => send("stop"));
  bind("refresh", () => send("refresh"));
  bind("refresh-board", () => send("board",true));
  bind("refresh-history", () => send("refresh"));
  $("background").onchange = event => {
    const enabled = event.target.checked;
    // Android may need notification permission. Only show a confirmed change.
    event.target.checked = state.background === true;
    send("background", enabled);
  };
  $("mode").onchange = e => send("mode",e.target.value);
  $("filter").onchange = () => entries(state.me?.history);
  window.squeeze = {render,back};
})();
