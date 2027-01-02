//! `create` with `prose`: items made of a Markdown document's text where it stands, its
//! wording byte for byte (ADR 0039).

use super::*;
use crate::edit::{ProseItem, find_prose, prose_to_items};

mod plan;
pub use plan::*;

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

/// Refuse `check` where nothing is looked at: it would else write, or say nothing.
pub(super) fn refuse_check(args: &CreateArgs) -> Result<()> {
    if args.items.iter().any(|i| i.check) {
        bail!(
            InvalidInput,
            "`check` is for the whole call: give it beside `items`, not in one of them"
        );
    }
    let like = args.like.is_some() || args.items.iter().any(|i| i.like.is_some());
    if args.check && (like || !wanted(args)) {
        bail!(
            InvalidInput,
            "`check` goes with `prose` (items made of a document's text) without `like`; nothing was written"
        );
    }
    Ok(())
}

/// What [`run`] would make, or refuse, with nothing written, also where writing is not allowed.
pub(super) fn look(ws: &Workspace, args: &CreateArgs) -> Result<CreateOutput> {
    ws.tried(|ws| {
        ws.access = crate::api::Access::ReadWrite;
        ws.read_only_why = None;
        run(ws, args)
    })
}

/// Text of a document that a call left between the items it made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct LeftText {
    pub line: usize,
    /// Its first line, cut.
    pub text: String,
}

/// How many texts left out are named, and how much of each, in characters.
const LEFT_OUT: usize = 40;
const LEFT_OUT_TEXT: usize = 70;

/// The blocks of `text`, that of the Markdown file `path`, that are in no item, `made` (0-based
/// lines) being the new ones: those between the first and the last of `made`, and how many are
/// above and below. Headings and rules are the document's structure.
fn left_out(
    model: &crate::model::Model,
    path: &std::path::Path,
    text: String,
    made: &[std::ops::Range<usize>],
) -> (Vec<LeftText>, usize) {
    use crate::markdown::{BlockKind, blocks, with_entries};
    let Some(prose) = crate::edit::prose_text(model, path, text) else {
        return Default::default();
    };
    let mut lines: Vec<&str> = prose.lines().collect();
    for r in made {
        let end = r.end.min(lines.len());
        lines[r.start.min(end)..end].fill("");
    }
    let (Some(first), Some(last)) = (
        made.iter().map(|r| r.start).min(),
        made.iter().map(|r| r.end).max(),
    ) else {
        return Default::default();
    };
    let prose = lines.join("\n");
    let (mut between, mut around) = (Vec::new(), 0);
    // An entry of a list may have become an item without the others.
    for b in with_entries(&prose, &blocks(&prose)) {
        if matches!(
            b.kind,
            BlockKind::Heading(_) | BlockKind::Rule | BlockKind::FrontMatter
        ) {
            continue;
        }
        if b.lines.start < first || b.lines.start >= last {
            around += 1;
            continue;
        }
        let line = lines[b.lines.start].trim();
        let shown = crate::formats::first_line_title(line).unwrap_or_else(|| line.to_string());
        let mut text: String = shown.chars().take(LEFT_OUT_TEXT).collect();
        if text.len() < shown.len() {
            text.push('…');
        }
        between.push(LeftText {
            line: b.lines.start + 1,
            text,
        });
    }
    (between, around)
}

/// `create` with `prose`: one item, or with `items` several of one file, all in one write.
pub(super) fn run(ws: &mut Workspace, args: &CreateArgs) -> Result<CreateOutput> {
    ws.require_write("create items")?;
    let checked = args.check;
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
    let mut numbers: Vec<Option<String>> = vec![None; n];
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
        let own = number_of(&quotes[k].0, &is_key_of(p.def));
        numbers[k] = own.filter(|n| p.key().as_ref() != Some(n));
        for (f, v) in &p.fields {
            taken.push((f.clone(), v.clone()));
        }
        made[k] = Some((edit::new_id(), p, heading));
    }
    let mut keys = Vec::new();
    let mut assigned = Vec::new();
    let mut to_review = Vec::new();
    let mut long = Vec::new();
    let mut items = Vec::new();
    for (k, m) in made.into_iter().enumerate() {
        let (id, p, heading) = m.expect("prepared");
        keys.push(p.key());
        assigned.push(p.assigned.clone());
        to_review.push(p.to_review.clone());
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
                checked: false,
                findings: Vec::new(),
                key: keys[k].clone(),
                number: numbers[k].clone(),
                file: Some(rel.clone()),
                line: Some(lines[k]),
                end_line: None,
                code_below: None,
                note: None,
                place: None,
                now_under: Default::default(),
                text: None,
                assigned: assigned[k].clone(),
                no_key: None,
                to_review: to_review[k].clone().into(),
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
            // Of the file as it is once this is answered: with `check` as it was.
            let (text, at): (String, Vec<_>) = match checked {
                true => (
                    read.text.clone(),
                    spots.iter().map(|s| s.line - 1..s.end_line).collect(),
                ),
                false => {
                    let text = crate::store::read(&path)
                        .map_err(|e| crate::err!(Io, "cannot read {rel}: {e}"))?;
                    // One the scan leaves out (an ignored file) stands where it was written.
                    let at = |k: usize| match ws.graph().by_id.get(&ids[k]) {
                        Some(&i) => ws.item(i).line - 1..ws.item(i).end_line,
                        None => lines[k] - 1..lines[k],
                    };
                    (
                        String::from_utf8_lossy(&text).into_owned(),
                        (0..n).map(at).collect(),
                    )
                }
            };
            let (mut left, around) = left_out(&model, &path, text, &at);
            let left_out_more = left.len().saturating_sub(LEFT_OUT);
            left.truncate(LEFT_OUT);
            let mut created = created;
            if checked {
                looked_at(&mut created, &spots);
            }
            Ok(CreateOutput::Many(CreateManyResult {
                created,
                checked,
                left_out: left,
                left_out_more,
                around,
                findings,
            }))
        } else {
            let after = ws.findings(&refs, false, false)?;
            if checked {
                looked_at(&mut created, &spots);
            }
            let mut r = created.pop().expect("one item");
            r.findings = super::super::new_findings(&before, after);
            Ok(CreateOutput::One(Box::new(r)))
        }
    })
}

/// `created`, each made of the text at its place of `spots`, as said of items not written.
fn looked_at(created: &mut [CreateResult], spots: &[crate::edit::ProseSpot]) {
    for (c, spot) in created.iter_mut().zip(spots) {
        c.checked = true;
        c.id.clear();
        (c.line, c.end_line) = (Some(spot.line), Some(spot.end_line));
        // Its command names the item by its id.
        c.no_key = None;
    }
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

    fn proposals(
        text: &str,
        blocks: &[crate::markdown::Block],
        required: &[String],
        split: Split,
    ) -> Vec<Proposal> {
        let rows = Look::new(text, blocks, required, &|_| false).rows(split);
        items(&rows).cloned().collect()
    }

    fn splits(
        text: &str,
        blocks: &[crate::markdown::Block],
        required: &[String],
    ) -> Vec<(Split, usize)> {
        Look::new(text, blocks, required, &|_| false).splits()
    }

    fn default_split(
        text: &str,
        blocks: &[crate::markdown::Block],
        required: &[String],
        offered: &[(Split, usize)],
    ) -> Split {
        Look::new(text, blocks, required, &|_| false).first(offered)
    }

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
        assert_eq!(
            offered,
            [
                (Split::Sections, 4),
                (Split::Paragraphs, 4),
                (Split::Every, 8)
            ]
        );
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
        assert_eq!(
            offered,
            [(Split::One, 1), (Split::Paragraphs, 1), (Split::Every, 2)]
        );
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
            [
                (Split::One, 1),
                (Split::Paragraphs, 1),
                (Split::Entries, 2),
                (Split::Every, 2)
            ]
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
        assert_eq!(
            splits(DOC, list, &must),
            [(Split::One, 1), (Split::Every, 2)]
        );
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

    /// <tyr-item id="1e51aa89-1d15-4c39-8b54-3a3519f591b0" type="unittest">
    /// What the plan of a document says is what stands in the file once its items are written, for
    /// every way to split it: each item holds the lines of its rows byte for byte and nothing
    /// else, what is left out is in none, and turned back into text the file is as it was. With
    /// front matter, a BOM, CRLF, two spaces at a line's end, nested lists, a table, code, a
    /// quote, a comment and a footnote.
    /// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_plan_is_what_is_written() {
        const DOC: &str = concat!(
            "---\ntitle: Old\n---\n\n",
            "# Lamp\n\n",
            "R-5 The user can set the level.[^1]  \nTwo spaces above.\n\n",
            "R-6 The lamp shall light:\n\n",
            "- red\n  - dark\n- R-9 It shall blink\n\n",
            "| a | b |\n|---|---|\n| R-7 | shall |\n\n",
            "```c\nR-8 It();\n\n\n```\n\n",
            "> R-10 A quote\n\n",
            "<!-- R-11 It shall\n\n-->\n\n",
            "***\n\n",
            "[^1]: It shall be a note.\n\n",
            "## Horn\n\n",
            "R-12 The horn is loud.",
        );
        for (style, doc) in [
            ("", DOC.to_string()),
            ("", format!("\u{feff}{}", DOC.replace('\n', "\r\n"))),
            (
                "files:\n  - {name: markdown, tags: hidden}\n",
                DOC.replace('\n', "\r\n"),
            ),
        ] {
            let (d, ws) = project(&format!("{style}{MODEL}"), &doc);
            let def = ws.project().model.items[0].clone();
            let doc_of = |ws: &Workspace| {
                let args = crate::api::document::DocArgs {
                    file: Some("spec.md".into()),
                    ..Default::default()
                };
                crate::api::document::run_doc(ws, &args).unwrap()
            };
            let part = doc_of(&ws).parts.remove(0);
            let (text, at) = (part.text.unwrap(), part.line);
            let blocks: Vec<_> = (crate::markdown::blocks(&text).into_iter())
                .filter(|b| b.kind != crate::markdown::BlockKind::FrontMatter)
                .collect();
            let lines: Vec<&str> = text.lines().collect();
            let look = Look::new(&text, &blocks, &def.required_words, &is_key_of(&def));
            let offered = look.splits();
            assert!(offered.len() >= 4, "{offered:?}");
            for (split, _) in offered {
                let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
                let rows = look.rows(split);
                let made: Vec<String> = (plan::items(&rows))
                    .map(|p| lines[p.lines.clone()].join("\n"))
                    .collect();
                let list: Vec<serde_json::Value> = (plan::items(&rows).zip(&made).enumerate())
                    .map(|(k, (p, t))| {
                        let fields = serde_json::json!({"key": format!("R-{}", 100 + k), "status": "draft"});
                        serde_json::json!({"prose": t, "line": at + p.lines.start, "fields": fields})
                    })
                    .collect();
                let look =
                    make(&mut ws, serde_json::json!({"items": list, "check": true})).unwrap();
                assert_eq!(read(&d), doc);
                let CreateOutput::Many(m) =
                    make(&mut ws, serde_json::json!({"items": list})).unwrap()
                else {
                    panic!()
                };
                // The look names the same items, and the same text left out.
                let CreateOutput::Many(look) = look else {
                    panic!()
                };
                let keys = |m: &CreateManyResult| -> Vec<_> {
                    m.created
                        .iter()
                        .map(|c| (c.key.clone(), c.number.clone()))
                        .collect()
                };
                assert_eq!(keys(&look), keys(&m));
                let words = |m: &CreateManyResult| -> Vec<String> {
                    m.left_out.iter().map(|l| l.text.clone()).collect()
                };
                assert_eq!((words(&look), look.around), (words(&m), m.around));
                let nl = if doc.contains('\r') { "\r\n" } else { "\n" };
                let now = read(&d);
                for (c, t) in m.created.iter().zip(&made) {
                    let own = now.split(&c.id).nth(1).unwrap();
                    let own = own.split("</tyr-item>").next().unwrap();
                    assert!(
                        own.contains(&t.replace('\n', nl)),
                        "{split:?}: {t:?} in {own}"
                    );
                }
                for l in &m.left_out {
                    let line = now.lines().nth(l.line - 1).unwrap();
                    let word = l.text.split_whitespace().next().unwrap();
                    assert!(line.contains(word), "{split:?}: {l:?}, not {line:?}");
                }
                for c in &m.created {
                    let path = d.path().join("spec.md");
                    crate::edit::unwrap_item(&ws.project().model, &path, &c.id).unwrap();
                }
                assert_eq!(read(&d), doc, "{split:?}");
            }
        }
    }

    /// <tyr-item id="15350a45-7a39-4db5-abff-69b7449f798b" type="unittest">
    /// `create` with `prose` and `check` writes no byte and gives no id, on a read-only project
    /// too, and is refused as the write is; so is `check` without `prose`, with `like` or in one
    /// of `items`. With `items` the answer names what stands between them and is in none, an
    /// entry of a list whose others became items too, headings and rules left out, the first 40
    /// of many, and counts what is above and below; an item whose key is not the number of its text says so.
    /// <tyr-link type="verifies" target="a690e053-74bf-4709-b994-1f1336eeb492"></tyr-link>
    /// <tyr-link type="verifies" target="85129867-158a-4aea-bc1b-c33b0e23f19a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_look_writes_nothing_and_names_what_is_left() {
        let doc = concat!(
            "Before.\n\n",
            "R-5 It can.\n\n",
            "## Next\n\n",
            "In between.\n\n---\n\n",
            "- one\n- two\n- three\n\n",
            "R-7 It shall.\n\n",
            "After.\n\nThe end.\n",
        );
        let (d, ws) = project(MODEL, doc);
        let item = |prose: &str, key: &str| serde_json::json!({"prose": prose, "fields": {"key": key, "status": "draft"}});
        let three = serde_json::json!([
            item("R-7 It shall.", "R-7"),
            item("R-5 It can.", "R-#"),
            item("- two", "R-9"),
        ]);
        let mut ro = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let out = make(&mut ro, serde_json::json!({"items": three, "check": true})).unwrap();
        let CreateOutput::Many(m) = out else { panic!() };
        assert_eq!(read(&d), doc);
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
        let left = |m: &CreateManyResult| -> Vec<(usize, String)> {
            m.left_out
                .iter()
                .map(|l| (l.line, l.text.clone()))
                .collect()
        };
        assert_eq!(
            left(&m),
            [
                (7, "In between.".to_string()),
                (11, "one".into()),
                (13, "three".into())
            ]
        );
        assert_eq!((m.left_out_more, m.around, m.checked), (0, 3, true));
        let c = &m.created[1];
        assert_eq!(
            (c.key.as_deref(), c.number.as_deref(), c.line, c.id.as_str()),
            (Some("R-1"), Some("R-5"), Some(3), "")
        );
        assert!(c.checked && m.created[0].number.is_none());
        let json = serde_json::to_value(c).unwrap();
        assert!(
            json.get("id").is_none() && json.get("no_key").is_none(),
            "{json}"
        );

        // Refused as the write is, and where nothing is looked at.
        let mut ws = ws;
        let bad = |ws: &mut Workspace, v: serde_json::Value| make(ws, v).unwrap_err().message;
        let taken = serde_json::json!({"items": [item("- one", "R-9"), item("- two", "R-9")]});
        let mut look = taken.clone();
        look["check"] = true.into();
        assert_eq!(bad(&mut ws, look), bad(&mut ws, taken));
        let mut inner = item("- one", "R-9");
        inner["check"] = true.into();
        for v in [
            serde_json::json!({"items": [inner]}),
            serde_json::json!({"title": "x", "check": true}),
            serde_json::json!({"items": [{"title": "x"}], "check": true}),
            serde_json::json!({"like": "R-9", "prose": "x", "check": true}),
        ] {
            assert!(bad(&mut ws, v).starts_with("`check` "));
        }
        assert_eq!(read(&d), doc);

        // Written, the same is said, on the lines of the file as it is now.
        let CreateOutput::Many(m) = make(&mut ws, serde_json::json!({"items": three})).unwrap()
        else {
            panic!()
        };
        let now = read(&d);
        for (line, text) in left(&m) {
            assert!(
                now.lines().nth(line - 1).unwrap().contains(&text),
                "{line} {text}"
            );
        }
        assert_eq!((m.left_out.len(), m.around, m.checked), (3, 3, false));
        let CreateOutput::One(r) = make(&mut ws, item("After.", "R-20")).unwrap() else {
            panic!()
        };
        assert!(r.number.is_none() && !r.id.is_empty());

        // In a file that the scan leaves out: written all the same, and the answer says it.
        let ignored = "items: [{name: req, fields: [{name: key, type: string, unique: true}]}]\n";
        let (d, _) = project(ignored, doc);
        std::fs::write(d.path().join(".gitignore"), "spec.md\n").unwrap();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let two = serde_json::json!({"items": [
            {"prose": "R-5 It can."}, {"prose": "R-7 It shall."}
        ]});
        let CreateOutput::Many(m) = make(&mut ws, two).unwrap() else {
            panic!()
        };
        assert_eq!((m.created.len(), m.left_out.len(), m.around), (2, 4, 3));
        assert_eq!(read(&d).matches("<tyr-item ").count(), 2);

        // Many: the first ones, each cut.
        let long = format!("{} end.\n\n", "word ".repeat(40)).repeat(60);
        let (_d, mut ws) = project(MODEL, &format!("First.\n\n{long}Last.\n"));
        let two = serde_json::json!({"items": [item("First.", "R-1"), item("Last.", "R-2")]});
        let CreateOutput::Many(m) = make(&mut ws, two).unwrap() else {
            panic!()
        };
        assert_eq!((m.left_out.len(), m.left_out_more), (40, 20));
        assert!(m.left_out.iter().all(|l| l.text.chars().count() == 71));
    }
}
