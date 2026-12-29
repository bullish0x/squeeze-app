//! The window people see on Windows, macOS and Linux. It runs the same app as an "engine" child process and shows
//! what it is doing: no terminal, a four-step guide the first time it opens, a join screen, then the
//! juice stand (an animated SVG press) with Start and Stop, and a Settings page for when and how this computer squeezes.
//!
//! The window is a web page (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) served from files
//! built into the app (ui/). Rust keeps the engine, the
//! settings and the hub; whenever something changes it hands the page the whole state, and the page sends
//! back what the juicer pressed. The page loads nothing from the internet.
//!
//! The window itself makes no network requests except reading this computer's own totals and tier
//! from the hub (and handing back an unfinished orange when Stop is pressed). It never listens for connections.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event as WinEvent, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, Theme, UserAttentionType, Window, WindowBuilder};
use wry::http::{header::CONTENT_TYPE, Request, Response};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;
/// Where the built-in page is served. WebView2 maps a custom scheme to http://<scheme>.localhost; WebKit keeps the scheme.
#[cfg(windows)]
const ORIGIN: &str = "http://squeeze.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "squeeze://localhost";

#[derive(Serialize, Deserialize, Clone)]
struct Event { at: i64, time: String, text: String }

#[derive(Default)]
struct Shared {
    title: String,
    progress: Option<(u64, String)>,
    events: VecDeque<Event>,
    keep_days: u32,
    session_done: u32,
    last_receipt: Option<String>,
    current_kind: String,
    account_revision: u64,
    timings: BTreeMap<&'static str, VecDeque<u64>>,
    gpu: String,
    vram_mb: u64,
    failed: Option<String>,
    exited: bool,
    /// Bumped whenever the engine is started or stopped, so a stopped engine's last words are ignored.
    generation: u64,
    me: Value,
    ladder: Value,
    /// Alpha line: (place, seats) while every seat is taken.
    line: Option<(u64, u64)>,
    /// Set when a seat opens for this juicer; the taskbar button flashes once.
    seat_ping: bool,
    tier: Option<u64>,
    name_msg: Option<(bool, String)>,
    /// Member work: the hub's pinned models, this card's backend, and downloads in progress by kind.
    catalog: Value,
    backend: String,
    installs: HashMap<String, Install>,
    /// A newer published build than this one, when the check succeeded.
    update: Option<Value>,
    update_checked: Option<Instant>,
    update_status: String,
    hub_health: String,
    gpu_usage: Option<(u64, u64, u64)>,
    /// Archive models for this tier: match, differ, or still unknown.
    models: Value,
    ready_note: Option<String>,
}

/// A "What I squeeze" download: bytes so far, the whole, and how it ended.
#[derive(Default, Clone)]
struct Install { done: u64, total: u64, running: bool, error: Option<String>, cancel: Arc<AtomicBool> }

/// What the background threads tell the window: something changed, or a message from the page.
enum Wake { Pair(Value), Changed, Page(String), Recovery(bool, Result<String, &'static str>) }

// ------------------------------------------------------------------ the page, built into the exe

struct Asset { path: &'static str, kind: &'static str, bytes: &'static [u8] }

const ASSETS: &[Asset] = &[
    Asset { path: "index.html", kind: "text/html; charset=utf-8", bytes: include_bytes!("../ui/index.html") },
    Asset { path: "app.css", kind: "text/css; charset=utf-8", bytes: include_bytes!("../ui/app.css") },
    Asset { path: "pairing.js", kind: "text/javascript; charset=utf-8", bytes: include_bytes!("../ui/pairing.js") },
    Asset { path: "app.js", kind: "text/javascript; charset=utf-8", bytes: include_bytes!("../ui/app.js") },
    Asset { path: "fonts/bricolage.woff2", kind: "font/woff2", bytes: include_bytes!("../ui/fonts/bricolage.woff2") },
    Asset { path: "fonts/source-sans.woff2", kind: "font/woff2", bytes: include_bytes!("../ui/fonts/source-sans.woff2") },
];

fn serve(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match ASSETS.iter().find(|a| a.path == path) {
        Some(a) => Response::builder().header(CONTENT_TYPE, a.kind).header("Cache-Control", "no-store")
            .body(Cow::Borrowed(a.bytes)).unwrap(),
        None => Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap(),
    }
}

// ------------------------------------------------------------------ files next to the settings

fn now_unix() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

fn activity_path() -> PathBuf { super::config_path().with_file_name("activity.json") }

/// Written once the guide is finished or skipped, so it only opens by itself the first time.
fn guide_seen_path() -> PathBuf { super::config_path().with_file_name("guide-seen") }
fn guide_seen() -> bool { guide_seen_path().exists() }
fn mark_guide_seen() {
    let path = guide_seen_path();
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    let _ = std::fs::write(path, b"1");
}

/// Activity is kept on this computer only, for as many days as Settings says.
fn load_activity(days: u32) -> VecDeque<Event> {
    let cutoff = now_unix() - days as i64 * 86_400;
    std::fs::read(activity_path()).ok().and_then(|b| serde_json::from_slice::<Vec<Event>>(&b).ok()).unwrap_or_default()
        .into_iter().filter(|e| e.at >= cutoff).collect()
}

fn save_activity(events: &VecDeque<Event>, days: u32) {
    let cutoff = now_unix() - days as i64 * 86_400;
    let keep: Vec<&Event> = events.iter().filter(|e| e.at >= cutoff).take(500).collect();
    if let Ok(bytes) = serde_json::to_vec(&keep) { let _ = std::fs::write(activity_path(), bytes); }
}

/// Only one window or terminal engine at a time, so one computer never runs two copies with the same key.
/// A copy that is just closing (an update, or the app moving itself into place) gets a few seconds to finish.
fn single_instance() -> bool {
    let since = Instant::now();
    loop {
        if super::hold_instance_lock() { return true; }
        if since.elapsed() > Duration::from_secs(3) { return false; }
        thread::sleep(Duration::from_millis(200));
    }
}

const RUNNING_PAGE: &str = r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>The Squeeze</title>
<style>:root{color-scheme:light dark}body{margin:0;height:100vh;display:grid;align-content:center;gap:10px;padding:0 36px;box-sizing:border-box;
font:16px/1.5 system-ui,sans-serif;background:light-dark(#f5f5f6,#0e0e10);color:light-dark(#17171a,#f2f2f4)}
h1{font-size:21px;margin:0}h1::before{content:"";display:inline-block;width:12px;height:12px;border-radius:50%;background:#ff7a00;margin-right:10px}
p{margin:0}</style><h1>The Squeeze is already running</h1>
<p>Another copy is open on this computer, in its own window or in the background.</p>
<p>Look for its window first. If there isn't one, stop the copy in the background or restart the computer, then open The Squeeze again.</p></html>"#;

const RUNNING_NOTE: &str = "<p>Look for its window first. If there isn't one, stop the copy in the background or restart the computer, then open The Squeeze again.</p>";
const UPDATED_NOTE: &str = "<p>This version is now installed. Close the other window and open The Squeeze again to finish the update.</p>";

/// Opening the app while another copy runs used to do nothing at all. Say why instead. Closing this changes nothing.
fn already_running(updated: bool) {
    let event_loop = EventLoopBuilder::<Wake>::with_user_event().build();
    let Ok(window) = WindowBuilder::new().with_title("The Squeeze").with_inner_size(LogicalSize::new(520.0, 260.0))
        .with_resizable(false).with_window_icon(window_icon()).build(&event_loop) else { return };
    // Its own web files, because the running copy is using the usual ones.
    let mut context = WebContext::new(Some(std::env::temp_dir().join("squeeze-notice")));
    let builder = WebViewBuilder::new_with_web_context(&mut context).with_html(if updated { RUNNING_PAGE.replace(RUNNING_NOTE, UPDATED_NOTE) } else { RUNNING_PAGE.into() }).with_devtools(false);
    #[cfg(any(windows, target_os = "macos"))]
    let page = builder.build(&window);
    #[cfg(not(any(windows, target_os = "macos")))]
    let page = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let Some(place) = window.default_vbox() else { return };
        builder.build_gtk(place)
    };
    let Ok(page) = page else { return };
    #[cfg(target_os = "macos")]
    let _menu = mac_menu();
    window.set_focus();
    event_loop.run(move |event, _, control_flow| {
        let _keep = (&page, &context, &window);
        *control_flow = ControlFlow::Wait;
        if let WinEvent::WindowEvent { event: WindowEvent::CloseRequested, .. } = event { *control_flow = ControlFlow::Exit; }
    });
}

#[cfg(windows)]
fn install_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs").join("TangGangSqueeze"))
}

/// The first time it opens (or when a newer download opens), the app copies itself to
/// %LOCALAPPDATA%\Programs\TangGangSqueeze and adds Start menu and desktop shortcuts, like an installer.
#[cfg(windows)]
fn install(relaunch: bool) -> Option<String> {
    if std::env::var_os("SQUEEZE_NO_INSTALL").is_some() { return None; }
    let exe = std::env::current_exe().ok()?;
    let dir = install_dir()?;
    let target = dir.join("TheSqueeze.exe");
    let same = |a: &PathBuf, b: &PathBuf| a.canonicalize().ok().zip(b.canonicalize().ok()).map(|(a, b)| a == b).unwrap_or(false);
    let shortcuts = |target: &PathBuf| {
        let script = format!(
            "$w = New-Object -ComObject WScript.Shell; foreach ($p in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) {{ \
             $s = $w.CreateShortcut((Join-Path $p 'The Squeeze.lnk')); $s.TargetPath = '{0}'; $s.IconLocation = '{0},0'; \
             $s.Description = 'Pool your spare GPU or CPU with the Tang Gang'; $s.Save() }}",
            target.display().to_string().replace('\'', "''"));
        super::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]);
    };
    if same(&exe, &target) {
        let programs = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft\\Windows\\Start Menu\\Programs\\The Squeeze.lnk"));
        if programs.map(|p| !p.exists()).unwrap_or(false) { shortcuts(&target); }
        return None;
    }
    std::fs::create_dir_all(&dir).ok()?;
    if target.exists() {
        // An old download opened by mistake must not replace a newer app. Open the installed one instead.
        let version = super::run("powershell", &["-NoProfile", "-NonInteractive", "-Command",
            &format!("(Get-Item -LiteralPath '{}').VersionInfo.FileVersion", target.display().to_string().replace('\'', "''"))]).unwrap_or_default();
        if super::update::version_newer(version.trim(), env!("CARGO_PKG_VERSION")) {
            if relaunch && Command::new(&target).arg("--window").spawn().is_ok() { return Some("relaunched".into()); }
            return None;
        }
        let old = dir.join("TheSqueeze.old.exe");
        let _ = std::fs::remove_file(&old);
        if std::fs::rename(&target, &old).is_err() { return None; }
    }
    std::fs::copy(&exe, &target).ok()?;
    shortcuts(&target);
    if relaunch && Command::new(&target).arg("--window").spawn().is_ok() { return Some("relaunched".into()); }
    Some("Added The Squeeze to your Start menu and desktop.".into())
}

/// macOS curl install lands in ~/.squeeze/squeeze. Wrap that binary in an unsigned .app under
/// ~/Applications so Dock and Cmd+Q match a normal Mac app. Still no paid notarization.
#[cfg(target_os = "macos")]
fn install(relaunch: bool) -> Option<String> {
    if std::env::var_os("SQUEEZE_NO_INSTALL").is_some() { return None; }
    let exe = std::env::current_exe().ok()?;
    if exe.components().any(|c| c.as_os_str() == "The Squeeze.app") { return None; }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let place = home.join("Applications").join("The Squeeze.app");
    // Built beside the old one and swapped in, so a copy that is running keeps the files it started with.
    let app = place.with_file_name("The Squeeze.new.app");
    let _ = std::fs::remove_dir_all(&app);
    let macos = app.join("Contents/MacOS");
    let resources = app.join("Contents/Resources");
    std::fs::create_dir_all(&macos).ok()?;
    std::fs::create_dir_all(&resources).ok()?;
    let target = macos.join("TheSqueeze");
    std::fs::copy(&exe, &target).ok()?;
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    }
    let plist = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>The Squeeze</string>
  <key>CFBundleDisplayName</key><string>The Squeeze</string>
  <key>CFBundleIdentifier</key><string>life.tanggang.squeeze</string>
  <key>CFBundleVersion</key><string>{}</string>
  <key>CFBundleShortVersionString</key><string>{}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>TheSqueeze</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
"#, env!("CARGO_PKG_VERSION"), env!("CARGO_PKG_VERSION"));
    std::fs::write(app.join("Contents/Info.plist"), plist).ok()?;
    let _ = std::fs::write(resources.join("icon.png"), include_bytes!("../assets/icon-1024.png"));
    let _ = Command::new("codesign").args(["--force", "--deep", "--sign", "-", "--identifier", "life.tanggang.squeeze"]).arg(&app).status();
    let old = place.with_file_name("The Squeeze.old.app");
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::rename(&place, &old);
    if std::fs::rename(&app, &place).is_err() { let _ = std::fs::rename(&old, &place); return None; }
    let _ = std::fs::remove_dir_all(&old);
    if relaunch && Command::new("open").arg(&place).spawn().is_ok() { return Some("relaunched".into()); }
    Some("Added The Squeeze to your Applications folder.".into())
}

/// Linux: add The Squeeze to the app menu (a .desktop entry and its icon), pointing at wherever this file is.
#[cfg(not(any(windows, target_os = "macos")))]
fn install(relaunch: bool) -> Option<String> {
    // The installer already put the new file where the running copy's was. Nothing says here which version that copy is.
    if !relaunch { return None; }
    if std::env::var_os("SQUEEZE_NO_INSTALL").is_some() { return None; }
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let share = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let entry = share.join("applications/life.tanggang.squeeze.desktop");
    let text = format!("[Desktop Entry]\nType=Application\nName=The Squeeze\nComment=Pool your spare GPU or CPU with the Tang Gang\n\
                        Exec=\"{}\"\nIcon=life.tanggang.squeeze\nTerminal=false\nCategories=Utility;\nStartupWMClass=squeeze\n",
                       exe.display().to_string().replace('"', "\\\""));
    if std::fs::read_to_string(&entry).ok().as_deref() == Some(text.as_str()) { return None; }
    let icon = share.join("icons/hicolor/512x512/apps/life.tanggang.squeeze.png");
    let _ = std::fs::create_dir_all(icon.parent()?);
    let _ = std::fs::write(&icon, include_bytes!("../assets/icon-512.png"));
    std::fs::create_dir_all(entry.parent()?).ok()?;
    std::fs::write(&entry, text).ok()?;
    Some("Added The Squeeze to your app menu.".into())
}

/// Ends the engine (and only the engine) whenever the window closes, even if the window crashes.
/// (macOS and Linux: the engine watches its stdin instead and exits when the window's end closes.)
#[cfg(not(windows))]
fn kill_on_close_job() -> isize { 0 }
#[cfg(windows)]
fn kill_on_close_job() -> isize {
    use windows_sys::Win32::System::JobObjects::*;
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() { return 0; }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _,
                                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
        job as isize
    }
}

/// Links open in the juicer's own browser. Only web addresses, never files or programs.
fn open(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") && !url.starts_with(ORIGIN) {
        #[cfg(windows)]
        let _ = Command::new("explorer").arg(url).creation_flags(NO_WINDOW).spawn();
        #[cfg(target_os = "macos")]
        let _ = Command::new("open").arg(url).spawn();
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = Command::new("xdg-open").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

// ------------------------------------------------------------------ the window

#[cfg(windows)]
fn window_icon() -> Option<Icon> {
    use tao::platform::windows::IconExtWindows;
    Icon::from_resource(1, None).ok()
}
/// The Dock shows the .app's own icon on macOS.
#[cfg(target_os = "macos")]
fn window_icon() -> Option<Icon> { None }
#[cfg(not(any(windows, target_os = "macos")))]
fn window_icon() -> Option<Icon> { Icon::from_rgba(include_bytes!("../assets/icon-64.rgba").to_vec(), 64, 64).ok() }

/// macOS: the app menu, so the usual shortcuts work (Cmd+V to paste the join code, Cmd+Q to quit).
#[cfg(target_os = "macos")]
fn mac_menu() -> muda::Menu {
    use muda::{Menu, PredefinedMenuItem, Submenu};
    let menu = Menu::new();
    let app = Submenu::with_items("The Squeeze", true, &[
        &PredefinedMenuItem::about(None, None), &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(None), &PredefinedMenuItem::hide_others(None), &PredefinedMenuItem::show_all(None),
        &PredefinedMenuItem::separator(), &PredefinedMenuItem::quit(None),
    ]).expect("menu");
    let edit = Submenu::with_items("Edit", true, &[
        &PredefinedMenuItem::undo(None), &PredefinedMenuItem::redo(None), &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None), &PredefinedMenuItem::copy(None), &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ]).expect("menu");
    let window = Submenu::with_items("Window", true, &[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::close_window(None)]).expect("menu");
    let _ = menu.append_items(&[&app, &edit, &window]);
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    menu
}

pub fn run() {
    super::load_utc_offset();
    own_exe();
    if !single_instance() {
        // An update opened while the app runs: put it in place now, or the next start would open the old version again.
        let updated = install(false).is_some();
        return already_running(updated);
    }
    let installed_note = install(true);
    if installed_note.as_deref() == Some("relaunched") { return; }

    let config = super::load_config();
    // SQUEEZE_TEST_THEME=dark|light overrides the setting for screenshot tests. Dark is the default.
    let theme_pref = std::env::var("SQUEEZE_TEST_THEME").ok().filter(|t| !t.is_empty())
        .or_else(|| config.as_ref().map(|c| c.theme.clone())).unwrap_or_default();
    let start_dark = theme_pref != "light";

    let event_loop = EventLoopBuilder::<Wake>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let icon = window_icon();
    let window = WindowBuilder::new()
        .with_title("The Squeeze")
        .with_inner_size(LogicalSize::new(1060.0, 760.0))
        .with_min_inner_size(LogicalSize::new(900.0, 640.0))
        .with_theme(Some(if start_dark { Theme::Dark } else { Theme::Light }))
        .with_background_color(if start_dark { (0x0e, 0x0e, 0x10, 255) } else { (0xf5, 0xf5, 0xf6, 255) })
        .with_window_icon(icon)
        .build(&event_loop)
        .expect("The Squeeze could not open its window");

    let keep_days = config.as_ref().map(|c| c.keep_activity_days).unwrap_or(7).max(1);
    let shared = Arc::new(Mutex::new(Shared { keep_days, events: load_activity(keep_days), catalog: super::runner::cached_catalog(), ..Default::default() }));

    // WebView2 keeps its own files next to the settings, not next to the exe.
    let data_dir = super::config_path().with_file_name("webview");
    let _ = std::fs::create_dir_all(&data_dir);
    let mut context = WebContext::new(Some(data_dir));
    let page = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("squeeze".into(), |_id, request| serve(request))
        .with_url(format!("{ORIGIN}/index.html"))
        .with_ipc_handler(move |request: Request<String>| { let _ = page.send_event(Wake::Page(request.into_body())); })
        .with_navigation_handler(|url| {
            if url.starts_with(ORIGIN) || url == "about:blank" { return true; }
            open(&url);
            false
        })
        .with_new_window_req_handler(|url, _features| { open(&url); NewWindowResponse::Deny })
        .with_background_color(if start_dark { (0x0e, 0x0e, 0x10, 255) } else { (0xf5, 0xf5, 0xf6, 255) })
        .with_devtools(false)
        .with_hotkeys_zoom(false)
        .with_clipboard(true);
    #[cfg(windows)]
    let webview = {
        use wry::WebViewBuilderExtWindows;
        builder.with_browser_accelerator_keys(false).with_default_context_menus(false).build(&window)
            .expect("The Squeeze could not open its page (is the WebView2 runtime installed?)")
    };
    #[cfg(target_os = "macos")]
    let webview = builder.build(&window).expect("The Squeeze could not open its page");
    #[cfg(not(any(windows, target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("The Squeeze could not open its window"))
            .expect("The Squeeze could not open its page (is WebKitGTK 4.1 installed?)")
    };
    #[cfg(target_os = "macos")]
    let _menu = mac_menu();

    let mut app = App {
        shared, engine: None, job: kill_on_close_job(), joining: false, recovering: false, installed_note, config,
        proxy: proxy.clone(), page_ready: false, last_sent: String::new(),
    };
    app.watch_hub();
    {
        let (shared, proxy) = (app.shared.clone(), proxy.clone());
        thread::spawn(move || {
            let hw = super::detect_hardware();
            let raw_mb = super::shareable_memory(hw.vram_mb, hw.ram_mb, &hw.backend, 0);
            let name = if hw.vram_mb > 0 { format!("{} · {} GB", hw.gpu, (hw.vram_mb + 512) / 1024) } else { "No graphics card found".into() };
            { let mut s = shared.lock().unwrap(); s.gpu = name; s.vram_mb = raw_mb; s.backend = hw.backend.clone(); }
            let _ = proxy.send_event(Wake::Changed);
        });
    }
    // A heartbeat for the idle check and the clock.
    {
        let proxy = proxy.clone();
        thread::spawn(move || loop { thread::sleep(Duration::from_secs(1)); if proxy.send_event(Wake::Changed).is_err() { return; } });
    }
    // Opening the window never starts work on its own: the juicer presses Start.
    // (SQUEEZE_TEST_START=1 presses it for screenshot tests.)
    if app.config.is_some() && std::env::var_os("SQUEEZE_TEST_START").is_some() { app.start_engine(&["start"]); }

    let _context = context;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            WinEvent::UserEvent(Wake::Pair(reply)) => {
                let _ = webview.evaluate_script(&format!("window.pairReply({reply})"));
            }
            WinEvent::UserEvent(Wake::Recovery(restore, outcome)) => {
                app.recovering = false;
                if restore && outcome.is_ok() {
                    app.config = super::load_config();
                    let mut shared = app.shared.lock().unwrap();
                    shared.failed = None;
                    shared.account_revision += 1;
                }
                app.tick(&window, &webview);
                let ok = outcome.is_ok();
                let message = outcome.unwrap_or_else(String::from);
                let response = json!({"restore":restore,"ok":ok,"message":message});
                let _ = webview.evaluate_script(&format!("window.recoveryResult({response})"));
            }
            WinEvent::UserEvent(Wake::Changed) => app.tick(&window, &webview),
            WinEvent::UserEvent(Wake::Page(msg)) => { app.command(&msg, &window); app.tick(&window, &webview); }
            WinEvent::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                end_by_deadline();
                window.set_visible(false);
                *control_flow = ControlFlow::Exit;
            }
            // Also reached by Cmd+Q. The job object would end the engine too, but its job would wait 15 minutes for someone else.
            WinEvent::LoopDestroyed => {
                end_by_deadline();
                if std::env::var_os("SQUEEZE_TEST_STUCK").is_some() { loop { thread::park(); } }
                if let Some(child) = app.engine.take() {
                    end_engine(child);
                    if let Some(config) = super::load_config() { leave(&config, 3); }
                }
            }
            _ => {}
        }
    });
}

/// A closed app must be gone. One that hangs while closing has no window, and keeps the next one from opening.
/// Normal closing takes under a second, or up to about four when a job is handed back.
fn end_by_deadline() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| { thread::spawn(|| {
        thread::sleep(Duration::from_secs(8));
        // Skips the shutdown steps of loaded libraries, which may be what hangs. The engine ends with this process.
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
            TerminateProcess(GetCurrentProcess(), 0);
        }
        std::process::exit(0);
    }); });
}

/// How the engine's message starts when the hub refuses the key.
const KEY_ENDED: &str = "This key is no longer active";

struct App {
    shared: Arc<Mutex<Shared>>,
    engine: Option<Child>,
    #[cfg_attr(not(windows), allow(dead_code))]
    job: isize,
    joining: bool,
    recovering: bool,
    installed_note: Option<String>,
    /// The saved settings, changed from the Settings page and written on every change.
    config: Option<super::Config>,
    proxy: EventLoopProxy<Wake>,
    page_ready: bool,
    last_sent: String,
}

/// This app's file, read once at the start: after an update replaces it on Linux, the system reports a name that is gone.
fn own_exe() -> Option<PathBuf> {
    static EXE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    EXE.get_or_init(|| std::env::current_exe().ok()).clone()
}

/// Gives the seat and any unfinished job back right away.
fn leave(config: &super::Config, seconds: u64) {
    let _ = super::agent(seconds).post(&format!("{}/v1/jobs/next", config.hub.trim_end_matches('/')))
        .set("authorization", &format!("Bearer {}", config.token))
        .send_json(json!({"models": [], "paused": true, "fresh": true, "leave": true}));
}

impl App {
    fn start_engine(&mut self, args: &[&str]) {
        let Some(exe) = own_exe() else { return };
        if let Some(old) = self.engine.take() { end_engine(old); }
        let generation = {
            let mut s = self.shared.lock().unwrap();
            s.failed = None; s.exited = false; s.session_done = 0; s.last_receipt = None; s.title = "The Squeeze · starting".into(); s.progress = None;
            s.timings.clear();
            s.generation += 1;
            s.generation
        };
        let mut command = Command::new(exe);
        command.arg("--engine").args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Windows: the job object ends the engine with the window. Elsewhere the engine holds the other end of
        // this pipe and exits when it closes, which happens however the window ends.
        #[cfg(windows)]
        command.stdin(Stdio::null()).creation_flags(NO_WINDOW);
        #[cfg(not(windows))]
        {
            // Its own process group, so Stop also ends a member job's runner it started.
            use std::os::unix::process::CommandExt as _;
            command.stdin(Stdio::piped()).process_group(0);
        }
        let child = command.spawn();
        let Ok(mut child) = child else {
            self.shared.lock().unwrap().failed = Some("The Squeeze could not start its engine.".into());
            return;
        };
        #[cfg(windows)]
        if self.job != 0 {
            use std::os::windows::io::AsRawHandle;
            unsafe { windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.job as _, child.as_raw_handle() as _); }
        }
        let out = child.stdout.take().map(|o| Box::new(o) as Box<dyn Read + Send>);
        let err = child.stderr.take().map(|e| Box::new(e) as Box<dyn Read + Send>);
        for stream in [out, err].into_iter().flatten() {
            let (shared, proxy) = (self.shared.clone(), self.proxy.clone());
            thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    if shared.lock().unwrap().generation != generation { return; }
                    for part in line.split('\r') { take_line(&shared, part); }
                    let _ = proxy.send_event(Wake::Changed);
                }
                let mut s = shared.lock().unwrap();
                if s.generation == generation { s.exited = true; }
                drop(s);
                let _ = proxy.send_event(Wake::Changed);
            });
        }
        self.engine = Some(child);
    }

    /// Stop right away. An orange in progress goes straight back to the queue for someone else.
    fn stop_engine(&mut self) {
        if let Some(child) = self.engine.take() { end_engine(child); }
        {
            let mut s = self.shared.lock().unwrap();
            s.generation += 1;
            s.failed = None; s.exited = false; s.progress = None; s.title = "The Squeeze · ready".into();
        }
        push_event(&self.shared, "Stopped".into());
        if let Some(config) = super::load_config() {
            thread::spawn(move || leave(&config, 15));
        }
    }

    /// Every minute: this computer's totals and tier from the hub, and the tier ladder.
    fn watch_hub(&self) {
        let (shared, proxy) = (self.shared.clone(), self.proxy.clone());
        let mut last_catalog: Option<Instant> = None;
        let mut hardware: Option<(super::Hardware, Instant)> = None;
        thread::spawn(move || loop {
            if let Some(config) = super::load_config() {
                let base = config.hub.trim_end_matches('/').to_string();
                {
                    // Reading the hardware starts other programs, so not every minute.
                    if hardware.as_ref().is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(600)) {
                        hardware = Some((super::detect_hardware(), Instant::now()));
                    }
                    let hw = hardware.as_ref().map(|(hw, _)| hw.clone()).unwrap_or_default();
                    let raw_mb = super::shareable_memory(hw.vram_mb, hw.ram_mb, &hw.backend, 0);
                    let name = if hw.vram_mb > 0 { format!("{} · {} GB", hw.gpu, (hw.vram_mb + 512) / 1024) } else { "No graphics card found".into() };
                    let usage = if hw.backend == "cuda" { cuda_usage() } else { None };
                    let mut s = shared.lock().unwrap();
                    s.gpu = name; s.vram_mb = raw_mb; s.backend = hw.backend; s.gpu_usage = usage;
                }
                let account_revision = shared.lock().unwrap().account_revision;
                let account = super::agent(15).get(&format!("{base}/v1/me"))
                    .set("authorization", &format!("Bearer {}", config.token)).call();
                {
                    let mut s = shared.lock().unwrap();
                    s.hub_health = match account {
                        Ok(response) => match response.into_json::<Value>() {
                            Ok(mut me) if me.is_object() => {
                                // A poll that began before a receipt can still refresh the detailed
                                // summaries. Keep the newer receipt's counters until the next poll.
                                if s.account_revision != account_revision {
                                    for key in ["points", "jobs_done", "hours_given"] {
                                        if let Some(value) = s.me.get(key) { me[key] = value.clone(); }
                                    }
                                }
                                s.tier = me["tier"].as_u64();
                                s.me = me;
                                "Connected"
                            }
                            Ok(_) => "Unexpected service response",
                            Err(_) => "Unexpected service response",
                        },
                        Err(ureq::Error::Status(401 | 403, _)) => "Membership needs attention",
                        Err(_) => "Service unavailable at last check",
                    }.into();
                }
                // Member work's pinned models: every ten minutes is plenty.
                if last_catalog.map(|t: Instant| t.elapsed() > Duration::from_secs(600)).unwrap_or(true) {
                    let hub = super::Hub { url: base.clone(), token: config.token.clone() };
                    let catalog = super::runner::catalog(&hub);
                    if !catalog.is_null() { shared.lock().unwrap().catalog = catalog; last_catalog = Some(Instant::now()); }
                }
                if let Ok(needs) = super::agent(15).get(&format!("{base}/v1/needs")).call().map_err(|_| ()).and_then(|r| r.into_json::<Value>().map_err(|_| ())) {
                    let mut s = shared.lock().unwrap();
                    if s.ladder.is_null() { s.ladder = needs["ladder"].clone(); }
                    let tier = s.tier;
                    drop(s);
                    let status = match tier {
                        Some(tier) => model_status(&needs, tier),
                        None => json!({"state": "unknown", "detail": "Waiting for this computer's tier from the Squeeze."}),
                    };
                    shared.lock().unwrap().models = status;
                }
                check_release(&shared, false);
                let _ = proxy.send_event(Wake::Changed);
                thread::sleep(Duration::from_secs(60));
            } else {
                thread::sleep(Duration::from_secs(3));
            }
        });
    }

    /// Write settings for the running engine to pick up at its next check-in.
    fn save(&mut self) {
        let Some(config) = &self.config else { return };
        let _ = super::save_config(config);
        let days = config.keep_activity_days.max(1);
        {
            let mut s = self.shared.lock().unwrap();
            s.keep_days = days;
            let cutoff = now_unix() - days as i64 * 86_400;
            s.events.retain(|e| e.at >= cutoff);
            save_activity(&s.events, days);
        }
    }

    /// Settings the page may change. Anything else in the message (the key, the hub) is ignored.
    fn apply_settings(&mut self, patch: &Value) -> bool {
        let Some(c) = &mut self.config else { return false };
        let b = |k: &str, v: &mut bool| if let Some(x) = patch[k].as_bool() { *v = x; };
        b("start_when_idle", &mut c.start_when_idle);
        b("idle_only", &mut c.idle_only);
        if let Some(x) = patch["hours"].as_str() { c.hours = x.chars().take(20).collect(); }
        if let Some(x) = patch["max_jobs_per_hour"].as_u64() { c.max_jobs_per_hour = x.min(500) as u32; }
        b("pause_on_battery", &mut c.pause_on_battery);
        b("pause_for_games", &mut c.pause_for_games);
        b("start_ollama", &mut c.start_ollama);
        b("answer_ask", &mut c.answer_ask);
        b("work_notifications", &mut c.work_notifications);
        b("paused", &mut c.paused);
        b("squeeze_archive", &mut c.squeeze_archive);
        b("squeeze_archive_match", &mut c.squeeze_archive_match);
        if let Some(x) = patch["idle_minutes"].as_u64() { c.idle_minutes = x.clamp(1, 600) as u32; }
        if let Some(x) = patch["vram_cap_mb"].as_u64() { c.vram_cap_mb = x; }
        if let Some(x) = patch["keep_activity_days"].as_u64() { c.keep_activity_days = x.clamp(1, 365) as u32; }
        if let Some(x) = patch["ollama"].as_str() {
            let trimmed = x.trim();
            if trimmed.is_empty() || super::local_ollama_host(trimmed) { c.ollama = trimmed.chars().take(200).collect(); }
        }
        if let Some(x) = patch["mode"].as_str() { if ["gpu", "cpu", "both"].contains(&x) { c.mode = x.into(); } }
        if let Some(x) = patch["theme"].as_str() { if matches!(x, "" | "dark" | "light" | "system") { c.theme = x.into(); } }
        true
    }

    /// Downloads, checks and unpacks a member kind's program and model, off the main thread, with progress for the page.
    fn install(&self, kind: &str) {
        let (catalog, backend, vram) = {
            let s = self.shared.lock().unwrap();
            if s.installs.get(kind).map(|i| i.running).unwrap_or(false) { return; }
            let cap = self.config.as_ref().map(|c| c.vram_cap_mb).unwrap_or(0);
            (s.catalog.clone(), s.backend.clone(), super::usable_memory(if cap > 0 { s.vram_mb.min(cap) } else { s.vram_mb }, &s.backend))
        };
        let view = super::runner::kind_view(&catalog, kind, "", true, &backend, vram);
        if view["ready"].as_bool().unwrap_or(false) || !view["possible"].as_bool().unwrap_or(false) { return; }
        let cancel = Arc::new(AtomicBool::new(false));
        self.shared.lock().unwrap().installs.insert(kind.to_string(), Install { running: true, total: view["missing"].as_u64().unwrap_or(0), cancel: cancel.clone(), ..Default::default() });
        let (shared, proxy, kind) = (self.shared.clone(), self.proxy.clone(), kind.to_string());
        let what = if kind == "image" { "Images" } else { "Upscaling" };
        push_event(&self.shared, format!("{what}: downloading, one time"));
        thread::spawn(move || {
            let mut last = Instant::now();
            let mut progress = |done: u64, total: u64| {
                if let Some(i) = shared.lock().unwrap().installs.get_mut(&kind) { i.done = done; i.total = total; }
                if last.elapsed() > Duration::from_millis(500) { last = Instant::now(); let _ = proxy.send_event(Wake::Changed); }
            };
            let outcome = super::runner::install(&kind, &catalog, &backend, vram, &mut progress, &cancel);
            {
                let mut s = shared.lock().unwrap();
                match &outcome {
                    Ok(model) => { s.installs.remove(&kind); add_event(&mut s, format!("{what}: ready ({model})")); }
                    Err(e) if e == "cancelled" => { s.installs.remove(&kind); }
                    Err(e) => {
                        if let Some(i) = s.installs.get_mut(&kind) { i.running = false; i.error = Some(e.clone()); }
                        add_event(&mut s, format!("{what}: the download stopped ({e})"));
                    }
                }
            }
            // A failed or cancelled download turns the switch back off.
            if outcome.is_err() {
                if let Some(mut c) = super::load_config() {
                    if kind == "image" { c.squeeze_images = false } else { c.squeeze_upscale = false }
                    let _ = super::save_config(&c);
                }
            }
            let _ = proxy.send_event(Wake::Changed);
        });
    }

    fn save_name(&self, name: String) {
        let Some(config) = super::load_config() else { return };
        let (shared, proxy) = (self.shared.clone(), self.proxy.clone());
        shared.lock().unwrap().name_msg = Some((true, "Saving…".into()));
        thread::spawn(move || {
            let result = super::agent(15).post(&format!("{}/v1/me/name", config.hub.trim_end_matches('/')))
                .set("authorization", &format!("Bearer {}", config.token)).send_json(json!({"username": name}));
            let outcome = match result {
                Ok(r) => {
                    let v: Value = r.into_json().unwrap_or_default();
                    let mut s = shared.lock().unwrap();
                    if s.me.is_object() { s.me["username"] = v["username"].clone(); }
                    let tag = s.me["tag"].as_str().map(|t| format!(" #{t}")).unwrap_or_default();
                    (true, if v["username"].is_null() { format!("Name removed. You're Juicer{tag} on the board.") } else { format!("Saved. You're @{}{tag} on the board.", v["username"].as_str().unwrap_or("")) })
                }
                Err(ureq::Error::Status(_, r)) => {
                    let v: Value = r.into_json().unwrap_or_default();
                    (false, v["error"].as_str().unwrap_or("That name didn't save. Try another.").to_string())
                }
                Err(_) => (false, "Couldn't reach the Squeeze. Try again in a moment.".into()),
            };
            shared.lock().unwrap().name_msg = Some(outcome);
            let _ = proxy.send_event(Wake::Changed);
        });
    }

    /// What the page asked for.
    fn command(&mut self, raw: &str, window: &Window) {
        let Ok(msg) = serde_json::from_str::<Value>(raw) else { return };
        match msg["cmd"].as_str().unwrap_or("") {
            "check_update" => {
                let (shared, proxy) = (self.shared.clone(), self.proxy.clone());
                thread::spawn(move || {
                    check_release(&shared, true);
                    let _ = proxy.send_event(Wake::Changed);
                });
            }
            "ready" => { self.page_ready = true; self.last_sent.clear(); }
            "start" => {
                if let Some(c) = &mut self.config { if c.paused { c.paused = false; let _ = super::save_config(c); } }
                if self.config.is_some() { self.start_engine(&["start"]); }
            }
            "again" => if self.config.is_some() { self.start_engine(&["start"]); },
            "stop" => self.stop_engine(),
            // The hub refused this key for good. Set it aside, so a new code or a recovery code can be typed in.
            "forget" => {
                let mut s = self.shared.lock().unwrap();
                if !s.failed.as_deref().is_some_and(|f| f.starts_with(KEY_ENDED)) { return; }
                let path = super::config_path();
                if std::fs::rename(&path, path.with_file_name("config.old.json")).is_err() { return; }
                (s.failed, s.exited, s.me, s.tier) = (None, false, Value::Null, None);
                drop(s);
                (self.engine, self.config) = (None, None);
            }
            "pair" => {
                let proxy = self.proxy.clone();
                let data = msg["data"].clone();
                thread::spawn(move || {
                    let reply = super::recovery::pair(data).unwrap_or_else(|_| json!({"error": true}));
                    let _ = proxy.send_event(Wake::Pair(reply));
                });
            }
            "restore" | "issue_recovery" => {
                let restore = msg["cmd"] == "restore";
                if self.recovering || self.joining || restore == self.config.is_some() { return; }
                self.recovering = true;
                let proxy = self.proxy.clone();
                let matching = msg["archive_matching"] == true;
                let code = msg["code"].as_str().unwrap_or_default().to_owned();
                thread::spawn(move || {
                    let result = if restore { super::recovery::restore(&code, matching) } else { super::recovery::issue() };
                    let _ = proxy.send_event(Wake::Recovery(restore, result));
                });
            }
            "join" => {
                if self.recovering || self.config.is_some() { return; }
                let code: String = msg["code"].as_str().unwrap_or("").trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect();
                if code.to_ascii_uppercase().starts_with("SQZR-") { return; }
                if code.len() >= 6 && !self.joining {
                    self.joining = true;
                    let mut args = vec!["join", "--code", &code];
                    if msg["archive_matching"] == true { args.push("--archive-matching"); }
                    self.start_engine(&args);
                }
            }
            "config" => {
                if self.apply_settings(&msg["config"]) { self.save(); }
            }
            "name" => {
                let name: String = msg["name"].as_str().unwrap_or("").trim().chars().take(20).collect();
                self.save_name(name);
            }
            "open" => open(msg["url"].as_str().unwrap_or("")),
            "guide_done" => if std::env::var_os("SQUEEZE_TEST_VIEW").is_none() { mark_guide_seen(); },
            "clear_activity" => {
                let mut s = self.shared.lock().unwrap();
                s.events.clear();
                let days = s.keep_days.max(1);
                save_activity(&s.events, days);
            }
            // "What I squeeze": a member kind turns on once its download is here; turning one on starts the download.
            "kind" => {
                let kind = msg["kind"].as_str().unwrap_or("");
                if !["image", "upscale"].contains(&kind) { return; }
                let on = msg["on"].as_bool().unwrap_or(false);
                if let Some(c) = &mut self.config {
                    if kind == "image" { c.squeeze_images = on } else { c.squeeze_upscale = on }
                }
                self.save();
                if on { self.install(kind); } else if let Some(i) = self.shared.lock().unwrap().installs.get(kind) { i.cancel.store(true, std::sync::atomic::Ordering::Relaxed); }
            }
            "remove_kind" => {
                let kind = msg["kind"].as_str().unwrap_or("").to_string();
                if !["image", "upscale"].contains(&kind.as_str()) { return; }
                if let Some(c) = &mut self.config { if kind == "image" { c.squeeze_images = false } else { c.squeeze_upscale = false } }
                self.save();
                let (catalog, backend) = { let s = self.shared.lock().unwrap(); (s.catalog.clone(), s.backend.clone()) };
                super::runner::remove(&kind, &catalog, &backend);
                self.shared.lock().unwrap().installs.remove(&kind);
                push_event(&self.shared, format!("Removed the {} download", if kind == "image" { "images" } else { "upscaling" }));
            }
            "theme" => window.set_theme(Some(if msg["dark"].as_bool().unwrap_or(true) { Theme::Dark } else { Theme::Light })),
            _ => {}
        }
    }

    fn state_name(&mut self, s: &Shared, configured: bool) -> &'static str {
        // Join writes config before prepare finishes. Keep `joining` until tick sees the join engine exit.
        if self.joining && s.failed.is_some() { self.joining = false; }
        if !configured && !self.joining { "join" }
        else if self.joining { "getting ready" }
        else if s.failed.is_some() || s.exited { "stopped" }
        else if self.engine.is_none() { "ready" }
        else if s.title.ends_with("squeezing") { "squeezing" }
        else if s.title.ends_with("standing by") { "standing by" }
        else if s.title.ends_with("paused") { "paused" }
        else if s.title.ends_with("in line") { "in line" }
        else if s.title.ends_with("getting ready") { "getting ready" }
        else { "starting" }
    }

    /// Once a second and after anything changes: start when idle, flash for a seat, and hand the page the state if it changed.
    fn tick(&mut self, window: &Window, webview: &WebView) {
        let configured = super::config_path().exists();
        // The settings file is the truth: a terminal command or a stopped download may have changed it.
        if !configured { self.config = None; } else if let Some(config) = super::load_config() { self.config = Some(config); }
        else if self.config.is_none() {
            self.shared.lock().unwrap().failed = Some("Your settings file can't be read, so your key is out of reach. Restore the file from a backup, or use your recovery code on a computer that hasn't joined yet.".into());
        }
        if self.joining {
            let finished = {
                let s = self.shared.lock().unwrap();
                s.exited || s.failed.is_some()
            };
            if finished {
                let failed = self.shared.lock().unwrap().failed.is_some();
                if !failed {
                    if let Some(mut child) = self.engine.take() { let _ = child.wait(); }
                    let mut s = self.shared.lock().unwrap();
                    s.exited = false;
                    s.title = "The Squeeze · ready".into();
                    let parts: Vec<String> = s.events.iter()
                        .filter(|e| e.text.starts_with("Joined") || e.text.starts_with("Downloading") || e.text.contains("Ollama"))
                        .take(6)
                        .map(|e| e.text.clone())
                        .collect();
                    let note = if parts.is_empty() {
                        "This computer is ready. Press Start when you want it to squeeze.".into()
                    } else {
                        format!("{}. Press Start when you want this computer to squeeze.", parts.into_iter().rev().collect::<Vec<_>>().join(". "))
                    };
                    s.ready_note = Some(note);
                    drop(s);
                    self.config = super::load_config();
                    self.joining = false;
                    push_event(&self.shared, "Ready. Press Start when you want this computer to squeeze.".into());
                } else {
                    self.joining = false;
                }
            }
        }
        let shared = self.shared.clone();
        let mut s = shared.lock().unwrap();
        let state = self.state_name(&s, configured);
        if std::mem::take(&mut s.seat_ping) { window.request_user_attention(Some(UserAttentionType::Informational)); }

        if !self.page_ready { return; }

        // The key never goes to the page.
        let config = self.config.as_ref().map(|c| { let mut v = serde_json::to_value(c).unwrap_or(Value::Null); v["token"] = json!(""); v["rapid_ocr"] = json!(c.rapid_ocr.is_some()); v });
        let test_view = std::env::var("SQUEEZE_TEST_VIEW").unwrap_or_default();
        let test_step = std::env::var("SQUEEZE_TEST_GUIDE_STEP").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let test_theme = std::env::var("SQUEEZE_TEST_THEME").unwrap_or_default();
        // "What I squeeze": each member kind, what it needs, and its download.
        let cap = self.config.as_ref().map(|c| c.vram_cap_mb).unwrap_or(0);
        let vram = super::usable_memory(if cap > 0 { s.vram_mb.min(cap) } else { s.vram_mb }, &s.backend);
        let open = |k: &str| s.catalog["kinds"].as_array().map(|a| a.iter().any(|x| x["name"] == k && x["enabled"] == true)).unwrap_or(true);
        let member: Vec<Value> = [("image", "Images"), ("upscale", "Upscaling"), ("3d", "3D models")].iter().map(|(k, label)| {
            let mut v = super::runner::kind_view(&s.catalog, k, label, open(k), &s.backend, vram);
            if let Some(i) = s.installs.get(*k) { v["install"] = json!({"done": i.done, "total": i.total, "running": i.running, "error": i.error}); }
            v
        }).collect();
        let payload = json!({
            "configured": configured,
            "state": state,
            "failed": s.failed,
            "exited": s.exited,
            "progress": s.progress.as_ref().map(|(p, t)| json!([p, t])),
            "events": s.events.iter().take(200).collect::<Vec<_>>(),
            "session_done": s.session_done,
            "last_receipt": s.last_receipt,
            "current_kind": s.current_kind,
            "me": if s.me.is_null() { Value::Null } else { s.me.clone() },
            "ladder": s.ladder,
            "tier": s.tier,
            "gpu": s.gpu,
            "vram_mb": s.vram_mb,
            "backend": s.backend,
            "models": s.models,
            "ready_note": s.ready_note,
            "line": s.line.map(|(p, n)| json!([p, n])),
            "config": config,
            "member": member,
            "version": env!("CARGO_PKG_VERSION"),
            "update": s.update.clone(),
            "update_status": s.update_status,
            "hub_health": s.hub_health,
            "gpu_usage": s.gpu_usage,
            "timings": s.timings.iter().map(|(&kind, samples)| {
                json!({"kind": kind, "samples": samples.len(), "median_ms": median_ms(samples)})
            }).collect::<Vec<_>>(),
            "os": std::env::consts::OS,
            "installed_note": self.installed_note,
            "guide_seen": guide_seen(),
            "name_msg": s.name_msg.as_ref().map(|(ok, m)| json!([ok, m])),
            "utc_offset_min": super::UTC_OFFSET_MIN.load(std::sync::atomic::Ordering::Relaxed),
            // To the minute, so the page redraws once a minute for the date, not every second.
            "now": now_unix() / 60 * 60,
            "test": { "view": test_view, "step": test_step, "theme": test_theme },
        });
        drop(s);
        let text = payload.to_string();
        if text != self.last_sent && webview.evaluate_script(&format!("window.squeeze&&window.squeeze.render({text})")).is_ok() {
            self.last_sent = text;
        }
    }
}

/// Ends the engine and anything it started. Windows: the engine's own job object ends its runner with it.
fn end_engine(mut child: Child) {
    #[cfg(not(windows))]
    { let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", child.id())]).stdout(Stdio::null()).stderr(Stdio::null()).status(); }
    let _ = child.kill();
    let _ = child.wait();
}

// System-wide activity of the highest-memory NVIDIA card, matching hardware detection.
fn cuda_usage() -> Option<(u64, u64, u64)> {
    super::run("nvidia-smi", &["--query-gpu=utilization.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"])?
        .lines().filter_map(|row| {
            let mut fields = row.split(',').map(|f| f.trim().parse::<u64>().ok());
            Some((fields.next()??, fields.next()??, fields.next()??))
        }).max_by_key(|&(_, _, total)| total)
}

fn check_release(shared: &Arc<Mutex<Shared>>, manual: bool) {
    let mut s = shared.lock().unwrap();
    if s.update_status == "Checking for updates…"
        || (!manual && s.update_checked.is_some_and(|t| t.elapsed() < Duration::from_secs(86_400))) { return; }
    s.update_checked = Some(Instant::now());
    s.update_status = "Checking for updates…".into();
    drop(s);
    let hub = super::load_config().map(|c| c.hub).unwrap_or_else(|| super::DEFAULT_HUB.into());
    let release = super::update::latest(&hub);
    let mut s = shared.lock().unwrap();
    s.update_status = match release {
        Some(r) if super::update::version_newer(&r.version, env!("CARGO_PKG_VERSION")) => {
            s.update = Some(json!({ "version": r.version, "url": r.url, "notes": r.notes, "how": super::update::how() }));
            "Update available"
        }
        Some(_) => { s.update = None; "You're up to date" }
        None => "Could not check for updates",
    }.into();
}

fn model_status(needs: &Value, tier: u64) -> Value {
    let usable = super::usable_for_tier(needs, tier);
    if usable.is_empty() { return json!({"state": "match", "detail": "Link checks need no model."}); }
    let Ok(local) = super::local_models() else { return json!({"state": "unknown", "detail": "Ollama is unavailable. Open Ollama to prepare the archive models."}); };
    let missing = super::missing_for_tier(&local, &usable);
    if missing.is_empty() { json!({"state": "match", "detail": "Models match the archive."}) }
    else { json!({"state": "differ", "detail": missing.join(". ")}) }
}

fn push_event(shared: &Arc<Mutex<Shared>>, text: String) {
    let mut s = shared.lock().unwrap();
    add_event(&mut s, text);
}

fn add_event(s: &mut Shared, text: String) {
    if s.events.front().map(|e| e.text == text).unwrap_or(false) { return; }
    put_event(s, text);
}

fn put_event(s: &mut Shared, text: String) {
    s.events.push_front(Event { at: now_unix(), time: super::clock()[..5].to_string(), text });
    s.events.truncate(500);
    let days = s.keep_days.max(1);
    save_activity(&s.events, days);
}

fn median_ms(samples: &VecDeque<u64>) -> Option<f64> {
    let mut sorted: Vec<_> = samples.iter().copied().collect();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    let high = *sorted.get(middle)? as f64;
    Some(if sorted.len() % 2 == 0 { (high + sorted[middle - 1] as f64) / 2.0 } else { high })
}

fn merge_account(shared: &mut Shared, account: Value) {
    let Value::Object(fields) = account else { return };
    if !shared.me.is_object() { shared.me = json!({}); }
    for (key, value) in fields {
        if key == "tier" { shared.tier = value.as_u64().or(shared.tier); }
        shared.me[key] = value;
    }
    shared.account_revision = shared.account_revision.wrapping_add(1);
}

#[derive(Deserialize)]
struct ReceiptEvent {
    receipt: super::JobReceipt,
    me: Value,
}

/// Turns engine output into window state. Terminal-only lines are dropped.
fn take_line(shared: &Arc<Mutex<Shared>>, raw: &str) {
    let line = raw.trim();
    if line.is_empty() { return; }
    let mut s = shared.lock().unwrap();
    let event = |s: &mut Shared, text: String| add_event(s, text);
    if let Some(timing) = line.strip_prefix("@timing ") {
        if let Some((kind, ms)) = timing.split_once(' ') {
            let kind = match kind {
                "archive.match" => "archive.match",
                "ocr.rapid" => "ocr.rapid",
                "http.check" => "http.check",
                "ollama.chat" => "ollama.chat",
                "ollama.decide" => "ollama.decide",
                "member.image" => "member.image",
                "member.upscale" => "member.upscale",
                _ => return,
            };
            if let Ok(ms) = ms.parse::<u64>() {
                let samples = s.timings.entry(kind).or_default();
                if samples.len() == 31 { samples.pop_front(); }
                samples.push_back(ms);
            }
        }
        return;
    }
    if let Some(t) = line.strip_prefix("@title ") { s.title = t.into(); return; }
    if let Some(t) = line.strip_prefix("@fail ") { s.failed = Some(t.into()); return; }
    if let Some(t) = line.strip_prefix("@progress ") {
        let (pct, text) = t.split_once(' ').unwrap_or((t, ""));
        s.progress = Some((pct.parse().unwrap_or(0), text.trim().into()));
        return;
    }
    if let Some(kind) = line.strip_prefix("@job-kind ") {
        s.current_kind = kind.to_owned();
        return;
    }
    if let Some(account) = line.strip_prefix("@account ") {
        if let Ok(account) = serde_json::from_str(account) { merge_account(&mut s, account); }
        return;
    }
    if let Some(receipt) = line.strip_prefix("@receipt ") {
        if let Ok(ReceiptEvent { receipt, me }) = serde_json::from_str(receipt) {
            merge_account(&mut s, me);
            s.progress = None;
            s.session_done += 1;
            let label = receipt.status();
            s.last_receipt = Some(label.clone());
            // Two jobs in a row can read the same. Both count.
            put_event(&mut s, format!("{label} · {} s", receipt.seconds));
        }
        return;
    }
    if line.starts_with("@live ") {
        s.progress = None;
        return;
    }
    let text = line.strip_prefix('[').and_then(|v| v.split_once("] ")).map(|(_, t)| t).unwrap_or(line);
    if let Some(rest) = text.strip_prefix("In line: #") {
        let place = rest.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(1);
        let seats = rest.split("one of ").nth(1).and_then(|v| v.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(24);
        s.line = Some((place, seats));
        event(&mut s, format!("In line for a seat: #{place}"));
        return;
    }
    if text.starts_with("Your seat is ready") {
        s.line = None;
        s.seat_ping = true;
        event(&mut s, "Your seat opened up. Squeezing now".into());
        return;
    }
    if text.starts_with("Job returned") || text.starts_with("Job did not complete") || text.starts_with("Could not hand in") {
        s.last_receipt = Some(text.to_owned());
    }
    if text.starts_with("Squeezing") || text.starts_with("Standing by") { s.line = None; }
    let say = if let Some(reason) = text.strip_prefix("Standing by: ") {
        if reason.contains("no matching work") { "No jobs waiting for this computer. It checks again on its own.".to_string() }
        else { format!("Standing by: {}", reason.trim_end_matches('.')) }
    } else if text.starts_with("Squeezing oranges for the archive with ") {
        format!("Squeezing with {}", text.trim_start_matches("Squeezing oranges for the archive with ").trim_end_matches('.'))
    } else if let Some(what) = text.strip_prefix("Squeezing an ").or_else(|| text.strip_prefix("Squeezing a ")) {
        format!("Squeezing a{} {}", if text.starts_with("Squeezing an ") { "n" } else { "" }, what.trim_end_matches('.'))
    } else if text.starts_with("Getting ready:") { text.to_string() }
    else if text.starts_with("Nothing to squeeze") { text.split(". Change").next().unwrap_or(text).to_string() }
    else if text.starts_with("Pictures wait") { "Pictures wait for memory".into() }
    else if text.starts_with("Archive work is off") { return; }
    else if text.starts_with("Paused on this computer") { "Paused".into() }
    else if text.starts_with("Paused while") { text.trim_end_matches('.').to_string() }
    else if let Some(r) = text.strip_prefix("Waiting: ") { format!("Waiting: {}", r.split(". Run").next().unwrap_or(r)) }
    else if text.starts_with("Outside your squeeze hours") || text.starts_with("Waiting until") || text.starts_with("Reached your hourly")
        || text.starts_with("Job did not complete") || text.starts_with("Job returned") || text.starts_with("Connection interrupted")
        || text.starts_with("Could not hand in") || text.starts_with("Downloading Ollama") || text.starts_with("Installing Ollama")
        || text.starts_with("Ollama is installed") || text.starts_with("This key is no longer active")
        || text.starts_with("Going on without") || text.starts_with("Ready. Press Start") { text.to_string() }
    else if text.starts_with("Answered an Ask question") { "Answered an Ask question".into() }
    else if let Some(model) = text.strip_prefix("Getting the ").and_then(|v| v.split(" model").next()) { format!("Downloading {model}, one time") }
    else if let Some(gpu) = text.strip_prefix("Found ") { s.gpu = gpu.trim_end_matches('.').to_string(); return; }
    else if let Some(tier) = text.strip_prefix("You're in the Squeeze, juicer. This computer joins as: ") { format!("Joined the Squeeze as {}", tier.trim_end_matches('.')) }
    else { return };
    event(&mut s, say);
}

#[cfg(test)]
mod timing_tests {
    use super::*;

    #[test]
    fn receipt_updates_points_and_job_count_immediately_while_preserving_impact() {
        let shared = Arc::new(Mutex::new(Shared { keep_days: 0, ..Shared::default() }));
        take_line(&shared, r#"@account {"impact":{"leads":4},"points":5}"#);
        // Use the typed pipe handler's account update independently of disk or a network poll.
        let mut s = shared.lock().unwrap();
        merge_account(&mut s, json!({"points":8,"jobs_done":4}));
        assert_eq!(s.me["points"], 8);
        assert_eq!(s.me["jobs_done"], 4);
        assert_eq!(s.me["impact"]["leads"], 4);
        assert_eq!(s.account_revision, 2);
    }

    #[test]
    fn timings_keep_recent_samples_separately_and_take_the_median() {
        let shared = Arc::new(Mutex::new(Shared::default()));
        assert_eq!(median_ms(&VecDeque::new()), None);
        for ms in 0..40 {
            take_line(&shared, &format!("@timing ollama.chat {ms}"));
        }
        take_line(&shared, "@timing http.check 500");
        take_line(&shared, "@timing http.check 100");
        take_line(&shared, "@timing unknown 10");
        take_line(&shared, "@timing http.check invalid");
        let s = shared.lock().unwrap();
        assert_eq!(s.timings.len(), 2);
        assert_eq!(s.timings["ollama.chat"].len(), 31);
        assert_eq!(median_ms(&s.timings["ollama.chat"]), Some(24.0));
        assert_eq!(median_ms(&s.timings["http.check"]), Some(300.0));
    }
}
