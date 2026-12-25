//! In-app updates from GitHub releases, read the same way as the other SiR apps: `latest.yml` on the
//! newest release names the installer, its size and its SHA-512. The installer is downloaded to
//! %TEMP%, checked against that hash, and then run. Pre-releases (alpha / beta builds) count too.

use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;

pub const REPOSITORY: &str = "KaMiKaZeE1221/SiR-RGB-Commander";
const USER_AGENT: &str = concat!("SiR-RGB-Commander/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LatestYml { pub version: String, pub path: String, pub sha512: String, pub size: u64, pub release_date: String }

/// Reads electron-builder style `latest.yml`. Only the flat keys and the first `files` entry are used.
pub fn parse_latest_yml(text: &str) -> Option<LatestYml> {
    let mut l = LatestYml::default();
    let (mut file_url, mut file_sha) = (String::new(), String::new());
    for line in text.lines() {
        let nested = line.starts_with(' ') || line.starts_with('-');
        let trimmed = line.trim().trim_start_matches("- ").trim();
        let Some((key, value)) = trimmed.split_once(':') else { continue };
        let value = value.trim().trim_matches(['\'', '"']).to_owned();
        match (nested, key.trim()) {
            (false, "version") => l.version = value,
            (false, "path") => l.path = value,
            (false, "sha512") => l.sha512 = value,
            (false, "releaseDate") => l.release_date = value,
            (true, "url") if file_url.is_empty() => file_url = value,
            (true, "sha512") if file_sha.is_empty() => file_sha = value,
            (true, "size") if l.size == 0 => l.size = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    if l.path.is_empty() { l.path = file_url; }
    if l.sha512.is_empty() { l.sha512 = file_sha; }
    (!l.version.is_empty() && !l.path.is_empty() && !l.sha512.is_empty()).then_some(l)
}

/// True when `latest` is newer than `current`; a pre-release sorts before its release.
pub fn is_newer(current: &str, latest: &str) -> bool {
    let parse = |t: &str| semver::Version::parse(t.trim().trim_start_matches(['v', 'V'])).ok();
    matches!((parse(current), parse(latest)), (Some(c), Some(l)) if l > c)
}

/// "V1.0.0-alpha.11_Release" -> 1.0.0-alpha.11; tags that don't parse sort lowest.
pub fn tag_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.trim().trim_start_matches(['v', 'V']).trim_end_matches("_Release")).ok()
}

fn get(url: &str) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> { ureq::get(url).header("User-Agent", USER_AGENT).call() }

/// Checks the newest GitHub release (pre-releases included). Returns what the Settings page shows.
pub fn check() -> Result<Value, String> {
    let current = env!("CARGO_PKG_VERSION");
    // The newest release, pre-releases included (releases/latest skips them).
    // GitHub does not list releases in version order (it sorts "alpha.11_Release" below "alpha.6_Release"), so the
    // highest version among the tags is picked.
    let release = ureq::get(&format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=100"))
        .header("User-Agent", USER_AGENT).header("Accept", "application/vnd.github+json").call().ok()
        .and_then(|mut r| r.body_mut().read_json::<Value>().ok())
        .and_then(|v| v.as_array().and_then(|a| a.iter().filter(|r| r["draft"] != json!(true)).max_by_key(|r| tag_version(r["tag_name"].as_str().unwrap_or(""))).cloned()));
    let yml_url = release.as_ref()
        .and_then(|r| r["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == "latest.yml")).and_then(|x| x["browser_download_url"].as_str()).map(String::from))
        .unwrap_or_else(|| format!("https://github.com/{REPOSITORY}/releases/latest/download/latest.yml"));
    let text = match get(&yml_url) {
        Ok(mut r) => r.body_mut().read_to_string().map_err(|e| format!("Update check failed: {e}"))?,
        Err(ureq::Error::StatusCode(404)) => return Err("No release with a latest.yml was found yet.".into()),
        Err(e) => return Err(format!("Update check failed: {e}")),
    };
    let latest = parse_latest_yml(&text).ok_or("The latest release's latest.yml could not be read.")?;
    let base = yml_url.trim_end_matches("latest.yml").to_string();
    let release = release.unwrap_or(Value::Null);
    Ok(json!({
        "ok": true, "currentVersion": current, "latestVersion": latest.version, "updateAvailable": is_newer(current, &latest.version),
        "installerName": latest.path, "installerUrl": format!("{base}{}", latest.path), "sha512": latest.sha512, "size": latest.size, "releaseDate": latest.release_date,
        "releaseUrl": release["html_url"].as_str().map(String::from).unwrap_or(format!("https://github.com/{REPOSITORY}/releases")),
        "releaseTitle": release["name"].as_str().unwrap_or(""), "releaseNotes": release["body"].as_str().unwrap_or(""), "prerelease": release["prerelease"].as_bool().unwrap_or(false),
    }))
}

/// Downloads the installer named by a successful [`check`] and verifies its SHA-512.
/// `progress(done, total)` is called as bytes arrive.
pub fn download(status: &Value, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let name = status["installerName"].as_str().unwrap_or_default();
    let url = status["installerUrl"].as_str().unwrap_or_default();
    let expected = status["sha512"].as_str().unwrap_or_default();
    let size = status["size"].as_u64().unwrap_or(0);
    // Only a plain installer file name is accepted, never a path.
    if name.is_empty() || name.contains(['/', '\\', ':']) || !name.to_ascii_lowercase().ends_with(".exe") { return Err("The release names an invalid installer file.".into()); }
    if !url.starts_with(&format!("https://github.com/{REPOSITORY}/")) { return Err("The installer is not hosted on this app's GitHub releases.".into()); }
    let dir = std::env::temp_dir().join("SiR-RGB-Commander-Update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create the download folder: {e}"))?;
    let target = dir.join(name);
    let partial = dir.join(format!("{name}.part"));
    let resp = get(url).map_err(|e| format!("Download failed: {e}"))?;
    let mut reader = resp.into_body().into_reader();
    let mut file = File::create(&partial).map_err(|e| format!("Couldn't save the installer: {e}"))?;
    let mut hasher = Sha512::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut written = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Couldn't save the installer: {e}"))?;
        written += n as u64;
        progress(written, size);
    }
    drop(file);
    if (size > 0 && written != size) || base64(&hasher.finalize()) != expected {
        let _ = std::fs::remove_file(&partial);
        return Err("The downloaded installer didn't match the release's checksum, so it was deleted.".into());
    }
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&partial, &target).map_err(|e| format!("Couldn't save the installer: {e}"))?;
    Ok(target)
}

/// Starts the downloaded installer (Windows asks for administrator rights).
pub fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |t: &std::ffi::OsStr| t.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide("open".as_ref()), wide(path.as_os_str()));
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as isize > 32 { Ok(()) } else { Err(format!("Windows couldn't start the installer (code {}).", r as isize)) }
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_highest_tag() {
        assert!(tag_version("V1.0.0-alpha.11_Release") > tag_version("V1.0.0-alpha.6_Release"));
        assert!(tag_version("junk").is_none());
    }
    #[test]
    fn reads_latest_yml() {
        let t = "version: 1.0.0-alpha.1\nfiles:\n  - url: SiR-RGB-Commander-Setup-1.0.0-alpha.1.exe\n    sha512: abc==\n    size: 1234\npath: SiR-RGB-Commander-Setup-1.0.0-alpha.1.exe\nsha512: abc==\nreleaseDate: '2026-12-25T00:00:00.000Z'\n";
        let l = parse_latest_yml(t).unwrap();
        assert_eq!(l.version, "1.0.0-alpha.1"); assert_eq!(l.size, 1234); assert_eq!(l.sha512, "abc==");
    }
    #[test]
    fn versions() { assert!(is_newer("1.0.0-alpha.1", "1.0.0-alpha.2")); assert!(is_newer("1.0.0-alpha.2", "1.0.0")); assert!(!is_newer("1.0.0", "v1.0.0")); }
    #[test]
    fn hash() { assert_eq!(base64(&Sha512::digest(b"abc")), "3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw=="); }
}

#[cfg(test)]
mod live {
    // Network test against the published release: cargo test --release -- --ignored
    #[test]
    #[ignore]
    fn check_and_download_live_release() {
        let s = super::check().expect("check");
        println!("{}", serde_json::to_string_pretty(&s).unwrap());
        let mut last = 0;
        let p = super::download(&s, |d, _| last = d).expect("download");
        println!("downloaded {} bytes to {}", last, p.display());
        std::fs::remove_file(p).unwrap();
    }
}
