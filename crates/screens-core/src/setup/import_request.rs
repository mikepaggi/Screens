//! What to ask an agent for, to draw screens of an app in its project.

use super::pages::{AppPages, AppScreen, AppScreens, OpensAs};
use crate::project::Project;
use serde::Deserialize;
use std::fmt::Write;

/// The section that imported screens go in, to look over together.
pub const IMPORTED: &str = "Imported";

/// One of the [`AppScreens`] found, by what its design is linked to.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenChoice {
    pub source: String,
    pub route: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ImportRequestError {
    #[error("choose at least one screen")]
    None,
    #[error("the app has no screen `{0}` any more")]
    Gone(String),
    #[error("`{0}` is in the project already, as `{1}`")]
    Drawn(String, String),
}

/// A request for any agent that is connected to the project, to draw the screens
/// chosen. It stands on its own, since the agent may know nothing else.
pub fn import_request(
    project: &Project,
    found: &AppScreens,
    chosen: &[ScreenChoice],
) -> Result<String, ImportRequestError> {
    if chosen.is_empty() {
        return Err(ImportRequestError::None);
    }
    for choice in chosen {
        let mut all = found.apps.iter().flat_map(|a| &a.screens);
        let screen = all
            .find(|s| is(s, choice))
            .ok_or_else(|| ImportRequestError::Gone(choice.route.clone()))?;
        if let Some(id) = &screen.screen {
            return Err(ImportRequestError::Drawn(choice.route.clone(), id.clone()));
        }
    }
    let mut text = format!(
        "Draw {} of my app in its Screens project, as the app shows {} now.\n\n- Project: {}\n- App's code: {}\n",
        match chosen.len() {
            1 => "this screen".to_owned(),
            n => format!("these {n} screens"),
        },
        if chosen.len() == 1 { "it" } else { "them" },
        line(&project.root.display().to_string()),
        line(&found.root.display().to_string()),
    );
    for app in &found.apps {
        let screens: Vec<_> = app
            .screens
            .iter()
            .filter(|s| chosen.iter().any(|c| is(s, c)))
            .collect();
        if screens.is_empty() {
            continue;
        }
        let _ = write!(text, "\n{}:\n\n", title(app));
        for screen in screens {
            let _ = writeln!(text, "{}", item(screen));
        }
    }
    text += "\nUse the Screens MCP tools, starting with screens_project. If you don't have them, stop and tell me.\n\nFor each screen, one at a time:\n\n";
    text += "1. Read its source, and the views and styles it uses. Draw what someone normally sees there, with believable made-up content, not real people's data.\n";
    text += "2. Start with the parts it is made of, such as a sidebar, a toolbar and the content: one frame with `layout` fills the screen, and the parts are frames in it, so that when one changes size the others make room. Then give each stack in the code (`HStack`, `VStack`, flexbox) a frame with `layout`, and use `width` or `height` `fill` for what takes the space left. Keep `x` and `y` for what lies on top of something else, even when you measured where things are.\n";
    text += "3. Use the project's tokens and components. Bring over the labels, roles and heading levels the code has. Add a token only when none fits.\n";
    text += "   Draw the platform's own controls as the platform does, such as the arrows of a pop-up button and the lines between a form's rows, even where the code doesn't mention them.\n";
    text += "4. Save it with screens_write_screen as a new screen, with `code.route` and `code.source` exactly as listed. Never replace a screen that exists. Fix each `fixed-layout` warning it gives, unless the app itself places those layers freely.\n";
    let _ = writeln!(
        text,
        "5. Put it in the section \"{IMPORTED}\". Make the section if there is none."
    );
    text += "6. Look at it with screens_render, and compare it with the code and with any screenshot I gave you.\n\n";
    text += "If a check fails because the app itself has that problem, such as low contrast or a missing label, keep what the app has: you may pass `force` for that, and only that. Fix the problems that are yours.\n\n";
    text += "Don't change the app's code. If one of these turns out to be only a part of a screen, skip it and say so.\n\n";
    text += "At the end, tell me for each screen what you guessed, what couldn't be drawn, which tokens you added, and which problems of the app you kept.\n";
    Ok(text)
}

fn is(screen: &AppScreen, choice: &ScreenChoice) -> bool {
    screen.source == choice.source && screen.route == choice.route
}

fn title(app: &AppPages) -> String {
    let name = app.name.as_deref().unwrap_or("The app");
    line(&format!("{name} ({})", app.made_with))
}

fn item(screen: &AppScreen) -> String {
    let mut text = format!(
        "- {}: `code.route` `{}`, `code.source` `{}`",
        line(&screen.name),
        line(&screen.route),
        line(&screen.source)
    );
    if let Some(opens_as) = screen.opens_as {
        let _ = write!(text, ", {}", opens_as.words());
    }
    if !screen.needs.is_empty() {
        let _ = write!(
            text,
            ", with a typical value for {}",
            line(&screen.needs.join(", "))
        );
    }
    text
}

impl OpensAs {
    /// How it opens, to follow a screen's name.
    pub fn words(self) -> &'static str {
        match self {
            OpensAs::Window => "opens in a window",
            OpensAs::Settings => "opens as the settings",
            OpensAs::Tab => "opens as a tab",
            OpensAs::Push => "opens by navigation",
            OpensAs::Sheet => "opens in a sheet",
            OpensAs::Cover => "opens in a full screen cover",
        }
    }
}

/// Names come from the app's files, and a file's name can have line breaks. In
/// the request each stays on its line and in its quotes, so that none can pass for
/// a part of what is asked.
fn line(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '`' => '\'',
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => ' ',
            c => c,
        })
        .collect()
}
