//! The starter project: tokens, components, templates and three screens, built
//! into the library from `examples/starter.screens`.

const FILES: &[(&str, &str)] = &[
    (
        "screens.json",
        include_str!("../../../../examples/starter.screens/screens.json"),
    ),
    (
        "tokens/base.tokens.json",
        include_str!("../../../../examples/starter.screens/tokens/base.tokens.json"),
    ),
    (
        "tokens/starter.resolver.json",
        include_str!("../../../../examples/starter.screens/tokens/starter.resolver.json"),
    ),
    (
        "tokens/color-mode/dark.tokens.json",
        include_str!("../../../../examples/starter.screens/tokens/color-mode/dark.tokens.json"),
    ),
    (
        "tokens/density/compact.tokens.json",
        include_str!("../../../../examples/starter.screens/tokens/density/compact.tokens.json"),
    ),
    (
        "components/button.json",
        include_str!("../../../../examples/starter.screens/components/button.json"),
    ),
    (
        "components/list-group.json",
        include_str!("../../../../examples/starter.screens/components/list-group.json"),
    ),
    (
        "components/list-row.json",
        include_str!("../../../../examples/starter.screens/components/list-row.json"),
    ),
    (
        "components/nav-bar.json",
        include_str!("../../../../examples/starter.screens/components/nav-bar.json"),
    ),
    (
        "screens/home.json",
        include_str!("../../../../examples/starter.screens/screens/home.json"),
    ),
    (
        "screens/settings.json",
        include_str!("../../../../examples/starter.screens/screens/settings.json"),
    ),
    (
        "screens/whats-new.json",
        include_str!("../../../../examples/starter.screens/screens/whats-new.json"),
    ),
    (
        "templates/form.json",
        include_str!("../../../../examples/starter.screens/templates/form.json"),
    ),
    (
        "templates/list.json",
        include_str!("../../../../examples/starter.screens/templates/list.json"),
    ),
];

/// The starter project's files for a project called `name`, as paths relative to
/// the project folder and their contents. Writing them is up to the caller;
/// [`super::create`] does it without overwriting anything.
pub fn files(name: &str) -> impl Iterator<Item = (&'static str, String)> {
    let name = format!("\"name\": {}", serde_json::Value::from(name));
    FILES
        .iter()
        .map(move |(rel, contents)| (*rel, contents.replacen("\"name\": \"Starter\"", &name, 1)))
}
