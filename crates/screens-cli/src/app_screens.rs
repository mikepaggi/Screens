//! `screens app-screens` as text.

use screens_core::setup::{AppScreens, OpensAs};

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
            None => {
                let guessed = if app.guessed { ", a guess" } else { "" };
                let drawn = match drawn {
                    0 => String::new(),
                    n => format!(", {n} in the project"),
                };
                println!("{count}{guessed}{drawn}");
            }
        }
        for screen in &app.screens {
            let mut line = format!("  {}  {}  {}", screen.route, screen.name, screen.source);
            if let Some(opens_as) = screen.opens_as {
                line += match opens_as {
                    OpensAs::Window => ", opens in a window",
                    OpensAs::Settings => ", opens as the settings",
                    OpensAs::Tab => ", opens as a tab",
                    OpensAs::Push => ", opens by navigation",
                    OpensAs::Sheet => ", opens in a sheet",
                    OpensAs::Cover => ", opens in a full screen cover",
                };
            }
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
