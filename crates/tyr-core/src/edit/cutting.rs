//! Taking a piece out of an item's text where it stands, for `create --like --prose`
//! (ADR 0064): the lines and spaces around it closed up, every other byte kept.

use super::*;

/// The text of `raw` as the item is read ([`RawItem::data`]), and for each byte of it where it
/// stands in the file: [`crate::formats::clean_block`] with the places kept.
fn read_with_places(doc: &Doc, raw: &RawItem) -> Result<(String, Vec<usize>)> {
    let Some(close) = &raw.close else {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    };
    let data = doc.format.views(&doc.text).data;
    let mut nodes: Vec<Range<usize>> = (raw.links.iter().map(|l| l.span.clone()))
        .chain(raw.fields.iter().map(|f| f.span.clone()))
        .collect();
    nodes.sort_by_key(|r| r.start);
    // The lines of the body, each byte with its place, the nodes left out.
    let mut lines: Vec<Vec<(u8, usize)>> = vec![Vec::new()];
    let mut at = raw.open.end;
    nodes.push(close.start..close.start);
    for node in nodes {
        for k in at..node.start.max(at) {
            match data.as_bytes()[k] {
                b'\n' => lines.push(Vec::new()),
                b => lines.last_mut().expect("a line").push((b, k)),
            }
        }
        at = at.max(node.end);
    }
    let space = |b: u8| matches!(b, b' ' | b'\t');
    for l in &mut lines {
        while l.last().is_some_and(|(b, _)| space(*b) || *b == b'\r') {
            l.pop();
        }
    }
    let lead = |l: &Vec<(u8, usize)>| l.iter().take_while(|(b, _)| space(*b)).count();
    let text = |l: &[(u8, usize)]| String::from_utf8(l.iter().map(|(b, _)| *b).collect());
    let blank = |l: &[(u8, usize)]| text(l).is_ok_and(|t| t.trim().is_empty());
    let indent = (lines.iter().filter(|l| !blank(l)).map(lead).min()).unwrap_or(0);
    let (mut out, mut places) = (Vec::new(), Vec::new());
    let mut gap = false;
    for l in &lines {
        let l = l.get(indent..).unwrap_or_default();
        if l.is_empty() || blank(l) {
            gap = !out.is_empty();
            continue;
        }
        if !out.is_empty() {
            for _ in 0..1 + usize::from(gap) {
                out.push(b'\n');
                places.push(l[0].1);
            }
        }
        gap = false;
        out.extend(l.iter().map(|(b, _)| *b));
        places.extend(l.iter().map(|(_, k)| *k));
    }
    let out = String::from_utf8(out).unwrap_or_default();
    if out != raw.data {
        bail!(
            Internal,
            "internal error: the text of the item is not found where it stands in {}",
            doc.path.display()
        );
    }
    Ok((out, places))
}

/// Take `pieces`, ranges of the text `data` of item `id` as it was read, in order, out of its
/// file, in one write. Whole lines go with one of the blank lines around them; within a paragraph
/// the rest is joined by a space. With `true` beside it a piece starts right after a list marker
/// that stays. Refused where a tag of the item stands inside a piece, and where the file holds
/// another text by now; `dry` only looks. The result is read again before it is written: what is
/// left is the text less the pieces, and every tag and other item is as it was.
pub(crate) fn cut_text(
    model: &Model,
    path: &Path,
    id: &str,
    data: &str,
    pieces: &[(Range<usize>, bool)],
    dry: bool,
) -> Result<()> {
    let first = Doc::load(model, path)?;
    let (text, _) = read_with_places(&first, first.editable(id)?)?;
    if text != data {
        bail!(
            Conflict,
            "the text of {} has changed since it was read; read it again",
            crate::scan::short_id(id)
        );
    }
    // From the last one on: what stands before a piece is still where it was.
    let mut now: Option<Doc> = None;
    for (piece, marker) in pieces.iter().rev() {
        let doc = now.as_ref().unwrap_or(&first);
        now = Some(without(model, doc, id, piece.clone(), *marker)?);
    }
    match now.filter(|_| !dry) {
        None => Ok(()),
        Some(now) => {
            let text = now.text.clone();
            first.save_checked(&text, model, now)
        }
    }
}

/// `doc` with `piece` of the text of item `id` taken out, read again ([`cut_text`]).
fn without(model: &Model, doc: &Doc, id: &str, piece: Range<usize>, marker: bool) -> Result<Doc> {
    let raw = doc.editable(id)?;
    let (text, at) = read_with_places(doc, raw)?;
    let close = raw.close.as_ref().map_or(doc.text.len(), |c| c.start);
    let line_from = text[..piece.start].rfind('\n').map_or(0, |p| p + 1);
    let line_to = (text[piece.end..].find('\n')).map_or(text.len(), |p| piece.end + p);
    let before = &text[line_from..piece.start];
    let after = &text[piece.end..line_to];
    let (start, end) = (at[piece.start], at[piece.end - 1] + 1);
    // Where the text beside it on its lines ends and goes on.
    let kept_to = (!before.trim().is_empty() && !marker)
        .then(|| at[line_from + before.trim_end().len() - 1] + 1);
    let goes_on = piece.end + after.len() - after.trim_start().len();
    // The end of a sentence stands at its last word.
    let closes = (after.trim_start_matches(['.', ',', ';', ':', '!', '?', ')', ']']))
        .chars()
        .next();
    let ends = after.starts_with(['.', ',', ';', ':', '!', '?', ')', ']'])
        && closes.is_none_or(char::is_whitespace);
    let space =
        !ends && (before.ends_with(char::is_whitespace) || after.starts_with(char::is_whitespace));
    let breaks = text[piece.clone()].contains("\n\n");
    let read = doc.format.views(&doc.text).data;
    let blank_line = |ls: usize| {
        let line = doc.text[ls..doc.line_end(ls)].trim();
        // Text such as `$$` is in the data view, a comment's marker is not.
        read[ls..doc.line_end(ls)].trim().is_empty()
            && !line.contains(char::is_alphanumeric)
            && line.len() <= 3
            && !["`", "<", ">", "/*", "*/"].iter().any(|m| line.contains(m))
    };
    let next_line = |ls: usize| (doc.line_end(ls) + 1).min(doc.text.len());

    let (range, put) = match (kept_to, after.trim().is_empty()) {
        // Whole lines, or the end of a line whose start is a marker or a comment's opening.
        (None, true) if marker => {
            // The next line of the paragraph moves up to the marker.
            let next = piece.end + text[piece.end..].len() - text[piece.end..].trim_start().len();
            match next < text.len() {
                true => (start..at[next], String::new()),
                false => (start..end, String::new()),
            }
        }
        (None, true) => {
            let ls = doc.text[..start].rfind('\n').map_or(0, |p| p + 1);
            let le = doc.line_end(end);
            let alone = doc.scan_view[ls..start].trim().is_empty()
                && doc.scan_view[end..le].trim().is_empty()
                && !doc.text[ls..start].contains(['<', '`'])
                && !doc.text[end..le].contains(['<', '`'])
                && doc.whole_lines(&(start..end));
            if !alone {
                (start..end, String::new())
            } else {
                let mut to = next_line(end);
                let above =
                    ls > 0 && blank_line(doc.text[..ls - 1].rfind('\n').map_or(0, |p| p + 1));
                if above || text[..piece.start].trim().is_empty() {
                    while to < close && doc.line_end(to) < close && blank_line(to) {
                        to = next_line(to);
                    }
                }
                (ls..to, String::new())
            }
        }
        (None, false) => (start..at[goes_on], String::new()),
        (Some(from), true) => {
            let rest = &doc.text[end..doc.line_end(end)];
            let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            (from..end + spaces, String::new())
        }
        // The rest of a paragraph's sentence, or of the paragraph after the piece's own break.
        (Some(from), false) if breaks => {
            let ls = doc.text[..at[goes_on]].rfind('\n').map_or(0, |p| p + 1);
            let first = piece.end - text[line_from..piece.end].len() + {
                let line = &text[text[..piece.end].rfind('\n').map_or(0, |p| p + 1)..];
                line.len() - line.trim_start().len()
                    + (text[..piece.end].rfind('\n').map_or(0, |p| p + 1) - line_from)
            };
            let mut blank = next_line(start);
            while blank < ls && !blank_line(blank) {
                blank = next_line(blank);
            }
            let put = [
                doc.nl,
                &doc.text[blank..next_line(blank)],
                &doc.text[ls..at[first]],
            ];
            (from..at[goes_on], put.concat())
        }
        (Some(from), false) => (from..at[goes_on], if space { " " } else { "" }.to_string()),
    };
    if (raw.tag_spans().iter()).any(|t| t.start < range.end && range.start < t.end) {
        bail!(
            InvalidInput,
            "tags stand between the parts of that text; take the part before or after them"
        );
    }
    let mut out = doc.text.clone();
    out.replace_range(range, &put);
    let check = Doc::from_text(model, &doc.path, out)?;
    refuse_new_unknown_tags(Some(doc), &check)?;
    let solid = |t: &str| -> String { t.chars().filter(|c| !c.is_whitespace()).collect() };
    let left = solid(&text[..piece.start]) + &solid(&text[piece.end..]);
    if !fields::only_text_changed(doc, &check, id)? || solid(&check.item(id)?.data) != left {
        bail!(
            InvalidInput,
            "without that text the rest of the item would read otherwise; take a whole paragraph"
        );
    }
    Ok(check)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "files:\n  - {name: markdown, tags: hidden}\n  - {name: rust, syntax: rust}\n  - {name: c, syntax: c, extensions: [c]}\n  - {name: py, syntax: python, extensions: [py]}\nitems:\n  - name: t\n    fields: [{name: why, type: string}]\n";
    const ID: &str = "11111111-0000-4000-8000-0000000000aa";

    /// `text` as file `name`, with the item's `piece` cut out, or the refusal.
    fn cut(name: &str, text: &str, piece: &str) -> Result<String> {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let path = d.path().join(name);
        std::fs::write(&path, text).unwrap();
        let doc = Doc::load(&model, &path)?;
        let data = doc.item(ID)?.data.clone();
        let at = data.find(piece).expect(piece);
        let r = cut_text(
            &model,
            &path,
            ID,
            &data,
            &[(at..at + piece.len(), false)],
            false,
        );
        let now = std::fs::read_to_string(&path).unwrap();
        if r.is_err() {
            assert_eq!(now, text);
        }
        r.map(|()| now)
    }

    /// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d13" type="unittest">
    /// A piece goes with its own lines and one of the blank ones around it, or within a line with
    /// one space, in Markdown, in `///`, `//`, `#` and `/* */` comments, with
    /// both line ends; the comment markers, tags, code and every other byte stay.
    /// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_piece_goes_with_its_lines() {
        let open = format!("<tyr-item id=\"{ID}\" type=\"t\">");
        let end = "</tyr-item>";
        let md = format!(
            "Intro.\n\n{open}\n\n### T\n\nA b.\nC d. E\nf.\n\n- G\n- H\n\nI.\n\n{end}\n\nOutro.\n"
        );
        let rs = format!(
            "fn a() {{}}\n\n/// {open}\n/// T.\n///\n/// A b. C\n/// d. E.\n///\n/// F.\n/// {end}\nfn b() {{}}\n"
        );
        let c = format!("/** {open}\n *  T.\n *\n *  A b.\n *\n *  C d. */\n/* {end} */\nint b;\n");
        let hash = format!("# {open}\n# T.\n# A b.\n# {end}\nx = 1\n");
        for (name, text, piece, from, to) in [
            ("a.md", &md, "A b.\nC d. E\nf.", "A b.\nC d. E\nf.\n\n", ""),
            ("a.md", &md, "C d.", "C d. E", "E"),
            ("a.md", &md, "E\nf.", "C d. E\nf.\n", "C d.\n"),
            ("a.md", &md, "- G\n- H", "- G\n- H\n\n", ""),
            ("a.md", &md, "- G", "- G\n", ""),
            ("a.md", &md, "I.", "I.\n\n", ""),
            ("a.rs", &rs, "F.", "/// F.\n", ""),
            (
                "a.rs",
                &rs,
                "A b. C\nd. E.",
                "/// A b. C\n/// d. E.\n///\n",
                "",
            ),
            ("a.rs", &rs, "C\nd.", "C\n/// d. E.", "E."),
            ("a.py", &hash, "A b.", "# A b.\n", ""),
            ("a.c", &c, "A b.", " *  A b.\n *\n", ""),
        ] {
            assert!(text.contains(from), "{from:?}");
            for crlf in [false, true] {
                let nl = |t: &str| {
                    if crlf {
                        t.replace('\n', "\r\n")
                    } else {
                        t.into()
                    }
                };
                let now = cut(name, &nl(text), piece).unwrap_or_else(|e| panic!("{piece:?}: {e}"));
                assert_eq!(now, nl(&text.replacen(from, to, 1)), "{piece:?} of {name}");
            }
        }
        // A formula or rule below is no blank line.
        for below in ["$$\nx = 1\n$$", "***"] {
            let text = format!("{open}\n\nOne.\n\nTwo.\n\n{below}\n\n{end}\n");
            let now = cut("a.md", &text, "Two.").unwrap();
            assert_eq!(now, text.replacen("Two.\n\n", "", 1));
        }
        // The text of a comment's last line goes, and its end stays.
        let now = cut("a.c", &c, "C d.").unwrap();
        assert!(now.contains("*/\n/* </tyr-item> */\nint b;\n"), "{now}");
        assert!(!now.contains("C d."), "{now}");
        // A tag between its parts.
        let field = "<tyr-field name=\"why\">x</tyr-field>";
        let between = format!("{open}\n\nT.\n\nA.\n\n{field}\n\nB.\n\nC.\n\n{end}\n");
        let e = cut("a.md", &between, "A.\n\nB.").unwrap_err().to_string();
        assert!(e.contains("tags stand between"), "{e}");
        let now = cut("a.md", &between, "B.").unwrap();
        assert_eq!(now, between.replacen("B.\n\n", "", 1));
    }

    /// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d14" type="unittest">
    /// Each block and sentence of every item of the examples goes alone: what is left reads as the
    /// text without it, the rest of the file is as it was around one place, and no blank
    /// lines gather there.
    /// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_block_of_the_examples_goes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut done = 0;
        for name in ["brake", "tractor", "markdown", "wiper-vehicle"] {
            let ws = crate::api::Workspace::open(&root.join(name), crate::api::Access::ReadOnly)
                .unwrap();
            let model = &ws.project().model;
            for it in &ws.project().items {
                let text = std::fs::read_to_string(&it.path).unwrap();
                let blocks = crate::markdown::blocks(&it.data);
                let lines: Vec<&str> = it.data.split('\n').collect();
                for b in crate::markdown::with_entries(&it.data, &blocks) {
                    let start: usize = lines[..b.lines.start].iter().map(|l| l.len() + 1).sum();
                    let block = lines[b.lines.clone()].join("\n");
                    let mut pieces = Vec::new();
                    pieces.push(start..start + block.len());
                    if let Some(k) = block.find(". ") {
                        pieces.push(start..start + k + 1);
                        pieces.push(start + k + 2..start + block.len());
                    }
                    for piece in pieces.into_iter().filter(|p| p.len() < it.data.len()) {
                        let (done_one, files) = crate::edit::in_memory(|| {
                            cut_text(
                                model,
                                &it.path,
                                &it.id,
                                &it.data,
                                &[(piece.clone(), false)],
                                false,
                            )?;
                            Doc::load(model, &it.path)
                        });
                        drop(files);
                        let what = &it.data[piece.clone()];
                        let now = match done_one {
                            Ok(doc) => doc,
                            // A half of a reference: `find` refuses it before.
                            Err(e) if e.kind == crate::ErrorKind::InvalidInput => continue,
                            Err(e) => panic!("{what:?} of {}: {e}", it.id),
                        };
                        let left = it.data[..piece.start].to_string() + &it.data[piece.end..];
                        let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
                        assert_eq!(
                            words(&now.item(&it.id).unwrap().data),
                            words(&left),
                            "{what:?}"
                        );
                        let same = |a: &mut dyn Iterator<Item = (u8, u8)>| {
                            a.take_while(|(x, y)| x == y).count()
                        };
                        let (a, b) = (text.as_bytes(), now.text.as_bytes());
                        let head = same(&mut a.iter().copied().zip(b.iter().copied()));
                        let tail = same(&mut a.iter().rev().copied().zip(b.iter().rev().copied()));
                        assert!(head + tail + 1 >= b.len(), "{what:?}: {}", now.text);
                        let gaps = |t: &str| t.matches("\n\n\n").count();
                        assert!(gaps(&now.text) <= gaps(&text), "{what:?}: {}", now.text);
                        done += 1;
                    }
                }
            }
        }
        assert!(done > 100, "{done}");
    }
}
