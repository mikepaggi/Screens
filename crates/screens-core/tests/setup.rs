//! Guided setup, on small repos built in a temporary folder.

use screens_core::model::Severity;
use screens_core::project::{ASSETS_DIR, DESIGN_DIRS, to_canonical_json};
use screens_core::setup::{
    Answers, BreakpointWidth, Choices, Content, Found, FoundApp, Limits, Platform, Setup,
    SetupError, Size, Start, Suggestion, TokenChoice, TokenKind, TokenSource, code_root, create,
    folder_in, in_the_way, plan, projects_near, scan, scan_with, starter, suggest,
    suggest_in_default_folder,
};
use screens_core::validate::validate_project;
use screens_core::{Diagnostic, Project, breakpoints::system_breakpoints};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const NEXT: &str =
    r#"{ "name": "@acme/shop", "dependencies": { "next": "16", "react-dom": "19" } }"#;
const THEME: &str = "@import \"tailwindcss\";\n@theme {\n  --color-brand: oklch(0.55 0.2 260);\n  --spacing-md: 1rem;\n  --breakpoint-tab: 700px;\n  --breakpoint-desk: 70rem;\n  --shadow-card: 0 1px 2px black;\n}\n";

fn pbxproj(settings: &str) -> String {
    format!(
        "// !$*UTF8*$!\n{{\n\tobjects = {{\n\t\tA1 /* Debug */ = {{\n\t\t\tbuildSettings = {{\n{settings}\n\t\t\t}};\n\t\t}};\n\t}};\n}}\n"
    )
}

fn iphone() -> String {
    pbxproj("SDKROOT = iphoneos;\nTARGETED_DEVICE_FAMILY = 1;")
}

fn put(root: &Path, files: &[(&str, &str)]) {
    for (path, contents) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
}

/// A repo called `shop-repo` with these files.
fn repo(files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("shop-repo");
    std::fs::create_dir(&root).unwrap();
    put(&root, files);
    (dir, root)
}

/// Every file and folder below a folder, with what files contain.
fn snapshot(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap();
            let rel = rel.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                out.insert(rel, None);
                walk(root, &path, out);
            } else {
                out.insert(rel, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn suggested(found: &Found) -> Suggestion {
    suggest(
        found,
        &found.root.join("design/shop.screens"),
        &Choices::default(),
    )
    .unwrap()
}

fn errors(diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let is_error = |d: &Diagnostic| d.severity == Severity::Error;
    diags.into_iter().filter(is_error).collect()
}

/// Creates the project and checks what every created project has to be: valid,
/// in canonical form, and with nothing else left in the folders around it.
fn created(setup: &Setup) -> Project {
    let made = create(setup).unwrap_or_else(|e| panic!("{setup:#?}\n{e}"));
    let project = Project::open(&made.folder).unwrap();
    let found = errors(validate_project(&project));
    assert!(found.is_empty(), "{setup:#?}\n{found:#?}");
    assert!(project.screens.contains_key(&made.screen));
    for (path, contents) in snapshot(&made.folder) {
        let Some(contents) = contents else { continue };
        let text = String::from_utf8(contents).unwrap();
        let canonical = if path == "screens.json" {
            to_canonical_json(&project.manifest)
        } else if path.starts_with("tokens/") {
            to_canonical_json(&serde_json::from_str::<Value>(&text).unwrap())
        } else {
            let screens = project.screens.values().chain(project.templates.values());
            screens
                .filter(|s| s.path == path)
                .map(|s| to_canonical_json(&s.doc))
                .chain(
                    (project.components.values())
                        .filter(|c| c.path == path)
                        .map(|c| to_canonical_json(&c.doc)),
                )
                .next()
                .unwrap_or_else(|| panic!("unexpected {path}"))
        };
        assert_eq!(text, canonical, "{path}");
    }
    for dir in [&made.folder, &made.folder.parent().unwrap().to_owned()] {
        let left = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with(".screens-setup"));
        assert_eq!(left, None);
    }
    project
}

fn widths(project: &Project) -> Vec<(String, f64)> {
    system_breakpoints(project)
        .0
        .into_iter()
        .filter(|b| !b.default)
        .map(|b| (b.name, b.min_width))
        .collect()
}

/// A setup with nothing found, to change one value of.
fn plain(folder: &Path) -> Setup {
    Setup {
        name: "Plain".into(),
        folder: folder.to_owned(),
        platforms: vec![],
        screen: Size {
            width: 390.0,
            height: 844.0,
        },
        breakpoints: vec![],
        min_touch_target: 44.0,
        tokens: TokenSource::Starter,
        content: Content::Starter,
        code_root: None,
    }
}

fn bp(name: &str, min_width: f64) -> BreakpointWidth {
    BreakpointWidth {
        name: name.into(),
        min_width,
    }
}

// MARK: Whole repos

#[test]
fn a_web_repo_with_a_tailwind_theme() {
    let (_dir, root) = repo(&[("package.json", NEXT), ("app/globals.css", THEME)]);
    let before = snapshot(&root);
    let found = scan(&root).unwrap();
    assert_eq!(
        found.apps,
        [FoundApp {
            file: "package.json".into(),
            folder: "".into(),
            name: Some("shop".into()),
            made_with: "Next.js".into(),
            platforms: vec![Platform::Web],
            library: false,
        }]
    );
    assert_eq!(found.tokens.len(), 1);
    assert_eq!(found.tokens[0].file, "app/globals.css");
    assert_eq!(found.tokens[0].kind, TokenKind::Tailwind);
    assert_eq!(found.tokens[0].count, 4);
    assert_eq!(found.tokens[0].skipped.len(), 1);
    assert!(!found.truncated && found.skipped.is_empty());

    let s = suggested(&found);
    assert!(s.recognized);
    assert_eq!(s.setup.name, "shop");
    assert_eq!(s.setup.platforms, [Platform::Web]);
    assert_eq!(
        s.setup.tokens,
        TokenSource::Import {
            files: vec![found.root.join("app/globals.css")]
        }
    );
    assert_eq!(s.setup.content, Content::Blank);
    assert_eq!(s.setup.breakpoints, [bp("tab", 700.0), bp("desk", 1120.0)]);
    // Offered, but not decided.
    assert_eq!(s.code_root.as_deref(), Some("../.."));
    assert_eq!(s.setup.code_root, None);
    let reason = s.reasons.iter().find(|r| r.field == "tokens").unwrap();
    assert_eq!(reason.files, ["app/globals.css"]);
    assert_eq!(snapshot(&root), before, "nothing is written before create");

    let project = created(&s.setup);
    assert_eq!(project.manifest.name, "shop");
    assert_eq!(project.tokens.dimension("spacing.md").unwrap(), 16.0);
    assert_eq!(
        widths(&project),
        [("tab".into(), 700.0), ("desk".into(), 1120.0)]
    );
    assert!(project.components.is_empty());
    // The rest of the repo is as it was.
    let mut after = snapshot(&root);
    after.retain(|path, _| !path.starts_with("design"));
    assert_eq!(after, before);
}

#[test]
fn an_ios_repo() {
    let (_dir, root) = repo(&[("Shop.xcodeproj/project.pbxproj", &iphone())]);
    let found = scan(&root).unwrap();
    assert_eq!(found.apps[0].file, "Shop.xcodeproj/project.pbxproj");
    assert_eq!(found.apps[0].folder, "");
    let s = suggested(&found);
    assert_eq!(s.setup.name, "Shop");
    assert_eq!(s.setup.platforms, [Platform::Ios]);
    assert_eq!(s.setup.breakpoints, []);
    assert_eq!(s.setup.min_touch_target, 44.0);
    assert_eq!(s.setup.tokens, TokenSource::Starter);
    let project = created(&s.setup);
    assert_eq!(project.screens.len(), 3);
    assert!(widths(&project).is_empty());
    for screen in project.screens.values() {
        assert!(screen.doc.breakpoints.is_empty());
        // Example links to code that this repo doesn't have.
        assert!(screen.doc.code.is_none());
    }
    // Platforms are not part of the format.
    let manifest = std::fs::read_to_string(project.root.join("screens.json")).unwrap();
    assert!(!manifest.contains("ios"));
}

#[test]
fn a_repo_with_web_and_ios() {
    let (_dir, root) = repo(&[
        ("web/package.json", NEXT),
        ("ios/Shop.xcodeproj/project.pbxproj", &iphone()),
    ]);
    let found = scan(&root).unwrap();
    let s = suggested(&found);
    // Neither app's name fits both.
    assert_eq!(s.setup.name, "shop-repo");
    assert_eq!(s.setup.platforms, [Platform::Ios, Platform::Web]);
    assert_eq!(s.setup.screen.width, 390.0);
    assert_eq!(s.setup.breakpoints, [bp("md", 768.0), bp("lg", 1024.0)]);
    let project = created(&s.setup);
    assert_eq!(project.screens["home"].doc.breakpoints.len(), 2);

    // Or a project for one of them.
    let choices = Choices {
        platforms: vec![Platform::Ios],
        ..Default::default()
    };
    let s = suggest(&found, &root.join("ios.screens"), &choices).unwrap();
    assert_eq!(s.setup.platforms, [Platform::Ios]);
    assert_eq!(s.setup.breakpoints, []);
    created(&s.setup);
}

#[test]
fn a_monorepo() {
    let (_dir, root) = repo(&[
        (
            "package.json",
            r#"{ "name": "acme", "workspaces": ["apps/*"] }"#,
        ),
        ("apps/shop/package.json", NEXT),
        ("apps/shop/app/globals.css", ":root { --shop-ink: #111; }"),
        (
            "apps/admin/package.json",
            r#"{ "name": "admin", "devDependencies": { "vue": "3" } }"#,
        ),
        (
            "apps/admin/src/main.css",
            ":root { --a: 1px; --b: 2px; --c: 3px; }",
        ),
        (
            "packages/ui/package.json",
            r#"{ "name": "@acme/ui", "peerDependencies": { "react": "19" }, "devDependencies": { "react-dom": "19" } }"#,
        ),
    ]);
    let found = scan(&root).unwrap();
    let files: Vec<_> = found.apps.iter().map(|a| (&*a.file, a.library)).collect();
    assert_eq!(
        files,
        [
            ("apps/admin/package.json", false),
            ("apps/shop/package.json", false),
            ("packages/ui/package.json", true),
        ]
    );
    assert_eq!(suggested(&found).setup.name, "shop-repo");

    // For one app, another's tokens are left alone even when it has more.
    let choices = Choices {
        apps: vec!["apps/shop/package.json".into()],
        ..Default::default()
    };
    let s = suggest(&found, &root.join("apps/shop/design.screens"), &choices).unwrap();
    assert_eq!(s.setup.name, "shop");
    let shop = found.root.join("apps/shop/app/globals.css");
    assert_eq!(s.setup.tokens, TokenSource::Import { files: vec![shop] });
    assert_eq!(s.code_root.as_deref(), Some("../../.."));
    created(&s.setup);

    let unknown = Choices {
        apps: vec!["apps/gone/package.json".into()],
        ..Default::default()
    };
    let err = suggest(&found, &root.join("x.screens"), &unknown).unwrap_err();
    assert!(matches!(err, SetupError::Invalid { field: "apps", .. }));
}

#[test]
fn shared_tokens_of_a_library_are_used_for_an_app() {
    let color = |v: &str| json!({ "$type": "color", "$value": v });
    let light = json!({ "ink": color("#111111") }).to_string();
    let dark = json!({ "ink": color("#eeeeee") }).to_string();
    let space = json!({ "gap": { "$type": "dimension", "$value": { "value": 8, "unit": "px" } } });
    let (_dir, root) = repo(&[
        ("apps/shop/package.json", NEXT),
        ("apps/shop/app/globals.css", THEME),
        (
            "packages/ui/package.json",
            r#"{ "peerDependencies": { "vue": "3" }, "devDependencies": { "vue": "3" } }"#,
        ),
        ("packages/ui/tokens/dark.tokens.json", &dark),
        ("packages/ui/tokens/light.tokens.json", &light),
        ("packages/ui/tokens/space.tokens.json", &space.to_string()),
    ]);
    let found = scan(&root).unwrap();
    let TokenSource::Import { files } = suggested(&found).setup.tokens else {
        panic!("tokens were found")
    };
    let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap()).collect();
    // `dark` comes along as the dark theme of `light`, not in its place.
    let wanted = ["light.tokens.json", "space.tokens.json", "dark.tokens.json"];
    assert_eq!(names, wanted);
}

#[test]
fn nothing_recognized() {
    let (_dir, root) = repo(&[
        ("README.md", "# Notes"),
        (
            "package.json",
            r#"{ "name": "tool", "dependencies": { "express": "5" } }"#,
        ),
        ("card.css", ".card { --pad: 4px; }"),
    ]);
    let found = scan(&root).unwrap();
    assert!(found.apps.is_empty() && found.tokens.is_empty());
    let s = suggested(&found);
    assert!(!s.recognized);
    assert!(s.setup.platforms.is_empty());
    let reason = s.reasons.iter().find(|r| r.field == "platforms").unwrap();
    assert!(reason.message.starts_with("No app"), "{}", reason.message);
    assert_eq!(s.setup.name, "shop-repo");
    assert_eq!(s.setup.content, Content::Starter);
    created(&s.setup);
}

// MARK: Detection

#[test]
fn xcode_platforms() {
    let platforms = |settings: &str| {
        let (_dir, root) = repo(&[("A.xcodeproj/project.pbxproj", &pbxproj(settings))]);
        scan(&root)
            .unwrap()
            .apps
            .first()
            .map(|a| a.platforms.clone())
    };
    use Platform::*;
    assert_eq!(
        platforms("SDKROOT = iphoneos;\nTARGETED_DEVICE_FAMILY = \"1,2\";"),
        Some(vec![Ios, Ipados])
    );
    assert_eq!(
        platforms("SDKROOT = iphoneos;\nTARGETED_DEVICE_FAMILY = 2;"),
        Some(vec![Ipados])
    );
    assert_eq!(platforms("SDKROOT = iphoneos;"), Some(vec![Ios]));
    assert_eq!(platforms("SDKROOT = macosx;"), Some(vec![Macos]));
    assert_eq!(
        platforms(
            "SDKROOT = auto;\nSUPPORTED_PLATFORMS = \"iphoneos iphonesimulator macosx\";\nTARGETED_DEVICE_FAMILY = \"1,2\";"
        ),
        Some(vec![Ios, Ipados, Macos])
    );
    assert_eq!(
        platforms("SDKROOT = iphoneos;\nSUPPORTS_MACCATALYST = YES;"),
        Some(vec![Ios, Macos])
    );
    // Only for a watch; and one that keeps its settings in .xcconfig files.
    assert_eq!(platforms("SDKROOT = watchos;"), None);
    assert_eq!(platforms("PRODUCT_NAME = A;"), Some(vec![]));
}

#[test]
fn swift_packages() {
    let (_dir, root) = repo(&[
        (
            "App/Package.swift",
            "// swift-tools-version: 6.0\nlet package = Package(\n  name: \"Notes\",\n  platforms: [.macOS(.v15)], // not .iOS(.v17)\n  targets: [.executableTarget(name: \"Notes\")]\n)",
        ),
        (
            "Kit/Package.swift",
            "let package = Package(name: \"Kit\", platforms: [.iOS(.v17), .macOS(.v14)], products: [.library(name: \"Kit\", targets: [\"Kit\"])])",
        ),
        (
            "Server/Package.swift",
            "let package = Package(name: \"Server\", targets: [.executableTarget(name: \"S\")])",
        ),
    ]);
    let found = scan(&root).unwrap();
    let apps: Vec<_> = found
        .apps
        .iter()
        .map(|a| (a.name.as_deref().unwrap(), &a.platforms[..], a.library))
        .collect();
    use Platform::*;
    assert_eq!(
        apps,
        [
            ("Notes", &[Macos][..], false),
            ("Kit", &[Ios, Macos][..], true)
        ]
    );
    // The library doesn't add a platform the app doesn't have.
    let s = suggested(&found);
    assert_eq!(s.setup.platforms, [Macos]);
    assert_eq!(s.setup.min_touch_target, 28.0);
    let project = created(&s.setup);
    let home = &project.screens["home"].doc;
    assert_eq!((home.width, home.height), (1280.0, 800.0));
    assert!(home.breakpoints.is_empty());
    // The starter's wide layout, rather than its phone layout stretched.
    let page = serde_json::to_value(&home.children[0]).unwrap();
    assert_eq!(page["layout"]["align"], "center");
}

/// What a scan of these files finds: each app's file, what it is made with, its
/// platforms, and whether it is a library.
fn apps(files: &[(&str, &str)]) -> Vec<(String, String, Vec<Platform>, bool)> {
    let (_dir, root) = repo(files);
    let found = scan(&root).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    let row = |a: FoundApp| (a.file, a.made_with, a.platforms, a.library);
    found.apps.into_iter().map(row).collect()
}

const LAUNCHER: &str = r#"<manifest><application><activity><intent-filter>
    <category android:name="android.intent.category.LAUNCHER" />
</intent-filter></activity></application></manifest>"#;

#[test]
fn android_build_files() {
    let library = |file: &str, text: &str| {
        let found = apps(&[(file, text)]);
        found.first().map(|(_, made_with, platforms, library)| {
            assert_eq!(made_with, "Android project");
            assert_eq!(platforms, &[Platform::Android]);
            *library
        })
    };
    for app in [
        "plugins {\n  id(\"com.android.application\")\n}",
        "plugins { id 'com.android.application' version '9.0' }",
        "plugins {\n  alias(libs.plugins.android.application)\n}",
        "plugins {\n  alias(libs.plugins.androidApplication)\n}",
        "plugins {\n  alias(libs.plugins.shop.android.application.compose)\n}",
        "apply plugin: 'com.android.application'",
        "apply(plugin = \"com.android.application\")",
    ] {
        assert_eq!(library("app/build.gradle.kts", app), Some(false), "{app}");
        assert_eq!(library("build.gradle", app), Some(false), "{app}");
    }
    let kit = "plugins { alias(libs.plugins.android.library) }";
    assert_eq!(library("kit/build.gradle.kts", kit), Some(true));
    for other in [
        "plugins { id(\"com.android.application\") version \"9.0\" apply false }",
        "plugins { alias(libs.plugins.android.application) apply false }",
        "plugins {\n  // id(\"com.android.application\")\n  id(\"java\")\n}",
        "/* apply plugin: 'com.android.application' */",
        "gradlePlugin { plugins { register(\"x\") {\n id = \"shop.android.application\"\n } } }",
        "plugins { id(\"org.jetbrains.kotlin.jvm\") }",
    ] {
        assert_eq!(library("build.gradle.kts", other), None, "{other}");
    }
}

#[test]
fn an_android_repo() {
    let (_dir, root) = repo(&[
        (
            "build.gradle.kts",
            "plugins { alias(libs.plugins.android.application) apply false }",
        ),
        (
            "app/build.gradle.kts",
            "plugins { alias(libs.plugins.android.application) }",
        ),
        ("app/src/main/AndroidManifest.xml", LAUNCHER),
        ("app/src/debug/AndroidManifest.xml", LAUNCHER),
        (
            "core/ui/build.gradle.kts",
            "plugins { alias(libs.plugins.android.library) }",
        ),
        ("core/ui/src/main/AndroidManifest.xml", "<manifest />"),
    ]);
    let found = scan(&root).unwrap();
    let files: Vec<_> = found.apps.iter().map(|a| &*a.file).collect();
    assert_eq!(files, ["app/build.gradle.kts"], "one app, not its modules");

    let s = suggested(&found);
    assert_eq!(s.setup.name, "shop-repo", "not `app`");
    assert_eq!(s.setup.platforms, [Platform::Android]);
    assert_eq!(s.setup.min_touch_target, 48.0);
    assert_eq!(s.setup.breakpoints, [bp("md", 600.0), bp("lg", 840.0)]);
    let project = created(&s.setup);
    let home = &project.screens["home"].doc;
    assert_eq!((home.width, home.height), (412.0, 915.0));
}

#[test]
fn an_android_manifest_without_a_known_build_file() {
    let android = |file: &str| {
        (
            file.to_owned(),
            "Android project".to_owned(),
            vec![Platform::Android],
            false,
        )
    };
    assert_eq!(
        apps(&[
            ("app/src/debug/AndroidManifest.xml", LAUNCHER),
            ("app/src/main/AndroidManifest.xml", LAUNCHER),
            ("old/AndroidManifest.xml", LAUNCHER),
            ("kit/src/main/AndroidManifest.xml", "<manifest />"),
            ("off/AndroidManifest.xml", &format!("<!-- {LAUNCHER} -->")),
        ]),
        [
            android("old/AndroidManifest.xml"),
            android("app/src/debug/AndroidManifest.xml"),
        ]
    );
}

const GRADLE_APP: &str = "apply plugin: \"com.android.application\"";

#[test]
fn react_native_apps() {
    use Platform::*;
    let one = |package: &str| {
        let mut found = apps(&[("package.json", package)]);
        assert_eq!(found.len(), 1, "{package}");
        let (_, made_with, platforms, library) = found.remove(0);
        (made_with, platforms, library)
    };
    let native = |name: &str| (name.to_owned(), vec![Ios, Android], false);
    assert_eq!(
        one(r#"{ "dependencies": { "react": "19", "react-native": "0.83" } }"#),
        native("React Native")
    );
    assert_eq!(
        one(r#"{ "dependencies": { "expo": "55", "react-native": "0.83" } }"#),
        native("Expo")
    );
    assert_eq!(
        one(
            r#"{ "dependencies": { "react-native": "0.83" }, "devDependencies": { "react-dom": "19" } }"#
        ),
        native("React Native"),
        "react-dom for tests is not a web app"
    );
    assert_eq!(
        one(
            r#"{ "dependencies": { "expo": "55", "react-dom": "19", "react-native": "0.83", "react-native-web": "0.21" } }"#
        ),
        ("Expo".into(), vec![Ios, Android, Web], false)
    );
    assert_eq!(
        one(
            r#"{ "peerDependencies": { "react-native": "*" }, "devDependencies": { "react-native": "0.83" } }"#
        ),
        ("React Native".into(), vec![Ios, Android], true)
    );
    // Shares code with a native app, and is still for the web.
    assert_eq!(
        one(
            r#"{ "dependencies": { "next": "16", "react-native": "0.83", "react-native-web": "0.21" } }"#
        ),
        ("Next.js".into(), vec![Web], false)
    );
}

#[test]
fn a_react_native_app_and_its_native_projects_are_one_app() {
    let react_native = r#"{ "name": "shop", "dependencies": { "react-native": "0.83" } }"#;
    let ipad = pbxproj("SDKROOT = iphoneos;\nTARGETED_DEVICE_FAMILY = \"1,2\";");
    let (_dir, root) = repo(&[
        ("apps/shop/package.json", react_native),
        ("apps/shop/ios/Shop.xcodeproj/project.pbxproj", &ipad),
        ("apps/shop/android/app/build.gradle", GRADLE_APP),
        (
            "apps/shop/android/app/src/main/AndroidManifest.xml",
            LAUNCHER,
        ),
        // Next to it, so an app of its own; so is a web app in its folder.
        ("apps/shop-ios/Till.xcodeproj/project.pbxproj", &iphone()),
        ("apps/shop/web/package.json", NEXT),
    ]);
    let found = scan(&root).unwrap();
    let files: Vec<_> = found.apps.iter().map(|a| &*a.file).collect();
    assert_eq!(
        files,
        [
            "apps/shop/package.json",
            "apps/shop/web/package.json",
            "apps/shop-ios/Till.xcodeproj/project.pbxproj",
        ]
    );

    let choices = Choices {
        apps: vec!["apps/shop/package.json".into()],
        ..Default::default()
    };
    let s = suggest(&found, &root.join("shop.screens"), &choices).unwrap();
    assert_eq!(s.setup.name, "shop");
    assert_eq!(s.setup.platforms, [Platform::Ios, Platform::Android]);
    assert_eq!(s.setup.screen.width, 390.0);
    assert_eq!(s.setup.min_touch_target, 48.0);
    created(&s.setup);
}

#[test]
fn flutter_apps() {
    use Platform::*;
    let pubspec = "name: shop # the app\npublish_to: 'none'\n\ndependencies:\n  flutter:\n    sdk: flutter\n\nflutter:\n  uses-material-design: true\n";
    let mac = pbxproj("SDKROOT = macosx;");
    let page = "<script src=\"flutter_bootstrap.js\" async></script>";
    let flutter = |file: &str, platforms: &[Platform], library| {
        (
            file.to_owned(),
            "Flutter".to_owned(),
            platforms.to_vec(),
            library,
        )
    };
    assert_eq!(
        apps(&[
            ("app/pubspec.yaml", pubspec),
            ("app/ios/Runner.xcodeproj/project.pbxproj", &iphone()),
            (
                "app/android/app/build.gradle.kts",
                "plugins { id(\"com.android.application\") }"
            ),
            ("packages/kit/pubspec.yaml", pubspec),
            (
                "tool/pubspec.yaml",
                "name: tool\ndependencies:\n  args: ^2.0.0\ndev_dependencies:\n  flutter:\n    sdk: flutter\n"
            ),
        ]),
        [
            flutter("app/pubspec.yaml", &[Ios, Android], false),
            // Nothing to run it on.
            flutter("packages/kit/pubspec.yaml", &[Ios, Android], true),
        ]
    );
    assert_eq!(
        apps(&[
            ("pubspec.yaml", pubspec),
            ("web/index.html", page),
            ("macos/Runner.xcodeproj/project.pbxproj", &mac),
        ]),
        [flutter("pubspec.yaml", &[Ios, Android, Web, Macos], false)]
    );
    // Any other page is not an app.
    assert!(apps(&[("web/index.html", "<p>Hello</p>")]).is_empty());

    let (_dir, root) = repo(&[("pubspec.yaml", pubspec)]);
    let s = suggested(&scan(&root).unwrap());
    assert_eq!(s.setup.name, "shop");
    created(&s.setup);
}

// MARK: Scanning safely

#[test]
fn ignored_and_dependency_folders_are_not_scanned() {
    let (_dir, root) = repo(&[
        (".git/HEAD", "ref: refs/heads/main"),
        (".gitignore", "/generated\n*.gen.css\n!keep.gen.css\n"),
        ("node_modules/x/package.json", NEXT),
        ("ios/Pods/Pods.xcodeproj/project.pbxproj", &iphone()),
        (".cache/package.json", NEXT),
        ("generated/package.json", NEXT),
        ("web/generated/package.json", NEXT),
        ("web/.gitignore", "old/\n"),
        ("web/old/package.json", NEXT),
        ("web/a.gen.css", ":root { --a: 1px }"),
        ("web/keep.gen.css", ":root { --a: 1px }"),
    ]);
    let files = |root: &Path| -> Vec<String> {
        let found = scan(root).unwrap();
        let apps = found.apps.into_iter().map(|a| a.file);
        apps.chain(found.tokens.into_iter().map(|t| t.file))
            .collect()
    };
    assert_eq!(
        files(&root),
        ["web/generated/package.json", "web/keep.gen.css"]
    );
    // The repo's rules hold when only a folder of it is scanned.
    assert_eq!(
        files(&root.join("web")),
        ["generated/package.json", "keep.gen.css"]
    );
}

#[test]
fn odd_files_are_reported_and_the_rest_is_still_found() {
    let (_dir, root) = repo(&[
        ("a/package.json", "{ not json"),
        ("b/package.json", "[]"),
        ("c/package.json", &format!("\u{feff}{NEXT}")),
        ("d/x.tokens.json", r#"{ "a": 1 }"#),
        ("e/package.json/inside.txt", ""),
        (
            "big.css",
            &format!(":root {{ --a: 1px }}{}", " ".repeat(5000)),
        ),
    ]);
    std::fs::write(root.join("f.css"), b":root { /* \xff */ --gap: 4px; }").unwrap();
    let limits = Limits {
        file_bytes: 4096,
        ..Default::default()
    };
    let found = scan_with(&root, &limits).unwrap();
    assert_eq!(found.apps.len(), 1);
    assert_eq!(found.apps[0].file, "c/package.json");
    assert_eq!(found.tokens.len(), 1);
    assert_eq!(found.tokens[0].file, "f.css");
    let skipped: Vec<_> = found.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(skipped, ["a/package.json", "big.css", "d/x.tokens.json"]);

    // Odd files can still be imported when they were found.
    let mut setup = plain(&root.join("p.screens"));
    setup.content = Content::Blank;
    setup.tokens = TokenSource::Import {
        files: vec![root.join("f.css")],
    };
    created(&setup);

    let missing = scan(&root.join("nope")).unwrap_err();
    assert!(matches!(missing, SetupError::NotAFolder(_)));
}

#[test]
fn dark_values_in_css_become_a_mode_of_the_new_project() {
    let (_dir, root) = repo(&[
        ("package.json", NEXT),
        ("a.css", ":root { --a-ink: #111 } .dark { --a-ink: #eee }"),
        ("b.css", ":root { --b-ink: light-dark(#222, #ddd) }"),
    ]);
    let found = scan(&root).unwrap();
    let from: Vec<_> = found.tokens.iter().map(|t| t.dark_from.clone()).collect();
    assert_eq!(from, [[".dark"], ["light-dark()"]]);
    let mut setup = plain(&root.join("p.screens"));
    setup.content = Content::Blank;
    setup.tokens = TokenSource::Import {
        files: vec![root.join("a.css"), root.join("b.css")],
    };
    let project = created(&setup);
    assert_eq!(project.modes.collections.len(), 1);
    let mut modes = project.modes.defaults();
    let color = |modes: &_, path| project.tokens_in(modes).color(path).unwrap().to_hex();
    assert_eq!(color(&modes, "a.ink"), "#111111");
    modes.insert("color-mode".into(), "dark".into());
    assert_eq!(color(&modes, "a.ink"), "#eeeeee");
    assert_eq!(color(&modes, "b.ink"), "#dddddd");
}

#[test]
fn a_scan_stops_at_its_limits() {
    let (_dir, root) = repo(&[("package.json", NEXT), ("a/b/c/package.json", NEXT)]);
    let default = Limits::default();
    let run = |limits| {
        let found = scan_with(&root, &limits).unwrap();
        (found.apps.len(), found.truncated)
    };
    assert_eq!(run(default), (2, false));
    // What is nearest the root is read first.
    assert_eq!(
        run(Limits {
            depth: 2,
            ..default
        }),
        (1, true)
    );
    assert_eq!(
        run(Limits {
            entries: 3,
            ..default
        }),
        (1, true)
    );
    assert_eq!(
        run(Limits {
            total_bytes: 1,
            ..default
        }),
        (1, true)
    );
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let (dir, root) = repo(&[("web/package.json", NEXT)]);
    put(
        dir.path(),
        &[("outside/package.json", NEXT), ("theme.css", THEME)],
    );
    symlink(dir.path().join("outside"), root.join("linked")).unwrap();
    symlink(dir.path().join("theme.css"), root.join("theme.css")).unwrap();
    symlink(&root, root.join("web/loop")).unwrap();
    let found = scan(&root).unwrap();
    assert_eq!(found.apps.len(), 1);
    assert!(found.tokens.is_empty());

    // Nor does a project replace a link that leads nowhere.
    symlink("nowhere", root.join("design")).unwrap();
    assert_eq!(in_the_way(&root.join("design")), ["."]);
    let err = create(&plain(&root.join("design"))).unwrap_err();
    assert!(matches!(err, SetupError::InTheWay { .. }));
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_is_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root) = repo(&[("web/package.json", NEXT), ("locked/package.json", NEXT)]);
    let locked = root.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&locked).is_ok(); // when tests run as root
    let found = scan(&root).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if !readable {
        assert_eq!(found.apps.len(), 1);
        assert_eq!(found.skipped[0].path, "locked");
    }
}

#[test]
fn an_existing_project_is_reported_and_not_scanned() {
    let (_dir, root) = repo(&[("package.json", NEXT)]);
    created(&plain(&root.join("design/app.screens")));
    // Another tool's file of the same name.
    put(&root, &[("other/screens.json", r#"{ "screens": [] }"#)]);
    let found = scan(&root).unwrap();
    assert_eq!(found.projects, ["design/app.screens"]);
    assert!(found.tokens.is_empty());
    let s = suggest(
        &found,
        &root.join("design/app.screens"),
        &Choices::default(),
    )
    .unwrap();
    assert!(s.in_the_way.contains(&"screens.json".to_owned()));
    let reason = s.reasons.iter().find(|r| r.field == "folder").unwrap();
    assert_eq!(reason.files, ["design/app.screens/screens.json"]);
}

// MARK: Creating

#[test]
fn nothing_is_overwritten() {
    let (_dir, root) = repo(&[("notes.txt", "mine")]);
    let folder = root.join("app.screens");
    created(&plain(&folder));
    let before = snapshot(&root);
    let err = create(&plain(&folder)).unwrap_err();
    assert!(err.to_string().contains("screens.json"), "{err}");
    assert_eq!(snapshot(&root), before);

    // Any one of a project's folders is enough, even without a manifest.
    for name in DESIGN_DIRS.iter().chain([&ASSETS_DIR]) {
        let folder = root.join(format!("{name}-repo"));
        put(&folder, &[(&format!("{name}/a.txt"), "mine")]);
        let before = snapshot(&root);
        assert_eq!(in_the_way(&folder), [*name]);
        let err = create(&plain(&folder)).unwrap_err();
        assert!(matches!(err, SetupError::InTheWay { .. }), "{err}");
        assert_eq!(snapshot(&root), before);
    }

    let err = create(&plain(&root.join("notes.txt"))).unwrap_err();
    assert!(matches!(err, SetupError::InTheWay { .. }), "{err}");
}

/// Setup, and undoing outside changes, miss a folder that is not in the list.
#[test]
fn every_folder_in_the_format_is_a_project_folder() {
    let spec = include_str!("../../../spec/format-v0.md");
    let layout = spec.split("## Folder layout").nth(1).unwrap();
    let layout = layout.split("```").nth(1).unwrap();
    let in_spec: BTreeSet<&str> = layout
        .lines()
        .filter_map(|line| line.strip_prefix("  ")?.split_once('/'))
        .map(|(dir, _)| dir)
        .collect();
    let listed: BTreeSet<&str> = DESIGN_DIRS.iter().copied().chain([ASSETS_DIR]).collect();
    assert_eq!(in_spec, listed);
}

#[test]
fn a_project_can_go_in_a_folder_with_other_files() {
    let (_dir, root) = repo(&[("README.md", "# Mine"), ("src/main.rs", "fn main() {}")]);
    let made = create(&plain(&root)).unwrap();
    assert_eq!(made.folder, root);
    let project = Project::open(&root).unwrap();
    assert!(errors(validate_project(&project)).is_empty());
    let files = snapshot(&root);
    assert_eq!(files["README.md"].as_deref(), Some(&b"# Mine"[..]));
    assert!(files.contains_key("src/main.rs"));
    assert!(!files.keys().any(|f| f.starts_with(".screens-setup")));
}

#[test]
fn a_failure_leaves_nothing_behind() {
    let (_dir, root) = repo(&[
        ("ok.css", ":root { --a: 1px }"),
        ("bad.tokens.json", "{ oops"),
    ]);
    let before = snapshot(&root);
    for folder in ["new/deep/p.screens", "."] {
        let mut setup = plain(&root.join(folder));
        setup.content = Content::Blank;
        setup.tokens = TokenSource::Import {
            files: vec![root.join("ok.css"), root.join("bad.tokens.json")],
        };
        let err = create(&setup).unwrap_err();
        assert!(err.to_string().contains("bad.tokens.json"), "{err}");
        assert_eq!(snapshot(&root), before);
    }
    // A project that would have errors is one too.
    let mut setup = plain(&root.join("new/p.screens"));
    setup.screen.width = 20.0;
    let err = create(&setup).unwrap_err();
    assert!(matches!(err, SetupError::Check(_)), "{err}");
    assert_eq!(snapshot(&root), before);
}

#[test]
fn values_that_cannot_be_used_name_their_field() {
    let (_dir, root) = repo(&[]);
    let field = |change: &dyn Fn(&mut Setup)| {
        let mut setup = plain(&root.join("p.screens"));
        change(&mut setup);
        match create(&setup).unwrap_err() {
            SetupError::Invalid { field, .. } => field,
            e => panic!("{e}"),
        }
    };
    assert_eq!(field(&|s| s.name = " ".into()), "name");
    assert_eq!(field(&|s| s.folder = "".into()), "folder");
    assert_eq!(field(&|s| s.screen.height = f64::NAN), "screen");
    assert_eq!(field(&|s| s.min_touch_target = 0.0), "minTouchTarget");
    assert_eq!(
        field(&|s| s.breakpoints = vec![bp("a.b", 1.0)]),
        "breakpoints"
    );
    assert_eq!(
        field(&|s| s.breakpoints = vec![bp("a", 1.0), bp("a", 2.0)]),
        "breakpoints"
    );
    assert_eq!(field(&|s| s.tokens = TokenSource::None), "content");
    assert_eq!(
        field(&|s| s.content = Content::Template { id: "nope".into() }),
        "content"
    );
    assert_eq!(
        field(&|s| {
            s.content = Content::Blank;
            s.tokens = TokenSource::Import { files: vec![] };
        }),
        "tokens"
    );
    assert!(snapshot(&root).is_empty());
}

#[test]
fn every_platform_and_content_gives_a_valid_project() {
    let (_dir, root) = repo(&[]);
    let found = scan(&root).unwrap();
    let all = [
        Platform::Ios,
        Platform::Web,
        Platform::Android,
        Platform::Ipados,
        Platform::Macos,
    ];
    let mut n = 0;
    for first in all {
        for second in all {
            for content in [
                Content::Starter,
                Content::Blank,
                Content::Template { id: "form".into() },
                Content::Template { id: "list".into() },
            ] {
                n += 1;
                let choices = Choices {
                    platforms: vec![first, second],
                    ..Default::default()
                };
                let folder = root.join(format!("{n}.screens"));
                let mut setup = suggest(&found, &folder, &choices).unwrap().setup;
                assert_eq!(setup.platforms[0], first);
                setup.content = content;
                let project = created(&setup);
                let warnings = validate_project(&project);
                // The dividers in the `list` template use tokens scoped to strokes.
                let odd: Vec<_> = warnings
                    .iter()
                    .filter(|d| d.code != "font-missing" && d.code != "token-scope")
                    .collect();
                assert!(odd.is_empty(), "{setup:#?}\n{odd:#?}");
                for screen in project.screens.values().chain(project.templates.values()) {
                    assert_eq!(screen.doc.width, first.profile().screen.width);
                }
            }
        }
    }
}

#[test]
fn breakpoints_can_be_changed_for_any_token_source() {
    let (_dir, root) = repo(&[("theme.css", THEME)]);
    let want = vec![bp("tab", 700.0), bp("lg", 1024.0), bp("wide", 1500.5)];
    let expected: Vec<_> = want.iter().map(|b| (b.name.clone(), b.min_width)).collect();
    let sources = [
        TokenSource::Starter,
        TokenSource::None,
        TokenSource::Import {
            files: vec![root.join("theme.css")],
        },
    ];
    for (n, tokens) in sources.into_iter().enumerate() {
        let mut setup = plain(&root.join(format!("{n}.screens")));
        if tokens != TokenSource::Starter {
            setup.content = Content::Blank;
        }
        setup.tokens = tokens;
        setup.breakpoints = want.clone();
        let project = created(&setup);
        assert_eq!(widths(&project), expected);
        if setup.content == Content::Starter {
            let home = &project.screens["home"].doc;
            assert_eq!(home.breakpoints.keys().collect::<Vec<_>>(), ["lg"]);
        }
    }
}

#[test]
fn imported_files_with_the_same_name_are_both_kept() {
    let (_dir, root) = repo(&[
        ("a/theme.css", ":root { --one: 1px }"),
        ("b/theme.css", ":root { --two: 2px; --odd: url(x) }"),
    ]);
    let mut setup = plain(&root.join("p.screens"));
    setup.content = Content::Blank;
    setup.tokens = TokenSource::Import {
        files: vec![root.join("a/theme.css"), root.join("b/theme.css")],
    };
    let made = create(&setup).unwrap();
    assert_eq!(made.skipped.len(), 1);
    let project = Project::open(made.folder).unwrap();
    assert_eq!(project.tokens.dimension("one").unwrap(), 1.0);
    assert_eq!(project.tokens.dimension("two").unwrap(), 2.0);
}

#[test]
fn code_root_is_written_only_when_asked_for() {
    let (_dir, root) = repo(&[]);
    let project = created(&plain(&root.join("a.screens")));
    assert_eq!(project.manifest.code_root, None);
    let mut setup = plain(&root.join("b.screens"));
    setup.code_root = Some("..".into());
    let project = created(&setup);
    assert_eq!(project.manifest.code_root.as_deref(), Some(".."));
}

#[test]
fn a_setup_survives_json() {
    let (_dir, root) = repo(&[("package.json", NEXT), ("app/globals.css", THEME)]);
    let found = scan(&root).unwrap();
    let s = suggested(&found);
    let sent = serde_json::to_value(&s).unwrap();
    assert_eq!(sent["setup"]["tokens"]["kind"], "import");
    assert_eq!(sent["setup"]["platforms"], json!(["web"]));
    let back: Setup = serde_json::from_value(sent["setup"].clone()).unwrap();
    assert_eq!(back, s.setup);
    serde_json::to_value(&found).unwrap();
}

#[test]
fn the_starter_files_are_the_example_project() {
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/starter.screens"
    );
    let mut on_disk = snapshot(Path::new(example));
    on_disk.retain(|_, contents| contents.is_some());
    let built_in: BTreeMap<_, _> = starter::files("Starter")
        .map(|(path, text)| (path.to_owned(), Some(text.into_bytes())))
        .collect();
    assert_eq!(built_in, on_disk);
    let quoted = starter::files("A \"B\"").next().unwrap().1;
    let manifest: Value = serde_json::from_str(&quoted).unwrap();
    assert_eq!(manifest["name"], "A \"B\"");
}

#[test]
fn a_project_goes_to_the_top_of_the_repository_by_default() {
    let (_dir, root) = repo(&[(".git/HEAD", ""), ("apps/web/package.json", NEXT)]);
    let app = root.join("apps/web");
    let s = suggest_in_default_folder(&scan(&app).unwrap(), &Choices::default()).unwrap();
    let name = &s.setup.name;
    assert_eq!(s.setup.folder, root.join(format!("{name}.screens")));
    assert_eq!(s.code_root.as_deref(), Some("../apps/web"));

    // What is written leads back to the app.
    let mut setup = s.setup.clone();
    setup.code_root = s.code_root;
    let made = create(&setup).unwrap();
    let project = Project::open(&made.folder).unwrap();
    let back = made.folder.join(project.manifest.code_root.unwrap());
    assert!(back.join("package.json").is_file());
}

#[test]
fn outside_a_repository_a_project_goes_in_the_scanned_folder() {
    let (_dir, root) = repo(&[("package.json", NEXT)]);
    let s = suggest_in_default_folder(&scan(&root).unwrap(), &Choices::default()).unwrap();
    assert_eq!(s.setup.folder.parent(), Some(root.as_path()));
    assert_eq!(s.code_root.as_deref(), Some(".."));
}

#[test]
fn the_code_root_never_leads_out_of_the_repository() {
    let (dir, root) = repo(&[(".git/HEAD", ""), ("app/package.json", NEXT)]);
    let app = root.join("app");
    let from = |folder: &Path| code_root(&app, folder);
    assert_eq!(from(&dir.path().join("x.screens")), None);
    assert_eq!(from(&app), None);
    assert_eq!(from(&app.join("x.screens")).as_deref(), Some(".."));
    assert_eq!(
        from(&root.join("design/x.screens")).as_deref(),
        Some("../../app")
    );
}

#[test]
fn a_folder_name_is_one_every_system_allows() {
    let name = |name| {
        let folder = folder_in(Path::new("in"), name);
        assert_eq!(folder.parent(), Some(Path::new("in")));
        folder.file_name().unwrap().to_str().unwrap().to_owned()
    };
    assert_eq!(name("Shop"), "Shop.screens");
    assert_eq!(name(" a/b: c? "), "a-b- c-.screens");
    assert_eq!(name("../x"), "-x.screens");
    assert_eq!(name(" "), "Untitled.screens");
}

#[test]
fn answers_replace_only_what_they_answer() {
    let (_dir, root) = repo(&[
        (".git/HEAD", ""),
        ("web/package.json", NEXT),
        ("web/theme.css", THEME),
    ]);
    let found = scan(&root).unwrap();
    let s = plan(&found, &Answers::default()).unwrap();
    assert!(matches!(s.setup.tokens, TokenSource::Import { .. }));
    assert_eq!(s.setup.content, Content::Blank);
    assert_eq!(s.setup.code_root.as_deref(), Some(".."));

    let answers = Answers {
        name: Some(" Till ".into()),
        platforms: vec![Platform::Macos, Platform::Web],
        tokens: Some(TokenChoice::Starter),
        link_code: Some(false),
        ..Answers::default()
    };
    let s = plan(&found, &answers).unwrap();
    assert_eq!(s.setup.name, "Till");
    assert_eq!(s.setup.folder, root.join("Till.screens"));
    assert_eq!(s.setup.screen.width, 1280.0);
    assert_eq!(s.setup.content, Content::Starter);
    assert_eq!(s.setup.code_root, None);
    let reasons = |field| s.reasons.iter().filter(|r| r.field == field).count();
    assert_eq!((reasons("name"), reasons("tokens")), (0, 0));
    let made = create(&s.setup).unwrap();
    assert_eq!(
        errors(validate_project(&Project::open(&made.folder).unwrap())),
        []
    );

    // In the way of the next one, which another folder avoids.
    assert!(!plan(&found, &answers).unwrap().in_the_way.is_empty());
    let elsewhere = Answers {
        folder: Some("web/../design/x.screens".into()),
        ..answers
    };
    let s = plan(&found, &elsewhere).unwrap();
    assert_eq!(s.setup.folder, root.join("design/x.screens"));
    assert_eq!(s.in_the_way, Vec::<String>::new());
}

#[test]
fn answers_that_do_not_go_together_name_their_field() {
    let (dir, root) = repo(&[
        ("package.json", NEXT),
        ("theme.css", THEME),
        ("other.css", ":root { --ink: #111; }"),
    ]);
    let found = scan(&root).unwrap();
    let fails = |answers: Answers| match plan(&found, &answers) {
        Err(SetupError::Invalid { field, .. }) => field,
        other => panic!("{other:?}"),
    };
    let files = |file: &str| vec![file.to_owned()];
    assert_eq!(
        fails(Answers {
            tokens: Some(TokenChoice::Starter),
            token_files: files("theme.css"),
            ..Answers::default()
        }),
        "tokenFiles"
    );
    assert_eq!(
        fails(Answers {
            token_files: files("nope.css"),
            ..Answers::default()
        }),
        "tokenFiles"
    );
    assert_eq!(
        fails(Answers {
            start: Some(Start::Form),
            ..Answers::default()
        }),
        "start"
    );
    assert_eq!(
        fails(Answers {
            folder: Some(dir.path().join("away.screens")),
            link_code: Some(true),
            ..Answers::default()
        }),
        "linkCode"
    );
    // Naming a file is choosing to import it.
    let s = plan(
        &found,
        &Answers {
            token_files: files("other.css"),
            ..Answers::default()
        },
    );
    let wanted = TokenSource::Import {
        files: vec![root.join("other.css")],
    };
    assert_eq!(s.unwrap().setup.tokens, wanted);
}

#[test]
fn the_project_of_an_app_is_found_from_the_apps_folder() {
    const PROJECT: &str = r#"{ "format": "screens/0", "name": "One" }"#;
    let (_dir, root) = repo(&[
        (".git/HEAD", ""),
        ("web/package.json", NEXT),
        ("examples/one.screens/screens.json", PROJECT),
        // Another tool's file.
        ("src/screens.json", "{}"),
    ]);
    let near = |folder: &str| -> Vec<PathBuf> { projects_near(&root.join(folder)) };
    // Only deeper inside, so it counts for a folder it is in.
    assert_eq!(near(""), [root.join("examples/one.screens")]);
    assert_eq!(near("web"), Vec::<PathBuf>::new());
    assert_eq!(near("nowhere"), Vec::<PathBuf>::new());

    // The repo's own goes before that, and is found from the app too.
    let write = |file: &str| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, PROJECT).unwrap();
    };
    write("shop.screens/screens.json");
    assert_eq!(near(""), [root.join("shop.screens")]);
    assert_eq!(near("web"), [root.join("shop.screens")]);
    write("till.screens/screens.json");
    let both = [root.join("shop.screens"), root.join("till.screens")];
    assert_eq!(near("web"), both);
    assert_eq!(near("till.screens"), [root.join("till.screens")]);
}

#[test]
fn web_first_says_that_it_starts_at_phone_width() {
    let (_dir, root) = repo(&[("package.json", NEXT)]);
    let s = plan(&scan(&root).unwrap(), &Answers::default()).unwrap();
    assert_eq!(s.setup.screen.width, 390.0);
    let reason = s.reasons.iter().find(|r| r.field == "screen").unwrap();
    assert!(reason.message.contains("phone width"), "{}", reason.message);
}

#[test]
fn files_that_look_like_tokens_are_named_when_none_can_be_imported() {
    let set = "Shop/Assets.xcassets/Brand";
    let files = [
        ("package.json".to_owned(), NEXT),
        (format!("{set}/Ink.colorset/Contents.json"), "not read"),
        (format!("{set}/Page.colorset/Contents.json"), "{}"),
        ("app/src/main/res/values/colors.xml".into(), "<resources/>"),
        ("web/theme.ts".into(), "throw new Error()"),
        ("web/colors.js".into(), ""),
        ("node_modules/lib/theme.js".into(), ""),
        ("ignored/theme.scss".into(), ""),
        (".gitignore".into(), "ignored/"),
        (".git/HEAD".into(), ""),
    ];
    let files: Vec<_> = files.iter().map(|(f, text)| (f.as_str(), *text)).collect();
    let (_dir, root) = repo(&files);
    let found = scan(&root).unwrap();
    let seen: Vec<_> = found
        .looks_like_tokens
        .iter()
        .map(|l| (l.count, l.files.join(" ")))
        .collect();
    assert_eq!(
        seen,
        [
            (2, "Shop/Assets.xcassets".to_owned()),
            (1, "app/src/main/res/values/colors.xml".into()),
            (2, "web/colors.js web/theme.ts".into()),
        ]
    );
    assert!(found.skipped.is_empty());
    let mut s = suggested(&found);
    let help = s.token_help.take().unwrap();
    assert_eq!(
        help.text,
        "Shop/Assets.xcassets has 2 color sets. \
         app/src/main/res/values/colors.xml looks like Android resources. \
         web/colors.js and 1 other file look like a JavaScript or TypeScript theme. \
         Screens can’t read tokens from these. Ask an agent to convert them, or start without tokens."
    );
    assert!(help.link.ends_with("docs/importing-tokens.md"));
    // It changes nothing else, and the project can be made.
    assert_eq!(s.setup.tokens, TokenSource::Starter);
    s.setup.folder = root.join("p.screens");
    created(&s.setup);

    // With tokens to import, there is nothing to explain.
    put(&root, &[("web/app.css", ":root { --brand: #00f }")]);
    let found = scan(&root).unwrap();
    assert_eq!(found.looks_like_tokens.len(), 3);
    assert!(suggested(&found).token_help.is_none());
}

#[test]
fn css_files_of_a_new_project_can_refer_to_each_other() {
    let (_dir, root) = repo(&[
        ("package.json", NEXT),
        (
            "a.css",
            ":root { --link: var(--blue); --card: var(--none) }",
        ),
        ("b.css", ":root { --blue: #2457f5 }"),
    ]);
    let mut setup = plain(&root.join("p.screens"));
    setup.content = Content::Blank;
    setup.tokens = TokenSource::Import {
        files: vec![root.join("a.css"), root.join("b.css")],
    };
    let made = create(&setup).unwrap();
    assert_eq!(
        made.skipped,
        ["a.css: card: refers to `none`, which is not in the file or the project"]
    );
    assert_eq!(made.diagnostics, []);
    let tokens = Project::open(&made.folder).unwrap().tokens;
    assert_eq!(tokens.color("link").unwrap().to_hex(), "#2457f5");
}

#[test]
fn css_variables_that_lead_nowhere_are_left_out_of_a_new_project() {
    let theme = "@theme inline { --font-sans: var(--font-sans); --font-body: var(--font-sans);
  --color-primary: var(--primary); --color-chart-1: var(--chart-1) }
:root { --primary: #0055ff; --chart-1: var(--color-blue-300) }
.dark { --primary: #88aaff; --chart-1: var(--color-blue-500) }";
    let (_dir, root) = repo(&[
        ("package.json", NEXT),
        ("app/globals.css", theme),
        ("b.css", ":root { --bar: var(--chart-1); --x: var(--y) }"),
        ("c.css", ":root { --y: var(--x) }"),
    ]);
    let mut setup = plain(&root.join("p.screens"));
    setup.content = Content::Blank;
    setup.tokens = TokenSource::Import {
        files: ["app/globals.css", "b.css", "c.css"]
            .map(|f| root.join(f))
            .to_vec(),
    };
    let made = create(&setup).unwrap();
    assert_eq!(
        made.skipped,
        [
            "globals.css: --font-sans: var(--font-sans) (refers to itself)",
            "globals.css: chart.1: refers to `color.blue.300`, which is not in the file or the project",
            "globals.css: color.chart.1: refers to `chart.1`, which was skipped",
            "globals.css: font.body: refers to `font.sans`, which was skipped",
            "b.css: bar: refers to `chart.1`, which was skipped",
            "b.css: x: refers to itself through `y`",
            "c.css: y: refers to itself through `x`",
        ]
    );
    assert_eq!(made.diagnostics, []);
    let project = Project::open(&made.folder).unwrap();
    let mut modes = project.modes.defaults();
    let primary = |modes: &_| {
        let tokens = project.tokens_in(modes);
        tokens.color("color.primary").unwrap().to_hex()
    };
    assert_eq!(primary(&modes), "#0055ff");
    modes.insert("color-mode".into(), "dark".into());
    assert_eq!(primary(&modes), "#88aaff");
}

#[test]
fn a_dark_token_file_becomes_a_mode_of_the_new_project() {
    let theme = |page: &str, ink: &str| {
        format!(
            r##"{{ "color": {{ "$type": "color", "page": {{ "$value": "{page}" }}, "ink": {{ "$value": "{ink}" }}, "same": {{ "$value": "#808080" }} }},
            "breakpoint": {{ "md": {{ "$type": "dimension", "$value": "700px" }} }} }}"##
        )
    };
    let (light, dark) = (theme("#ffffff", "#111111"), theme("#000000", "#eeeeee"));
    let contrast = theme("#000000", "#ffffff");
    let (_dir, root) = repo(&[
        ("package.json", NEXT),
        // By name alone, the dark ones would come first.
        ("t/dark-hc.tokens.json", &contrast),
        ("t/dark.tokens.json", &dark),
        ("t/light-hc.tokens.json", &contrast),
        ("t/light.tokens.json", &light),
    ]);
    let found = scan(&root).unwrap();
    let pairs: Vec<_> = found.tokens.iter().map(|t| t.dark_for.as_deref()).collect();
    let (hc, plain) = (Some("t/light-hc.tokens.json"), Some("t/light.tokens.json"));
    assert_eq!(pairs, [hc, plain, None, None]);

    // Choosing the files is enough to get the mode, in any order.
    let answers = Answers {
        token_files: vec!["t/dark.tokens.json".into(), "t/light.tokens.json".into()],
        ..Answers::default()
    };
    let project = created(&plan(&found, &answers).unwrap().setup);
    let mut modes = project.modes.defaults();
    let color = |modes: &_, path| project.tokens_in(modes).color(path).unwrap().to_hex();
    assert_eq!(color(&modes, "color.page"), "#ffffff");
    modes.insert("color-mode".into(), "dark".into());
    assert_eq!(color(&modes, "color.page"), "#000000");
    let saved = |file: &str| std::fs::read_to_string(project.root.join("tokens").join(file));
    let mode = saved("color-mode/light-dark.tokens.json").unwrap();
    assert!(
        mode.contains("dark.tokens.json") && !mode.contains("same"),
        "{mode}"
    );
    assert!(saved("dark.tokens.json").is_err());

    // The dark one alone is what was asked for.
    let answers = Answers {
        token_files: vec!["t/dark.tokens.json".into()],
        name: Some("Night".into()),
        ..Answers::default()
    };
    let project = created(&plan(&found, &answers).unwrap().setup);
    assert!(project.modes.collections.is_empty());
}

#[test]
fn a_dark_theme_is_suggested_with_its_light_one() {
    let theme = |page: &str| {
        format!(
            r##"{{ "page": {{ "$type": "color", "$value": "{page}" }}, "breakpoint": {{ "md": {{ "$type": "dimension", "$value": "700px" }} }} }}"##
        )
    };
    let (_dir, root) = repo(&[
        ("package.json", NEXT),
        ("dark/colors.tokens.json", &theme("#000000")),
        ("light/colors.tokens.json", &theme("#ffffff")),
    ]);
    let found = scan(&root).unwrap();
    let s = suggested(&found);
    let files = ["light/colors.tokens.json", "dark/colors.tokens.json"];
    let files = files.map(|f| root.join(f)).to_vec();
    assert_eq!(s.setup.tokens, TokenSource::Import { files });
    assert_eq!(s.setup.breakpoints.len(), 1);
    let said: Vec<_> = s.reasons.iter().filter(|r| r.field == "tokens").collect();
    assert_eq!(said[0].message, "2 tokens can be imported");
    assert_eq!(said[1].files, ["dark/colors.tokens.json"]);
}

// MARK: Token JSON with other names

/// The older format of Style Dictionary, one entry for each path and value.
fn older(tokens: &[(&str, &str)]) -> String {
    let mut doc = json!({});
    for (path, value) in tokens {
        let mut at = &mut doc;
        for name in path.split('.') {
            at = &mut at[name];
        }
        *at = json!({ "value": value });
    }
    doc.to_string()
}

fn imported(s: &Suggestion, root: &Path) -> Vec<String> {
    let TokenSource::Import { files } = &s.setup.tokens else {
        panic!("{:?}", s.setup.tokens)
    };
    files
        .iter()
        .map(|f| f.strip_prefix(root).unwrap().to_string_lossy())
        .map(|f| f.replace('\\', "/"))
        .collect()
}

#[test]
fn token_json_in_folders_for_each_brand_and_theme_is_imported_as_one() {
    let colors = |ink: &str| older(&[("color.ink", ink), ("color.brand", "#2457f5")]);
    let semantic = older(&[
        ("text.default", "{color.ink}"),
        ("text.link", "{color.brand}"),
        ("text.more", "{color.ink}"),
    ]);
    let parts = older(&[("badge.text", "{text.default}")]);
    let mut files = vec![("package.json".to_owned(), NEXT.to_owned())];
    for brand in ["acme", "zeta"] {
        for (theme, ink) in [("dark", "#eeeeee"), ("light", "#111111")] {
            let folder = format!("tokens/{brand}-{theme}");
            files.push((format!("{folder}/colors.json"), colors(ink)));
            files.push((format!("{folder}/semantic.json"), semantic.clone()));
            files.push((format!("{folder}/components.json"), parts.clone()));
        }
    }
    let files: Vec<_> = files.iter().map(|(f, t)| (f.as_str(), &**t)).collect();
    let (_dir, root) = repo(&files);
    let found = scan(&root).unwrap();
    assert_eq!(found.tokens.len(), 12);
    assert!(found.tokens.iter().all(|t| t.kind == TokenKind::Json));
    let mut s = suggested(&found);
    let mut files = imported(&s, &root);
    files.sort();
    let wanted = ["dark", "light"].iter().flat_map(|theme| {
        ["colors", "components", "semantic"].map(|f| format!("tokens/acme-{theme}/{f}.json"))
    });
    assert_eq!(files, wanted.collect::<Vec<_>>());

    s.setup.folder = root.join("p.screens");
    let project = created(&s.setup);
    let mut modes = project.modes.defaults();
    let color = |modes: &_, path| project.tokens_in(modes).color(path).unwrap().to_hex();
    assert_eq!(color(&modes, "badge.text"), "#111111");
    modes.insert("color-mode".into(), "dark".into());
    assert_eq!(color(&modes, "badge.text"), "#eeeeee");
    assert_eq!(color(&modes, "text.link"), "#2457f5");
    let saved = std::fs::read_to_string(project.root.join("tokens/tokens.tokens.json")).unwrap();
    assert!(saved.contains("{color.ink}"), "{saved}");
    assert!(saved.contains("semantic.json"), "{saved}");
}

#[test]
fn token_json_in_one_folder_leaves_out_other_themes_and_platforms() {
    let theme = |ink: &str| older(&[("color.ink", ink), ("color.page", "#808080")]);
    let platform = |size: &str| older(&[("font.size", size)]);
    let semantic = older(&[("text.default", "{color.ink}")]);
    let more = older(&[("link.default", "{color.ink}")]);
    let (_dir, root) = repo(&[
        ("tokens/$themes.json", r#"[{ "value": "x" }]"#),
        ("tokens/platform-android.json", &platform("16px")),
        ("tokens/platform-ios.json", &platform("17px")),
        ("tokens/platform-web.json", &platform("18px")),
        ("tokens/theme-dark-hc.json", &theme("#ffffff")),
        ("tokens/theme-dark.json", &theme("#eeeeee")),
        ("tokens/theme-light-hc.json", &theme("#000000")),
        ("tokens/theme-light.json", &theme("#111111")),
        ("tokens/theme-semantics-light-hc.json", &more),
        ("tokens/theme-semantics-light.json", &more),
        ("tokens/theme-semantics.json", &semantic),
    ]);
    let found = scan(&root).unwrap();
    let files = |platforms: &[Platform]| {
        let choices = Choices {
            platforms: platforms.to_vec(),
            ..Choices::default()
        };
        let mut s = suggest(&found, &root.join("p.screens"), &choices).unwrap();
        s.setup.folder = root.join(format!("p{}.screens", platforms.len()));
        created(&s.setup);
        let mut files = imported(&s, &root);
        files.sort();
        files
    };
    let wanted = |platform: &str| {
        let names = [
            platform,
            "theme-dark",
            "theme-light",
            "theme-semantics",
            "theme-semantics-light",
        ];
        let mut files: Vec<_> = names.iter().map(|n| format!("tokens/{n}.json")).collect();
        files.sort();
        files
    };
    assert_eq!(files(&[]), wanted("platform-web"));
    assert_eq!(files(&[Platform::Ios]), wanted("platform-ios"));
}

#[test]
fn token_json_comes_with_the_files_it_refers_to() {
    let theme = older(&[
        ("text.default", "{gray.900}"),
        ("text.gone", "{nowhere.at.all}"),
        ("page", "#ffffff"),
    ]);
    let (_dir, root) = repo(&[
        ("src/semantic/theme.json", &theme),
        // The nearest of two that have it, though a copy has the same tokens.
        (
            "src/primitives/colors.json",
            &older(&[("gray.900", "#111111")]),
        ),
        ("old/colors.json", &older(&[("gray.900", "#222222")])),
        ("old/theme.json", &older(&[("page", "#000000")])),
    ]);
    let mut s = suggested(&scan(&root).unwrap());
    let wanted = ["src/semantic/theme.json", "src/primitives/colors.json"];
    assert_eq!(imported(&s, &root), wanted);
    s.setup.folder = root.join("p.screens");
    let made = create(&s.setup).unwrap();
    assert_eq!(
        made.skipped,
        ["text.gone: refers to `nowhere.at.all`, which is not in the file or the project"]
    );
    let tokens = Project::open(&made.folder).unwrap().tokens;
    assert_eq!(tokens.color("text.default").unwrap().to_hex(), "#111111");
}

#[test]
fn json_that_is_not_tokens_is_never_found() {
    let tokens = older(&[("ink", "#111111")]);
    let settings = json!({
        "theme": { "type": "string", "value": "dark" },
        "accent": { "type": "color", "value": "#ff0000" },
        "size": { "type": "number", "value": 12 },
        "title": { "type": "text", "value": "Hello" },
    });
    let (_dir, root) = repo(&[
        ("package.json", NEXT),
        // By name.
        ("data/figma.json", &tokens),
        ("tests/tokens/colors.json", &tokens),
        ("web/__fixtures__/theme.json", &tokens),
        // By what is in them.
        ("tokens/tsconfig.json", r#"{ "compilerOptions": {} }"#),
        ("tokens/broken.json", r##"{ "ink": { "value": "#111" "##),
        ("tokens/list.json", r##"[{ "value": "#111111" }]"##),
        (
            "editor/theme.json",
            r##"{ "colors": { "editor.background": "#111111" } }"##,
        ),
        (
            "l10n/colors.json",
            r#"{ "red": { "value": "Red" }, "blue": { "value": "Blue" } }"#,
        ),
        ("form/theme.json", &settings.to_string()),
        (
            "chart/spacing.json",
            r#"{ "bar": { "type": "number", "value": 12 } }"#,
        ),
        (
            "api/token.json",
            r#"{ "token": { "type": "string", "value": "abc" } }"#,
        ),
    ]);
    let found = scan(&root).unwrap();
    let files: Vec<_> = found.tokens.iter().map(|t| &t.file).collect();
    assert!(files.is_empty(), "{files:?}");
    assert_eq!(found.skipped, []);
    assert!(!found.truncated);
    assert_eq!(suggested(&found).setup.tokens, TokenSource::Starter);
}

#[test]
fn the_folder_scanned_can_be_the_one_with_the_tokens() {
    let tokens = older(&[("ink", "#111111")]);
    let (_dir, root) = repo(&[
        ("tokens/light/base.json", &tokens),
        ("app/base.json", &tokens),
    ]);
    let count = |folder: &str| scan(&root.join(folder)).unwrap().tokens.len();
    assert_eq!((count("tokens"), count("tokens/light")), (1, 1));
    assert_eq!(count("app"), 0);
}

#[test]
fn guessing_has_a_limit_of_its_own() {
    let (_dir, root) = repo(&[
        ("app.css", ":root { --brand: #00f }"),
        ("a/colors.json", "{}"),
        ("b/colors.json", &older(&[("ink", "#111111")])),
    ]);
    let limits = Limits {
        guess_bytes: 1,
        ..Limits::default()
    };
    let found = scan_with(&root, &limits).unwrap();
    let files: Vec<_> = found.tokens.iter().map(|t| t.file.as_str()).collect();
    assert_eq!((files, found.truncated), (vec!["app.css"], true));
}

#[test]
fn a_token_file_can_be_named_whatever_it_is_called() {
    let brand = r##"{ "ink": { "value": "#123456" }, "breakpoint": { "wide": { "value": "900px", "type": "dimension" } } }"##;
    let (dir, root) = repo(&[
        ("package.json", NEXT),
        ("web/theme.js", ""),
        ("design/brand.json", brand),
        ("design/data.json", r#"{ "a": 1 }"#),
    ]);
    let found = scan(&root).unwrap();
    assert!(found.tokens.is_empty() && suggested(&found).token_help.is_some());
    put(dir.path(), &[("outside.json", brand)]);
    let answers = |file: &str| Answers {
        token_files: vec![file.into()],
        ..Answers::default()
    };
    for file in ["design/brand.json", "./design/brand.json"] {
        let s = plan(&found, &answers(file)).unwrap();
        assert_eq!(imported(&s, &root), ["design/brand.json"]);
        assert_eq!(s.setup.breakpoints, [bp("wide", 900.0)]);
        assert!(s.token_help.is_none());
    }
    let project = created(&plan(&found, &answers("design/brand.json")).unwrap().setup);
    assert_eq!(project.tokens.color("ink").unwrap().to_hex(), "#123456");
    for (file, why) in [
        ("design/data.json", "not token JSON"),
        ("design/none.json", "design/none.json"),
        ("web/theme.js", "only JSON and CSS"),
        ("../outside.json", "not in the folder"),
    ] {
        match plan(&found, &answers(file)).unwrap_err() {
            SetupError::Invalid { field, reason } => {
                assert_eq!(field, "tokenFiles");
                assert!(reason.contains(why), "{reason}");
            }
            e => panic!("{e}"),
        }
    }
}
