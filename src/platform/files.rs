//! Watches the Downloads folder. The thread sleeps inside Windows until something there changes its name.
use crate::core::downloads::{size, Watch};
use crate::live::{Hub, Toast};
use std::{os::windows::ffi::OsStringExt, path::PathBuf};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Storage::FileSystem::*,
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
    },
};

struct Folder(HANDLE);
impl Drop for Folder {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn downloads() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = std::ffi::OsString::from_wide(p.as_wide());
        CoTaskMemFree(Some(p.0 as _));
        Some(s.into())
    }
}

/// Runs until the folder can no longer be watched.
pub fn watch(h: &Hub) -> Option<()> {
    each(&downloads()?, |path, bytes| {
        h.lock().toast(Toast::File { path, size: size(bytes), more: 0 });
        h.ctx.request_repaint();
        true
    })
}

/// Calls `done` with every finished download and its size, until it answers false.
fn each(dir: &std::path::Path, mut done: impl FnMut(PathBuf, u64) -> bool) -> Option<()> {
    let path: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
    let folder = Folder(unsafe {
        CreateFileW(PCWSTR(path.as_ptr()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None).ok()?
    });
    let mut names = Watch::default();
    // Windows wants this on a 4-byte boundary.
    let mut buf = vec![0u32; 4096];
    loop {
        let mut n = 0;
        unsafe { ReadDirectoryChangesW(folder.0, buf.as_mut_ptr() as _, (buf.len() * 4) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME, Some(&mut n), None, None).ok()? };
        // Nothing means too much happened at once to list. Those few go unsaid.
        for (what, name) in entries(&buf, n as usize) {
            match what {
                FILE_ACTION_RENAMED_OLD_NAME => names.old_name(&name),
                FILE_ACTION_RENAMED_NEW_NAME if names.new_name(&name) => {
                    let path = dir.join(&name);
                    if let Some(m) = std::fs::metadata(&path).ok().filter(|m| m.is_file()) {
                        if !done(path, m.len()) {
                            return Some(());
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Read byte by byte: Windows starts every entry on a 4-byte boundary, but not everything that stands in
/// for Windows does.
fn entries(buf: &[u32], n: usize) -> Vec<(FILE_ACTION, String)> {
    let b: Vec<u8> = buf.iter().flat_map(|w| w.to_le_bytes()).take(n).collect();
    let word = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let mut out = vec![];
    let mut at = 0;
    // Each entry: offset of the next, what happened, length of the name in bytes, the name.
    while let (Some(next), Some(what), Some(len)) = (word(at), word(at + 4), word(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len) else { break };
        let name: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        out.push((FILE_ACTION(what as u32), String::from_utf16_lossy(&name)));
        if next == 0 {
            break;
        }
        at += next;
    }
    out
}

/// Opens the folder with the file picked out.
pub fn show(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    // Explorer reads its own command line, where only the path may be in quotes. A file name can't hold any.
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::mpsc, time::Duration};
    #[test]
    fn sees_every_download() {
        let d = std::env::temp_dir().join(format!("vom-tải-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (tx, rx) = mpsc::channel();
        let dir = d.clone();
        std::thread::spawn(move || super::each(&dir, |p, n| tx.send((p, n)).is_ok()));
        std::thread::sleep(Duration::from_millis(500));
        let mut missed = vec![];
        for i in 0..40 {
            let (part, name) = (d.join(format!("{i}.crdownload")), d.join(format!("bài {i}.zip")));
            fs::write(&part, vec![7; 1000 + i]).unwrap();
            fs::rename(&part, &name).unwrap();
            fs::write(d.join(format!("{i}.txt")), "x").unwrap();
            if rx.recv_timeout(Duration::from_secs(1)) != Ok((name, 1000 + i as u64)) {
                missed.push(i);
            }
        }
        assert!(missed.is_empty(), "{missed:?}");
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        fs::remove_dir_all(&d).unwrap();
    }
}
