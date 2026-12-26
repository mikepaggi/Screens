//! The JSON of Style Dictionary before DTCG, also written by Tokens Studio:
//! `value` and `type` where DTCG has `$value` and `$type`, with types of its
//! own and sizes that may have no unit.

use super::dtcg_space_color;
use crate::colorspace::SpaceColor;
use crate::model::token_ref;
use serde_json::{Map, Value as Json, json};

/// The document as DTCG, and what could not be converted, with the reason.
/// Values Screens can't read are left for the importer to report.
pub(super) fn to_dtcg(doc: &Json) -> (Json, Vec<(String, String)>) {
    let mut skipped = Vec::new();
    let mut out = Map::new();
    if let Json::Object(root) = doc {
        walk(root, &mut Vec::new(), &mut out, &mut skipped);
    }
    (Json::Object(out), skipped)
}

fn walk<'a>(
    group: &'a Map<String, Json>,
    path: &mut Vec<&'a str>,
    out: &mut Map<String, Json>,
    skipped: &mut Vec<(String, String)>,
) {
    for (key, child) in group {
        // `$themes` and `$metadata` are Tokens Studio's own. Other values that
        // aren't objects say something about the group.
        let Json::Object(obj) = child else { continue };
        if key.starts_with('$') {
            continue;
        }
        path.push(key);
        let name = path.join(".");
        if key.contains(['{', '}', '.']) {
            skipped.push((name, "a name can't have `.`, `{` or `}`".into()));
        } else if is_token(obj) {
            match token(obj, path) {
                Ok(token) => {
                    out.insert(key.clone(), token);
                }
                Err(reason) => skipped.push((name, reason)),
            }
        } else {
            let mut inside = Map::new();
            walk(obj, path, &mut inside, skipped);
            if !inside.is_empty() {
                out.insert(key.clone(), Json::Object(inside));
            }
        }
        path.pop();
    }
}

/// Style Dictionary takes anything with a `value` for a token. A group can
/// still be called that.
fn is_token(obj: &Map<String, Json>) -> bool {
    match obj.get("value") {
        None => false,
        Some(Json::Object(v)) if !obj.contains_key("type") => {
            v.values().all(|part| part.get("value").is_none())
        }
        Some(_) => true,
    }
}

fn token(obj: &Map<String, Json>, path: &[&str]) -> Result<Json, String> {
    let value = &obj["value"];
    let modified = obj.contains_key("opacity")
        || obj
            .get("$extensions")
            .and_then(|e| e.get("studio.tokens"))
            .is_some_and(|s| s.get("modify").is_some());
    if modified {
        return Err("changes its color with an opacity or a modifier; write out the result".into());
    }
    let mut out = Map::new();
    let written = obj.get("type").or(obj.get("$type")).and_then(Json::as_str);
    if written.is_some_and(is_shadow) && obj.contains_key("attributes") && !value.is_object() {
        return Err("has its shadow in `attributes`, which is one design system's own".into());
    }
    let value = match value {
        Json::Null => return Err("has no value".into()),
        // An alias has the type of what it refers to, whatever it says.
        Json::String(s) if token_ref(s.trim()).is_some() => alias(s),
        _ => {
            let (kind, value) = match written {
                Some(written) => typed(written, value, path)?,
                None => untyped(value)?,
            };
            out.insert("$type".into(), json!(kind));
            value
        }
    };
    if calculates(&value) {
        return Err("combines tokens or calculates with them; write out the result".into());
    }
    out.insert("$value".into(), value);
    let text = |key: &str| {
        obj.get(key)
            .and_then(Json::as_str)
            .filter(|t| !t.is_empty())
    };
    if let Some(d) = text("description").or(text("comment")) {
        out.insert("$description".into(), json!(d));
    }
    if let Some(extensions) = obj.get("$extensions") {
        out.insert("$extensions".into(), extensions.clone());
    }
    Ok(Json::Object(out))
}

/// Whether a JSON file whose name doesn't say so has design tokens: DTCG ones,
/// or mostly entries that are tokens in the older format. Other files have a
/// `value` too, with a `type` such as `string` or `number`.
pub(crate) fn looks_like_tokens(doc: &Json) -> bool {
    if super::has_key(doc, "$value") {
        return true;
    }
    let mut seen = Seen::default();
    if let Json::Object(root) = doc {
        seen.look(root, &mut Vec::new());
    }
    seen.certain && seen.tokens > seen.others
}

#[derive(Default)]
struct Seen {
    tokens: usize,
    others: usize,
    /// One of the tokens is more than a number or a time, which settings and
    /// data have as well.
    certain: bool,
}

impl Seen {
    fn look<'a>(&mut self, group: &'a Map<String, Json>, path: &mut Vec<&'a str>) {
        for (key, child) in group {
            let Json::Object(obj) = child else { continue };
            if key.starts_with('$') {
                continue;
            }
            path.push(key);
            if is_token(obj) {
                let value = &obj["value"];
                let written = obj.get("type").and_then(Json::as_str);
                let kind = match written {
                    _ if is_alias(value) || calculates(value) => Some("alias"),
                    Some(written) => typed(written, value, path).ok().map(|(kind, _)| kind),
                    None => untyped(value).ok().map(|(kind, _)| kind),
                };
                match kind {
                    Some(kind) => {
                        self.tokens += 1;
                        self.certain |= !["number", "duration"].contains(&kind);
                    }
                    None => self.others += 1,
                }
            } else {
                self.look(obj, path);
            }
            path.pop();
        }
    }
}

/// `{color.red.value}`, as older versions wrote it, is `{color.red}`.
fn alias(text: &str) -> Json {
    let to = token_ref(text.trim()).unwrap_or(text).trim();
    let to = to.strip_suffix(".value").unwrap_or(to);
    json!(format!("{{{to}}}"))
}

fn is_alias(value: &Json) -> bool {
    value
        .as_str()
        .is_some_and(|s| token_ref(s.trim()).is_some())
}

/// Whether a value has an alias inside a longer text, such as `{space.1} * 2`.
fn calculates(value: &Json) -> bool {
    match value {
        Json::String(s) => {
            s.contains('{') && (token_ref(s).is_none() || s.matches('{').count() > 1)
        }
        Json::Array(items) => items.iter().any(calculates),
        Json::Object(o) => o.values().any(calculates),
        _ => false,
    }
}

/// A value whose type is certain from how it is written.
fn untyped(value: &Json) -> Result<(&'static str, Json), String> {
    let text = value.as_str().map(str::trim).unwrap_or_default();
    // A color's name could be anything's.
    if (text.starts_with('#') || text.ends_with(')')) && SpaceColor::parse_css(text).is_some() {
        return Ok(("color", color(value)));
    }
    let size = dimension(value);
    if size.is_object() && (text.ends_with("px") || text.ends_with("rem")) {
        return Ok(("dimension", size));
    }
    if text.contains('{') {
        return Err("combines tokens or calculates with them; write out the result".into());
    }
    Err("has no type, and its value could be of several".into())
}

fn plain(name: &str) -> String {
    name.to_ascii_lowercase().replace(['-', '_', ' '], "")
}

fn is_shadow(kind: &str) -> bool {
    ["shadow", "boxshadow"].contains(&plain(kind).as_str())
}

fn typed(written: &str, value: &Json, path: &[&str]) -> Result<(&'static str, Json), String> {
    let kind = plain(written);
    let line_height = |s: &str| plain(s).trim_end_matches('s').ends_with("lineheight");
    Ok(match kind.as_str() {
        k if line_height(k) || (k == "size" && path.iter().any(|p| line_height(p))) => {
            line_height_value(value)
        }
        k if k.ends_with("color") || k == "colors" => ("color", color(value)),
        "dimension" | "size" | "sizes" | "sizing" | "space" | "spacing" | "gap" | "padding"
        | "margin" | "width" | "height" | "radius" | "borderradius" | "borderwidth"
        | "fontsize" | "fontsizes" | "letterspacing" | "paragraphspacing" | "paragraphindent"
        | "breakpoint" => ("dimension", dimension(value)),
        "fontfamily" | "fontfamilies" => ("fontFamily", value.clone()),
        "fontweight" | "fontweights" => ("fontWeight", weight(value)),
        "opacity" => ("number", opacity(value)),
        "number" | "zindex" => ("number", number(value)),
        "duration" | "time" => ("duration", duration(value)?),
        "typography" => ("typography", typography(value)),
        _ if is_shadow(written) => ("shadow", shadows(value)?),
        "border" => ("border", border(value)?),
        _ => return Err(format!("type `{written}` has no DTCG type")),
    })
}

fn color(value: &Json) -> Json {
    let color = value.as_str().and_then(|s| SpaceColor::parse_css(s.trim()));
    color.map_or_else(|| value.clone(), |c| dtcg_space_color(&c))
}

fn parse(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

/// A size without a unit is in px, and so is one in the points of a phone.
fn dimension(value: &Json) -> Json {
    let size = |value: f64, unit: &str| json!({ "value": value, "unit": unit });
    match value {
        Json::Number(n) => size(n.as_f64().unwrap_or_default(), "px"),
        Json::String(s) => {
            let s = s.trim();
            if let Some(n) = s.strip_suffix("rem").and_then(parse) {
                return size(n, "rem");
            }
            let bare = ["px", "pt", "dp", "sp"]
                .iter()
                .find_map(|u| s.strip_suffix(u));
            parse(bare.unwrap_or(s)).map_or_else(|| value.clone(), |n| size(n, "px"))
        }
        _ => value.clone(),
    }
}

fn number(value: &Json) -> Json {
    let n = value.as_str().and_then(parse);
    n.map_or_else(|| value.clone(), |n| json!(n))
}

fn percent(value: &Json) -> Option<f64> {
    let n = parse(value.as_str()?.trim().strip_suffix('%')?)?;
    Some(n / 100.0)
}

/// From 0 to 1. More than 1 can only be a percentage.
fn opacity(value: &Json) -> Json {
    let value = percent(value).map_or_else(|| number(value), |n| json!(n));
    match value.as_f64() {
        Some(n) if n > 1.0 => json!(n / 100.0),
        _ => value,
    }
}

/// A multiple of the font size, or a height in px. Without a unit, no text has
/// lines more than a few times its size, or only a few px high.
fn line_height_value(value: &Json) -> (&'static str, Json) {
    if let Some(n) = percent(value) {
        return ("number", json!(n));
    }
    let n = number(value);
    match n.as_f64() {
        Some(multiple) if multiple <= 4.0 => ("number", n),
        _ => ("dimension", dimension(value)),
    }
}

fn weight(value: &Json) -> Json {
    number(value)
}

fn duration(value: &Json) -> Result<Json, String> {
    let text = value.as_str().unwrap_or_default().trim();
    for unit in ["ms", "s"] {
        if let Some(n) = text.strip_suffix(unit).and_then(parse) {
            return Ok(json!({ "value": n, "unit": unit }));
        }
    }
    Err("a duration needs a unit, `ms` or `s`".into())
}

/// One part of a composite: an alias, or converted.
fn part(value: &Json, convert: impl Fn(&Json) -> Json) -> Json {
    match value.as_str().filter(|_| is_alias(value)) {
        Some(text) => alias(text),
        None => convert(value),
    }
}

fn typography(value: &Json) -> Json {
    let Json::Object(given) = value else {
        return value.clone();
    };
    let mut out = Map::new();
    for (key, value) in given {
        let value = match key.as_str() {
            "fontFamily" => part(value, Json::clone),
            "fontWeight" => part(value, weight),
            "fontSize" | "letterSpacing" => part(value, dimension),
            "lineHeight" => part(value, |v| line_height_value(v).1),
            // Tokens Studio's `textCase` and so on are not in DTCG.
            _ => continue,
        };
        // Screens doesn't use it, and `5%` isn't a dimension.
        if key == "letterSpacing" && !value.is_object() && !is_alias(&value) {
            continue;
        }
        out.insert(key.clone(), value);
    }
    Json::Object(out)
}

fn shadows(value: &Json) -> Result<Json, String> {
    match value {
        Json::Array(list) => Ok(Json::Array(
            list.iter().map(shadow).collect::<Result<_, _>>()?,
        )),
        one => shadow(one),
    }
}

fn shadow(value: &Json) -> Result<Json, String> {
    let Json::Object(given) = value else {
        return Err("a shadow must have its parts apart".into());
    };
    let whole = |o: &Json| [json!(1), json!(100)].contains(o);
    if given.get("opacity").is_some_and(|o| !whole(o)) {
        return Err("a shadow's opacity has to be in its color".into());
    }
    let size = |keys: [&str; 2]| {
        let found = keys.iter().find_map(|k| given.get(*k));
        part(found.unwrap_or(&json!(0)), dimension)
    };
    let mut out = json!({
        "color": part(given.get("color").ok_or("a shadow needs a color")?, color),
        "offsetX": size(["offsetX", "x"]),
        "offsetY": size(["offsetY", "y"]),
        "blur": size(["blur", "radius"]),
        "spread": size(["spread", "spread"]),
    });
    if given.get("type").is_some_and(|t| t == "innerShadow")
        || given.get("inset") == Some(&json!(true))
    {
        out["inset"] = json!(true);
    }
    Ok(out)
}

fn border(value: &Json) -> Result<Json, String> {
    let get = |key: &str| value.get(key).ok_or(format!("a border needs a {key}"));
    Ok(json!({
        "color": part(get("color")?, color),
        "width": part(get("width")?, dimension),
        "style": part(get("style")?, Json::clone),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(token: Json) -> Result<Json, String> {
        let (doc, skipped) = to_dtcg(&json!({ "t": token }));
        match skipped.first() {
            Some((_, reason)) => Err(reason.clone()),
            None => Ok(doc["t"].clone()),
        }
    }

    #[test]
    fn values_and_older_types_are_converted() {
        let px = |n: f64| json!({ "value": n, "unit": "px" });
        for (written, given, kind, wanted) in [
            ("size", json!(2), "dimension", px(2.0)),
            ("spacing", json!("4"), "dimension", px(4.0)),
            ("borderRadius", json!("9px"), "dimension", px(9.0)),
            ("fontSizes", json!("16sp"), "dimension", px(16.0)),
            (
                "sizing",
                json!("1.5rem"),
                "dimension",
                json!({ "value": 1.5, "unit": "rem" }),
            ),
            ("fontWeights", json!("600"), "fontWeight", json!(600.0)),
            (
                "fontWeight",
                json!("Semi Bold"),
                "fontWeight",
                json!("Semi Bold"),
            ),
            ("fontFamilies", json!("Inter"), "fontFamily", json!("Inter")),
            ("lineHeights", json!("150%"), "number", json!(1.5)),
            ("lineHeights", json!("1.4"), "number", json!(1.4)),
            ("lineHeights", json!("16"), "dimension", px(16.0)),
            ("opacity", json!(50), "number", json!(0.5)),
            ("opacity", json!("8%"), "number", json!(0.08)),
            ("z-index", json!(10), "number", json!(10)),
            (
                "duration",
                json!("150ms"),
                "duration",
                json!({ "value": 150.0, "unit": "ms" }),
            ),
        ] {
            let got = value(json!({ "value": given, "type": written })).unwrap();
            assert_eq!(
                (&got["$type"], &got["$value"]),
                (&json!(kind), &wanted),
                "{written} {given}"
            );
        }
        let got = value(json!({ "value": "transparent", "type": "background-color" })).unwrap();
        assert_eq!(
            (&got["$type"], &got["$value"]["alpha"]),
            (&json!("color"), &json!(0.0))
        );
        // Orbit has its line heights among the sizes.
        let (doc, _) =
            to_dtcg(&json!({ "line-height": { "text": { "value": 1.4, "type": "size" } } }));
        assert_eq!(doc["line-height"]["text"]["$type"], "number");
    }

    #[test]
    fn aliases_and_descriptions_are_kept() {
        let got =
            value(json!({ "value": "{color.red.value}", "type": "box-shadow", "comment": "Old" }));
        assert_eq!(
            got.unwrap(),
            json!({ "$value": "{color.red}", "$description": "Old" })
        );
        let text = json!({
            "fontFamily": "{font.sans}", "fontSize": "12", "lineHeight": "150%",
            "letterSpacing": "5%", "textCase": "none"
        });
        let got =
            value(json!({ "value": text, "type": "typography", "description": "D" })).unwrap();
        assert_eq!(
            got["$value"],
            json!({ "fontFamily": "{font.sans}", "fontSize": { "value": 12.0, "unit": "px" }, "lineHeight": 1.5 })
        );
        assert_eq!(got["$description"], "D");
        let shadow = json!([{ "x": "0", "y": "1", "blur": "2", "spread": "0", "color": "{ink}", "type": "innerShadow" }]);
        let got = value(json!({ "value": shadow, "type": "boxShadow" })).unwrap();
        assert_eq!(got["$value"][0]["offsetY"]["value"], 1.0);
        assert_eq!(
            (&got["$value"][0]["color"], &got["$value"][0]["inset"]),
            (&json!("{ink}"), &json!(true))
        );
    }

    #[test]
    fn only_a_certain_type_is_added() {
        for (given, kind) in [
            ("#fff", "color"),
            ("rgb(0, 0, 0)", "color"),
            ("4px", "dimension"),
        ] {
            assert_eq!(value(json!({ "value": given })).unwrap()["$type"], kind);
        }
        for given in [
            json!("red"),
            json!(16),
            json!("16"),
            json!("Inter"),
            json!(true),
        ] {
            let e = value(json!({ "value": given })).unwrap_err();
            assert!(e.contains("no type"), "{e}");
        }
    }

    #[test]
    fn what_cannot_be_converted_says_why() {
        for (token, why) in [
            (
                json!({ "value": "{space.1} * 2", "type": "spacing" }),
                "calculates",
            ),
            (
                json!({ "value": "linear-gradient({a}, {b})", "type": "color" }),
                "calculates",
            ),
            (json!({ "value": "{a} {b}" }), "calculates"),
            (json!({ "value": null, "type": "size" }), "no value"),
            (json!({ "value": "x", "type": "asset" }), "`asset`"),
            (json!({ "value": 150, "type": "duration" }), "unit"),
            (
                json!({ "value": "0 1px #000", "type": "boxShadow" }),
                "parts",
            ),
            (
                json!({ "value": "#000", "type": "color", "opacity": 50 }),
                "opacity",
            ),
        ] {
            let e = value(token).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
        let (doc, skipped) = to_dtcg(&json!({
            "$themes": { "a": { "value": "#fff" } },
            "0.5": { "value": "1px" },
            "value": { "value": { "ink": { "value": "#000" } } },
            "group": { "comment": "About it", "a": { "value": "#111" } }
        }));
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].0 == "0.5" && skipped[0].1.contains("name"));
        assert!(doc["value"]["value"]["ink"]["$value"].is_object());
        assert_eq!(doc.as_object().unwrap().len(), 2);
    }
}
