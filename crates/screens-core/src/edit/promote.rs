//! Making an exploration the production version of a screen.

use super::sections::replace_in_sections;
use super::{EditError, next_comment_id, save_in};
use crate::model::{Area, Screen};
use crate::project::Project;

/// Moves an exploration into production and returns the id it has there. It
/// takes the place of the screen it explores, unless `as_new` or when it
/// explores none: then it is a screen of its own.
///
/// A screen that is replaced keeps its id, name, description, link to code, view
/// and platform, and its comments, followed by the exploration's. It stays in the section it
/// is in, or else takes the exploration's place in its section. Check it first with
/// [`crate::validate::check_promotion`].
pub fn promote(project: &mut Project, id: &str, as_new: bool) -> Result<String, EditError> {
    let loaded = project
        .screen(id)
        .ok_or_else(|| EditError::NoScreen(id.to_owned()))?;
    let invalid = |reason: String| EditError::Invalid {
        field: "screen".into(),
        reason,
    };
    if loaded.area() == Area::Production {
        return Err(invalid(format!("`{id}` is already a production screen")));
    }
    let file = loaded.path.clone();
    let mut screen = loaded.doc.clone();
    screen.explores_version = None;
    // They come from the screen it explores, which can't have a second version
    // for the same platform beside it.
    if screen.explores.is_some() {
        screen.view = None;
        screen.platform = None;
    }
    if let Some(explored) = screen.explores.take().filter(|_| !as_new) {
        if !project.is_production(&explored) {
            return Err(invalid(format!(
                "it explores `{explored}`, which is not a production screen, so there is nothing to replace; promote it as a new screen instead"
            )));
        }
        take_place_of(&mut screen, &project.screens[&explored].doc);
        replace_in_sections(project, id, &explored)?;
    } else {
        let path = format!("{}/{id}.json", Area::Production.dir());
        if project.root.join(&path).exists() {
            return Err(invalid(format!("{path} already exists")));
        }
    }
    let target = screen.id.clone();
    save_in(project, screen, Area::Production)?;
    project.remove_file(&file)?;
    if target != id {
        project.screens.remove(id);
    }
    Ok(target)
}

/// Whether the screen an exploration would replace has another design than
/// when the exploration was copied from it, so promoting would drop what was
/// done to it since. False when that isn't known, as in a file written by hand.
pub fn explored_changed(project: &Project, id: &str) -> bool {
    let Some(screen) = project.screen(id).map(|s| &s.doc) else {
        return false;
    };
    match (&screen.explores, &screen.explores_version) {
        (Some(explored), Some(then)) if project.is_production(explored) => {
            version(&project.screens[explored].doc) != *then
        }
        _ => false,
    }
}

/// A fingerprint of what promoting replaces: the design, without the name,
/// description, code link, view, platform and comments that a replaced screen keeps.
pub(super) fn version(screen: &Screen) -> String {
    let design = Screen {
        id: String::new(),
        name: String::new(),
        explores: None,
        explores_version: None,
        view: None,
        platform: None,
        description: None,
        code: None,
        comments: vec![],
        ..screen.clone()
    };
    let text = serde_json::to_string(&design).unwrap_or_default();
    // FNV-1a: files keep it, so it must be the same in every build.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// An id and a name for the next exploration of a screen, such as `home-b` and
/// "Home B". For a copy of an exploration, they follow the screen it explores.
pub fn next_exploration(project: &Project, from: &str) -> Result<(String, String), EditError> {
    let source = project
        .screen(from)
        .ok_or_else(|| EditError::NoScreen(from.to_owned()))?;
    let of = source.doc.explores.as_deref();
    let of = of.and_then(|id| project.screen(id)).unwrap_or(source);
    let (id, name) = (&of.doc.id, &of.doc.name);
    let free = |id: &str, name: &str| {
        !project
            .screens
            .values()
            .any(|s| s.doc.id == id || s.doc.name == name)
            && !Area::ALL.iter().any(|a| {
                project
                    .root
                    .join(a.dir())
                    .join(format!("{id}.json"))
                    .exists()
            })
    };
    let letters = ('b'..='z').map(String::from);
    Ok(letters
        .chain((27..).map(|n: u32| n.to_string()))
        .map(|mark| {
            (
                format!("{id}-{mark}"),
                format!("{name} {}", mark.to_uppercase()),
            )
        })
        .find(|(id, name)| free(id, name))
        .expect("numbers never run out"))
}

fn take_place_of(screen: &mut Screen, old: &Screen) {
    screen.id = old.id.clone();
    screen.name = old.name.clone();
    screen.code = old.code.clone();
    screen.view = old.view.clone();
    screen.platform = old.platform.clone();
    if old.description.is_some() {
        screen.description = old.description.clone();
    }
    let new = std::mem::replace(&mut screen.comments, old.comments.clone());
    for mut comment in new {
        if screen.comments.iter().any(|c| c.id == comment.id) {
            comment.id = next_comment_id(&screen.comments);
        }
        screen.comments.push(comment);
    }
}
