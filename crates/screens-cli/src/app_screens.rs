//! `screens app-screens` as text.

use screens_core::setup::AppScreens;

pub fn print(found: &AppScreens) {
    if found.apps.is_empty() {
        println!("No app found in {}", found.root.display());
    }
    for app in &found.apps {
        let name = app.name.as_deref().unwrap_or("App");
        let count = match app.screens.len() {
            1 => "1 screen".to_owned(),
            n => format!("{n} screens"),
        };
        let drawn = app.screens.iter().filter(|s| s.screen.is_some()).count();
        print!("{name} ({}, {}): ", app.made_with, app.file);
        match &app.note {
            Some(note) => println!("{note}"),
            None if drawn > 0 => println!("{count}, {drawn} in the project"),
            None => println!("{count}"),
        }
        for screen in &app.screens {
            let mut line = format!("  {}  {}  {}", screen.route, screen.name, screen.source);
            if !screen.needs.is_empty() {
                line += &format!(", needs a value for {}", screen.needs.join(", "));
            }
            if let Some(id) = &screen.screen {
                line += &format!(", in the project as {id}");
            }
            println!("{line}");
        }
    }
    for skipped in &found.skipped {
        eprintln!("Skipped {}: {}", skipped.path, skipped.reason);
    }
    if found.truncated {
        eprintln!("The folder is too large to look through, so there may be more.");
    }
}
