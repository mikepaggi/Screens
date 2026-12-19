//! Colors, hex parsing and WCAG contrast math.
//!
//! [`Color`] is sRGB, but channels may go below 0 or above 1 ("extended
//! sRGB", as Apple and Skia use it) so Display P3 and other wide-gamut colors
//! survive until they are drawn. See [`crate::colorspace`] for other spaces.

use crate::colorspace::{SpaceColor, srgb_to_linear};
use std::fmt;

/// A non-premultiplied sRGB color. Channels are 0.0..=1.0 inside the sRGB
/// gamut and may fall outside it for wide-gamut colors; alpha is always 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const BLACK: Color = Color::rgb(0.0, 0.0, 0.0);
    pub const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    /// Drawn where a value could not be resolved, so mistakes are visible.
    pub const MISSING: Color = Color::rgb(1.0, 0.0, 1.0);

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Color { r, g, b, a: 1.0 }
    }

    /// Parses `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
    pub fn parse_hex(s: &str) -> Option<Color> {
        let hex = s.strip_prefix('#')?;
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let expand = |c: char| {
            let v = c.to_digit(16).unwrap() as f32;
            (v * 16.0 + v) / 255.0
        };
        let pair = |i: usize| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .ok()
                .map(|v| v as f32 / 255.0)
        };
        let chars: Vec<char> = hex.chars().collect();
        match hex.len() {
            3 | 4 => Some(Color {
                r: expand(chars[0]),
                g: expand(chars[1]),
                b: expand(chars[2]),
                a: if hex.len() == 4 {
                    expand(chars[3])
                } else {
                    1.0
                },
            }),
            6 | 8 => Some(Color {
                r: pair(0)?,
                g: pair(2)?,
                b: pair(4)?,
                a: if hex.len() == 8 { pair(6)? } else { 1.0 },
            }),
            _ => None,
        }
    }

    /// Parses any CSS Color 4 color (hex, `rgb()`, `hsl()`, `oklch()`,
    /// `color(display-p3 …)`…). See [`SpaceColor::parse_css`].
    pub fn parse(s: &str) -> Option<Color> {
        SpaceColor::parse_css(s).map(|c| c.to_color())
    }

    /// `#rrggbb` (or `#rrggbbaa`). Colors outside sRGB are gamut-mapped first,
    /// as browsers do, so the hex is the closest sRGB match.
    pub fn to_hex(&self) -> String {
        let m = self.to_srgb_gamut();
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.a >= 1.0 {
            format!("#{:02x}{:02x}{:02x}", c(m.r), c(m.g), c(m.b))
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", c(m.r), c(m.g), c(m.b), c(m.a))
        }
    }

    pub fn with_alpha_mul(self, opacity: f32) -> Color {
        Color {
            a: self.a * opacity,
            ..self
        }
    }

    /// Composites `self` over an opaque-or-not background (source-over).
    pub fn over(self, bg: Color) -> Color {
        let a = self.a + bg.a * (1.0 - self.a);
        if a <= 0.0 {
            return Color::TRANSPARENT;
        }
        let mix = |f: f32, b: f32| (f * self.a + b * bg.a * (1.0 - self.a)) / a;
        Color {
            r: mix(self.r, bg.r),
            g: mix(self.g, bg.g),
            b: mix(self.b, bg.b),
            a,
        }
    }

    /// WCAG 2.x relative luminance of the color, ignoring alpha. This is CIE
    /// Y, so it holds for wide-gamut colors too, whatever space they were
    /// authored in.
    pub fn relative_luminance(&self) -> f64 {
        let lin = |v: f32| srgb_to_linear(v as f64);
        let y = 0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b);
        y.clamp(0.0, 1.0)
    }
}

impl serde::Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// WCAG contrast ratio between two colors, from 1.0 to 21.0. The foreground is
/// composited over the background first, so translucent text is judged as seen.
pub fn contrast_ratio(fg: Color, bg: Color) -> f64 {
    let bg = bg.over(Color::WHITE);
    let fg = fg.over(bg);
    let (l1, l2) = (fg.relative_luminance(), bg.relative_luminance());
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_forms() {
        assert_eq!(Color::parse_hex("#fff"), Some(Color::WHITE));
        assert_eq!(Color::parse_hex("#000000"), Some(Color::BLACK));
        assert_eq!(Color::parse_hex("#00000000").unwrap().a, 0.0);
        assert_eq!(Color::parse_hex("fff"), None);
        assert_eq!(Color::parse_hex("#ggg"), None);
        assert_eq!(Color::parse_hex("#1a2b3c").unwrap().to_hex(), "#1a2b3c");
    }

    #[test]
    fn contrast_matches_wcag_reference_values() {
        assert!((contrast_ratio(Color::BLACK, Color::WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(Color::WHITE, Color::WHITE) - 1.0).abs() < 1e-9);
        // #767676 on white is the classic 4.54:1 AA boundary grey.
        let grey = Color::parse_hex("#767676").unwrap();
        let ratio = contrast_ratio(grey, Color::WHITE);
        assert!(ratio > 4.5 && ratio < 4.6, "{ratio}");
    }

    #[test]
    fn contrast_works_in_any_format() {
        // The same grey written four ways gives the same ratio.
        let hex = contrast_ratio(Color::parse("#767676").unwrap(), Color::WHITE);
        for s in [
            "rgb(118 118 118)",
            "oklch(0.5658 0 0)",
            "color(display-p3 0.4627 0.4627 0.4627)",
            "hsl(0 0% 46.27%)",
        ] {
            let r = contrast_ratio(Color::parse(s).unwrap(), Color::WHITE);
            assert!((r - hex).abs() < 0.02, "{s}: {r} vs {hex}");
        }
        // Wide-gamut colors use their true luminance, not a clipped one.
        let p3_green = Color::parse("color(display-p3 0 1 0)").unwrap();
        let y = p3_green.relative_luminance();
        assert!((y - 0.6917).abs() < 1e-3, "{y}");
        assert!(contrast_ratio(Color::BLACK, p3_green) > 14.0);
    }
}
