//! Items of a selection type (ADR 0047) that are not read: the item's own tag is misspelt, cut
//! short or inside another item, or its file cannot be read, is not UTF-8, holds a merge conflict
//! or code that is never closed. Such an item is in no list, which looks like no selection at
//! all. What stands there is asked for its type, so that a mistake in any other item is none
//! about a selection. Nothing is looked for in a project without selection types.

use std::ops::Range;
use std::path::Path;

use crate::diagnostic::{Code, Diagnostic, Severity, did_you_mean};
use crate::model::Model;
use crate::parse;

/// Where an item is not read that may be of a selection type.
#[derive(Debug, Clone, PartialEq)]
pub struct Unread {
    pub file: String,
    pub line: usize,
    pub col: usize,
    /// What is wrong there, as `tyr check` says it.
    pub why: String,
    /// The selection types it may be of.
    pub types: Vec<String>,
}

const ITEM: &str = "<tyr-item";

/// The selection types that an item in `file` may be of whose type is written `ty` (`None`:
/// cannot be told). A type the model has not is a slip of the nearest one, else may be any.
pub(crate) fn may_be(model: &Model, file: &str, ty: Option<&str>) -> Vec<String> {
    let all = || {
        let here = model
            .file_type_for(Path::new(file))
            .filter(|_| Path::new(file).extension().is_some());
        (model.items.iter())
            .filter(|t| t.selection)
            .filter(|t| t.files.is_empty() || here.is_none_or(|f| t.files.contains(&f.name)))
            .map(|t| t.name.clone())
            .collect::<Vec<_>>()
    };
    let Some(ty) = ty.map(str::trim).filter(|t| !t.is_empty()) else {
        return all();
    };
    let names: Vec<&str> = model.items.iter().map(|t| t.name.as_str()).collect();
    let near = match model.item_type(ty) {
        Some(t) => Some(t.name.as_str()),
        None => did_you_mean(ty, &names),
    };
    match near.and_then(|n| model.item_type(n)) {
        Some(t) if t.selection => vec![t.name.clone()],
        Some(_) => Vec::new(),
        None => all(),
    }
}

/// The value of attribute `name` in `tag`, which need not be well formed.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.match_indices(name).find_map(|(at, _)| {
        if !tag[..at].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
            return None;
        }
        let rest = tag[at + name.len()..].trim_start().strip_prefix('=')?;
        let rest = rest.trim_start().trim_start_matches(['"', '\'']);
        let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'));
        Some(&rest[..end.unwrap_or(rest.len())])
    })
}

/// The tag starting at `at` of `s`, up to where the next may start.
fn tag_at(s: &str, at: usize) -> &str {
    let rest = &s[at..];
    let end = rest.get(1..).and_then(|r| r.find('<')).map(|p| p + 1);
    let tag = &rest[..end.unwrap_or(rest.len())];
    #[cfg(test)]
    crate::growth::step_by(tag.len());
    tag
}

/// The selection types the item of `tag` may be of; none of an obsolete one, which selects
/// nothing.
fn of_tag(model: &Model, file: &str, tag: &str) -> Vec<String> {
    match attribute(tag, "obsolete") {
        Some("true") => Vec::new(),
        _ => may_be(model, file, attribute(tag, "type")),
    }
}

/// The selection types the items may be of whose tags stand in `s`.
fn of_tags(model: &Model, file: &str, s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in s.match_indices(ITEM) {
        for t in of_tag(model, file, tag_at(s, at)) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

/// Those of the file `rel`, by what is wrong with it: `found`, the first `parsed.issues` of
/// which are the parse's. `scan` is the view of the text that tags are read in.
pub(super) fn in_text(
    model: &Model,
    rel: &str,
    (text, scan): (&str, &str),
    parsed: &parse::Parsed,
    found: &[Diagnostic],
    conflicts: &[Range<usize>],
    unclosed: Option<usize>,
) -> Vec<Unread> {
    if found.is_empty() || !model.items.iter().any(|t| t.selection) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut add = |d: &Diagnostic, types: Vec<String>| {
        if !types.is_empty() {
            out.push(Unread {
                file: rel.to_string(),
                line: d.line,
                col: d.col,
                why: d.message.clone(),
                types,
            });
        }
    };
    let mut unknown = parsed.unknown.iter().peekable();
    for (issue, d) in parsed.issues.iter().zip(found) {
        let tag = || tag_at(scan, issue.offset);
        let types = match issue.code {
            Code::NestedItem => of_tag(model, rel, tag()),
            Code::MalformedTag if scan[issue.offset..].starts_with(ITEM) => {
                of_tag(model, rel, tag())
            }
            Code::UnknownTag => {
                while unknown.next_if(|u| u.span.start < issue.offset).is_some() {}
                match unknown.next_if(|u| u.span.start == issue.offset) {
                    Some(u) if u.may_open("tyr-item") => of_tag(model, rel, tag()),
                    // One of a name like none of tyr's: an item only by its type.
                    Some(u) if u.may_open("") => (attribute(tag(), "type"))
                        .filter(|t| model.item_type(t).is_some_and(|t| t.selection))
                        .map(|_| of_tag(model, rel, tag()))
                        .unwrap_or_default(),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        add(d, types);
    }
    let rest = &found[parsed.issues.len()..];
    if !conflicts.is_empty()
        && let Some(d) = rest.iter().find(|d| d.code == Code::ConflictMarker)
    {
        add(d, of_tags(model, rel, scan));
    }
    if let Some(at) = unclosed
        && let Some(d) = rest.iter().find(|d| d.code == Code::UnclosedCode)
    {
        add(d, of_tags(model, rel, &text[at..]));
    }
    out
}

/// That of a file that is not UTF-8, whose `bytes` give the diagnostic `d`.
pub(super) fn in_bytes(model: &Model, bytes: &[u8], d: &Diagnostic) -> Option<Unread> {
    if d.severity != Severity::Error || !model.items.iter().any(|t| t.selection) {
        return None;
    }
    // (Of UTF-16 every other byte of a tag is 0.)
    let text: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
    of_unread(d, of_tags(model, &d.file, &String::from_utf8_lossy(&text)))
}

/// That of a file or directory that cannot be read, which `d` says.
pub(super) fn of_path(model: &Model, d: &Diagnostic) -> Option<Unread> {
    let unreadable = d.code == Code::Unreadable && d.severity == Severity::Error;
    of_unread(d, may_be(model, &d.file, None)).filter(|_| unreadable)
}

fn of_unread(d: &Diagnostic, types: Vec<String>) -> Option<Unread> {
    (!types.is_empty()).then(|| Unread {
        file: d.file.clone(),
        line: d.line,
        col: d.col,
        why: d.message.clone(),
        types,
    })
}
