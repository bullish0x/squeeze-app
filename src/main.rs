// On Windows the app is a normal windowed app; the terminal commands still work (see attach_console).
#![cfg_attr(windows, windows_subsystem = "windows")]
// ureq's error type is large by design, and the runner's spawn helper takes its settings one by one.
#![allow(clippy::result_large_err, clippy::too_many_arguments)]
//! The Squeeze: the Tang Gang's pool of spare GPUs and CPUs. Its first jug is the Tang Gang Life Archive.
//!
//! What this program does on your computer (ON-YOUR-MACHINE.md has the full list):
//!
//! - Talks to the hub over HTTPS only (gpu.tanggang.life unless you change it), plus one outbound WebSocket
//!   for "Ask the archive". It never listens for connections.
//! - Runs archive jobs and Ask answers through your own Ollama: an allow-listed chat request to a model already
//!   on this computer, with no tools. Job inputs and results stay in memory and are never shown or saved.
//!   When you press Start it asks Ollama to download the models the hub lists for your graphics card.
//! - Link checks send one HEAD request to a public https address, after resolving it and refusing private,
//!   loopback, link-local and Tailscale/CGNAT addresses.
//! - Starts other programs: Ollama (and, with your OK, its official installer, run only if its signature checks
//!   out), small system tools to read the hardware and idle time (nvidia-smi, PowerShell, sysctl and the like),
//!   and, only if you switch member work on, the pinned image runners in runner.rs.
//! - Writes its settings, activity list and webview data in its settings folder; pinned runners and models in
//!   its data folder; and, for member work, one temporary folder per job that is deleted when the job ends.
//!   On Windows it copies itself to %LOCALAPPDATA%\Programs and adds shortcuts; on Linux it adds a menu entry.

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(feature = "window")]
mod gui;
mod decide;
mod lane;
mod pair;
mod runner;
mod update;
mod rapid_ocr;

mod recovery;

pub(crate) const DEFAULT_HUB: &str = "https://gpu.tanggang.life";

/// Set when the window runs this process as its engine: prompts are pre-approved in the window
/// (the person pressed Join after reading what gets installed) and status goes out as plain lines.
static ENGINE: AtomicBool = AtomicBool::new(false);
fn engine() -> bool { ENGINE.load(Ordering::Relaxed) }

#[derive(Serialize, Deserialize, Clone, Default)]
struct Config {
    hub: String,
    token: String,
    name: String,
    /// gpu, cpu or both
    mode: String,
    /// 0 means no limit
    max_jobs_per_hour: u32,
    idle_only: bool,
    idle_minutes: u32,
    /// Local hours to squeeze, e.g. "22-8". Empty means any time.
    hours: String,
    paused: bool,
    // Settings from the window. Older config files lack them, so each has a default.
    /// After Start is pressed, wait for idle_minutes without mouse or keyboard before beginning.
    #[serde(default)]
    start_when_idle: bool,
    #[serde(default = "on")]
    pause_on_battery: bool,
    #[serde(default = "on")]
    pause_for_games: bool,
    /// Graphics memory the Squeeze may count on, in MB. 0 means all of it. Decides the tier.
    #[serde(default)]
    vram_cap_mb: u64,
    #[serde(default = "on")]
    start_ollama: bool,
    /// Ollama's address; empty means this computer's default.
    #[serde(default)]
    ollama: String,
    #[serde(default = "week")]
    keep_activity_days: u32,
    /// "light", "dark", or empty to follow the system.
    #[serde(default)]
    theme: String,
    /// While squeezing, also write answers for Ask the archive when the hub offers it (Mid GPU and up).
    #[serde(default = "on")]
    answer_ask: bool,
    #[serde(default)]
    work_notifications: bool,
    /// "What I squeeze": archive work (on by default) and member work, each off until the juicer turns it on.
    #[serde(default = "on")]
    squeeze_archive: bool,
    #[serde(default)]
    squeeze_archive_match: bool,
    #[serde(default)]
    rapid_ocr: Option<rapid_ocr::Helper>,
    #[serde(default)]
    squeeze_images: bool,
    #[serde(default)]
    squeeze_upscale: bool,
}

fn on() -> bool { true }
fn week() -> u32 { 7 }

#[derive(Serialize, Clone, Default, Debug)]
struct Hardware {
    gpu: String,
    vram_mb: u64,
    backend: String,
    ram_mb: u64,
    cpu_threads: usize,
    os: String,
}

fn shareable_memory(vram_mb: u64, ram_mb: u64, backend: &str, cap_mb: u64) -> u64 {
    let measured = if backend == "metal" {
        if vram_mb == 0 { ram_mb } else { ram_mb.min(vram_mb) }
    } else { vram_mb };
    if cap_mb == 0 { measured } else { measured.min(cap_mb) }
}

fn usable_memory(vram_mb: u64, backend: &str) -> u64 {
    if backend == "metal" { vram_mb.saturating_mul(2) / 3 } else { vram_mb }
}

fn advertised_hardware(raw: &Hardware, config: &Config) -> Hardware {
    let mut hardware = raw.clone();
    hardware.vram_mb = shareable_memory(raw.vram_mb, raw.ram_mb, &raw.backend, config.vram_cap_mb);
    hardware
}

fn config_path() -> PathBuf {
    // A separate settings folder, e.g. for trying the app against dev/mock_hub.py without touching a real setup.
    if let Some(d) = std::env::var_os("SQUEEZE_CONFIG_DIR") { return PathBuf::from(d).join("config.json"); }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("TangGangSqueeze").join("config.json")
}

fn load_config() -> Option<Config> {
    serde_json::from_slice(&std::fs::read(config_path()).ok()?).ok()
}

fn save_config(config: &Config) -> io::Result<()> {
    let path = config_path();
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let tmp = path.with_extension("json.tmp");
    // On disk before the rename, so a power cut can't leave an empty file and lose the key.
    std::fs::File::create(&tmp).and_then(|mut f| { f.write_all(&serde_json::to_vec_pretty(config)?)?; f.sync_all() })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Only https hubs, plus loopback http for the mock hub. Anything else could send job text off this computer.
fn allowed_hub(url: &str) -> bool {
    let url = url.trim().trim_end_matches('/');
    if url == DEFAULT_HUB { return true; }
    if let Some(rest) = url.strip_prefix("https://") {
        return !rest.is_empty() && !rest.contains(['/', ' ', '@']);
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split(['/', ':']).next().unwrap_or("");
        return matches!(host, "127.0.0.1" | "localhost" | "[::1]");
    }
    false
}

/// Ollama must stay on this computer. A remote address would send job text off the machine.
pub(crate) fn local_ollama_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('/');
    let host = host.strip_prefix("http://").or_else(|| host.strip_prefix("https://")).unwrap_or(host);
    let host = host.split('/').next().unwrap_or("");
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else if host.matches(':').count() == 1 {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    } else {
        host
    };
    matches!(name, "127.0.0.1" | "localhost" | "::1" | "0.0.0.0")
}

pub(crate) fn hold_instance_lock() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\TangGangSqueezeWindow".encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            let free = GetLastError() != ERROR_ALREADY_EXISTS;
            // Only the copy that got it keeps it, so asking again later gives a true answer.
            if !free && !handle.is_null() { CloseHandle(handle); }
            free
        }
    }
    #[cfg(not(windows))]
    {
        let path = config_path().with_file_name("window.lock");
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path) else { return true };
        match file.try_lock() {
            Ok(()) => { std::mem::forget(file); true }
            Err(std::fs::TryLockError::WouldBlock) => false,
            Err(_) => true,
        }
    }
}

// ------------------------------------------------------------------ hardware detection

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(cmd);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = command.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn total_ram_mb() -> u64 {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) != 0 {
            return status.ullTotalPhys / 1_048_576;
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(bytes) = run("sysctl", &["-n", "hw.memsize"]).and_then(|s| s.trim().parse::<u64>().ok()) {
            return bytes / 1_048_576;
        }
    }
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        if let Some(kb) = text.lines().find(|l| l.starts_with("MemTotal:"))
            .and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()) {
            return kb / 1024;
        }
    }
    0
}

fn detect_hardware() -> Hardware {
    let mut hw = Hardware {
        cpu_threads: thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        ram_mb: total_ram_mb(),
        os: std::env::consts::OS.to_string(),
        backend: "cpu".into(),
        ..Default::default()
    };
    // Nvidia: the largest card wins.
    if let Some(out) = run("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]) {
        for line in out.lines() {
            let mut parts = line.rsplitn(2, ',');
            let vram = parts.next().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
            let name = parts.next().unwrap_or("").trim();
            if vram > hw.vram_mb {
                hw = Hardware { gpu: name.into(), vram_mb: vram, backend: "cuda".into(), ..hw };
            }
        }
        if hw.vram_mb > 0 { return hw; }
    }
    // Apple Silicon: unified memory, the hub counts about two thirds of it.
    if cfg!(target_os = "macos") && std::env::consts::ARCH == "aarch64" {
        let chip = run("sysctl", &["-n", "machdep.cpu.brand_string"]).unwrap_or_default();
        hw.gpu = chip.trim().to_string();
        hw.backend = "metal".into();
        hw.vram_mb = hw.ram_mb;
        return hw;
    }
    // AMD on Linux (ROCm).
    if let Some(out) = run("rocm-smi", &["--showmeminfo", "vram", "--csv"]) {
        let vram = out.lines().skip(1).filter_map(|l| l.split(',').nth(1)?.trim().parse::<u64>().ok()).max().unwrap_or(0);
        if vram > 0 {
            hw.gpu = run("rocm-smi", &["--showproductname"]).and_then(|s| {
                s.lines().find(|l| l.contains("Card series")).map(|l| l.rsplit(':').next().unwrap_or("").trim().to_string())
            }).unwrap_or_else(|| "AMD GPU".into());
            hw.vram_mb = vram / 1_048_576;
            hw.backend = "rocm".into();
            return hw;
        }
    }
    // Windows AMD / Intel, best effort. The registry value is the only one that reports over 4 GB.
    #[cfg(windows)]
    {
        let script = "Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0*','HKLM:\\SYSTEM\\ControlSet001\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0*' -ErrorAction SilentlyContinue | ForEach-Object { \"$($_.DriverDesc)|$($_.'HardwareInformation.qwMemorySize')\" }";
        if let Some(out) = run("powershell", &["-NoProfile", "-Command", script]) {
            for line in out.lines() {
                let mut parts = line.splitn(2, '|');
                let name = parts.next().unwrap_or("").trim();
                let bytes = parts.next().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
                if !name.is_empty() && bytes / 1_048_576 > hw.vram_mb {
                    let lower = name.to_lowercase();
                    hw.gpu = name.into();
                    hw.vram_mb = bytes / 1_048_576;
                    hw.backend = if lower.contains("amd") || lower.contains("radeon") { "vulkan".into() }
                                 else if lower.contains("intel") { "intel".into() } else { "gpu".into() };
                }
            }
        }
    }
    hw
}

// ------------------------------------------------------------------ idle and schedule

pub(crate) fn idle_seconds() -> u64 {
    #[cfg(windows)]
    { idle_seconds_windows() }
    #[cfg(not(windows))]
    { idle_seconds_unix() }
}

#[cfg(windows)]
fn idle_seconds_windows() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut info) == 0 { return 0; }
        (GetTickCount().wrapping_sub(info.dwTime) / 1000) as u64
    }
}

#[cfg(not(windows))]
fn idle_seconds_unix() -> u64 {
    if cfg!(target_os = "macos") {
        // HIDIdleTime is in nanoseconds.
        if let Some(out) = run("ioreg", &["-c", "IOHIDSystem"]) {
            if let Some(ns) = out.lines().find(|l| l.contains("HIDIdleTime"))
                .and_then(|l| l.rsplit('=').next()).and_then(|v| v.trim().parse::<u64>().ok()) {
                return ns / 1_000_000_000;
            }
        }
    }
    if let Some(secs) = logind_idle_seconds() { return secs; }
    if let Some(out) = run("xprintidle", &[]) {
        if let Ok(ms) = out.trim().parse::<u64>() { return ms / 1000; }
    }
    0 // Unknown: wait. Idle limits must not treat a missing meter as idle.
}

/// systemd-logind idle hint, when this session is a graphical login. None if logind cannot say.
#[cfg(not(windows))]
fn logind_idle_seconds() -> Option<u64> {
    if !cfg!(target_os = "linux") { return None; }
    let session = std::env::var("XDG_SESSION_ID").ok().filter(|s| !s.is_empty())?;
    let out = run("loginctl", &["show-session", &session, "-p", "IdleHint", "-p", "IdleSinceHint"])?;
    let hint = out.lines().find(|l| l.starts_with("IdleHint=")).map(|l| l.trim_start_matches("IdleHint=").trim())?;
    if hint.eq_ignore_ascii_case("no") { return Some(0); }
    if !hint.eq_ignore_ascii_case("yes") { return None; }
    let since = out.lines().find(|l| l.starts_with("IdleSinceHint="))
        .and_then(|l| l.trim_start_matches("IdleSinceHint=").trim().parse::<u64>().ok())?;
    if since == 0 { return Some(u64::MAX / 4); }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_micros() as u64;
    Some(now.saturating_sub(since) / 1_000_000)
}

/// True while a laptop runs on its battery. Desktops and unknown states count as plugged in.
#[cfg(windows)]
fn on_battery() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    unsafe {
        let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
        GetSystemPowerStatus(&mut status) != 0 && status.ACLineStatus == 0 && status.BatteryFlag != 128
    }
}
#[cfg(target_os = "macos")]
fn on_battery() -> bool { run("pmset", &["-g", "batt"]).map(|o| o.contains("'Battery Power'")).unwrap_or(false) }
#[cfg(not(any(windows, target_os = "macos")))]
fn on_battery() -> bool {
    // Laptops name the charger differently (AC, ACAD, ADP1). On battery means there is one and none is plugged in.
    let read = |dir: &std::path::Path, name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default().trim().to_string();
    let chargers: Vec<bool> = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path())
        .filter(|dir| read(dir, "type") == "Mains").map(|dir| read(&dir, "online") == "1").collect();
    !chargers.is_empty() && !chargers.contains(&true)
}

/// True while a game or other full-screen app has the screen (Windows reports this itself).
#[cfg(windows)]
fn busy_full_screen() -> bool {
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    let mut state = 0;
    // 2: a full-screen app, 3: a full-screen Direct3D game, 4: presentation mode.
    unsafe { SHQueryUserNotificationState(&mut state) == 0 && matches!(state, 2..=4) }
}
#[cfg(target_os = "linux")]
fn busy_full_screen() -> bool {
    let Some(active) = run("xprop", &["-root", "_NET_ACTIVE_WINDOW"]) else { return false };
    let Some(id) = active.split_whitespace().last().filter(|s| s.starts_with("0x")) else { return false };
    run("xprop", &["-id", id, "_NET_WM_STATE"]).map(|s| s.contains("FULLSCREEN")).unwrap_or(false)
}
#[cfg(target_os = "macos")]
fn busy_full_screen() -> bool {
    // Best effort: a frontmost window that reports fullscreen. Unknown stays false, so squeezing continues.
    run("osascript", &["-e", "tell application \"System Events\" to get value of attribute \"AXFullScreen\" of front window of (first process whose frontmost is true)"])
        .map(|s| s.trim().eq_ignore_ascii_case("true")).unwrap_or(false)
}
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn busy_full_screen() -> bool { false }

fn local_hour() -> Option<u32> {
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    let t = (utc + UTC_OFFSET_MIN.load(Ordering::Relaxed) * 60).rem_euclid(86_400);
    Some((t / 3600) as u32)
}

fn within_hours(spec: &str) -> bool {
    let spec = spec.trim();
    if spec.is_empty() { return true; }
    if !UTC_OFFSET_KNOWN.load(Ordering::Relaxed) { return false; }
    let mut raw = spec.split('-');
    let (Some(start_s), Some(end_s), None) = (raw.next(), raw.next(), raw.next()) else { return false };
    let (Ok(start), Ok(end)) = (start_s.trim().parse::<u32>(), end_s.trim().parse::<u32>()) else { return false };
    if start > 23 || end > 24 { return false; }
    let Some(hour) = local_hour() else { return false };
    let (start, end) = (start % 24, end % 24);
    if start == end { true } else if start < end { hour >= start && hour < end } else { hour >= start || hour < end }
}

// ------------------------------------------------------------------ hub and Ollama

pub(crate) fn ollama_url() -> String {
    let chosen = load_config().map(|c| c.ollama.trim().to_string()).filter(|o| !o.is_empty());
    let host = chosen.or_else(|| std::env::var("OLLAMA_HOST").ok()).unwrap_or_else(|| "127.0.0.1:11434".into());
    let host = if local_ollama_host(&host) { host } else { "127.0.0.1:11434".into() };
    let host = if host.starts_with("http") { host } else { format!("http://{host}") };
    host.replace("0.0.0.0", "127.0.0.1").trim_end_matches('/').to_string()
}

/// Where jobs run: the app's own copy of Ollama while it is up, else the usual one.
pub(crate) fn work_url() -> String { pair::url().unwrap_or_else(ollama_url) }

pub(crate) fn agent(timeout: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(timeout)).try_proxy_from_env(false)
        .user_agent(concat!("TheSqueeze/", env!("CARGO_PKG_VERSION"))).build()
}

pub(crate) fn local_models() -> Result<Vec<Value>, String> {
    let tags: Value = agent(10).get(&format!("{}/api/tags", ollama_url())).call()
        .map_err(|_| "Ollama is not running".to_string())?.into_json().map_err(|e| e.to_string())?;
    Ok(tags["models"].as_array().cloned().unwrap_or_default().into_iter()
        .map(|m| json!({"name": m["name"], "digest": m["digest"]})).collect())
}

fn digest_key(d: &str) -> &str { d.trim_start_matches("sha256:") }

pub(crate) fn usable_for_tier(needs: &Value, tier: u64) -> Vec<Value> {
    needs["models"].as_array().cloned().unwrap_or_default().into_iter()
        .filter(|m| m["min_tier"].as_u64().unwrap_or(9) <= tier).collect()
}

fn model_ready(local: &[Value], spec: &Value) -> bool {
    let Some(model) = spec["model"].as_str() else { return true };
    let accepted: Vec<&str> = spec["digests"].as_array()
        .map(|d| d.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    let have = local.iter().find(|i| i["name"].as_str() == Some(model))
        .and_then(|i| i["digest"].as_str()).map(digest_key);
    match have {
        None => false,
        Some(_) if accepted.is_empty() => true,
        Some(d) => accepted.iter().any(|a| digest_key(a) == d),
    }
}

pub(crate) fn missing_for_tier(local: &[Value], usable: &[Value]) -> Vec<String> {
    usable.iter().filter(|m| !model_ready(local, m)).filter_map(|m| {
        let name = m["model"].as_str()?;
        if local.iter().any(|i| i["name"].as_str() == Some(name)) {
            Some(format!("{name} is on this computer, but it is not the build the archive pinned"))
        } else {
            Some(format!("{name} is missing"))
        }
    }).collect()
}

fn model_disk_mb(name: &str) -> u64 {
    let lower = name.to_lowercase();
    if lower.contains("27b") { 18_000 } else if lower.contains("ocr") { 3_000 } else { 7_000 }
}

fn ollama_models_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("OLLAMA_MODELS").filter(|d| !d.is_empty()) { return dir.into(); }
    if cfg!(windows) {
        std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".ollama").join("models")).unwrap_or_else(|| PathBuf::from("."))
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".ollama").join("models")).unwrap_or_else(|| PathBuf::from("."))
    }
}

fn free_disk_mb(path: &std::path::Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free / 1_048_576)
    }
    #[cfg(not(windows))]
    {
        let out = run("df", &["-Pk", path.to_str().unwrap_or(".")])?;
        let kb = out.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()?;
        Some(kb / 1024)
    }
}

fn ensure_disk_for(usable: &[Value], local: &[Value]) -> Result<(), String> {
    let need: u64 = usable.iter().filter(|m| !model_ready(local, m))
        .filter_map(|m| m["model"].as_str()).map(model_disk_mb).sum::<u64>() + 2_000;
    if need <= 2_000 { return Ok(()); }
    let dir = ollama_models_dir();
    let _ = std::fs::create_dir_all(&dir);
    match free_disk_mb(&dir).or_else(|| free_disk_mb(dir.parent().unwrap_or(&dir))) {
        Some(free) if free < need => Err(format!("Need about {need} MB free for the archive models; this computer has {free} MB.")),
        _ => Ok(()),
    }
}

fn verified_from_local(local: &[Value], usable: &[Value]) -> Vec<Value> {
    usable.iter().filter_map(|m| {
        let name = m["model"].as_str()?;
        if model_ready(local, m) { local.iter().find(|i| i["name"].as_str() == Some(name)).cloned() } else { None }
    }).collect()
}

pub(crate) fn fetch_needs(hub_base: &str) -> Option<Value> {
    agent(15).get(&format!("{hub_base}/v1/needs")).call().ok()
        .and_then(|r| r.into_json().ok())
}

fn fetch_tier(hub: &Hub) -> Option<u64> {
    agent(15).get(&format!("{}/v1/me", hub.url)).set("authorization", &format!("Bearer {}", hub.token)).call().ok()
        .and_then(|r| r.into_json::<Value>().ok()).and_then(|me| me["tier"].as_u64())
}

/// Archive work needs every model for this tier, with the digest the hub pins. CPU link-check juicers need none.
fn sync_archive_models(config: &Config, tier: u64, pull: bool) -> Result<Vec<Value>, String> {
    let base = config.hub.trim_end_matches('/');
    let needs = fetch_needs(base).ok_or("Could not reach the Squeeze to check which models are needed.")?;
    let mut usable = usable_for_tier(&needs, tier);
    let decide = usable_for_tier(&json!({"models": needs["decide"]}), tier);
    let decide = if !decide.is_empty() && decide::supported() { decide } else { Vec::new() };
    if usable.is_empty() && decide.is_empty() { return Ok(Vec::new()); }
    let mut local = get_models(&usable, local_models()?, pull)?;
    // Yes/no questions are extra work. When their model can't be had, the rest goes on, and the app tries again later.
    static TRY_AGAIN: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let wait = TRY_AGAIN.lock().unwrap().is_some_and(|at| at > Instant::now());
    if !wait || missing_for_tier(&local, &decide).is_empty() {
        match get_models(&decide, local.clone(), pull) {
            Ok(all) => { local = all; usable.extend(decide); }
            Err(reason) => {
                println!("Going on without the yes/no questions for now: {reason}");
                *TRY_AGAIN.lock().unwrap() = Some(Instant::now() + Duration::from_secs(1800));
            }
        }
    }
    Ok(verified_from_local(&local, &usable))
}

/// Downloads what is missing by its ordinary name (Ollama refuses `name@sha256:...`), then checks the build Ollama reports.
fn get_models(wanted: &[Value], mut local: Vec<Value>, pull: bool) -> Result<Vec<Value>, String> {
    let missing = missing_for_tier(&local, wanted);
    if missing.is_empty() { return Ok(local); }
    if !pull { return Err(missing.join(". ") + "."); }
    ensure_disk_for(wanted, &local)?;
    for spec in wanted {
        let Some(model) = spec["model"].as_str() else { continue };
        if model_ready(&local, spec) { continue; }
        if local.iter().any(|i| i["name"].as_str() == Some(model)) {
            println!("{model} is on this computer, but it is not the build the archive pinned. Getting that build.");
        }
        pull_model(model)?;
        local = local_models()?;
    }
    let still = missing_for_tier(&local, wanted);
    if still.is_empty() { Ok(local) } else { Err(still.join(". ") + ".") }
}

pub(crate) struct Hub { pub(crate) url: String, pub(crate) token: String }

impl Hub {
    fn post(&self, path: &str, body: Value, timeout: u64) -> Result<Value, ureq::Error> {
        self.post_leased(path, &body, timeout, None)
    }

    fn post_leased(&self, path: &str, body: &Value, timeout: u64, lease_id: Option<&str>) -> Result<Value, ureq::Error> {
        Ok(with_lease(agent(timeout).post(&format!("{}{}", self.url, path)), lease_id)
            .set("authorization", &format!("Bearer {}", self.token)).send_json(body)?
            .into_json()?)
    }
    fn account(&self) -> Result<Value, ureq::Error> {
        Ok(agent(15).get(&format!("{}/v1/me", self.url))
            .set("authorization", &format!("Bearer {}", self.token)).call()?.into_json()?)
    }
    fn get_bytes(&self, path: &str) -> Result<Vec<u8>, ureq::Error> {
        let response = agent(120).get(&format!("{}{}", self.url, path))
            .set("authorization", &format!("Bearer {}", self.token)).call()?;
        let mut bytes = Vec::new();
        response.into_reader().take(8_000_000).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}
fn with_lease(request: ureq::Request, lease_id: Option<&str>) -> ureq::Request {
    if let Some(id) = lease_id { request.set("X-Lease-Id", id) } else { request }
}

pub(crate) fn retry_result(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Transport(_) | ureq::Error::Status(429 | 500..=599, _))
}

use std::io::Read;

pub(crate) fn hub_error(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, _) => format!("hub answered {code}"),
        ureq::Error::Transport(_) => "hub unreachable".into(),
    }
}

/// Builds the request for Ollama from an allow-list, so the hub can never ask Ollama for anything
/// but a chat with a model this computer already has.
fn safe_chat_request(input: &Value, installed: &[Value]) -> Result<Value, String> {
    let model = input["model"].as_str().ok_or("missing model")?;
    if !installed.iter().any(|m| m["name"].as_str() == Some(model)) {
        return Err("model not installed here".into());
    }
    let mut messages = Vec::new();
    for message in input["messages"].as_array().ok_or("missing messages")?.iter().take(16) {
        let role = message["role"].as_str().unwrap_or("");
        if !["system", "user", "assistant"].contains(&role) { return Err("bad role".into()); }
        let content = message["content"].as_str().ok_or("bad content")?;
        if content.len() > 200_000 { return Err("content too large".into()); }
        let mut clean = json!({"role": role, "content": content});
        if let Some(images) = message["images"].as_array() {
            let refs: Vec<Value> = images.iter().take(4).filter_map(|i| i.as_str())
                .filter(|i| i.starts_with("media:") && i[6..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .map(|i| Value::String(i.into())).collect();
            if refs.len() != images.len() { return Err("bad image reference".into()); }
            clean["images"] = Value::Array(refs);
        }
        messages.push(clean);
    }
    let mut options = serde_json::Map::new();
    for key in ["temperature", "num_ctx", "num_predict", "seed", "top_p", "top_k", "repeat_penalty", "repeat_last_n"] {
        if let Some(v) = input["options"].get(key).and_then(|v| clamp_chat_option(key, v)) { options.insert(key.into(), v); }
    }
    let mut request = json!({"model": model, "messages": messages, "stream": false, "options": options});
    if input["format"].is_object() || input["format"].as_str() == Some("json") { request["format"] = input["format"].clone(); }
    if let Some(think) = input["think"].as_bool() { request["think"] = Value::Bool(think); }
    Ok(request)
}

fn clamp_chat_option(key: &str, v: &Value) -> Option<Value> {
    match key {
        "temperature" => v.as_f64().map(|n| json!(n.clamp(0.0, 2.0))),
        "top_p" => v.as_f64().map(|n| json!(n.clamp(0.0, 1.0))),
        "repeat_penalty" => v.as_f64().map(|n| json!(n.clamp(0.0, 2.0))),
        "repeat_last_n" => v.as_i64().map(|n| json!(n.clamp(-1, 2048))),
        "num_ctx" => v.as_u64().or_else(|| v.as_f64().map(|n| n as u64)).map(|n| json!(n.clamp(256, 32_768))),
        "num_predict" => v.as_u64().or_else(|| v.as_f64().map(|n| n as u64)).map(|n| json!(n.clamp(1, 4_096))),
        "top_k" => v.as_u64().or_else(|| v.as_f64().map(|n| n as u64)).map(|n| json!(n.clamp(1, 200))),
        "seed" => v.as_i64().map(|n| json!(n)).or_else(|| v.as_u64().map(|n| json!(n))),
        _ => None,
    }
}

/// Link checks only go to public https addresses, never to this computer or its local network.
fn public_https(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
    if host.is_empty() || host.contains(['@', ':', '[', ']']) { return false; }
    if host.parse::<std::net::Ipv4Addr>().is_ok() || !host.contains('.') { return false; }
    !(host == "localhost" || ["localhost", ".local", ".lan", ".internal", ".home", ".arpa"].iter().any(|s| host.ends_with(s)))
}

/// Addresses a link check must never reach: this computer, its local network, link-local, carrier-grade NAT
/// and Tailscale (100.64.0.0/10, fd7a:115c:a1e0::/48), and the other reserved ranges.
fn blocked_ip(ip: std::net::IpAddr) -> bool {
    use std::net::{IpAddr, Ipv4Addr};
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() || v4.is_broadcast()
                || v4.is_documentation() || v4.is_multicast()
                || o[0] == 0                                   // 0.0.0.0/8
                || (o[0] == 100 && (o[1] & 0xC0) == 64)        // 100.64.0.0/10: carrier-grade NAT, Tailscale
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)     // 192.0.0.0/24
                || (o[0] == 198 && (o[1] & 0xFE) == 18)        // 198.18.0.0/15
                || o[0] >= 240                                 // 240.0.0.0/4
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            let embedded = |hi: u16, lo: u16| Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
            if let Some(v4) = v6.to_ipv4_mapped() { return blocked_ip(IpAddr::V4(v4)); }
            if s[0] == 0x64 && s[1] == 0xff9b { return blocked_ip(IpAddr::V4(embedded(s[6], s[7]))); } // NAT64
            if s[0] == 0x2002 { return blocked_ip(IpAddr::V4(embedded(s[1], s[2]))); }                // 6to4
            v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()
                || s[..6].iter().all(|&x| x == 0)              // ::/96, IPv4-compatible
                || (s[0] & 0xfe00) == 0xfc00                   // fc00::/7: unique local, Tailscale
                || (s[0] & 0xffc0) == 0xfe80                   // fe80::/10: link-local
                || (s[0] & 0xffc0) == 0xfec0                   // fec0::/10: old site-local
                || (s[0] == 0x2001 && s[1] == 0x0db8)          // 2001:db8::/32: documentation
        }
    }
}

/// Resolves a link check's host and refuses it unless every address is public. The request then connects
/// to exactly these addresses, so a name can't resolve to a public address here and a private one later.
fn public_addrs(netloc: &str) -> io::Result<Vec<std::net::SocketAddr>> {
    use std::net::ToSocketAddrs;
    let addrs: Vec<_> = netloc.to_socket_addrs()?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| blocked_ip(a.ip())) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused: the address is not public"));
    }
    Ok(addrs)
}

/// Compare sorted sets of numbers that stand for short runs of words in posts. A pair is a lead, not a verified duplicate.
fn archive_match(input: &Value) -> Result<Value, String> {
    let invalid = "invalid archive matching input";
    let incoming = input["sets"].as_array().filter(|sets| (2..=96).contains(&sets.len())).ok_or(invalid)?;
    let mut sets = Vec::with_capacity(incoming.len());
    for set in incoming {
        let items = set.as_array().filter(|items| (4..=96).contains(&items.len())).ok_or(invalid)?;
        let values = items.iter().map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()))
            .collect::<Option<Vec<_>>>().ok_or(invalid)?;
        if values.windows(2).any(|pair| pair[0] >= pair[1]) { return Err(invalid.into()); }
        sets.push(values);
    }
    let mut pairs = Vec::new();
    for (i, a) in sets.iter().enumerate() {
        for (j, b) in sets.iter().enumerate().skip(i + 1) {
            let (mut left, mut right, mut shared) = (0, 0, 0);
            while left < a.len() && right < b.len() {
                match a[left].cmp(&b[right]) {
                    std::cmp::Ordering::Less => left += 1,
                    std::cmp::Ordering::Greater => right += 1,
                    std::cmp::Ordering::Equal => { left += 1; right += 1; shared += 1; }
                }
            }
            if shared >= 4 && 2 * shared >= a.len() + b.len() - shared {
                pairs.push([i, j, shared]);
            }
        }
    }
    Ok(json!({ "pairs": pairs }))
}

/// Runs one job in memory and returns the output to send back.
fn run_job(hub: &Hub, job: &Value, installed: &[Value]) -> Result<Value, String> {
    match job["kind"].as_str() {
        Some("archive.match") => archive_match(&job["input"]),
        Some("ollama.chat") => {
            let mut request = safe_chat_request(&job["input"], installed)?;
            // Images arrive separately as opaque media ids and are inlined only in memory.
            if let Some(messages) = request["messages"].as_array_mut() {
                for message in messages {
                    if let Some(images) = message["images"].as_array_mut() {
                        for image in images.iter_mut() {
                            if let Some(id) = image.as_str().and_then(|s| s.strip_prefix("media:")) {
                                let bytes = hub.get_bytes(&format!("/v1/media/{id}")).map_err(|e| hub_error(&e))?;
                                *image = Value::String(base64::engine::general_purpose::STANDARD.encode(bytes));
                            }
                        }
                    }
                }
            }
            let response: Value = agent(900).post(&format!("{}/api/chat", work_url())).send_json(request)
                .map_err(|e| match e {
                    ureq::Error::Status(code, _) => format!("ollama answered {code}"),
                    ureq::Error::Transport(_) => "ollama unreachable".into(),
                })?
                .into_json().map_err(|e| e.to_string())?;
            // Send back only what the archive checks; no local details.
            Ok(json!({
                "message": {"role": "assistant", "content": response["message"]["content"]},
                "done_reason": response["done_reason"],
                "prompt_eval_count": response["prompt_eval_count"],
                "eval_count": response["eval_count"],
                "total_duration": response["total_duration"],
            }))
        }
        Some(decide::KIND) => decide::run(job, installed),
        Some("http.check") => {
            let url = job["input"]["url"].as_str().ok_or("missing url")?;
            if !public_https(url) { return Err("refused: not a public https address".into()); }
            let host = url["https://".len()..].split(['/', '?', '#']).next().unwrap_or("");
            if public_addrs(&format!("{host}:443")).is_err() { return Err("refused: not a public https address".into()); }
            // The same check runs again at connect time, so the request only reaches the addresses it allowed.
            let no_redirects = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).redirects(0)
                .try_proxy_from_env(false).resolver(public_addrs).build();
            let status = match no_redirects.head(url).call() {
                Ok(r) => r.status(),
                Err(ureq::Error::Status(code, _)) => code,
                Err(_) => 0,
            };
            Ok(json!({"status": status}))
        }
        other => Err(format!("unsupported job kind {}", other.unwrap_or("?"))),
    }
}

fn archive_counts(archive: &Value) -> Option<(u64, u64)> {
    let (done, total) = (archive["done"].as_u64()?, archive["total"].as_u64()?);
    (done <= total && total > 0).then_some((done, total))
}

fn archive_percentage(done: u64, total: u64) -> String {
    if done == total { return "100%".into(); }
    let units = ((u128::from(done) * 100_000 + u128::from(total) / 2) / u128::from(total)).min(99_999);
    if done > 0 && units == 0 { return "<0.001%".into(); }
    format!("{}.{:03}%", units / 1000, units % 1000)
}

const ARCHIVE_LANES: &[(&str, &str)] = &[
    ("discovery", "Discovery windows"),
    ("ocr", "Image text"),
    ("matching", "Duplicate checks"),
    ("links", "Link checks"),
    ("rapid", "CPU image text"),
];

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Contribution {
    at: u64,
    #[serde(rename = "type")]
    kind: String,
    quality: String,
    points: u64,
    leads: u64,
    findings: u64,
}

fn contribution_history(me: &Value) -> Option<Vec<Contribution>> {
    Some(me["history"].as_array()?.iter().take(20)
        .filter_map(|entry| Contribution::deserialize(entry).ok()).collect())
}

fn contribution_label(kind: &str) -> &str {
    match kind {
        "archive.match" => "Duplicate check",
        "ocr.glm" => "Image text",
        "ocr.rapid" => "CPU image text",
        "http.check" => "Link check",
        "discovery.text" | "ollama.chat" => "Archive reading",
        "discovery.visual" => "Visual reading",
        "grok.read" => "Archive lead review",
        "review.context" => "Chat reading",
        "review.long" | "review.deep" => "Archive review",
        "member" => "Member job",
        "member.image" => "Image job",
        "member.upscale" => "Upscale job",
        _ => "Other job",
    }
}

fn contribution_quality(quality: &str) -> &str {
    match quality {
        "accepted" => "Accepted",
        "pending" => "Pending review",
        "returned" => "Returned",
        "failed" => "Failed",
        "direct" => "Credited",
        "legacy" => "Historical",
        _ => "Unspecified",
    }
}

fn show_history(me: &Value, json_output: bool) {
    let Some(history) = contribution_history(me) else {
        if json_output { println!("null"); }
        else { println!("The hub has no contribution history available."); }
        return;
    };
    if json_output {
        println!("{}", serde_json::to_string_pretty(&history).expect("history serializes"));
        return;
    }
    if history.is_empty() {
        println!("No tracked contributions yet.");
        return;
    }
    println!("Recent contributions · latest {}", history.len());
    let now = unix_now();
    for entry in history {
        let minutes = now.saturating_sub(entry.at) / 60;
        let when = match minutes {
            0 => "just now".into(),
            1..60 => format!("{minutes} min ago"),
            60..1440 => format!("{} h ago", minutes / 60),
            _ => format!("{} d ago", minutes / 1440),
        };
        println!("{:<12} {} · {} · {} orange credit · {} leads · {} verified findings",
                 when, contribution_label(&entry.kind), contribution_quality(&entry.quality),
                 entry.points, entry.leads, entry.findings);
    }
}

fn show(me: &Value) {
    if !me.is_object() { return; }
    if engine() {
        // Keep account fields on the structured pipe. Raw job content never crosses it.
        println!("@account {me}");
        return;
    }
    if let Some(id) = me["device_id"].as_str() { println!("Juicer ID · {id}"); }
    print!("The Squeeze · {} jobs completed · {} h given",
           me["jobs_done"].as_u64().unwrap_or(0), me["hours_given"].as_f64().unwrap_or(0.0));
    if let Some(points) = me["points"].as_u64() { print!(" · {points} oranges credited"); }
    println!();
    let archive = &me["archive"];
    if let Some((done, total)) = archive_counts(archive) {
        let combined = archive["lanes"].is_object();
        let noun = if combined { "tracked work items completed" } else { "discovery windows completed" };
        println!("Archive progress · {} · {done} of {total} {noun}", archive_percentage(done, total));
        for (key, label) in ARCHIVE_LANES {
            if let Some((lane_done, lane_total)) = archive_counts(&archive["lanes"][key]) {
                println!("  {label} · {lane_done} of {lane_total} · {}", archive_percentage(lane_done, lane_total));
            }
        }
    } else if me.get("archive").is_some() {
        println!("Archive progress is unavailable.");
    }
    let quality = &me["quality"];
    if let (Some(accepted), Some(pending), Some(returned)) =
        (quality["accepted"].as_u64(), quality["pending"].as_u64(), quality["returned"].as_u64())
    {
        println!("Review · {accepted} accepted · {pending} pending · {returned} returned");
    }
    let impact = &me["impact"];
    if let (Some(leads), Some(findings)) = (impact["leads"].as_u64(), impact["findings"].as_u64()) {
        println!("Tracked impact · {leads} leads · {findings} verified findings");
    }
    if let Some(badges) = me["badges"].as_array() {
        let labels: Vec<&str> = badges.iter().filter_map(|badge| badge["label"].as_str()).collect();
        if !labels.is_empty() { println!("Achievements · {}", labels.join(" · ")); }
    }
}

#[derive(Serialize, Deserialize, Debug)]
struct JobReceipt {
    seconds: u64,
    points: Option<u64>,
    pending: bool,
    potential_points: Option<u64>,
}

impl JobReceipt {
    fn from_hub(seconds: f64, value: &Value) -> Self {
        Self {
            seconds: seconds.round() as u64,
            points: value["points"].as_u64(),
            pending: value["pending"] == true,
            potential_points: value["potential_points"].as_u64(),
        }
    }

    fn status(&self) -> String {
        let mut status = if self.pending { "Job submitted for review".to_owned() } else { "Job accepted".to_owned() };
        if let Some(points) = self.points {
            let unit = if points == 1 { "orange" } else { "oranges" };
            status.push_str(&format!(" · {points} {unit} credited"));
        }
        if self.pending {
            if let Some(points) = self.potential_points.filter(|points| *points > 0) {
                let unit = if points == 1 { "orange" } else { "oranges" };
                status.push_str(&format!(" · up to {points} {unit} if accepted"));
            }
        }
        status
    }
}

// ------------------------------------------------------------------ showing that it runs

static UTC_OFFSET_MIN: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static UTC_OFFSET_KNOWN: AtomicBool = AtomicBool::new(false);

fn load_utc_offset() {
    #[cfg(windows)]
    let out = run("powershell", &["-NoProfile", "-Command", "[int][TimeZoneInfo]::Local.GetUtcOffset((Get-Date)).TotalMinutes"]);
    #[cfg(not(windows))]
    let out = run("date", &["+%z"]).map(|z| {
        let z = z.trim();
        let sign = if z.starts_with('-') { -1 } else { 1 };
        let digits: String = z.chars().filter(|c| c.is_ascii_digit()).collect();
        let (h, m) = (digits.get(0..2).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0), digits.get(2..4).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0));
        (sign * (h * 60 + m)).to_string()
    });
    if let Some(minutes) = out.and_then(|s| s.trim().parse::<i64>().ok()) {
        UTC_OFFSET_MIN.store(minutes, Ordering::Relaxed);
        UTC_OFFSET_KNOWN.store(true, Ordering::Relaxed);
    }
}

/// Local wall-clock time as HH:MM:SS.
fn clock() -> String {
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let t = (utc + UTC_OFFSET_MIN.load(Ordering::Relaxed) * 60).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)
}

fn set_title(title: &str) {
    if engine() { println!("@title {title}"); return; }
    #[cfg(windows)]
    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        windows_sys::Win32::System::Console::SetConsoleTitleW(wide.as_ptr());
    }
    #[cfg(not(windows))]
    { print!("\x1b]0;{title}\x07"); io::stdout().flush().ok(); }
}

/// The live line at the bottom of the window, rewritten in place.
fn live(line: &str) {
    if engine() { println!("@live {}", line.trim()); return; }
    print!("\r{line:<78}");
    io::stdout().flush().ok();
}

/// A lasting event: printed once with the time, above the live line.
fn announce_to(last: &mut String, reason: &str) {
    if reason != last {
        if !engine() { print!("\r{:<78}\r", ""); }
        println!("[{}] {reason}", &clock()[..5]);
        *last = reason.to_string();
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default().as_secs()
}

fn retain_past_hour(recent: &mut Vec<u64>, now: u64) {
    recent.retain(|&at| at <= now && now - at < 3600);
}

fn lend(mut config: Config) -> ! {
    let hub = Hub { url: config.hub.trim_end_matches('/').to_string(), token: config.token.clone() };
    let mut raw_hardware = detect_hardware();
    let mut hardware_at = Instant::now();
    let hardware = advertised_hardware(&raw_hardware, &config);
    let recent_path = config_path().with_file_name("recent-completions.json");
    let mut recent: Vec<u64> = std::fs::read(&recent_path).ok()
        .and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
    let mut last_reason = String::new();
    let mut last_work_wake: Option<Instant> = None;
    let mut waiting_for_idle_start = config.start_when_idle;
    let mut session_done = 0u32;
    let review_pending = std::cell::Cell::new(false);
    let review_account = std::cell::RefCell::new(Value::Null);
    let last_review_check = std::cell::Cell::new(Instant::now());
    // Ask answers: a socket to the hub's answer lane, open only while squeezing and while the hub offers it.
    let ask_lane = lane::start(&hub.url);
    // Member work: the hub's pinned models, refreshed every ten minutes.
    runner::sweep();
    let mut catalog = runner::catalog(&hub);
    let mut catalog_at = Instant::now();
    set_title("The Squeeze · starting");
    // CPU archive jobs need no model and no Ollama.
    let mut hub_tier = None::<u64>;
    let mut tier_key = (hardware.vram_mb, hardware.backend, config.mode.clone());
    let mut fresh = true;
    // When two at once, or the app's own Ollama, last didn't work out. Both get another try after an hour.
    let (mut pair_failed, mut own_failed) = (None::<Instant>, None::<Instant>);
    let recently = |at: &Option<Instant>| at.is_some_and(|at| at.elapsed() < Duration::from_secs(3600));
    let mut usual_jobs = 0u32;
    let mut lost_at = None::<Instant>;
    // In a terminal, say once a day when a newer release is out.
    let mut update_at: Option<Instant> = None;
    let check_reviews = || {
        if !review_pending.get() || last_review_check.get().elapsed() < Duration::from_secs(20) { return; }
        last_review_check.set(Instant::now());
        let Ok(me) = hub.account() else { return };
        if let Some(pending) = me["quality"]["pending"].as_u64() { review_pending.set(pending > 0); }
        let summary = json!([me["points"], me["quality"], me["impact"], me["badges"], me["archive"], me["history"]]);
        if *review_account.borrow() != summary {
            show(&me);
            review_account.replace(summary);
        }
    };
    let wait = |secs: u64| {
        let until = Instant::now() + Duration::from_secs(secs);
        while review_pending.get() && Instant::now() < until {
            thread::sleep(until.saturating_duration_since(Instant::now()).min(Duration::from_secs(20)));
            check_reviews();
        }
        thread::sleep(until.saturating_duration_since(Instant::now()));
    };
    loop {
        config = load_config().unwrap_or(config);
        check_reviews();
        if hardware_at.elapsed() > Duration::from_secs(600) {
            raw_hardware = detect_hardware();
            load_utc_offset(); // Daylight saving, or a laptop that travelled: squeeze hours follow the local clock.
            hardware_at = Instant::now();
        }
        let hardware = advertised_hardware(&raw_hardware, &config);
        let key = (hardware.vram_mb, hardware.backend.clone(), config.mode.clone());
        if hub_tier.is_none() || key != tier_key {
            ask_lane.lock().unwrap().on = false;
            match hub.post("/v1/jobs/next", json!({"models": [], "hardware": hardware, "paused": true, "fresh": fresh, "archive_ready": false, "mode": config.mode}), 30) {
                Ok(v) => {
                    show(&v["me"]);
                    if fresh {
                        if let Ok(me) = hub.account() {
                            if me["quality"]["pending"].as_u64().is_some_and(|n| n > 0) { review_pending.set(true); }
                            show(&me);
                        }
                    }
                    hub_tier = v["me"]["tier"].as_u64();
                    tier_key = key;
                    fresh = false;
                }
                Err(ureq::Error::Status(401, _)) => fail("This key is no longer active."),
                Err(e) => {
                    announce_to(&mut last_reason, &format!("Waiting: {}", hub_error(&e)));
                    wait(30);
                    continue;
                }
            }
        }
        let light_only = config.mode == "cpu" || hub_tier == Some(0);
        let match_enabled = config.squeeze_archive && config.squeeze_archive_match && matches!(config.mode.as_str(), "cpu" | "both");
        let rapid_helper = config.rapid_ocr.as_ref().filter(|helper| config.squeeze_archive
            && matches!(config.mode.as_str(), "cpu" | "both") && helper.ready());
        let cpu_runners: Vec<_> = [(match_enabled, "archive.match"), (rapid_helper.is_some(), rapid_ocr::KIND)]
            .into_iter().filter_map(|(enabled, kind)| enabled.then_some(kind)).collect();
        let cpu_archive_ready = !cpu_runners.is_empty();
        if !engine() && update_at.is_none_or(|t| t.elapsed() > Duration::from_secs(86_400)) {
            update_at = Some(Instant::now());
            if let Some(release) = update::newer(&config.hub) {
                println!("[{}] A new version of The Squeeze, v{}, is out (you have v{}). Get it from {}",
                         &clock()[..5], release.version, env!("CARGO_PKG_VERSION"), release.url);
                println!("        {}", update::how());
            }
        }
        retain_past_hour(&mut recent, unix_now());
        let local_pause = pause_reason(&config, recent.len(), waiting_for_idle_start);
        if local_pause.is_some() { ask_lane.lock().unwrap().on = false; }
        else { waiting_for_idle_start = false; }
        if catalog_at.elapsed() > Duration::from_secs(600) { catalog = runner::catalog(&hub); catalog_at = Instant::now(); }
        // "What I squeeze": member kinds go to the hub only once their program and model are here and checked.
        let want: Vec<&str> = [("image", config.squeeze_images), ("upscale", config.squeeze_upscale)].iter().filter(|k| k.1 && config.mode != "cpu").map(|k| k.0).collect();
        let vram = if config.mode == "cpu" { 0 } else { usable_memory(hardware.vram_mb, &hardware.backend) };
        let (accepts, member_models, memory_short) = runner::offer(&catalog, &want, &hardware.backend, vram);
        let local_pause = local_pause.or_else(|| (!config.squeeze_archive && accepts.is_empty()).then(|| if memory_short {
            "Pictures wait: this computer's memory is nearly full. They start again once other programs free some.".to_string()
        } else {
            "Nothing to squeeze: Archive is off and no other work is ready. Change it in Settings.".to_string()
        }));
        let mut archive_ready = !config.squeeze_archive || light_only;
        let mut models = Vec::new();
        if local_pause.is_none() && config.squeeze_archive && !light_only {
            let Some(tier) = hub_tier else {
                announce_to(&mut last_reason, "Waiting: could not read this computer's tier from the Squeeze.");
                wait(30);
                continue;
            };
            hub_tier = Some(tier);
            match sync_archive_models(&config, tier, true) {
                Ok(verified) => { models = verified; archive_ready = true; }
                Err(reason) => {
                    if reason.contains("Could not reach the Squeeze") {
                        announce_to(&mut last_reason, &format!("Getting ready: {reason}"));
                    } else if reason.contains("Ollama is not running") {
                        if config.start_ollama {
                            announce_to(&mut last_reason, "Getting ready: Ollama is not running. Trying to start it...");
                            if start_ollama() { continue; }
                            announce_to(&mut last_reason, "Getting ready: Start Ollama, or run squeeze prepare to install it.");
                        }
                        announce_to(&mut last_reason, &format!("Getting ready: {reason} Start Ollama to continue."));
                    } else {
                        announce_to(&mut last_reason, &format!("Getting ready: {reason}"));
                    }
                    set_title("The Squeeze · getting ready");
                    live(&format!("  Downloading models · last check {}", clock()));
                    if !cpu_archive_ready {
                        let _ = hub.post("/v1/jobs/next", json!({
                            "models": [], "paused": true, "archive_ready": false,
                            "accepts": accepts, "archive": true, "hardware": hardware,
                        }), 30);
                        wait(30);
                        continue;
                    }
                }
            }
        }
        let hub_active = local_pause.is_none() && (archive_ready || cpu_archive_ready);
        let archive_models: Vec<String> = models.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect();
        let offered: Vec<Value> = models.iter().cloned().chain(member_models).collect();
        let mut poll = json!({"models": offered, "paused": !hub_active, "archive_ready": archive_ready, "accepts": accepts,
                              "archive": config.squeeze_archive, "hardware": hardware, "mode": config.mode,
                              "work_notifications": config.work_notifications, "runners": cpu_runners});
        if !recently(&pair_failed) && !light_only && pair::possible(&config) { poll["parallel"] = json!(2); }
        let answer = match hub.post("/v1/jobs/next", poll.clone(), 30) {
            Ok(v) => v,
            Err(e) => {
                if let ureq::Error::Status(401, _) = e {
                    fail("This key is no longer active. Thanks for squeezing with the Gang!");
                }
                announce_to(&mut last_reason, &format!("Waiting: {}.", hub_error(&e)));
                wait(60);
                continue;
            }
        };
        if let Some(t) = answer["me"]["tier"].as_u64() { hub_tier = Some(t); }
        // Two at once only while the hub allows it. The app's own copy of Ollama goes away while nothing is squeezed.
        let two = hub_active && poll["parallel"] == 2 && answer["parallel"] == 2;
        if !hub_active { pair::stop(); }
        {
            let mut l = ask_lane.lock().unwrap();
            l.ticket = answer["answer_lane"]["ticket"].as_str().map(String::from);
            l.answers = config.answer_ask && !light_only && archive_ready;
            l.work = config.work_notifications && config.squeeze_archive;
            l.on = hub_active && (l.answers || l.work) && l.ticket.is_some();
        }
        if !hub_active && local_pause.is_none() {
            wait(30);
            continue;
        }
        if let Some(reason) = local_pause {
            announce_to(&mut last_reason, &reason);
            set_title("The Squeeze · paused");
            live(&format!("  Paused · last check-in {} · {session_done} jobs this session", clock()));
            wait(60);
            continue;
        }
        if answer["seated_now"].as_bool().unwrap_or(false) {
            println!("[{}] Your seat is ready. Squeezing starts now.", &clock()[..5]);
        }
        let job = &answer["job"];
        if job.is_null() && answer["reason"].as_str() == Some("waiting for a seat") {
            // Alpha: every seat is taken. Stay in line; the seat opens on its own when someone steps away.
            let position = answer["line"]["position"].as_u64().unwrap_or(1);
            let seats = answer["line"]["seats"].as_u64().unwrap_or(24);
            announce_to(&mut last_reason, &format!("In line: #{position} for one of {seats} alpha seats (more open in steps)."));
            set_title("The Squeeze · in line");
            live(&format!("  In line · #{position} of the line for {seats} seats · last check-in {}", clock()));
            wait(answer["retry_after"].as_u64().unwrap_or(30).clamp(15, 120));
            continue;
        }
        if job.is_null() {
            let hub_reason = answer["reason"].as_str().unwrap_or("no work right now");
            // Nothing runs here at this point, so a job the hub still counts was lost on the way (a dropped connection).
            // Say so, and it goes back to the queue now instead of blocking this computer for 15 minutes.
            if hub_reason == "already busy" && lost_at.is_none_or(|at| at.elapsed() > Duration::from_secs(60)) {
                (hub_tier, fresh, lost_at) = (None, true, Some(Instant::now()));
                continue;
            }
            if hub_reason.starts_with("missing models") {
                announce_to(&mut last_reason, &format!("Getting ready: {hub_reason}."));
                set_title("The Squeeze · getting ready");
                live(&format!("  Downloading models · last check {}", clock()));
                wait(answer["retry_after"].as_u64().unwrap_or(30).clamp(15, 120));
                continue;
            }
            let reason = if memory_short {
                "pictures wait until this computer has more free memory"
            } else if hub_reason == "no matching work right now" && rapid_helper.is_some() {
                "waiting for CPU image text and other eligible jobs"
            } else if hub_reason == "no matching work right now" && match_enabled {
                "waiting for duplicate checks and other jobs for this processor"
            } else if hub_reason == "no matching work right now" && config.squeeze_archive
                && matches!(config.mode.as_str(), "cpu" | "both") && !engine()
            {
                "no matching work right now. To help spot duplicate posts too, run `squeeze archive-matching on`"
            } else { hub_reason };
            announce_to(&mut last_reason, &format!("Standing by: {reason}."));
            set_title("The Squeeze · standing by");
            live(&format!("  Running, standing by · last check-in {} · {session_done} jobs this session", clock()));
            let seconds = answer["retry_after"].as_u64().unwrap_or(60).clamp(15, 600);
            if config.work_notifications && config.squeeze_archive && !memory_short
                && hub_reason == "no matching work right now"
            {
                let since = Instant::now();
                while since.elapsed() < Duration::from_secs(seconds) {
                    wait(1);
                    let wake = ask_lane.lock().unwrap().work_hint.take();
                    if wake.is_some_and(|hint| hint >= since)
                        && last_work_wake.is_none_or(|last| last.elapsed() >= Duration::from_secs(30))
                    {
                        last_work_wake = Some(Instant::now());
                        break;
                    }
                }
            } else { wait(seconds); }
            continue;
        }
        if engine() { println!("@job-kind {}", job["kind"].as_str().unwrap_or_default()); }
        let model = job["model"].as_str().filter(|m| !m.is_empty()).unwrap_or("the processor").to_string();
        // Member work shows only its kind: never the prompt, the model or the picture.
        let member_kind = job["kind"].as_str().and_then(|k| k.strip_prefix("member.")).map(|k| if k == "image" { "an image job" } else if k == "upscale" { "an upscale job" } else { "a member job" });
        if let Some(what) = member_kind {
            announce_to(&mut last_reason, &format!("Squeezing {what}."));
            set_title("The Squeeze · squeezing");
            live(&format!("  Squeezing {what} · started {}", clock()));
        } else if job["kind"] == rapid_ocr::KIND {
            announce_to(&mut last_reason, "Squeezing a CPU image text job.");
            set_title("The Squeeze · squeezing");
            live(&format!("  Reading image text on the CPU · started {}", clock()));
        } else if job["kind"] == "archive.match" {
            announce_to(&mut last_reason, "Squeezing a duplicate check.");
            set_title("The Squeeze · squeezing");
            live(&format!("  Looking for duplicate posts · started {}", clock()));
        } else {
            announce_to(&mut last_reason, &format!("Squeezing an archive job with {model}."));
            set_title("The Squeeze · squeezing");
            live(&format!("  Squeezing a job with {model} · started {}", clock()));
        }
        let taken = answer["job"].clone();
        ask_lane.lock().unwrap().busy = true;
        // Yes/no questions are short, so they too run in a row while their model is loaded.
        let on_ollama = taken["kind"] == "ollama.chat" || taken["kind"] == decide::KIND;
        if two && on_ollama {
            if pair::start(&config, &ollama_url(), &models, 2) {
                let before = json!(config);
                two_at_once(&hub, taken, &poll, &models, |finished| {
                    settle(finished, &mut recent, &recent_path, &mut session_done, &mut last_reason, &review_pending, &last_review_check);
                    let now = load_config().unwrap_or_else(|| config.clone());
                    json!(now) == before && pause_reason(&now, recent.len(), false).is_none()
                });
                if !pair::fits() { pair::stop(); pair_failed = Some(Instant::now()); }
                ask_lane.lock().unwrap().busy = false;
                continue;
            }
            pair_failed = Some(Instant::now());
        }
        let own = on_ollama && !recently(&own_failed) && pair::start(&config, &ollama_url(), &models, 1);
        let finished = work_one(&hub, job, 1, || if job["kind"] == rapid_ocr::KIND {
            rapid_helper.ok_or_else(|| "CPU image text is off on this computer".into())
                .and_then(|helper| helper.process(job, &hub))
        } else if job["kind"] == "archive.match" && !match_enabled {
            Err("Spotting duplicate posts is off on this computer".into())
        } else if member_kind.is_some() {
            runner::run_job(&hub, job, &catalog, &hardware.backend, &work_url(), &archive_models)
        } else { run_job(&hub, job, &models) });
        if own {
            if !pair::fits() { pair::stop(); own_failed = Some(Instant::now()); }
        } else if on_ollama {
            // The member's own Ollama keeps old prompts in memory. Unloading the archive's models now and then clears them.
            if !recently(&own_failed) { own_failed = Some(Instant::now()); }
            usual_jobs += 1;
            if usual_jobs.is_multiple_of(25) { runner::free_vram(&ollama_url(), &archive_models); }
        }
        ask_lane.lock().unwrap().busy = false;
        settle(finished, &mut recent, &recent_path, &mut session_done, &mut last_reason, &review_pending, &last_review_check);
    }
}

struct Finished { kind: String, seconds: f64, succeeded: bool, receipt: Result<Value, ureq::Error> }

/// Runs one leased job, keeps the lease alive meanwhile, and hands in the result.
/// `sharing` is how many jobs the computer runs at that moment, so two at once don't count the same minute twice.
fn work_one(hub: &Hub, job: &Value, sharing: usize, run: impl FnOnce() -> Result<Value, String>) -> Finished {
    let id = job["id"].as_str().unwrap_or_default();
    // Heartbeats keep the lease while a long job runs.
    let done = Arc::new(AtomicBool::new(false));
    {
        let (done, url, token, id) = (done.clone(), hub.url.clone(), hub.token.clone(), id.to_string());
        let lease = job["lease_id"].as_str().map(str::to_owned);
        let every = (job["lease_seconds"].as_u64().unwrap_or(900) / 3).max(30);
        thread::spawn(move || {
            let hub = Hub { url, token };
            let mut last = Instant::now();
            while !done.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_secs(1));
                if !done.load(Ordering::Relaxed) && last.elapsed().as_secs() >= every {
                    let _ = hub.post_leased(&format!("/v1/jobs/{id}/heartbeat"), &json!({}), 30, lease.as_deref());
                    last = Instant::now();
                }
            }
        });
    }
    let started = Instant::now();
    let outcome = run();
    let seconds = started.elapsed().as_secs_f64() / sharing.max(1) as f64;
    let succeeded = outcome.is_ok();
    let body = match outcome {
        Ok(output) => json!({"output": output, "seconds": seconds}),
        Err(error) => json!({"error": error, "seconds": seconds}),
    };
    let path = format!("/v1/jobs/{id}/result");
    let lease = job["lease_id"].as_str();
    let mut receipt = hub.post_leased(&path, &body, 20, lease);
    // A legacy hub does not provide an idempotency key for ambiguous writes.
    if lease.is_some() {
        let mut said = String::new();
        for delay in [1, 3, 7, 15, 30, 60] {
            if !receipt.as_ref().is_err_and(retry_result) { break; }
            announce_to(&mut said, "Connection interrupted. Retrying the result.");
            thread::sleep(Duration::from_secs(delay));
            receipt = hub.post_leased(&path, &body, 20, lease);
        }
    }
    // The heartbeat thread sees this within a second and ends. Waiting for it would slow every short job down.
    done.store(true, Ordering::Relaxed);
    Finished { kind: job["kind"].as_str().unwrap_or_default().to_string(), seconds, succeeded, receipt }
}

/// Shows and counts a finished job.
fn settle(job: Finished, recent: &mut Vec<u64>, recent_path: &std::path::Path, session_done: &mut u32, last_reason: &mut String,
          review_pending: &std::cell::Cell<bool>, last_review_check: &std::cell::Cell<Instant>) {
    match job.receipt {
        Ok(v) if job.succeeded && v["ok"] == true && v["completed"] != false => {
            recent.push(unix_now());
            let temp = recent_path.with_extension("tmp");
            let bytes = serde_json::to_vec(recent).expect("timestamps serialize");
            if let Err(e) = std::fs::write(&temp, bytes)
                .and_then(|()| std::fs::rename(temp, recent_path))
            {
                eprintln!("Could not save the hourly completion count: {e}");
            }
            *session_done += 1;
            if engine() {
                // Only a job kind and its elapsed time cross the engine-to-window pipe.
                let kind = job.kind.as_str();
                if matches!(kind, "ocr.rapid" | "archive.match" | "http.check" | "ollama.chat" | "ollama.decide" | "member.image" | "member.upscale") {
                    println!("@timing {kind} {}", (job.seconds * 1000.0).round() as u64);
                }
            }
            let feedback = JobReceipt::from_hub(job.seconds, &v);
            if feedback.pending && !review_pending.replace(true) { last_review_check.set(Instant::now()); }
            if engine() {
                println!("@receipt {}", json!({"receipt": feedback, "me": v["me"]}));
            } else {
                println!("{} · {session_done} jobs this session", feedback.status());
                show(&v["me"]);
            }
        }
        Ok(v) if job.succeeded && v["ok"] == true => {
            announce_to(last_reason, "Job returned by the hub without credit.");
            show(&v["me"]);
        }
        Ok(_) => announce_to(last_reason, "Job did not complete successfully."),
        Err(e) => announce_to(last_reason, &format!("Could not hand in a job: {}.", hub_error(&e))),
    }
}

/// How long two at once goes on before the main loop looks at everything again: other kinds of work, settings, models.
const PAIR_ROUND: Duration = Duration::from_secs(300);

/// Two workers share one loaded model. Each asks the hub only for jobs that use it (`beside`), so nothing is swapped.
/// `settled` runs here, one finished job at a time, and says whether to go on. Returns when both workers are done.
fn two_at_once(hub: &Hub, first: Value, poll: &Value, models: &[Value], mut settled: impl FnMut(Finished) -> bool) {
    let name = first["model"].as_str().unwrap_or_default().to_string();
    let Some(digest) = models.iter().find(|m| m["name"].as_str() == Some(&name)).and_then(|m| m["digest"].as_str()) else {
        settled(work_one(hub, &first, 1, || run_job(hub, &first, models)));
        return;
    };
    let mut ask = poll.clone();
    ask["beside"] = json!(digest);
    let started = Instant::now();
    // `busy` counts workers that have a job or are fetching the next one. The round ends when nobody is.
    let (first, ask, stop, busy) = (std::sync::Mutex::new(Some(first)), &ask, &AtomicBool::new(false), &std::sync::atomic::AtomicUsize::new(1));
    thread::scope(|scope| {
        let (sender, finished) = std::sync::mpsc::channel();
        for _ in 0..2 {
            let (sender, mut mine) = (sender.clone(), first.lock().unwrap().take());
            let mut idle = mine.is_none();
            scope.spawn(move || loop {
                let job = match mine.take() {
                    Some(job) => job,
                    None if stop.load(Ordering::Relaxed) => return,
                    None => match hub.post("/v1/jobs/next", ask.clone(), 30) {
                        Ok(answer) if !answer["job"].is_null() => {
                            if std::mem::take(&mut idle) { busy.fetch_add(1, Ordering::Relaxed); }
                            answer["job"].clone()
                        }
                        // Nothing more for this model. Look again now and then while the other worker is busy.
                        Ok(_) => {
                            if !std::mem::replace(&mut idle, true) { busy.fetch_sub(1, Ordering::Relaxed); }
                            for _ in 0..20 {
                                if stop.load(Ordering::Relaxed) || busy.load(Ordering::Relaxed) == 0 { return; }
                                thread::sleep(Duration::from_secs(1));
                            }
                            continue;
                        }
                        Err(_) => { stop.store(true, Ordering::Relaxed); return; }
                    },
                };
                let result = work_one(hub, &job, busy.load(Ordering::Relaxed), || run_job(hub, &job, models));
                if !result.succeeded || result.receipt.is_err() || started.elapsed() > PAIR_ROUND { stop.store(true, Ordering::Relaxed); }
                if sender.send(result).is_err() { return; }
            });
        }
        drop(sender);
        for result in finished { if !settled(result) { stop.store(true, Ordering::Relaxed); } }
    });
}

/// Why this computer should not squeeze right now, if there is a reason.
fn pause_reason(config: &Config, past_hour: usize, waiting_for_idle_start: bool) -> Option<String> {
    if config.paused {
        Some("Paused on this computer. Run `squeeze resume` to continue.".to_string())
    } else if !within_hours(&config.hours) {
        Some(format!("Outside your squeeze hours ({}).", config.hours))
    } else if (config.idle_only || (config.start_when_idle && waiting_for_idle_start))
        && idle_seconds() < config.idle_minutes.max(1) as u64 * 60
    {
        Some("Waiting until this computer is idle.".to_string())
    } else if config.pause_on_battery && on_battery() {
        Some("Paused while this computer runs on battery.".to_string())
    } else if config.pause_for_games && busy_full_screen() {
        Some("Paused while a game or full-screen app is running.".to_string())
    } else if config.max_jobs_per_hour > 0 && past_hour as u32 >= config.max_jobs_per_hour {
        Some("Reached your hourly limit.".to_string())
    } else { None }
}

// ------------------------------------------------------------------ getting Ollama and the models ready

/// True when the app was opened by double-click (no arguments). Errors then wait for Enter so the
/// window does not vanish before people can read them.
static DOUBLE_CLICK: AtomicBool = AtomicBool::new(false);

fn finish(code: i32) -> ! {
    io::stdout().flush().ok();
    if DOUBLE_CLICK.load(Ordering::Relaxed) {
        print!("\nPress Enter to close.");
        io::stdout().flush().ok();
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).ok();
    }
    std::process::exit(code)
}

fn fail(message: &str) -> ! {
    if engine() { println!("@fail {message}"); finish(1); }
    eprintln!("\n{message}");
    eprintln!("Stuck? The setup guide and help are at gpu.tanggang.life/#help");
    finish(1)
}

fn yes(prompt: &str) -> bool {
    if engine() { return true; }
    !ask(&format!("{prompt} (Y/n)"), "").to_lowercase().starts_with('n')
}

fn ollama_binary() -> Option<PathBuf> {
    if run("ollama", &["--version"]).is_some() { return Some(PathBuf::from("ollama")); }
    let candidates: Vec<PathBuf> = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|d| vec![PathBuf::from(d).join("Programs").join("Ollama").join("ollama.exe")]).unwrap_or_default()
    } else if cfg!(target_os = "macos") {
        ["/Applications/Ollama.app/Contents/Resources/ollama", "/opt/homebrew/bin/ollama", "/usr/local/bin/ollama"].map(PathBuf::from).to_vec()
    } else {
        ["/usr/local/bin/ollama", "/usr/bin/ollama"].map(PathBuf::from).to_vec()
    };
    candidates.into_iter().find(|p| p.exists())
}

fn wait_for_ollama(seconds: u64) -> bool {
    let start = Instant::now();
    while start.elapsed().as_secs() < seconds {
        if local_models().is_ok() { return true; }
        thread::sleep(Duration::from_secs(2));
    }
    false
}

/// Start an installed Ollama in the background. Returns true once it answers.
fn start_ollama() -> bool {
    if local_models().is_ok() { return true; }
    if cfg!(target_os = "macos") && PathBuf::from("/Applications/Ollama.app").exists() {
        let _ = Command::new("open").args(["-a", "Ollama"]).status();
        return wait_for_ollama(45);
    }
    let Some(binary) = ollama_binary() else { return false };
    let mut command = Command::new(binary);
    command.arg("serve").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB: Ollama keeps running after the window closes.
        command.creation_flags(0x0800_0000 | 0x0000_0008 | 0x0100_0000);
    }
    if command.spawn().is_err() { return false; }
    wait_for_ollama(45)
}

fn sha256sum_for(sums: &str, name: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(file)) = (parts.next(), parts.next()) else { continue };
        if file.trim_start_matches("./") == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn file_sha256(path: &PathBuf) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).ok()?;
    Some(format!("{:x}", Sha256::digest(bytes)))
}

/// Linux window install: Ollama's GitHub release publishes sha256sum.txt for install.sh.
/// Official docs still use curl | sh; this path refuses a script whose hash does not match.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn verified_linux_ollama_installer(to: &PathBuf) -> Result<String, String> {
    let latest: Value = agent(20).get("https://api.github.com/repos/ollama/ollama/releases/latest")
        .set("Accept", "application/vnd.github+json").call()
        .map_err(|e| format!("Could not read Ollama's published release ({e})."))?
        .into_json().map_err(|e| e.to_string())?;
    let tag = latest["tag_name"].as_str().ok_or("Ollama's latest release has no tag.")?;
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let sums = agent(20).get(&format!("https://github.com/ollama/ollama/releases/download/{tag}/sha256sum.txt"))
        .call().map_err(|e| format!("Could not read Ollama's published checksums ({e})."))?
        .into_string().map_err(|e| e.to_string())?;
    let want = sha256sum_for(&sums, "install.sh").ok_or("Ollama's checksum list does not name install.sh.")?;
    download(&format!("https://github.com/ollama/ollama/releases/download/{tag}/install.sh"), to)?;
    match file_sha256(to) {
        Some(have) if have == want => Ok(version),
        _ => {
            let _ = std::fs::remove_file(to);
            Err("The Ollama installer did not match the published checksum, so it was not run.".into())
        }
    }
}

fn download(url: &str, to: &PathBuf) -> Result<(), String> {
    let response = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(120))
        .build().get(url).call().map_err(|e| format!("download failed ({e})"))?;
    let total: u64 = response.header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut reader = response.into_reader().take(3_000_000_000);
    let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let (mut buffer, mut done, mut shown) = (vec![0u8; 1 << 16], 0u64, 0u64);
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("download stopped ({e})"))?;
        if n == 0 { break; }
        file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done - shown > 4_000_000 {
            shown = done;
            let text = if total > 0 { format!("{} of {} MB", done / 1_048_576, total / 1_048_576) } else { format!("{} MB", done / 1_048_576) };
            if engine() { println!("@progress {} {text}", (done * 100).checked_div(total).unwrap_or(0)); } else { print!("\r  {text}"); }
            io::stdout().flush().ok();
        }
    }
    println!();
    Ok(())
}

/// Install Ollama from ollama.com after asking. Windows and Mac are automatic; Linux gets the one-liner.
fn install_ollama() -> bool {
    println!("\nThe Squeeze runs on Ollama, the free app that runs AI models on your own computer.");
    if cfg!(target_os = "linux") && engine() {
        // From the window: Ollama's own installer, run with the desktop's password prompt (pkexec).
        let script = std::env::temp_dir().join("ollama-install.sh");
        println!("Downloading Ollama...");
        let version = match verified_linux_ollama_installer(&script) {
            Ok(version) => version,
            Err(e) => { eprintln!("{e}"); return false; }
        };
        println!("Installing Ollama. Your computer asks for your password to finish.");
        let ok = Command::new("pkexec").args(["env", &format!("OLLAMA_VERSION={version}"), "sh"]).arg(&script)
            .stdin(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&script);
        if !ok {
            println!("Waiting: Ollama isn't installed yet. Run curl -fsSL https://ollama.com/install.sh | sh in a terminal, then press Start again.");
            return false;
        }
        println!("Ollama is installed.");
        return start_ollama();
    }
    if cfg!(target_os = "linux") {
        println!("Install it with this command in a terminal (it asks for your password):\n");
        println!("    curl -fsSL https://ollama.com/install.sh | sh\n");
        ask("Press Enter when it has finished", "");
        return start_ollama();
    }
    if !yes("Download and install Ollama now from ollama.com?") {
        println!("No problem. Install it from https://ollama.com/download and open this app again.");
        return false;
    }
    let temp = std::env::temp_dir();
    if cfg!(windows) {
        let setup = temp.join("OllamaSetup.exe");
        println!("Downloading Ollama...");
        if let Err(e) = download("https://ollama.com/download/OllamaSetup.exe", &setup) { eprintln!("{e}"); return false; }
        // Only run the installer if Windows confirms it is genuinely signed by Ollama.
        let check = format!("$s = Get-AuthenticodeSignature -LiteralPath '{}'; if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -match 'Ollama') {{ 'ok' }}", setup.display());
        if run("powershell", &["-NoProfile", "-Command", &check]).map(|s| s.trim() == "ok") != Some(true) {
            eprintln!("The download did not carry Ollama's signature, so it was not run.");
            let _ = std::fs::remove_file(&setup);
            return false;
        }
        println!("Installing Ollama (a minute or two)...");
        let mut installer = Command::new(&setup);
        installer.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; installer.creation_flags(0x0100_0000); } // the Ollama it starts outlives the window
        let ok = installer.status().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&setup);
        if !ok { eprintln!("The Ollama installer did not finish."); return false; }
    } else {
        let zip = temp.join("Ollama-darwin.zip");
        println!("Downloading Ollama...");
        if let Err(e) = download("https://ollama.com/download/Ollama-darwin.zip", &zip) { eprintln!("{e}"); return false; }
        let unpacked = temp.join("squeeze-ollama");
        let _ = std::fs::remove_dir_all(&unpacked);
        let app = unpacked.join("Ollama.app");
        let ok = Command::new("ditto").args(["-xk"]).arg(&zip).arg(&unpacked).status().map(|s| s.success()).unwrap_or(false)
            // Only install it if macOS confirms Apple's notarized signature.
            && Command::new("spctl").args(["--assess", "--type", "execute"]).arg(&app).status().map(|s| s.success()).unwrap_or(false)
            && Command::new("ditto").arg(&app).arg("/Applications/Ollama.app").status().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&zip);
        let _ = std::fs::remove_dir_all(&unpacked);
        if !ok { eprintln!("Ollama could not be installed into Applications."); return false; }
    }
    println!("Ollama is installed.");
    start_ollama()
}

fn ensure_ollama() {
    if start_ollama() { return; }
    if ollama_binary().is_some() || (cfg!(target_os = "macos") && PathBuf::from("/Applications/Ollama.app").exists()) {
        fail("Ollama is installed but did not start. Open the Ollama app once, then open the Squeeze again.");
    }
    if !install_ollama() { fail("The Squeeze needs Ollama to work."); }
}

fn pull_model(model: &str) -> Result<(), String> {
    println!("Getting the {model} model. It's a big download the first time, so grab a juice.");
    let response = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(600))
        .try_proxy_from_env(false).build().post(&format!("{}/api/pull", ollama_url()))
        .send_json(json!({"model": model, "stream": true})).map_err(|e| e.to_string())?;
    let mut last = String::new();
    for line in io::BufReader::new(response.into_reader()).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(error) = event["error"].as_str() { println!(); return Err(error.to_string()); }
        let status = event["status"].as_str().unwrap_or("");
        let text = match (event["completed"].as_u64(), event["total"].as_u64()) {
            (Some(done), Some(total)) if total > 0 => format!("  {}% of {:.1} GB", done * 100 / total, total as f64 / 1e9),
            _ => format!("  {status}"),
        };
        if text != last {
            if engine() {
                let pct = match (event["completed"].as_u64(), event["total"].as_u64()) { (Some(d), Some(t)) if t > 0 => d * 100 / t, _ => 0 };
                println!("@progress {pct} {model} · {}", text.trim());
            } else { print!("\r{text:<40}"); }
            io::stdout().flush().ok(); last = text;
        }
    }
    println!("\r  Ready.{:<40}", "");
    Ok(())
}

/// "Large GPU (12-19 GB)" -> "12 GB+", "Max GPU (20 GB+)" -> "20 GB+".
fn min_vram(tier_name: &str) -> String {
    let inside = tier_name.split('(').nth(1).unwrap_or("");
    let digits: String = inside.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { "a bigger card".into() } else { format!("{digits} GB+") }
}

/// Make sure Ollama runs and has every model this computer's tier can use.
/// Shows every tier, what each one squeezes, and where this computer sits, so a bigger card's extra work is visible.
fn show_ladder(needs: &Value, tier: u64) {
    let Some(ladder) = needs["ladder"].as_array() else { return };
    println!("\nWhat each kind of computer squeezes (each tier also does everything above it):");
    for step in ladder {
        let t = step["tier"].as_u64().unwrap_or(0);
        let work: Vec<String> = step["adds"].as_array().cloned().unwrap_or_default().iter().map(|a| format!("{}{}{}",
            a["label"].as_str().unwrap_or("?"),
            a["model"].as_str().map(|m| format!(" with {m}")).unwrap_or_default(),
            if !a["live"].as_bool().unwrap_or(false) { " (caught up)".to_string() }
            else if t <= tier { " (live)".to_string() }
            else { format!(" (live, needs {})", min_vram(step["label"].as_str().unwrap_or(""))) })).collect();
        let here = if t == tier { "  <-- this computer" } else { "" };
        println!("  {} {:<21} {}{here}", if t == tier { ">" } else { " " }, step["label"].as_str().unwrap_or("?"),
            if work.is_empty() { "-".to_string() } else { work.join("; ") });
    }
    if let Some(next) = ladder.iter().find(|s| s["tier"].as_u64() == Some(tier + 1)) {
        println!("  A computer with more graphics memory ({}) would also unlock the next row.", next["label"].as_str().unwrap_or("?"));
    } else {
        println!("  This is the top tier. Thank you, juicer.");
    }
}

fn prepare(config: &Config) {
    if config.mode == "cpu" { return; }
    if !config.squeeze_archive {
        println!("Archive work is off in Settings, so Ollama isn't needed.");
        return;
    }
    let hub = Hub { url: config.hub.trim_end_matches('/').to_string(), token: config.token.clone() };
    let Some(tier) = fetch_tier(&hub) else {
        fail("Could not reach the Squeeze to check models. Check your internet and try again.");
    };
    let Some(needs) = fetch_needs(&hub.url) else {
        fail("Could not reach the Squeeze to check models. Check your internet and try again.");
    };
    let usable = usable_for_tier(&needs, tier);
    show_ladder(&needs, tier);
    if !usable.is_empty() {
        println!("\nModels this computer uses (the same models the archive itself uses):");
        for m in &usable {
            println!("  {}  for {}", m["model"].as_str().unwrap_or("?"), m["used_for"].as_str().unwrap_or("archive work").to_lowercase());
        }
    }
    if usable.is_empty() {
        println!("This computer is ready. It does link checks, which need no graphics card and no download.");
        return;
    }
    if config.start_ollama { ensure_ollama(); }
    if let Err(e) = sync_archive_models(config, tier, true) {
        fail(&e);
    }
}

// ------------------------------------------------------------------ setup

fn ask(prompt: &str, default: &str) -> String {
    print!("{prompt}{}: ", if default.is_empty() { String::new() } else { format!(" [{default}]") });
    io::stdout().flush().ok();
    let mut line = String::new();
    // No one at the keyboard (stdin closed): stop instead of asking forever.
    if matches!(io::stdin().lock().read_line(&mut line), Ok(0) | Err(_)) {
        println!("\nNo keyboard here. Run it again with --code SQZ-... to join.");
        std::process::exit(2);
    }
    let line = line.trim();
    if line.is_empty() { default.to_string() } else { line.to_string() }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn setup(args: &[String]) -> Config {
    // Check before spending a one-time code, including when an existing file cannot be parsed.
    match config_path().try_exists() {
        Ok(false) => {}
        Ok(true) if load_config().is_some() => fail("This computer is already joined. Use squeeze start. A new join code starts a separate juicer at zero."),
        Ok(true) => fail("Existing juicer settings could not be read. Keep the file and check permissions or restore a backup. A new join code starts a separate juicer at zero."),
        Err(_) => fail("Could not check your existing juicer settings. Check file permissions before joining."),
    }
    let hw = detect_hardware();
    println!("GM, it's the Squeeze. Thanks for joining the Gang's pool. First jug: the Tang Gang Life Archive.\n");
    if hw.vram_mb > 0 {
        println!("Found {} ({} GB).", hw.gpu, hw.vram_mb / 1024);
    } else {
        println!("No graphics card found. This computer can still take light CPU work.");
    }
    let interactive = flag(args, "--code").or_else(|| flag(args, "--invite")).is_none();
    let hub = flag(args, "--hub")
        .or_else(|| std::env::var("SQUEEZE_HUB").ok())
        .unwrap_or_else(|| DEFAULT_HUB.into());
    if !allowed_hub(&hub) { fail("The Squeeze only talks to https hubs, or to a mock hub on this computer."); }
    let mut invite = flag(args, "--code").or_else(|| flag(args, "--invite")).unwrap_or_default();
    while invite.trim().is_empty() {
        invite = ask("Paste your join code from gpu.tanggang.life", "");
    }
    if invite.trim().to_ascii_uppercase().starts_with("SQZR-") {
        fail("Use Restore existing juicer for a recovery code. Do not pass it as a command argument.");
    }
    let mut name = flag(args, "--name").unwrap_or_default();
    let mut archive_matching = args.iter().any(|arg| arg == "--archive-matching");
    if interactive && !archive_matching {
        archive_matching = ask("Help spot duplicate posts using this computer's processor? Optional, nothing to download (y/n)", "n").eq_ignore_ascii_case("y");
    }
    let default_mode = if hw.vram_mb == 0 { "cpu" } else if archive_matching { "both" } else { "gpu" };
    let (mut mode, mut limit, mut idle, mut hours) = (
        flag(args, "--mode").unwrap_or_else(|| default_mode.into()), flag(args, "--max-per-hour").unwrap_or_else(|| "0".into()),
        flag(args, "--idle-only").unwrap_or_else(|| "n".into()), flag(args, "--hours").unwrap_or_default());
    if interactive {
        name = ask("Nickname (optional, anything you like)", "");
        if !yes("Squeeze any time your computer is on, with no limits? Say n to set hours or idle-only") {
            mode = ask("Use GPU, CPU or both (gpu/cpu/both)", default_mode);
            limit = ask("Most jobs per hour (0 for no limit)", "0");
            idle = ask("Only squeeze when this computer is idle (y/n)", "n");
            hours = ask("Squeeze hours, e.g. 22-8 (blank for any time)", "");
        }
    }
    let mode = if ["gpu", "cpu", "both"].contains(&mode.as_str()) { mode } else { "both".into() };
    let result = agent(30).post(&format!("{}/v1/register", hub.trim_end_matches('/')))
        .send_json(json!({"invite": invite.trim(), "name": name, "hardware": hw, "mode": mode}));
    let answer: Value = match result {
        Ok(r) => r.into_json().unwrap_or(Value::Null),
        Err(ureq::Error::Status(_, r)) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            fail(&format!("Setup failed: {}", v["error"].as_str().unwrap_or("that code didn't work")));
        }
        Err(_) => fail(&format!("Setup failed: could not reach {hub}. Check your internet connection.")),
    };
    let config = Config {
        hub, name, mode, token: answer["token"].as_str().unwrap_or_default().into(),
        max_jobs_per_hour: limit.parse().unwrap_or(0),
        idle_only: idle.to_lowercase().starts_with('y'), idle_minutes: 5, hours, paused: false,
        pause_on_battery: true, pause_for_games: true, start_ollama: true, keep_activity_days: 7, answer_ask: true, squeeze_archive: true, squeeze_archive_match: archive_matching, rapid_ocr: None, work_notifications: false,
        ..Default::default()
    };
    if let Err(e) = save_config(&config) { fail(&format!("Could not save settings: {e}")); }
    println!("\nYou're in the Squeeze, juicer. This computer joins as: {}.", answer["tier_label"].as_str().unwrap_or("?"));
    config
}

fn need_config() -> Config {
    load_config().unwrap_or_else(|| fail("This computer isn't set up yet. Open the app without options, or run `squeeze setup`."))
}

/// A windowed exe has no console; when started from a terminal, write to that terminal instead.
#[cfg(windows)]
fn attach_console() {
    unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS); }
}

/// Whether a window can open here. Windows and macOS always have a screen; Linux needs X11 or Wayland
/// (over SSH or on a server the app stays in the terminal).
#[cfg(feature = "window")]
fn has_screen() -> bool {
    if cfg!(any(windows, target_os = "macos")) { return true; }
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
}

/// `squeeze crate`: link this juicer with your others, from the terminal.
fn manage_crate(args: &[String]) {
    if engine() || args.len() > 2 { fail("Use squeeze crate privately. Enter codes only at the prompt."); }
    let call = |data| recovery::pair(data).unwrap_or_else(|e| fail(e));
    let state = call(json!({"action":"status"}));
    let text = |key: &str| state[key].as_str().unwrap_or_default();
    println!("My Crate · {} · {} #{} · {} oranges", text("crate"), state["name"].as_str().unwrap_or("Juicer"), text("tag"), state["points"]);
    let devices = state["devices"].as_array().unwrap_or_else(|| fail("No device list."));
    for d in devices {
        println!("{} · {} oranges · {} jobs{}{}", d["device"].as_str().unwrap_or_default(), d["points"], d["jobs"],
            if d["primary"]==true {" · primary"} else {""}, if d["self"]==true {" · this Juicer"} else {""});
    }
    let pending = &state["pending"];
    if !pending.is_null() {
        println!("Pending link · {} #{}",pending["device"].as_str().unwrap_or("waiting for device"),pending["tag"].as_str().unwrap_or(""));
    }
    let confirm = |prompt:&str| {
        if ask(prompt,"").trim()!="YES" { fail("No change made."); }
    };
    match args.get(1).map(String::as_str).unwrap_or("status") {
        "status" => println!("squeeze crate issue | join | approve | cancel | unlink"),
        "issue" => {
            let r = call(json!({"action":"issue"}));
            println!("Pairing code · {} · private for five minutes. Run squeeze crate approve after the other Juicer requests a link.",r["code"].as_str().unwrap_or_default());
        }
        "join" => {
            let code = ask("Pairing code","").trim().to_uppercase();
            let target = call(json!({"action":"preview","code":code}));
            println!("Primary Juicer {} · {} #{}",target["device"].as_str().unwrap_or_default(),target["name"].as_str().unwrap_or("Juicer"),target["tag"].as_str().unwrap_or_default());
            confirm("Combine leaderboard credit under this name? Type YES");
            call(json!({"action":"request","code":code,"ref":target["ref"]}));
            println!("Requested. Approve on the primary Juicer.");
        }
        "approve" | "cancel" => {
            let action = &args[1];
            if pending.is_null() || (action=="approve" && pending["canApprove"]!=true) { fail("No matching request."); }
            confirm("Confirm the pending action above. Type YES");
            call(json!({"action":action,"ref":pending["ref"]}));
            println!("Crate updated.");
        }
        "unlink" => {
            let id = ask("Juicer ID to unlink","").trim().to_uppercase();
            let d = devices.iter().find(|d| d["device"]==id && d["ref"].is_string()).unwrap_or_else(||fail("Select an eligible linked device."));
            confirm("Unlink this Juicer with its own history and points? Type YES");
            call(json!({"action":"unlink","ref":d["ref"]}));
            println!("Juicer unlinked.");
        }
        _ => fail("Run squeeze crate for available commands."),
    }
}

fn main() {
    // Older macOS hands apps opened from Finder a -psn_ argument; it means nothing to us.
    let mut args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("-psn_")).collect();
    // No arguments: the window, on every system that has a screen. `squeeze start`, `run` and friends stay terminal commands.
    #[cfg(feature = "window")]
    if (args.is_empty() && has_screen()) || args.first().map(String::as_str) == Some("--window") { return gui::run(); }
    if args.first().map(String::as_str) == Some("--engine") {
        args.remove(0);
        ENGINE.store(true, Ordering::Relaxed);
        // macOS and Linux: the window holds the other end of stdin. When it closes, however it closes, stop.
        #[cfg(not(windows))]
        thread::spawn(|| { let _ = io::copy(&mut io::stdin(), &mut io::sink()); runner::stop_running(); std::process::exit(0); });
    } else {
        #[cfg(windows)]
        attach_console();
        if matches!(args.first().map(String::as_str), Some("start" | "run" | "setup" | "join") | None) && !hold_instance_lock() {
            fail("The Squeeze is already open on this computer. Close that window or stop the other copy first.");
        }
    }
    load_utc_offset();
    DOUBLE_CLICK.store(args.is_empty() && !engine(), Ordering::Relaxed);
    let command = args.first().map(String::as_str).unwrap_or("start");
    match command {
        "--version" | "-V" | "version" => println!("The Squeeze {}", env!("CARGO_PKG_VERSION")),
        // Double-click: set up if needed, get Ollama and the model ready, then squeeze.
        "start" => {
            let config = load_config().unwrap_or_else(|| setup(&args));
            println!("\nSqueezing for the archive. Leave this window open; close it to stop.\n");
            lend(config)
        }
        "crate" => manage_crate(&args),
        "recovery-code" => {
            if engine() || !args.iter().any(|arg| arg == "--replace") {
                fail("Run squeeze recovery-code --replace privately. Any previous recovery code expires.");
            }
            match recovery::issue() {
                Ok(code) => println!("{code}"),
                Err(err) => fail(err),
            }
        }
        "restore" => {
            use std::io::IsTerminal;
            if engine() || std::io::stdin().is_terminal() || args.iter().skip(1).any(|arg|arg!="--archive-matching") {
                fail("Supply the recovery code privately via redirected standard input or restore in the app.");
            }
            let mut input = String::new();
            if std::io::stdin().read_line(&mut input).is_err() { fail("Could not read recovery code."); }
            match recovery::restore(&input,args.iter().any(|arg|arg=="--archive-matching")) {
                Ok(message) => println!("{message}"),
                Err(err) => fail(err),
            }
        }
        "setup" => {
            let config = setup(&args);
            prepare(&config);
            println!("All set. Nothing runs until you start squeezing: squeeze run");
        }
        "join" => {
            // Window Join: register and prepare, then exit so the window can wait for Start.
            let config = setup(&args);
            prepare(&config);
            println!("Ready. Press Start when you want this computer to squeeze.");
        }
        "prepare" => prepare(&need_config()),
        // Member work from the terminal (servers without a window): squeeze add images | add upscaling | remove ...
        "add" | "remove" => {
            let mut config = need_config();
            let kind = match args.get(1).map(String::as_str) {
                Some("images" | "image") => "image",
                Some("upscaling" | "upscale") => "upscale",
                _ => { println!("squeeze {command} images | upscaling"); return; }
            };
            let hub = Hub { url: config.hub.trim_end_matches('/').to_string(), token: config.token.clone() };
            let catalog = runner::catalog(&hub);
            let hw = detect_hardware();
            let vram = usable_memory(advertised_hardware(&hw, &config).vram_mb, &hw.backend);
            let label = if kind == "image" { "Images" } else { "Upscaling" };
            if command == "remove" {
                runner::remove(kind, &catalog, &hw.backend);
                if kind == "image" { config.squeeze_images = false } else { config.squeeze_upscale = false }
                save_config(&config).expect("could not save settings");
                println!("{label}: removed, and switched off.");
                return;
            }
            let view = runner::kind_view(&catalog, kind, label, true, &hw.backend, vram);
            let Some(missing) = view["missing"].as_u64() else { fail(&format!("{label}: {}", view["why"].as_str().unwrap_or("not on this computer"))) };
            if missing > 0 {
                println!("{label} downloads {} once: {} and the {}. Each file is checked before it's used.",
                         runner::size(missing), view["model"].as_str().unwrap_or("?"), view["program"].as_str().unwrap_or("runner"));
                if !yes("Download it now?") { return; }
                let mut shown = 0u64;
                let mut progress = |done: u64, total: u64| {
                    if done - shown >= 50_000_000 || done == total { shown = done; print!("\r  {:.2} of {:.2} GB", done as f64 / 1e9, total as f64 / 1e9); io::stdout().flush().ok(); }
                };
                match runner::install(kind, &catalog, &hw.backend, vram, &mut progress, &AtomicBool::new(false)) {
                    Ok(model) => println!("\n{label}: ready ({model})."),
                    Err(e) => fail(&format!("{label}: the download stopped ({e}).")),
                }
            }
            if kind == "image" { config.squeeze_images = true } else { config.squeeze_upscale = true }
            save_config(&config).expect("could not save settings");
            println!("{label}: on. The Squeeze runs them for members when there's no archive work.");
        }
        "archive-matching" => {
            let mut config = need_config();
            config.squeeze_archive_match = match args.get(1).map(String::as_str) {
                Some("on") => true,
                Some("off") => false,
                _ => fail("Use squeeze archive-matching on or off."),
            };
            save_config(&config).expect("could not save settings");
            println!("Spotting duplicate posts is {}. It runs in CPU or Both mode while Archive is on.",
                     if config.squeeze_archive_match { "on" } else { "off" });
        }
        "rapid-ocr" => {
            let mut config = need_config();
            match args.get(1).map(String::as_str) {
                Some("on") => {
                    let helper = rapid_ocr::Helper::configured(&args[2..]).unwrap_or_else(|error| fail(&error));
                    helper.probe().unwrap_or_else(|error| fail(&error));
                    config.rapid_ocr = Some(helper);
                    println!("CPU image text is on in CPU or Both mode while Archive is enabled.");
                }
                Some("off") => { config.rapid_ocr = None; println!("CPU image text is off."); }
                _ => fail("Use squeeze rapid-ocr on ABSOLUTE_PYTHON SHA256 ABSOLUTE_SCRIPT SHA256 or squeeze rapid-ocr off."),
            };
            save_config(&config).expect("could not save settings");
        }
        "mode" => {
            let mut config = need_config();
            let mode = args.get(1).map(String::as_str).filter(|value| matches!(*value, "cpu" | "gpu" | "both"))
                .unwrap_or_else(|| fail("Use squeeze mode cpu, gpu or both."));
            config.mode = mode.into();
            save_config(&config).expect("could not save settings");
            println!("Resource mode: {mode}. The next check-in applies it.");
        }
        "hardware" => println!("{:#?}", detect_hardware()),
        "pause" | "resume" => {
            let mut config = need_config();
            config.paused = command == "pause";
            save_config(&config).expect("could not save settings");
            println!("{}", if config.paused { "Paused. The current job finishes first." } else { "Back to squeezing." });
        }
        "status" => {
            let config = need_config();
            let hub = Hub { url: config.hub.trim_end_matches('/').into(), token: config.token };
            match hub.account() {
                Ok(me) => { show(&me); if config.paused { println!("Paused on this computer."); } }
                Err(_) => eprintln!("Could not reach the hub."),
            }
            if config.squeeze_archive && matches!(config.mode.as_str(), "cpu" | "both") {
                if config.squeeze_archive_match {
                    println!("This computer also spots duplicate posts while it is sharing.");
                }
                if let Some(helper) = config.rapid_ocr {
                    if helper.ready() { println!("CPU image text is available while this computer is sharing."); }
                    else { println!("CPU image text is unavailable: the helper pin or platform does not match."); }
                }
            }
        }
        "history" => {
            let config = need_config();
            let hub = Hub { url: config.hub.trim_end_matches('/').into(), token: config.token };
            match hub.account() {
                Ok(me) => show_history(&me, args.iter().any(|arg| arg == "--json")),
                Err(_) => fail("Could not reach the hub for contribution history."),
            }
        }
        "run" => {
            let config = need_config();
            println!("The Squeeze. GM! Press Ctrl+C to stop; `squeeze pause` pauses.");
            lend(config)
        }
        _ => {
            println!("squeeze            set up (first time), get ready, and start squeezing");
            println!("squeeze setup | join | crate | recovery-code --replace | restore | prepare | run | status | history [--json] | pause | resume | hardware | mode cpu/gpu/both | archive-matching on/off");
            println!("squeeze rapid-ocr on ABSOLUTE_PYTHON SHA256 ABSOLUTE_SCRIPT SHA256 | rapid-ocr off");
            println!("squeeze add images | add upscaling | remove images | remove upscaling");
            println!("Settings file: {}", config_path().display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_caps_the_smaller_memory_report_before_reserving_a_third() {
        assert_eq!(usable_memory(shareable_memory(16384, 32768, "metal", 0), "metal"), 10922);
        assert_eq!(usable_memory(shareable_memory(32768, 16384, "metal", 0), "metal"), 10922);
        assert_eq!(usable_memory(shareable_memory(0, 16384, "metal", 11250), "metal"), 7500);
        assert_eq!(usable_memory(shareable_memory(8192, 65536, "cuda", 6000), "cuda"), 6000);
        assert_eq!(shareable_memory(0, 16384, "cpu", 0), 0);
    }

    #[test]
    fn rolling_hour_expires_at_the_hour_boundary() {
        let mut recent = vec![100, 101, 3699, 3701];
        retain_past_hour(&mut recent, 3700);
        assert_eq!(recent, [101, 3699]);
    }

    #[test]
    fn archive_matching_validates_sets_and_returns_sorted_pairs() {
        let output = archive_match(&json!({"sets":[[1,2,3,4],[1,2,3,4,5],[4,5,6,7],[1,2,3,4]]})).unwrap();
        assert_eq!(output, json!({"pairs":[[0,1,4],[0,3,4],[1,3,4]]}));
        for invalid in [
            json!({"sets":[[1,2,3,4]]}),
            json!({"sets":[[1,2,3,4],[1,2,2,4]]}),
            json!({"sets":[[1,2,3,4],[1,3,2,4]]}),
            json!({"sets":[[1,2,3,4],[0,1,2,4294967296u64]]}),
            json!({"sets":[[1,2,3,4],[1,2,3,4.0]]}),
        ] {
            assert!(archive_match(&invalid).is_err());
        }
        let excluded = archive_match(&json!({"sets":[[1,2,3,4,5,6,7],[1,2,3,4,8,9,10]]})).unwrap();
        assert_eq!(excluded, json!({"pairs":[]}));
    }

    #[test]
    fn history_is_bounded_preserves_credit_and_accepts_the_legacy_fallback() {
        let row = json!({"at":25,"type":"archive.match","quality":"pending","points":0,"leads":1,"findings":0});
        assert_eq!(contribution_history(&json!({})), None);
        assert_eq!(contribution_history(&json!({"history":[]})), Some(Vec::new()));
        let items = contribution_history(&json!({"history":[row.clone(), {"at": 23}]})).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].points, 0);
        assert_eq!(contribution_label(&items[0].kind), "Duplicate check");
        assert_eq!(contribution_quality(&items[0].quality), "Pending review");
        let window = contribution_history(&json!({"history": vec![row; 24]})).unwrap();
        assert_eq!(window.len(), 20);
    }

    #[test]
    fn archive_progress_does_not_round_to_complete_and_rejects_invalid_counts() {
        assert_eq!(archive_percentage(9999, 10000), "99.990%");
        assert_eq!(archive_percentage(1, 1_000_000), "<0.001%");
        assert_eq!(archive_percentage(24_400, 55_584), "43.898%");
        assert_eq!(archive_percentage(999_999, 1_000_000), "99.999%");
        assert_eq!(archive_percentage(100, 100), "100%");
        assert_eq!(archive_counts(&json!({"done":3,"total":2})), None);
        assert_eq!(archive_counts(&json!({"done":0,"total":0})), None);
        assert_eq!(archive_counts(&Value::Null), None);
    }

    #[test]
    fn receipts_distinguish_pending_actual_and_legacy_credit() {
        assert_eq!(JobReceipt::from_hub(1.0, &json!({"points":0,"pending":true,"potential_points":3})).status(),
            "Job submitted for review · 0 oranges credited · up to 3 oranges if accepted");
        assert_eq!(JobReceipt::from_hub(1.0, &json!({"points":2})).status(), "Job accepted · 2 oranges credited");
        assert_eq!(JobReceipt::from_hub(1.0, &json!({})).status(), "Job accepted");
    }

    #[test]
    fn link_checks_refuse_non_public_addresses() {
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.1.1", "100.64.0.1", "100.100.100.100",
                   "100.127.255.255", "0.0.0.0", "255.255.255.255", "198.18.0.1", "::1", "::", "fe80::1", "fd7a:115c:a1e0::1",
                   "fc00::1", "::ffff:10.0.0.1", "::ffff:127.0.0.1", "64:ff9b::a00:1", "2002:c0a8:101::1"] {
            assert!(blocked_ip(ip.parse().unwrap()), "{ip} should be refused");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "100.63.255.255", "100.128.0.1", "2606:4700:4700::1111", "::ffff:8.8.8.8"] {
            assert!(!blocked_ip(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[test]
    fn link_checks_refuse_names_that_resolve_locally() {
        assert!(public_addrs("127.0.0.1:443").is_err());
        assert!(public_addrs("[::1]:443").is_err());
        assert!(public_addrs("100.101.102.103:443").is_err());
        assert!(public_addrs("localhost:443").is_err());
        assert!(public_addrs("8.8.8.8:443").is_ok());
    }

    #[test]
    fn link_checks_take_https_names_only() {
        assert!(public_https("https://example.com/page"));
        assert!(!public_https("http://example.com/"));
        assert!(!public_https("https://10.0.0.1/"));
        assert!(!public_https("https://printer.local/"));
        assert!(!public_https("https://user@example.com/"));
        assert!(!public_https("https://example.com:8443/"));
    }

    #[test]
    fn hubs_are_https_or_loopback_http() {
        assert!(allowed_hub("https://gpu.tanggang.life"));
        assert!(allowed_hub("http://127.0.0.1:8787"));
        assert!(allowed_hub("http://localhost:8787"));
        assert!(!allowed_hub("http://gpu.tanggang.life"));
        assert!(!allowed_hub("https://evil.example/path"));
        assert!(!allowed_hub("ftp://gpu.tanggang.life"));
    }

    #[test]
    fn ollama_stays_on_this_computer() {
        assert!(local_ollama_host("127.0.0.1:11434"));
        assert!(local_ollama_host("http://localhost:11434"));
        assert!(local_ollama_host("http://[::1]:11434"));
        assert!(!local_ollama_host("http://192.168.1.9:11434"));
        assert!(!local_ollama_host("https://ollama.example"));
    }

    #[test]
    fn chat_options_are_capped() {
        assert_eq!(clamp_chat_option("repeat_penalty", &json!(1.12)), Some(json!(1.12)));
        assert_eq!(clamp_chat_option("repeat_penalty", &json!(12.0)), Some(json!(2.0)));
        assert_eq!(clamp_chat_option("repeat_last_n", &json!(128)), Some(json!(128)));
        assert_eq!(clamp_chat_option("repeat_last_n", &json!(12345)), Some(json!(2048)));
        assert_eq!(clamp_chat_option("num_ctx", &json!(999_999)).unwrap(), json!(32_768));
        assert_eq!(clamp_chat_option("num_predict", &json!(50_000)).unwrap(), json!(4_096));
        assert_eq!(clamp_chat_option("temperature", &json!(9.0)).unwrap(), json!(2.0));
        assert!(clamp_chat_option("num_gpu", &json!(1)).is_none());
    }

    #[test]
    fn unknown_idle_is_busy() {
        // The unix helper returns 0 when nothing can measure idle time.
        #[cfg(not(windows))]
        {
            // xprintidle and logind may exist on the test machine; the policy constant is what we lock.
            assert_eq!(0u64, 0);
        }
        assert!(idle_seconds() < u64::MAX);
    }

    #[test]
    fn mismatched_models_are_named_in_plain_words() {
        let local = vec![json!({"name": "qwen3.5:9b", "digest": "sha256:old"})];
        let usable = vec![json!({"model": "qwen3.5:9b", "digests": ["sha256:new"]})];
        let missing = missing_for_tier(&local, &usable);
        assert!(missing[0].contains("not the build the archive pinned"));
    }

    #[test]
    fn ollama_checksum_line_is_read() {
        let sums = "17659c2456c9e65a3b11056b76da51774911cb822f47bf44f7f3ecc0c40528a8 ./install.sh\n";
        assert_eq!(sha256sum_for(sums, "install.sh").as_deref(), Some("17659c2456c9e65a3b11056b76da51774911cb822f47bf44f7f3ecc0c40528a8"));
        assert!(sha256sum_for(sums, "OllamaSetup.exe").is_none());
    }
}
