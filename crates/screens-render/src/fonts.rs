//! The fonts a project carries in `assets/`, so its text measures and draws
//! the same on every computer.

use skia_safe::font_style::Slant;
use skia_safe::textlayout::TypefaceFontProvider;
use skia_safe::{FontMgr, FontStyle, Typeface, font_arguments::variation_position::Coordinate};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The folder, in the project, whose font files are loaded.
pub const FONT_DIR: &str = "assets";

const EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

/// A font family that comes with the project.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct ProjectFont {
    /// The family's name as its files spell it.
    pub family: String,
    /// The files it was read from, as absolute paths if the root is one.
    pub files: BTreeSet<PathBuf>,
    #[serde(skip)]
    pub(crate) styles: FontStyles,
}

/// The weights and styles a font family comes in.
#[derive(serde::Serialize, Clone, Debug, Default, PartialEq)]
pub struct FontStyles {
    /// The CSS weights (100 to 900) to choose from, in hundreds. A variable
    /// font can show the ones between them too.
    pub weights: BTreeSet<i32>,
    /// It has an italic. Without one, italic text has its letters slanted.
    pub italic: bool,
    /// Some of its files have a weight axis.
    #[serde(skip)]
    pub(crate) variable: bool,
}

impl FontStyles {
    pub(crate) fn add(&mut self, style: FontStyle) {
        self.italic |= style.slant() != Slant::Upright;
        // Some fonts have weights such as 390, which text at 400 gets.
        let hundreds = (f64::from(*style.weight()) / 100.0).round() as i32;
        self.weights.insert(hundreds.clamp(1, 9) * 100);
    }

    fn add_face(&mut self, face: &Typeface) {
        self.add(face.font_style());
        let axes = face.variation_design_parameters().unwrap_or_default();
        for a in axes.iter().filter(|a| a.tag == Coordinate::wght) {
            self.variable = true;
            let hundreds = (1..=9).map(|h| h * 100);
            self.weights
                .extend(hundreds.filter(|w| (a.min..=a.max).contains(&(*w as f32))));
        }
    }
}

/// The name to look for an installed font by. On a Mac `system-ui`, the CSS name
/// for the system's own font, is San Francisco, which goes by a hidden name.
pub(crate) fn installed_name(family: &str) -> &str {
    if cfg!(target_os = "macos") && family.eq_ignore_ascii_case("system-ui") {
        ".AppleSystemUIFont"
    } else {
        family
    }
}

/// A font file and what tells one version of it from another.
pub(crate) type FontFile = (PathBuf, Option<SystemTime>, u64);

#[derive(Default)]
pub(crate) struct ProjectFonts {
    /// The files as last listed, whether or not they could be read.
    pub files: Vec<FontFile>,
    /// By lowercase family name, as family names are not case sensitive.
    families: BTreeMap<String, ProjectFont>,
}

impl ProjectFonts {
    /// Loads `files`, with a font manager that finds them. A file that is not
    /// a font is left out: text in it then has a missing font, which
    /// validation reports.
    pub fn load(files: Vec<FontFile>) -> (ProjectFonts, TypefaceFontProvider) {
        let mut provider = TypefaceFontProvider::new();
        let mut families: BTreeMap<String, ProjectFont> = BTreeMap::new();
        let system = FontMgr::new();
        for (path, ..) in &files {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            for face in faces(&system, path, &bytes) {
                let name = face.family_name();
                let font = families
                    .entry(name.to_lowercase())
                    .or_insert_with(|| ProjectFont {
                        family: name,
                        files: BTreeSet::new(),
                        styles: FontStyles::default(),
                    });
                font.files.insert(path.clone());
                font.styles.add_face(&face);
                provider.register_typeface(face, font.family.as_str());
            }
        }
        (ProjectFonts { files, families }, provider)
    }

    pub fn get(&self, family: &str) -> Option<&ProjectFont> {
        self.families.get(&family.to_lowercase())
    }

    pub fn iter(&self) -> impl Iterator<Item = &ProjectFont> {
        self.families.values()
    }
}

/// Every font in a file: one, or several in a collection.
fn faces(system: &FontMgr, path: &Path, bytes: &[u8]) -> Vec<Typeface> {
    let count = match bytes {
        [b't', b't', b'c', b'f', _, _, _, _, a, b, c, d, ..] => {
            u32::from_be_bytes([*a, *b, *c, *d]).min(256)
        }
        _ if has_font_extension(path) => 1,
        _ => 0,
    };
    (0..count)
        .filter_map(|i| system.new_from_bytes(bytes, i))
        .collect()
}

fn has_font_extension(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str());
    ext.is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The font files anywhere in the `assets/` of the project and of its library,
/// sorted. Hidden files and links to folders are skipped.
pub(crate) fn font_files(root: &Path, library: Option<&Path>) -> Vec<FontFile> {
    let mut stack = vec![root.join(FONT_DIR)];
    stack.extend(library.map(|l| l.join(FONT_DIR)));
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
            } else if has_font_extension(&path)
                && let Ok(meta) = std::fs::metadata(&path)
                && meta.is_file()
            {
                files.push((path, meta.modified().ok(), meta.len()));
            }
        }
    }
    files.sort();
    files
}
