//! Finds which layers of two captures are the same part of a page.
//!
//! Each layer says where its element is in the one around it. While that one has
//! as many as before, the place alone decides, so that of two menus the one for
//! phones never passes for the one for desktops. A page that adds and takes away
//! elements instead is matched by what they are and say, in the order they have.

use super::{Capture, Layer, LayerKind};
use std::collections::HashMap;

/// The most pairs of layers in one frame that are compared.
const MAX_PAIRS: usize = 4_000_000;

/// Layers of several captures of one page, each with a number that is the same
/// wherever it is the same part.
#[derive(Default)]
pub(super) struct Union {
    /// For each number, a layer that has it, and the numbers in it.
    all: Vec<(Layer, String, Vec<usize>)>,
    tops: Vec<usize>,
}

/// What a layer says first, for telling two of a kind apart.
fn words(capture: &Capture) -> Vec<String> {
    let mut out: Vec<String> = capture
        .layers
        .iter()
        .map(|l| match l.kind {
            LayerKind::Text => l.runs.iter().map(|r| r.text.as_str()).collect(),
            _ => l.label.clone().unwrap_or_default(),
        })
        .collect();
    // Each comes after the one around it, so what is in it is done by then.
    for i in (0..out.len()).rev() {
        if let Ok(parent) = usize::try_from(capture.layers[i].parent)
            && !out[i].is_empty()
            && capture.layers[parent].label.is_none()
        {
            out[parent] = out[i].clone();
        }
    }
    out
}

/// The layers in each layer, and those in none.
pub(super) fn tree(capture: &Capture) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut kids = vec![Vec::new(); capture.layers.len()];
    let mut tops = Vec::new();
    for (i, layer) in capture.layers.iter().enumerate() {
        match usize::try_from(layer.parent) {
            Ok(parent) => kids[parent].push(i),
            Err(_) => tops.push(i),
        }
    }
    (kids, tops)
}

/// How sure it is that two layers are the same part. 0 is that they aren't.
/// `fixed` says that the frames around them have as many elements.
fn likeness(a: (&Layer, &str), b: (&Layer, &str), fixed: bool) -> u32 {
    let ((a, a_words), (b, b_words)) = (a, b);
    let same = a.kind == b.kind && a.tag == b.tag && a.input == b.input && a.role == b.role;
    if !same || matches!((&a.id, &b.id), (Some(a), Some(b)) if a != b) {
        return 0;
    }
    let placed = a.dom.is_some() && b.dom.is_some();
    let there = placed && a.dom == b.dom;
    if fixed && placed {
        return if there { 4 } else { 0 };
    }
    2 + if a_words == b_words { 3 } else { 0 } + u32::from(there)
}

/// Pairs from two lists that are in the same order in both, for the most
/// likeness in all.
fn pairs(a: usize, b: usize, like: impl Fn(usize, usize) -> u32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    // Most frames are the same, and need no table.
    while start < a.min(b) && like(start, start) >= 4 && a == b {
        out.push((start, start));
        start += 1;
    }
    let (rows, columns) = (a - start, b - start);
    if rows == 0 || columns == 0 {
        return out;
    }
    if rows.saturating_mul(columns) > MAX_PAIRS {
        let rest = (start..a.min(b)).filter(|&i| like(i, i) > 0);
        out.extend(rest.map(|i| (i, i)));
        return out;
    }
    let at = |i: usize, j: usize| i * (columns + 1) + j;
    let mut best = vec![0u32; (rows + 1) * (columns + 1)];
    for i in (0..rows).rev() {
        for j in (0..columns).rev() {
            let one = like(start + i, start + j);
            let both = if one > 0 {
                one + best[at(i + 1, j + 1)]
            } else {
                0
            };
            best[at(i, j)] = both.max(best[at(i + 1, j)]).max(best[at(i, j + 1)]);
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < rows && j < columns {
        let one = like(start + i, start + j);
        if one > 0 && best[at(i, j)] == one + best[at(i + 1, j + 1)] {
            out.push((start + i, start + j));
            (i, j) = (i + 1, j + 1);
        } else if best[at(i, j)] == best[at(i + 1, j)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

impl Union {
    /// The number of each layer of `capture` that has one, by its index.
    pub fn find(&self, capture: &Capture) -> HashMap<usize, usize> {
        let words = words(capture);
        let (kids, tops) = tree(capture);
        let mut found = HashMap::new();
        let mut next = vec![(self.tops.as_slice(), tops.as_slice(), true)];
        while let Some((ours, theirs, fixed)) = next.pop() {
            let like = |i: usize, j: usize| {
                let (layer, words_, _) = &self.all[ours[i]];
                let other = (&capture.layers[theirs[j]], words[theirs[j]].as_str());
                likeness((layer, words_), other, fixed)
            };
            for (i, j) in pairs(ours.len(), theirs.len(), like) {
                let (number, index) = (ours[i], theirs[j]);
                found.insert(index, number);
                let (layer, _, inner) = &self.all[number];
                let other = &capture.layers[index];
                let fixed = layer.nodes.is_some() && layer.nodes == other.nodes;
                next.push((inner, &kids[index], fixed));
            }
        }
        found
    }

    /// Gives every layer of `capture` a number, by its index. Those that are new
    /// go beside the ones they are beside there.
    pub fn add(&mut self, capture: &Capture) -> Vec<usize> {
        let found = self.find(capture);
        let words = words(capture);
        let (_, tops) = tree(capture);
        let mut numbers: Vec<usize> = Vec::with_capacity(capture.layers.len());
        // The number after which the next new one in a frame goes.
        let mut last: HashMap<Option<usize>, usize> = HashMap::new();
        debug_assert!(tops.iter().all(|&t| capture.layers[t].parent < 0));
        for (i, layer) in capture.layers.iter().enumerate() {
            let parent: Option<usize> = usize::try_from(layer.parent).ok().map(|p| numbers[p]);
            let number = found.get(&i).copied().unwrap_or_else(|| {
                self.all.push((layer.clone(), words[i].clone(), Vec::new()));
                let number = self.all.len() - 1;
                let beside = match parent {
                    Some(p) => &mut self.all[p].2,
                    None => &mut self.tops,
                };
                let after = last.get(&parent);
                let at = after.and_then(|l| beside.iter().position(|b| b == l));
                beside.insert(at.map_or(0, |at| at + 1), number);
                number
            });
            // The last to have it knows best how many elements are in it now.
            self.all[number].0.nodes = layer.nodes;
            self.all[number].0.dom.clone_from(&layer.dom);
            last.insert(parent, number);
            numbers.push(number);
        }
        numbers
    }
}

/// How much of the smaller of two captures is in the other, from 0 to 1.
pub(super) fn shared(union: &Union, first: usize, capture: &Capture) -> f64 {
    let least = first.min(capture.layers.len()).max(1);
    union.find(capture).len() as f64 / least as f64
}
