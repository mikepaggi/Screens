//! Identify an image without drawing it: its format, size and content hash.
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// What a report says about an image. It never includes the contents.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ImageInfo {
    pub format: &'static str,
    pub bytes: usize,
    /// In pixels. An SVG without its own size has none.
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub sha256: String,
}

pub(super) fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Check that the bytes are a whole image of the kind the file name says.
/// This reads its structure and size, not its pixels.
pub(super) fn identify(file: &str, bytes: &[u8]) -> Result<ImageInfo> {
    let extension = file.rsplit_once('.').map_or("", |(_, ext)| ext);
    let expected = match extension.to_ascii_lowercase().as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "svg" => "svg",
        _ => bail!("{file}: expected a .png, .jpg, .jpeg, .gif, .webp or .svg file"),
    };
    let (width, height) = if expected == "svg" {
        svg_size(bytes).with_context(|| format!("{file}: not a valid SVG image"))?
    } else {
        let kind = match imagesize::image_type(bytes) {
            Ok(imagesize::ImageType::Png) => "png",
            Ok(imagesize::ImageType::Jpeg) => "jpeg",
            Ok(imagesize::ImageType::Gif) => "gif",
            Ok(imagesize::ImageType::Webp) => "webp",
            _ => bail!("{file}: not a valid {expected} image"),
        };
        ensure!(
            kind == expected,
            "{file}: contains a {kind} image, not {expected}"
        );
        ensure!(whole(kind, bytes), "{file}: the {kind} image is incomplete");
        let size = imagesize::blob_size(bytes)
            .with_context(|| format!("{file}: could not read the image size"))?;
        ensure!(
            size.width > 0 && size.height > 0,
            "{file}: the image is empty"
        );
        (Some(size.width as f64), Some(size.height as f64))
    };
    Ok(ImageInfo {
        format: expected,
        bytes: bytes.len(),
        width,
        height,
        sha256: hex(Sha256::digest(bytes)),
    })
}

/// Whether the file reaches its end marker, to catch a partial copy.
fn whole(kind: &str, bytes: &[u8]) -> bool {
    let length = |at: usize, big: bool| {
        let four = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(four)
        } else {
            u32::from_le_bytes(four)
        } as usize)
    };
    match kind {
        "png" => {
            // Each chunk is a length, a name, the data and a checksum.
            let mut at = 8;
            while let (Some(size), Some(name)) = (length(at, true), bytes.get(at + 4..at + 8)) {
                let Some(next) = at.checked_add(size).and_then(|n| n.checked_add(12)) else {
                    return false;
                };
                if name == b"IEND" {
                    return next <= bytes.len();
                }
                at = next;
            }
            false
        }
        "jpeg" => bytes.windows(2).any(|pair| pair == [0xff, 0xd9]),
        "gif" => bytes.iter().rfind(|b| **b != 0) == Some(&0x3b),
        _ => length(4, false).is_some_and(|size| size <= bytes.len().saturating_sub(8)),
    }
}

fn svg_size(bytes: &[u8]) -> Result<(Option<f64>, Option<f64>)> {
    let text = std::str::from_utf8(bytes)?;
    let options = roxmltree::ParsingOptions {
        // Some design tools write a DOCTYPE. Nothing outside the file is read.
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(text, options)?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name(("http://www.w3.org/2000/svg", "svg")),
        "expected an <svg> element with the SVG namespace"
    );
    let positive = |text: &str| {
        let number = text.trim().trim_end_matches("px").parse::<f64>().ok();
        number.filter(|n| n.is_finite() && *n > 0.0)
    };
    let view: Vec<_> = root
        .attribute("viewBox")
        .into_iter()
        .flat_map(|v| v.split([' ', ',', '\n', '\t']).filter(|s| !s.is_empty()))
        .collect();
    let size = |name, i: usize| match root.attribute(name) {
        Some(v) => positive(v),
        None => view.get(i).and_then(|v| positive(v)),
    };
    Ok((size("width", 2), size("height", 3)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8], data: &[u8]) -> Vec<u8> {
        [&(data.len() as u32).to_be_bytes(), name, data, &[0; 4]].concat()
    }

    #[test]
    fn reads_sizes_and_refuses_partial_or_misnamed_files() {
        let header = [&[0, 0, 0, 3, 0, 0, 0, 2][..], &[8, 6, 0, 0, 0]].concat();
        let png = [
            b"\x89PNG\r\n\x1a\n".to_vec(),
            chunk(b"IHDR", &header),
            chunk(b"IDAT", &[1; 20]),
            chunk(b"IEND", &[]),
        ]
        .concat();
        let info = identify("assets/a.PNG", &png).unwrap();
        assert_eq!((info.width, info.height), (Some(3.0), Some(2.0)));
        assert_eq!((info.format, info.bytes), ("png", png.len()));
        assert_eq!(info.sha256.len(), 64);
        for (file, bytes, why) in [
            ("assets/a.png", &png[..png.len() - 6], "incomplete"),
            ("assets/a.png", &png[..50], "incomplete"),
            ("assets/a.jpg", &png[..], "contains a png"),
            ("assets/a.svg", &png[..], "not a valid SVG"),
            ("assets/a.json", &png[..], "expected a .png"),
            ("assets/a.png", &b"text"[..], "not a valid png"),
            ("assets/a.png", &[][..], "not a valid png"),
        ] {
            let error = identify(file, bytes).unwrap_err().to_string();
            assert!(error.contains(why), "{error}");
        }

        let gif = b"GIF89a\x04\x00\x05\x00\x00\x00\x00\x3b";
        let info = identify("assets/a.gif", gif).unwrap();
        assert_eq!((info.width, info.height), (Some(4.0), Some(5.0)));
        assert!(identify("assets/a.gif", &gif[..13]).is_err());

        for (attributes, size) in [
            (r#"width="8px" height="9""#, (Some(8.0), Some(9.0))),
            (r#"viewBox="0 0 24,12""#, (Some(24.0), Some(12.0))),
            (r#"width="100%""#, (None, None)),
        ] {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {attributes}/>"#);
            let info = identify("assets/a.svg", svg.as_bytes()).unwrap();
            assert_eq!((info.width, info.height), size);
        }
        for bad in [
            "<svg/>",
            "<html/>",
            "<svg xmlns='http://www.w3.org/2000/svg'>",
        ] {
            assert!(identify("assets/a.svg", bad.as_bytes()).is_err());
        }
    }
}
