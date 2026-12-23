//! `screens bench`: times the core on a large generated project, so
//! performance regressions show up in CI.

use anyhow::{Result, bail};
use screens_core::Project;
use screens_core::display::display_list;
use screens_core::model::Modes;
use screens_core::resolve::resolve_screen_at;
use screens_core::validate::validate_project_with;
use screens_render::canvas::ScreenCache;
use screens_render::{RenderOptions, Renderer, SkiaRasterRenderer};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Instant;

/// Median milliseconds for each stage over the whole project.
#[derive(Serialize, Debug)]
pub struct Results {
    pub screens: usize,
    pub layers_per_screen: usize,
    pub iterations: usize,
    pub load_ms: f64,
    pub layout_ms: f64,
    pub validate_ms: f64,
    pub render_ms: f64,
    /// Getting every screen ready to draw on a canvas again after an edit to
    /// one of them.
    pub redraw_ms: f64,
}

impl Results {
    pub fn stages(&self) -> [(&'static str, f64); 5] {
        [
            ("load_ms", self.load_ms),
            ("layout_ms", self.layout_ms),
            ("validate_ms", self.validate_ms),
            ("render_ms", self.render_ms),
            ("redraw_ms", self.redraw_ms),
        ]
    }
}

/// Writes the starter project plus `screens` generated screens of about
/// `layers` layers each: nested auto layout cards with token-styled text and
/// component instances, like real screens. The titles are translated into one
/// language, as validation lays every screen out again in each.
pub fn generate(dir: &Path, screens: usize, layers: usize) -> Result<()> {
    crate::init::write_starter(dir, "Benchmark")?;
    // Each card is 4 layers: frame, title, body, button instance.
    let cards = (layers / 4).max(1);
    std::fs::create_dir_all(dir.join("strings"))?;
    for (locale, word) in [("en", "Card"), ("de", "Karte")] {
        let mut file = serde_json::Map::from_iter([("@@locale".to_owned(), json!(locale))]);
        file.extend((0..cards).map(|c| (format!("card_{c}"), json!(format!("{word} {c}")))));
        std::fs::write(
            dir.join("strings").join(format!("{locale}.arb")),
            serde_json::to_string_pretty(&file)?,
        )?;
    }
    for s in 0..screens {
        let children: Vec<Value> = (0..cards)
            .map(|c| {
                json!({
                    "id": format!("card-{c}"),
                    "type": "frame",
                    "width": "fill",
                    "fill": "{color.surface.subtle}",
                    "radius": "{radius.md}",
                    "layout": { "direction": "column", "gap": "{space.sm}", "padding": "{space.md}" },
                    "children": [
                        { "id": format!("title-{c}"), "type": "text", "width": "fill", "text": format!("{{strings.card_{c}}}"),
                          "style": { "typography": "{typography.label}", "color": "{color.text.primary}" } },
                        { "id": format!("body-{c}"), "type": "text", "width": "fill",
                          "text": "Some supporting text that wraps onto a second line in a narrow card.",
                          "style": { "typography": "{typography.body}", "color": "{color.text.secondary}" } },
                        { "id": format!("action-{c}"), "type": "instance", "component": "button", "width": "fill",
                          "props": { "label": format!("Open {c}"), "variant": "secondary" } }
                    ]
                })
            })
            .collect();
        let doc = json!({
            "format": "screens/0",
            "id": format!("bench-{s}"),
            "name": format!("Bench {s}"),
            "width": 390.0,
            "height": 844.0,
            "fill": "{color.surface.default}",
            "children": [{
                "id": "page", "type": "frame", "width": 390.0, "height": "hug",
                "layout": { "direction": "column", "gap": "{space.md}", "padding": "{space.lg}" },
                "children": children
            }]
        });
        std::fs::write(
            dir.join("screens").join(format!("bench-{s}.json")),
            serde_json::to_string_pretty(&doc)?,
        )?;
    }
    Ok(())
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn time<T>(f: impl FnOnce() -> Result<T>) -> Result<(T, f64)> {
    let start = Instant::now();
    let out = f()?;
    Ok((out, start.elapsed().as_secs_f64() * 1000.0))
}

/// Runs each stage `iterations` times over the project at `dir`.
pub fn run(dir: &Path, screens: usize, layers: usize, iterations: usize) -> Result<Results> {
    let mut renderer = SkiaRasterRenderer::for_project(dir);
    let (mut load, mut layout, mut validate, mut render) = (vec![], vec![], vec![], vec![]);
    let mut redraw = vec![];
    for _ in 0..iterations.max(1) {
        let (project, ms) = time(|| Ok(Project::open(dir)?))?;
        load.push(ms);
        let ids: Vec<String> = project.screens.keys().cloned().collect();

        let (resolved, ms) = time(|| {
            ids.iter()
                .map(|id| Ok(resolve_screen_at(&project, id, None, &renderer)?.0))
                .collect::<Result<Vec<_>>>()
        })?;
        layout.push(ms);

        let (diags, ms) = time(|| Ok(validate_project_with(&project, &renderer)))?;
        validate.push(ms);
        if let Some(d) = diags
            .iter()
            .find(|d| d.severity == screens_core::model::Severity::Error)
        {
            bail!("the generated project should be valid, but: {d}");
        }

        let opts = RenderOptions {
            scale: 1.0,
            assets_root: project.root.clone(),
        };
        let (_, ms) = time(|| {
            for r in &resolved {
                renderer.render_png(&display_list(r), &opts)?;
            }
            Ok(())
        })?;
        render.push(ms);

        let mut edited = project.clone();
        if let Some(screen) = edited.screens.get_mut("bench-0") {
            screen.doc.children.pop();
        }
        let mut cache = ScreenCache::default();
        let modes = Modes::new();
        let mut frames = |project: &Project, version| {
            let mut drawing = cache.begin(project, version, &renderer, &modes, None, true);
            Ok(drawing.all_screens()?)
        };
        frames(&edited, 0)?;
        let (_, ms) = time(|| frames(&project, 1))?;
        redraw.push(ms);
    }
    Ok(Results {
        screens,
        layers_per_screen: layers,
        iterations: iterations.max(1),
        load_ms: median(load),
        layout_ms: median(layout),
        validate_ms: median(validate),
        render_ms: median(render),
        redraw_ms: median(redraw),
    })
}

/// Stages slower than their budget in `budgets` (`{"load_ms": 500, ...}`).
pub fn over_budget(results: &Results, budgets: &Value) -> Vec<String> {
    results
        .stages()
        .iter()
        .filter_map(|(name, ms)| {
            let budget = budgets.get(*name)?.as_f64()?;
            (*ms > budget).then(|| format!("{name}: {ms:.1} ms is over its {budget} ms budget"))
        })
        .collect()
}
