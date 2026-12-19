//! The JSON command set. Each request is `{"cmd": "...", ...}`; each reply is
//! `{"ok": true, ...}` or `{"ok": false, "error": "..."}`.

use screens_core::a11y::{accessibility_tree, check_screen};
use screens_core::display::display_list;
use screens_core::edit;
use screens_core::project::Project;
use screens_core::resolve::{ResolvedScreen, resolve_screen_with};
use screens_core::validate::{validate_project_with, validate_screen_with};
use screens_render::{RenderOptions, Renderer, SkiaRasterRenderer};
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Session {
    pub project: Project,
    pub fonts: SkiaRasterRenderer,
    fingerprint: u64,
}

impl Session {
    pub fn open(path: &Path) -> Result<Session, String> {
        let project = Project::open(path).map_err(|e| e.to_string())?;
        let fingerprint = fingerprint(&project.root);
        Ok(Session {
            project,
            fonts: SkiaRasterRenderer::new(),
            fingerprint,
        })
    }

    pub fn resolve(
        &self,
        screen: &str,
    ) -> Result<(ResolvedScreen, Vec<screens_core::Diagnostic>), String> {
        resolve_screen_with(&self.project, screen, &self.fonts)
            .ok_or_else(|| format!("screen `{screen}` does not exist"))
    }

    fn reload(&mut self) -> Result<(), String> {
        self.project = Project::open(&self.project.root).map_err(|e| e.to_string())?;
        self.fingerprint = fingerprint(&self.project.root);
        Ok(())
    }

    pub fn handle(&mut self, request: &Json) -> Json {
        match self.dispatch(request) {
            Ok(mut reply) => {
                if let Some(obj) = reply.as_object_mut() {
                    obj.insert("ok".into(), Json::Bool(true));
                }
                reply
            }
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }

    fn dispatch(&mut self, req: &Json) -> Result<Json, String> {
        let s = |key: &str| {
            req.get(key)
                .and_then(Json::as_str)
                .ok_or_else(|| format!("missing string `{key}`"))
        };
        let n = |key: &str| {
            req.get(key)
                .and_then(Json::as_f64)
                .ok_or_else(|| format!("missing number `{key}`"))
        };
        let cmd = s("cmd")?;
        match cmd {
            "project" => {
                let p = &self.project;
                let screens: Vec<Json> = p
                    .screens
                    .values()
                    .map(|s| json!({ "id": s.doc.id, "name": s.doc.name, "file": s.path, "width": s.doc.width, "height": s.doc.height }))
                    .collect();
                let components: Vec<Json> = p
                    .components
                    .values()
                    .map(|c| json!({ "id": c.doc.id, "name": c.doc.name, "file": c.path, "props": c.doc.props, "code": c.doc.code }))
                    .collect();
                Ok(
                    json!({ "name": p.manifest.name, "root": p.root, "screens": screens, "components": components }),
                )
            }
            // Everything the canvas needs to show one screen.
            "screen" => {
                let id = s("screen")?;
                let (resolved, _) = self.resolve(id)?;
                let raw = &self.project.screens[id].doc;
                let diagnostics = validate_screen_with(&self.project, id, &self.fonts);
                Ok(json!({
                    "screen": resolved,
                    "document": raw,
                    "readingOrder": accessibility_tree(&resolved),
                    "diagnostics": diagnostics,
                }))
            }
            "validate" => {
                Ok(json!({ "diagnostics": validate_project_with(&self.project, &self.fonts) }))
            }
            "a11y" => {
                let (resolved, _) = self.resolve(s("screen")?)?;
                Ok(json!({
                    "readingOrder": accessibility_tree(&resolved),
                    "diagnostics": check_screen(&resolved, &self.project.manifest.rules),
                }))
            }
            "hit" => {
                let (resolved, _) = self.resolve(s("screen")?)?;
                Ok(json!({ "node": edit::hit_test(&resolved, n("x")?, n("y")?) }))
            }
            "move" => {
                edit::move_node(
                    &mut self.project,
                    s("screen")?,
                    s("node")?,
                    n("dx")?,
                    n("dy")?,
                )
                .map_err(|e| e.to_string())?;
                self.fingerprint = fingerprint(&self.project.root);
                Ok(json!({}))
            }
            "set" => {
                let value = req.get("value").cloned().unwrap_or(Json::Null);
                edit::set_field(
                    &mut self.project,
                    s("screen")?,
                    s("node")?,
                    s("field")?,
                    value,
                )
                .map_err(|e| e.to_string())?;
                self.fingerprint = fingerprint(&self.project.root);
                Ok(json!({}))
            }
            "tokens" => {
                let t = &self.project.tokens;
                let rows: Vec<Json> = t
                    .tokens
                    .keys()
                    .map(|path| {
                        let kind = t.kind_of(path).ok().flatten();
                        let value = match kind.as_deref() {
                            Some("color") => t.color(path).ok().map(|c| json!(c.to_hex())),
                            Some("dimension") => t.dimension(path).ok().map(|v| json!(v)),
                            _ => None,
                        };
                        json!({ "path": path, "type": kind, "value": value })
                    })
                    .collect();
                Ok(json!({ "tokens": rows }))
            }
            // Picks up edits made by agents, the CLI or git.
            "reload_if_changed" => {
                let now = fingerprint(&self.project.root);
                let changed = now != self.fingerprint;
                if changed {
                    self.reload()?;
                }
                Ok(json!({ "changed": changed }))
            }
            "export_png" => {
                let id = s("screen")?;
                let (resolved, _) = self.resolve(id)?;
                let list = display_list(&resolved);
                let opts = RenderOptions {
                    scale: n("scale").unwrap_or(2.0) as f32,
                    assets_root: self.project.root.clone(),
                };
                let png = self
                    .fonts
                    .render_png(&list, &opts)
                    .map_err(|e| e.to_string())?;
                let out = PathBuf::from(s("path")?);
                std::fs::write(&out, png).map_err(|e| e.to_string())?;
                Ok(json!({ "written": out }))
            }
            other => Err(format!("unknown command `{other}`")),
        }
    }
}

/// Changes whenever a project file is added, removed or modified.
fn fingerprint(root: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut stack = vec![root.to_path_buf()];
    let mut entries = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in read.flatten() {
            let path = e.path();
            let name = e.file_name();
            if name.to_string_lossy().starts_with('.') || name == "target" || name == "node_modules"
            {
                continue;
            }
            if path.is_dir() {
                if dir == root || path.parent().is_some_and(|p| p.parent() == Some(root)) {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|x| x == "json") {
                let meta = e.metadata().ok();
                let modified = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                entries.push((path, modified, meta.map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    entries.sort();
    entries.hash(&mut h);
    h.finish()
}
