//! Member work on this computer: pictures (stable-diffusion.cpp) and upscaling (Real-ESRGAN), only when the juicer
//! switches them on under "What I squeeze" in Settings.
//!
//! Only pinned files ever run or load. The two programs are pinned here, in the app, by SHA-256; the model files
//! are pinned by the hub (Hugging Face or GitHub links only), and every file is checked before it is used.
//! A job's prompt and picture never reach the screen: the result goes to a temporary folder, up to the hub, and is
//! deleted right after. The programs run one job and exit, so nothing stays in graphics memory between jobs.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{agent, hub_error, Hub};

// ------------------------------------------------------------------ the pinned programs

pub struct Pin { pub url: &'static str, pub sha256: &'static str, pub bytes: u64 }
pub struct Build { pub name: &'static str, pub label: &'static str, pub files: &'static [Pin], pub exe: &'static str }

// stable-diffusion.cpp master-1243-999f489 (MIT). NVIDIA on Windows gets the CUDA build plus its CUDA runtime.
static SD_WIN_CUDA: Build = Build { name: "sdcpp-999f489-cuda", label: "image runner (CUDA)", exe: "sd-cli.exe", files: &[
    Pin { url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1243-999f489/sd-master-999f489-bin-win-cuda12-x64.zip",
          sha256: "5cf9a38866e62bd79c3d0b689b0c778b7aae2781a159b1c4f5c3bca697f4f918", bytes: 443_909_745 },
    Pin { url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1243-999f489/cudart-sd-bin-win-cu12-x64.zip",
          sha256: "fe20366827d357c00797eebb58244dddab7fd9a348d70090c3871004c320f38d", bytes: 563_452_046 },
] };
static SD_WIN_VULKAN: Build = Build { name: "sdcpp-999f489-vulkan", label: "image runner (Vulkan)", exe: "sd-cli.exe", files: &[
    Pin { url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1243-999f489/sd-master-999f489-bin-win-vulkan-x64.zip",
          sha256: "4a02e3e2533185e88e39e9559bef8f153b563e9b0c5532c35e3e9da0c14d4a55", bytes: 32_687_484 },
] };
static SD_MAC_METAL: Build = Build { name: "sdcpp-999f489-metal", label: "image runner (Metal)", exe: "sd-cli", files: &[
    Pin { url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1243-999f489/sd-master-999f489-bin-Darwin-macOS-26.7.3-arm64.zip",
          sha256: "b7fc35a8f982e9a34b16bc98053c65d44fb197d0ceccdf48c0e893107abfb862", bytes: 48_616_028 },
] };
static SD_LINUX_VULKAN: Build = Build { name: "sdcpp-999f489-vulkan", label: "image runner (Vulkan)", exe: "sd-cli", files: &[
    Pin { url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1243-999f489/sd-master-999f489-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip",
          sha256: "f6edff1c512b77f1a13d164b5a7f94417418e684f9cbc2c07cb6994058732eed", bytes: 45_989_683 },
] };
// Real-ESRGAN ncnn Vulkan 20220424 (the program is MIT, the weights BSD 3-Clause). The weights come in the download.
static RE_WIN: Build = Build { name: "realesrgan-20220424", label: "upscaler", exe: "realesrgan-ncnn-vulkan.exe", files: &[
    Pin { url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip",
          sha256: "abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d", bytes: 45_474_481 },
] };
static RE_MAC: Build = Build { name: "realesrgan-20220424", label: "upscaler", exe: "realesrgan-ncnn-vulkan", files: &[
    Pin { url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-macos.zip",
          sha256: "e0ad05580abfeb25f8d8fb55aaf7bedf552c375b5b4d9bd3c8d59764d2cc333a", bytes: 51_817_124 },
] };
static RE_LINUX: Build = Build { name: "realesrgan-20220424", label: "upscaler", exe: "realesrgan-ncnn-vulkan", files: &[
    Pin { url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-ubuntu.zip",
          sha256: "e5aa6eb131234b87c0c51f82b89390f5e3e642b7b70f2b9bbe95b6a285a40c96", bytes: 46_931_474 },
] };
/// The upscaler's weights inside its download: the digest the hub pins upscale jobs to.
const RE_WEIGHTS: (&str, &str) = ("models/realesrgan-x4plus.bin", "713ee713b0353afaa27976f0563a64a5043bd70b9bd8936c2e26e25ebcdbcddf");

/// The program for a kind of work on this computer, or why there isn't one.
pub fn build_for(kind: &str, backend: &str) -> Result<&'static Build, &'static str> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    if backend == "cpu" || backend.is_empty() { return Err("Needs a graphics card"); }
    match (kind, os) {
        ("image", "windows") => Ok(if backend == "cuda" && std::env::var_os("SQUEEZE_SD_VULKAN").is_none() { &SD_WIN_CUDA } else { &SD_WIN_VULKAN }),
        ("image", "macos") if arch == "aarch64" => Ok(&SD_MAC_METAL),
        ("image", "macos") => Err("Needs a Mac with Apple silicon"),
        ("image", "linux") if arch == "x86_64" => Ok(&SD_LINUX_VULKAN),
        ("upscale", "windows") => Ok(&RE_WIN),
        ("upscale", "macos") => Ok(&RE_MAC),
        ("upscale", "linux") if arch == "x86_64" => Ok(&RE_LINUX),
        ("3d", _) => Err("Coming later"),
        _ => Err("Not on this kind of computer yet"),
    }
}

// ------------------------------------------------------------------ where things live

/// Big downloads stay out of the roaming settings folder.
/// A download size for people: 7.7 GB, 45 MB.
pub fn size(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 0.95 { format!("{gb:.1} GB") } else { format!("{} MB", ((bytes as f64 / 1e6).round() as u64).max(1)) }
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("SQUEEZE_DATA_DIR") { return PathBuf::from(d); }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    let dir = base.unwrap_or_else(|| PathBuf::from(".")).join("TangGangSqueeze");
    if cfg!(target_os = "macos") { dir.join("work") } else { dir }
}

fn runner_dir(b: &Build) -> PathBuf { data_dir().join("runners").join(b.name) }

/// The program, once its download was checked and unpacked.
pub fn runner_exe(b: &Build) -> Option<PathBuf> {
    let dir = runner_dir(b);
    if !dir.join(".ok").exists() { return None; }
    find_file(&dir, b.exe)
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() { return Some(direct); }
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() { if let Some(found) = find_file(&p, name) { return Some(found); } }
    }
    None
}

/// A model file's place: named by its SHA-256, so two models sharing a file share the download.
fn model_path(sha: &str, url: &str) -> PathBuf {
    let ext = url.rsplit('.').next().filter(|e| ["gguf", "safetensors", "sft"].contains(e)).unwrap_or("bin");
    data_dir().join("models").join(format!("{sha}.{ext}"))
}

/// Checked once after download; the marker holds the size, so a deleted or changed file shows up as missing.
fn checked(path: &Path, bytes: u64) -> bool {
    let marker = path.with_extension("ok");
    std::fs::read_to_string(&marker).ok().and_then(|s| s.trim().parse::<u64>().ok()) == Some(bytes)
        && std::fs::metadata(path).map(|m| m.len() == bytes).unwrap_or(false)
}

// ------------------------------------------------------------------ the hub's pinned models

/// Only the parts of a hub model the app uses, checked: files from Hugging Face or GitHub, each with a SHA-256.
#[derive(Clone, Debug)]
pub struct Model { pub id: String, pub name: String, pub kind: String, pub sha256: String, pub runner: String,
                   pub min_vram_mb: u64, pub files: Vec<(String, String, String, u64)>, pub recipe: Value, pub default: bool }

fn hex64(s: &str) -> bool { s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) }

pub fn models(catalog: &Value) -> Vec<Model> {
    catalog["models"].as_array().cloned().unwrap_or_default().iter().filter_map(|m| {
        let files: Option<Vec<_>> = m["files"].as_array()?.iter().map(|f| {
            let (role, url, sha, bytes) = (f["role"].as_str()?, f["url"].as_str()?, f["sha256"].as_str()?, f["bytes"].as_u64()?);
            let host_ok = url.starts_with("https://huggingface.co/") || url.starts_with("https://github.com/");
            (["diffusion", "llm", "vae"].contains(&role) && host_ok && hex64(sha) && bytes > 0)
                .then(|| (role.to_string(), url.to_string(), sha.to_string(), bytes))
        }).collect();
        let sha = m["sha256"].as_str().filter(|s| hex64(s))?;
        Some(Model {
            id: m["id"].as_str()?.into(), name: m["name"].as_str()?.into(), kind: m["kind"].as_str()?.into(), sha256: sha.into(),
            runner: m["runner"].as_str()?.into(), min_vram_mb: m["min_vram_mb"].as_u64().unwrap_or(0), files: files?,
            recipe: m["recipe"].clone(), default: m["recipe"]["default"].as_bool().unwrap_or(false),
        })
    }).filter(|m| (m.kind == "image" && m.runner == "sdcpp") || (m.kind == "upscale" && m.runner == "realesrgan")).collect()
}

pub fn model_ready(m: &Model) -> bool {
    if m.runner == "realesrgan" {
        // Its weights come with the program: ready when that is, and its weights are the ones the hub pins.
        return m.sha256 == RE_WEIGHTS.1;
    }
    m.files.iter().all(|(_, url, sha, bytes)| checked(&model_path(sha, url), *bytes))
}

/// The model this computer uses for a kind: one already here first, else the hub's default that fits, else the biggest that fits.
pub fn pick(catalog: &Value, kind: &str, vram_mb: u64) -> Option<Model> {
    let fits: Vec<Model> = models(catalog).into_iter().filter(|m| m.kind == kind && m.min_vram_mb <= vram_mb).collect();
    fits.iter().find(|m| model_ready(m)).or_else(|| fits.iter().find(|m| m.default)).or_else(|| fits.iter().max_by_key(|m| m.min_vram_mb)).cloned()
}

/// Bytes still to download for a kind: its program and its model files.
pub fn missing_bytes(b: &Build, m: &Model) -> u64 {
    let program = if runner_exe(b).is_some() { 0 } else { b.files.iter().map(|p| p.bytes).sum() };
    program + m.files.iter().filter(|(_, url, sha, bytes)| !checked(&model_path(sha, url), *bytes)).map(|f| f.3).sum::<u64>()
}

/// Everything the window shows for one kind under "What I squeeze".
pub fn kind_view(catalog: &Value, kind: &str, label: &str, hub_open: bool, backend: &str, vram_mb: u64) -> Value {
    let base = json!({"name": kind, "label": label});
    let mut v = base;
    let build = match build_for(kind, backend) { Ok(b) => b, Err(why) => { v["why"] = json!(why); return v; } };
    let all: Vec<Model> = models(catalog).into_iter().filter(|m| m.kind == kind).collect();
    if all.is_empty() { v["why"] = json!(if catalog.is_null() { "Checking with the Squeeze…" } else { "Coming later" }); return v; }
    let Some(model) = pick(catalog, kind, vram_mb) else {
        let need = all.iter().map(|m| m.min_vram_mb).min().unwrap_or(0);
        v["why"] = json!(format!("Needs {} GB of graphics memory", need.div_ceil(1000)));
        return v;
    };
    let ready = runner_exe(build).is_some() && model_ready(&model);
    let total: u64 = build.files.iter().map(|p| p.bytes).sum::<u64>() + model.files.iter().map(|f| f.3).sum::<u64>();
    v["possible"] = json!(true);
    v["hub_open"] = json!(hub_open);
    v["model"] = json!(model.name);
    v["ready"] = json!(ready);
    v["missing"] = json!(missing_bytes(build, &model));
    v["total"] = json!(total);
    v["program"] = json!(build.label);
    v
}

/// What the engine tells the hub: the kinds it can run now, and the digests of the models it has.
/// What this computer can take now, and whether a kind waits because the computer's memory is nearly full.
pub fn offer(catalog: &Value, want: &[&str], backend: &str, vram_mb: u64) -> (Vec<String>, Vec<Value>, bool) {
    let (mut accepts, mut digests, mut short) = (Vec::new(), Vec::new(), false);
    let free = free_memory_mb();
    for kind in want {
        let Ok(build) = build_for(kind, backend) else { continue };
        if runner_exe(build).is_none() { continue; }
        let mut any = false;
        for m in models(catalog).into_iter().filter(|m| &m.kind == kind && m.min_vram_mb <= vram_mb && model_ready(m)) {
            // The runner holds the weights in the computer's memory while the card works through them part by part.
            if free.map(|f| f < memory_need_mb(&m, build)).unwrap_or(false) { short = true; continue; }
            digests.push(json!({"name": format!("member:{}", m.id), "digest": m.sha256}));
            any = true;
        }
        if any { accepts.push(format!("member.{kind}")); }
    }
    (accepts, digests, short)
}

/// Memory a job needs free: the model's weights sit in the computer's memory while the card works through them.
/// Measured on Windows with Z-Image Turbo (6.7 GB of files): the Vulkan runner peaked at 4.9 GB; the CUDA runner
/// pins all of the weights, so it failed with 4.5 GB free and ran with 6.7 GB free.
fn memory_need_mb(m: &Model, build: &Build) -> u64 {
    let files = m.files.iter().map(|f| f.3).sum::<u64>() / 1_000_000;
    if m.kind == "upscale" { 1500 } else if build.name.ends_with("-cuda") { files + 1000 } else { files * 3 / 4 + 600 }
}

/// Memory the computer can still hand out, in MB. Windows: the commit limit left (RAM plus page file), which is what
/// runs out first. Linux: MemAvailable plus free swap. None where it can't tell (macOS), and the job just runs.
fn free_memory_mb() -> Option<u64> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) == 0 { return None; }
        return Some(status.ullAvailPageFile / 1_048_576);
    }
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb = |key: &str| text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok());
        return Some((kb("MemAvailable:")? + kb("SwapFree:").unwrap_or(0)) / 1024);
    }
    #[allow(unreachable_code)]
    None
}

// ------------------------------------------------------------------ downloads

/// Downloads one pinned file, picking up a stopped download where it left off, and checks its SHA-256.
fn fetch(url: &str, to: &Path, sha: &str, bytes: u64, done_before: u64, total: u64, progress: &mut dyn FnMut(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    if let Some(dir) = to.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    let part = to.with_extension("part");
    let mut hasher = Sha256::new();
    let mut have = 0u64;
    if let Ok(mut f) = std::fs::File::open(&part) {
        let mut buf = vec![0u8; 1 << 20];
        loop { let n = f.read(&mut buf).map_err(|e| e.to_string())?; if n == 0 { break; } hasher.update(&buf[..n]); have += n as u64; }
    }
    if have > bytes { have = 0; hasher = Sha256::new(); let _ = std::fs::remove_file(&part); }
    if have < bytes {
        let mut request = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(120))
            .user_agent(concat!("TheSqueeze/", env!("CARGO_PKG_VERSION"))).build().get(url);
        if have > 0 { request = request.set("range", &format!("bytes={have}-")); }
        let response = request.call().map_err(|e| format!("download failed ({})", match e { ureq::Error::Status(c, _) => c.to_string(), _ => "no connection".into() }))?;
        if have > 0 && response.status() != 206 { have = 0; hasher = Sha256::new(); }
        let mut file = std::fs::OpenOptions::new().create(true).write(true).append(have > 0).truncate(have == 0).open(&part).map_err(|e| e.to_string())?;
        let mut reader = response.into_reader().take(bytes - have);
        let mut buf = vec![0u8; 1 << 16];
        let mut last = Instant::now();
        loop {
            if cancel.load(Ordering::Relaxed) { return Err("cancelled".into()); }
            let n = reader.read(&mut buf).map_err(|_| "the download stopped. Try again to pick up where it left off".to_string())?;
            if n == 0 { break; }
            file.write_all(&buf[..n]).map_err(|e| if e.kind() == std::io::ErrorKind::StorageFull { "the disk is full".into() } else { e.to_string() })?;
            hasher.update(&buf[..n]);
            have += n as u64;
            if last.elapsed() > Duration::from_millis(400) { progress(done_before + have, total); last = Instant::now(); }
        }
        file.flush().map_err(|e| e.to_string())?;
    }
    let got = hex(&hasher.finalize());
    if have != bytes || got != sha {
        let _ = std::fs::remove_file(&part);
        return Err("a download didn't match its pinned checksum, so it was deleted".into());
    }
    std::fs::rename(&part, to).map_err(|e| e.to_string())?;
    progress(done_before + bytes, total);
    Ok(())
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

fn sha256_file(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop { let n = f.read(&mut buf).ok()?; if n == 0 { break; } h.update(&buf[..n]); }
    Some(hex(&h.finalize()))
}

/// Unpacks a checked zip. Paths that would land outside the folder are refused; programs keep (or get) their run bit.
fn unzip(zip_path: &Path, into: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { return Err("a download held an unsafe path".into()) };
        let out = into.join(rel);
        if entry.is_dir() { std::fs::create_dir_all(&out).map_err(|e| e.to_string())?; continue; }
        if let Some(dir) = out.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
        // Mac and Linux builds can link a library name to its versioned file; only links that stay beside it.
        #[cfg(unix)]
        if entry.unix_mode().map(|m| m & 0o170000 == 0o120000).unwrap_or(false) {
            let mut target = String::new();
            std::io::Read::read_to_string(&mut entry, &mut target).map_err(|e| e.to_string())?;
            if target.contains('/') || target.contains('\\') || target.starts_with('.') { return Err("a download held an unsafe link".into()); }
            let _ = std::fs::remove_file(&out);
            std::os::unix::fs::symlink(&target, &out).map_err(|e| e.to_string())?;
            continue;
        }
        let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let name = out.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let mode = entry.unix_mode().unwrap_or(0o644) | if name.starts_with("sd-") || name.starts_with("realesrgan") || name.ends_with(".dylib") || name.contains(".so") { 0o755 } else { 0 };
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o777));
        }
    }
    Ok(())
}

/// Download, check and unpack what a kind needs. Called from the window, off its main thread.
pub fn install(kind: &str, catalog: &Value, backend: &str, vram_mb: u64, progress: &mut dyn FnMut(u64, u64), cancel: &AtomicBool) -> Result<String, String> {
    let build = build_for(kind, backend).map_err(String::from)?;
    let model = pick(catalog, kind, vram_mb).ok_or("No model fits this card")?;
    let total = missing_bytes(build, &model);
    let mut done = 0u64;
    if runner_exe(build).is_none() {
        let dir = runner_dir(build);
        let staging = dir.with_extension("new");
        let _ = std::fs::remove_dir_all(&staging);
        for pin in build.files {
            let zip_path = data_dir().join("downloads").join(format!("{}.zip", &pin.sha256[..16]));
            // A zip left from an interrupted install is used only if it still matches its pin.
            if !(zip_path.exists() && sha256_file(&zip_path).as_deref() == Some(pin.sha256)) {
                let _ = std::fs::remove_file(&zip_path);
                fetch(pin.url, &zip_path, pin.sha256, pin.bytes, done, total, progress, cancel)?;
            }
            done += pin.bytes;
            unzip(&zip_path, &staging)?;
            let _ = std::fs::remove_file(&zip_path);
        }
        // The upscaler's weights come in its download: they must be the ones the hub pins.
        if kind == "upscale" && find_file(&staging, "realesrgan-x4plus.bin").and_then(|p| sha256_file(&p)).as_deref() != Some(RE_WEIGHTS.1) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err("the upscaler's weights didn't match, so it was removed".into());
        }
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&staging, &dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(".ok"), b"1").map_err(|e| e.to_string())?;
    }
    for (_, url, sha, bytes) in &model.files {
        let path = model_path(sha, url);
        if checked(&path, *bytes) { continue; }
        fetch(url, &path, sha, *bytes, done, total, progress, cancel)?;
        std::fs::write(path.with_extension("ok"), bytes.to_string()).map_err(|e| e.to_string())?;
        done += bytes;
    }
    Ok(model.name)
}

/// Frees the disk: the kind's program and every model file of that kind (files another kind still needs stay).
pub fn remove(kind: &str, catalog: &Value, backend: &str) {
    if let Ok(build) = build_for(kind, backend) { let _ = std::fs::remove_dir_all(runner_dir(build)); }
    let all = models(catalog);
    let keep: Vec<&String> = all.iter().filter(|m| m.kind != kind).flat_map(|m| m.files.iter().map(|f| &f.2)).collect();
    for m in all.iter().filter(|m| m.kind == kind) {
        for (_, url, sha, _) in &m.files {
            if keep.contains(&sha) { continue; }
            let path = model_path(sha, url);
            for p in [path.clone(), path.with_extension("ok"), path.with_extension("part")] { let _ = std::fs::remove_file(p); }
        }
    }
}

/// The hub's catalog, kept on disk so the window can show sizes before the hub answers.
pub fn catalog(hub: &Hub) -> Value {
    let path = data_dir().join("catalog.json");
    match agent(20).get(&format!("{}/v1/runner/catalog", hub.url)).set("authorization", &format!("Bearer {}", hub.token)).call()
        .ok().and_then(|r| r.into_json::<Value>().ok()) {
        Some(v) if v["models"].is_array() => {
            let _ = std::fs::create_dir_all(data_dir());
            let _ = std::fs::write(&path, v.to_string());
            v
        }
        _ => cached_catalog(),
    }
}

pub fn cached_catalog() -> Value {
    std::fs::read(data_dir().join("catalog.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

// ------------------------------------------------------------------ running one job

/// Keeps a program started for a job tied to this process: if the engine stops, so does it.
#[cfg(windows)]
fn tie_to_me(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::*;
    static JOB: OnceLock<isize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() { return 0; }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _,
                                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
        job as isize
    });
    if job != 0 { unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _); } }
}
#[cfg(not(windows))]
fn tie_to_me(_child: &std::process::Child) {}

/// The pid of the program running a job, so the engine can end it when the window closes.
pub static RUNNING: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

/// Runs a program at low priority with no window, ending it if it runs past the limit. Returns its last words on failure.
fn run_quiet(exe: &Path, args: &[String], cwd: &Path, limit: Duration) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = { use std::os::windows::process::CommandExt; let mut c = Command::new(exe); c.creation_flags(0x0800_0000 | 0x0000_4000); c };
    #[cfg(not(windows))]
    let mut command = { let mut c = Command::new("nice"); c.arg("-n").arg("10").arg(exe); c };
    command.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| format!("could not start the runner ({e})"))?;
    tie_to_me(&child);
    *RUNNING.lock().unwrap() = Some(child.id());
    let mut stderr = child.stderr.take();
    let tail = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(s) = stderr.as_mut() { let _ = s.read_to_string(&mut text); }
        text
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() > limit => { let _ = child.kill(); let _ = child.wait(); break None; }
            Ok(None) => std::thread::sleep(Duration::from_millis(250)),
            Err(_) => break None,
        }
    };
    *RUNNING.lock().unwrap() = None;
    let text = tail.join().unwrap_or_default();
    match status {
        Some(s) if s.success() => Ok(()),
        None => Err("the runner took too long and was stopped".into()),
        Some(_) => {
            // Only the error lines, never the prompt: they're short and say what went wrong (out of memory, say).
            // The member sees this, so it says what happened in plain words; the runner's own lines stay here.
            let lower = text.to_lowercase();
            Err(if lower.contains("cudamalloc failed") || lower.contains("out of memory") || lower.contains("outofdevicememory") || lower.contains("failed to allocate") {
                "the juicer's computer ran out of memory for this picture".into()
            } else { "the picture couldn't be made on the juicer's computer".into() })
        }
    }
}

/// Graphics memory for a member job: the archive's Ollama models step aside (they load again on the next archive job).
pub(crate) fn free_vram(ollama: &str, archive_models: &[String]) {
    let Ok(ps) = agent(5).get(&format!("{ollama}/api/ps")).call() else { return };
    let loaded: Value = ps.into_json().unwrap_or_default();
    for m in loaded["models"].as_array().cloned().unwrap_or_default() {
        let name = m["name"].as_str().unwrap_or("");
        if archive_models.iter().any(|a| a == name) {
            let _ = agent(30).post(&format!("{ollama}/api/generate")).send_json(json!({"model": name, "keep_alive": 0}));
        }
    }
}

fn clamp_side(v: Option<u64>, default: u64, max: u64) -> u64 { (v.unwrap_or(default).clamp(256, max.max(256)) / 16) * 16 }

/// Runs one member job and uploads its file. The output map holds no prompt and no picture, only that it worked.
pub fn run_job(hub: &Hub, job: &Value, catalog: &Value, backend: &str, ollama: &str, archive_models: &[String]) -> Result<Value, String> {
    let id = job["id"].as_str().ok_or("missing job id")?;
    let input = &job["input"];
    let kind = input["kind"].as_str().ok_or("missing kind")?;
    let sha = input["model"]["sha256"].as_str().ok_or("missing model")?;
    let model = models(catalog).into_iter().find(|m| m.sha256 == sha && m.kind == kind).ok_or("model not on this computer")?;
    if !model_ready(&model) { return Err("model not on this computer".into()); }
    let build = build_for(kind, backend).map_err(String::from)?;
    let exe = runner_exe(build).ok_or("runner not on this computer")?;
    let p = &input["params"];
    let r = &model.recipe;
    let work = std::env::temp_dir().join(format!("squeeze-{}", id[..id.len().min(24)].replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "")));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let cleanup = Cleanup(work.clone());
    free_vram(ollama, archive_models);
    let (file, content_type) = match kind {
        "image" => {
            let prompt = input["prompt"].as_str().filter(|s| !s.trim().is_empty()).ok_or("missing prompt")?;
            let file_of = |role: &str| model.files.iter().find(|f| f.0 == role).map(|f| model_path(&f.2, &f.1).display().to_string());
            let max = r["max_side"].as_u64().unwrap_or(1536).min(2048);
            let steps = p["steps"].as_u64().unwrap_or(r["steps"].as_u64().unwrap_or(8)).clamp(1, r["steps"].as_u64().unwrap_or(8) * 3);
            let seed = p["seed"].as_u64().map(|s| s as i64).unwrap_or(-1);
            let mut args: Vec<String> = vec![
                "--diffusion-model".into(), file_of("diffusion").ok_or("model files missing")?,
                "-p".into(), prompt.chars().take(2000).collect(),
                "--cfg-scale".into(), format!("{}", r["cfg"].as_f64().unwrap_or(1.0)),
                "--steps".into(), steps.to_string(),
                "-W".into(), clamp_side(p["width"].as_u64(), r["width"].as_u64().unwrap_or(1024), max).to_string(),
                "-H".into(), clamp_side(p["height"].as_u64(), r["height"].as_u64().unwrap_or(1024), max).to_string(),
                "-s".into(), seed.to_string(),
                // Weights wait in RAM and move to the card part by part: fits 6 GB cards and leaves room for the desktop.
                // Memory-mapped, so the weights don't count against the computer's own memory budget.
                "--offload-to-cpu".into(), "--mmap".into(), "--attn-type".into(), "off,diffusion=flash".into(), "--vae-tiling".into(),
                "-o".into(), "out.png".into(),
            ];
            if let Some(llm) = file_of("llm") { args.extend(["--llm".into(), llm]); }
            if let Some(vae) = file_of("vae") { args.extend(["--vae".into(), vae]); }
            if let Some(s) = r["sampler"].as_str().filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c))) { args.extend(["--sampling-method".into(), s.into()]); }
            if let Some(neg) = p["negative"].as_str().filter(|n| !n.trim().is_empty()) { args.extend(["-n".into(), neg.chars().take(500).collect()]); }
            run_quiet(&exe, &args, &work, Duration::from_secs(20 * 60))?;
            (work.join("out.png"), "image/png")
        }
        "upscale" => {
            // The picture this upscale starts from: an image the Squeeze made, fetched while this computer holds the job.
            let bytes = hub_bytes(hub, &format!("/v1/jobs/{id}/input"), 40_000_000).map_err(|e| hub_error(&e))?;
            let ext = if bytes.starts_with(b"\x89PNG") { "png" } else if bytes.starts_with(&[0xff, 0xd8]) { "jpg" }
                      else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" { "webp" } else { return Err("the picture isn't PNG, JPEG or WebP".into()) };
            let src = work.join(format!("in.{ext}"));
            std::fs::write(&src, &bytes).map_err(|e| e.to_string())?;
            let format = match p["format"].as_str() { Some("png") => "png", Some("webp") => "webp", _ => "jpg" };
            let out = work.join(format!("out.{format}"));
            let weights = runner_dir(build);
            let models_dir = find_file(&weights, "realesrgan-x4plus.param").and_then(|p| p.parent().map(Path::to_path_buf)).ok_or("upscaler weights missing")?;
            let args: Vec<String> = vec!["-i".into(), src.display().to_string(), "-o".into(), out.display().to_string(),
                "-n".into(), r["model"].as_str().filter(|m| *m == "realesrgan-x4plus").unwrap_or("realesrgan-x4plus").into(),
                "-s".into(), "4".into(), "-m".into(), models_dir.display().to_string(), "-f".into(), format.into()];
            run_quiet(&exe, &args, exe.parent().unwrap_or(&work), Duration::from_secs(10 * 60))?;
            (out, match format { "png" => "image/png", "webp" => "image/webp", _ => "image/jpeg" })
        }
        other => return Err(format!("unsupported member kind {other}")),
    };
    let bytes = std::fs::read(&file).map_err(|_| "the runner made no picture".to_string())?;
    if bytes.len() > 80_000_000 { return Err("the picture is too large to hand in".into()); }
    let upload = || super::with_lease(agent(300).put(&format!("{}/v1/jobs/{id}/file", hub.url)), job["lease_id"].as_str())
        .set("authorization", &format!("Bearer {}", hub.token)).set("content-type", content_type).send_bytes(&bytes);
    let mut sent = upload();
    // Minutes of work went into this picture, so a short network drop must not throw it away.
    for delay in [3, 15, 45] {
        if !sent.as_ref().is_err_and(super::retry_result) { break; }
        std::thread::sleep(Duration::from_secs(delay));
        sent = upload();
    }
    sent.map_err(|e| hub_error(&e))?;
    drop(cleanup);
    Ok(json!({"file": true, "bytes": bytes.len()}))
}

fn hub_bytes(hub: &Hub, path: &str, max: u64) -> Result<Vec<u8>, ureq::Error> {
    let response = agent(120).get(&format!("{}{}", hub.url, path)).set("authorization", &format!("Bearer {}", hub.token)).call()?;
    let mut bytes = Vec::new();
    response.into_reader().take(max).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The job's temporary folder goes when the job does, whether it worked or not.
/// Removes job folders left behind when the app was closed mid-job (a closed window ends the runner at once).
pub fn sweep() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with("squeeze-j") && e.path().is_dir() { let _ = std::fs::remove_dir_all(e.path()); }
    }
}

struct Cleanup(PathBuf);
impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// Ends a job's program (the window is closing, or Stop was pressed while the engine shuts down).
#[cfg_attr(windows, allow(dead_code))]
pub fn stop_running() {
    if let Some(pid) = RUNNING.lock().unwrap().take() {
        #[cfg(windows)]
        { let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).status(); }
        #[cfg(not(windows))]
        { let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).status(); }
    }
}
