//! Motion tokens: durations, easing curves and transitions.

use screens_core::edit::{create_tokens, set_tokens};
use screens_core::project::Project;
use screens_core::validate::validate_project;
use screens_core::{Diagnostic, Severity};
use serde_json::{Value, json};
use std::path::Path;

fn write(root: &Path, path: &str, doc: Value) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, doc.to_string()).unwrap();
}

/// A project with these motion tokens, a color, and `dark` as another mode.
fn project(motion: Value, dark: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(
        dir.path(),
        "tokens/base.tokens.json",
        json!({ "color": { "$type": "color", "ink": { "$value": "#111111" } }, "motion": motion }),
    );
    write(dir.path(), "tokens/dark.tokens.json", dark);
    write(
        dir.path(),
        "tokens/t.resolver.json",
        json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
            "modifiers": { "color-mode": {
                "contexts": { "light": [], "dark": [{ "$ref": "dark.tokens.json" }] },
                "default": "light"
            } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/color-mode" }]
        }),
    );
    let project = Project::open(dir.path()).unwrap();
    (dir, project)
}

fn motion_warnings(project: &Project) -> Vec<Diagnostic> {
    let all = validate_project(project);
    all.into_iter()
        .filter(|d| d.code == "token-motion")
        .collect()
}

fn good() -> Value {
    json!({
        "fast": { "$type": "duration", "$value": { "value": 150, "unit": "ms" } },
        "slow": { "$type": "duration", "$value": { "value": 0.4, "unit": "s" } },
        "old": { "$type": "duration", "$value": "200ms" },
        "quick": { "$value": "{motion.fast}" },
        // An overshoot: y can go past 0 and 1.
        "bounce": { "$type": "cubicBezier", "$value": [0.3, -0.5, 0.7, 1.6] },
        "enter": { "$type": "transition", "$value": {
            "duration": "{motion.quick}", "delay": { "value": 50, "unit": "ms" }, "timingFunction": "{motion.bounce}"
        } },
        "leave": { "$type": "transition", "$value": { "duration": "{motion.old}", "timingFunction": [0, 0, 1, 1] } }
    })
}

#[test]
fn values_resolve_through_aliases() {
    let (_dir, project) = project(good(), json!({}));
    let t = &project.tokens;
    assert_eq!(t.duration("motion.quick").unwrap(), 150.0);
    assert_eq!(t.duration("motion.slow").unwrap(), 400.0);
    assert_eq!(t.duration("motion.old").unwrap(), 200.0);
    let enter = t.transition("motion.enter").unwrap();
    assert_eq!((enter.duration, enter.delay), (150.0, 50.0));
    assert_eq!(enter.timing_function, [0.3, -0.5, 0.7, 1.6]);
    assert_eq!(t.transition("motion.leave").unwrap().delay, 0.0);
    assert!(t.duration("color.ink").is_err());
    assert_eq!(motion_warnings(&project), []);
}

#[test]
fn a_value_that_cannot_be_used_is_a_warning() {
    for (value, why) in [
        (
            json!({ "$type": "duration", "$value": "zippy" }),
            "`zippy` is not a duration",
        ),
        (
            json!({ "$type": "duration", "$value": 150 }),
            "expected a duration",
        ),
        (
            json!({ "$type": "duration", "$value": { "value": 150 } }),
            "needs a `unit`",
        ),
        (
            json!({ "$type": "duration", "$value": { "value": 1, "unit": "min" } }),
            "unsupported unit `min`",
        ),
        (
            json!({ "$type": "duration", "$value": { "value": -5, "unit": "ms" } }),
            "less than 0",
        ),
        (
            json!({ "$type": "duration", "$value": "{color.ink}" }),
            "refers to `color.ink`, which is a color",
        ),
        (
            json!({ "$type": "cubicBezier", "$value": [2, 0] }),
            "four numbers",
        ),
        (
            json!({ "$type": "cubicBezier", "$value": [0, 0, 1.2, 1] }),
            "from 0 to 1",
        ),
        (
            json!({ "$type": "transition", "$value": "{motion.fast}" }),
            "which is a duration",
        ),
        (
            json!({ "$type": "transition", "$value": { "duration": "1s" } }),
            "needs a `timingFunction`",
        ),
        (
            json!({ "$type": "transition", "$value": { "duration": "1s", "delay": "soon", "timingFunction": [0, 0, 1, 1] } }),
            "`delay`: `soon`",
        ),
        (
            json!({ "$type": "transition", "$value": { "duration": "{color.ink}", "timingFunction": [0, 0, 1, 1] } }),
            "needs a duration, and `color.ink` is a color",
        ),
    ] {
        let mut motion = good();
        motion["bad"] = value;
        // Only the token that is wrong is named, not this one.
        motion["same"] = json!({ "$value": "{motion.bad}" });
        let (_dir, project) = project(motion, json!({}));
        let found = motion_warnings(&project);
        assert_eq!(found.len(), 1, "{why}: {found:#?}");
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(found[0].file.as_deref(), Some("tokens/base.tokens.json"));
        assert!(found[0].message.contains("`motion.bad`"), "{}", found[0]);
        assert!(found[0].message.contains(why), "{why}: {}", found[0]);
    }
}

#[test]
fn a_transition_is_not_blamed_for_its_parts() {
    let mut motion = good();
    motion["fast"]["$value"] = json!("zippy");
    motion["lost"] = json!({ "$type": "transition", "$value": { "duration": "{motion.gone}", "timingFunction": [0, 0, 1, 1] } });
    let (_dir, project) = project(motion, json!({}));
    let found = motion_warnings(&project);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].message.contains("`motion.fast`"), "{}", found[0]);
    // One that doesn't exist is an error already.
    let all = validate_project(&project);
    assert!(
        all.iter()
            .any(|d| d.code == "token" && d.message.contains("motion.gone"))
    );
}

#[test]
fn a_problem_in_one_mode_names_it() {
    let dark = json!({ "motion": { "fast": { "$type": "duration", "$value": "zippy" } } });
    let (_dir, project) = project(good(), dark);
    let found = motion_warnings(&project);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].modes["color-mode"], "dark");
    assert_eq!(found[0].file.as_deref(), Some("tokens/dark.tokens.json"));
}

#[test]
fn edits_refuse_values_that_cannot_be_used() {
    let (_dir, mut project) = project(good(), json!({}));
    let tokens = |path: &str, value: Value| [(path.to_owned(), value)].into_iter().collect();
    let bad = json!({ "$type": "duration", "$value": { "value": -5, "unit": "ms" } });
    assert!(create_tokens(&mut project, &tokens("motion.bad", bad)).is_err());
    let (_dir, mut project) = self::project(good(), json!({}));
    let bad = json!({ "$value": [2, 0, 1, 1] });
    assert!(set_tokens(&mut project, &tokens("motion.bounce", bad)).is_err());
    let (_dir, mut project) = self::project(good(), json!({}));
    let longer = json!({ "$value": { "value": 300, "unit": "ms" } });
    set_tokens(&mut project, &tokens("motion.fast", longer)).unwrap();
    assert_eq!(project.tokens.duration("motion.quick").unwrap(), 300.0);
}
