//! Color spaces beyond sRGB: OKLCH, OKLab, Display P3 and the rest of the
//! DTCG 2025.10 color module, with CSS Color 4 parsing, printing and gamut
//! mapping.
//!
//! Every space converts through CIE XYZ (D65). The math and matrices follow
//! the sample code in CSS Color Module Level 4, so results match browsers.

use crate::color::Color;
use std::fmt::{self, Write as _};

/// The color spaces of the DTCG 2025.10 color module, which are also the CSS
/// Color 4 spaces. Names are the DTCG `colorSpace` identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorSpace {
    Srgb,
    SrgbLinear,
    Hsl,
    Hwb,
    Lab,
    Lch,
    Oklab,
    Oklch,
    DisplayP3,
    A98Rgb,
    ProphotoRgb,
    Rec2020,
    XyzD65,
    XyzD50,
}

impl ColorSpace {
    pub const ALL: [ColorSpace; 14] = [
        ColorSpace::Srgb,
        ColorSpace::SrgbLinear,
        ColorSpace::Hsl,
        ColorSpace::Hwb,
        ColorSpace::Lab,
        ColorSpace::Lch,
        ColorSpace::Oklab,
        ColorSpace::Oklch,
        ColorSpace::DisplayP3,
        ColorSpace::A98Rgb,
        ColorSpace::ProphotoRgb,
        ColorSpace::Rec2020,
        ColorSpace::XyzD65,
        ColorSpace::XyzD50,
    ];

    /// The DTCG `colorSpace` identifier.
    pub fn id(self) -> &'static str {
        match self {
            ColorSpace::Srgb => "srgb",
            ColorSpace::SrgbLinear => "srgb-linear",
            ColorSpace::Hsl => "hsl",
            ColorSpace::Hwb => "hwb",
            ColorSpace::Lab => "lab",
            ColorSpace::Lch => "lch",
            ColorSpace::Oklab => "oklab",
            ColorSpace::Oklch => "oklch",
            ColorSpace::DisplayP3 => "display-p3",
            ColorSpace::A98Rgb => "a98-rgb",
            ColorSpace::ProphotoRgb => "prophoto-rgb",
            ColorSpace::Rec2020 => "rec2020",
            ColorSpace::XyzD65 => "xyz-d65",
            ColorSpace::XyzD50 => "xyz-d50",
        }
    }

    pub fn from_id(id: &str) -> Option<ColorSpace> {
        ColorSpace::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Spaces written with CSS `color(<space> …)` rather than a function of their own.
    fn uses_color_function(self) -> bool {
        !matches!(
            self,
            ColorSpace::Hsl
                | ColorSpace::Hwb
                | ColorSpace::Lab
                | ColorSpace::Lch
                | ColorSpace::Oklab
                | ColorSpace::Oklch
        )
    }
}

/// A color as authored in some space: DTCG `components` and `alpha`.
/// A CSS or DTCG `none` component is stored as 0, which is how it renders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceColor {
    pub space: ColorSpace,
    pub components: [f64; 3],
    pub alpha: f64,
}

impl SpaceColor {
    pub fn new(space: ColorSpace, components: [f64; 3], alpha: f64) -> Self {
        SpaceColor {
            space,
            components,
            alpha,
        }
    }

    /// The same color as (extended-range) sRGB, ready to draw or check.
    pub fn to_color(&self) -> Color {
        // sRGB-based spaces are exact without the trip through XYZ.
        let [r, g, b] = match self.space {
            ColorSpace::Srgb => self.components,
            ColorSpace::Hsl => hsl_to_srgb(self.components),
            ColorSpace::Hwb => hwb_to_srgb(self.components),
            _ => srgb_from_xyz(self.to_xyz()),
        };
        Color {
            r: r as f32,
            g: g as f32,
            b: b as f32,
            a: self.alpha.clamp(0.0, 1.0) as f32,
        }
    }

    /// Converts an sRGB color into `space`.
    pub fn from_color(c: Color, space: ColorSpace) -> SpaceColor {
        let rgb = [c.r as f64, c.g as f64, c.b as f64];
        let components = match space {
            ColorSpace::Srgb => rgb,
            ColorSpace::Hsl => srgb_to_hsl(rgb),
            ColorSpace::Hwb => srgb_to_hwb(rgb),
            _ => from_xyz(space, xyz_from_srgb(rgb)),
        };
        SpaceColor::new(space, components, c.a as f64)
    }

    /// Re-expresses this color in another space.
    pub fn convert(&self, space: ColorSpace) -> SpaceColor {
        if space == self.space {
            return *self;
        }
        let components = match space {
            ColorSpace::Srgb | ColorSpace::Hsl | ColorSpace::Hwb => {
                return SpaceColor::from_color(self.to_color(), space);
            }
            _ => from_xyz(space, self.to_xyz()),
        };
        SpaceColor::new(space, components, self.alpha)
    }

    /// CIE XYZ relative to D65.
    pub fn to_xyz(&self) -> [f64; 3] {
        let c = self.components;
        match self.space {
            ColorSpace::Srgb => xyz_from_srgb(c),
            ColorSpace::SrgbLinear => mul(&SRGB_TO_XYZ, c),
            ColorSpace::Hsl => xyz_from_srgb(hsl_to_srgb(c)),
            ColorSpace::Hwb => xyz_from_srgb(hwb_to_srgb(c)),
            ColorSpace::Lab => mul(&D50_TO_D65, lab_to_xyz_d50(c)),
            ColorSpace::Lch => mul(&D50_TO_D65, lab_to_xyz_d50(lch_to_lab(c))),
            ColorSpace::Oklab => oklab_to_xyz(c),
            ColorSpace::Oklch => oklab_to_xyz(lch_to_lab(c)),
            ColorSpace::DisplayP3 => mul(&P3_TO_XYZ, c.map(srgb_to_linear)),
            ColorSpace::A98Rgb => mul(&A98_TO_XYZ, c.map(a98_to_linear)),
            ColorSpace::ProphotoRgb => mul(
                &D50_TO_D65,
                mul(&PROPHOTO_TO_XYZ_D50, c.map(prophoto_to_linear)),
            ),
            ColorSpace::Rec2020 => mul(&REC2020_TO_XYZ, c.map(rec2020_to_linear)),
            ColorSpace::XyzD65 => c,
            ColorSpace::XyzD50 => mul(&D50_TO_D65, c),
        }
    }

    /// Parses a CSS Color 4 color: hex, `rgb()`, `hsl()`, `hwb()`, `lab()`,
    /// `lch()`, `oklab()`, `oklch()`, `color(<space> …)` or `transparent`.
    pub fn parse_css(s: &str) -> Option<SpaceColor> {
        let s = s.trim();
        if s.starts_with('#') {
            let c = Color::parse_hex(s)?;
            return Some(SpaceColor::from_color(c, ColorSpace::Srgb));
        }
        if s.eq_ignore_ascii_case("transparent") {
            return Some(SpaceColor::new(ColorSpace::Srgb, [0.0; 3], 0.0));
        }
        let open = s.find('(')?;
        let body = s.strip_suffix(')')?[open + 1..].trim();
        let name = s[..open].trim().to_ascii_lowercase();
        match name.as_str() {
            "rgb" | "rgba" => parse_rgb(body),
            "hsl" | "hsla" => parse_hue_fn(body, ColorSpace::Hsl),
            "hwb" => parse_hue_fn(body, ColorSpace::Hwb),
            "lab" => parse_lab_fn(body, ColorSpace::Lab, 100.0, 125.0),
            "oklab" => parse_lab_fn(body, ColorSpace::Oklab, 1.0, 0.4),
            "lch" => parse_lch_fn(body, ColorSpace::Lch, 100.0, 150.0),
            "oklch" => parse_lch_fn(body, ColorSpace::Oklch, 1.0, 0.4),
            "color" => parse_color_fn(body),
            _ => None,
        }
    }

    /// CSS text for this color, such as `oklch(0.628 0.2577 29.23)`.
    pub fn to_css(&self) -> String {
        let [a, b, c] = self.components;
        let mut out = match self.space {
            ColorSpace::Srgb if self.in_gamut(ColorSpace::Srgb) => {
                let hex = Color {
                    a: 1.0,
                    ..self.to_color()
                }
                .to_hex();
                if self.alpha >= 1.0 {
                    return hex;
                }
                format!(
                    "rgb({} {} {}",
                    num(a * 255.0, 2),
                    num(b * 255.0, 2),
                    num(c * 255.0, 2)
                )
            }
            ColorSpace::Hsl => format!("hsl({} {}% {}%", num(a, 2), num(b, 2), num(c, 2)),
            ColorSpace::Hwb => format!("hwb({} {}% {}%", num(a, 2), num(b, 2), num(c, 2)),
            ColorSpace::Lab => format!("lab({} {} {}", num(a, 2), num(b, 2), num(c, 2)),
            ColorSpace::Lch => format!("lch({} {} {}", num(a, 2), num(b, 2), num(c, 2)),
            ColorSpace::Oklab => format!("oklab({} {} {}", num(a, 4), num(b, 4), num(c, 4)),
            ColorSpace::Oklch => format!("oklch({} {} {}", num(a, 4), num(b, 4), num(c, 2)),
            space => format!(
                "color({} {} {} {}",
                space.id(),
                num(a, 4),
                num(b, 4),
                num(c, 4)
            ),
        };
        if self.alpha < 1.0 {
            let _ = write!(out, " / {}", num(self.alpha, 3));
        }
        out.push(')');
        out
    }

    /// Whether the color fits inside an RGB `gamut` (sRGB, Display P3,
    /// Rec. 2020…). Non-RGB spaces are checked against sRGB.
    pub fn in_gamut(&self, gamut: ColorSpace) -> bool {
        let gamut = if gamut.uses_color_function() && !is_xyz(gamut) {
            gamut
        } else {
            ColorSpace::Srgb
        };
        let rgb = if gamut == ColorSpace::Srgb {
            let c = self.to_color();
            [c.r as f64, c.g as f64, c.b as f64]
        } else {
            self.convert(gamut).components
        };
        rgb.iter()
            .all(|v| (-GAMUT_EPSILON..=1.0 + GAMUT_EPSILON).contains(v))
    }
}

impl fmt::Display for SpaceColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_css())
    }
}

/// Slack for float noise, so colors on the gamut edge count as inside it.
const GAMUT_EPSILON: f64 = 0.000075;

fn is_xyz(s: ColorSpace) -> bool {
    matches!(s, ColorSpace::XyzD50 | ColorSpace::XyzD65)
}

/// Rounds to `places` decimals and drops trailing zeros.
fn num(v: f64, places: usize) -> String {
    let s = format!("{:.*}", places, v);
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    if s == "-0" { "0".into() } else { s.into() }
}

// ---------------------------------------------------------------- gamut mapping

impl Color {
    /// Whether every channel is inside sRGB (within float noise).
    pub fn in_srgb_gamut(&self) -> bool {
        [self.r, self.g, self.b]
            .iter()
            .all(|v| (-GAMUT_EPSILON..=1.0 + GAMUT_EPSILON).contains(&(*v as f64)))
    }

    /// Brings a wide-gamut color into sRGB the way browsers do (CSS Color 4
    /// gamut mapping): keep OKLCH lightness and hue, reduce chroma until the
    /// clipped result is within a just-noticeable difference.
    pub fn to_srgb_gamut(&self) -> Color {
        if self.in_srgb_gamut() {
            return self.clip();
        }
        let origin = SpaceColor::from_color(*self, ColorSpace::Oklch);
        let [l, c, h] = origin.components;
        if l >= 1.0 {
            return Color {
                a: self.a,
                ..Color::WHITE
            };
        }
        if l <= 0.0 {
            return Color {
                a: self.a,
                ..Color::BLACK
            };
        }
        const JND: f64 = 0.02;
        const EPS: f64 = 0.0001;
        let at = |chroma: f64| SpaceColor::new(ColorSpace::Oklch, [l, chroma, h], self.a as f64);
        let delta =
            |a: &SpaceColor, b: Color| delta_eok(a, &SpaceColor::from_color(b, ColorSpace::Oklab));
        let mut clipped = self.clip();
        if delta(&origin, clipped) < JND {
            return clipped;
        }
        let (mut lo, mut hi, mut lo_in_gamut) = (0.0, c, true);
        while hi - lo > EPS {
            let chroma = (lo + hi) / 2.0;
            let current = at(chroma);
            let rgb = current.to_color();
            if lo_in_gamut && rgb.in_srgb_gamut() {
                lo = chroma;
                continue;
            }
            clipped = rgb.clip();
            let e = delta(&current, clipped);
            if e < JND {
                if JND - e < EPS {
                    return clipped;
                }
                lo_in_gamut = false;
                lo = chroma;
            } else {
                hi = chroma;
            }
        }
        clipped
    }

    fn clip(&self) -> Color {
        Color {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a,
        }
    }
}

/// Euclidean distance in OKLab, the CSS gamut-mapping metric.
fn delta_eok(a: &SpaceColor, b: &SpaceColor) -> f64 {
    let a = a.convert(ColorSpace::Oklab).components;
    let b = b.convert(ColorSpace::Oklab).components;
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

// ---------------------------------------------------------------- parsing

/// One CSS component: a number, a percentage, an angle or `none`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Pct(f64),
    None,
}

fn parse_tok(s: &str) -> Option<Tok> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("none") {
        return Some(Tok::None);
    }
    if let Some(p) = s.strip_suffix('%') {
        return p.parse().ok().map(Tok::Pct);
    }
    let lower = s.to_ascii_lowercase();
    for (unit, to_deg) in [
        ("deg", 1.0),
        ("grad", 0.9),
        ("rad", 180.0 / std::f64::consts::PI),
        ("turn", 360.0),
    ] {
        if let Some(n) = lower.strip_suffix(unit) {
            return n.parse::<f64>().ok().map(|v| Tok::Num(v * to_deg));
        }
    }
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Tok::Num)
}

/// Splits `a b c / alpha` or legacy `a, b, c, alpha` into three components and an alpha.
fn split_args(body: &str) -> Option<([Tok; 3], f64)> {
    let (main, alpha) = if body.contains(',') {
        let parts: Vec<&str> = body.split(',').map(str::trim).collect();
        match parts.len() {
            3 => (parts.join(" "), None),
            4 => (parts[..3].join(" "), Some(parts[3].to_string())),
            _ => return None,
        }
    } else {
        match body.split_once('/') {
            Some((m, a)) => (m.to_string(), Some(a.trim().to_string())),
            None => (body.to_string(), None),
        }
    };
    let toks: Vec<Tok> = main
        .split_whitespace()
        .map(parse_tok)
        .collect::<Option<_>>()?;
    let toks: [Tok; 3] = toks.try_into().ok()?;
    let alpha = match alpha.as_deref().map(parse_tok) {
        None => 1.0,
        Some(Some(Tok::Num(a))) => a,
        Some(Some(Tok::Pct(p))) => p / 100.0,
        Some(Some(Tok::None)) => 0.0,
        Some(None) => return None,
    };
    Some((toks, alpha.clamp(0.0, 1.0)))
}

/// A component's value, with `pct_ref` as the value of 100%.
fn val(t: Tok, pct_ref: f64) -> f64 {
    match t {
        Tok::Num(v) => v,
        Tok::Pct(p) => p / 100.0 * pct_ref,
        Tok::None => 0.0,
    }
}

fn parse_rgb(body: &str) -> Option<SpaceColor> {
    let (t, alpha) = split_args(body)?;
    let c = t.map(|t| val(t, 255.0) / 255.0);
    Some(SpaceColor::new(ColorSpace::Srgb, c, alpha))
}

fn parse_hue_fn(body: &str, space: ColorSpace) -> Option<SpaceColor> {
    let (t, alpha) = split_args(body)?;
    if matches!(t[0], Tok::Pct(_)) {
        return None;
    }
    // Saturation/lightness (or whiteness/blackness) are percentages; bare numbers mean the same.
    let pct = |t: Tok| match t {
        Tok::Pct(p) | Tok::Num(p) => p,
        Tok::None => 0.0,
    };
    Some(SpaceColor::new(
        space,
        [normalize_hue(val(t[0], 0.0)), pct(t[1]), pct(t[2])],
        alpha,
    ))
}

fn parse_lab_fn(body: &str, space: ColorSpace, l_ref: f64, ab_ref: f64) -> Option<SpaceColor> {
    let (t, alpha) = split_args(body)?;
    Some(SpaceColor::new(
        space,
        [val(t[0], l_ref), val(t[1], ab_ref), val(t[2], ab_ref)],
        alpha,
    ))
}

fn parse_lch_fn(body: &str, space: ColorSpace, l_ref: f64, c_ref: f64) -> Option<SpaceColor> {
    let (t, alpha) = split_args(body)?;
    if matches!(t[2], Tok::Pct(_)) {
        return None;
    }
    Some(SpaceColor::new(
        space,
        [
            val(t[0], l_ref),
            val(t[1], c_ref).max(0.0),
            normalize_hue(val(t[2], 0.0)),
        ],
        alpha,
    ))
}

fn parse_color_fn(body: &str) -> Option<SpaceColor> {
    let (name, rest) = body.split_once(char::is_whitespace)?;
    let space = match name.to_ascii_lowercase().as_str() {
        "xyz" => ColorSpace::XyzD65,
        other => ColorSpace::from_id(other).filter(|s| s.uses_color_function())?,
    };
    let (t, alpha) = split_args(rest.trim())?;
    Some(SpaceColor::new(space, t.map(|t| val(t, 1.0)), alpha))
}

fn normalize_hue(h: f64) -> f64 {
    let h = h.rem_euclid(360.0);
    if h >= 360.0 { 0.0 } else { h }
}

// ---------------------------------------------------------------- conversions

type M3 = [[f64; 3]; 3];

fn mul(m: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn from_xyz(space: ColorSpace, xyz: [f64; 3]) -> [f64; 3] {
    let d50 = || mul(&D65_TO_D50, xyz);
    match space {
        ColorSpace::Srgb => srgb_from_xyz(xyz),
        ColorSpace::SrgbLinear => mul(&XYZ_TO_SRGB, xyz),
        ColorSpace::Hsl => srgb_to_hsl(srgb_from_xyz(xyz)),
        ColorSpace::Hwb => srgb_to_hwb(srgb_from_xyz(xyz)),
        ColorSpace::Lab => xyz_d50_to_lab(d50()),
        ColorSpace::Lch => lab_to_lch(xyz_d50_to_lab(d50())),
        ColorSpace::Oklab => xyz_to_oklab(xyz),
        ColorSpace::Oklch => lab_to_lch(xyz_to_oklab(xyz)),
        ColorSpace::DisplayP3 => mul(&XYZ_TO_P3, xyz).map(srgb_from_linear),
        ColorSpace::A98Rgb => mul(&XYZ_TO_A98, xyz).map(a98_from_linear),
        ColorSpace::ProphotoRgb => mul(&XYZ_D50_TO_PROPHOTO, d50()).map(prophoto_from_linear),
        ColorSpace::Rec2020 => mul(&XYZ_TO_REC2020, xyz).map(rec2020_from_linear),
        ColorSpace::XyzD65 => xyz,
        ColorSpace::XyzD50 => d50(),
    }
}

fn xyz_from_srgb(c: [f64; 3]) -> [f64; 3] {
    mul(&SRGB_TO_XYZ, c.map(srgb_to_linear))
}

fn srgb_from_xyz(xyz: [f64; 3]) -> [f64; 3] {
    mul(&XYZ_TO_SRGB, xyz).map(srgb_from_linear)
}

/// The sRGB (and Display P3) transfer curve, extended to negative values.
pub(crate) fn srgb_to_linear(v: f64) -> f64 {
    let a = v.abs();
    let l = if a <= 0.04045 {
        a / 12.92
    } else {
        ((a + 0.055) / 1.055).powf(2.4)
    };
    l.copysign(v)
}

fn srgb_from_linear(v: f64) -> f64 {
    let a = v.abs();
    let e = if a > 0.0031308 {
        1.055 * a.powf(1.0 / 2.4) - 0.055
    } else {
        12.92 * a
    };
    e.copysign(v)
}

fn a98_to_linear(v: f64) -> f64 {
    v.abs().powf(563.0 / 256.0).copysign(v)
}

fn a98_from_linear(v: f64) -> f64 {
    v.abs().powf(256.0 / 563.0).copysign(v)
}

fn prophoto_to_linear(v: f64) -> f64 {
    let a = v.abs();
    if a <= 16.0 / 512.0 {
        v / 16.0
    } else {
        a.powf(1.8).copysign(v)
    }
}

fn prophoto_from_linear(v: f64) -> f64 {
    let a = v.abs();
    if a >= 1.0 / 512.0 {
        a.powf(1.0 / 1.8).copysign(v)
    } else {
        16.0 * v
    }
}

const REC_ALPHA: f64 = 1.09929682680944;
const REC_BETA: f64 = 0.018053968510807;

fn rec2020_to_linear(v: f64) -> f64 {
    let a = v.abs();
    if a < REC_BETA * 4.5 {
        v / 4.5
    } else {
        ((a + REC_ALPHA - 1.0) / REC_ALPHA)
            .powf(1.0 / 0.45)
            .copysign(v)
    }
}

fn rec2020_from_linear(v: f64) -> f64 {
    let a = v.abs();
    if a > REC_BETA {
        (REC_ALPHA * a.powf(0.45) - (REC_ALPHA - 1.0)).copysign(v)
    } else {
        4.5 * v
    }
}

fn hsl_to_srgb([h, s, l]: [f64; 3]) -> [f64; 3] {
    let (s, l) = (s / 100.0, l / 100.0);
    let f = |n: f64| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

fn srgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (min + max) / 2.0;
    let d = max - min;
    let (mut h, mut s) = (0.0, 0.0);
    if d != 0.0 {
        s = if l == 0.0 || l == 1.0 {
            0.0
        } else {
            (max - l) / l.min(1.0 - l)
        };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
    }
    if s < 0.0 {
        h += 180.0;
        s = s.abs();
    }
    [normalize_hue(h), s * 100.0, l * 100.0]
}

fn hwb_to_srgb([h, w, b]: [f64; 3]) -> [f64; 3] {
    let (w, b) = (w / 100.0, b / 100.0);
    if w + b >= 1.0 {
        let grey = w / (w + b);
        return [grey; 3];
    }
    hsl_to_srgb([h, 100.0, 50.0]).map(|v| v * (1.0 - w - b) + w)
}

fn srgb_to_hwb(rgb: [f64; 3]) -> [f64; 3] {
    let h = srgb_to_hsl(rgb)[0];
    let w = rgb[0].min(rgb[1]).min(rgb[2]);
    let b = 1.0 - rgb[0].max(rgb[1]).max(rgb[2]);
    [h, w * 100.0, b * 100.0]
}

fn lab_to_lch([l, a, b]: [f64; 3]) -> [f64; 3] {
    let c = (a * a + b * b).sqrt();
    // Achromatic colors have no meaningful hue; CSS calls it `none` (0).
    let h = if c < 1e-9 {
        0.0
    } else {
        normalize_hue(b.atan2(a).to_degrees())
    };
    [l, c, h]
}

fn lch_to_lab([l, c, h]: [f64; 3]) -> [f64; 3] {
    let (s, co) = h.to_radians().sin_cos();
    [l, c.max(0.0) * co, c.max(0.0) * s]
}

const D50_WHITE: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];
const LAB_E: f64 = 216.0 / 24389.0;
const LAB_K: f64 = 24389.0 / 27.0;

fn xyz_d50_to_lab(xyz: [f64; 3]) -> [f64; 3] {
    let f = [0, 1, 2].map(|i| {
        let v = xyz[i] / D50_WHITE[i];
        if v > LAB_E {
            v.cbrt()
        } else {
            (LAB_K * v + 16.0) / 116.0
        }
    });
    [
        116.0 * f[1] - 16.0,
        500.0 * (f[0] - f[1]),
        200.0 * (f[1] - f[2]),
    ]
}

fn lab_to_xyz_d50([l, a, b]: [f64; 3]) -> [f64; 3] {
    let f1 = (l + 16.0) / 116.0;
    let f0 = a / 500.0 + f1;
    let f2 = f1 - b / 200.0;
    let x = if f0.powi(3) > LAB_E {
        f0.powi(3)
    } else {
        (116.0 * f0 - 16.0) / LAB_K
    };
    let y = if l > LAB_K * LAB_E {
        f1.powi(3)
    } else {
        l / LAB_K
    };
    let z = if f2.powi(3) > LAB_E {
        f2.powi(3)
    } else {
        (116.0 * f2 - 16.0) / LAB_K
    };
    [x * D50_WHITE[0], y * D50_WHITE[1], z * D50_WHITE[2]]
}

fn xyz_to_oklab(xyz: [f64; 3]) -> [f64; 3] {
    mul(&LMS_TO_OKLAB, mul(&XYZ_TO_LMS, xyz).map(f64::cbrt))
}

fn oklab_to_xyz(lab: [f64; 3]) -> [f64; 3] {
    mul(&LMS_TO_XYZ, mul(&OKLAB_TO_LMS, lab).map(|v| v * v * v))
}

// Matrices from CSS Color Module Level 4, section 18 (sample code).

const SRGB_TO_XYZ: M3 = [
    [506752.0 / 1228815.0, 87881.0 / 245763.0, 12673.0 / 70218.0],
    [87098.0 / 409605.0, 175762.0 / 245763.0, 12673.0 / 175545.0],
    [7918.0 / 409605.0, 87881.0 / 737289.0, 1001167.0 / 1053270.0],
];
const XYZ_TO_SRGB: M3 = [
    [12831.0 / 3959.0, -329.0 / 214.0, -1974.0 / 3959.0],
    [
        -851781.0 / 878810.0,
        1648619.0 / 878810.0,
        36519.0 / 878810.0,
    ],
    [705.0 / 12673.0, -2585.0 / 12673.0, 705.0 / 667.0],
];
const P3_TO_XYZ: M3 = [
    [
        608311.0 / 1250200.0,
        189793.0 / 714400.0,
        198249.0 / 1000160.0,
    ],
    [
        35783.0 / 156275.0,
        247089.0 / 357200.0,
        198249.0 / 2500400.0,
    ],
    [0.0, 32229.0 / 714400.0, 5220557.0 / 5000800.0],
];
const XYZ_TO_P3: M3 = [
    [
        446124.0 / 178915.0,
        -333277.0 / 357830.0,
        -72051.0 / 178915.0,
    ],
    [-14852.0 / 17905.0, 63121.0 / 35810.0, 423.0 / 17905.0],
    [11844.0 / 330415.0, -50337.0 / 660830.0, 316169.0 / 330415.0],
];
const A98_TO_XYZ: M3 = [
    [
        573536.0 / 994567.0,
        263643.0 / 1420810.0,
        187206.0 / 994567.0,
    ],
    [
        591459.0 / 1989134.0,
        6239551.0 / 9945670.0,
        374412.0 / 4972835.0,
    ],
    [
        53769.0 / 1989134.0,
        351524.0 / 4972835.0,
        4929758.0 / 4972835.0,
    ],
];
const XYZ_TO_A98: M3 = [
    [
        1829569.0 / 896150.0,
        -506331.0 / 896150.0,
        -308931.0 / 896150.0,
    ],
    [
        -851781.0 / 878810.0,
        1648619.0 / 878810.0,
        36519.0 / 878810.0,
    ],
    [
        16779.0 / 1248040.0,
        -147721.0 / 1248040.0,
        1266979.0 / 1248040.0,
    ],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const PROPHOTO_TO_XYZ_D50: M3 = [
    [0.7977666449006423, 0.13518129740053308, 0.0313477341283922],
    [0.2880748288194013, 0.711835234241873, 0.00008993693872564],
    [0.0, 0.0, 0.8251046025104602],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const XYZ_D50_TO_PROPHOTO: M3 = [
    [
        1.3457868816471583,
        -0.25557208737979464,
        -0.05110186497554526,
    ],
    [-0.5446307051249019, 1.5082477428451468, 0.02052744743642139],
    [0.0, 0.0, 1.2119675456389452],
];
const REC2020_TO_XYZ: M3 = [
    [
        63426534.0 / 99577255.0,
        20160776.0 / 139408157.0,
        47086771.0 / 278816314.0,
    ],
    [
        26158966.0 / 99577255.0,
        472592308.0 / 697040785.0,
        8267143.0 / 139408157.0,
    ],
    [0.0, 19567812.0 / 697040785.0, 295819943.0 / 278816314.0],
];
const XYZ_TO_REC2020: M3 = [
    [
        30757411.0 / 17917100.0,
        -6372589.0 / 17917100.0,
        -4539589.0 / 17917100.0,
    ],
    [
        -19765991.0 / 29648200.0,
        47925759.0 / 29648200.0,
        467509.0 / 29648200.0,
    ],
    [
        792561.0 / 44930125.0,
        -1921689.0 / 44930125.0,
        42328811.0 / 44930125.0,
    ],
];
/// Bradford chromatic adaptation.
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const D65_TO_D50: M3 = [
    [
        1.0479297925449969,
        0.022946870601609652,
        -0.05019226628920524,
    ],
    [
        0.02962780877005599,
        0.9904344267538799,
        -0.017073799063418826,
    ],
    [
        -0.009243040646204504,
        0.015055191490298152,
        0.7518742814281371,
    ],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const D50_TO_D65: M3 = [
    [0.955473421488075, -0.02309845494876471, 0.06325924320057072],
    [
        -0.0283697093338637,
        1.0099953980813041,
        0.021041441191917323,
    ],
    [
        0.012314014864481998,
        -0.020507649298898964,
        1.330365926242124,
    ],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const XYZ_TO_LMS: M3 = [
    [0.8190224379967030, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const LMS_TO_OKLAB: M3 = [
    [0.2104542683093140, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.4285922420485799, 0.4505937096174110],
    [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const OKLAB_TO_LMS: M3 = [
    [1.0, 0.3963377773761749, 0.2158037573099136],
    [1.0, -0.1055613458156586, -0.0638541728258133],
    [1.0, -0.0894841775298119, -1.2914855480194092],
];
#[allow(clippy::excessive_precision)] // digits as published in CSS Color 4
const LMS_TO_XYZ: M3 = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.1122868032803170, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
    }

    fn css(s: &str) -> SpaceColor {
        SpaceColor::parse_css(s).unwrap_or_else(|| panic!("`{s}` should parse"))
    }

    #[test]
    fn oklch_matches_css_reference_values() {
        // CSS Color 4 / color.js: sRGB red is oklch(0.628 0.2577 29.23).
        let red = SpaceColor::from_color(Color::rgb(1.0, 0.0, 0.0), ColorSpace::Oklch);
        assert!(
            close(red.components, [0.62796, 0.25768, 29.2339], 1e-3),
            "{red:?}"
        );
        let back = css("oklch(0.62796 0.25768 29.2339)").to_color();
        assert_eq!(back.to_hex(), "#ff0000");
        // White and black are achromatic.
        let white = SpaceColor::from_color(Color::WHITE, ColorSpace::Oklch);
        assert!(close(white.components, [1.0, 0.0, 0.0], 1e-4), "{white:?}");
    }

    #[test]
    fn every_space_round_trips() {
        let c = Color::parse_hex("#3a7bd5").unwrap();
        for space in ColorSpace::ALL {
            let there = SpaceColor::from_color(c, space);
            let back = there.to_color();
            assert_eq!(back.to_hex(), "#3a7bd5", "{space:?}: {there:?}");
            // And through CSS text.
            let text = there.to_css();
            assert_eq!(css(&text).to_color().to_hex(), "#3a7bd5", "{text}");
        }
    }

    #[test]
    fn parses_css_color_syntax() {
        assert_eq!(css("rgb(255 0 0)").to_color(), Color::rgb(1.0, 0.0, 0.0));
        assert_eq!(css("rgba(255, 0, 0, 0.5)").alpha, 0.5);
        assert_eq!(css("rgb(100% 0% 0% / 50%)").alpha, 0.5);
        assert_eq!(css("hsl(120deg 100% 50%)").to_color().to_hex(), "#00ff00");
        assert_eq!(css("hsl(0.5turn 100% 50%)").to_color().to_hex(), "#00ffff");
        assert_eq!(css("hwb(240 0% 0%)").to_color().to_hex(), "#0000ff");
        assert_eq!(css("oklch(62.8% 0.2577 29.23)").components[0], 0.628);
        assert_eq!(css("oklch(0.7 none 0)").components[1], 0.0);
        assert_eq!(css("lab(54.29 80.82 69.91)").to_color().to_hex(), "#ff0000");
        assert_eq!(
            css("lch(54.29 106.84 40.86)").to_color().to_hex(),
            "#ff0000"
        );
        assert_eq!(css("color(srgb 1 0 0)").to_color().to_hex(), "#ff0000");
        assert_eq!(
            css("color(xyz 0.4124 0.2126 0.0193)").to_color().to_hex(),
            "#ff0000"
        );
        assert_eq!(css("transparent").alpha, 0.0);
        for bad in [
            "oklch(0.5 0.1)",
            "rgb(1 2 3 4)",
            "color(cmyk 1 0 0)",
            "oklch(a b c)",
            "red",
        ] {
            assert!(SpaceColor::parse_css(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn display_p3_red_is_outside_srgb() {
        let p3 = css("color(display-p3 1 0 0)");
        assert!(p3.in_gamut(ColorSpace::DisplayP3));
        assert!(!p3.in_gamut(ColorSpace::Srgb));
        let c = p3.to_color();
        assert!(!c.in_srgb_gamut());
        assert!(c.r > 1.0 && c.g < 0.0, "{c:?}");
        // sRGB red sits inside P3.
        let red = SpaceColor::from_color(Color::rgb(1.0, 0.0, 0.0), ColorSpace::DisplayP3);
        assert!(
            close(red.components, [0.9175, 0.2003, 0.1386], 1e-3),
            "{red:?}"
        );
    }

    #[test]
    fn gamut_mapping_keeps_hue_and_lightness() {
        let vivid = css("oklch(0.7 0.35 150)").to_color();
        assert!(!vivid.in_srgb_gamut());
        let mapped = vivid.to_srgb_gamut();
        assert!(mapped.in_srgb_gamut());
        let lch = SpaceColor::from_color(mapped, ColorSpace::Oklch).components;
        assert!((lch[0] - 0.7).abs() < 0.02, "{lch:?}");
        assert!((lch[2] - 150.0).abs() < 3.0, "{lch:?}");
        assert!(lch[1] < 0.35);
        // In-gamut colors are left alone.
        let c = Color::parse_hex("#3a7bd5").unwrap();
        assert_eq!(c.to_srgb_gamut(), c);
        assert_eq!(
            css("oklch(1.2 0.3 20)").to_color().to_srgb_gamut().to_hex(),
            "#ffffff"
        );
    }

    #[test]
    fn prints_css() {
        assert_eq!(css("#ff0000").to_css(), "#ff0000");
        assert_eq!(css("#ff000080").to_css(), "rgb(255 0 0 / 0.502)");
        assert_eq!(
            css("oklch(0.7 0.15 150 / 0.5)").to_css(),
            "oklch(0.7 0.15 150 / 0.5)"
        );
        assert_eq!(
            css("color(display-p3 1 0.5 0)").to_css(),
            "color(display-p3 1 0.5 0)"
        );
        assert_eq!(css("hsl(210 50% 40%)").to_css(), "hsl(210 50% 40%)");
    }
}
