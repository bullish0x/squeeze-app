//! Optional, operator-installed CPU OCR. JPEG and result stay on pipes.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) const KIND: &str = "ocr.rapid";
const MAX_JPEG: usize = 8_000_000;
const MAX_STDOUT: u64 = 128_000;
const MAX_TEXT: usize = 12_000;
const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

const MAX_SCRIPT: u64 = 1_000_000;
const MAX_RUNTIME_FILE: u64 = 64_000_000;
const MAX_VENV_CONFIG: u64 = 16_384;

#[derive(Clone, Deserialize, Serialize)]
struct Pin {
    path: PathBuf,
    sha256: String,
}

impl Pin {
    fn record(path: PathBuf, max_size: u64) -> Result<Self, String> {
        let sha256 = digest(&path, max_size).ok_or("Could not read a local Python runtime file")?;
        Ok(Self { path, sha256 })
    }

    fn matches(&self, max_size: u64) -> bool {
        digest(&self.path, max_size).is_some_and(|actual| actual == self.sha256)
    }
}

fn digest(path: &PathBuf, max_size: u64) -> Option<String> {
    if !path.is_absolute() { return None; }
    let file = path.metadata().ok()?;
    if !file.is_file() || file.len() > max_size { return None; }
    super::file_sha256(path)
}

#[derive(Clone, Deserialize, Serialize)]
struct Python {
    interpreter: Pin,
    runtime: Vec<Pin>,
}

impl Python {
    fn new(interpreter: Pin) -> Result<Self, String> {
        if !interpreter.matches(MAX_RUNTIME_FILE) {
            return Err("The Python interpreter does not match its SHA-256.".into());
        }
        let runtime = runtime_paths(&interpreter.path)?
            .into_iter().map(|path| Pin::record(path, MAX_RUNTIME_FILE))
            .collect::<Result<_, _>>()?;
        Ok(Self { interpreter, runtime })
    }

    fn ready(&self) -> bool {
        self.interpreter.matches(MAX_RUNTIME_FILE) &&
            runtime_paths(&self.interpreter.path).is_ok_and(|paths| {
                paths.len() == self.runtime.len() &&
                    paths.iter().zip(&self.runtime).all(|(path, pin)| *path == pin.path && pin.matches(MAX_RUNTIME_FILE))
            })
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|actual| actual.eq_ignore_ascii_case(extension))
}

fn runtime_paths(interpreter: &Path) -> Result<Vec<PathBuf>, String> {
    if cfg!(windows) && !has_extension(interpreter, "exe") {
        return Err("Choose the venv's python.exe. Batch files are unsupported.".into());
    }
    let config = interpreter.parent().and_then(Path::parent)
        .ok_or("Choose Python inside an isolated virtual environment.")?.join("pyvenv.cfg");
    if !config.metadata().ok().is_some_and(|m| m.is_file() && m.len() <= MAX_VENV_CONFIG) {
        return Err("Choose Python inside an isolated virtual environment.".into());
    }
    let contents = std::fs::read_to_string(&config).map_err(|_| "Could not read pyvenv.cfg.")?;
    let option = |key: &str| contents.lines().filter_map(|line| line.split_once('='))
        .find_map(|(name, value)| name.trim().eq_ignore_ascii_case(key).then_some(value.trim()));
    if option("include-system-site-packages") != Some("false") {
        return Err("The OCR virtual environment must exclude system site packages.".into());
    }
    let mut paths = vec![config];
    if cfg!(windows) {
        // CPython's Windows venv launcher starts the base executable from pyvenv.cfg.
        let home = option("home").map(PathBuf::from).filter(|path| path.is_absolute())
            .ok_or("The OCR venv must point to an absolute CPython 3.12 installation.")?;
        paths.push(home.join("python.exe"));
        paths.push(home.join("python312.dll"));
    }
    Ok(paths)
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Helper {
    #[serde(flatten)]
    script: Pin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    python: Option<Python>,
}

impl Helper {
    pub(crate) fn configured(args: &[String]) -> Result<Self, String> {
        let (script, python) = match args {
            [python, python_sha, script, script_sha] => {
                let script = Pin { path: PathBuf::from(script), sha256: script_sha.to_ascii_lowercase() };
                if !Self::python_supported() { return Err("CPU OCR is unavailable on this platform.".into()); }
                if !has_extension(&script.path, "py") || !script.matches(MAX_SCRIPT) {
                    return Err("The absolute Python helper script does not match its SHA-256.".into());
                }
                let python = Python::new(Pin {
                    path: PathBuf::from(python), sha256: python_sha.to_ascii_lowercase(),
                })?;
                (script, Some(python))
            }
            [legacy, sha] if Self::legacy_supported() => (
                Pin { path: PathBuf::from(legacy), sha256: sha.to_ascii_lowercase() }, None
            ),
            _ => return Err("Use squeeze rapid-ocr on ABSOLUTE_PYTHON SHA256 ABSOLUTE_SCRIPT SHA256.".into()),
        };
        Ok(Self { script, python })
    }

    fn python_supported() -> bool {
        cfg!(any(
            all(target_os = "windows", target_arch = "x86_64"),
            all(
                any(target_os = "linux", target_os = "macos"),
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        ))
    }

    fn legacy_supported() -> bool { cfg!(all(target_os = "linux", target_arch = "aarch64")) }

    pub(crate) fn ready(&self) -> bool {
        match &self.python {
            Some(python) => Self::python_supported() && has_extension(&self.script.path, "py") &&
                self.script.matches(MAX_SCRIPT) && python.ready(),
            None => Self::legacy_supported() &&
                self.script.path.symlink_metadata().ok().is_some_and(|m| m.is_file()) &&
                self.script.matches(MAX_SCRIPT),
        }
    }

    fn command(&self) -> Command {
        if let Some(python) = &self.python {
            let mut command = Command::new(&python.interpreter.path);
            command.args(["-I", "-B", "-X", "utf8"]).arg(&self.script.path);
            command
        } else {
            Command::new(&self.script.path)
        }
    }

    pub(crate) fn probe(&self) -> Result<(), String> {
        if !self.ready() { return Err("The CPU OCR helper or Python runtime does not match the configured pins.".into()); }
        let mut command = self.command();
        command.arg("--probe");
        let reply = invoke(command, Vec::new(), LOAD_TIMEOUT)?;
        if serde_json::from_slice::<Value>(&reply).ok().as_ref() == Some(&json!({"ready": true})) {
            Ok(())
        } else {
            Err("CPU OCR helper did not confirm its runtime and models".into())
        }
    }

    pub(crate) fn process(&self, job: &Value, hub: &super::Hub) -> Result<Value, String> {
        if !self.ready() { return Err("The CPU OCR helper is disabled or its pin changed".into()); }
        let media = media_id(job).ok_or("CPU OCR requires one JPEG media reference")?;
        let jpeg = hub.get_bytes(&format!("/v1/media/{media}")).map_err(|err| super::hub_error(&err))?;
        if jpeg.len() >= MAX_JPEG || !jpeg.starts_with(&[0xff, 0xd8]) || !jpeg.ends_with(&[0xff, 0xd9]) {
            return Err("Invalid or oversized CPU OCR JPEG".into());
        }
        let available = job["lease_seconds"].as_u64().unwrap_or(90).saturating_sub(15).clamp(1, 90);
        let result = invoke(self.command(), jpeg, Duration::from_secs(available))?;
        parse_output(&result)
    }
}

fn media_id(job: &Value) -> Option<&str> {
    if job["input"].as_object().is_none_or(|input| !input.is_empty()) { return None; }
    let [id] = job["media"].as_array()?.as_slice() else { return None };
    let id = id.as_str()?;
    (id.len() <= 100 && !id.is_empty() && id.bytes().all(|byte|
        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))).then_some(id)
}

fn parse_output(output: &[u8]) -> Result<Value, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Response { text: String }
    let report: Response = serde_json::from_slice(output).map_err(|_| "Invalid CPU OCR helper response")?;
    if report.text.chars().count() > MAX_TEXT {
        return Err("CPU OCR text exceeds the result limit".into());
    }
    Ok(json!({"text": report.text}))
}

fn invoke(mut command: Command, input: Vec<u8>, timeout: Duration) -> Result<Vec<u8>, String> {
    command.env_clear();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Some runtime DLLs require SystemRoot; keep the trusted OS location only.
        if let Some(system_root) = std::env::var_os("SystemRoot") { command.env("SystemRoot", system_root); }
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .env("OMP_NUM_THREADS", "1").env("OPENBLAS_NUM_THREADS", "1").env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|_| "Could not run the pinned CPU OCR helper")?;
    let mut stdin = child.stdin.take().expect("piped input");
    let stdout = child.stdout.take().expect("piped output");
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || { let _ = stdin.write_all(&input); });
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(MAX_STDOUT + 1).read_to_end(&mut bytes);
        let _ = send.send(read.map(|_| bytes));
    });
    let started = Instant::now();
    let attempt = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break receive.recv_timeout(timeout.saturating_sub(started.elapsed()))
                .map_err(|_| "CPU OCR response timed out")
                .and_then(|result| result.map_err(|_| "Could not read CPU OCR response"))
                .and_then(|bytes| if bytes.len() as u64 > MAX_STDOUT { Err("CPU OCR output exceeds the pipe limit") } else { Ok(bytes) }),
            Ok(Some(_)) | Err(_) => break Err("CPU OCR helper could not finish"),
            Ok(None) if started.elapsed() >= timeout => break Err("CPU OCR helper timed out"),
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    if attempt.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    attempt.map_err(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_ocr_uses_one_opaque_media_id_and_a_bounded_text_only_response() {
        assert_eq!(media_id(&json!({"input": {}, "media":["m_example-1"]})), Some("m_example-1"));
        for media in [json!([]), json!(["../private"]), json!(["one","two"])] {
            assert_eq!(media_id(&json!({"input": {}, "media":media})), None);
        }
        assert_eq!(media_id(&json!({"input": {"command":"anything"}, "media":["m_1"]})), None);
        assert_eq!(parse_output(br#"{"text":""}"#).unwrap(), json!({"text":""}));
        assert!(parse_output(br#"{"text":"","other":"field"}"#).is_err());
        assert!(parse_output(&serde_json::to_vec(&json!({"text":"a".repeat(MAX_TEXT + 1)})).unwrap()).is_err());
    }

    #[test]
    fn legacy_configuration_round_trips_and_keeps_its_arm64_gate() {
        let old = json!({"path":"helper", "sha256": "0123"});
        let helper: Helper = serde_json::from_value(old.clone()).unwrap();
        assert!(helper.python.is_none());
        assert!(!helper.ready());
        assert_eq!(serde_json::to_value(helper).unwrap(), old);
        assert_eq!(Helper::legacy_supported(), cfg!(all(target_os = "linux", target_arch = "aarch64")));
    }

    #[test]
    fn pinned_python_keeps_venv_entrypoint_paths_and_refuses_runtime_changes() {
        if !Helper::python_supported() { return; }
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("squeeze OCR test-{}-{time}", std::process::id()));
        let venv = root.join("ocr venv");
        let home = root.join("python install");
        let bin = venv.join(if cfg!(windows) { "Scripts" } else { "bin" });
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let executable = bin.join(if cfg!(windows) { "python.exe" } else { "python" });
        let script = root.join("helper file.py");
        let config = venv.join("pyvenv.cfg");
        std::fs::write(&executable, b"python launcher").unwrap();
        std::fs::write(&script, b"helper").unwrap();
        std::fs::write(&config, format!("home = {}\ninclude-system-site-packages = false\n", home.display())).unwrap();
        if cfg!(windows) {
            std::fs::write(home.join("python.exe"), b"base python").unwrap();
            std::fs::write(home.join("python312.dll"), b"base runtime").unwrap();
        }
        let paths = [
            executable.to_str().unwrap().into(),
            digest(&executable, MAX_RUNTIME_FILE).unwrap().to_uppercase(),
            script.to_str().unwrap().into(),
            digest(&script, MAX_SCRIPT).unwrap(),
        ];
        assert!(Helper::configured(&paths[..3]).is_err());
        let helper = Helper::configured(&paths).unwrap();
        assert!(helper.ready());
        let command = helper.command();
        assert_eq!(command.get_program(), executable);
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-I", "-B", "-X", "utf8", script.to_str().unwrap()]);
        std::fs::write(if cfg!(windows) { home.join("python312.dll") } else { config }, b"changed").unwrap();
        assert!(!helper.ready());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn cpu_ocr_child_supports_pipes_and_times_out() {
        let sh = Path::new("/bin/sh");
        let mut copy = Command::new(sh);
        copy.args(["-c", "cat"]);
        let result = invoke(copy, b"jpeg fixture".to_vec(), Duration::from_secs(2)).unwrap();
        assert_eq!(result, b"jpeg fixture");
        let started = Instant::now();
        let mut spin = Command::new(sh);
        spin.args(["-c", "while :; do :; done"]);
        assert!(invoke(spin, Vec::new(), Duration::from_millis(100)).is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
