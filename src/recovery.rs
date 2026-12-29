//! Per-install recovery. Credentials never travel in command-line arguments or activity logs.
use super::{config_path, load_config, Config, DEFAULT_HUB};
use serde_json::{json, Value};
use std::{fs, io::Write, time::Duration};

const STORAGE: &str = "Cannot save a private juicer key. Check your settings folder and try again.";
const RETRY: &str = "Unable to confirm the transfer. Retry here with the same recovery code.";
const INVALID: &str = "Check the recovery code. A used or replaced code cannot be reused.";

fn client() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .redirects(0)
        .try_proxy_from_env(false)
        .user_agent(concat!("TheSqueeze/", env!("CARGO_PKG_VERSION")))
        .build()
}
fn checked_hub(raw: &str) -> Result<&str, &'static str> {
    let hub = raw.trim_end_matches('/');
    if hub == DEFAULT_HUB
        || ["http://localhost:", "http://127.0.0.1:"].iter().any(|p| {
            hub.strip_prefix(p)
                .is_some_and(|port| port.parse::<u16>().is_ok())
        })
    {
        Ok(hub)
    } else {
        Err("Recovery requires the official Hub or a local test Hub.")
    }
}
fn normalize(raw: &str) -> Result<String, &'static str> {
    let code = raw.trim().to_ascii_uppercase();
    if !code
        .strip_prefix("SQZR-")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(INVALID);
    }
    Ok(code)
}
/// One My Crate step. The hub decides what this juicer may see or change.
pub fn pair(data: Value) -> Result<Value, &'static str> {
    let c = load_config().ok_or("Join the Hub on this device before opening My Crate.")?;
    let base = checked_hub(&c.hub)?;
    client().post(&format!("{base}/v1/pair"))
        .set("authorization", &format!("Bearer {}", c.token))
        .send_json(data).and_then(|r| r.into_json().map_err(Into::into))
        .map_err(|_| "Could not confirm this step. Check the code and run squeeze crate again.")
}

pub fn issue() -> Result<String, &'static str> {
    let c = load_config().ok_or("Join the Hub before creating a recovery code.")?;
    let base = checked_hub(&c.hub)?;
    let answer:Value=client().post(&format!("{base}/v1/recovery/issue"))
        .set("authorization",&format!("Bearer {}",c.token))
        .send_json(json!({})).and_then(|r|r.into_json().map_err(Into::into))
        .map_err(|_|"Code not confirmed. Keep your settings and try again before removing this installation.")?;
    normalize(answer["code"].as_str().unwrap_or_default())
}

pub fn restore(raw: &str, matching: bool) -> Result<String, &'static str> {
    let code = normalize(raw)?;
    let hub = std::env::var("SQUEEZE_HUB").unwrap_or_else(|_| DEFAULT_HUB.into());
    let base = checked_hub(&hub)?;
    let path = config_path();
    let dir = path.parent().ok_or(STORAGE)?;
    fs::create_dir_all(dir).map_err(|_| STORAGE)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("restore.lock"))
        .map_err(|_| STORAGE)?;
    lock.try_lock()
        .map_err(|_| "Another restore is in progress.")?;
    if path.try_exists().map_err(|_| STORAGE)? {
        return Err(
            "This computer already has juicer settings. Restore only on an unjoined installation.",
        );
    }
    // Stage the credential BEFORE consuming the code. After an interrupted response, probe
    // the same credential rather than stranding a successful transfer on the server.
    let pending = dir.join("restore.pending");
    let agent = client();
    let hw = super::detect_hardware();
    let mode = if hw.vram_mb > 0 { "both" } else { "cpu" };
    let mut confirmed = false;
    let config: Config = if pending.try_exists().map_err(|_| STORAGE)? {
        let c: Config = serde_json::from_slice(&fs::read(&pending).map_err(|_| STORAGE)?)
            .map_err(|_| STORAGE)?;
        if c.hub != base {
            return Err("Retry the pending restore with the same Hub.");
        }
        match agent
            .get(&format!("{base}/v1/me"))
            .set("authorization", &format!("Bearer {}", c.token))
            .call()
        {
            Ok(r) if r.status() == 200 => confirmed = true,
            Err(ureq::Error::Status(401, _)) => {}
            _ => return Err(RETRY),
        }
        c
    } else {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| STORAGE)?;
        let token = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let c = Config {
            hub: base.into(),
            token,
            mode: mode.into(),
            idle_minutes: 5,
            paused: true,
            pause_on_battery: true,
            pause_for_games: true,
            start_ollama: true,
            keep_activity_days: 7,
            answer_ask: true,
            squeeze_archive: true,
            squeeze_archive_match: matching,
            ..Default::default()
        };
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|_| STORAGE)?;
            opts.mode(0o600);
        }
        let mut file = opts.open(&pending).map_err(|_| STORAGE)?;
        let data = serde_json::to_vec_pretty(&c).map_err(|_| STORAGE)?;
        if file.write_all(&data).and_then(|_| file.sync_all()).is_err() {
            drop(file);
            let _ = fs::remove_file(&pending);
            return Err(STORAGE);
        }
        c
    };
    if !confirmed {
        let result = agent
            .post(&format!("{base}/v1/recovery/restore"))
            .send_json(
                json!({"code":code,"hardware":hw,"mode":config.mode,"new_token":config.token}),
            );
        match result {
            Ok(r) => {
                let response: Value = r.into_json().map_err(|_| RETRY)?;
                if response["token"].as_str() != Some(&config.token) {
                    return Err(RETRY);
                }
            }
            Err(ureq::Error::Status(400 | 403 | 401, _)) => return Err(INVALID),
            Err(ureq::Error::Status(429, _)) => {
                return Err("Too many attempts. Wait and retry here.")
            }
            _ => return Err(RETRY),
        }
    }
    // Never overwrite another installation that joined during the request.
    fs::hard_link(&pending, &path).map_err(|_| RETRY)?;
    let _ = fs::remove_file(&pending);
    Ok("Restored. The old key and code have expired. Create a new recovery code before moving again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_inputs() {
        assert!(normalize("SQZ-invite").is_err());
        assert!(normalize("sqzr-0123456789abcdef0123456789abcdef").is_ok());
        assert!(checked_hub("https://unrelated.invalid").is_err());
        assert!(checked_hub("http://localhost:80@other.invalid").is_err());
        assert!(checked_hub("http://127.0.0.1:18892").is_ok());
    }
}
