//! Making an exploration the production version of a screen.

use super::{EditError, next_comment_id, save_in};
use crate::model::{Area, Screen};
use crate::project::Project;

/// Moves an exploration into production and returns the id it has there. It
/// takes the place of the screen it explores, unless `as_new` or when it
/// explores none: then it is a screen of its own.
///
/// A screen that is replaced keeps its id, name, description and link to code,
/// and its comments, followed by the exploration's. Check it first with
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
    if let Some(explored) = screen.explores.take().filter(|_| !as_new) {
        if !project.is_production(&explored) {
            return Err(invalid(format!(
                "it explores `{explored}`, which is not a production screen, so there is nothing to replace; promote it as a new screen instead"
            )));
        }
        take_place_of(&mut screen, &project.screens[&explored].doc);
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

fn take_place_of(screen: &mut Screen, old: &Screen) {
    screen.id = old.id.clone();
    screen.name = old.name.clone();
    screen.code = old.code.clone();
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
