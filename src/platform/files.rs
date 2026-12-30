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
    let dir = downloads()?;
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
                        h.lock().toast(Toast::File { path, size: size(m.len()), more: 0 });
                        h.ctx.request_repaint();
                    }
                }
                _ => {}
            }
        }
    }
}

fn entries(buf: &[u32], n: usize) -> Vec<(FILE_ACTION, String)> {
    let mut out = vec![];
    let mut at = 0;
    // Each entry: offset of the next, what happened, length of the name in bytes, the name.
    while at + 12 <= n.min(buf.len() * 4) {
        let (next, what, len) = (buf[at / 4] as usize, buf[at / 4 + 1], buf[at / 4 + 2] as usize / 2);
        let name: Vec<u16> = buf[at / 4 + 3..].iter().flat_map(|w| [*w as u16, (*w >> 16) as u16]).take(len).collect();
        out.push((FILE_ACTION(what), String::from_utf16_lossy(&name)));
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
