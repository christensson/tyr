//! `create --like ITEM --prose PIECE`: a piece of an item's text taken out into an item of its
//! own (ADR 0064). The piece is found in the text as it is read, and refused where taking it
//! would cut something in two; the new item and the shorter original are one write.

use std::ops::Range;

use super::*;
use crate::api::split::own::{self, Own};
use crate::api::still_decided::{self, StillDecided};
use crate::markdown::{self, BlockKind};

/// What became of the original of a split.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Split {
    /// Its text now, less the piece.
    pub text: String,
    /// How many links to it need a review, their fingerprint being of the whole text.
    pub to_review: usize,
    /// How many links from it need a review: those reviewed with its whole text lost that.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub own_to_review: usize,
    /// How to remove the first of them, should it not fit any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_hint: Option<String>,
    /// The links downstream that it has and the new item has none of, such as those to its
    /// tests: `F-2 has no tested_by link; F-1 has 2`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacks: Vec<String>,
    /// The items whose links to it are of a type that is not reviewed: nothing reminds of
    /// them, so they are to be read again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_again: Vec<ItemSummary>,
    /// Its title now, where the piece held the words it was taken from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// With `text`: what stood in the text before and stands in neither item now, each run of
    /// words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    /// The words of the original that led a list, which now stand there without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leads_nothing: Option<String>,
    /// It is decided as before (`done:`), with the shorter text now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<StillDecided>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Whether `args` splits a piece off an item's text.
pub(in crate::api::create) fn wanted(args: &CreateArgs) -> bool {
    args.like.is_some() && args.prose.is_some()
}

/// Make the item of the piece, then take the piece out of the original: both or neither.
pub(in crate::api::create) fn run(ws: &mut Workspace, args: &CreateArgs) -> Result<CreateResult> {
    ws.require_write("create items")?;
    if !args.items.is_empty() {
        bail!(
            InvalidInput,
            "one piece is split off an item's text per call: leave out `items`"
        );
    }
    let like = args.like.as_deref().unwrap_or_default();
    let i = ws.resolve_own(like, "split")?;
    let mut args = args.clone();
    // A hash is of the original as it was read, any other text the code on `line`.
    if let Some(hash) = args.expected.take_if(|e| is_hash(e)) {
        ws.check_expected(i, Some(&hash))?;
    }
    let it = ws.item(i);
    let name = crate::graph::key_or_short(ws.project(), it);
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "{name} has no id; run `tyr check --fix` first"
        );
    }
    let piece = args.prose.take().unwrap_or_default();
    let from_heading = markdown::headings(&it.data).first().map(|h| h.2.clone());
    let cut = find(&it.data, &piece, from_heading.is_some()).map_err(|why| match why {
        Refused::NotThere => not_there(ws, i, &piece, &name),
        Refused::Times(n) => err!(
            Ambiguous,
            "that text occurs {n} times in {name}; give more of the text around it"
        ),
        Refused::Why(why) => err!(
            InvalidInput,
            "that text cannot be taken out of {name}: {why}"
        ),
    })?;
    // The words as given, else the piece's own.
    let given = args.text.take().filter(|t| !t.trim().is_empty());
    let what = if given.is_some() { "text" } else { "piece" };
    let text = given.unwrap_or_else(|| dedented(&it.data, &cut));
    let text = match crate::api::heading_and_rest(&text) {
        Some((title, rest, _)) => {
            if args.title.is_some() {
                bail!(
                    InvalidInput,
                    "the title is given twice: in `title` and as the heading that starts the {what}; give one of them"
                );
            }
            if rest.trim().is_empty() {
                bail!(
                    InvalidInput,
                    "the {what} is only a heading; give the text below it too"
                );
            }
            args.title = Some(title);
            rest
        }
        None if args.title.as_deref().is_none_or(|t| t.trim().is_empty()) => bail!(
            InvalidInput,
            "give `title`: the {what} does not start with a heading that could be the new item's"
        ),
        None => text,
    };
    let placed = placed(ws, &args)?;
    let left = it.data[..cut.range.start].to_string() + "\n" + &it.data[cut.range.end..];
    if let Some(why) = apart_elsewhere(ws, it, &placed, &left, &text)? {
        bail!(InvalidInput, "{why}");
    }
    let (id, path, data, title) = (
        it.id.clone(),
        it.path.clone(),
        it.data.clone(),
        it.title.clone(),
    );
    let original =
        |ws: &Workspace| -> Result<Vec<String>> { ws.findings(&[id.as_str()], true, true) };
    let before = original(ws)?;
    args.text = Some(text.clone());
    let cut_out = |ws: &Workspace, dry: bool| -> Result<()> {
        let model = &ws.project().model;
        edit::cut_text(
            model,
            &path,
            &id,
            &data,
            &[(cut.range.clone(), cut.marker)],
            dry,
        )
    };
    let own = Own::before(ws, i);
    let was_item = it.clone();
    // Refused before anything is written, where it can be.
    cut_out(ws, true)?;
    let (mut made, _) = ws.all_or_nothing_back(|ws| {
        // First, so that a `line` means the file as it was read.
        let mut r = super::super::run(ws, &args)?;
        settle(ws, &mut r)?;
        let new = ws.item(ws.resolve(&r.id)?);
        if !solid(&new.data).contains(&solid(&text)) {
            bail!(
                InvalidInput,
                "the piece would read otherwise in the new item; make it with `text` and change {name} with `tyr set`"
            );
        }
        let (file, lines) = (new.path.clone(), |ws: &Workspace| -> Result<usize> {
            let text = crate::store::read(&path)
                .map_err(|e| err!(Io, "cannot read {}: {e}", ws.project().model.rel_path(&path)))?;
            Ok(String::from_utf8_lossy(&text).lines().count())
        });
        let was = lines(ws)?;
        let above = ws.item(ws.resolve(&id)?).line;
        cut_out(ws, false)?;
        ws.refresh_written()?;
        own.write(ws, ws.resolve(&id)?)?;
        let lost = was.saturating_sub(lines(ws)?);
        let i = ws.resolve(&r.id)?;
        (r.line, r.end_line) = (Some(ws.item(i).line), Some(ws.item(i).end_line));
        if let Some(line) = r.place.as_mut().and_then(|p| p.line.as_mut())
            && file == path
            && *line > above
        {
            *line -= lost;
        }
        r.findings = ws.findings(&[r.id.as_str()], false, false)?;
        let name = format!("]: {name}: ");
        let of_original = crate::api::new_findings(&before, original(ws)?);
        // What is said of the whole project is said once.
        let own = (of_original.iter()).filter(|l| !r.findings.contains(l));
        let own: Vec<String> = own.map(|l| l.replacen("]: ", &name, 1)).collect();
        r.findings.extend(own);
        if let Some(like) = &mut r.like {
            like.settle(ws, i);
            let old = ws.resolve(&id)?;
            let mut split = Split::of(ws, old, &title);
            split.lacks = own::lacks(ws, old, i);
            split.gone = pieces::gone(&data, &split.text, &ws.item(i).data);
            split.leads_nothing = pieces::leads_nothing(&data, &split.text);
            split.still = still_decided::of(ws, [&was_item], &[]);
            like.split = Some(split);
        }
        Ok(r)
    })?;
    let ids = [(id.clone(), name)];
    made.findings.extend(ws.home_findings(&ids));
    Ok(made)
}

impl Split {
    /// Of item `i`, which has lost the piece, and had the title `title`.
    pub(in crate::api) fn of(ws: &Workspace, i: usize, title: &str) -> Split {
        let w = ws.snapshot().world();
        let (it, me) = (ws.item(i), ItemRef::local(i));
        let listed = Listed::new(&w);
        let (mut to_review, mut read_again) = (0, Vec::new());
        for e in w.edges(me) {
            let other = w.item(e.other);
            if e.outgoing || e.other == me || !listed.sees(e.other.project) || other.obsolete {
                continue;
            }
            if crate::review::edge_review(&w, me, &e).is_some() {
                to_review += usize::from(crate::review::edge_word(&w, me, &e).is_some());
            } else if !read_again.contains(&e.other) {
                read_again.push(e.other);
            }
        }
        read_again.sort();
        let (own_to_review, own_hint) = own::to_review(ws, i);
        Split {
            text: it.data.clone(),
            to_review,
            own_to_review,
            own_hint,
            lacks: Vec::new(),
            read_again: read_again.iter().map(|r| ws.summary_ref(*r)).collect(),
            title: (it.title != title).then(|| it.title.clone()),
            gone: Vec::new(),
            leads_nothing: None,
            still: None,
        }
    }
}

/// Why the texts `left` of item `it` and `taken` cannot stand in two files, where `placed` puts
/// the new item in another: a link or footnote of one would be apart from its other half.
pub(in crate::api) fn apart_elsewhere(
    ws: &Workspace,
    it: &Item,
    placed: &CreateArgs,
    left: &str,
    taken: &str,
) -> Result<Option<String>> {
    let model = &ws.project().model;
    let next = placed.after.as_ref().or(placed.before.as_ref());
    let to = match (&placed.file, next) {
        (Some(f), _) => model.rel_path(&model.root.join(f)),
        (None, Some(next)) => ws.item(ws.resolve(next)?).file.clone(),
        _ => it.file.clone(),
    };
    if to == it.file || !(model.file_type_for(&it.path)).is_some_and(FileType::is_markdown) {
        return Ok(None);
    }
    if let Some(why) = link_apart(left, taken, &it.file, &to) {
        return Ok(Some(format!(
            "{why} in another file; put the new item in {}, or change the link first",
            it.file
        )));
    }
    Ok(footnote_apart(left, taken).map(|label| {
        format!(
            "the footnote [^{label}] would be apart from its text in another file; put the new \
             item in {}, or take both",
            it.file
        )
    }))
}

/// `text` without its white space, to compare the words of two texts.
pub(in crate::api) fn solid(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A piece of a text to take out.
#[derive(Debug, PartialEq, Eq)]
struct Cut {
    /// What goes from the text.
    range: Range<usize>,
    /// What the new item gets of it: without the marker of an entry that was not given.
    text: Range<usize>,
    /// It starts where the text of a list entry does.
    entry: bool,
    /// It is the start of a list entry whose marker stays, with the rest of the entry.
    marker: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Refused {
    NotThere,
    Times(usize),
    Why(&'static str),
}

/// `text` as an item's text is read: line ends as `\n`, no spaces at the end of a line, one
/// blank line where there are several, none around it.
pub(in crate::api) fn as_read(text: &str) -> String {
    let mut out = String::new();
    for l in text.lines().map(str::trim_end) {
        if !(l.is_empty() && (out.is_empty() || out.ends_with("\n\n"))) {
            out.push_str(l);
            out.push('\n');
        }
    }
    let first = out.len() - out.trim_start().len();
    out[first..].trim_end().to_string()
}

/// Where `piece` stands in `data`, if it can be taken out: once, along the ends of words, and
/// with all or nothing of each thing that has a start and an end. `heading`: the title is a
/// heading of the text.
fn find(data: &str, piece: &str, heading: bool) -> std::result::Result<Cut, Refused> {
    let piece = as_read(piece);
    if piece.is_empty() {
        return Err(Refused::Why("the piece is empty"));
    }
    // Also those that overlap: `a a` stands twice in `a a a`.
    let found: Vec<usize> = (data.char_indices().map(|(k, _)| k))
        .filter(|&k| data[k..].starts_with(&piece))
        .collect();
    let start = match found[..] {
        [] => return Err(Refused::NotThere),
        [one] => one,
        _ => return Err(Refused::Times(found.len())),
    };
    let mut cut = Cut {
        range: start..start + piece.len(),
        text: start..start + piece.len(),
        entry: false,
        marker: false,
    };
    let lines = Lines::of(data);
    for b in markdown::blocks(data) {
        let block = lines.text(&b.lines);
        if !touches(&block, &cut.range) {
            continue;
        }
        let whole = cut.range.start <= block.start && block.end <= cut.range.end;
        // A line that starts with a reference is HTML by its first character only.
        let html = b.kind == BlockKind::Html && !data[block.clone()].starts_with("<tyr-ref");
        match b.kind {
            BlockKind::List => entries(data, &lines, &b.lines, &mut cut)?,
            BlockKind::Table if !whole => {
                return Err(Refused::Why(
                    "it holds part of a table; take all of it or none",
                ));
            }
            BlockKind::Code if !whole => {
                return Err(Refused::Why(
                    "it holds part of a code block; take all of it or none",
                ));
            }
            BlockKind::Quote if !whole => {
                return Err(Refused::Why(
                    "it holds part of a quote; take all of it or none",
                ));
            }
            BlockKind::Heading(_) if !whole => {
                return Err(Refused::Why(
                    "it holds part of a heading; take all of it or none",
                ));
            }
            _ if html && !whole => {
                return Err(Refused::Why(
                    "it holds part of a comment or of HTML; take all of it or none",
                ));
            }
            _ => {}
        }
    }
    for (r, what) in spans(data) {
        let whole = cut.range.start <= r.start && r.end <= cut.range.end;
        if touches(&r, &cut.range) && !whole {
            return Err(Refused::Why(what));
        }
    }
    if !apart(&data[..cut.range.start], &piece, &data[cut.range.end..]) {
        return Err(Refused::Why(
            "it starts or ends inside a word; take whole words",
        ));
    }
    reads_the_same(data, &lines, &cut)?;
    let title = markdown::headings(data).first().map(|h| h.0);
    if let Some(at) = title.filter(|_| heading) {
        let mut line = lines.text(&(at..at + 1));
        // Underlined with `===`.
        if !data[line.clone()].trim_start().starts_with('#') {
            line.end = lines.text(&(at..at + 2)).end;
        }
        if touches(&line, &cut.range) {
            return Err(Refused::Why("it holds the title, which stays"));
        }
        let without = [(0, line.start), (line.end, data.len())].map(|(a, b)| {
            let (from, to) = (cut.range.start.clamp(a, b), cut.range.end.clamp(a, b));
            data[a..from].to_string() + &data[to..b]
        });
        if without.concat().trim().is_empty() {
            return Err(Refused::Why(ALL_OF_IT));
        }
    } else if (data[..cut.range.start].to_string() + &data[cut.range.end..])
        .trim()
        .is_empty()
    {
        return Err(Refused::Why(ALL_OF_IT));
    }
    Ok(cut)
}

const ALL_OF_IT: &str = "it is all of its text, and nothing would be left; take a part, or make \
                         an item like it without `prose`";

pub(super) fn touches(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// Whether `piece` can be cut out between `before` and `after`: no word, number or sign is halved
/// at either side. Brackets, quotation marks and the end of a sentence may stay behind.
fn apart(before: &str, piece: &str, after: &str) -> bool {
    const WIDE: &str = "。！？；：、，";
    let at_start = (before.chars().rev())
        .find(|c| !"([{\"'“‘„«*_~".contains(*c))
        .is_none_or(|c| c.is_whitespace() || c == '—' || WIDE.contains(c));
    let at_end = (after.chars())
        .find(|c| !".,;:!?)]}\"'”’»*_~…".contains(*c))
        .is_none_or(|c| c.is_whitespace() || c == '—' || WIDE.contains(c));
    // The end of a sentence written without spaces.
    at_start && (at_end || piece.ends_with(|c| WIDE.contains(c)))
}

/// Whether a line that starts with `text` is one of a paragraph, and no list, quote, heading,
/// code or underline.
fn plain(text: &str) -> bool {
    let line = text.lines().next().unwrap_or_default().trim_start();
    line.starts_with("<tyr-ref")
        || markdown::paragraph_text(line)
            && markdown::heading(line).is_none()
            && markdown::fence(line).is_none()
            && markdown::setext_underline(line).is_none()
            && !line.starts_with("$$")
}

/// Refuse a cut within a paragraph after which words of it start a line and read as something
/// else there, in the new item or in what is left: `# 5`, `> 5`, `1986.`.
fn reads_the_same(data: &str, lines: &Lines, cut: &Cut) -> std::result::Result<(), Refused> {
    const OTHER: &str = "a line would start with what reads as a list, quote or heading there; \
                         take more or less of the text";
    let (from, to) = (cut.text.start, cut.range.end);
    let line = &data[data[..from].rfind('\n').map_or(0, |k| k + 1)..from];
    let (at_start, rest) = (line.trim().is_empty(), &data[to..]);
    let next = rest.trim_start();
    let gap = &rest[..rest.len() - next.len()];
    let paragraph = (markdown::blocks(data).iter())
        .filter(|b| matches!(b.kind, BlockKind::Paragraph | BlockKind::Html))
        .map(|b| lines.text(&b.lines))
        .find(|b| touches(b, &(to - 1..to)));
    let first = (markdown::blocks(data).iter())
        .filter(|b| b.kind == BlockKind::Paragraph)
        .map(|b| lines.text(&b.lines))
        .find(|b| touches(b, &(from..from + 1)));
    let starts = !cut.entry && (!at_start || first.is_some_and(|b| b.start < from));
    if starts && !plain(&data[from..]) {
        return Err(Refused::Why(OTHER));
    }
    let within = paragraph.is_some_and(|b| to < b.end);
    let goes_on = !next.is_empty() && (!gap.contains('\n') || within);
    if (at_start || cut.entry) && goes_on && !plain(next) {
        return Err(Refused::Why(OTHER));
    }
    Ok(())
}

/// The lines of a text, as byte ranges without their line ends.
pub(super) struct Lines(Vec<Range<usize>>);

impl Lines {
    pub(super) fn of(data: &str) -> Lines {
        let mut at = 0;
        Lines(
            data.split('\n')
                .map(|l| {
                    let r = at..at + l.len();
                    at = r.end + 1;
                    r
                })
                .collect(),
        )
    }

    /// The bytes of `lines`, from the first one's text on.
    pub(super) fn text(&self, lines: &Range<usize>) -> Range<usize> {
        let end = lines.end.min(self.0.len());
        self.0[lines.start].start..self.0[end - 1].end
    }
}

/// The entries of the list on `lines`, nested ones included, in order: the column of each, where
/// its text starts, and all of it with its marker.
pub(super) fn listed(
    data: &str,
    all: &Lines,
    lines: &Range<usize>,
) -> Vec<(usize, usize, Range<usize>)> {
    let mut found: Vec<(usize, usize, Range<usize>)> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for k in lines.clone() {
        let line = &data[all.0[k].clone()];
        let text = line.trim_start();
        let marker = markdown::entry_marker(text).filter(|_| fence.is_none());
        let inner = marker.map_or(text, |m| text.get(m..).unwrap_or_default().trim_start());
        fence = match (fence, markdown::fence(inner)) {
            (Some((c, n)), Some((c2, n2, ""))) if c == c2 && n2 >= n => None,
            (None, Some((c, n, _))) => Some((c, n)),
            (open, _) => open,
        };
        let column = line.len() - text.len();
        if let Some(m) = marker {
            // An entry ends before the next one that is not indented further.
            for (_, _, r) in found
                .iter_mut()
                .filter(|(c, _, r)| *c >= column && r.end == 0)
            {
                r.end = all.0[k].start;
            }
            let at = all.0[k].start + column;
            let mut from = at + m.min(text.len());
            // A box to tick is part of the marker.
            let rest = &data[from.min(all.0[k].end)..all.0[k].end];
            if ["[ ] ", "[x] ", "[X] "]
                .iter()
                .any(|b| rest.trim_start().starts_with(b))
            {
                from += rest.len() - rest.trim_start().len() + 4;
            }
            let rest = &data[from.min(all.0[k].end)..all.0[k].end];
            found.push((column, from + rest.len() - rest.trim_start().len(), at..0));
        }
    }
    let end = all.text(lines).end;
    for (_, _, r) in &mut found {
        if r.end == 0 {
            r.end = end;
        }
        r.end = r.start + data[r.clone()].trim_end().len();
    }
    found
}

/// Refuse a cut through an entry of the list on `lines`, nested ones included, and take the
/// marker with an entry of which all else is taken.
fn entries(
    data: &str,
    all: &Lines,
    lines: &Range<usize>,
    cut: &mut Cut,
) -> std::result::Result<(), Refused> {
    // The inner ones first: taking one's marker may make the outer one's piece whole.
    for (_, from, r) in listed(data, all, lines).into_iter().rev() {
        if !touches(&r, &cut.range) || cut.range.start <= r.start && r.end <= cut.range.end {
            continue;
        }
        const PART: &str = "it holds part of a list entry; take whole entries with their markers, \
                            or words inside one";
        if cut.range.start < from || cut.range.end > r.end && cut.range.start != from {
            return Err(Refused::Why(PART));
        }
        if cut.range.start == from {
            cut.entry = true;
            if cut.range.end >= r.end {
                // All of it but the marker, which would be left alone.
                cut.range.start = r.start;
                continue;
            }
            let rest = &data[cut.range.end..r.end];
            let next = rest.trim_start();
            let gap = &rest[..rest.len() - next.len()];
            if gap.contains("\n\n") || gap.contains('\n') && !plain(next) {
                return Err(Refused::Why(
                    "a list entry would be left without its first text; take the whole entry",
                ));
            }
            cut.marker = true;
        }
    }
    Ok(())
}

/// The ranges of `data` that are taken whole or not at all, each with what it says of a part.
pub(super) fn spans(data: &str) -> Vec<(Range<usize>, &'static str)> {
    const CODE: &str = "it holds part of a piece of code; take all of it or none";
    const MATH: &str = "it holds part of a formula; take all of it or none";
    const TAG: &str = "it holds part of a reference, a list or a tag; take all of it or none";
    const LINK: &str = "it holds part of a link or of a text in brackets; take all of it or none";
    const BOLD: &str =
        "it holds part of a text in bold, italics or struck through; take all of it or none";
    let mut out = Vec::new();
    let lines = Lines::of(data);
    let texts: Vec<&str> = lines.0.iter().map(|r| &data[r.clone()]).collect();
    // Formulas and code of several lines, also in a list.
    let mut k = 0;
    while k < texts.len() {
        let text = texts[k].trim_start();
        let text =
            (markdown::entry_marker(text)).map_or(text, |m| text.get(m..).unwrap_or_default());
        let to = if let Some((c, n, _)) = markdown::fence(text.trim_start()) {
            let close = |l: &str| {
                markdown::fence(l.trim_start())
                    .is_some_and(|(d, m, r)| d == c && m >= n && r.is_empty())
            };
            let end = (k + 1..texts.len()).find(|&e| close(texts[e]));
            Some((end.map_or(texts.len(), |e| e + 1), CODE))
        } else {
            let shorter: Vec<&str> = texts[k..].iter().map(|l| l.trim_start()).collect();
            (text.trim_start().starts_with("$$"))
                .then(|| markdown::math_block(&shorter, 0))
                .flatten()
                .map(|(_, n)| (k + n, MATH))
        };
        match to {
            Some((end, what)) => {
                let r = lines.text(&(k..end));
                let from = r.start + data[r.clone()].len() - data[r.clone()].trim_start().len();
                // Its marker is the entry's.
                let marker = markdown::entry_marker(&data[from..r.end]).unwrap_or(0);
                out.push((from + marker..r.end, what));
                k = end;
            }
            None => k += 1,
        }
    }
    let solid = out.clone();
    // The paragraph read, from the character before it, with where that stands.
    let mut read = (0, 0, markdown::Marks::of(""));
    let mut i = 0;
    while i < data.len() {
        if let Some((r, _)) = solid.iter().find(|(r, _)| r.contains(&i)) {
            i = r.end;
            continue;
        }
        let rest = &data[i..];
        let c = rest.chars().next().unwrap_or(' ');
        // The rest of the paragraph: nothing in a line goes on after a blank one.
        let para = &rest[..rest.find("\n\n").unwrap_or(rest.len())];
        let end = i + para.len();
        if matches!(c, '`' | '$') && read.1 != end {
            let from = data[..i].char_indices().next_back().map_or(0, |(k, _)| k);
            read = (from, end, markdown::Marks::of(&data[from..end]));
        }
        let (from, _, marks) = &read;
        match c {
            '\\' => {
                i += 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            '`' => {
                if let Some(n) = marks.code_len(i - from) {
                    out.push((i..i + n, CODE));
                    i += n;
                    continue;
                }
                i += para.bytes().take_while(|b| *b == b'`').count();
                continue;
            }
            '$' => {
                if let Some(m) = marks.math_at(i - from) {
                    out.push((i..i + m.len, MATH));
                    i += m.len;
                    continue;
                }
            }
            '<' => {
                if let Some(n) = tag_len(rest) {
                    out.push((i..i + n, TAG));
                }
            }
            '&' => {
                let name = rest[1..].bytes();
                let n = name
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'#')
                    .count();
                if n > 0 && rest[1 + n..].starts_with(';') {
                    out.push((i..i + n + 2, TAG));
                }
            }
            '[' => {
                if let Some(n) = bracket_len(para) {
                    let from = i - usize::from(data[..i].ends_with('!'));
                    out.push((from..i + n, LINK));
                }
            }
            '*' | '_' | '~' => {
                let n = para.chars().take_while(|x| *x == c).count();
                if let Some(len) = styled_len(&data[..i], para, c, n) {
                    out.push((i..i + len, BOLD));
                }
                i += n;
                continue;
            }
            _ => {}
        }
        i += c.len_utf8();
    }
    out
}

/// The length of the tag at the start of `text` with all it holds, up to its closing tag; of
/// an HTML comment, or an address in angle brackets.
fn tag_len(text: &str) -> Option<usize> {
    if text.starts_with("<!--") {
        return Some(text.find("-->").map_or(text.len(), |e| e + 3));
    }
    let name: String = (text[1..].chars())
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    // The end of the opening tag, past a `>` in quotes.
    let mut quote = None;
    let end = text.char_indices().find(|(_, c)| {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(*c),
            (Some(q), c) if q == *c => quote = None,
            (None, '>') => return true,
            _ => {}
        }
        false
    });
    let open = end?.0 + 1;
    if text[..open].ends_with("/>") || text[1 + name.len()..].starts_with(':') {
        return Some(open);
    }
    let close = format!("</{name}>");
    Some((text.find(&close)).map_or(open, |e| e + close.len()))
}

/// The length of the text in brackets at the start of `text`, with the address or label right
/// after it.
fn bracket_len(text: &str) -> Option<usize> {
    let closes = |t: &str, open: char, close: char| {
        let (mut depth, mut escaped) = (0, false);
        for (k, c) in t.char_indices() {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                c if c == open => depth += 1,
                c if c == close => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(k + close.len_utf8());
                    }
                }
                _ => {}
            }
        }
        None
    };
    let n = closes(text, '[', ']')?;
    let rest = &text[n..];
    let more = match rest.chars().next() {
        Some('(') => closes(rest, '(', ')'),
        Some('[') => closes(rest, '[', ']'),
        _ => None,
    };
    Some(n + more.unwrap_or(0))
}

/// The length of the bold, italic or struck text that starts at `text` with `n` times `c`.
fn styled_len(before: &str, text: &str, c: char, n: usize) -> Option<usize> {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    if word(before.chars().next_back()) || space(text[n..].chars().next()) || n > 3 {
        return None;
    }
    let run = c.to_string().repeat(n);
    let mut at = n;
    while let Some(k) = text[at..].find(&run) {
        let (k, end) = (at + k, at + k + n);
        if !space(text[..k].chars().next_back()) && !word(text[end..].chars().next()) {
            // The longer run closes both: `**a *b***`.
            let more = text[end..].chars().take_while(|x| *x == c).count();
            return Some(end + more);
        }
        at = end;
    }
    None
}

/// The label of a footnote whose mark is in one of two texts and its text only in the other.
fn footnote_apart(left: &str, taken: &str) -> Option<String> {
    // The labels marked in a text, and those whose text it holds.
    let of = |t: &str| {
        let (mut marked, mut told) = (Vec::new(), Vec::new());
        for (k, _) in t.match_indices("[^") {
            let label = &t[k + 2..];
            let Some(end) = label.find(']').filter(|e| *e > 0) else {
                continue;
            };
            let text = label[end + 1..].starts_with(':') && (k == 0 || t[..k].ends_with('\n'));
            let all = if text { &mut told } else { &mut marked };
            all.push(label[..end].to_string());
        }
        (marked, told)
    };
    let (a, b) = (of(left), of(taken));
    let apart = |here: &(Vec<String>, Vec<String>), there: &(Vec<String>, Vec<String>)| {
        (here.0.iter())
            .find(|l| there.1.contains(l) && !here.1.contains(l))
            .cloned()
    };
    apart(&a, &b).or_else(|| apart(&b, &a))
}

/// The first link that would lead elsewhere once `taken` is in the file `to`, and `left` stays in
/// `from`: one of either by a label that only the other defines, or one of `taken` by a relative
/// address.
fn link_apart(left: &str, taken: &str, from: &str, to: &str) -> Option<String> {
    let labels = |t: &str| -> Vec<String> {
        (t.lines().map(str::trim_start))
            .filter(|l| l.starts_with('[') && !l.starts_with("[^"))
            .filter_map(|l| Some(l[1..].split_once("]:")?.0.to_lowercase()))
            .collect()
    };
    let uses = |t: &str, label: &str| t.to_lowercase().contains(&format!("[{label}]"));
    let (here, there) = (labels(left), labels(taken));
    let apart = (here.iter().filter(|l| !there.contains(l) && uses(taken, l)))
        .chain((there.iter()).filter(|l| !here.contains(l) && uses(left, l)))
        .next();
    if let Some(label) = apart {
        return Some(format!(
            "the link [{label}] would be apart from its address"
        ));
    }
    // References are written anew by `tyr check --fix`.
    let own = crate::refs::without_refs(taken);
    (markdown::links(&own).into_iter())
        .find(|(_, url)| markdown::link_target(from, url) != markdown::link_target(to, url))
        .map(|(_, url)| format!("the link to {url} would lead elsewhere"))
}

/// The piece as a text of its own: the indentation of the entry it stood in left out.
fn dedented(data: &str, cut: &Cut) -> String {
    let piece = &data[cut.text.clone()];
    let line = data[..cut.text.start].rfind('\n').map_or(0, |k| k + 1);
    let column = data[line..cut.text.start].chars().count();
    let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let less = (piece.lines().skip(1).filter(|l| !l.is_empty()))
        .map(indent)
        .min()
        .unwrap_or(0)
        .min(column);
    let mut out = String::new();
    for (n, l) in piece.lines().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        out.push_str(if n > 0 {
            l.get(less..).unwrap_or("")
        } else {
            l
        });
    }
    out
}

/// Why `piece` is not in the text of item `i`: what a person or an agent did otherwise.
fn not_there(ws: &Workspace, i: usize, piece: &str, name: &str) -> crate::Error {
    let it = ws.item(i);
    let word = crate::api::command_word(name);
    if solid(&it.data).contains(&solid(piece)) {
        return err!(
            NotFound,
            "{}",
            crate::hint!(
                "that text is in {name}, but with other spaces or line breaks; give it as `tyr show {}` does",
                word
            )
        );
    }
    if let Some(f) = it
        .raw_fields
        .iter()
        .find(|f| solid(&f.value).contains(&solid(piece)))
    {
        return err!(
            NotFound,
            "that text is in field '{}' of {name}, not in its text; only its text is split",
            f.name
        );
    }
    err!(
        NotFound,
        "{}",
        crate::hint!(
            "that text is not in the text of {name}; give it as written in the file (`tyr show {}`), references included",
            word
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is left of `data` and what the new item gets, or why the piece is refused.
    fn split(data: &str, piece: &str) -> std::result::Result<(String, String), String> {
        let heading = data.starts_with('#') || data.contains("\n===");
        match find(data, piece, heading) {
            Ok(cut) => Ok((
                data[..cut.range.start].to_string() + "|" + &data[cut.range.end..],
                dedented(data, &cut),
            )),
            Err(Refused::NotThere) => Err("not there".into()),
            Err(Refused::Times(n)) => Err(format!("{n} times")),
            Err(Refused::Why(why)) => Err(why.into()),
        }
    }

    /// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d11" type="unittest">
    /// A piece is taken where it stands once and is whole: a sentence, a paragraph, a list
    /// entry with or without its marker (which then goes too), nested ones, a table, a formula,
    /// code, a reference or a link with all of it. The indentation of the entry it stood in is
    /// left out of the new text; Windows line ends and more blank lines are no difference.
    /// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_whole_piece_is_found() {
        let list = "Modes:\n\n- [ ] One. Two.\n- Three\n  goes on.\n  - Deep.\n    More.\n- Four.";
        for (data, piece, left, text) in [
            ("### T\n\nA b. C d.", "C d.", "### T\n\nA b. |", "C d."),
            ("### T\n\nA b. C d.", "A b.", "### T\n\n| C d.", "A b."),
            ("A (b c) d.", "b c", "A (|) d.", "b c"),
            ("A\n\nB\nb\n\nC", "B  \r\nb\r\n", "A\n\n|\n\nC", "B\nb"),
            ("A\n\nB\n\nC", "\nB\n\n\n\nC\n", "A\n\n|", "B\n\nC"),
            (
                "第一句。第二句。第三句。",
                "第二句。",
                "第一句。|第三句。",
                "第二句。",
            ),
            (list, "- Four.", &list.replace("- Four.", "|"), "- Four."),
            (list, "Four.", &list.replace("- Four.", "|"), "Four."),
            (list, "One.", &list.replace("One.", "|"), "One."),
            (
                list,
                "One. Two.",
                &list.replace("- [ ] One. Two.", "|"),
                "One. Two.",
            ),
            (
                list,
                "Deep.\n    More.",
                &list.replace("- Deep.\n    More.", "|"),
                "Deep.\nMore.",
            ),
            (list, "More.", &list.replace("More.", "|"), "More."),
            ("A `b c` d. E.", "A `b c` d.", "| E.", "A `b c` d."),
            ("A $b c$ d. E.", "A $b c$ d.", "| E.", "A $b c$ d."),
            (
                "It costs $5. Or $6 now.",
                "It costs $5.",
                "| Or $6 now.",
                "It costs $5.",
            ),
            (
                "A [b c](d.md) e. F.",
                "A [b c](d.md) e.",
                "| F.",
                "A [b c](d.md) e.",
            ),
            ("A **b c** d. E.", "A **b c** d.", "| E.", "A **b c** d."),
            (
                "A 2 * 3 b. C 4 * 5.",
                "C 4 * 5.",
                "A 2 * 3 b. |",
                "C 4 * 5.",
            ),
            (
                "Use a_b here. And c_d.",
                "And c_d.",
                "Use a_b here. |",
                "And c_d.",
            ),
            (
                "A\n\n| x |\n|---|\n| 1 |\n\nB",
                "| x |\n|---|\n| 1 |",
                "A\n\n|\n\nB",
                "| x |\n|---|\n| 1 |",
            ),
            (
                "A.\n\n#### B\n\nC.",
                "#### B\n\nC.",
                "A.\n\n|",
                "#### B\n\nC.",
            ),
        ] {
            let got = split(data, piece);
            assert_eq!(
                got,
                Ok((left.to_string(), text.to_string())),
                "{piece:?} of {data:?}"
            );
        }
    }

    /// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d15" type="unittest">
    /// Refused is a piece after which words of a paragraph would start a line as a quote, heading
    /// or list, in what is left or in the new item, and half of a character's name; a list
    /// entry or quote that is one already is taken, and so is a paragraph above one. In another
    /// file, a link by a label or a relative address would lead elsewhere.
    /// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_word_becomes_markup() {
        for (data, piece, why) in [
            ("It holds\nthat x > 5 bar.", "that x", "reads as"),
            ("Use item # 5 here.", "Use item", "reads as"),
            ("Use item # 5 here.", "# 5 here.", "reads as"),
            ("See year. 1986. That was.", "See year.", "reads as"),
            ("- A task. - 5 bar", "A task.", "reads as"),
            ("A &lt; b. C", "A &lt", "reference"),
        ] {
            let got = split(data, piece).expect_err(piece);
            assert!(got.contains(why), "{piece:?} of {data:?}: {got}");
        }
        for (data, piece) in [
            ("A.\n- b\n- c", "A."),
            ("A.\n\n> b", "A."),
            ("A.\n\n> b", "> b"),
            ("A.\n\n1. b\n2. c", "2. c"),
            ("- A\n- B", "A"),
        ] {
            assert!(split(data, piece).is_ok(), "{piece:?} of {data:?}");
        }
        let data = "See [a][b]. C [d](e.md). F [g](https://h.i).\n\n[b]: https://b.c";
        let apart = |piece: &str, to: &str| {
            let at = data.find(piece).unwrap();
            let left = data[..at].to_string() + "\n" + &data[at + piece.len()..];
            link_apart(&left, piece, "x/r.md", to).is_some()
        };
        assert!(apart("See [a][b].", "x/s.md"));
        assert!(apart("[b]: https://b.c", "x/s.md"));
        assert!(apart("C [d](e.md).", "s.md"));
        assert!(!apart("C [d](e.md).", "x/s.md"));
        assert!(!apart("F [g](https://h.i).", "s.md"));
    }

    /// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d12" type="unittest">
    /// Refused is a piece that is not there or stands several times (overlapping itself too),
    /// ends inside a word, number or sign, holds the title or all of the text, or holds a part of
    /// a list entry, table, code, formula, link, reference, comment, quote or bold text; and
    /// one that leaves an entry without its first text.
    /// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_piece_that_cuts_something_is_refused() {
        let r = "As <tyr-ref target=\"a\">[SW 1](x.md)</tyr-ref> says. B.";
        for (data, piece, why) in [
            ("A b.", "c", "not there"),
            ("A b.", " \n", "empty"),
            ("a b. a b.", "a b.", "2 times"),
            ("x a a a", "a a", "2 times"),
            ("within 110 ms. B", "10 ms.", "inside a word"),
            ("at -5 K. B", "5 K.", "inside a word"),
            ("at 1.5 K. B", "at 1", "inside a word"),
            ("at 10% or so. B", "at 10", "inside a word"),
            ("### T\n\nA.", "### T", "the title"),
            ("### T\n\nA.", "T\n\nA.", "part of a heading"),
            ("T\n===\n\nA.\n\nB.", "T\n===", "the title"),
            ("### T\n\nA.\n\nB.", "A.\n\nB.", "all of its text"),
            ("A.", "A.", "all of its text"),
            ("A. B `c d` e.", "A. B `c", "piece of code"),
            ("A.\n\n```\nb\n\nc\n```", "A.\n\n```\nb", "code block"),
            ("A.\n\n```\nb\n\nc\n```", "c", "code block"),
            ("- A.\n  ```\n  b\n  c\n  ```\n- D.", "b", "piece of code"),
            ("A. B $c + d$ e.", "A. B $c", "formula"),
            ("A.\n\n$$\nb\nc\n$$\n\nD.", "b", "formula"),
            ("A.\n\n| x |\n|---|\n| 1 |", "| 1 |", "table"),
            ("A.\n\n> b\n> c", "> c", "quote"),
            ("A [b c](d.md) e. F.", "c](d.md) e.", "link"),
            ("A **b c** d. E.", "c** d.", "bold"),
            ("A.\n\n<!-- b\nc -->\n\nD.", "c -->\n\nD.", "comment"),
            (r, "As <tyr-ref target=\"a\">[SW 1](x.md)", "reference"),
            (r, "SW 1", "reference"),
            ("X\n\n- A b.\n- C.", "b.\n- C.", "part of a list entry"),
            ("X\n\n- A.\n  - B.\n- C.", "- A.", "part of a list entry"),
            ("X\n\n- A.\n  - B.\n- C.", "A.", "without its first text"),
            ("X\n\n- A.\n\n  B.\n- C.", "A.", "without its first text"),
        ] {
            let got = split(data, piece).expect_err(piece);
            assert!(got.contains(why), "{piece:?} of {data:?}: {got}");
        }
    }
}
