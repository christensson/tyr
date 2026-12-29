//! `create` with `prose`: items made of a Markdown document's text where it stands, its
//! wording byte for byte (ADR 0039).

use super::*;
use crate::edit::{ProseItem, find_prose, prose_to_items};

/// Whether `args` makes items of a document's text: `prose`, or `items` holding it.
pub(super) fn wanted(args: &CreateArgs) -> bool {
    args.prose.is_some() || args.items.iter().any(|i| i.prose.is_some())
}

/// The arguments `prose` refuses, and why.
fn refuse_with_prose(a: &CreateArgs) -> Result<()> {
    let given: Vec<&str> = [
        ("text", a.text.is_some()),
        ("after", a.after.is_some()),
        ("before", a.before.is_some()),
        ("under", a.under.is_some()),
        ("first", a.first),
        ("heading", a.heading.is_some()),
        ("doc_title", a.doc_title.is_some()),
        ("intro", a.intro.is_some()),
        ("like", a.like.is_some()),
    ]
    .into_iter()
    .filter_map(|(n, g)| g.then_some(n))
    .collect();
    if let Some(n) = given.first() {
        let why = match *n {
            "text" => {
                "the text is the prose; change it afterwards with `tyr set ITEM --replace OLD --with NEW`"
            }
            "after" | "before" | "under" | "first" => "the item stands where its text stands",
            "like" => "a piece of an item's text is split off one item per call, without `items`",
            _ => {
                "the headings around the text stay the document's; give `title` for a heading of the item's own"
            }
        };
        bail!(InvalidInput, "`{n}` does not go with `prose`: {why}");
    }
    Ok(())
}

/// `create` with `prose`: one item, or with `items` several of one file, all in one write.
pub(super) fn run(ws: &mut Workspace, args: &CreateArgs) -> Result<CreateOutput> {
    ws.require_write("create items")?;
    let many = !args.items.is_empty();
    if many && args.prose.is_some() {
        bail!(
            InvalidInput,
            "with `items`, give `prose` in each item, not around them"
        );
    }
    if many && (!args.fields.is_empty() || !args.link.is_empty() || args.title.is_some()) {
        bail!(
            InvalidInput,
            "with `items`, give fields, links and titles in each item; only `type`, `file` and `expected` apply to all"
        );
    }
    let list: Vec<CreateArgs> = if many {
        args.items.clone()
    } else {
        vec![args.clone()]
    };
    let n = list.len();
    let numbered = |k: usize, e: crate::Error| {
        if many {
            edit::nothing_changed(&format!("item {} of {n}", k + 1), e)
        } else {
            e
        }
    };
    refuse_with_prose(args)?;
    let mut file: Option<PathBuf> = args.file.clone();
    for (k, a) in list.iter().enumerate() {
        if !a.items.is_empty() {
            bail!(
                InvalidInput,
                "an item of `items` cannot have `items` itself"
            );
        }
        refuse_with_prose(a).map_err(|e| numbered(k, e))?;
        if a.prose.is_none() {
            return Err(numbered(
                k,
                crate::err!(
                    InvalidInput,
                    "it has no `prose`; items made of a document's text are made in a call of their own"
                ),
            ));
        }
        match (&file, &a.file) {
            (Some(f), Some(g)) if ws.locate(f) != ws.locate(g) => {
                return Err(numbered(
                    k,
                    crate::err!(
                        InvalidInput,
                        "its file is not the others': items of text of one file are made per call"
                    ),
                ));
            }
            (None, Some(g)) => file = Some(g.clone()),
            _ => {}
        }
    }
    let Some(file) = file else {
        bail!(
            InvalidInput,
            "`prose` needs `file`: the Markdown document the text stands in"
        );
    };
    let model = ws.project().model.clone();
    let path = edit::project_path(&model, ws.cwd(), &ws.locate(&file))?;
    if !crate::store::exists(&path) {
        bail!(NotFound, "{} does not exist", file.display());
    }
    edit::writable(&model, &path)?;
    let rel = model.rel_path(&path);
    // Each text where it stands, unchanged since it was read when `expected` is given.
    let mut quotes = Vec::new();
    for (k, a) in list.iter().enumerate() {
        let quote = a.prose.clone().unwrap_or_default();
        let expected = a.expected.as_deref().or(args.expected.as_deref());
        crate::api::document::check_prose_expected(
            ws,
            &rel,
            quote.replace("\r\n", "\n").trim_matches('\n'),
            a.line,
            expected,
        )
        .map_err(|e| numbered(k, e))?;
        quotes.push((quote, a.line));
    }
    let (read, spots) = find_prose(&model, &path, &quotes).map_err(|e| {
        // Which item's text, when several: found again one by one.
        let k = (0..n)
            .find(|&k| find_prose(&model, &path, &quotes[k..=k]).is_err())
            .unwrap_or(0);
        numbered(k, e)
    })?;
    // In document order, so that next free keys count up down the document.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&k| spots[k].range.start);
    for w in order.windows(2) {
        if spots[w[0]].range.end > spots[w[1]].range.start {
            bail!(
                InvalidInput,
                "item {} and item {} of {n} share text; give each its own blocks",
                w[0].min(w[1]) + 1,
                w[0].max(w[1]) + 1
            );
        }
    }
    // The new items borrow their types from it, while `ws` reads what is written.
    let seen = ws.clone();
    let mut taken: Vec<(String, String)> = Vec::new();
    let mut made: Vec<Option<(String, Prepared, Option<String>)>> = (0..n).map(|_| None).collect();
    for &k in &order {
        let a = &list[k];
        let spot = &spots[k];
        let mut one = a.clone();
        if one.item_type.is_empty() {
            one.item_type = args.item_type.clone();
        }
        one.file = Some(path.clone());
        one.line = None;
        let p = prepare(&seen, &one, &taken).map_err(|e| numbered(k, e))?;
        if !p.ft.is_markdown() {
            bail!(
                InvalidInput,
                "items are made of the text of Markdown documents; {rel} is not one"
            );
        }
        let heading = match (&spot.heading, a.title.as_deref().map(str::trim)) {
            (Some((_, h)), Some(_)) => {
                return Err(numbered(
                    k,
                    crate::err!(
                        InvalidInput,
                        "the title is given twice: in `title` and as the heading the text starts with ({h}); leave out `title`"
                    ),
                ));
            }
            (None, Some(t)) if t.contains(['\n', '\r']) => {
                return Err(numbered(
                    k,
                    crate::err!(
                        InvalidInput,
                        "the title is one line; give it without line breaks"
                    ),
                ));
            }
            (None, Some(t)) if !t.trim_start_matches('#').trim().is_empty() => {
                // Written as a heading: `#`s typed before it are the heading's, not the title's.
                let t = crate::formats::title_in_heading(t.trim_start_matches('#').trim());
                let level = spot.section.map_or(3, |l| (l + 1).min(6));
                Some(format!("{} {t}", "#".repeat(level)))
            }
            _ => None,
        };
        for (f, v) in &p.fields {
            taken.push((f.clone(), v.clone()));
        }
        made[k] = Some((edit::new_id(), p, heading));
    }
    let mut keys = Vec::new();
    let mut assigned = Vec::new();
    let mut long = Vec::new();
    let mut items = Vec::new();
    for (k, m) in made.into_iter().enumerate() {
        let (id, p, heading) = m.expect("prepared");
        keys.push(p.key());
        assigned.push(p.assigned.clone());
        let (long_fields, item) = p.split(&id, String::new());
        long.push(long_fields);
        items.push(ProseItem {
            at: spots[k].range.clone(),
            item,
            heading,
        });
    }
    let ids: Vec<String> = items.iter().map(|p| p.item.id.clone()).collect();
    let before = ws.findings(&[], false, false)?;
    ws.together(|ws| {
        let lines = prose_to_items(&model, &path, &read, &items)?;
        // Fields of several lines, in their place once the items stand (ADR 0027).
        for (k, fields) in long.iter().enumerate() {
            for (name, v) in fields {
                let markdown = model
                    .item_type(&list[k].item_type)
                    .or_else(|| model.item_type(&args.item_type))
                    .and_then(|d| d.field(name))
                    .is_some_and(|f| matches!(f.kind, FieldKind::Markdown));
                edit::set_long_field(&model, &path, &ids[k], name, Some(v), markdown)
                    .map_err(|e| numbered(k, e))?;
            }
        }
        edit::written();
        let mut created: Vec<CreateResult> = (0..n)
            .map(|k| CreateResult {
                id: ids[k].clone(),
                findings: Vec::new(),
                key: keys[k].clone(),
                file: Some(rel.clone()),
                line: Some(lines[k]),
                end_line: None,
                code_below: None,
                note: None,
                place: None,
                text: None,
                assigned: assigned[k].clone(),
                no_key: None,
                like: None,
            })
            .collect();
        for c in created.iter_mut() {
            settle(ws, c)?;
        }
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        if many {
            let (each, stale) = ws.findings_each(&refs, false, false)?;
            for (c, f) in created.iter_mut().zip(each) {
                c.findings = f;
            }
            let findings = super::super::new_findings(&before, stale);
            Ok(CreateOutput::Many(CreateManyResult { created, findings }))
        } else {
            let mut r = created.pop().expect("one item");
            r.findings = super::super::new_findings(&before, ws.findings(&refs, false, false)?);
            Ok(CreateOutput::One(r))
        }
    })
}

// ---------------------------------------------------------------------------------------------
// Proposals: how chosen blocks become items, one rule for both UIs.

/// How chosen blocks of a document's text are made items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    /// All of them one item: only without a heading after the first block (headings
    /// stay the document's structure).
    One,
    /// One per section of the deepest heading level, its heading the title; higher
    /// headings stay the document's.
    Sections,
    /// One per paragraph, list, table or code block; one without the type's required
    /// words joins the item before it, as its note.
    Paragraphs,
    /// As per paragraph, but each entry of a list on its own (with the lists nested in it).
    Entries,
}

impl Split {
    pub const ALL: [Split; 4] = [
        Split::One,
        Split::Sections,
        Split::Paragraphs,
        Split::Entries,
    ];

    /// Its name in both UIs.
    pub fn label(self) -> &'static str {
        match self {
            Split::One => "One item",
            Split::Sections => "One per section",
            Split::Paragraphs => "One per paragraph",
            Split::Entries => "One per list entry",
        }
    }
}

/// An item to make of chosen blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Its lines of the text given (0-based): whole blocks, or whole entries of a list.
    pub lines: std::ops::Range<usize>,
    /// Whether it starts with a heading, which is its title.
    pub headed: bool,
    /// Its title: the heading it starts with, else its first line.
    pub title: String,
    /// Said when its text (headings left out) holds the type's required words more than
    /// once: "2 × shall: one requirement per item?". Never split by itself.
    pub mark: Option<String>,
}

/// The lines of `text` a block holds, joined.
fn block_text(lines: &[&str], b: &crate::markdown::Block) -> String {
    lines[b.lines.clone()].join("\n")
}

/// How often `text` holds each of `required` as a whole word, in any case.
fn required_count(text: &str, required: &[String]) -> Vec<(String, usize)> {
    let words: Vec<String> = (text.split(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    (required.iter())
        .map(|r| {
            (
                r.clone(),
                words.iter().filter(|w| **w == r.to_lowercase()).count(),
            )
        })
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// Chosen `blocks` in words, as both UIs say them: "2 paragraphs, 1 heading", each kind
/// in the order it first comes.
pub fn chosen_words(blocks: &[crate::markdown::Block]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for b in blocks {
        let noun = b.kind.noun();
        match counts.iter_mut().find(|(n, _)| *n == noun) {
            Some((_, c)) => *c += 1,
            None => counts.push((noun, 1)),
        }
    }
    (counts.iter())
        .map(|(n, c)| match c {
            1 => format!("1 {n}"),
            _ => format!("{c} {n}s"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The item types `rel`, a Markdown file, may hold, by the model's `files` and `paths`, in
/// the model's order.
pub fn types_for(model: &crate::model::Model, rel: &str) -> Vec<String> {
    let Some(ft) = model.file_type_for(std::path::Path::new(rel)) else {
        return Vec::new();
    };
    (model.items.iter())
        .filter(|d| d.allows_file_type(&ft.name) && d.allows_path(rel))
        .map(|d| d.name.clone())
        .collect()
}

/// The items to make of `blocks` (top-level blocks of `text`, as
/// [`crate::markdown::blocks`] gives them, contiguous) split as `split`, for an item type
/// whose `required_words` are `required`. Blocks in no proposal stay the document's text.
pub fn proposals(
    text: &str,
    blocks: &[crate::markdown::Block],
    required: &[String],
    split: Split,
) -> Vec<Proposal> {
    use crate::markdown::BlockKind;
    let lines: Vec<&str> = text.lines().collect();
    let entries: Vec<crate::markdown::Block>;
    let blocks = match split {
        Split::Entries => {
            entries = crate::markdown::with_entries(text, blocks);
            &entries[..]
        }
        _ => blocks,
    };
    let level = |b: &crate::markdown::Block| match b.kind {
        BlockKind::Heading(l) => Some(l),
        _ => None,
    };
    let holds = |b: &crate::markdown::Block| {
        level(b).is_none() && !required_count(&block_text(&lines, b), required).is_empty()
    };
    let mut groups: Vec<std::ops::Range<usize>> = Vec::new();
    match split {
        // Text under at most a heading first: a heading alone is no item.
        Split::One if blocks.len() > 1 && !blocks[1..].iter().any(|b| level(b).is_some()) => {
            groups.push(0..blocks.len())
        }
        Split::One if blocks.len() == 1 && level(&blocks[0]).is_none() => groups.push(0..1),
        Split::One => {}
        Split::Sections => {
            let deepest = blocks.iter().filter_map(level).max();
            for (k, b) in blocks.iter().enumerate() {
                match level(b) {
                    Some(l) if Some(l) == deepest => groups.push(k..k + 1),
                    // A higher heading ends the section; it stays the document's.
                    Some(_) => groups.push(k..k),
                    None => {
                        if let Some(g) = groups.last_mut().filter(|g| g.end == k && g.start < g.end)
                        {
                            g.end = k + 1;
                        }
                    }
                }
            }
            // A heading with no text after it in the choice stays the document's too.
            groups.retain(|g| g.end - g.start > 1);
        }
        Split::Paragraphs | Split::Entries => {
            for (k, b) in blocks.iter().enumerate() {
                if level(b).is_some() {
                    continue;
                }
                let joins = !required.is_empty() && !holds(b);
                match groups.last_mut() {
                    Some(g) if joins && g.end == k => g.end = k + 1,
                    // A leading block without a required word stays the document's.
                    _ if joins => {}
                    _ => groups.push(k..k + 1),
                }
            }
        }
    }
    groups
        .into_iter()
        .map(|g| {
            let first = &blocks[g.start];
            let title = match first.kind {
                BlockKind::Heading(_) => crate::markdown::headings(&block_text(&lines, first))
                    .into_iter()
                    .next()
                    .map(|(_, _, t)| t)
                    .unwrap_or_default(),
                _ => lines
                    .get(first.lines.start)
                    .and_then(|l| crate::formats::first_line_title(l))
                    .unwrap_or_default(),
            };
            let body: Vec<String> = (blocks[g.clone()].iter())
                .filter(|b| level(b).is_none())
                .map(|b| crate::markdown::without_alerts(&block_text(&lines, b)))
                .collect();
            let counts = required_count(&body.join("\n"), required);
            let n: usize = counts.iter().map(|(_, n)| n).sum();
            let mark = (n > 1).then(|| {
                let names: Vec<&str> = counts.iter().map(|(w, _)| w.as_str()).collect();
                format!("{n} × {}: one requirement per item?", names.join("/"))
            });
            Proposal {
                lines: first.lines.start..blocks[g.end - 1].lines.end,
                headed: level(first).is_some(),
                title,
                mark,
            }
        })
        .collect()
}

/// The ways `blocks` may be split, each with how many items it makes: one item always,
/// the others only where they differ from the ones before them.
pub fn splits(
    text: &str,
    blocks: &[crate::markdown::Block],
    required: &[String],
) -> Vec<(Split, usize)> {
    let mut seen: Vec<Vec<std::ops::Range<usize>>> = Vec::new();
    let mut out = Vec::new();
    for s in Split::ALL {
        let p = proposals(text, blocks, required, s);
        let shape: Vec<_> = p.iter().map(|p| p.lines.clone()).collect();
        if p.is_empty() || seen.contains(&shape) {
            continue;
        }
        seen.push(shape);
        out.push((s, p.len()));
    }
    out
}

/// The split offered first: per section when the blocks hold headings of one level, else
/// per list entry or per paragraph when the type has required words and two or more entries,
/// or two or more blocks, hold them, else one item. Only one of `offered` ([`splits`]).
pub fn default_split(
    text: &str,
    blocks: &[crate::markdown::Block],
    required: &[String],
    offered: &[(Split, usize)],
) -> Split {
    use crate::markdown::BlockKind;
    let has = |s: Split| offered.iter().any(|(o, _)| *o == s);
    let mut levels: Vec<usize> = (blocks.iter())
        .filter_map(|b| match b.kind {
            BlockKind::Heading(l) => Some(l),
            _ => None,
        })
        .collect();
    levels.sort_unstable();
    levels.dedup();
    let lines: Vec<&str> = text.lines().collect();
    let hold = |blocks: &[crate::markdown::Block], list: bool| {
        (blocks.iter())
            .filter(|b| !matches!(b.kind, BlockKind::Heading(_)))
            .filter(|b| !list || b.kind == BlockKind::List)
            .filter(|b| !required_count(&block_text(&lines, b), required).is_empty())
            .count()
    };
    if levels.len() == 1 && has(Split::Sections) {
        Split::Sections
    } else if has(Split::Entries) && hold(&crate::markdown::with_entries(text, blocks), true) >= 2 {
        Split::Entries
    } else if hold(blocks, false) >= 2 && has(Split::Paragraphs) {
        Split::Paragraphs
    } else {
        Split::One
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorKind;
    use crate::api::Access;

    const MODEL: &str = concat!(
        "items:\n",
        "  - name: req\n",
        "    required_words: [shall]\n",
        "    fields:\n",
        "      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true, required: true, show: true}\n",
        "      - {name: status, type: {type: enum, values: [draft, done]}, required: true}\n",
        "      - {name: note, type: text}\n",
    );

    const LEGACY: &str = concat!(
        "# Spec\n",
        "\n",
        "## Braking\n",
        "\n",
        "The brake shall hold.\n",
        "Second line.\n",
        "\n",
        "A note on it.\n",
        "\n",
        "### Parking\n",
        "\n",
        "The parking brake shall hold\n",
        "on a slope.\n",
        "\n",
        "- one\n",
        "- two\n",
        "\n",
        "Same.\n",
        "\n",
        "Same.\n",
    );

    fn project(model: &str, doc: &str) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        std::fs::write(d.path().join("spec.md"), doc).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn make(ws: &mut Workspace, v: serde_json::Value) -> Result<CreateOutput> {
        let mut args: CreateArgs = serde_json::from_value(v).unwrap();
        if args.item_type.is_empty() {
            args.item_type = "req".into();
        }
        args.file.get_or_insert_with(|| "spec.md".into());
        run_any(ws, &args)
    }

    fn read(d: &tempfile::TempDir) -> String {
        std::fs::read_to_string(d.path().join("spec.md")).unwrap()
    }

    /// The text without the lines tyr added: its tags' lines and blocks, and blank lines.
    fn words(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut block = false;
        for l in text.lines() {
            if l.starts_with("```xml tyr") || (block && l == "```") {
                block = !block;
                continue;
            }
            if block || l.contains("<tyr-") || l.contains("</tyr-") || l.trim().is_empty() {
                continue;
            }
            out.push(l.to_string());
        }
        out
    }

    /// <tyr-item id="91f86e7a-9a12-4d8f-b319-b8ff615d45e0" type="unittest">
    /// A paragraph of a document becomes an item where it stands: every other byte is kept,
    /// in fenced and hidden tag style and with CRLF line ends; its first line is its title,
    /// a leading heading is the title, and `title` adds a heading one level below the
    /// section's (`###` without one); a text starting or ending inside a block, a heading
    /// alone, holding a heading after its first line or tags, standing twice without `line`, given twice a
    /// title or one of two lines, changed since `expected`, or with `text` is refused, saying what to give.
    /// <tyr-link type="verifies" target="20c9ed42-c82a-457d-b345-d3a8c8bf99b3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_becomes_an_item_in_place() {
        for (style, nl) in [
            ("", "\n"),
            ("files:\n  - {name: markdown, tags: hidden}\n", "\r\n"),
        ] {
            let doc = LEGACY.replace('\n', nl);
            let (d, mut ws) = project(&format!("{style}{MODEL}"), &doc);
            let one = make(
                &mut ws,
                serde_json::json!({"prose": "The brake shall hold.\nSecond line.", "fields": {"key": "R-1", "status": "draft"}}),
            )
            .unwrap();
            let CreateOutput::One(r) = one else { panic!() };
            // The open tag's line: in its tag block below the fence, or the text's.
            let open = if style.is_empty() { 6 } else { 5 };
            assert_eq!((r.key.as_deref(), r.line), (Some("R-1"), Some(open)));
            let after = read(&d);
            assert_eq!(words(&after), words(&doc), "{after}");
            if nl == "\r\n" {
                assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
            }
            let it = ws.project().items.iter().find(|i| i.id == r.id).unwrap();
            assert_eq!(it.title, "The brake shall hold.");
            // Removing the added lines gives the document back.
            let kept: String = after
                .split_inclusive('\n')
                .filter(|l| !doc.contains(l.trim_end()) || l.trim().is_empty())
                .collect();
            assert!(
                kept.trim()
                    .lines()
                    .all(|l| l.contains("tyr") || l.starts_with("```") || l.trim().is_empty()),
                "{kept}"
            );
            assert!(
                ws.project().diagnostics.is_empty(),
                "{:?}",
                ws.project().diagnostics
            );
        }

        let (d, mut ws) = project(MODEL, LEGACY);
        let e = make(
            &mut ws,
            serde_json::json!({"prose": "A note on it.", "title": "Two\nlines", "fields": {"key": "R-9", "status": "draft"}}),
        )
        .unwrap_err();
        assert!(e.message.contains("the title is one line"), "{}", e.message);
        // Under a `###` of the text a `####`.
        let CreateOutput::One(_) = make(
            &mut ws,
            serde_json::json!({"prose": "- one\n- two", "title": "List", "fields": {"key": "R-4", "status": "draft"}}),
        )
        .unwrap() else {
            panic!()
        };
        assert!(read(&d).contains("#### List\n\n- one\n- two\n"));
        // A leading heading is the title; under `##`, a title is a `###`.
        let CreateOutput::One(r) = make(
            &mut ws,
            serde_json::json!({"prose": "### Parking\n\nThe parking brake shall hold\non a slope.", "fields": {"key": "R-2", "status": "draft"}}),
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(
            ws.project()
                .items
                .iter()
                .find(|i| i.id == r.id)
                .unwrap()
                .title,
            "Parking"
        );
        let CreateOutput::One(r) = make(
            &mut ws,
            serde_json::json!({"prose": "A note on it.", "title": "Note", "fields": {"key": "R-3", "status": "draft"}}),
        )
        .unwrap() else {
            panic!()
        };
        assert!(read(&d).contains("```\n\n### Note\n\nA note on it.\n\n```"));
        assert_eq!(
            ws.project()
                .items
                .iter()
                .find(|i| i.id == r.id)
                .unwrap()
                .title,
            "Note"
        );
        // Under no heading a `###`.
        let (d2, mut ws2) = project(MODEL, "Plain text that shall stay.\n");
        make(
            &mut ws2,
            serde_json::json!({"prose": "Plain text that shall stay.", "title": "T", "fields": {"key": "R-1", "status": "done"}}),
        )
        .unwrap();
        assert!(read(&d2).contains("### T\n\nPlain text that shall stay.\n"));

        // Refusals, each saying what to give, the file unchanged.
        let before = read(&d);
        let refused = |ws: &mut Workspace, v: serde_json::Value| {
            let mut v = v;
            v["fields"] = serde_json::json!({"key": "R-9", "status": "draft"});
            make(ws, v).unwrap_err()
        };
        let e = refused(
            &mut ws,
            serde_json::json!({"prose": "The brake shall hold."}),
        );
        assert!(
            e.message.contains("ends inside a paragraph (line 5)"),
            "{}",
            e.message
        );
        let e = refused(&mut ws, serde_json::json!({"prose": "Second line."}));
        assert!(
            e.message.contains("is not in the prose") || e.message.contains("starts inside"),
            "{}",
            e.message
        );
        let e = refused(
            &mut ws,
            serde_json::json!({"prose": "brake shall hold.\nSecond line."}),
        );
        assert!(
            e.message.contains("starts inside a paragraph"),
            "{}",
            e.message
        );
        let e = refused(
            &mut ws,
            serde_json::json!({"prose": "# Spec\n\n## Braking"}),
        );
        assert!(
            e.message.contains("a heading inside the text (line 3)"),
            "{}",
            e.message
        );
        let e = refused(&mut ws, serde_json::json!({"prose": "## Braking"}));
        assert!(
            e.message.contains("the text is a heading alone (line 3)")
                && e.message.contains("`title`"),
            "{}",
            e.message
        );
        let e = refused(&mut ws, serde_json::json!({"prose": "Same."}));
        assert_eq!(e.kind, ErrorKind::Ambiguous);
        assert!(e.message.contains("(`line`)"), "{}", e.message);
        let e = refused(&mut ws, serde_json::json!({"prose": "Same.", "text": "x"}));
        assert!(
            e.message.contains("`text` does not go with `prose`"),
            "{}",
            e.message
        );
        let (_d2, mut fresh) = project(MODEL, LEGACY);
        let e = refused(
            &mut fresh,
            serde_json::json!({"prose": "### Parking\n\nThe parking brake shall hold\non a slope.", "title": "T"}),
        );
        assert!(
            e.message.contains("the title is given twice"),
            "{}",
            e.message
        );
        let e = refused(&mut ws, serde_json::json!({"prose": "<tyr-item id=\"x\">"}));
        assert!(e.message.contains("holds tyr tags"), "{}", e.message);
        let e = refused(
            &mut ws,
            serde_json::json!({"prose": "# Spec", "expected": "nope"}),
        );
        assert_eq!(e.kind, ErrorKind::Conflict);
        assert_eq!(read(&d), before);
        // `line` picks the second place; the right `expected` passes.
        let hash = crate::api::document::run_doc(
            &ws,
            &crate::api::document::DocArgs {
                file: Some("spec.md".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .parts
        .into_iter()
        .rev()
        .find_map(|p| p.hash)
        .unwrap();
        let last = read(&d)
            .lines()
            .collect::<Vec<_>>()
            .iter()
            .rposition(|l| *l == "Same.")
            .unwrap()
            + 1;
        let CreateOutput::One(r) = make(
            &mut ws,
            serde_json::json!({"prose": "Same.", "line": last, "expected": hash, "fields": {"key": "R-5", "status": "draft"}}),
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(
            r.line,
            Some(read(&d).lines().position(|l| l.contains(&r.id)).unwrap() + 1)
        );
        let end = read(&d);
        assert!(
            end.ends_with(
                "Same.\n\n```xml tyr\n<tyr-field name=\"key\">R-5</tyr-field>\n</tyr-item>\n```\n"
            ),
            "{end}"
        );
    }

    /// <tyr-item id="2ad2e26f-361e-4987-842f-0a35e6fcbe66" type="unittest">
    /// Several texts of one document become items in one write: next free keys count up
    /// in document order whatever the order given, a field of several lines is written,
    /// and texts that overlap or a bad field in the last item are refused naming the item,
    /// leaving the file byte for byte as it was.
    /// <tyr-link type="verifies" target="f7e0d976-16ef-4dda-9327-eac251e976d3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn several_items_of_prose_in_one_write() {
        let (d, mut ws) = project(MODEL, LEGACY);
        let item = |prose: &str| serde_json::json!({"prose": prose, "fields": {"key": "R-#", "status": "draft"}});
        let before = read(&d);
        let mut bad = item("- one\n- two");
        bad["fields"]["status"] = "nope".into();
        let e = make(
            &mut ws,
            serde_json::json!({"items": [item("A note on it."), item("The brake shall hold.\nSecond line."), bad]}),
        )
        .unwrap_err();
        assert!(
            e.message.starts_with("item 3 of 3: field 'status'"),
            "{}",
            e.message
        );
        assert!(
            e.message.ends_with("; nothing was changed"),
            "{}",
            e.message
        );
        let e = make(
            &mut ws,
            serde_json::json!({"items": [item("A note on it."), item("A note on it.\n\n### Parking")]}),
        )
        .unwrap_err();
        assert!(
            e.message.contains("share text") || e.message.contains("heading inside"),
            "{}",
            e.message
        );
        let e = make(
            &mut ws,
            serde_json::json!({"items": [item("The brake shall hold.\nSecond line."), item("The brake shall hold.\nSecond line.\n\nA note on it.")]}),
        )
        .unwrap_err();
        assert!(
            e.message.contains("item 1 and item 2 of 2 share text"),
            "{}",
            e.message
        );
        assert_eq!(read(&d), before);

        let mut last = item("- one\n- two");
        last["fields"]["note"] = "First line\nsecond line".into();
        let CreateOutput::Many(m) = make(
            &mut ws,
            serde_json::json!({"items": [last, item("A note on it."), item("The brake shall hold.\nSecond line.")]}),
        )
        .unwrap() else {
            panic!()
        };
        let keys: Vec<_> = m.created.iter().map(|c| c.key.clone().unwrap()).collect();
        assert_eq!(keys, ["R-3", "R-2", "R-1"]);
        assert_eq!(
            words(&read(&d))
                .iter()
                .filter(|l| !l.contains("line"))
                .count(),
            words(&before)
                .iter()
                .filter(|l| !l.contains("line"))
                .count()
        );
        let note = ws
            .project()
            .items
            .iter()
            .find(|i| i.id == m.created[0].id)
            .unwrap();
        assert_eq!(
            note.fields
                .get("note")
                .map(crate::graph::value_text)
                .as_deref(),
            Some("First line\nsecond line")
        );
        assert!(
            ws.project().diagnostics.is_empty(),
            "{:?}",
            ws.project().diagnostics
        );
    }

    /// <tyr-item id="a25fdf1b-e560-4997-a261-b3972177173f" type="unittest">
    /// On a regulation whose tags were removed, chosen blocks become items one per
    /// section (the heading the title, the regulation's title heading staying the
    /// document's), one per paragraph (a note without `shall` or `must` joining the
    /// requirement before it, a leading one staying text) or all as one; a mode that
    /// gives the same items as one before it is not offered; text holding the required
    /// words more than once is marked, never split; a type without required words gets
    /// one item per paragraph.
    /// <tyr-link type="verifies" target="6dd7e113-e82b-4dbe-9dad-c081b3000f0c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn proposals_by_mode() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/tractor-regulations/sources/eu-2015-68-braking.md");
        let tagged = std::fs::read_to_string(path).unwrap();
        // The tag blocks removed: a legacy specification under a title.
        let mut text = String::from("# Braking\n\n");
        let mut block = false;
        for l in tagged.lines() {
            if l.starts_with("```xml tyr") || (block && l == "```") {
                block = !block;
            } else if !block {
                text.push_str(l);
                text.push('\n');
            }
        }
        let text = text.replace("\n\n\n\n", "\n\n").replace("\n\n\n", "\n\n");
        let blocks = crate::markdown::blocks(&text);
        let required = vec!["shall".to_string(), "must".to_string()];
        let titles = |s: Split| -> Vec<(String, usize, bool)> {
            proposals(&text, &blocks, &required, s)
                .into_iter()
                .map(|p| {
                    let held = |b: &&crate::markdown::Block| p.lines.contains(&b.lines.start);
                    (
                        p.title,
                        blocks.iter().filter(held).count(),
                        p.mark.is_some(),
                    )
                })
                .collect()
        };
        let t = |x: &str, n: usize, m: bool| (x.to_string(), n, m);
        assert_eq!(
            titles(Split::Sections),
            [
                t(
                    "Delegated Regulation (EU) 2015/68 - vehicle braking requirements (RVBR)",
                    3,
                    false
                ),
                t("Service brake performance", 3, true),
                t("Parking brake performance", 3, true),
                t("Control and supply of trailer brakes", 3, true),
            ]
        );
        let per = titles(Split::Paragraphs);
        assert_eq!(per.len(), 4, "{per:?}");
        // The intro's first paragraph has no required word: it stays text; its second
        // (with `must`) is an item; each requirement takes its "To verify" note.
        assert!(per[0].0.starts_with("Applies to the tractor"), "{per:?}");
        assert!(
            per[1].0.starts_with("The vehicle shall meet") && per[1].1 == 2,
            "{per:?}"
        );
        let mark = proposals(&text, &blocks, &required, Split::Paragraphs)[1]
            .mark
            .clone();
        assert_eq!(
            mark.as_deref(),
            Some("2 × shall: one requirement per item?")
        );
        // Headings after the first block: not one item (the core would refuse it).
        assert_eq!(titles(Split::One), []);
        let offered = splits(&text, &blocks, &required);
        assert_eq!(offered, [(Split::Sections, 4), (Split::Paragraphs, 4)]);
        // Headings of two levels: per paragraph when two or more blocks hold the words.
        assert_eq!(
            default_split(&text, &blocks, &required, &offered),
            Split::Paragraphs
        );
        // One section chosen: per section is the same as one item, so not offered; per
        // paragraph leaves the heading out, the note joining.
        let one = &blocks[4..7];
        assert_eq!(one[0].kind, crate::markdown::BlockKind::Heading(3));
        let offered = splits(&text, one, &required);
        assert_eq!(offered, [(Split::One, 1), (Split::Paragraphs, 1)]);
        assert_eq!(default_split(&text, one, &required, &offered), Split::One);
        // No required words: every paragraph its own item.
        assert_eq!(proposals(&text, one, &[], Split::Paragraphs).len(), 2);
        // Text and then a heading: the heading, nothing after it, stays text.
        let tail = &blocks[2..5];
        assert_eq!(tail[2].kind, crate::markdown::BlockKind::Heading(3));
        assert_eq!(proposals(&text, tail, &required, Split::Sections), []);
        // A heading alone: nothing to make.
        assert!(splits(&text, &blocks[4..5], &required).is_empty());
    }

    /// <tyr-item id="d00b06da-9794-4fe4-bd44-914bb53ed6f1" type="unittest">
    /// A list of requirements is offered one per list entry: nested lists stay in their
    /// entry, one without a required word joins the entry before it, and the text before the
    /// list stays text; not where no entry holds a required word, nor for a list of one. The
    /// items keep the entries byte for byte, are titled without the bullet, and turned back
    /// into text give the document as it was.
    /// <tyr-link type="verifies" target="6dd7e113-e82b-4dbe-9dad-c081b3000f0c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_item_per_list_entry() {
        const DOC: &str = concat!(
            "# Pumps\n",
            "\n",
            "It does this:\n",
            "\n",
            "- The unit shall run dry\n",
            "  for 60 s.\n",
            "  - Hot, it shall too.\n",
            "- The **unit** shall report it.\n",
            "\n",
            "  ```\n",
            "- no entry\n",
            "  ```\n",
            "- A note.\n",
            "\n",
            "End.\n",
        );
        let required = vec!["shall".to_string()];
        let blocks = crate::markdown::blocks(DOC);
        let list = &blocks[1..3];
        let offered = splits(DOC, list, &required);
        assert_eq!(
            offered,
            [(Split::One, 1), (Split::Paragraphs, 1), (Split::Entries, 2)]
        );
        assert_eq!(
            default_split(DOC, list, &required, &offered),
            Split::Entries
        );
        let made = proposals(DOC, list, &required, Split::Entries);
        let titles: Vec<&str> = made.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            ["The unit shall run dry", "The unit shall report it."]
        );
        assert_eq!(
            (made[0].lines.clone(), made[1].lines.clone()),
            (4..7, 7..13)
        );
        assert!(made[0].mark.is_some() && made[1].mark.is_none() && !made[0].headed);
        // No entry with a required word; no required words; one entry.
        let must = vec!["must".to_string()];
        assert_eq!(splits(DOC, list, &must), [(Split::One, 1)]);
        assert_eq!(
            splits(DOC, &blocks[2..3], &[]),
            [(Split::One, 1), (Split::Entries, 3)]
        );
        let one = "1. It shall.\n   - a\n";
        assert_eq!(
            splits(one, &crate::markdown::blocks(one), &required).len(),
            1
        );

        // Nested by a tab or two spaces, whatever the marker's width; a fence on its line.
        for (doc, entries) in [
            ("- a\n\t- n\n- b\n", vec![0..2, 2..3]),
            ("1. a\n  - n\n2. b\n", vec![0..2, 2..3]),
            ("12. a\n   - n\n13. b\n", vec![0..2, 2..3]),
            (" 9. a\n10. b\n", vec![0..1, 1..2]),
            ("- ```\n  - x\n  ```\n- b\n- c\n", vec![0..3, 3..4, 4..5]),
        ] {
            let all = crate::markdown::with_entries(doc, &crate::markdown::blocks(doc));
            let got: Vec<_> = all.into_iter().map(|b| b.lines).collect();
            assert_eq!(got, entries, "{doc:?}");
        }

        let (d, mut ws) = project(MODEL, DOC);
        let lines: Vec<&str> = DOC.lines().collect();
        let items: Vec<serde_json::Value> = (made.iter().enumerate())
            .map(|(k, p)| {
                let fields = serde_json::json!({"key": format!("R-{k}"), "status": "draft"});
                serde_json::json!({"prose": lines[p.lines.clone()].join("\n"), "fields": fields})
            })
            .collect();
        let CreateOutput::Many(many) = make(&mut ws, serde_json::json!({"items": items})).unwrap()
        else {
            panic!()
        };
        let named = |ws: &Workspace| -> Vec<String> {
            (ws.project().items.iter())
                .map(|i| i.title.clone())
                .collect()
        };
        assert_eq!(named(&ws), titles);
        for c in many.created {
            crate::edit::unwrap_item(
                &ws.project().model,
                &d.path().join("spec.md"),
                c.id.as_str(),
            )
            .unwrap();
        }
        let now = std::fs::read_to_string(d.path().join("spec.md")).unwrap();
        assert_eq!(now, DOC);
    }
}
