//! Is there a newer app? GitHub Releases are the official builds, so the app asks there first and falls back to
//! the hub's `/v1/app` when GitHub can't be reached. Used by the window (a banner) and by `squeeze run` in a
//! terminal (a printed line), about once a day each. It only reads a version number; it never downloads or runs
//! anything.

use serde_json::Value;

/// The official release page, where every version is published with its checksums.
pub(crate) const RELEASES_URL: &str = "https://github.com/bullish0x/squeeze-app/releases/latest";

pub(crate) struct Release {
    pub(crate) version: String,
    pub(crate) url: String,
    #[cfg_attr(not(feature = "window"), allow(dead_code))]
    pub(crate) notes: String,
}

/// True when `latest` is a higher version than `current`, compared number by number.
pub(crate) fn version_newer(latest: &str, current: &str) -> bool {
    let parts = |s: &str| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (l, c) = (parts(latest), parts(current));
    for i in 0..l.len().max(c.len()) {
        let (a, b) = (l.get(i).copied().unwrap_or(0), c.get(i).copied().unwrap_or(0));
        if a > b { return true; }
        if a < b { return false; }
    }
    false
}

fn clean(tag: &str) -> String { tag.trim().trim_start_matches(['v', 'V']).to_string() }

/// The release page link, only if it really is this repository's release page.
fn release_page(body: &Value) -> String {
    body["html_url"].as_str()
        .filter(|u| u.starts_with("https://github.com/bullish0x/squeeze-app/releases/"))
        .unwrap_or(RELEASES_URL).to_string()
}

/// The newest published version: GitHub's latest release, or the hub's answer if GitHub can't be reached.
pub(crate) fn latest(hub: &str) -> Option<Release> {
    let github = super::agent(20).get("https://api.github.com/repos/bullish0x/squeeze-app/releases/latest")
        .set("Accept", "application/vnd.github+json").call().ok()
        .and_then(|r| r.into_json::<Value>().ok());
    if let Some(body) = github {
        if let Some(tag) = body["tag_name"].as_str() {
            return Some(Release { version: clean(tag), url: release_page(&body), notes: body["body"].as_str().unwrap_or("").chars().take(6000).collect() });
        }
    }
    let hub = hub.trim_end_matches('/');
    let body = super::agent(15).get(&format!("{hub}/v1/app")).call().ok()?.into_json::<Value>().ok()?;
    Some(Release { version: clean(body["version"].as_str()?), url: RELEASES_URL.to_string(), notes: String::new() })
}

/// The newest release, when it is newer than this app.
pub(crate) fn newer(hub: &str) -> Option<Release> {
    latest(hub).filter(|r| version_newer(&r.version, env!("CARGO_PKG_VERSION")))
}

/// How to install the update on this computer.
pub(crate) fn how() -> &'static str {
    match std::env::consts::OS {
        "macos" | "linux" => "curl -fsSL https://gpu.tanggang.life/install.sh | sh",
        _ => "Download squeeze-windows.exe from the release page, then More info → Run anyway.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn newer_versions_compare_by_number() {
        assert!(version_newer("0.4.0", "0.3.0"));
        assert!(version_newer("0.10.0", "0.9.0"));
        assert!(!version_newer("0.3.0", "0.4.0"));
        assert!(!version_newer("0.4.0", "0.4.0"));
        assert!(version_newer("0.4.1", "0.4.0"));
    }

    #[test]
    fn tags_lose_their_v() {
        assert_eq!(clean("v0.4.1"), "0.4.1");
        assert_eq!(clean("0.4.1"), "0.4.1");
    }

    #[test]
    fn only_this_repository_is_linked() {
        let ok = json!({"html_url": "https://github.com/bullish0x/squeeze-app/releases/tag/v0.4.1"});
        assert_eq!(release_page(&ok), "https://github.com/bullish0x/squeeze-app/releases/tag/v0.4.1");
        let other = json!({"html_url": "https://example.com/releases/tag/v9"});
        assert_eq!(release_page(&other), RELEASES_URL);
        assert_eq!(release_page(&json!({})), RELEASES_URL);
    }
}
