//! Chapters of a Markdown document: a heading with everything below it, up to the next
//! heading of the same or a higher level (ADR 0053). A move is planned in memory
//! ([`plan_chapter`]), so that a front end can show it and a refusal writes nothing, and
//! then written to both files or to none ([`ChapterPlan::write`]).

use super::moving::{
    blank, in_own_blocks, overlaps, ready_beside, shares_lines, with_line_endings,
};
use super::*;
use crate::lock::cut_off::{self, Planned};
use crate::parse::RawItem as Raw;

/// On which side of a heading text goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    /// After its whole chapter.
    After,
    /// The last subchapter of it.
    Under,
}

/// Where text goes in a document, beside a heading or an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionTo {
    /// Before or after the item with this id.
    Item { id: String, after: bool },
    /// Before this heading, after its whole chapter or as its last subchapter.
    Heading {
        text: String,
        side: Side,
        /// Of several that read the same, the first on or after this line.
        line: Option<usize>,
    },
    /// At the end of the file.
    End,
}

/// The heading `want` (its text, or its whole line with `#`s) among those of `heads` outside
/// items that `takes` takes: its index. `line` takes the first one on or after it. A heading
/// may be named with its own line instead (`Tests:38`, [`with_line`]).
fn find_head(
    model: &Model,
    path: &Path,
    heads: &[Head],
    want: &str,
    line: Option<usize>,
    takes: impl Fn(usize) -> bool,
) -> Result<usize> {
    let want = want.trim();
    let found: Vec<usize> = (0..heads.len())
        .filter(|&k| heads[k].item.is_none() && takes(k))
        .filter(|&k| heads[k].text == want || heads[k].whole == want)
        .collect();
    let rel = || model.rel_path(path);
    match (found.as_slice(), line) {
        (many @ [.., last], Some(n)) => match many.iter().find(|&&k| heads[k].line >= n) {
            Some(&one) => Ok(one),
            None => bail!(
                NotFound,
                "no heading '{want}' on or after line {n} of {}; the last one is on line {}",
                rel(),
                heads[*last].line
            ),
        },
        ([one], None) => Ok(*one),
        ([], _) if with_line(want).is_some() => {
            let (text, n) = with_line(want).expect("has one");
            let named = |k: &usize| heads[*k].text == text || heads[*k].whole == text;
            let own = (0..heads.len()).filter(|&k| heads[k].item.is_none() && takes(k));
            let equal: Vec<usize> = own.filter(named).collect();
            (equal.iter().copied().find(|&k| heads[k].line == n))
                .ok_or_else(|| not_on_line(&rel(), text, n, equal.iter().map(|&k| heads[k].line)))
        }
        ([], _) => bail!(
            NotFound,
            "{}",
            crate::hint!(
                "no heading '{want}' outside items in {} (`tyr doc {} --outline` lists them)",
                rel(),
                crate::api::name_word(&rel())
            )
        ),
        (many, None) => {
            let lines: Vec<String> = many.iter().map(|&k| heads[k].line.to_string()).collect();
            bail!(
                Ambiguous,
                "{} headings read '{want}' in {}, on lines {}; say which with `--line`, such as {}",
                many.len(),
                rel(),
                lines.join(", "),
                heads[many[1]].line
            )
        }
    }
}

/// The hash of a chapter's text, for `expected`: with LF line breaks, the blank lines around it
/// left out, so that what stands next to it does not count.
fn chapter_hash(text: &str) -> String {
    crate::scan::text_hash(text.replace("\r\n", "\n").trim())
}

/// The headings of the Markdown document at `path` that a move can name: line, level, text and
/// the hash of its chapter as it is ([`ChapterPlan::hash`]).
pub(crate) fn chapter_hashes(
    model: &Model,
    path: &Path,
) -> Result<Vec<(usize, usize, String, String)>> {
    let doc = Doc::load(model, path)?;
    let heads = heads(&doc);
    Ok((heads.iter().enumerate())
        .filter(|(_, h)| h.item.is_none())
        .map(|(k, h)| {
            let span = chapter_span(&doc, &heads, k).0;
            (
                h.line,
                h.level,
                h.text.clone(),
                chapter_hash(&doc.text[span]),
            )
        })
        .collect())
}

/// The blank lines that end `text`, after the line break of its last line.
fn end_blank(text: &str) -> &str {
    let rest = &text[text.trim_end().len()..];
    match rest.find('\n') {
        Some(n) if !blank(text) => &rest[n + 1..],
        _ => "",
    }
}

/// Where the line of `h` starts in `doc`; a byte order mark is the file's.
fn starts(doc: &Doc, h: &Head) -> usize {
    let bom = doc.text.len() - doc.text.trim_start_matches('\u{feff}').len();
    h.at.max(bom)
}

/// The chapter of the heading `k` of `heads` in `doc`: from its line to the next heading of
/// the same or a higher level, or to the start of the item whose title (its first heading) is
/// such a heading; with that item's start.
fn chapter_span(doc: &Doc, heads: &[Head], k: usize) -> (Range<usize>, Option<usize>) {
    let start = starts(doc, &heads[k]);
    let next = (heads[k + 1..].iter())
        .filter(|h| h.level <= heads[k].level)
        .find(|h| h.item.unwrap_or(h.at) > heads[k].at);
    match next {
        Some(h) => (start..h.item.unwrap_or(h.at), h.item),
        None => (start..doc.text.len(), None),
    }
}

/// The chapter of `heading` in a Markdown document (`find_head`, `chapter_span`), from the
/// start of the file when it is on the first line.
pub(super) fn section_span(
    model: &Model,
    doc: &Doc,
    heading: &str,
    line: Option<usize>,
) -> Result<Range<usize>> {
    let heads = heads(doc);
    let k = find_head(model, &doc.path, &heads, heading, line, |_| true)?;
    let (span, _) = chapter_span(doc, &heads, k);
    Ok(heads[k].at..span.end)
}

/// What to say of `text` added under `heading` of the document `was` when a heading in it
/// ends that chapter ([`crate::markdown::ends_chapter`]).
pub(crate) fn said_of_ended(
    model: &Model,
    path: &Path,
    was: &str,
    (heading, line): (&str, Option<usize>),
    text: &str,
) -> Result<Option<String>> {
    // The deepest level: without a heading at all, the document is not read again.
    if crate::markdown::ends_chapter(text, 6).is_none() {
        return Ok(None);
    }
    let doc = Doc::from_text(model, path, was.to_string())?;
    let heads = heads(&doc);
    let under = &heads[find_head(model, path, &heads, heading, line, |_| true)?];
    Ok(
        crate::markdown::ends_chapter(text, under.level).map(|(level, t)| {
            format!(
                "warning: the added heading '{t}' is at level {level} and ends the chapter {}: \
                 neither it nor what follows it is under {0} now; give it more #",
                under.text
            )
        }),
    )
}

/// `e`, of a heading to go next to that stands several times, when `line` already says
/// which chapter moves and cannot say this too.
fn line_is_taken(line: Option<usize>, heading: &str, e: crate::Error) -> crate::Error {
    let named = |h: &str, m: &str| {
        let n = m.rsplit_once(' ').map_or("", |(_, n)| n);
        format!("{}:{n}", h.trim())
    };
    match e.message.split_once("; say which") {
        Some((several, _)) if line.is_some() => err!(
            Ambiguous,
            "{several}; say which by its line, such as `{}`",
            named(heading, &e.message)
        ),
        _ => e,
    }
}

/// `doc` with the item that ends the chapter of heading `k` in tag blocks of its own, where
/// it shares one with the chapter's last item. The headings stay the same, in number and
/// order.
fn end_apart(model: &Model, doc: Doc, k: usize) -> Result<Doc> {
    let Some(start) = chapter_span(&doc, &heads(&doc), k).1 else {
        return Ok(doc);
    };
    let ends = |raw: &&Raw| doc.item_span(raw).start == start;
    // Of the items of one block, the one whose title ends the chapter.
    let shared = (doc.parsed.raw.iter())
        .zip(&doc.parsed.items)
        .filter(|(raw, _)| ends(raw))
        .last();
    let Some((raw, it)) = shared.filter(|(raw, _)| overlaps(&doc, raw)) else {
        return Ok(doc);
    };
    if it.raw_id.is_none() {
        bail!(
            NotAllowed,
            "the item on line {} of {} shares a tag block with the one above it; `tyr check \
             --fix` gives it an id first",
            doc.text[..raw.open.start].matches('\n').count() + 1,
            model.rel_path(&doc.path)
        );
    }
    let id = it.id.clone();
    match in_own_blocks(model, &doc, &id)? {
        Some((apart, _)) if !overlaps(&apart, apart.item(&id)?) => Ok(apart),
        _ => Err(shares_lines(model, &doc, &id)),
    }
}

/// A chapter's move as it would be written: nothing is yet.
#[derive(Debug, Clone)]
pub struct ChapterPlan {
    pub from: PathBuf,
    pub to: PathBuf,
    /// The text of `from` and of `to` as they are; `None` for a file not there.
    pub was_from: String,
    pub was_to: Option<String>,
    /// Their text after the move; `None` for a file left empty, which is removed. In one
    /// file both are the same.
    pub now_from: Option<String>,
    pub now_to: String,
    /// The heading's text.
    pub heading: String,
    /// Its line in `from` as it is, and in `to` after the move.
    pub was_line: usize,
    pub line: usize,
    /// How many lines it has.
    pub lines: usize,
    /// The hash of its text ([`chapter_hash`]).
    pub hash: String,
    /// Its level now, and before.
    pub level: usize,
    pub was_level: usize,
    /// The names of the items below it that stand under it from then on (beside an item).
    pub takes: Vec<String>,
}

impl ChapterPlan {
    /// Whether the chapter stands there already: nothing to write.
    pub fn unchanged(&self) -> bool {
        self.from == self.to && self.was_from == self.now_to
    }

    /// Write both files, or neither: where one cannot be written, the other is put back.
    pub fn write(&self, model: &Model) -> Result<()> {
        if self.unchanged() {
            return Ok(());
        }
        together(|| self.write_both(model).map_err(|e| nothing_changed("", e)))
    }

    fn write_both(&self, model: &Model) -> Result<()> {
        let was_to = Was::of(self.was_to.as_deref());
        if self.from != self.to {
            cut_off::planned(
                &model.root,
                [
                    Planned {
                        path: &self.to,
                        was: was_to.bytes(),
                        now: Some(Some(self.now_to.as_bytes())),
                        source: false,
                    },
                    Planned {
                        path: &self.from,
                        was: Some(self.was_from.as_bytes()),
                        now: Some(self.now_from.as_ref().map(|t| t.as_bytes())),
                        source: true,
                    },
                ],
            );
        }
        self.save(model, &self.to, was_to, &self.now_to)?;
        if self.from != self.to {
            let was_from = self.was_from.as_bytes();
            match &self.now_from {
                Some(text) => self.save(model, &self.from, Was::Text(was_from), text)?,
                None => remove_file(model, &self.from, was_from)?,
            }
        }
        Ok(())
    }

    fn save(&self, model: &Model, path: &Path, was: Was, text: &str) -> Result<()> {
        write_checked(
            model,
            path,
            was,
            text,
            Doc::from_text(model, path, text.to_string())?,
        )
    }
}

/// The ids of the items of `doc`, sorted.
fn ids(doc: &Doc) -> Vec<String> {
    let all = doc.parsed.items.iter().filter_map(|it| it.raw_id.clone());
    let mut all: Vec<String> = all.collect();
    all.sort();
    all
}

/// The text of the chapter `span` of `doc` with its heading at `level`, where that is
/// `was`, and its other headings by as much: the `#`s, closing ones too, and underlined
/// headings by their underline, from level 3 on with `#`s. Headings of items, in code and in
/// comments are not among `heads` outside items, and stay.
fn at_level(doc: &Doc, heads: &[Head], span: &Range<usize>, was: usize, level: usize) -> String {
    let mut out = doc.text[span.clone()].to_string();
    if was == level {
        return out;
    }
    let within = |h: &&Head| h.item.is_none() && span.contains(&starts(doc, h));
    for h in heads.iter().rev().filter(within) {
        let at = starts(doc, h) - span.start;
        let end = h.end - span.start;
        let whole = &out[at..end];
        let new = h.level + level - was;
        let text = whole.trim_end_matches(['\r', '\n']);
        let nl = &whole[text.len()..];
        let made = match crate::markdown::heading(text) {
            Some(_) => {
                let start = text.len() - text.trim_start().len();
                let rest = &text[start + h.level..];
                let body = rest.trim_end();
                let open = body.trim_end_matches('#');
                let closing = body.len() - open.len();
                match closing == h.level && open.ends_with([' ', '\t']) {
                    true => format!(
                        "{}{}{open}{}{}",
                        &text[..start],
                        "#".repeat(new),
                        "#".repeat(new),
                        &rest[body.len()..]
                    ),
                    false => format!("{}{}{rest}", &text[..start], "#".repeat(new)),
                }
            }
            None if new <= 2 => {
                let line = text.rfind('\n').map_or(0, |p| p + 1);
                let mark = if new == 1 { "=" } else { "-" };
                let under: String = (text[line..].chars())
                    .map(|c| match c {
                        '=' | '-' => mark,
                        '\t' => "\t",
                        _ => " ",
                    })
                    .collect();
                // One `-` makes no heading.
                let short = new == 2 && under.trim().len() == 1;
                format!("{}{under}{}", &text[..line], if short { "-" } else { "" })
            }
            None => format!("{} {}", "#".repeat(new), h.text),
        };
        out.replace_range(at..end, &format!("{made}{nl}"));
    }
    out
}

/// Plan the move of the chapter of `heading` (its heading, text, items and subchapters) from
/// the Markdown file `from` to `to` (the same file or another, created if missing), as `place`
/// says. Its text moves as it is, with the blank lines below it; an item that shares a tag
/// block across an end of it gets one of its own. Refused where an item would be lost, split
/// or changed. `line`: of several such headings, the first on or after it.
pub fn plan_chapter(
    model: &Model,
    from: &Path,
    heading: &str,
    line: Option<usize>,
    to: &Path,
    place: &SectionTo,
) -> Result<ChapterPlan> {
    let same_file = from == to;
    let mut src = Doc::load(model, from)?;
    if !src.layout.markdown {
        bail!(
            NotAllowed,
            "chapters are moved in Markdown documents; {} is not one",
            model.rel_path(from)
        );
    }
    let was_from = src.text.clone();
    let src_heads = heads(&src);
    let chapter = find_head(model, from, &src_heads, heading, line, |_| true)?;
    let (title, was_line) = (src_heads[chapter].text.clone(), src_heads[chapter].line);
    let span = chapter_span(&src, &src_heads, chapter).0;
    // Beside a heading the chapter holds is no place for it.
    let holds = |k: usize| same_file && k >= chapter && src_heads[k].at < span.end;
    let inside = || {
        err!(
            InvalidInput,
            "the chapter '{}' cannot be moved next to what it holds",
            heading.trim()
        )
    };

    let was_to = match same_file {
        true => Some(was_from.clone()),
        false => match OnDisk::read(to)? {
            OnDisk::Text(t) => Some(t.to_string()),
            OnDisk::Absent => None,
        },
    };
    let mut other = match same_file {
        true => None,
        false => Some(Doc::from_text(
            model,
            to,
            was_to.clone().unwrap_or_default(),
        )?),
    };
    if let Some(d) = other.as_ref().filter(|d| !d.layout.markdown) {
        bail!(
            NotAllowed,
            "a chapter goes into a Markdown document; {} is not one",
            model.rel_path(&d.path)
        );
    }
    // The heading it goes next to, by its number, which stays while tag blocks are taken apart.
    let beside = match place {
        SectionTo::Heading { text, line: at, .. } => {
            let there = other.as_ref().map(heads);
            let all = there.as_deref().unwrap_or(&src_heads);
            let find = |takes: &dyn Fn(usize) -> bool| find_head(model, to, all, text, *at, takes);
            match find(&|k| !holds(k)) {
                // Where the chapter holds the one meant, first, its line names it.
                Ok(_) if at.is_some() && find(&|_| true).is_ok_and(holds) => return Err(inside()),
                Ok(k) => Some(k),
                Err(e) if e.kind == crate::ErrorKind::Ambiguous => {
                    return Err(line_is_taken(line, text, e));
                }
                // Only what the chapter holds reads so, or nothing does.
                Err(_) => match find(&|_| true) {
                    Err(all) if all.kind == crate::ErrorKind::NotFound => return Err(all),
                    _ => return Err(inside()),
                },
            }
        }
        SectionTo::Item { id, .. } => {
            if same_file && (src.item(id)).is_ok_and(|r| span.contains(&src.item_span(r).start)) {
                return Err(inside());
            }
            None
        }
        SectionTo::End => None,
    };

    src = end_apart(model, src, chapter)?;
    let ready = |doc: Doc| match (place, beside) {
        (SectionTo::Item { id, .. }, _) => ready_beside(model, doc, id),
        (_, Some(k)) => end_apart(model, doc, k),
        _ => Ok(doc),
    };
    match other {
        Some(d) => other = Some(ready(d)?),
        None => src = ready(src)?,
    }
    let dest = other.as_ref().unwrap_or(&src);
    let span = chapter_span(&src, &heads(&src), chapter).0;
    let at = match (place, beside) {
        (SectionTo::Item { id, after }, _) => {
            let s = dest.item_span(dest.editable(id)?);
            if *after { s.end } else { s.start }
        }
        (SectionTo::Heading { side, .. }, Some(k)) => {
            let s = chapter_span(dest, &heads(dest), k).0;
            if *side == Side::Before {
                s.start
            } else {
                s.end
            }
        }
        _ => dest.text.len(),
    };
    if let (false, Some(tag), Some(_)) = (same_file, &src.parsed.doc, &dest.parsed.doc)
        && span.contains(&tag.span.start)
    {
        bail!(
            NotAllowed,
            "the chapter '{}' holds the document's own tag (`<tyr-doc>`), and {} has one: a \
             document has one tag; take it out of the chapter first",
            heading.trim(),
            model.rel_path(to)
        );
    }
    // The level it gets there, and what that does to the items.
    let src_heads = heads(&src);
    let was_level = src_heads[chapter].level;
    let landing = {
        let line = |k: usize| heads(dest)[k].line;
        let spot = match (place, beside) {
            (SectionTo::Item { id, after }, _) => Beside::Item {
                id: dest.editable(id).map(|_| canonical_id(id))?,
                after: *after,
            },
            (SectionTo::Heading { side, .. }, Some(k)) => Beside::At(match side {
                Side::Before => ChapterAt::Before { line: line(k) },
                Side::After => ChapterAt::After { line: line(k) },
                Side::Under => ChapterAt::Under { line: line(k) },
            }),
            _ => Beside::At(ChapterAt::End),
        };
        let from = places::outline_of(model, &src);
        let to = places::outline_of(model, dest);
        from.landing(src_heads[chapter].line, &to, &spot)?
    };
    let plan = |now_from, now_to, line| ChapterPlan {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        was_from: was_from.clone(),
        was_to: was_to.clone(),
        now_from,
        now_to,
        heading: title.clone(),
        was_line,
        line,
        hash: chapter_hash(&src.text[span.clone()]),
        lines: src.text[span.clone()].lines().count(),
        level: landing.level,
        was_level,
        takes: landing.takes.clone(),
    };
    if same_file && landing.level == was_level && (at == span.start || at == span.end) {
        return Ok(plan(Some(was_from.clone()), was_from.clone(), was_line));
    }

    let nl = src.nl;
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if span.end == src.text.len() {
        // The last chapter: no blank line left at the end but the file's own.
        let end = end_blank(&src.text).to_string();
        while rest.ends_with(&format!("{nl}{nl}")) {
            rest.truncate(rest.len() - nl.len());
        }
        rest.push_str(&end);
    }
    let left = Doc::from_text(model, from, rest.clone())?;
    let nl = dest.nl;
    let block = at_level(&src, &src_heads, &span, was_level, landing.level);
    let mut block = with_line_endings(&block, nl);
    let (mut out, at) = match same_file {
        true => {
            let at = if at > span.start { at - span.len() } else { at };
            (rest.clone(), at.min(rest.len()))
        }
        false => (dest.text.clone(), at),
    };
    // A blank line around it; at the end of the file none below it but the file's own.
    let end = out.len() - end_blank(&out).len();
    let at = at.min(end);
    if at == end {
        block.truncate(block.trim_end_matches(['\r', '\n']).len());
        block.push_str(nl);
    } else if out[at..].starts_with(nl) {
        // The blank line below it is there already.
        block.truncate(block.trim_end_matches(['\r', '\n']).len());
        block.push_str(nl);
    } else {
        for _ in 0..2 {
            if !block.ends_with(&format!("{nl}{nl}")) {
                block.push_str(nl);
            }
        }
    }
    let above = out[..at].trim_start_matches('\u{feff}');
    let lead = if above.is_empty() || above.ends_with(&format!("{nl}{nl}")) {
        String::new()
    } else if above.ends_with('\n') {
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    out.insert_str(at, &format!("{lead}{block}"));
    let line = out[..at + lead.len()].matches('\n').count() + 1;

    let check = Doc::from_text(model, to, out.clone())?;
    let mut expected = ids(dest);
    if !same_file {
        let stay = ids(&left);
        expected.extend(ids(&src).into_iter().filter(|i| !stay.contains(i)));
        expected.sort();
    }
    let (was, now) = match same_file {
        true => (parse_problems(&src), parse_problems(&check)),
        false => (
            parse_problems(&src) + parse_problems(dest),
            parse_problems(&left) + parse_problems(&check),
        ),
    };
    // The headings read as they did, but for the chapter's level.
    let read = |doc: &Doc| -> Vec<(usize, String)> {
        let own = heads(doc).into_iter().filter(|h| h.item.is_none());
        own.map(|h| (h.level, h.text)).collect()
    };
    let own = |h: &&Head| h.item.is_none() && span.contains(&starts(&src, h));
    let own = src_heads.iter().filter(own);
    let own = own.map(|h| (h.level + landing.level - was_level, h.text.clone()));
    let base = if same_file { &left } else { dest };
    let mut want = read(base);
    let above = heads(base).into_iter();
    let above = above.filter(|h| h.item.is_none() && starts(base, h) < at);
    let above = above.count();
    want.splice(above..above, own);
    if ids(&check) != expected || now > was || read(&check) != want {
        bail!(
            NotAllowed,
            "moving the chapter '{}' into {} would change what it holds; move it by editing the files",
            heading.trim(),
            model.rel_path(to)
        );
    }
    dest.may_become(&out, model)?;
    if same_file {
        return Ok(plan(Some(out.clone()), out, line));
    }
    src.may_become(&rest, model)?;
    Ok(plan((!blank(&rest)).then_some(rest), out, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="0b1d5a0e-7f0c-4c55-9a0b-6a1a6b3f2d94" type="unittest">
    /// A heading named with its line (`Tests:9`) is that one, where several read the same, for
    /// the chapter that moves and for the one beside it; a heading whose own text reads so
    /// is meant first; a line that is not that heading is refused, with the lines it is on.
    /// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_heading_with_its_line() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let path = m.root.join("a.md");
        let text =
            "# T\n\n## Tests\n\n1.\n\n## Tests\n\n2.\n\n## Tests\n\n3.\n\n## At 9:50\n\n4.\n";
        let go = |heading: &str, place| {
            std::fs::write(&path, text).unwrap();
            moved(&m, "a.md", heading, "a.md", place)
                .map(|()| std::fs::read_to_string(&path).unwrap())
        };
        let order =
            |t: String| -> Vec<char> { t.chars().filter(|c| "1234".contains(*c)).collect() };
        assert_eq!(
            order(go("Tests:11", beside("Tests:3", false)).unwrap()),
            ['3', '1', '2', '4']
        );
        assert_eq!(
            order(go("## Tests:3", beside("Tests:7", true)).unwrap()),
            ['2', '1', '3', '4']
        );
        assert_eq!(
            order(go("Tests:3", beside("At 9:50", true)).unwrap()),
            ['2', '3', '4', '1']
        );
        for (heading, place, said) in [
            (
                "Tests:4",
                beside("At 9:50", true),
                "line 4 of a.md is not the heading 'Tests', which is on lines 3, 7, 11",
            ),
            (
                "Tests:3",
                beside("At:9", true),
                "line 9 of a.md is not the heading 'At'; no heading reads so",
            ),
            (
                "Tests:3",
                beside("Tests:3", true),
                "cannot be moved next to what it holds",
            ),
        ] {
            let e = go(heading, place).unwrap_err();
            assert!(e.message.contains(said), "{e}");
        }
        let o = places::outline(&m, &path).unwrap();
        assert_eq!(o.heading("Tests:7", None).unwrap().line, 7);
        assert!(o.heading("Tests:8", None).is_err());
    }

    const A: &str = "aaaaaaaa-0000-4000-8000-00000000000a";
    const B: &str = "bbbbbbbb-0000-4000-8000-00000000000b";

    fn model(dir: &Path) -> Model {
        let yaml =
            "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n";
        Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// The chapter `heading` of `from` moved, read again after the write.
    fn moved(m: &Model, from: &str, heading: &str, to: &str, place: SectionTo) -> Result<()> {
        let at = |f: &str| m.root.join(f);
        plan_chapter(m, &at(from), heading, None, &at(to), &place)?.write(m)
    }

    fn beside(text: &str, after: bool) -> SectionTo {
        SectionTo::Heading {
            text: text.into(),
            side: if after { Side::After } else { Side::Before },
            line: None,
        }
    }

    /// <tyr-item id="fab59ef7-d0f2-4d9e-8461-71f615acb81d" type="unittest">
    /// A chapter whose last item shares a tag block with the item that ends the chapter
    /// moves with its own items: the block is taken apart between them, with LF and with CRLF,
    /// and one put after such a chapter goes between the two items. An item without an id there
    /// is refused with the command that gives it one.
    /// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapter_that_shares_a_tag_block() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let path = m.root.join("a.md");
        let text = format!(
            "# T\n\n## Heating\n\n```xml tyr\n<tyr-item id=\"{A}\" type=\"req\">\n```\n\n### One\n\n```xml tyr\n</tyr-item>\n<tyr-item id=\"{B}\" type=\"req\">\n```\n\n## Two\n\n```xml tyr\n</tyr-item>\n```\n\n## Last\n\nEnd.\n"
        );
        let one = format!(
            "## Heating\n\n```xml tyr\n<tyr-item id=\"{A}\" type=\"req\">\n```\n\n### One\n\n```xml tyr\n</tyr-item>\n```\n"
        );
        let two = format!(
            "```xml tyr\n<tyr-item id=\"{B}\" type=\"req\">\n```\n\n## Two\n\n```xml tyr\n</tyr-item>\n```\n"
        );
        for crlf in [false, true] {
            let nl = |t: &str| {
                if crlf {
                    t.replace('\n', "\r\n")
                } else {
                    t.to_string()
                }
            };
            std::fs::write(&path, nl(&text)).unwrap();
            moved(&m, "a.md", "Heating", "a.md", beside("Last", true)).unwrap();
            let now = std::fs::read_to_string(&path).unwrap();
            assert_eq!(now, nl(&format!("# T\n\n{two}\n## Last\n\nEnd.\n\n{one}")));
            std::fs::write(&path, nl(&text)).unwrap();
            moved(&m, "a.md", "Last", "a.md", beside("Heating", true)).unwrap();
            let now = std::fs::read_to_string(&path).unwrap();
            assert_eq!(now, nl(&format!("# T\n\n{one}\n## Last\n\nEnd.\n\n{two}")));
        }
        let bare = text.replace(&format!(" id=\"{B}\""), "");
        std::fs::write(&path, &bare).unwrap();
        let e = moved(&m, "a.md", "Heating", "a.md", beside("Last", true)).unwrap_err();
        assert!(
            e.message.contains("`tyr check --fix` gives it an id"),
            "{e}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), bare);
    }

    /// <tyr-item id="a94c2f60-6f1b-4d0e-b7a5-0c9e4b8d3f71" type="unittest">
    /// A chapter's headings take the level of the place as they are written: `#`s with the
    /// closing ones, an underline while the level has one, `#`s from level 3 on; what only
    /// looks like a heading (code, a comment, an item's title) stays.
    /// <tyr-link type="verifies" target="0687785f-457d-44b1-93ad-8169130325dd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapters_headings_take_their_level() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let id = "11111111-1111-4111-8111-111111111111";
        let item = format!(
            "<tyr-item id=\"{id}\" type=\"req\" key=\"K-1\">\n\n###### Title\n\n</tyr-item>\n"
        );
        let own = format!(
            "#  Closed  # \n\n```sh\n# code\n```\n\n<!--\n## hidden\n-->\n\nA\nB\n---\n\n### Open #\n\n{item}"
        );
        let to = |place: SectionTo| {
            let text = format!("One\n===\n\n## Two\n\nT.\n\n{own}");
            std::fs::write(m.root.join("a.md"), text).unwrap();
            moved(&m, "a.md", "Closed", "a.md", place).unwrap();
            std::fs::read_to_string(m.root.join("a.md")).unwrap()
        };
        let two = to(beside("Two", false));
        let want = own
            .replace("#  Closed  # ", "##  Closed  ## ")
            .replace("A\nB\n---\n", "### A B\n")
            .replace("### Open #", "#### Open #");
        assert_eq!(two, format!("One\n===\n\n{want}\n## Two\n\nT.\n"));
        // An underlined one up a level and down again.
        for (level, mark) in [("---", "==="), ("--", "=="), ("===", "---")] {
            std::fs::write(m.root.join("b.md"), format!("Mode\n{level}\n\nM.\n")).unwrap();
            let there = if mark == "---" { "x.md" } else { "new.md" };
            let _ = std::fs::remove_file(m.root.join(there));
            if mark == "---" {
                std::fs::write(m.root.join(there), "# X\n").unwrap();
            }
            moved(&m, "b.md", "Mode", there, SectionTo::End).unwrap();
            let got = std::fs::read_to_string(m.root.join(there)).unwrap();
            assert!(got.ends_with(&format!("Mode\n{mark}\n\nM.\n")), "{got}");
        }
    }

    /// <tyr-item id="f07a6d3b-9b52-4c1e-8e47-5d20c8b1a9f6" type="unittest">
    /// A chapter put next to an item stands between blank lines, one on each side, also where
    /// a heading follows the item.
    /// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapter_after_an_item() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let id = "11111111-1111-4111-8111-111111111111";
        let item =
            format!("<tyr-item id=\"{id}\" type=\"req\" key=\"K-1\">\n\n### K\n\n</tyr-item>\n");
        for after in [true, false] {
            let text = format!("# T\n\n## B\n\n{item}\n## C\n\nC.\n\n## A\n\nA.\n");
            std::fs::write(m.root.join("a.md"), text).unwrap();
            let to = SectionTo::Item {
                id: id.into(),
                after,
            };
            moved(&m, "a.md", "A", "a.md", to).unwrap();
            let got = std::fs::read_to_string(m.root.join("a.md")).unwrap();
            let (above, below) = if after {
                (item.as_str(), "## A\n\nA.\n")
            } else {
                ("## A\n\nA.\n", item.as_str())
            };
            assert_eq!(
                got,
                format!("# T\n\n## B\n\n{above}\n{below}\n## C\n\nC.\n")
            );
        }
    }

    /// <tyr-item id="7c0f5a37-0f62-4b0e-8d6b-2d1f3a7f9e58" type="unittest">
    /// Over the documents of tyr and its examples, with LF and CRLF: every place offered for
    /// a chapter works, keeps each item and the heading it stands under, and gives the
    /// chapter the level the place says; moved back to where it was, the file has its bytes.
    /// <tyr-link type="verifies" target="0687785f-457d-44b1-93ad-8169130325dd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn chapters_go_there_and_back() {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut tried = 0;
        for root in [
            "",
            "examples/brake",
            "examples/markdown",
            "examples/tractor",
        ] {
            let m = Model::load(&top.join(root).join("tyr-model.yaml")).unwrap();
            for (file, _) in crate::scan::markdown_files(&m) {
                let path = m.root.join(&file);
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                for text in [text.clone(), text.replace('\n', "\r\n")] {
                    tried += there_and_back(&m, &path, &text);
                }
            }
        }
        assert!(tried > 250, "{tried}");
    }

    /// Some of the chapters of `text` to some of their places and back; how many moves.
    fn there_and_back(m: &Model, path: &Path, text: &str) -> usize {
        let doc = |t: &str| Doc::from_text(m, path, t.to_string()).unwrap();
        let outline = |t: &str| places::outline_of(m, &doc(t));
        let to = |o: &places::Outline, line: usize, at: &ChapterAt| {
            let a = o.chapter_args(line, o, at).unwrap();
            let (text, side) = match (a.before, a.after, a.under) {
                (Some(t), _, _) => (t, Side::Before),
                (_, Some(t), _) => (t, Side::After),
                (_, _, Some(t)) => (t, Side::Under),
                _ => unreachable!("in one file"),
            };
            (
                a.heading,
                SectionTo::Heading {
                    text,
                    side,
                    line: None,
                },
            )
        };
        let o = outline(text);
        let items = |t: &str| -> Vec<(String, Option<String>)> {
            let each = outline(t).chapters.into_iter().flat_map(|c| {
                let under = c.heading.map(|h| h.text);
                let ids = c.parts.into_iter().filter_map(|p| match p {
                    places::Part::Item { id, .. } => Some(id),
                    places::Part::Text => None,
                });
                ids.map(move |id| (id, under.clone())).collect::<Vec<_>>()
            });
            let mut each: Vec<_> = each.collect();
            each.sort();
            each
        };
        let mut n = 0;
        let lines: Vec<usize> = o.headings().map(|h| h.line).collect();
        for (c, &line) in lines.iter().enumerate().step_by(1 + lines.len() / 2) {
            let all = o.chapter_places(line, &o).places;
            if all.is_empty() {
                continue;
            }
            // The place it has, by the number of the heading beside it.
            let (Some(here), k) = (all.iter().find(|p| p.here), lines.len()) else {
                panic!("{}: {line} has no place", path.display());
            };
            for p in all
                .iter()
                .filter(|p| !p.here)
                .skip(c % 3)
                .step_by(1 + all.len() / 2)
            {
                let (heading, place) = to(&o, line, &p.at);
                let there = plan_text(m, path, text, &heading, &place).unwrap();
                let says = format!("{}: {heading} {}", path.display(), p.text);
                assert_eq!(there.level, p.level, "{says}");
                assert_eq!(items(&there.now_to), items(text), "{says}");
                let now = outline(&there.now_to);
                assert_eq!(now.headings().count(), k, "{says}");
                // Back beside the same heading, which has another line by now.
                let back = now.chapter_places(there.line, &now).places;
                let back = back
                    .iter()
                    .find(|b| b.text == here.text && b.level == here.level);
                let Some(back) = back else {
                    // Two titles: its place may read another way now.
                    let titles = o.headings().filter(|h| h.level == 1).count();
                    assert!(titles > 1, "{says}: no way back to {}", here.text);
                    continue;
                };
                let (heading, place) = to(&now, there.line, &back.at);
                let again = plan_text(m, path, &there.now_to, &heading, &place).unwrap();
                let (a, b) = (again.now_to.lines(), text.lines());
                let first = a.zip(b).position(|(a, b)| a != b);
                assert!(again.now_to == text, "{says}, and back: line {first:?}");
                n += 1;
            }
        }
        n
    }

    /// The move of `heading` in the document `text`, nothing read or written.
    fn plan_text(
        m: &Model,
        path: &Path,
        text: &str,
        heading: &str,
        to: &SectionTo,
    ) -> Result<ChapterPlan> {
        let dir = tempfile::tempdir().unwrap();
        let mut m = m.clone();
        let file = dir.path().join(path.strip_prefix(&m.root).unwrap());
        m.root = dir.path().to_path_buf();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        plan_chapter(&m, &file, heading, None, &file, to)
    }

    /// <tyr-item id="23e66be3-e791-4d33-a9a7-4f9d68b6fd5c" type="unittest">
    /// A chapter that holds the document's own tag is refused where the other document has one
    /// too, in words, and goes to one that has none; a byte order mark stays the file's.
    /// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapter_with_the_documents_tag() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let write = |f: &str, t: &str| std::fs::write(m.root.join(f), t).unwrap();
        let read = |f: &str| std::fs::read_to_string(m.root.join(f)).unwrap();
        let tagged = "\u{feff}## About\n\n<tyr-doc tyr-layout=\"x\"/>\n\n## Rest\n\nR.\n";
        write("a.md", tagged);
        write("b.md", "\u{feff}# B\n\n<tyr-doc tyr-layout=\"y\"/>\n");
        let e = moved(&m, "a.md", "About", "b.md", SectionTo::End).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
        assert!(e.message.contains("a document has one tag"), "{e}");
        assert_eq!(read("a.md"), tagged);
        write("b.md", "\u{feff}## B\n");
        moved(&m, "a.md", "About", "b.md", beside("B", false)).unwrap();
        assert_eq!(read("a.md"), "\u{feff}## Rest\n\nR.\n");
        assert_eq!(
            read("b.md"),
            "\u{feff}## About\n\n<tyr-doc tyr-layout=\"x\"/>\n\n## B\n"
        );
    }

    /// <tyr-item id="6989c788-eac7-452f-b4d0-b178264f812b" type="unittest" runs_on="linux, macos">
    /// A chapter's move over two files is made in both or in none: where the second file
    /// cannot be written, the first is put back, and one made for it is taken back with its
    /// folder.
    /// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_chapters_move_is_made_in_both_files_or_in_none() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let shut = m.root.join("shut");
        std::fs::create_dir(&shut).unwrap();
        let (from, text) = (shut.join("a.md"), "# A\n\n## One\n\nO.\n\n## Two\n");
        std::fs::write(&from, text).unwrap();
        std::fs::write(m.root.join("b.md"), "# B\n").unwrap();
        let mode = |bits| std::fs::set_permissions(&shut, PermissionsExt::from_mode(bits)).unwrap();
        mode(0o555);
        // Root writes there all the same.
        let can = std::fs::write(shut.join("probe"), "").is_ok();
        let there = moved(&m, "shut/a.md", "One", "b.md", SectionTo::End);
        let made = moved(&m, "shut/a.md", "One", "new/c.md", SectionTo::End);
        mode(0o755);
        if can {
            return;
        }
        for r in [there, made] {
            let e = r.unwrap_err();
            assert!(e.message.ends_with("nothing was changed"), "{e}");
        }
        assert_eq!(std::fs::read_to_string(&from).unwrap(), text);
        assert_eq!(
            std::fs::read_to_string(m.root.join("b.md")).unwrap(),
            "# B\n"
        );
        assert!(!m.root.join("new").exists());
    }
}
