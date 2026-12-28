//! Remembers what text measured, for work that lays the same text out many
//! times: validation does for every mode, breakpoint, state and language.

use crate::resolve::{Rect, ResolvedSpan, ResolvedText, TextFit, TextMeasurer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

/// Asks `inner` once for each text, look and width. Keep it only as long as
/// the fonts stay the same.
pub(crate) struct Measured<'a> {
    inner: &'a dyn TextMeasurer,
    sizes: Answers<(f64, f64)>,
    fits: Answers<Option<TextFit>>,
}

/// Answers by the hash of what was asked, with the question to tell apart those
/// that share one. That way asking again copies no text.
type Answers<T> = RefCell<HashMap<u64, Vec<(ResolvedText, Asked, T)>>>;

/// The width, as bits so that it can be compared exactly, and whether the
/// letters' bounds were asked for.
type Asked = (Option<u64>, bool);

impl<'a> Measured<'a> {
    pub(crate) fn new(inner: &'a dyn TextMeasurer) -> Self {
        Measured {
            inner,
            sizes: RefCell::default(),
            fits: RefCell::default(),
        }
    }
}

impl TextMeasurer for Measured<'_> {
    fn measure(&self, text: &ResolvedText, max_width: Option<f64>) -> (f64, f64) {
        let asked = (max_width.map(f64::to_bits), false);
        recall(&self.sizes, text, asked, || {
            self.inner.measure(text, max_width)
        })
    }

    fn has_font(&self, family: &str) -> bool {
        self.inner.has_font(family)
    }

    fn fit(&self, text: &ResolvedText, width: f64, ink: bool) -> Option<TextFit> {
        let asked = (Some(width.to_bits()), ink);
        recall(&self.fits, text, asked, || self.inner.fit(text, width, ink))
    }

    // Links are few, so these aren't remembered.
    fn places(&self, text: &ResolvedText, width: f64, part: Range<usize>) -> Vec<Rect> {
        self.inner.places(text, width, part)
    }
}

fn recall<T: Clone>(
    answers: &Answers<T>,
    text: &ResolvedText,
    asked: Asked,
    ask: impl FnOnce() -> T,
) -> T {
    let mut hasher = DefaultHasher::new();
    text.content.hash(&mut hasher);
    text.font_size.to_bits().hash(&mut hasher);
    text.font_weight.to_bits().hash(&mut hasher);
    asked.hash(&mut hasher);
    let mut answers = answers.borrow_mut();
    let known = answers.entry(hasher.finish()).or_default();
    if let Some((.., answer)) = known
        .iter()
        .find(|(t, a, _)| *a == asked && same_size(t, text))
    {
        return answer.clone();
    }
    let answer = ask();
    known.push((text.clone(), asked, answer.clone()));
    answer
}

/// Whether two texts take the same space: they differ in color at most. Every
/// field is named, so that a new one can't be forgotten here.
fn same_size(a: &ResolvedText, b: &ResolvedText) -> bool {
    let ResolvedText {
        content,
        font_family,
        font_size,
        font_weight,
        font_style,
        line_height,
        color: _,
        align,
        wrap,
        right_to_left,
        // Drawn in the space the letters have.
        underline: _,
        spans,
    } = a;
    *content == b.content
        && *font_family == b.font_family
        && *font_size == b.font_size
        && *font_weight == b.font_weight
        && *font_style == b.font_style
        && *line_height == b.line_height
        && *align == b.align
        && *wrap == b.wrap
        && *right_to_left == b.right_to_left
        && spans.len() == b.spans.len()
        && spans.iter().zip(&b.spans).all(|(a, b)| same_span(a, b))
}

fn same_span(a: &ResolvedSpan, b: &ResolvedSpan) -> bool {
    let ResolvedSpan {
        name: _,
        text: _,
        at,
        font_family,
        font_size,
        font_weight,
        font_style,
        color: _,
        underline: _,
        link: _,
        rects: _,
    } = a;
    *at == b.at
        && *font_family == b.font_family
        && *font_size == b.font_size
        && *font_weight == b.font_weight
        && *font_style == b.font_style
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::model::{FontStyle, TextAlign};
    use std::cell::Cell;

    /// Gives a new answer each time, so an old one can be told from it.
    #[derive(Default)]
    struct Counting(Cell<u32>);

    impl TextMeasurer for Counting {
        fn measure(&self, _: &ResolvedText, _: Option<f64>) -> (f64, f64) {
            self.0.set(self.0.get() + 1);
            (f64::from(self.0.get()), 0.0)
        }

        fn fit(&self, text: &ResolvedText, _: f64, _: bool) -> Option<TextFit> {
            Some(TextFit {
                width: self.measure(text, None).0,
                height: 0.0,
                ink: None,
                broken: None,
            })
        }
    }

    #[test]
    fn only_color_leaves_a_size_as_it_was() {
        let text = ResolvedText {
            content: "Save".into(),
            font_family: "Inter".into(),
            font_size: 16.0,
            font_weight: 400.0,
            font_style: FontStyle::Normal,
            line_height: 1.25,
            color: Color::BLACK,
            align: TextAlign::Start,
            wrap: false,
            right_to_left: false,
            underline: false,
            spans: Vec::new(),
        };
        let inner = Counting::default();
        let measured = Measured::new(&inner);
        let first = measured.measure(&text, Some(100.0));
        let mut white = text.clone();
        white.color = Color::WHITE;
        assert_eq!(measured.measure(&white, Some(100.0)), first);
        assert_eq!(inner.0.get(), 1);

        let changes: [fn(&mut ResolvedText); 9] = [
            |t| t.content = "Saved".into(),
            |t| t.font_family = "Georgia".into(),
            |t| t.font_size = 17.0,
            |t| t.font_weight = 700.0,
            |t| t.font_style = FontStyle::Italic,
            |t| t.line_height = 1.5,
            |t| t.align = TextAlign::End,
            |t| t.wrap = true,
            |t| t.right_to_left = true,
        ];
        for (i, change) in changes.into_iter().enumerate() {
            let mut other = text.clone();
            change(&mut other);
            measured.measure(&other, Some(100.0));
            assert_eq!(inner.0.get() as usize, i + 2, "change {i}");
        }
        measured.measure(&text, None);
        measured.measure(&text, Some(101.0));
        assert_eq!(inner.0.get(), 12);

        let fit = measured.fit(&text, 100.0, false);
        assert_eq!(measured.fit(&white, 100.0, false), fit);
        assert_eq!(inner.0.get(), 13);
        measured.fit(&text, 100.0, true);
        measured.fit(&text, 101.0, false);
        assert_eq!(inner.0.get(), 15);
    }
}
