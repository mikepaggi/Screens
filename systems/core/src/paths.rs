//! File discovery and relative paths shared by library readers.
use std::path::{Component as PathPart, Path, PathBuf};

/// Files directly in a directory, sorted by path. Missing folders are empty.
pub fn list_files(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>, std::io::Error> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(suffix))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// `path` from the root folder, going up with `../` when it is outside.
pub fn rel(root: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(root).map(Path::to_path_buf);
    inside
        .unwrap_or_else(|_| from_outside(root, path).unwrap_or_else(|| path.to_path_buf()))
        .to_string_lossy()
        .replace('\\', "/")
}

fn from_outside(root: &Path, path: &Path) -> Option<PathBuf> {
    let (root, path) = (tidy(root), tidy(path));
    let same = root.components().zip(path.components());
    let same = same.take_while(|(a, b)| a == b).count();
    // Nothing in common, such as another drive, can't be reached this way.
    if root.is_absolute() != path.is_absolute() || (same == 0 && root.is_absolute()) {
        return None;
    }
    let mut out = PathBuf::new();
    for part in root.components().skip(same) {
        if part == std::path::Component::ParentDir {
            return None;
        }
        out.push("..");
    }
    out.extend(path.components().skip(same));
    Some(out)
}

/// `a/b/../c` → `a/c`, so one file has one path however it is referred to.
pub fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            PathPart::CurDir => {}
            PathPart::ParentDir
                if matches!(out.components().next_back(), Some(PathPart::Normal(_))) =>
            {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out
}
