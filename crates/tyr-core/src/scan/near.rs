//! What stands where a problem of a tag was found. Its message often says no more than what is
//! wrong, such as `closing tag without a matching opening tag`: with what stands there, two such
//! tags of one item or file are told apart where two versions are compared.

use crate::diagnostic::{Code, Diagnostic};

/// A longer text is kept by its hash.
const LONG: usize = 200;

/// For each of `found`, the problems of the file `text`, but those of an item as a whole: its
/// line and column, and what stands there.
pub(super) fn near(text: &str, found: &[Diagnostic]) -> Vec<(usize, usize, String)> {
    let of_an_item = [
        Code::LongTag,
        Code::SelfClosingTag,
        Code::ItemInQuote,
        Code::InvalidObsolete,
    ];
    let mut found = (found.iter().filter(|d| !of_an_item.contains(&d.code))).peekable();
    if found.peek().is_none() {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    found
        .map(|d| {
            let there = there(&lines, d);
            let there = match there.len() > LONG {
                true => super::text_hash(&there),
                false => there,
            };
            (d.line, d.col, there)
        })
        .collect()
}

fn there(lines: &[&str], d: &Diagnostic) -> String {
    let at = d.line.saturating_sub(1).min(lines.len());
    let Some(line) = lines.get(at) else {
        return String::new();
    };
    let written = |l: &&&str| !l.trim().is_empty();
    let (before, after) = (
        lines[..at].iter().rev().find(written),
        lines[at + 1..].iter().find(written),
    );
    let from = |col: usize| line.chars().skip(col.saturating_sub(1)).collect::<String>();
    match d.code {
        // Each begins as the next one does: all of it.
        Code::ConflictMarker => {
            let end = (lines[at..].iter().position(|l| l.starts_with(">>>>>>>")))
                .map_or(lines.len(), |n| at + n + 1);
            lines[at..end].join("\n")
        }
        // Each reads as the next one does: with the line above.
        Code::StrayClose => format!("{}\n{}", before.map_or("", |l| l.trim()), from(1).trim()),
        _ => {
            let tag = from(d.col);
            match tag.contains('>') {
                true => tag.trim_end().to_string(),
                false => format!("{}\n{}", tag.trim_end(), after.map_or("", |l| l.trim())),
            }
        }
    }
}
