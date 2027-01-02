//! `tyr diff --markdown`: what changed as a draft of release notes, grouped by what it means to
//! a reader (ADR 0066). What it leaves out it counts, in a comment that readers of the
//! finished text do not see; that it is incomplete it says where they do.

use tyr_core::api::diff::narrow::InQuery;
use tyr_core::api::diff::{DiffResult, ItemChange, ItemDiff, TextDiff};
use tyr_core::api::report::DiffMarks;
use tyr_core::shell::Word;
use tyr_core::written::{cell, field_line, marked, title_and_name};

/// `r`, a diff by a query, as Markdown. `made_by`: the command; `between`: the versions as the
/// user named them.
pub fn release_notes(r: &DiffResult, made_by: &Word, between: (&str, &str)) -> String {
    let mut out = comment(&[
        "A draft of release notes, to be edited. It is no evidence: `tyr report` makes that."
            .to_string(),
        match made_by.text() {
            Some(command) => format!("Made by: {command}"),
            None => format!("Made by: tyr diff. {}", tyr_core::shell::WHY_NO_COMMAND),
        },
    ]);
    out.push_str(&format!(
        "# {}\n\n",
        cell(&format!("Changes from {} to {}", between.0, between.1))
    ));
    let narrowed = r.narrowed.as_ref();
    for why in narrowed.iter().flat_map(|n| &n.incomplete) {
        out.push_str(&format!("> **Incomplete:** {}\n\n", cell(why)));
    }

    // Changed, but nothing of it to read here: it moved, or is written in another way.
    let (told, quiet): (Vec<&ItemDiff>, Vec<&ItemDiff>) =
        r.items.iter().partition(|d| says_something(d));
    let of = |k: Kind| told.iter().filter(move |d| kind(d) == k);
    for (k, heading) in [
        (Kind::New, "New"),
        (Kind::Changed, "Changed"),
        (Kind::Applies, "Now applies"),
        (Kind::Gone, "No longer applies"),
    ] {
        if of(k).next().is_some() {
            out.push_str(&format!("## {heading}\n\n"));
        }
        for d in of(k) {
            out.push_str(&item(d, k));
        }
    }
    if told.is_empty() {
        out.push_str("No change to tell of.\n\n");
    }

    let mut last = match narrowed {
        Some(n) => crate::difftext::summary(r, n),
        None => r.not_shown().into_iter().collect(),
    };
    if !quiet.is_empty() {
        last.retain(|l| l != crate::difftext::NOTHING_ELSE);
        let names: Vec<String> = quiet.iter().map(|d| name(d)).collect();
        last.push(format!(
            "Not shown: moved, or only written in another way: {}",
            names.join(", ")
        ));
    }
    last.extend(r.notes.iter().cloned());
    out.push_str(&comment(&last));
    // The comment's own blank line is the text's end.
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// What a change means to who reads the notes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    New,
    Changed,
    Applies,
    Gone,
}

fn kind(d: &ItemDiff) -> Kind {
    match (d.in_query, d.change) {
        (Some(InQuery::Entered), _) => Kind::Applies,
        (Some(InQuery::Left), _) | (None, ItemChange::Removed) => Kind::Gone,
        (None, ItemChange::Added) => Kind::New,
        (None, _) => Kind::Changed,
    }
}

fn says_something(d: &ItemDiff) -> bool {
    let words = |t: &TextDiff| !tyr_core::diff::same_words(&t.old, &t.new);
    kind(d) != Kind::Changed || !d.fields.is_empty() || d.text.as_ref().is_some_and(words)
}

/// The item as a reader knows it: its key, or its short id.
fn name(d: &ItemDiff) -> String {
    match &d.item.key {
        Some(k) => k.clone(),
        None => tyr_core::scan::short_id(&d.item.id).to_string(),
    }
}

/// An item: its title and key, why it is here, and its text, the changed words marked.
fn item(d: &ItemDiff, k: Kind) -> String {
    let mut out = format!("### {}\n\n", title_and_name(&d.item.title, &name(d)));
    let mut why = String::new();
    if let Some(b) = &d.because {
        why.push_str(&format!("- {}\n", cell(b)));
    }
    if let Some(p) = &d.prose {
        why.push_str(&format!("- {}\n", p.describe(k == Kind::New)));
    }
    if let Some(from) = &d.stood_in {
        why.push_str(&format!("- {}\n", cell(&from.words(&d.item))));
    }
    for f in &d.fields {
        match (f.name.as_str(), d.became) {
            ("obsolete", Some(b)) => why.push_str(&format!("- {}\n", b.words())),
            // It is gone with all its values.
            _ if d.change == ItemChange::Removed => {}
            _ => why.push_str(&field_line(f, DiffMarks::Html)),
        }
    }
    let text = d.text.as_ref();
    match k {
        Kind::Gone if d.change == ItemChange::Removed => why.push_str("- removed\n"),
        Kind::Gone if text.is_some() => why.push_str("- its text changed too\n"),
        _ => {}
    }
    if !why.is_empty() {
        out.push_str(&format!("{}\n\n", why.trim_end()));
    }
    let Some(t) = text.filter(|_| k != Kind::Gone) else {
        return out;
    };
    // Who gets it only now never saw the old words.
    let old = match k {
        Kind::Changed => t.old.as_str(),
        _ => "",
    };
    // The heading above says the title, when it is the same in both.
    let (old, new) = match (heading(old), heading(&t.new)) {
        (Some((a, old)), Some((b, new))) if a == b => (old, new),
        (None, Some((_, new))) if old.is_empty() => (old, new),
        _ => (old, t.new.as_str()),
    };
    if !(old.trim().is_empty() && new.trim().is_empty()) {
        out.push_str(&marked(
            old,
            new,
            !d.options.ignore_whitespace,
            DiffMarks::Html,
        ));
        out.push('\n');
    }
    out
}

/// A text's heading in its first line, and the text below it.
fn heading(t: &str) -> Option<(&str, &str)> {
    let t = t.trim_start_matches(['\n', '\r']);
    let (first, rest) = t.split_once('\n').unwrap_or((t, ""));
    let level = first.len() - first.trim_start_matches('#').len();
    let heading = (1..=6).contains(&level) && first[level..].starts_with([' ', '\t']);
    heading.then(|| (first.trim_end(), rest.trim_start_matches(['\n', '\r'])))
}

/// Lines that who reads the finished text does not see; nothing in them ends the comment.
fn comment(lines: &[String]) -> String {
    let inside = lines.join("\n");
    let inside = inside.replace("-->", "--&gt;").replace("--!>", "--!&gt;");
    format!("<!--\n{inside}\n-->\n\n")
}
