//! `examples/multi-brand.screens`: brands as a token collection. `validate`
//! changes one collection at a time, so these check a brand together with the
//! other collections.

use screens_core::a11y::check_screen_in;
use screens_core::color::contrast_ratio;
use screens_core::model::Modes;
use screens_core::project::Project;
use screens_core::resolve::{EstimateMeasurer, resolve_screen_in};
use screens_core::validate::{check_text_fit, validate_project};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/multi-brand.screens"
);

/// Every combination of every collection's modes.
fn combinations(project: &Project) -> Vec<Modes> {
    let mut all = vec![Modes::new()];
    for c in project.modes.settable() {
        all = all
            .iter()
            .flat_map(|chosen| {
                c.modes.iter().map(|mode| {
                    let mut chosen = chosen.clone();
                    chosen.insert(c.name.clone(), mode.clone());
                    chosen
                })
            })
            .collect();
    }
    all
}

#[test]
fn the_example_has_brands_and_no_problems() {
    let project = Project::open(EXAMPLE).unwrap();
    assert!(project.modes.collection("brand").unwrap().modes.len() >= 2);
    let diags = validate_project(&project);
    assert!(diags.is_empty(), "{diags:#?}");
}

#[test]
fn every_screen_passes_in_every_combination_of_modes() {
    let project = Project::open(EXAMPLE).unwrap();
    // Two brands, light and dark, and two densities.
    assert!(combinations(&project).len() >= 8);
    for modes in combinations(&project) {
        for (id, screen) in &project.screens {
            let breakpoints = screen.doc.breakpoints.keys().map(|b| Some(b.as_str()));
            for breakpoint in std::iter::once(None).chain(breakpoints) {
                let (resolved, mut found) =
                    resolve_screen_in(&project, id, breakpoint, &modes, &EstimateMeasurer).unwrap();
                assert_eq!(resolved.modes, modes);
                found.extend(check_screen_in(&project, &resolved));
                let logo = resolved.walk().into_iter().find(|(n, _)| n.id == "logo");
                let (logo, _) = logo.unwrap();
                let (file, label) = (logo.src.as_ref().unwrap(), logo.a11y.label.as_ref());
                assert!(project.root.join(file).is_file(), "{file}");
                // The file, its name and the modes all say the same brand.
                assert_eq!(label.unwrap().to_lowercase(), modes["brand"]);
                let page = &modes["color-mode"];
                let wanted = format!("assets/logos/{}-on-{page}.png", modes["brand"]);
                assert_eq!(*file, wanted);
                found.extend(check_text_fit(&resolved, &EstimateMeasurer));
                assert!(
                    found.is_empty(),
                    "{id} at {breakpoint:?} in {modes:?}: {found:#?}"
                );
            }
        }
    }
}

/// No screen shows a pressed button, so checking the screens misses it.
#[test]
fn text_on_the_accent_passes_aa_in_every_combination_of_modes() {
    let project = Project::open(EXAMPLE).unwrap();
    for modes in combinations(&project) {
        let tokens = project.tokens_in(&modes);
        let text = tokens.color("color.text.onAccent").unwrap();
        for accent in ["color.accent.default", "color.accent.pressed"] {
            let ratio = contrast_ratio(text, tokens.color(accent).unwrap());
            assert!(ratio >= 4.5, "{accent} in {modes:?}: {ratio:.2}");
        }
    }
}

/// Light and dark pick a step of the brand's palette. If either collection set
/// what the other does, one would undo the other.
#[test]
fn brand_and_color_mode_never_set_the_same_token() {
    let project = Project::open(EXAMPLE).unwrap();
    let mut accents = std::collections::BTreeSet::new();
    for path in project.tokens.tokens.keys() {
        let by = project.modes.changed_by(path);
        assert!(
            !(by.contains_key("brand") && by.contains_key("color-mode")),
            "{path} is set by both"
        );
    }
    for modes in combinations(&project) {
        let accent = project.tokens_in(&modes).color("color.accent.default");
        accents.insert(accent.unwrap().to_hex());
    }
    let brands = project.modes.collection("brand").unwrap().modes.len();
    assert_eq!(
        accents.len(),
        brands * 2,
        "one per brand, in light and dark"
    );
}
