//! Finding the screens of a SwiftUI app in its source.

use screens_core::Project;
use screens_core::setup::{AppPages, OpensAs, app_screens, find_app_screens};
use serde_json::json;
use std::path::Path;

const XCODE: &str = "SDKROOT = iphoneos;\nTARGETED_DEVICE_FAMILY = 1;";

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn app(files: &[(&str, &str)]) -> AppPages {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("Shop.xcodeproj/project.pbxproj", XCODE)]);
    write(dir.path(), files);
    let mut found = find_app_screens(dir.path()).unwrap();
    assert!(found.skipped.is_empty() && !found.truncated);
    assert_eq!(found.apps.len(), 1);
    found.apps.remove(0)
}

/// The views named in `body`, one line for each `struct`, and how they open.
fn opened(views: &[&str], code: &str) -> Vec<(String, OpensAs)> {
    let mut text: String = views
        .iter()
        .map(|v| format!("struct {v}: View {{ var body: some View {{ Text(\"\") }} }}\n"))
        .collect();
    text += code;
    let app = app(&[("Shop/App.swift", &text)]);
    let screens = app.screens.into_iter();
    screens.map(|s| (s.route, s.opens_as.unwrap())).collect()
}

fn list(expected: &[(&str, OpensAs)]) -> Vec<(String, OpensAs)> {
    expected
        .iter()
        .map(|(v, o)| ((*v).to_owned(), *o))
        .collect()
}

#[test]
fn every_way_to_open_a_screen() {
    let found = opened(
        &[
            "Root", "Login", "Cart", "Item", "Help", "Intro", "Prefs", "Row",
        ],
        r#"
@main struct ShopApp: App {
    var body: some Scene {
        WindowGroup {
            if signedIn {
                NavigationStack { Root() }
            } else {
                Login()
            }
        }
        Settings { Prefs() }
    }
}
extension Root {
    var content: some View {
        List(items) { item in
            NavigationLink(value: item) { Row(item: item) }
            NavigationLink { Item(item) } label: { Row(item: item) }
            NavigationLink(destination: Help()) { Row(item: item) }
        }
        .navigationDestination(for: Item.ID.self) { id in
            switch id {
            case .cart: Cart()
            default: Item(id)
            }
        }
        .fullScreenCover(isPresented: $intro, onDismiss: { Row() }, content: { Intro() })
    }
}
"#,
    );
    assert_eq!(
        found,
        list(&[
            ("Login", OpensAs::Window),
            ("Root", OpensAs::Window),
            ("Cart", OpensAs::Push),
            ("Help", OpensAs::Push),
            ("Item", OpensAs::Push),
            ("Intro", OpensAs::Cover),
            ("Prefs", OpensAs::Settings),
        ])
    );
}

#[test]
fn tabs_new_and_old() {
    let found = opened(
        &["Home", "Search", "Saved", "Badge"],
        r#"
struct Main: View {
    var body: some View {
        TabView(selection: $tab) {
            Home()
                .tabItem { Label("Home", systemImage: "house") }
            Tab("Search", systemImage: "x", value: 1) { NavigationStack { Search() } }
            Tab(value: 2) { Saved() } label: { Badge() }
        }
    }
}
"#,
    );
    assert_eq!(
        found,
        list(&[
            ("Home", OpensAs::Tab),
            ("Saved", OpensAs::Tab),
            ("Search", OpensAs::Tab),
        ])
    );
}

/// What is in a stack or on top of a screen is a part of it.
#[test]
fn parts_of_a_screen_are_left_out() {
    let found = opened(
        &["Editor", "Header", "Toast", "Filters", "Wrapped", "Card"],
        r#"
struct Main: View {
    var body: some View {
        VStack { Header() }
            .sheet(isPresented: $editing) {
                Editor(store: store)
                    .overlay(Toast())
                    .toolbar { Header() }
            }
            .sheet(isPresented: $inline) { VStack { Header(); Card() } }
            .popover(isPresented: $filtering) { Filters() }
            .sheet(isPresented: $card) { Card { Wrapped() } }
    }
}
#Preview { Text("").sheet(isPresented: $x) { Toast() } }
"#,
    );
    assert_eq!(
        found,
        list(&[("Card", OpensAs::Sheet), ("Editor", OpensAs::Sheet)])
    );
}

#[test]
fn comments_and_strings_are_not_code() {
    let found = opened(
        &["Real", "Fake"],
        r##"
struct Main: View {
    var body: some View {
        // .sheet(isPresented: $a) { Fake() }
        /* .sheet { /* nested */ Fake() } */
        Text("} .sheet { Fake() } \(names.map { "\($0) {" }.joined()) {")
        Text(#"\(not) " { "#)
        Text("""
            .sheet { Fake() } " {
            """)
            .sheet(isPresented: $a) { Real() } // {
    }
}
"##,
    );
    assert_eq!(found, list(&[("Real", OpensAs::Sheet)]));
}

/// Broken or odd source must not stop the search.
#[test]
fn any_text_can_be_read() {
    for text in [
        "struct A: View {",
        "struct A: View }}}}) ] \"",
        "struct A: View { \"\\(\"\\(",
        "struct Ünï: View { } \"\"\" é /* ü",
        "struct",
        "extension A: View where",
    ] {
        app(&[("Shop/A.swift", text)]);
    }
}

#[test]
fn only_swiftui_is_covered() {
    let uikit = app(&[("Shop/Cart.swift", "class Cart: UIViewController {}")]);
    assert!(!uikit.covered && !uikit.guessed);
    assert!(uikit.note.unwrap().contains("SwiftUI"));

    let unopened = app(&[("Shop/Cart.swift", "struct Cart<A: Equatable>: View {}")]);
    assert!(unopened.covered && unopened.screens.is_empty());
    assert!(unopened.note.is_some());

    // Tests open views too.
    let code = "struct Cart: View {}\nlet a = Text(\"\").sheet(isPresented: $a) { Cart() }";
    let tested = app(&[
        ("Shop/Cart.swift", "struct Cart: View {}"),
        ("ShopTests/Cart.swift", code),
        ("Shop/CartTests.swift", code),
    ]);
    assert!(tested.screens.is_empty());
}

#[test]
fn names_are_made_from_types() {
    let views = [
        "PullRequestsSheet",
        "SettingsView",
        "OpenURLSheet",
        "View2FA",
        "Screen",
    ];
    let code: String = views
        .iter()
        .map(|v| format!("struct {v}: View {{}}\nlet x = y.sheet(item: $z) {{ {v}() }}\n"))
        .collect();
    let app = app(&[("Shop/App.swift", &code)]);
    let names: Vec<_> = app.screens.iter().map(|s| &*s.name).collect();
    assert_eq!(
        names,
        ["Open URL", "Pull requests", "Screen", "Settings", "View2FA"]
    );
}

#[test]
fn screens_that_share_a_file_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let both = "struct Cart: View {}\nstruct Pay: View {}\n";
    let main = "struct Help: View {}\nlet a = b.sheet(item: $c) { Cart() }.sheet(item: $d) { Pay() }.sheet(item: $e) { Help() }";
    write(
        root,
        &[
            ("Shop.xcodeproj/project.pbxproj", XCODE),
            ("Shop/Cart.swift", both),
            ("Shop/Main.swift", main),
        ],
    );
    let project = root.join("shop.screens");
    let screen = |id: &str, code: serde_json::Value| {
        json!({ "format": "screens/0", "id": id, "name": id, "width": 390, "height": 844,
            "code": code, "children": [] })
        .to_string()
    };
    let manifest = json!({ "format": "screens/0", "name": "Shop", "codeRoot": ".." });
    let pay = json!({ "route": "Pay", "source": "Shop/Cart.swift" });
    write(
        &project,
        &[
            ("screens.json", &manifest.to_string()),
            ("screens/checkout.json", &screen("checkout", pay)),
            // The only one in its file needs no route.
            (
                "screens/help.json",
                &screen("help", json!({ "source": "Shop/Main.swift" })),
            ),
        ],
    );
    let found = app_screens(&Project::open(&project).unwrap()).unwrap();
    let drawn: Vec<_> = found.apps[0]
        .screens
        .iter()
        .map(|s| (&*s.route, s.screen.as_deref()))
        .collect();
    assert_eq!(
        drawn,
        [
            ("Cart", None),
            ("Help", Some("help")),
            ("Pay", Some("checkout"))
        ]
    );
}

/// An app can have a modifier of its own that opens a view, as a sheet on an
/// iPad and by navigation on an iPhone.
#[test]
fn a_modifier_of_the_app_can_open_a_screen() {
    let found = opened(
        &["Order", "Receipt", "Badge", "Map", "Row"],
        r#"
extension View {
    func detail<Item: Hashable, Shown: View>(
        path: Binding<[Item]>,
        @ViewBuilder destination: @escaping (Item) -> Shown
    ) -> some View {
        modifier(Detail(path: path, destination: destination))
    }
    func receipt<Shown: View>(@ViewBuilder of shown: @escaping () -> Shown, on: Binding<Bool>) -> some View {
        fullScreenCover(isPresented: on) { shown() }
    }
    func badge<Mark: View>(@ViewBuilder mark: () -> Mark) -> some View {
        overlay { mark() }
    }
}
private struct Detail<Item: Hashable, Shown: View>: ViewModifier {
    @Binding var path: [Item]
    @ViewBuilder var destination: (Item) -> Shown
    func body(content: Content) -> some View {
        if wide {
            content.sheet(item: top) { item in destination(item) }
        } else {
            content.navigationDestination(for: Item.self, destination: destination)
        }
    }
}
let a = list.detail(path: $path) { item in Order(item: item) }
let b = list.receipt(of: { Receipt() }, on: $shown)
let c = list.badge { Badge() }
let d = list.detail(path: $path, destination: { _ in Map() })
let e = list.other { Row() }
"#,
    );
    assert_eq!(
        found,
        list(&[
            ("Map", OpensAs::Push),
            ("Order", OpensAs::Push),
            ("Receipt", OpensAs::Cover)
        ])
    );
}
