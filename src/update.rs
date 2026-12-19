//! Launcher update check: the latest GitHub release, asked at most once a day in release builds only.

use serde_json::{Value, json};
use std::path::Path;

pub const LATEST_URL: &str = "https://api.github.com/repos/nicobm/th08-rs/releases/latest";
const STATE_FILE: &str = "update_check.json";
const DAY_SECS: u64 = 24 * 60 * 60;
// Test-only: a release JSON file read instead of the network, without the channel and the daily gate.
const JSON_ENV: &str = "TH08_UPDATE_JSON";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    // The release's page ("What is new").
    pub page: String,
    // This platform's asset, else the release page.
    pub download: String,
    // That asset's file name, as SHA256SUMS lists it.
    pub asset: Option<String>,
    // The release's SHA256SUMS asset.
    pub sums: Option<String>,
}

// SHA256SUMS (`<hex>  <name>` or `<hex> *<name>`): the lowercase checksum listed first for `asset`.
pub fn expected_sum(sums: &str, asset: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let line = line.trim_end_matches('\r');
        let (hex, rest) = line.split_at_checked(64)?;
        let name = rest.strip_prefix(' ')?;
        let name = name.strip_prefix(['*', ' '])?;
        (hex.bytes().all(|b| b.is_ascii_hexdigit()) && name == asset)
            .then(|| hex.to_ascii_lowercase())
    })
}

pub fn sum_matches(sums: &str, asset: &str, actual_hex: &str) -> bool {
    expected_sum(sums, asset).is_some_and(|e| e.eq_ignore_ascii_case(actual_hex))
}

pub fn release_build() -> bool {
    false
}

fn parse_version(v: &str) -> Option<semver::Version> {
    semver::Version::parse(v.trim().trim_start_matches('v')).ok()
}

// `latest` is newer than `running`; an unparsable version is never newer.
pub fn is_newer(latest: &str, running: &str) -> bool {
    match (parse_version(latest), parse_version(running)) {
        (Some(l), Some(r)) => l > r,
        _ => false,
    }
}

// The release a `releases/latest` reply describes, with this platform's download.
pub fn parse_release(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    parse_version(&version)?;
    let page = v["html_url"].as_str()?.to_string();
    let find = |want: &dyn Fn(&str) -> bool| {
        v["assets"].as_array().into_iter().flatten().find_map(|a| {
            let name = a["name"].as_str().filter(|n| want(n))?;
            Some((
                name.to_string(),
                a["browser_download_url"].as_str()?.to_string(),
            ))
        })
    };
    let asset = find(&|n| n.ends_with("-x86_64.AppImage"))
        .or_else(|| find(&|n| n.ends_with("-linux-appimage.AppImage")));
    let sums = find(&|n| n == "SHA256SUMS").map(|(_, url)| url);
    let (asset, download) = match asset {
        Some((name, url)) => (Some(name), url),
        None => (None, page.clone()),
    };
    Some(Release {
        version,
        page,
        download,
        asset,
        sums,
    })
}

pub fn due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|t| now < t || now - t >= DAY_SECS)
}

// The state file: when the last request was made and the reply it got (kept, so the row stays for the day).
struct State {
    checked: Option<u64>,
    reply: Option<String>,
}

fn read_state(dir: &Path) -> State {
    let v: Value = std::fs::read(dir.join(STATE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    State {
        checked: v["checked"].as_u64(),
        reply: v["reply"].as_str().map(String::from),
    }
}

fn write_state(dir: &Path, s: &State) {
    let v = json!({"checked": s.checked, "reply": s.reply});
    if let Err(e) = crate::platform::write_atomic(&dir.join(STATE_FILE), v.to_string().as_bytes()) {
        log::debug!("update check state: {e}");
    }
}

// Asks `fetch` when a day has passed since the last request (an attempt counts, failed or not), else uses the
// stored reply; Some when that release is newer than `running`.
pub fn check(
    dir: &Path,
    now: u64,
    running: &str,
    fetch: impl FnOnce() -> Option<String>,
) -> Option<Release> {
    let mut st = read_state(dir);
    if due(st.checked, now) {
        st.checked = Some(now);
        if let Some(r) = fetch() {
            st.reply = Some(r);
        }
        write_state(dir, &st);
    }
    let r = parse_release(st.reply.as_deref()?)?;
    is_newer(&r.version, running).then_some(r)
}

fn fetch_latest() -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .https_only(true)
        .build()
        .into();
    let r = agent
        .get(LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "th08-rs-update-check")
        .call();
    match r {
        Ok(mut resp) => resp.body_mut().read_to_string().ok(),
        Err(e) => {
            log::debug!("update check: {e}");
            None
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// The launcher's check: the test JSON when set, else the network in a release build; None when off or on any error.
pub fn run(config: Option<&Path>) -> Option<Release> {
    let running = env!("CARGO_PKG_VERSION");
    if let Some(p) = test_json(config) {
        let s = std::fs::read_to_string(p).ok()?;
        let r = parse_release(&s)?;
        return is_newer(&r.version, running).then_some(r);
    }
    if !release_build() {
        return None;
    }
    check(config?, now_secs(), running, fetch_latest)
}

fn test_json(_config: Option<&Path>) -> Option<std::ffi::OsString> {
    std::env::var_os(JSON_ENV)
}

// A tool or test run (hermetic settings) never asks, unless it sets the test JSON.
pub fn wanted(s: &crate::settings::Settings) -> bool {
    s.update_check && (!s.hermetic || std::env::var_os(JSON_ENV).is_some())
}

// Desktop launcher: the check on a thread of its own, the answer read by the screen when it is there.
pub struct Background(std::sync::Arc<std::sync::Mutex<Option<Release>>>);

impl Background {
    pub fn start(
        config: Option<std::path::PathBuf>,
        repaint: impl FnOnce() + Send + 'static,
    ) -> Self {
        let slot: std::sync::Arc<std::sync::Mutex<Option<Release>>> = std::sync::Arc::default();
        // The test JSON answers at once, so an offscreen render shows the row.
        if std::env::var_os(JSON_ENV).is_some() {
            *slot.lock().unwrap() = run(config.as_deref());
            return Self(slot);
        }
        let out = std::sync::Arc::clone(&slot);
        std::thread::spawn(move || {
            if let Some(r) = run(config.as_deref()) {
                *out.lock().unwrap() = Some(r);
                repaint();
            }
        });
        Self(slot)
    }

    pub fn get(&self) -> Option<Release> {
        self.0.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = r#"{
        "tag_name": "v0.2.0", "html_url": "https://github.com/nicobm/th08-rs/releases/tag/v0.2.0",
        "draft": false, "prerelease": false,
        "assets": [
            {"name": "th08-0.2.0-linux-appimage.AppImage", "browser_download_url": "https://x/legacy.AppImage"},
            {"name": "TH08-0.2.0-x86_64.AppImage", "browser_download_url": "https://x/a.AppImage"},
            {"name": "TH08-0.2.0-x86_64.AppImage.zsync", "browser_download_url": "https://x/a.zsync"},
            {"name": "SHA256SUMS", "browser_download_url": "https://x/SHA256SUMS"}
        ]
    }"#;

    #[test]
    fn versions() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "1.0.0-rc.1"));
        assert!(!is_newer("0.1.2", "0.1.2"));
        assert!(!is_newer("0.1.1", "0.1.2"));
        assert!(!is_newer("garbage", "0.1.2"));
        assert!(!is_newer("0.2.0", "0.1.2-5-gdeadbeef-dirty-x y"));
    }

    #[test]
    fn assets() {
        let rel = parse_release(REPLY).unwrap();
        assert_eq!(rel.version, "0.2.0");
        assert_eq!(rel.asset.as_deref(), Some("TH08-0.2.0-x86_64.AppImage"));
        assert_eq!(rel.download, "https://x/a.AppImage");
        assert_eq!(rel.sums.as_deref(), Some("https://x/SHA256SUMS"));
        assert!(rel.page.ends_with("/v0.2.0"));
        let legacy = REPLY.replace("TH08-0.2.0-x86_64.AppImage", "ignored");
        let rel = parse_release(&legacy).unwrap();
        assert_eq!(rel.download, "https://x/legacy.AppImage");
        assert_eq!(
            rel.asset.as_deref(),
            Some("th08-0.2.0-linux-appimage.AppImage")
        );
        let bare = r#"{"tag_name": "v0.2.0", "html_url": "https://p", "assets": []}"#;
        let b = parse_release(bare).unwrap();
        assert_eq!(
            (b.download.as_str(), b.asset, b.sums),
            ("https://p", None, None)
        );
        let pre = r#"{"tag_name": "v0.3.0", "html_url": "https://p", "prerelease": true}"#;
        assert_eq!(parse_release(pre), None);
        assert_eq!(parse_release("not json"), None);
    }

    #[test]
    fn daily_gate() {
        assert!(due(None, 0));
        assert!(!due(Some(1000), 1000 + DAY_SECS - 1));
        assert!(due(Some(1000), 1000 + DAY_SECS));
        assert!(due(Some(1000), 999));
    }

    #[test]
    fn check_asks_once_a_day() {
        let dir = std::env::temp_dir().join(format!("th08-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fetch = |reply: Option<&'static str>| {
            let calls = &calls;
            move || {
                calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                reply.map(String::from)
            }
        };
        let t0 = 1_800_000_000;
        // Offline: the attempt still counts for the day; nothing to show.
        assert_eq!(check(&dir, t0, "0.1.2", fetch(None)), None);
        assert_eq!(
            check(&dir, t0 + 60, "0.1.2", fetch(Some(REPLY))),
            None
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
        let next = t0 + DAY_SECS;
        let r = check(&dir, next, "0.1.2", fetch(Some(REPLY))).unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
        // The stored reply serves the rest of the day without a request.
        let again = check(&dir, next + 3600, "0.1.2", fetch(None));
        assert_eq!(again, Some(r));
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
        assert_eq!(
            check(&dir, next + 3600, "0.2.0", fetch(None)),
            None
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sums() {
        let (a, b) = ("a".repeat(64), "B".repeat(64));
        let appimage = "th08-0.2.0-x86_64.AppImage";
        let zsync = "th08-0.2.0-x86_64.AppImage.zsync";
        let text = format!(
            "{a}  {appimage}\r\n{b} *{zsync}\r\nnot a line\r\n{}  short.AppImage\r\n{a}  {zsync}\r\n",
            "c".repeat(63)
        );
        assert_eq!(expected_sum(&text, appimage), Some(a.clone()));
        // The first line for a name wins; the checksum comes back lowercase.
        assert_eq!(expected_sum(&text, zsync), Some("b".repeat(64)));
        assert_eq!(expected_sum(&text, "short.AppImage"), None);
        assert_eq!(expected_sum(&text, "th08-0.2.0-x86_64"), None);
        assert_eq!(expected_sum("", zsync), None);
        assert!(sum_matches(&text, zsync, &"b".repeat(64)));
        assert!(sum_matches(&text, zsync, &b));
        assert!(!sum_matches(&text, zsync, &a));
        assert!(!sum_matches(&text, "missing.AppImage", &a));
        let x = "\u{e9}".repeat(40);
        assert_eq!(expected_sum(&format!("{x}  {zsync}"), zsync), None);
    }
}
