//! `screens usages` as text.

use screens_core::usages::{Place, PlaceKind};

pub fn print(component: &str, uses: &[Place]) {
    if uses.is_empty() {
        println!("Nothing uses {component}");
        return;
    }
    for place in uses {
        let (kind, base) = match place.kind {
            PlaceKind::Screen => ("screen", "base"),
            PlaceKind::Component => ("component", "default props"),
            PlaceKind::Template => ("template", "base"),
        };
        println!("{kind} {} ({})", place.id, place.name);
        for layer in &place.layers {
            let mut line = format!("  {}", layer.id);
            if let Some(name) = &layer.name {
                line += &format!(" ({name})");
            }
            if let Some(through) = &layer.through {
                line += &format!(", through {through}");
            }
            for (label, layouts) in [("only at", &layer.at), ("hidden at", &layer.hidden_at)] {
                if !layouts.is_empty() {
                    let names: Vec<&str> = layouts
                        .iter()
                        .map(|l| l.as_deref().unwrap_or(base))
                        .collect();
                    line += &format!(", {label} {}", names.join(", "));
                }
            }
            println!("{line}");
        }
    }
}
