//! Things the window asks the operating system to do: open web pages, open
//! folders and start QUICKSURFACE with a sample file.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub enum OsAction {
    OpenUrl(String),
    OpenFolder(PathBuf),
    LaunchQuickSurface { exe: PathBuf, file: Option<PathBuf> },
}

impl OsAction {
    pub fn run(&self) -> Result<(), String> {
        match self {
            OsAction::OpenUrl(url) => open::that_detached(url).map_err(|e| e.to_string()),
            OsAction::OpenFolder(dir) => {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                open::that_detached(dir).map_err(|e| e.to_string())
            }
            OsAction::LaunchQuickSurface { exe, file } => {
                let mut cmd = Command::new(exe);
                if let Some(f) = file {
                    cmd.arg(f);
                }
                cmd.spawn()
                    .map(|_| ())
                    .map_err(|e| format!("Could not start {}: {e}", exe.display()))
            }
        }
    }
}

/// Parse "ss", "mm:ss" or "h:mm:ss" into seconds.
pub fn parse_timestamp(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut total: u32 = 0;
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        let v: u32 = p.parse().ok()?;
        if i > 0 && v >= 60 {
            return None;
        }
        total = total.checked_mul(60)?.checked_add(v)?;
    }
    Some(total)
}

/// YouTube watch link, optionally starting at a timestamp.
pub fn youtube_url(id: &str, at: Option<&str>) -> String {
    match at.and_then(parse_timestamp) {
        Some(t) if t > 0 => format!("https://www.youtube.com/watch?v={id}&t={t}s"),
        _ => format!("https://www.youtube.com/watch?v={id}"),
    }
}

/// File extensions QUICKSURFACE opens, best first.
const OPENABLE: &[&str] = &[
    "qsf", "stl", "obj", "ply", "3mf", "step", "stp", "igs", "iges",
];

/// Pick the file in a sample folder that QUICKSURFACE should open.
pub fn pick_openable(folder: &Path) -> Option<PathBuf> {
    let mut files = Vec::new();
    collect_files(folder, 0, &mut files);
    files
        .into_iter()
        .filter_map(|f| {
            let ext = f.extension()?.to_str()?.to_ascii_lowercase();
            let rank = OPENABLE.iter().position(|e| *e == ext)?;
            Some((rank, f))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        .map(|(_, f)| f)
}

fn collect_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_files(&p, depth + 1, out);
        } else {
            out.push(p);
        }
    }
}

/// Look for a QUICKSURFACE install in the usual Windows places.
pub fn detect_quicksurface() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let roots = [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramFiles(x86)"),
        std::env::var_os("ProgramW6432"),
    ];
    roots
        .into_iter()
        .flatten()
        .filter_map(|root| find_exe_under(Path::new(&root)))
        .next()
}

/// Find `QUICKSURFACE*/…/*.exe` whose name mentions quicksurface, newest
/// folder name first.
pub fn find_exe_under(root: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.to_ascii_lowercase().contains("quicksurface"))
        })
        .collect();
    dirs.sort();
    dirs.reverse();
    for d in dirs {
        let mut files = Vec::new();
        collect_files(&d, 0, &mut files);
        files.sort();
        if let Some(exe) = files.into_iter().find(|f| {
            f.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase())
                .is_some_and(|n| n.ends_with(".exe") && n.contains("quicksurface"))
        }) {
            return Some(exe);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps() {
        assert_eq!(parse_timestamp("42"), Some(42));
        assert_eq!(parse_timestamp("01:42"), Some(102));
        assert_eq!(parse_timestamp("1:02:03"), Some(3723));
        assert_eq!(parse_timestamp(""), None);
        assert_eq!(parse_timestamp("1:75"), None);
        assert_eq!(parse_timestamp("a:b"), None);
        assert_eq!(parse_timestamp("1:2:3:4"), None);
    }

    #[test]
    fn youtube_links() {
        assert_eq!(
            youtube_url("abc", Some("01:42")),
            "https://www.youtube.com/watch?v=abc&t=102s"
        );
        assert_eq!(
            youtube_url("abc", None),
            "https://www.youtube.com/watch?v=abc"
        );
        assert_eq!(
            youtube_url("abc", Some("00:00")),
            "https://www.youtube.com/watch?v=abc"
        );
    }

    #[test]
    fn picks_mesh_over_other_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("readme.txt"), "").unwrap();
        std::fs::write(d.path().join("sub/part.STL"), "").unwrap();
        std::fs::write(d.path().join("ref.step"), "").unwrap();
        assert_eq!(pick_openable(d.path()), Some(d.path().join("sub/part.STL")));
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(pick_openable(empty.path()), None);
    }

    #[test]
    fn finds_newest_install() {
        let d = tempfile::tempdir().unwrap();
        for v in ["QUICKSURFACE 2025", "QUICKSURFACE 2027", "Other"] {
            std::fs::create_dir_all(d.path().join(v).join("bin")).unwrap();
            std::fs::write(d.path().join(v).join("bin/QuickSurface.exe"), "").unwrap();
        }
        let exe = find_exe_under(d.path()).unwrap();
        assert!(exe.to_string_lossy().contains("2027"));
    }
}
