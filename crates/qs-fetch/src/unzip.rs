//! Safe ZIP extraction: every entry must stay inside the target folder.

use std::fs::File;
use std::io;
use std::path::Path;

use crate::error::{FetchError, Result};

/// Unpack `zip_path` into `dest` (created if missing). The archive is checked
/// completely before anything is written: an entry with an absolute path,
/// a `..` component or a symlink makes the whole archive fail.
/// Returns the number of files written.
pub fn safe_unzip(zip_path: &Path, dest: &Path) -> Result<usize> {
    let file = File::open(zip_path).map_err(|e| FetchError::io(zip_path, e))?;
    let mut archive = zip::ZipArchive::new(file)?;

    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name_ok = entry.name().map(|n| raw_name_is_safe(&n)).unwrap_or(false);
        if !name_ok || entry.enclosed_name().is_none() || entry.is_symlink() {
            return Err(FetchError::UnsafeZipPath(entry_name(&entry)));
        }
    }

    std::fs::create_dir_all(dest).map_err(|e| FetchError::io(dest, e))?;
    let mut files = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let rel = entry
            .enclosed_name()
            .ok_or_else(|| FetchError::UnsafeZipPath(entry_name(&entry)))?;
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| FetchError::io(&out, e))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| FetchError::io(parent, e))?;
        }
        let mut w = File::create(&out).map_err(|e| FetchError::io(&out, e))?;
        io::copy(&mut entry, &mut w).map_err(|e| FetchError::io(&out, e))?;
        files += 1;
    }
    Ok(files)
}

fn entry_name<R: io::Read>(entry: &zip::read::ZipFile<'_, R>) -> String {
    entry
        .name()
        .map(|n| n.to_string())
        .unwrap_or_else(|_| "<unreadable name>".to_string())
}

/// The stored name must be relative and must not climb out: no leading `/`
/// or `\`, no drive letter, no `..` component.
fn raw_name_is_safe(name: &str) -> bool {
    let bytes = name.as_bytes();
    let absolute = name.starts_with('/')
        || name.starts_with('\\')
        || (bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic());
    !absolute && !name.split(['/', '\\']).any(|part| part == "..")
}

#[cfg(test)]
mod tests {
    use super::raw_name_is_safe;

    #[test]
    fn raw_names() {
        assert!(raw_name_is_safe("part/mesh.stl"));
        assert!(raw_name_is_safe("a..b/c.txt"));
        assert!(!raw_name_is_safe("/etc/passwd"));
        assert!(!raw_name_is_safe("\\server\\x"));
        assert!(!raw_name_is_safe("C:\\Windows\\x"));
        assert!(!raw_name_is_safe("a/../../b"));
        assert!(!raw_name_is_safe("a\\..\\b"));
    }
}
