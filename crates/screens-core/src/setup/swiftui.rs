//! Finds the views a SwiftUI app opens as a screen, from the text of its source:
//! in a window, as a tab, pushed by navigation, or in a sheet. It is no compiler.
//! It follows brackets to see what a view is written in, which is enough for how
//! these are usually written. It follows a modifier of the app's own that opens
//! what it is given, and misses a view opened through a property.

use super::pages::OpensAs;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

/// A view that is opened as a screen.
pub(super) struct Opened {
    /// The view's type.
    pub view: String,
    /// The file it is in, as an index into those given.
    pub file: usize,
    pub opens_as: OpensAs,
}

/// The screens in these source files, those in windows first. None when no file
/// has a SwiftUI view.
pub(super) fn screens(files: &[&str]) -> Option<Vec<Opened>> {
    let files: Vec<Vec<Token>> = files.iter().map(|text| tokens(text)).collect();
    let mut views = HashMap::new();
    for (i, tokens) in files.iter().enumerate() {
        for view in view_types(tokens) {
            views.entry(view).or_insert(i);
        }
    }
    if views.is_empty() {
        return None;
    }
    let openers = openers(&files);
    let mut opened: BTreeMap<&str, OpensAs> = BTreeMap::new();
    for tokens in &files {
        find_opened(tokens, &openers, &mut |_, name, opens_as| {
            if let Some((view, _)) = views.get_key_value(name) {
                first(&mut opened, view, opens_as);
            }
        });
    }
    let mut screens: Vec<_> = opened
        .into_iter()
        .map(|(view, opens_as)| Opened {
            view: view.to_owned(),
            file: views[view],
            opens_as,
        })
        .collect();
    // By name within each way to open them.
    screens.sort_by_key(|s| s.opens_as);
    Some(screens)
}

/// Keeps the first of the ways to open something.
fn first<'a>(all: &mut BTreeMap<&'a str, OpensAs>, name: &'a str, opens_as: OpensAs) {
    let first = all.entry(name).or_insert(opens_as);
    *first = opens_as.min(*first);
}

/// A modifier of the app's own that opens what it is given as a screen.
#[derive(Default)]
struct Opener<'a> {
    /// The arguments it opens, by their labels.
    arguments: BTreeMap<&'a str, OpensAs>,
    /// How it opens the closure after it, which is its last argument.
    trailing: Option<OpensAs>,
}

type Openers<'a> = HashMap<&'a str, Opener<'a>>;

/// The app's modifiers that open an argument, themselves or in a type they
/// hand it to: `func detail(@ViewBuilder destination: …) -> some View {
/// modifier(Detail(destination: destination)) }`.
fn openers<'a>(files: &[Vec<Token<'a>>]) -> Openers<'a> {
    // What is opened that isn't a view's type, such as `destination(item)`.
    let mut calls: Vec<Vec<(usize, &str, OpensAs)>> = Vec::new();
    for tokens in files {
        let mut here = Vec::new();
        find_opened(tokens, &Openers::new(), &mut |i, name, opens_as| {
            here.push((i, name, opens_as));
        });
        calls.push(here);
    }
    // The properties that a type opens.
    let mut types: HashMap<&str, BTreeMap<&str, OpensAs>> = HashMap::new();
    for (tokens, calls) in files.iter().zip(&calls) {
        for i in 0..tokens.len() {
            let (Some("struct"), Some(name)) = (word(tokens, i), word(tokens, i + 1)) else {
                continue;
            };
            let Some(body) = body(tokens, i + 2) else {
                continue;
            };
            let property = |name: &str| {
                body.clone().any(|p| {
                    matches!(word(tokens, p), Some("var" | "let"))
                        && word(tokens, p + 1) == Some(name)
                })
            };
            for &(at, called, opens_as) in calls {
                if body.contains(&at) && property(called) {
                    first(types.entry(name).or_default(), called, opens_as);
                }
            }
        }
    }
    let mut openers = Openers::new();
    for (tokens, calls) in files.iter().zip(&calls) {
        for i in 0..tokens.len() {
            let (Some("func"), Some(name)) = (word(tokens, i), word(tokens, i + 1)) else {
                continue;
            };
            let Some(start) = (i + 2..tokens.len()).find(|&p| is_mark(tokens, p, '(')) else {
                continue;
            };
            let end = closing(tokens, start);
            let Some(body) = body(tokens, end + 1) else {
                continue;
            };
            let parameters = parameters(tokens, start + 1..end);
            let mut opener = Opener::default();
            for (n, &(label, inside)) in parameters.iter().enumerate() {
                let direct = calls
                    .iter()
                    .filter(|c| body.contains(&c.0) && c.1 == inside);
                let mut ways: Vec<OpensAs> = direct.map(|c| c.2).collect();
                // `Detail(destination: destination)`
                for p in body.clone().filter(|&p| word(tokens, p) == Some(inside)) {
                    let Some(property) = p.checked_sub(2).and_then(|l| word(tokens, l)) else {
                        continue;
                    };
                    if !is_mark(tokens, p - 1, ':') {
                        continue;
                    }
                    let made = around(tokens, body.start, p);
                    let of = made
                        .and_then(|t| types.get(t))
                        .and_then(|t| t.get(property));
                    ways.extend(of);
                }
                if let Some(&opens_as) = ways.iter().min() {
                    first(&mut opener.arguments, label, opens_as);
                    if n + 1 == parameters.len() {
                        opener.trailing = Some(opens_as);
                    }
                }
            }
            if !opener.arguments.is_empty() {
                openers.insert(name, opener);
            }
        }
    }
    openers
}

fn word<'a>(tokens: &[Token<'a>], i: usize) -> Option<&'a str> {
    match tokens.get(i)?.kind {
        Kind::Word(word) => Some(word),
        Kind::Mark(_) => None,
    }
}

fn is_mark(tokens: &[Token], i: usize, mark: char) -> bool {
    tokens.get(i).is_some_and(|t| t.kind == Kind::Mark(mark))
}

/// Where the bracket opened at `start` closes, or the end of the file.
fn closing(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(start) {
        match token.kind {
            Kind::Mark('(' | '[' | '{') => depth += 1,
            Kind::Mark(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// What is between the braces of a declaration, from its head on. None when it
/// has none, as in a protocol.
fn body(tokens: &[Token], head: usize) -> Option<Range<usize>> {
    let declares = ["func", "struct", "class", "enum", "extension", "var", "let"];
    let start = (head..tokens.len()).find(|&i| {
        is_mark(tokens, i, '{')
            || is_mark(tokens, i, '}')
            || word(tokens, i).is_some_and(|w| declares.contains(&w))
    })?;
    is_mark(tokens, start, '{').then(|| start + 1..closing(tokens, start))
}

/// The label of each parameter, and its name inside the function.
fn parameters<'a>(tokens: &[Token<'a>], range: Range<usize>) -> Vec<(&'a str, &'a str)> {
    let mut all = Vec::new();
    let (mut i, mut starts) = (range.start, true);
    while i < range.end {
        match tokens[i].kind {
            Kind::Mark('(' | '[' | '{') => i = closing(tokens, i),
            Kind::Mark(',') => starts = true,
            // `@ViewBuilder`
            Kind::Mark('@') => i += 1,
            Kind::Word(label) if starts => {
                starts = false;
                if is_mark(tokens, i + 1, ':') {
                    all.push((label, label));
                } else if let Some(name) = word(tokens, i + 1)
                    && is_mark(tokens, i + 2, ':')
                {
                    all.push((label, name));
                }
            }
            _ => {}
        }
        i += 1;
    }
    all
}

/// What the brackets around a token belong to: `Detail` in `Detail(a: b)`.
fn around<'a>(tokens: &[Token<'a>], start: usize, i: usize) -> Option<&'a str> {
    let mut depth = 0;
    for p in (start..i).rev() {
        match tokens[p].kind {
            Kind::Mark(')' | ']' | '}') => depth += 1,
            Kind::Mark('(') if depth == 0 => return p.checked_sub(1).and_then(|p| word(tokens, p)),
            Kind::Mark('[' | '{') if depth == 0 => return None,
            Kind::Mark('(' | '[' | '{') => depth -= 1,
            _ => {}
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind<'a> {
    Word(&'a str),
    Mark(char),
}

struct Token<'a> {
    kind: Kind<'a>,
    /// The first one in its line.
    first: bool,
}

/// The words and marks of Swift code, without comments and what strings say.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut first) = (0, true);
    while i < bytes.len() {
        let rest = &bytes[i..];
        let c = bytes[i];
        if c == b'\n' {
            first = true;
            i += 1;
        } else if rest.starts_with(b"//") {
            i += rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            i += comment(rest);
        } else if let Some(len) = string(rest) {
            out.push(Token {
                kind: Kind::Mark('"'),
                first,
            });
            first = false;
            i += len;
        } else if is_word(c) {
            let len = rest.iter().position(|&b| !is_word(b));
            let len = len.unwrap_or(rest.len());
            out.push(Token {
                kind: Kind::Word(&text[i..i + len]),
                first,
            });
            first = false;
            i += len;
        } else {
            if !c.is_ascii_whitespace() {
                out.push(Token {
                    kind: Kind::Mark(char::from(c)),
                    first,
                });
                first = false;
            }
            i += 1;
        }
    }
    out
}

/// Every byte of a character outside ASCII counts, so a word is never cut
/// inside one.
fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// The length of a comment. Swift's can be inside each other.
fn comment(text: &[u8]) -> usize {
    let (mut i, mut depth) = (0, 0);
    while i < text.len() {
        if text[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else if text[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    i
}

/// The length of the string literal here, if there is one. One left open ends
/// with its line, or with the file when it has three quotes.
fn string(text: &[u8]) -> Option<usize> {
    let hashes = text.iter().take_while(|&&b| b == b'#').count();
    let quoted = &text[hashes..];
    let quotes = match quoted {
        [b'"', b'"', b'"', ..] => 3,
        [b'"', ..] => 1,
        _ => return None,
    };
    let ends = |at: &[u8]| {
        at.len() >= quotes + hashes
            && at[..quotes].iter().all(|&b| b == b'"')
            && at[quotes..quotes + hashes].iter().all(|&b| b == b'#')
    };
    let mut i = hashes + quotes;
    // How deep in the brackets of `\( )`, where a quote starts another string.
    let mut depth = 0;
    while i < text.len() {
        let at = &text[i..];
        if depth > 0 {
            match at[0] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'"' => {
                    i += string(at).unwrap_or(1);
                    continue;
                }
                b'\n' if quotes == 1 => return Some(i),
                _ => {}
            }
            i += 1;
        } else if ends(at) {
            return Some(i + quotes + hashes);
        } else if at[0] == b'\n' && quotes == 1 {
            return Some(i);
        } else if at[0] == b'\\' {
            let marked = at[1..].iter().take_while(|&&b| b == b'#').count();
            let escapes = marked >= hashes;
            if escapes && at.get(1 + hashes) == Some(&b'(') {
                depth = 1;
                i += 2 + hashes;
            } else {
                i += if escapes { 2 + hashes } else { 1 };
            }
        } else {
            i += 1;
        }
    }
    Some(text.len())
}

/// The types declared as a `View`, in their declaration or in an extension.
fn view_types(tokens: &[Token]) -> Vec<String> {
    let mut views = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if !matches!(token.kind, Kind::Word("struct" | "extension")) {
            continue;
        }
        let Some(Kind::Word(name)) = tokens.get(i + 1).map(|t| t.kind) else {
            continue;
        };
        let head = tokens[i + 2..].iter().map(|t| t.kind);
        // `struct Row<Label: View>: View where Label: Equatable {`
        let (mut depth, mut conforms, mut is_view) = (0, false, false);
        for kind in head {
            match kind {
                Kind::Mark('{') | Kind::Word("where") if depth == 0 => break,
                Kind::Mark('<') => depth += 1,
                Kind::Mark('>') => depth -= 1,
                Kind::Mark(':') if depth == 0 => conforms = true,
                Kind::Word("View") if depth == 0 && conforms => is_view = true,
                _ => {}
            }
        }
        if is_view {
            views.push(name.to_owned());
        }
    }
    views
}

/// A pair of brackets, open where the reader is.
#[derive(Default)]
struct Bracket<'a> {
    /// What it belongs to: `sheet` in `.sheet(…)` and in the `{ … }` after it.
    owner: Option<&'a str>,
    /// `.sheet` and not `sheet`.
    dotted: bool,
    /// `label` for `label: { … }`, and in `( … )` that of the argument here.
    label: Option<&'a str>,
    /// The labels of the arguments so far, or of those before a closure.
    arguments: Vec<&'a str>,
    closure: bool,
    /// The first word of the statement here.
    statement: Option<&'a str>,
    /// `if`, `else` or `switch`, which show what is in them as it is.
    condition: bool,
    /// What was closed last in it, for a closure that follows.
    before: Option<(&'a str, bool, Vec<&'a str>)>,
}

/// Views that show the ones in them as a screen, and add nothing of their own.
const AROUND: &[&str] = &[
    "NavigationStack",
    "NavigationView",
    "Group",
    "AnyView",
    "TabSection",
];

/// Calls `opened` for each type that is made where a screen goes, and for
/// anything else that is called or handed over there, with its place.
fn find_opened<'a>(
    tokens: &[Token<'a>],
    openers: &Openers,
    opened: &mut impl FnMut(usize, &'a str, OpensAs),
) {
    let mut open: Vec<Bracket<'a>> = vec![Bracket::default()];
    for (i, token) in tokens.iter().enumerate() {
        let at = |n: usize| i.checked_sub(n).map(|p| tokens[p].kind);
        let next = tokens.get(i + 1).map(|t| t.kind);
        let here = open.last_mut().expect("the outermost one is never closed");
        match token.kind {
            Kind::Word(word) => {
                if token.first || here.statement.is_none() {
                    // `} else {` goes on with the statement before it.
                    here.statement = Some(word);
                }
                let dotted = at(1) == Some(Kind::Mark('.'));
                match next {
                    Some(Kind::Mark(':')) if !here.closure => {
                        here.label = Some(word);
                        here.arguments.push(word);
                    }
                    Some(Kind::Mark('(' | '{')) if !dotted => {
                        if let Some(opens_as) = place(&open, openers) {
                            opened(i, word, opens_as);
                        }
                    }
                    // `destination: destination`
                    Some(Kind::Mark(')' | ',')) if at(1) == Some(Kind::Mark(':')) => {
                        if let Some(opens_as) = place(&open, openers) {
                            opened(i, word, opens_as);
                        }
                    }
                    _ => {}
                }
            }
            Kind::Mark(',') if !here.closure => here.label = None,
            Kind::Mark(';') => here.statement = None,
            Kind::Mark(c @ ('(' | '{' | '[')) => {
                let mut bracket = Bracket {
                    closure: c == '{',
                    ..Bracket::default()
                };
                let condition = matches!(here.statement, Some("if" | "else" | "switch"));
                match at(1) {
                    // Not `foo\n{`, but `foo(` and `foo {`.
                    Some(Kind::Word(word)) if c != '[' => {
                        bracket.owner = Some(word);
                        bracket.dotted = at(2) == Some(Kind::Mark('.'));
                    }
                    Some(Kind::Mark(')')) if c == '{' => {
                        if let Some((owner, dotted, arguments)) = here.before.clone() {
                            bracket.owner = Some(owner);
                            bracket.dotted = dotted;
                            bracket.arguments = arguments;
                        }
                    }
                    Some(Kind::Mark(':')) if c == '{' => {
                        if let Some(Kind::Word(label)) = at(2) {
                            bracket.label = Some(label);
                        }
                        // `} label: {` goes with what the closure before did.
                        if here.closure
                            && at(3) == Some(Kind::Mark('}'))
                            && let Some((owner, dotted, arguments)) = here.before.clone()
                        {
                            bracket.owner = Some(owner);
                            bracket.dotted = dotted;
                            bracket.arguments = arguments;
                        }
                    }
                    _ => {}
                }
                if c == '{' && condition && bracket.label.is_none() {
                    bracket.condition = true;
                    here.statement = None;
                }
                open.push(bracket);
            }
            Kind::Mark(')' | '}' | ']') if open.len() > 1 => {
                let closed = open.pop().unwrap_or_default();
                let here = open.last_mut().expect("the outermost one is never closed");
                here.before = closed
                    .owner
                    .map(|owner| (owner, closed.dotted, closed.arguments));
                if closed.condition {
                    here.statement = None;
                }
            }
            _ => {}
        }
    }
}

/// How a view made inside these brackets is opened. None when it isn't, or is
/// only a part of what is.
fn place(open: &[Bracket], openers: &Openers) -> Option<OpensAs> {
    let previewed = |b: &Bracket| b.owner == Some("Preview");
    if open.iter().any(previewed) {
        return None;
    }
    for (i, bracket) in open.iter().enumerate().rev() {
        if bracket.condition {
            continue;
        }
        let content = match bracket.label {
            None => bracket.closure,
            Some(label) => matches!(label, "content" | "destination"),
        };
        let Some(owner) = bracket.owner else {
            // `.detail(shown: { … })`, by the label the app gave it.
            if bracket.closure
                && let Some(label) = bracket.label
                && let Some(call) = i.checked_sub(1).map(|i| &open[i])
                && call.dotted
                && let Some(opener) = call.owner.and_then(|o| openers.get(o))
            {
                return opener.arguments.get(label).copied();
            }
            // `content: { … }` as an argument: what it is for is further out.
            if bracket.closure && bracket.label.is_some() && content {
                continue;
            }
            return None;
        };
        if bracket.dotted
            && let Some(opener) = openers.get(owner)
        {
            return match bracket.label {
                Some(label) => opener.arguments.get(label).copied(),
                None if bracket.closure => opener.trailing,
                None => None,
            };
        }
        let opens_as = match (bracket.dotted, owner) {
            (false, "WindowGroup" | "Window" | "DocumentGroup") => OpensAs::Window,
            (false, "Settings") => OpensAs::Settings,
            (false, "Tab" | "TabView") => OpensAs::Tab,
            (false, "NavigationLink") => {
                // With one of these, the closure is what the link looks like.
                let shown = ["value", "destination"];
                let link = bracket.closure
                    && bracket.label.is_none()
                    && bracket.arguments.iter().any(|a| shown.contains(a));
                if link {
                    return None;
                }
                OpensAs::Push
            }
            // Without a dot in an extension of `View`.
            (_, "navigationDestination") => OpensAs::Push,
            (_, "sheet") => OpensAs::Sheet,
            (_, "fullScreenCover") => OpensAs::Cover,
            (false, around) if AROUND.contains(&around) && bracket.closure && content => continue,
            (false, "AnyView") => continue,
            _ => return None,
        };
        return content.then_some(opens_as);
    }
    None
}

/// `PullRequestsSheet` is "Pull requests".
pub(super) fn name(view: &str) -> String {
    let short = ["View", "Screen", "Sheet", "Page"]
        .iter()
        .find_map(|end| view.strip_suffix(end))
        .filter(|s| !s.is_empty())
        .unwrap_or(view);
    let chars: Vec<char> = short.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let after = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        let before = i > 0 && chars[i - 1].is_lowercase();
        if i > 0 && c.is_uppercase() && (before || after) {
            out.push(' ');
            // `URL` in `OpenURLSheet` keeps its capitals.
            if after {
                out.extend(c.to_lowercase());
                continue;
            }
        }
        out.push(c);
    }
    out
}
