//! The picture files of a page.

use super::Capture;
use crate::project::Project;
use base64::Engine;
use std::collections::BTreeMap;

/// Where imported pictures go.
const FOLDER: &str = "assets/imported";
/// One file. Larger ones don't belong in a git repository unasked.
const MAX_BYTES: usize = 8 * 1024 * 1024;

pub(super) enum Picture {
    /// A file in the project.
    File(String),
    Svg(String),
    /// Of a kind that can't be shown.
    Unsupported,
    Missing,
}

/// Reads each picture once, and finds a name for it.
pub(super) struct Pictures<'a> {
    project: &'a Project,
    capture: &'a Capture,
    screen: String,
    pub files: BTreeMap<String, Vec<u8>>,
    known: BTreeMap<String, String>,
}

impl<'a> Pictures<'a> {
    /// `files` are those of the page's other widths.
    pub fn new(
        project: &'a Project,
        capture: &'a Capture,
        screen: &str,
        files: BTreeMap<String, Vec<u8>>,
    ) -> Self {
        Pictures {
            project,
            capture,
            screen: screen.to_owned(),
            files,
            known: BTreeMap::new(),
        }
    }

    pub fn get(&mut self, key: &str) -> Picture {
        if let Some(path) = self.known.get(key) {
            return Picture::File(path.clone());
        }
        let Some(text) = self.capture.images.get(key) else {
            return Picture::Missing;
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(text) else {
            return Picture::Missing;
        };
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Picture::Missing;
        }
        let Some(kind) = kind(&bytes) else {
            return match std::str::from_utf8(&bytes) {
                Ok(text) if text.contains("<svg") => Picture::Svg(text.to_owned()),
                _ => Picture::Unsupported,
            };
        };
        let path = self.place(&bytes, kind);
        self.known.insert(key.to_owned(), path.clone());
        self.files.insert(path.clone(), bytes);
        Picture::File(path)
    }

    /// The file that has this picture already, such as the logo of another
    /// page, or a new one.
    fn place(&self, bytes: &[u8], kind: &str) -> String {
        let folder = self.project.root.join(FOLDER);
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let same = entry
                .metadata()
                .is_ok_and(|m| m.len() == bytes.len() as u64)
                && std::fs::read(entry.path()).is_ok_and(|b| b == bytes);
            if same && let Some(name) = entry.file_name().to_str() {
                return format!("{FOLDER}/{name}");
            }
        }
        if let Some((path, _)) = self.files.iter().find(|(_, b)| *b == bytes) {
            return path.clone();
        }
        let names = (1..).map(|n| format!("{FOLDER}/{}-{n}.{kind}", self.screen));
        let free = |p: &String| !self.files.contains_key(p) && !self.project.root.join(p).exists();
        names.into_iter().find(free).expect("numbers never run out")
    }
}

/// The ending for a picture's first bytes, of the kinds that can be shown.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        _ => None,
    }
}
