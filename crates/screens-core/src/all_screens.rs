//! Where every screen of a project sits when a canvas shows them all. Nothing
//! is stored: the places come from the screen order, the sections and how many
//! screens a section has in a row.

use crate::project::Project;
use serde::Serialize;
use std::collections::HashSet;

/// Space between screens, and between a section and what is around it, in points.
pub const GAP: f64 = 120.0;
/// Space inside a section around its screens.
pub const SECTION_PADDING: f64 = 60.0;
/// The same above its first row, where the names of those screens go. As much
/// as between rows, so a name fits in both at any zoom.
pub const SECTION_TOP: f64 = GAP;
/// Screens in a row where nothing says how many.
pub const COLUMNS: usize = 5;
/// The room for screens in a section that has none.
const EMPTY: (f64, f64) = (390.0, 240.0);

/// A canvas with every screen in its base design. A screen and a section never
/// overlap another, but coordinates can be negative: screens in sections line
/// up with those outside, so a section starts to the left of them.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct AllScreens {
    /// In the order to show and read them.
    pub screens: Vec<PlacedScreen>,
    pub sections: Vec<PlacedSection>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlacedScreen {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The area a section covers, with the space around its screens.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlacedSection {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Project {
    /// Every screen in rows from the top: the screens in no section and the
    /// sections as they come in the screen order, then the sections with no
    /// production screen, then the explorations in no section. Each section,
    /// and each run of screens between two, starts a new row.
    pub fn all_screens(&self) -> AllScreens {
        let mut canvas = AllScreens::default();
        let mut y = 0.0;
        let sections = self.ordered_sections();
        let mut placed = HashSet::new();
        let mut loose = Vec::new();
        for id in self.screen_order() {
            let Some(section) = self.section_of(&id) else {
                loose.push(id);
                continue;
            };
            if placed.insert(section.doc.id.as_str()) {
                canvas.add(self, &std::mem::take(&mut loose), None, None, &mut y);
                if let Some(info) = sections.iter().find(|s| s.id == section.doc.id) {
                    canvas.add(self, &info.screens, Some(&info.id), info.columns, &mut y);
                }
            }
        }
        canvas.add(self, &loose, None, None, &mut y);
        for info in sections.iter().filter(|s| !placed.contains(s.id.as_str())) {
            canvas.add(self, &info.screens, Some(&info.id), info.columns, &mut y);
        }
        let explorations = self.explorations().into_iter().map(|s| s.doc.id.clone());
        let loose: Vec<_> = explorations
            .filter(|id| self.section_of(id).is_none())
            .collect();
        canvas.add(self, &loose, None, None, &mut y);
        canvas
    }
}

impl AllScreens {
    /// Adds rows of screens at `y`, and moves it to where the next ones go.
    fn add(
        &mut self,
        project: &Project,
        ids: &[String],
        section: Option<&str>,
        columns: Option<u32>,
        y: &mut f64,
    ) {
        if ids.is_empty() && section.is_none() {
            return;
        }
        let (padding, above) = match section {
            Some(_) => (SECTION_PADDING, SECTION_TOP),
            None => (0.0, 0.0),
        };
        let columns = columns.map_or(COLUMNS, |c| c.max(1) as usize);
        let top = *y + above;
        let (mut width, mut bottom) = if ids.is_empty() {
            (EMPTY.0, top + EMPTY.1)
        } else {
            (0.0, top)
        };
        for (i, row) in ids.chunks(columns).enumerate() {
            let (mut x, row_y) = (0.0, if i == 0 { top } else { bottom + GAP });
            for id in row {
                let Some(screen) = project.screen(id).map(|s| &s.doc) else {
                    continue;
                };
                self.screens.push(PlacedScreen {
                    id: id.clone(),
                    section: section.map(str::to_owned),
                    x,
                    y: row_y,
                    width: screen.width,
                    height: screen.height,
                });
                width = f64::max(width, x + screen.width);
                bottom = f64::max(bottom, row_y + screen.height);
                x += screen.width + GAP;
            }
        }
        if let Some(id) = section {
            self.sections.push(PlacedSection {
                id: id.to_owned(),
                x: -padding,
                y: *y,
                width: width + 2.0 * padding,
                height: bottom + padding - *y,
            });
        }
        *y = bottom + padding + GAP;
    }
}
