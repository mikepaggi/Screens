use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use systems_core::components::{Edit, UpdatePlan, read};

type Files = BTreeMap<String, Vec<u8>>;

fn sample() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/cards");
    for dir in ["components", "assets", "tokens"] {
        fs::create_dir(temp.path().join(dir)).unwrap();
        for item in fs::read_dir(from.join(dir)).unwrap() {
            let file = item.unwrap();
            let to = temp.path().join(dir).join(file.file_name());
            fs::copy(file.path(), to).unwrap();
        }
    }
    // Files that an update must leave alone.
    fs::write(temp.path().join("tokens/theme.resolver.json"), RESOLVER).unwrap();
    fs::write(temp.path().join("systems.build.json"), "{ \"keep\":  1 }").unwrap();
    temp
}

const RESOLVER: &str = r##"{"version":"2025.10", "sets":{"base":{"sources":[{"$ref":"base.tokens.json"}]}},
  "resolutionOrder":[{"$ref":"#/sets/base"}]}"##;

fn files(root: &Path) -> Files {
    fn walk(root: &Path, dir: &Path, out: &mut Files) {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path.strip_prefix(root).unwrap().to_string_lossy();
                out.insert(name.replace('\\', "/"), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = Files::new();
    walk(root, root, &mut out);
    out
}

fn update(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/updates");
    fs::read(dir.join(name)).unwrap()
}

fn component(bytes: impl Into<Vec<u8>>) -> Edit<'static> {
    Edit::Component {
        source: "draft.json",
        bytes: bytes.into(),
    }
}

fn image(file: &str, bytes: impl Into<Vec<u8>>) -> Edit<'_> {
    Edit::Image {
        file,
        bytes: bytes.into(),
    }
}

fn whole_update() -> [Edit<'static>; 4] {
    [
        component(update("card.json")),
        component(update("notice.json")),
        image("assets/mark.svg", update("mark.svg")),
        image("assets/alert.svg", update("alert.svg")),
    ]
}

fn card() -> Value {
    serde_json::from_slice(&update("card.json")).unwrap()
}

fn report(plan: &UpdatePlan) -> Value {
    serde_json::to_value(plan.report()).unwrap()
}

#[test]
fn previews_then_adds_and_replaces_only_the_proposed_files() {
    let dir = sample();
    let root = dir.path();
    let original = files(root);
    let plan = UpdatePlan::prepare(root, whole_update()).unwrap();
    assert_eq!(files(root), original);

    let shown = report(&plan);
    let summary: Vec<_> = shown["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["file"].as_str().unwrap(), c["replaces"] == true))
        .collect();
    assert_eq!(
        summary,
        [
            ("assets/alert.svg", false),
            ("assets/mark.svg", true),
            ("components/card.json", true),
            ("components/notice.json", false),
        ]
    );
    let mark = &shown["changes"][1];
    assert_eq!(mark["kind"], "image");
    assert_eq!(mark["after"]["format"], "svg");
    assert_eq!(mark["after"]["width"], 24.0);
    assert_eq!(mark["after"]["bytes"], update("mark.svg").len());
    assert_ne!(mark["before"]["sha256"], mark["after"]["sha256"]);
    assert_eq!(mark["affects"], json!(["card", "icon", "notice"]));
    assert_eq!(
        mark["uses"],
        json!([
            {"component":"card","field":"props.icon.default"},
            {"component":"icon","field":"props.file.default"}
        ])
    );
    assert!(!shown.to_string().contains("<svg"));
    let changed: Vec<_> = shown["changes"][2]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(
        changed,
        [
            "root.children[1]",
            "slots",
            "variants.size.compact.surface.height"
        ]
    );
    assert_eq!(shown["contract"]["valid"], true);

    // Replacing needs explicit intent.
    let error = plan.apply(false).unwrap_err().to_string();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(files(root), original);

    let plan = UpdatePlan::prepare(root, whole_update()).unwrap();
    assert_eq!(report(&plan), shown);
    plan.apply(true).unwrap();
    let mut expected = original;
    expected.insert("assets/mark.svg".into(), update("mark.svg"));
    expected.insert("assets/alert.svg".into(), update("alert.svg"));
    expected.insert("components/card.json".into(), update("card.json"));
    expected.insert("components/notice.json".into(), update("notice.json"));
    assert_eq!(files(root), expected);

    // The same again changes nothing, so it needs no permission to overwrite.
    let again = UpdatePlan::prepare(root, whole_update()).unwrap();
    let done = report(&again);
    assert_eq!(done["changes"], json!([]));
    assert_eq!(done["unchanged"].as_array().unwrap().len(), 4);
    let file = root.join("components/card.json");
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    again.apply(false).unwrap();
    assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), time);
    assert_eq!(files(root), expected);
}

#[test]
fn reports_breaking_changes_to_props_and_slots() {
    let dir = sample();
    let root = dir.path();
    let plan = UpdatePlan::prepare(root, [component(update("card.json"))]).unwrap();
    plan.apply(true).unwrap();
    let mut doc = card();
    doc["slots"]["actions"]["max"] = json!(1);
    doc["props"]["title"] = json!({"type":"string"});
    let plan = UpdatePlan::prepare(root, [component(doc.to_string())]).unwrap();
    let shown = report(&plan);
    assert_eq!(shown["contract"]["valid"], false);
    let breaking: Vec<_> = shown["contract"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["field"].as_str().unwrap(),
                c["severity"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        breaking,
        [("props.title", "breaking"), ("slots.actions", "breaking")]
    );
}

#[test]
fn rejects_anything_that_leaves_the_library_invalid_or_escapes_it() {
    let dir = sample();
    let root = dir.path();
    let original = files(root);
    let with = |change: fn(&mut Value)| {
        let mut doc = card();
        change(&mut doc);
        component(doc.to_string())
    };
    let svg = || update("mark.svg");
    let cases: Vec<(&str, Vec<Edit>)> = vec![
        ("propose a component", vec![]),
        ("draft.json", vec![component("{")]),
        ("expected a component id", vec![component("{}")]),
        ("unknown field", vec![with(|d| d["colour"] = json!(1))]),
        (
            "unknown-component",
            vec![with(|d| {
                d["root"]["children"][0]["component"] = json!("gone")
            })],
        ),
        (
            "image-missing",
            vec![with(|d| {
                d["props"]["icon"]["default"] = json!("assets/gone.svg")
            })],
        ),
        // A new name for a definition is a new component, with a file of its own.
        (
            "can't be a file name",
            vec![with(|d| d["id"] = json!("../card"))],
        ),
        (
            "can't be a file name",
            vec![with(|d| d["id"] = json!("a/b"))],
        ),
        ("conflicts with", vec![with(|d| d["id"] = json!("Card"))]),
        (
            "more than once",
            vec![
                component(update("card.json")),
                component(update("card.json")),
            ],
        ),
        ("not a valid SVG", vec![image("assets/a.svg", "nope")]),
        ("not a valid png", vec![image("assets/a.png", svg())]),
        ("conflicts with", vec![image("assets/Mark.svg", svg())]),
        ("under assets/", vec![image("mark.svg", svg())]),
        ("under assets/", vec![image("tokens/mark.svg", svg())]),
        ("under assets/", vec![image("/assets/mark.svg", svg())]),
        ("under assets/", vec![image("assets/../mark.svg", svg())]),
        ("under assets/", vec![image("assets\\mark.svg", svg())]),
        ("under assets/", vec![image("assets//mark.svg", svg())]),
        ("under assets/", vec![image("assets/c:mark.svg", svg())]),
    ];
    for (why, edits) in cases {
        let error = format!("{:#}", UpdatePlan::prepare(root, edits).unwrap_err());
        assert!(error.contains(why), "expected {why}: {error}");
        assert_eq!(files(root), original);
    }

    // Breaking a component that uses the changed one is caught too.
    let mut icon: Value = serde_json::from_slice(&original["components/icon.json"]).unwrap();
    icon["props"] = json!({"picture":{"type":"string","default":"assets/mark.svg"}});
    icon["root"]["src"] = json!("{props.picture}");
    let error = UpdatePlan::prepare(root, [component(icon.to_string())]).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("card root.children[0].props.file"),
        "{error}"
    );
}

#[test]
fn a_file_with_another_id_is_not_taken_over() {
    let dir = sample();
    let root = dir.path();
    // A definition is updated where it is, whatever its file is called.
    fs::rename(
        root.join("components/card.json"),
        root.join("components/panel.json"),
    )
    .unwrap();
    let plan = UpdatePlan::prepare(root, [component(update("card.json"))]).unwrap();
    assert_eq!(report(&plan)["changes"][0]["file"], "components/panel.json");
    let mut doc = card();
    doc["id"] = json!("panel");
    let error = UpdatePlan::prepare(root, [component(doc.to_string())]).unwrap_err();
    assert!(format!("{error:#}").contains("already defines component card"));
}

#[test]
fn can_repair_a_definition_that_does_not_load() {
    let dir = sample();
    let root = dir.path();
    fs::write(root.join("components/card.json"), "{ broken").unwrap();
    let plan = UpdatePlan::prepare(root, [component(update("card.json"))]).unwrap();
    let shown = report(&plan);
    assert_eq!(shown["contract"], Value::Null);
    assert_eq!(shown["changes"][0]["replaces"], true);
    plan.apply(true).unwrap();
    assert!(read(root).unwrap().contains_key("card"));
}

#[test]
fn refuses_a_plan_when_the_library_changed() {
    type Change = fn(&Path);
    let changes: [Change; 5] = [
        |root| fs::write(root.join("components/icon.json"), "{}").unwrap(),
        |root| fs::write(root.join("tokens/base.tokens.json"), "{}").unwrap(),
        |root| fs::write(root.join("assets/mark.svg"), "<svg/>").unwrap(),
        |root| fs::write(root.join("assets/alert.svg"), "<svg/>").unwrap(),
        |root| fs::write(root.join("screens.json"), "{}").unwrap(),
    ];
    for change in changes {
        let dir = sample();
        let plan = UpdatePlan::prepare(dir.path(), whole_update()).unwrap();
        change(dir.path());
        let before = files(dir.path());
        assert!(plan.apply(true).is_err());
        assert_eq!(files(dir.path()), before);
    }
    // An image that the update needs but does not write.
    let dir = sample();
    let plan = UpdatePlan::prepare(dir.path(), [component(update("card.json"))]).unwrap();
    fs::remove_file(dir.path().join("assets/mark.svg")).unwrap();
    assert!(plan.apply(true).is_err());
    // Unrelated assets don't matter.
    let dir = sample();
    let plan = UpdatePlan::prepare(dir.path(), [component(update("card.json"))]).unwrap();
    fs::write(dir.path().join("assets/.DS_Store"), "x").unwrap();
    plan.apply(true).unwrap();
}

#[test]
fn a_plan_id_covers_the_library_and_the_change() {
    let dir = sample();
    let root = dir.path();
    let id = |edits: Vec<Edit>| report(&UpdatePlan::prepare(root, edits).unwrap())["plan"].clone();
    let first = id(vec![component(update("card.json"))]);
    assert_eq!(first, id(vec![component(update("card.json"))]));
    assert_ne!(first, id(whole_update().into()));
    let file = root.join("components/icon.json");
    let mut icon = fs::read(&file).unwrap();
    icon.push(b'\n');
    fs::write(&file, icon).unwrap();
    assert_ne!(first, id(vec![component(update("card.json"))]));
}

#[test]
fn projects_are_refused_and_new_files_have_the_usual_access() {
    let dir = sample();
    let root = dir.path();
    fs::create_dir(root.join("assets/app")).unwrap();
    fs::write(root.join("assets/app/screens.json"), "{}").unwrap();
    let inside = [image("assets/app/a.svg", update("mark.svg"))];
    let error = UpdatePlan::prepare(root, inside).unwrap_err();
    assert!(error.to_string().contains("Screens project"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let edit = [image("assets/a.svg", update("mark.svg"))];
        UpdatePlan::prepare(root, edit)
            .unwrap()
            .apply(false)
            .unwrap();
        let mode = |file: &str| fs::metadata(root.join(file)).unwrap().permissions().mode();
        fs::write(root.join("assets/plain"), "").unwrap();
        assert_eq!(mode("assets/a.svg"), mode("assets/plain"));
    }

    fs::write(root.join("screens.json"), "{}").unwrap();
    let error = UpdatePlan::prepare(root, whole_update()).unwrap_err();
    assert!(error.to_string().contains("Screens project"));
}

#[cfg(unix)]
#[test]
fn linked_destinations_are_refused() {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("a.svg"), "keep").unwrap();
    let dir = sample();
    let root = dir.path();
    symlink(outside.path(), root.join("assets/linked")).unwrap();
    symlink(outside.path().join("a.svg"), root.join("assets/file.svg")).unwrap();
    for file in [
        "assets/linked/a.svg",
        "assets/linked/b.svg",
        "assets/file.svg",
    ] {
        assert!(UpdatePlan::prepare(root, [image(file, update("mark.svg"))]).is_err());
    }
    // A folder swapped for a link after the preview.
    fs::create_dir(root.join("assets/icons")).unwrap();
    let edit = [image("assets/icons/a.svg", update("mark.svg"))];
    let plan = UpdatePlan::prepare(root, edit).unwrap();
    fs::remove_dir(root.join("assets/icons")).unwrap();
    symlink(outside.path(), root.join("assets/icons")).unwrap();
    assert!(plan.apply(true).is_err());

    fs::rename(root.join("components"), outside.path().join("components")).unwrap();
    symlink(outside.path().join("components"), root.join("components")).unwrap();
    assert!(UpdatePlan::prepare(root, [component(update("card.json"))]).is_err());
    assert_eq!(fs::read(outside.path().join("a.svg")).unwrap(), b"keep");
    assert!(!outside.path().join("b.svg").exists());
}
