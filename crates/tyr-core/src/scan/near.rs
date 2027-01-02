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
    match d.code {
        // Each begins as the next one does: all of it.
        Code::ConflictMarker => {
            let end = (lines[at..].iter().position(|l| l.starts_with(">>>>>>>")))
                .map_or(lines.len(), |n| at + n + 1);
            lines[at..end].join("\n")
        }
        // Each reads as the next one does: with the last tag that opens above it, such as its
        // item's, and the last words.
        Code::StrayClose => {
            let above = |is: fn(&str) -> bool| {
                let found = lines[..at].iter().rev().find(|l| is(l));
                found.map_or("", |l| l.trim())
            };
            let opens = |l: &str| l.contains("<tyr-");
            let says = |l: &str| !l.contains("</tyr-") && words(l);
            format!("{}\n{}\n{line}", above(opens), above(says))
        }
        _ => {
            let from = line.char_indices().nth(d.col.saturating_sub(1));
            tag(
                &line[from.map_or(line.len(), |(n, _)| n)..],
                &lines[at + 1..],
            )
        }
    }
}

/// Whether `line` holds more than marks, such as those of a comment or of a tag block.
fn words(line: &str) -> bool {
    !line.contains("```") && line.contains(char::is_alphanumeric)
}

/// The tag that `line` begins with, which may go on in the lines `after` it; of one that is not
/// closed in itself also the words that follow it, since its attributes may say nothing.
fn tag(line: &str, after: &[&str]) -> String {
    let (mut out, mut quote) = (String::new(), None);
    let mut rest = std::iter::once(line).chain(after.iter().copied());
    for l in rest.by_ref() {
        for (n, c) in l.char_indices() {
            match (quote, c) {
                (Some(q), _) if q == c => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, '>') => {
                    let (this, then) = l.split_at(n + 1);
                    out.push_str(this);
                    if this.ends_with("/>") {
                        return out;
                    }
                    let then: String = then.chars().take(LONG).collect();
                    let next = match words(&then) {
                        true => then.as_str(),
                        false => rest.find(|l| words(l)).unwrap_or_default(),
                    };
                    return format!("{out}\n{}", next.trim());
                }
                _ => {}
            }
        }
        out.push_str(l.trim_end());
        out.push('\n');
        // Never closed: no tag, but the text after it.
        if out.len() > LONG {
            break;
        }
    }
    out
}
