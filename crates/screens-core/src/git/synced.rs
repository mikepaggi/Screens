//! Whether a folder is kept in sync between computers by a service such as
//! iCloud Drive. Those copy a repository file by file, so its parts can come
//! from different computers, and git's files conflict even on one.

use std::path::{Path, PathBuf};

/// The service that syncs `root`, by name. Only looks at where the folder is
/// and what the services leave there, and asks none of them.
pub(super) fn service(root: &Path) -> Option<String> {
    let home = super::local::home()?;
    let one_drive = std::env::var_os("OneDrive").map(PathBuf::from);
    if one_drive.is_some_and(|d| root.starts_with(super::local::canonical(&d))) {
        return Some("OneDrive".into());
    }
    service_in(root, &home)
}

fn service_in(root: &Path, home: &Path) -> Option<String> {
    let icloud = home.join("Library/Mobile Documents");
    if root.starts_with(&icloud) {
        return Some("iCloud Drive".into());
    }
    // Where macOS keeps other services: `GoogleDrive-me@example.com`.
    if let Ok(path) = root.strip_prefix(home.join("Library/CloudStorage")) {
        let folder = path.components().next()?.as_os_str().to_string_lossy();
        let name = folder.split('-').next().unwrap_or(&folder);
        return Some(match name {
            "GoogleDrive" => "Google Drive".into(),
            name => name.to_owned(),
        });
    }
    // Desktop & Documents Folders in iCloud settings: iCloud Drive then lists
    // them, as links to where they are.
    for name in ["Desktop", "Documents"] {
        let folder = home.join(name);
        if root.starts_with(&folder)
            && (is_provided(&folder)
                || std::fs::canonicalize(icloud.join("com~apple~CloudDocs").join(name))
                    .is_ok_and(|f| f == folder))
        {
            return Some("iCloud Drive".into());
        }
    }
    // Dropbox keeps this at the top of its folder, wherever that is.
    root.ancestors()
        .any(|d| d.join(".dropbox.cache").is_dir())
        .then(|| "Dropbox".into())
}

/// Whether macOS has a sync service in charge of this folder.
#[cfg(target_os = "macos")]
fn is_provided(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    let name = c"com.apple.file-provider-domain-id";
    // SAFETY: both strings end in NUL, and with no buffer it only gives the size.
    let size =
        unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0, 0, 0) };
    size > 0
}

#[cfg(not(target_os = "macos"))]
fn is_provided(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn names_the_service() {
        let dir = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(dir.path()).unwrap();
        let of = |path: &str| {
            let root = home.join(path);
            fs::create_dir_all(&root).unwrap();
            service_in(&root, &home)
        };
        let icloud = "Library/Mobile Documents/com~apple~CloudDocs";
        assert_eq!(of(&format!("{icloud}/a")).unwrap(), "iCloud Drive");
        let cloud = "Library/CloudStorage";
        assert_eq!(of(&format!("{cloud}/Dropbox/a")).unwrap(), "Dropbox");
        assert_eq!(of(&format!("{cloud}/OneDrive-Work/a")).unwrap(), "OneDrive");
        assert_eq!(
            of(&format!("{cloud}/GoogleDrive-me@example.com/a")).unwrap(),
            "Google Drive"
        );
        assert_eq!(of("Documents/a"), None);
        assert_eq!(of("Developer/a"), None);
        fs::create_dir_all(home.join("Files/.dropbox.cache")).unwrap();
        assert_eq!(of("Files/work/a").unwrap(), "Dropbox");
    }

    #[cfg(unix)]
    #[test]
    fn documents_can_be_in_icloud() {
        let dir = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(dir.path()).unwrap();
        let project = home.join("Documents/a");
        fs::create_dir_all(&project).unwrap();
        let icloud = home.join("Library/Mobile Documents/com~apple~CloudDocs");
        fs::create_dir_all(&icloud).unwrap();
        assert_eq!(service_in(&project, &home), None);
        std::os::unix::fs::symlink(home.join("Documents"), icloud.join("Documents")).unwrap();
        assert_eq!(service_in(&project, &home).unwrap(), "iCloud Drive");
    }
}
