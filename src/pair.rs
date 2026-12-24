//! The app's own Ollama. The copy a member already has running can't be told to run two jobs at once, or to stop keeping
//! old prompts in memory (up to 8 GB for each model). So archive jobs run on a second `ollama serve` that the app starts:
//! this computer only, on a free port, with the same model folder. It ends when juicing pauses or the app closes.
use super::{agent, ollama_binary, Config};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Pair { url: String, jobs: usize, child: Child, #[cfg(windows)] _job: Job }
static PAIR: Mutex<Option<Pair>> = Mutex::new(None);

/// The address of the app's own Ollama while it runs.
pub fn url() -> Option<String> { PAIR.lock().unwrap().as_ref().map(|p| p.url.clone()) }

/// Ends it and waits, so its graphics memory is free again.
pub fn stop() {
    if let Some(mut pair) = PAIR.lock().unwrap().take() {
        #[cfg(windows)]
        drop(pair._job);
        // Closing this pipe is what tells the shell in `command` to end Ollama.
        #[cfg(not(windows))]
        drop(pair.child.stdin.take());
        let _ = pair.child.wait();
    }
}

/// `ollama serve`, tied to this app: it must end however the app ends.
#[cfg(windows)]
fn command(binary: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(binary);
    command.arg("serve").stdin(Stdio::null()).creation_flags(0x0800_0000); // CREATE_NO_WINDOW; the job object ends it.
    command
}
#[cfg(not(windows))]
fn command(binary: &Path) -> Command {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new("/bin/sh");
    // The app holds the other end of stdin. When it closes, `read` returns and the shell ends Ollama.
    command.arg("-c").arg(r#""$0" serve </dev/null & p=$!; read -r _; kill "$p"; wait "$p""#).arg(binary)
        .stdin(Stdio::piped()).process_group(0);
    command
}

/// Members who typed an Ollama address in Settings, or told the app not to start Ollama, keep their own copy only.
pub fn allowed(config: &Config) -> bool { config.start_ollama && config.ollama.trim().is_empty() }

/// Two at once also needs no limit on jobs per hour.
pub fn possible(config: &Config) -> bool { allowed(config) && config.max_jobs_per_hour == 0 }

/// False when it stopped answering, or when a model is partly out of the card's memory.
pub fn fits() -> bool {
    let Some(url) = url() else { return false };
    let Some(ps) = agent(5).get(&format!("{url}/api/ps")).call().ok().and_then(|r| r.into_json::<Value>().ok()) else { return false };
    on_card(&ps)
}
fn on_card(ps: &Value) -> bool {
    ps["models"].as_array().into_iter().flatten().all(|m| m["size_vram"].as_u64().unwrap_or(0) >= m["size"].as_u64().unwrap_or(0) / 100 * 99)
}

/// Still running? A copy that ended on its own is forgotten, and work goes back to the usual Ollama.
fn alive() -> bool {
    let mut pair = PAIR.lock().unwrap();
    if pair.as_mut().is_some_and(|p| !matches!(p.child.try_wait(), Ok(None))) { *pair = None; }
    pair.is_some()
}

fn tags(url: &str) -> Option<Vec<(String, String)>> {
    let tags: Value = agent(5).get(&format!("{url}/api/tags")).call().ok()?.into_json().ok()?;
    Some(tags["models"].as_array()?.iter().map(|m| (m["name"].as_str().unwrap_or("").into(), m["digest"].as_str().unwrap_or("").into())).collect())
}

/// Linux's Ollama service keeps its models in its own home, not the member's.
fn service_models(home: Option<&Path>, service: &Path) -> Option<PathBuf> {
    let has = |dir: &Path| std::fs::read_dir(dir.join("manifests")).is_ok();
    (!home.is_some_and(|h| has(&h.join(".ollama").join("models"))) && has(service)).then(|| service.to_path_buf())
}

/// Starts it for one or two `jobs` at a time, or does nothing. `models` are the archive models this computer has ready.
pub fn start(config: &Config, main: &str, models: &[Value], jobs: usize) -> bool {
    if alive() {
        if PAIR.lock().unwrap().as_ref().is_some_and(|p| p.jobs == jobs) { return true; }
        stop();
    }
    if !allowed(config) || models.is_empty() { return false; }
    let Some(binary) = ollama_binary() else { return false };
    let Ok(port) = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()) else { return false };
    let mut command = command(&binary);
    command.stdout(Stdio::null()).stderr(Stdio::null())
        .env("OLLAMA_HOST", format!("127.0.0.1:{port}")).env("OLLAMA_NUM_PARALLEL", jobs.to_string())
        .env("OLLAMA_KEEP_ALIVE", "5m")
        // Without this the engine keeps old prompts in ordinary memory, up to 8 GB for each model. Archive jobs never reuse them.
        .env("LLAMA_ARG_CACHE_RAM", "0")
        // The usual Ollama may be downloading into the same folder. Never tidy it up from here.
        .env("OLLAMA_NOPRUNE", "1");
    if cfg!(target_os = "linux") && std::env::var_os("OLLAMA_MODELS").is_none() {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if let Some(dir) = service_models(home.as_deref(), Path::new("/usr/share/ollama/.ollama/models")) { command.env("OLLAMA_MODELS", dir); }
    }
    // A Mac's models share memory with everything else on it, and Ollama would keep two loaded side by side.
    if cfg!(target_os = "macos") && super::total_ram_mb() < 32_000 { command.env("OLLAMA_MAX_LOADED_MODELS", "1"); }
    #[cfg(windows)]
    let Some(job) = Job::new() else { return false };
    let Ok(child) = command.spawn() else { return false };
    #[cfg(windows)]
    if !job.hold(&child) { let mut child = child; let _ = child.kill(); return false; }
    let url = format!("http://127.0.0.1:{port}");
    *PAIR.lock().unwrap() = Some(Pair { url: url.clone(), jobs, child, #[cfg(windows)] _job: job });
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(30) && alive() {
        if let Some(have) = tags(&url) {
            let all = models.iter().all(|m| have.iter().any(|(n, d)| m["name"].as_str() == Some(n) && m["digest"].as_str() == Some(d)));
            if !all { break; }
            // Both copies can't hold the models: give the card's memory back first.
            let names: Vec<String> = models.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect();
            super::runner::free_vram(main, &names);
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    stop();
    false
}

/// Windows: the copy is tied to this process, so it ends however the app ends.
#[cfg(windows)]
struct Job(isize);
#[cfg(windows)]
impl Job {
    fn new() -> Option<Job> {
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() { return None; }
            let held = Job(job as isize);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            (SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _, size) != 0).then_some(held)
        }
    }
    fn hold(&self, child: &Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        unsafe { windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.0 as _, child.as_raw_handle() as _) != 0 }
    }
}
#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) { unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0 as _); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_model_fully_on_the_card_keeps_two_at_once() {
        let ps = |vram: u64| serde_json::json!({"models": [{"size": 6_600_000_000u64, "size_vram": vram}]});
        assert!(on_card(&ps(6_600_000_000)));
        assert!(!on_card(&ps(5_900_000_000)));
        assert!(on_card(&serde_json::json!({"models": []})));
    }

    #[test]
    fn a_members_own_models_win_over_the_service_folder() {
        let root = std::env::temp_dir().join(format!("squeeze-pair-{}", std::process::id()));
        let (home, service) = (root.join("home"), root.join("service"));
        std::fs::create_dir_all(service.join("manifests")).unwrap();
        assert_eq!(service_models(Some(&home), &service), Some(service.clone()));
        std::fs::create_dir_all(home.join(".ollama/models/manifests")).unwrap();
        assert_eq!(service_models(Some(&home), &service), None);
        assert_eq!(service_models(None, &root.join("nothing")), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
