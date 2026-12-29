//! Image files that move: which ones they are, and reading a Lottie file. The
//! renderer plays them. Also which kinds of image file can't be shown.

use base64::Engine;
use serde_json::Value as Json;
use std::io::{Read, Seek};
use std::path::Path;

/// A kind of file that can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionFormat {
    /// `.json`, or `.lottie`, which is a zip file with the JSON and its images.
    Lottie,
    /// `.gif`, which can also be a still image.
    Gif,
}

fn extension(src: &str) -> String {
    let extension = Path::new(src).extension().and_then(|e| e.to_str());
    extension.unwrap_or_default().to_ascii_lowercase()
}

impl MotionFormat {
    /// The format of an image file, by its name, if it is one that can move.
    pub fn of(src: &str) -> Option<Self> {
        match extension(src).as_str() {
            "json" | "lottie" => Some(MotionFormat::Lottie),
            "gif" => Some(MotionFormat::Gif),
            _ => None,
        }
    }
}

/// Why a file can't be shown and what to use instead, if it is of a kind that
/// an image layer can't show yet.
pub fn unsupported(src: &str) -> Option<String> {
    let (kind, instead) = match extension(src).as_str() {
        "riv" => ("a Rive", "use a Lottie or GIF file"),
        "mp4" | "m4v" | "mov" | "webm" => ("a video", "use a Lottie or GIF file"),
        "svg" => (
            "an SVG",
            "use a PNG, JPEG or GIF file, or add its shapes as layers with `screens svg import`",
        ),
        "webp" => ("a WebP", "use a PNG, JPEG or GIF file"),
        _ => return None,
    };
    Some(format!(
        "`{src}` is {kind} file, which an image layer can't show yet; {instead}"
    ))
}

/// The most that is read of one file, so a small zip file can't fill the memory.
const MAX_BYTES: u64 = 64 << 20;

/// A Lottie file's animation as JSON with its images in it, or why it can't be
/// read. Nothing outside the file is opened.
pub fn read_lottie(path: &Path) -> Result<Json, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let zipped = extension(&path.to_string_lossy()) == "lottie";
    let doc = if zipped { unzip(file)? } else { parse(file)? };
    let positive = |key: &str| doc[key].as_f64().is_some_and(|v| v > 0.0);
    let frames = doc["op"].as_f64().unwrap_or(0.0) - doc["ip"].as_f64().unwrap_or(0.0);
    if !doc["layers"].is_array() || !["w", "h", "fr"].into_iter().all(positive) || frames <= 0.0 {
        return Err("it is not a Lottie animation".into());
    }
    Ok(doc)
}

/// The fonts a Lottie file's text needs from the project or the computer, as
/// they are in its list. The others come with the file, as a font or as the
/// outlines of the letters it uses.
pub fn needed_fonts(doc: &Json) -> impl Iterator<Item = (usize, &Json)> {
    let items = move |list: &'static [&str]| {
        let list = list.iter().fold(doc, |at, key| &at[*key]);
        list.as_array().into_iter().flatten()
    };
    items(&["fonts", "list"])
        .enumerate()
        .filter(move |(_, font)| {
            let embedded = font["fPath"]
                .as_str()
                .is_some_and(|p| p.starts_with("data:"));
            let outlined = font["origin"].as_i64().unwrap_or(0) == 0
                && items(&["chars"]).any(|c| c["fFamily"] == font["fFamily"]);
            font["fFamily"].is_string() && !embedded && !outlined
        })
}

fn parse(source: impl Read) -> Result<Json, String> {
    serde_json::from_slice(&bytes(source)?).map_err(|e| format!("it is not JSON: {e}"))
}

fn bytes(source: impl Read) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let read = source.take(MAX_BYTES + 1).read_to_end(&mut out);
    read.map_err(|e| e.to_string())?;
    if out.len() as u64 > MAX_BYTES {
        return Err("it is larger than 64 MB".into());
    }
    Ok(out)
}

/// The first animation in a dotLottie file, version 1 or 2.
fn unzip(file: impl Read + Seek) -> Result<Json, String> {
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| format!("it is not a .lottie file: {e}"))?;
    let manifest = zip.by_name("manifest.json").ok().map(parse).transpose()?;
    let first = manifest
        .as_ref()
        .and_then(|m| m["animations"][0]["id"].as_str());
    let named = first.and_then(|id| {
        ["a", "animations"]
            .map(|folder| format!("{folder}/{id}.json"))
            .into_iter()
            .find(|name| zip.index_for_name(name).is_some())
    });
    let name = named.ok_or("it has no animation in it")?;
    let mut doc = parse(zip.by_name(&name).map_err(|e| e.to_string())?)?;

    // Images are files beside the animation, which the player can't reach.
    let assets = doc["assets"].as_array_mut();
    for asset in assets.into_iter().flatten() {
        let Some(image) = asset["p"].as_str().filter(|p| !p.starts_with("data:")) else {
            continue;
        };
        let kind = match extension(image).as_str() {
            "jpg" | "jpeg" => "jpeg".to_owned(),
            other => other.to_owned(),
        };
        let names = ["i", "images"].map(|folder| format!("{folder}/{image}"));
        let Some(name) = names
            .into_iter()
            .find(|name| zip.index_for_name(name).is_some())
        else {
            continue;
        };
        let data = bytes(zip.by_name(&name).map_err(|e| e.to_string())?)?;
        let data = base64::engine::general_purpose::STANDARD.encode(data);
        asset["p"] = format!("data:image/{kind};base64,{data}").into();
        asset["u"] = "".into();
        asset["e"] = 1.into();
    }
    Ok(doc)
}
