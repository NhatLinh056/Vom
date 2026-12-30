//! Tells a finished download from the other comings and goings in the Downloads folder.

/// Endings browsers and torrent programs give a file they are still writing. The file gets its real name
/// only when all of it is there. `.tmp` isn't among them: Office saves documents that way.
const PARTIAL: [&str; 7] = ["crdownload", "part", "partial", "opdownload", "download", "!qb", "!ut"];

fn partial(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| PARTIAL.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

#[derive(Default)]
pub struct Watch {
    from: Option<String>,
}

impl Watch {
    /// A file was called this until now.
    pub fn old_name(&mut self, name: &str) {
        self.from = Some(name.into());
    }
    /// And is called this from now on. True if that means it has finished downloading.
    pub fn new_name(&mut self, name: &str) -> bool {
        self.from.take().is_some_and(|f| partial(&f)) && !partial(name)
    }
}

pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    let (v, unit) = if b >= 1e9 { (b / 1_073_741_824.0, "GB") } else if b >= 1e6 { (b / 1_048_576.0, "MB") } else { ((b / 1024.0).ceil(), "KB") };
    if v < 10.0 && unit != "KB" { format!("{v:.1} {unit}").replace('.', ",") } else { format!("{v:.0} {unit}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_finished_downloads() {
        let mut w = Watch::default();
        let mut go = |a: &str, b: &str| { w.old_name(a); w.new_name(b) };
        assert!(go("Unconfirmed 1234.crdownload", "phim.mp4"));
        assert!(go("x8Ab.zip.part", "bộ ảnh.zip"));
        assert!(go("linux.iso.!qB", "linux.iso"));
        // Chrome's first steps, a document being saved, and someone renaming a file.
        assert!(!go("a1b2.tmp", "Unconfirmed 1234.crdownload"));
        assert!(!go("~WRD0001.tmp", "bài tập.docx"));
        assert!(!go("cũ.txt", "mới.txt"));
        assert!(!w.new_name("tự nhiên.zip"));
    }
    #[test]
    fn sizes() {
        assert_eq!([0, 1, 200_000, 2_500_000, 25_000_000, 4_800_000_000].map(size), ["0 KB", "1 KB", "196 KB", "2,4 MB", "24 MB", "4,5 GB"]);
    }
}
