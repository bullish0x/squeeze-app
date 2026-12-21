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

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Helper {
    pub(crate) path: PathBuf,
    pub(crate) sha256: String,
}

impl Helper {
    pub(crate) fn ready(&self) -> bool {
        cfg!(all(target_os = "linux", target_arch = "aarch64")) && self.matches_pin()
    }

    fn matches_pin(&self) -> bool {
        self.path.is_absolute()
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            && self.path.symlink_metadata().ok().is_some_and(|meta| meta.is_file() && meta.len() <= 1_000_000)
            && super::file_sha256(&self.path).is_some_and(|actual| actual == self.sha256)
    }

    pub(crate) fn probe(&self) -> Result<(), String> {
        if !self.ready() { return Err("CPU OCR needs a pinned executable helper on Linux ARM64".into()); }
        let reply = invoke(&self.path, &["--probe"], Vec::new(), LOAD_TIMEOUT)?;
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
        let result = invoke(&self.path, &[], jpeg, Duration::from_secs(available))?;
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

fn invoke(exe: &Path, args: &[&str], input: Vec<u8>, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut child = Command::new(exe).args(args).env_clear()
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

    #[cfg(unix)]
    #[test]
    fn cpu_ocr_child_supports_pipes_and_times_out() {
        let sh = Path::new("/bin/sh");
        let result = invoke(sh, &["-c", "cat"], b"jpeg fixture".to_vec(), Duration::from_secs(2)).unwrap();
        assert_eq!(result, b"jpeg fixture");
        let started = Instant::now();
        assert!(invoke(sh, &["-c", "while :; do :; done"], Vec::new(), Duration::from_millis(100)).is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
