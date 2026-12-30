//! Fetches new versions from the releases on GitHub and puts them where this one is.
use crate::live::Hub;
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}, time::Duration};

pub const PAGE: &str = "https://github.com/NhatLinh056/Vom/releases/latest";
/// A small file published with each release, laid out as in the API's answer. Reading it doesn't count towards
/// the 60 questions an hour that GitHub's API allows everyone behind one address together.
const LATEST: &str = match option_env!("VOM_UPDATE_LATEST") {
    Some(a) => a,
    None => "https://github.com/NhatLinh056/Vom/releases/latest/download/cap-nhat.json",
};
/// For a release without that file. These can be set while building to try updating against a server of one's own.
const API: &str = match option_env!("VOM_UPDATE_API") {
    Some(a) => a,
    None => "https://api.github.com/repos/NhatLinh056/Vom/releases/latest",
};
const FILES: &str = match option_env!("VOM_UPDATE_FILES") {
    Some(a) => a,
    None => "https://github.com/NhatLinh056/Vom/releases/download/",
};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// After a failure, such as no network yet.
const AGAIN: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Update {
    #[default]
    Unknown,
    Busy,
    Latest,
    /// This version is in place and runs from the next start on.
    Ready(String),
    Failed(String),
}

#[derive(PartialEq, Debug)]
struct Found {
    version: String,
    url: String,
    sha: String,
}

fn number(v: &str) -> Option<[u32; 3]> {
    let mut it = v.trim_start_matches('v').split('.').map(|x| x.parse().ok());
    let out = [it.next()??, it.next().unwrap_or(Some(0))?, it.next().unwrap_or(Some(0))?];
    it.next().is_none().then_some(out)
}

pub fn newer(a: &str, than: &str) -> bool {
    matches!((number(a), number(than)), (Some(a), Some(b)) if a > b)
}

/// What a release holds for this app, if it is newer. Something odd about it is an error, not a guess.
fn read(v: &serde_json::Value, now: &str) -> Result<Option<Found>, String> {
    let tag = v["tag_name"].as_str().ok_or("Trang phát hành trả về dữ liệu lạ.")?;
    if !newer(tag, now) {
        return Ok(None);
    }
    // The page goes up a moment before its files do.
    let Some(a) = v["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == "Vom.exe" && x["state"] != "starter")) else { return Ok(None) };
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(FILES)).ok_or("Bản mới nằm ở địa chỉ lạ nên không tải.")?;
    let sha = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64).ok_or("Bản mới thiếu mã kiểm tra nên không tải.")?;
    Ok(Some(Found { version: tag.trim_start_matches('v').into(), url: url.into(), sha: sha.to_lowercase() }))
}

fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut s = exe.as_os_str().to_owned();
    s.push(end);
    s.into()
}

/// Windows lets a running program be renamed but not overwritten, so the old one steps aside first.
fn swap(exe: &Path, new: &[u8], sha: &str) -> Result<(), String> {
    let sum: String = Sha256::digest(new).iter().map(|b| format!("{b:02x}")).collect();
    if sum != sha || !new.starts_with(b"MZ") {
        return Err("File tải về bị hỏng, lát nữa Vòm thử lại.".into());
    }
    let (fresh, old) = (beside(exe, ".new"), beside(exe, ".old"));
    let no = |_| format!("Không ghi được vào {}.", exe.parent().unwrap_or(exe).display());
    fs::write(&fresh, new).map_err(no)?;
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(no)?;
    fs::rename(&fresh, exe).map_err(|e| {
        let _ = fs::rename(&old, exe);
        no(e)
    })
}

fn once() -> Result<Option<String>, String> {
    let news = crate::net::json(LATEST).or_else(|_| crate::net::json(API))?;
    let Some(f) = read(&news, VERSION)? else { return Ok(None) };
    let exe = std::env::current_exe().map_err(|_| "Không rõ Vòm đang nằm ở đâu.")?;
    swap(&exe, &crate::net::file(&f.url)?, &f.sha)?;
    Ok(Some(f.version))
}

/// Looks for a new version now. Does nothing while already looking, or once one is in place.
pub fn check(h: &Hub) {
    {
        let mut l = h.lock();
        if matches!(l.update, Update::Busy | Update::Ready(_)) {
            return;
        }
        l.update = Update::Busy;
    }
    let r = once();
    h.set(|l| l.update = match r {
        Ok(Some(v)) => Update::Ready(v),
        Ok(None) => Update::Latest,
        Err(e) => Update::Failed(e),
    });
}

/// Looks a minute after starting and then a few times a day, as long as the person leaves it on.
pub fn watch(h: Hub) {
    clean();
    std::thread::sleep(Duration::from_secs(if cfg!(debug_assertions) || option_env!("VOM_UPDATE_API").is_some() { 3 } else { 60 }));
    loop {
        if h.lock().want_updates {
            check(&h);
        }
        let failed = matches!(h.lock().update, Update::Failed(_));
        std::thread::sleep(if failed { AGAIN } else { EVERY });
    }
}

/// What the last update left behind.
fn clean() {
    if let Ok(exe) = std::env::current_exe() {
        for end in [".old", ".new"] {
            // The old version may still be on its way out.
            for _ in 0..20 {
                match fs::remove_file(beside(&exe, end)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(500)),
                    _ => break,
                }
            }
        }
    }
}

/// Starts the new version, which then asks this one to save and close.
pub fn restart() -> bool {
    std::env::current_exe().is_ok_and(|me| {
        // After the swap this process may still be known by its new name, "….old".
        let s = me.to_string_lossy();
        let me = s.strip_suffix(".old").map_or(me.clone(), PathBuf::from);
        std::process::Command::new(me).spawn().is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn versions() {
        assert!(newer("v1.10.0", "1.9.3") && newer("1.7", "1.6.9") && newer("2", "1.99.99"));
        for (a, b) in [("1.6.0", "1.6.0"), ("1.5", "1.6"), ("nightly", "1.0"), ("1.7-beta", "1.6"), ("1.2.3.4", "1.0")] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }
    #[test]
    fn releases() {
        let sha = "AB".repeat(32);
        let rel = |url: &str, digest: &str| json!({"tag_name": "v1.8.0", "assets": [{"name": "Vom-Setup.exe"}, {"name": "Vom.exe", "browser_download_url": url, "digest": digest}]});
        let good = format!("{FILES}v1.8.0/Vom.exe");
        let f = read(&rel(&good, &format!("sha256:{sha}")), "1.7.0").unwrap().unwrap();
        assert_eq!((f.version.as_str(), f.sha), ("1.8.0", sha.to_lowercase()));
        assert_eq!(read(&rel(&good, ""), "1.8.0"), Ok(None));
        assert!(read(&rel(&good, ""), "1.7.0").is_err());
        assert!(read(&rel("https://example.com/Vom.exe", &format!("sha256:{sha}")), "1.7.0").is_err());
        assert_eq!(read(&json!({"tag_name": "v9.0.0", "assets": []}), "1.7.0"), Ok(None));
        assert!(read(&json!({"message": "Not Found"}), "1.7.0").is_err());
    }
    #[test]
    fn swapping() {
        let d = std::env::temp_dir().join(format!("vom-swap-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let exe = d.join("Vom-1.7.exe");
        fs::write(&exe, "MZ cũ").unwrap();
        let sum = |b: &[u8]| Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert!(swap(&exe, b"MZ hong", &sum(b"MZ")).is_err() && swap(&exe, b"<html>", &sum(b"<html>")).is_err());
        assert_eq!(fs::read_to_string(&exe).unwrap(), "MZ cũ");
        // A leftover from the time before must not stop this one.
        fs::write(beside(&exe, ".old"), "x").unwrap();
        swap(&exe, b"MZ new", &sum(b"MZ new")).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"MZ new");
        assert_eq!(fs::read_to_string(beside(&exe, ".old")).unwrap(), "MZ cũ");
        fs::remove_dir_all(&d).unwrap();
    }
}
