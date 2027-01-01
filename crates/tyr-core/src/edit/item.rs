//! A new item written into a file, and where the code of a line starts: one rule for every
//! place above code.

use super::declaration::{Declarations, Declared, Unclear};
use super::*;

// ---------------------------------------------------------------------------------------------
// New items

pub struct NewItem<'a> {
    pub id: String,
    pub item_type: &'a str,
    /// Rendered body (from the template), without comment markers.
    pub body: String,
    /// Fields written as attributes on the item tag.
    pub attr_fields: Vec<(String, String)>,
    /// Fields written as visible `<tyr-field>` lines.
    pub node_fields: Vec<NewField>,
    /// Links, local and into other projects, in the order they are written.
    pub links: Vec<NewLink>,
}

/// A visible field of a new item.
#[derive(Debug, Clone)]
pub struct NewField {
    pub name: String,
    pub value: String,
    /// The attributes tyr does not know that the field had where the item was.
    pub unknown: Vec<(String, String)>,
}

impl NewField {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> NewField {
        NewField {
            name: name.into(),
            value: value.into(),
            unknown: Vec::new(),
        }
    }

    fn tag(&self) -> String {
        let NewField {
            name,
            value,
            unknown,
        } = self;
        format!(
            "<tyr-field name=\"{}\"{}>{value}</tyr-field>",
            escape_attr(name),
            attributes(unknown)
        )
    }
}

/// `attrs` as they follow others in a tag: each after a space.
fn attributes(attrs: &[(String, String)]) -> String {
    (attrs.iter())
        .map(|(k, v)| format!(" {k}=\"{}\"", escape_attr(v)))
        .collect()
}

/// A link of a new item, or one to add.
#[derive(Debug, Clone)]
pub struct NewLink {
    pub link_type: String,
    /// The canonical target id.
    pub target: String,
    /// The id of the target's project, when it is another one.
    pub project: Option<String>,
    /// The target's fingerprint, for a link of a reviewed type.
    pub reviewed: Option<String>,
    /// The target's key, written between the tags with `link_text: true` (ADR 0016).
    pub text: Option<String>,
    /// The attributes tyr does not know that the link had where the item was.
    pub unknown: Vec<(String, String)>,
}

impl NewLink {
    pub(super) fn tag(&self) -> String {
        let NewLink {
            link_type,
            target,
            project,
            reviewed,
            text,
            unknown,
        } = self;
        let mut attrs = vec![
            ("type".to_string(), link_type.clone()),
            ("target".to_string(), target.clone()),
        ];
        attrs.extend(project.iter().map(|p| ("project".to_string(), p.clone())));
        attrs.extend(reviewed.iter().map(|r| ("reviewed".to_string(), r.clone())));
        attrs.extend(unknown.iter().cloned());
        let end = match text {
            Some(t) => format!(">{t}</tyr-link>"),
            None => "/>".to_string(),
        };
        format!("<tyr-link{}{end}", attributes(&attrs))
    }
}

#[derive(Debug, Clone)]
pub enum Placement {
    /// Append at the end of the file (created if missing).
    Append(PathBuf),
    /// Insert after the item with this id, in `path`.
    After { path: PathBuf, id: String },
    /// Insert before the item with this id, in `path`: in a source file, in its comment.
    Before { path: PathBuf, id: String },
    /// Insert above the code at `line` (1-based) of the source file `path`.
    AtLine {
        path: PathBuf,
        line: usize,
        /// The code there as it was read: another one by now is refused.
        code: Option<String>,
    },
    /// Under the heading on `line` (1-based) of the Markdown document `path`: last in its
    /// own text, before its first subheading, or with `first` right below it.
    Under {
        path: PathBuf,
        line: usize,
        first: bool,
    },
}

/// `tag` as a Markdown code span, with a delimiter longer than any backtick run inside it.
pub fn code_span(tag: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in tag.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let d = "`".repeat(longest + 1);
    if longest == 0 {
        format!("{d}{tag}{d}")
    } else {
        format!("{d} {tag} {d}")
    }
}

/// The lines of a new item, without prefix or line endings. The opening tag is wrapped when
/// it is longer than `first_avail` (the line width less the prefix the caller adds).
pub fn item_lines(
    layout: &Layout,
    tags: TagStyle,
    item: &NewItem,
    first_avail: Option<usize>,
) -> Vec<String> {
    let mut attrs = vec![
        (
            "id".to_string(),
            format!("id=\"{}\"", escape_attr(&item.id)),
        ),
        (
            "type".to_string(),
            format!("type=\"{}\"", escape_attr(item.item_type)),
        ),
    ];
    for (k, v) in &item.attr_fields {
        attrs.push((k.clone(), format!("{k}=\"{}\"", escape_attr(v))));
    }
    let open = wrap_open_tag("<tyr-item", &attrs, ">", first_avail);

    let md = layout.markdown;
    let mut nodes: Vec<String> = item.node_fields.iter().map(NewField::tag).collect();
    nodes.extend(item.links.iter().map(NewLink::tag));
    nodes.push("</tyr-item>".into());
    let body = item.body.trim_end().lines().map(str::to_string);
    if md && tags == TagStyle::Fenced {
        // The open tag in one tag block above the text, the other tags in one below it.
        let mut lines = tag_block(&open);
        lines.push(String::new());
        lines.extend(body);
        lines.push(String::new());
        lines.extend(tag_block(&nodes));
        return lines;
    }
    let mut lines = open;
    if md {
        // CommonMark only renders Markdown inside an HTML block after a blank line.
        lines.push(String::new());
    }
    lines.extend(body);
    if md && lines.last().is_some_and(|l| !l.is_empty()) {
        lines.push(String::new());
    }
    lines.extend(nodes);
    lines
}

/// `tags` as one Markdown tag block: a fence with the info string `xml tyr`, one tag per
/// line. The fence is longer than any backtick run in the tags.
pub fn tag_block(tags: &[String]) -> Vec<String> {
    let n = fence_len(tags.iter().map(String::as_str));
    let mut lines = vec![crate::formats::tag_block_fence(n)];
    lines.extend(tags.iter().cloned());
    lines.push("`".repeat(n));
    lines
}

/// Backticks for a fence around `lines`: three, or one more than their longest run.
fn fence_len<'a>(lines: impl Iterator<Item = &'a str>) -> usize {
    let mut longest = 0;
    for l in lines {
        let mut run = 0;
        for c in l.chars() {
            run = if c == '`' { run + 1 } else { 0 };
            longest = longest.max(run);
        }
    }
    (longest + 1).max(3)
}

fn join_lines(lines: &[String], prefix: &str, nl: &str) -> String {
    let mut s = String::new();
    for l in lines {
        if l.is_empty() {
            s.push_str(prefix.trim_end());
        } else {
            s.push_str(prefix);
            s.push_str(l);
        }
        s.push_str(nl);
    }
    s
}

/// What starts each line of a comment in `style` (or of document text without one), indented
/// by `indent`.
pub(crate) fn line_prefix(indent: &str, style: Option<&CommentStyle>) -> String {
    match style {
        None | Some(CommentStyle::Block { star: false, .. }) => indent.to_string(),
        Some(CommentStyle::Line { marker }) => format!("{indent}{marker} "),
        Some(CommentStyle::Block { star: true, .. }) => format!("{indent} * "),
    }
}

/// The room for a new item's first line: `width` less the line prefix tyr writes before it.
pub(super) fn avail(
    width: Option<usize>,
    indent: &str,
    style: Option<&CommentStyle>,
) -> Option<usize> {
    width.map(|w| w.saturating_sub(line_prefix(indent, style).chars().count()))
}

/// The lines of an opening tag: one line when it fits in `first_avail` (or when that is
/// `None`), else the name with `id` and `type` on the first line and every other attribute
/// on a line of its own, indented two spaces, the last one followed by `end` (`>` or `/>`).
/// `attrs` are (name, as written) in written order. Lines carry no prefix.
pub(crate) fn wrap_open_tag(
    name: &str,
    attrs: &[(String, String)],
    end: &str,
    first_avail: Option<usize>,
) -> Vec<String> {
    let first_line = |n: &str| n == "id" || n == "type";
    let joined = |keep: &dyn Fn(&str) -> bool| -> String {
        attrs
            .iter()
            .filter(|(n, _)| keep(n))
            .map(|(_, w)| format!(" {w}"))
            .collect()
    };
    let one = format!("{name}{}{end}", joined(&|_| true));
    let rest: Vec<&str> = attrs
        .iter()
        .filter(|(n, _)| !first_line(n))
        .map(|(_, w)| w.as_str())
        .collect();
    match first_avail {
        Some(w) if one.chars().count() > w && !rest.is_empty() => {
            let mut lines = vec![format!("{name}{}", joined(&first_line))];
            for (i, w) in rest.iter().enumerate() {
                let last = if i + 1 == rest.len() { end } else { "" };
                lines.push(format!("  {w}{last}"));
            }
            lines
        }
        _ => vec![one],
    }
}

/// `lines` as a new comment (or as document text without a style), indented by `indent`.
/// Returns the text and the number of lines before the first of `lines`.
pub fn comment_block(
    lines: &[String],
    indent: &str,
    style: Option<&CommentStyle>,
    nl: &str,
) -> (String, usize) {
    let cont = line_prefix(indent, style);
    match style {
        None | Some(CommentStyle::Line { .. }) => (join_lines(lines, &cont, nl), 0),
        Some(CommentStyle::Block { open, close, star }) => {
            let end = if *star {
                format!("{indent} {close}")
            } else {
                format!("{indent}{close}")
            };
            (
                format!(
                    "{indent}{open}{nl}{}{end}{nl}",
                    join_lines(lines, &cont, nl)
                ),
                1,
            )
        }
    }
}

/// A new item as text in a file type, as `tyr create` prints it without a file: in the
/// model's comment style, or the format's primary one.
pub fn render_item(ft: &FileType, item: &NewItem) -> String {
    let layout = ft.layout();
    let style = ft.comment.clone().or(layout.comment.clone());
    comment_block(
        &item_lines(
            &layout,
            ft.tags,
            item,
            avail(ft.line_width, "", style.as_ref()),
        ),
        "",
        style.as_ref(),
        "\n",
    )
    .0
}

/// Insert a new item. Returns (path, 1-based line of the new item's open tag).
pub fn insert_item(
    model: &Model,
    placement: &Placement,
    item: &NewItem,
) -> Result<(PathBuf, usize)> {
    match placement {
        Placement::Append(path) => {
            let disk = OnDisk::read(path)?;
            let text = disk.text().to_string();
            let ft = model.file_type_for(path).ok_or_else(|| {
                err!(
                    NotAllowed,
                    "{} is not a file type the model knows",
                    path.display()
                )
            })?;
            let nl = line_ending(&text);
            // The style of the file's last item, when the model does not set one.
            let was = (!text.is_empty())
                .then(|| Doc::from_text(model, path, text.clone()))
                .transpose()?;
            let problems = was.as_ref().map_or(0, parse_problems);
            let style = match &was {
                None => ft.comment.clone().or(ft.layout().comment),
                Some(doc) => doc.new_style(doc.parsed.raw.last().map(|it| it.open.start)),
            };
            let mut out = text.clone();
            if !out.is_empty() {
                if !out.ends_with('\n') {
                    out.push_str(nl);
                }
                // A blank line below a YAML text that keeps them would be one more of it.
                let kept = |d: &Doc| {
                    d.format.name() == "yaml" && yaml::keeps_blank_lines(&out, &d.comments().0)
                };
                if !out.ends_with(&format!("{nl}{nl}"))
                    && out.trim() != ""
                    && !was.as_ref().is_some_and(kept)
                {
                    out.push_str(nl);
                }
            }
            let (block, _) = comment_block(
                &item_lines(
                    &ft.layout(),
                    ft.tags,
                    item,
                    avail(ft.line_width, "", style.as_ref()),
                ),
                "",
                style.as_ref(),
                nl,
            );
            out.push_str(&block);
            // Verify the result parses back to the new item before writing.
            let check = Doc::from_text(model, path, out.clone())?;
            let line = open_line(&out, written(model, &check, item, problems)?);
            let (out, _) = paired_in_doc_comments(&*check.format, &check.styles, Some(&text), &out)
                .ok_or_else(|| unpaired(path))?;
            let was = match was {
                Some(was) => was,
                None => Doc::from_text(model, path, text)?,
            };
            was.may_become(&out, model)?;
            write_checked(model, path, disk.was(), &out, check)?;
            Ok((path.clone(), line))
        }
        Placement::Before { path, id } => insert_before(model, path, id, item),
        Placement::AtLine { path, line, code } => {
            insert_at_line(model, path, *line, code.as_deref(), item)
        }
        Placement::Under { path, line, first } => {
            let doc = Doc::load(model, path)?;
            let at = under_at(model, &doc, *line, *first)?;
            let lines = item_lines(&doc.layout, doc.tags, item, doc.line_width);
            let (block, _) = comment_block(&lines, "", None, doc.nl);
            let out = put_at(&doc.text, at, &block, doc.nl);
            let check = Doc::from_text(model, path, out.clone())?;
            let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
            doc.save_checked(&out, model, check)?;
            Ok((path.clone(), line))
        }
        Placement::After { path, id } => {
            let mut doc = Doc::load(model, path)?;
            if doc.layout.markdown && doc.editable(id)?.close.is_some() {
                doc = ready_beside(model, doc, id)?;
            }
            let anchor = doc.item(id)?;
            let close = anchor.close.clone().ok_or_else(|| {
                err!(
                    NotAllowed,
                    "item {} is not terminated",
                    crate::scan::short_id(id)
                )
            })?;
            let le = doc.item_end(&close);
            let nl = doc.nl;
            let anchor_style = doc.style_at(anchor.open.start);
            // A block comment that stays open after the anchor is continued with the prefix
            // of the anchor's close tag line; otherwise the new item gets a comment of its own.
            let continues = match &anchor_style {
                Some(CommentStyle::Block { close: c, .. }) => doc.text[close.end..]
                    .find(c.as_str())
                    .is_some_and(|p| close.end + p > le),
                _ => false,
            };
            let open_prefix = doc.lines().prefix_at(anchor.open.start);
            let (prefix, style) = if doc.styles.is_empty() {
                (open_prefix, None)
            } else if continues {
                (doc.prefix_at(close.start), None)
            } else {
                let indent: String = open_prefix
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .collect();
                (indent, doc.new_style(Some(anchor.open.start)))
            };
            // A blank line separates the anchor from the new item: a comment line when both
            // are line comments, so that the comment stays one block.
            let blank_prefix = match &style {
                Some(CommentStyle::Line { marker }) => format!("{prefix}{marker}"),
                Some(CommentStyle::Block { .. }) => prefix.clone(),
                None => prefix.clone(),
            };
            // Right above the code the anchor is about, an empty line outside a comment would
            // take the anchor from it.
            let blank = match &style {
                Some(CommentStyle::Block { .. }) if code_after(&doc, &close).is_some() => {
                    String::new()
                }
                _ => join_lines(&[String::new()], &blank_prefix, nl),
            };
            let (at, lead) = if le < doc.text.len() {
                (le + 1, blank)
            } else {
                // The anchor ends the file without a final newline.
                (le, format!("{nl}{blank}"))
            };
            // A tag block that far in would be read as text.
            let tags = match doc.layout.markdown && !crate::parse::block_fits(&prefix, prefix.len())
            {
                true => TagStyle::Hidden,
                false => doc.tags,
            };
            let lines = item_lines(
                &doc.layout,
                tags,
                item,
                avail(doc.line_width, &prefix, style.as_ref()),
            );
            let (body, _) = comment_block(&lines, &prefix, style.as_ref(), nl);
            let mut out = doc.text.clone();
            out.insert_str(at, &format!("{lead}{body}"));
            not_in_a_macro(model, &doc, anchor, at, &out)?;
            let check = Doc::from_text(model, path, out.clone())?;
            let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
            doc.save_checked(&out, model, check)?;
            Ok((path.clone(), line))
        }
    }
}

/// Insert `item` before the item `id` of `path`: in Markdown separated by a blank line;
/// in a source file directly above `id`'s open tag, in its comment, a blank comment line
/// between them. When the tag shares the comment's opening line (`/** <tyr-item`), the new
/// item is a comment of its own before that one; after code on its line it is refused.
fn insert_before(model: &Model, path: &Path, id: &str, item: &NewItem) -> Result<(PathBuf, usize)> {
    let mut doc = Doc::load(model, path)?;
    if doc.layout.markdown && doc.editable(id)?.close.is_some() {
        doc = ready_beside(model, doc, id)?;
    }
    let anchor = doc.item(id)?;
    let mut out = doc.text.clone();
    if doc.layout.markdown {
        let at = doc.item_span(anchor).start;
        let lines = item_lines(&doc.layout, doc.tags, item, doc.line_width);
        let (body, _) = comment_block(&lines, "", None, doc.nl);
        out.insert_str(at, &format!("{body}{}", doc.nl));
    } else {
        let open = anchor.open.start;
        let ls = doc.text[..open]
            .rfind('\n')
            .map_or(doc.text.starts_with('\u{feff}') as usize * 3, |p| p + 1);
        let raw = doc.lines().prefix(ls, open);
        let indent: String = raw.chars().take_while(|c| c.is_whitespace()).collect();
        let p = raw.trim();
        let opener = doc.styles.iter().find(|s| match s {
            CommentStyle::Block { open, .. } => p == open,
            CommentStyle::Line { .. } => false,
        });
        let in_comment = p.is_empty()
            || p == "*"
            || doc
                .styles
                .iter()
                .any(|s| matches!(s, CommentStyle::Line { marker } if marker == p));
        let body = if let Some(style) = opener {
            // The tag opens its comment: the new item gets a comment of its own.
            let lines = item_lines(
                &doc.layout,
                doc.tags,
                item,
                avail(doc.line_width, &indent, Some(style)),
            );
            comment_block(&lines, &indent, Some(style), doc.nl).0
        } else if in_comment {
            let prefix = doc.lines().continuation_prefix(open);
            let mut lines = item_lines(
                &doc.layout,
                doc.tags,
                item,
                avail(doc.line_width, &prefix, None),
            );
            lines.push(String::new());
            join_lines(&lines, &prefix, doc.nl)
        } else {
            let name = doc
                .parsed
                .items
                .iter()
                .find(|i| i.id == canonical_id(id))
                .map_or_else(
                    || crate::scan::short_id(id).to_string(),
                    |i| crate::graph::key_in(model, i).unwrap_or_else(|| i.short_id().to_string()),
                );
            let what = if doc.styles.iter().any(|s| p.starts_with(s.name())) {
                "text"
            } else {
                "code"
            };
            bail!(
                InvalidInput,
                "item {name}'s tag follows {what} on its line, so nothing goes before it in its comment; put the new item `after` it, or above code at a `line`"
            );
        };
        out.insert_str(ls, &body);
        not_in_a_macro(model, &doc, anchor, ls, &out)?;
    }
    let check = Doc::from_text(model, path, out.clone())?;
    let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
    doc.save_checked(&out, model, check)?;
    Ok((path.to_path_buf(), line))
}

/// Refuse `out`, the source file `doc` with a new item at `at`, next to `anchor`, where that would
/// end what the line above goes on with, such as a macro.
fn not_in_a_macro(model: &Model, doc: &Doc, anchor: &RawItem, at: usize, out: &str) -> Result<()> {
    let starts = line_starts(&doc.text);
    let goes_on = |k: usize| {
        let above = line_at(&doc.text, starts[k]).trim_end();
        leaving::goes_on(doc.format.name(), above)
            && !in_string(&doc.comments().0, starts[k] + above.len() - 1)
    };
    let below = starts.partition_point(|s| *s < at);
    let Some(last) = below.checked_sub(1).filter(|k| goes_on(*k)) else {
        return Ok(());
    };
    if leaving::code_differs(&*doc.format, &doc.text, out).is_none() {
        return Ok(());
    }
    // A line that ends within a comment goes on too.
    let in_comment = |k: usize| in_string(&doc.comments().0, starts[k + 1] - 1);
    let above = (0..last).rev();
    let first = above.take_while(|k| goes_on(*k) || in_comment(*k)).last();
    let first = first.unwrap_or(last) + 1;
    bail!(
        NotAllowed,
        "{} stands in code that goes on over several lines, such as a macro (line {} of {} ends in \\), and a comment next to it would end that; put the new item above its first line, with `line` {first}",
        moving::name_in(model, doc, anchor),
        last + 1,
        model.rel_path(&doc.path)
    )
}

/// The start of every line of `text` (a final newline starts no line).
pub(super) fn line_starts(text: &str) -> Vec<usize> {
    // The first line starts after a byte-order mark, which stays first.
    let mut v = vec![if text.starts_with('\u{feff}') { 3 } else { 0 }];
    v.extend(
        text.match_indices('\n')
            .map(|(p, _)| p + 1)
            .filter(|&p| p < text.len()),
    );
    if text.is_empty() {
        v.clear();
    }
    v
}

/// The line of `text` starting at `ls`, without its line ending.
pub(super) fn line_at(text: &str, ls: usize) -> &str {
    let le = text[ls..].find('\n').map_or(text.len(), |p| ls + p);
    text[ls..le].trim_end_matches('\r')
}

/// Does the line at `ls` start (after its indentation) in one of `comments`, which stand in
/// their order in the file?
pub(super) fn comment_line(text: &str, comments: &[Range<usize>], ls: usize) -> bool {
    let line = line_at(text, ls);
    let first = ls + (line.len() - line.trim_start().len());
    let next = comments.partition_point(|r| r.end <= first);
    comments.get(next).is_some_and(|r| r.start <= first)
}

/// Is `line` an attribute or a decorator that belongs to the code below it: `#[…]` (Rust),
/// `@name` (Python, Java, TypeScript), `[Name]` (C#), `template <…>` (C++)? Not one with its
/// code on the same line.
pub(super) fn attribute_line(line: &str) -> bool {
    let t = line.trim();
    // `["a", 1]` is a list.
    let named = |c: char| c.is_alphabetic() || c == '_';
    if t.starts_with('[') && t.ends_with(']') && t.trim_start_matches('[').starts_with(named) {
        return true;
    }
    if t.starts_with("template") && t[8..].trim_start().starts_with('<') && t.ends_with('>') {
        return true;
    }
    let rest = after_attributes(t);
    rest.len() < t.len()
        && (rest.is_empty() || ["//", "/*", "#"].iter().any(|c| rest.starts_with(c)))
}

/// `t` (trimmed) without the attributes and decorators it starts with: `fn a() {}` of
/// `#[test] fn a() {}`. Nothing is left of one that goes on below its line.
pub(super) fn after_attributes(mut t: &str) -> &str {
    loop {
        let decorator = t.starts_with('@') && t.len() > 1;
        if !decorator && !t.starts_with("#[") && !t.starts_with("#![") {
            return t;
        }
        let (mut depth, mut quote, mut escaped) = (0usize, None, false);
        let mut end = t.len();
        for (i, c) in t.char_indices() {
            if let Some(q) = quote {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    _ if c == q => quote = None,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => quote = Some(c),
                '\'' if decorator => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && !decorator {
                        end = i + 1;
                        break;
                    }
                }
                // `@Test (…)` too.
                c if decorator
                    && depth == 0
                    && c.is_whitespace()
                    && !t[i..].trim_start().starts_with('(') =>
                {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        t = t[end..].trim_start();
    }
}

/// An attribute, a decorator or a template's head of a source file, with its arguments, which
/// may go on over several lines (`@pytest.mark.parametrize(` … `)`), and those that follow it
/// on its last line. Lines count from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Attribute {
    pub first: usize,
    pub last: usize,
    /// Its code starts on its last line: `#[test] fn a() {}`.
    pub code: bool,
}

/// Every [`Attribute`] of the source file `doc`, in their order; `starts` are its lines.
pub(super) fn attributes_of(doc: &TextLines, starts: &[usize]) -> Vec<Attribute> {
    let text = doc.text;
    let (comments, strings) = doc.comments();
    let csharp = doc.format.name() == "csharp";
    // One that never ends is looked for to the file's end once; those after it only so many
    // lines on, or a file of them would take the square of its length.
    const NEAR: usize = 200;
    let mut unclosed = false;
    let mut out: Vec<Attribute> = Vec::new();
    let mut k = 0;
    while k < starts.len() {
        let (first, line) = (k, line_at(text, starts[k]));
        k += 1;
        let t = line.trim_start().trim_start_matches('\u{feff}');
        // Cheap first: most lines start none.
        if !(t.starts_with(['@', '#', '[']) || t.starts_with("template"))
            || comment_line(text, comments, starts[first])
            || in_string(strings, starts[first])
        {
            continue;
        }
        let mut at = starts[first] + (line.len() - t.len());
        let begun = at;
        let until = match unclosed {
            true => starts.get(first + NEAR).copied().unwrap_or(text.len()),
            false => text.len(),
        };
        while let Some(end) = attribute_end(&text[..until], comments, strings, at, csharp) {
            at = end + (line_at(text, end).len() - line_at(text, end).trim_start().len());
        }
        let last = starts.partition_point(|&s| s <= at) - 1;
        let rest = line_at(text, at);
        if at > begun {
            let code = !rest.is_empty() && !comment_line(text, comments, at);
            out.push(Attribute { first, last, code });
            k = last + 1;
            continue;
        }
        unclosed |= attribute_kind(t, csharp).is_some();
        if attribute_line(line) {
            // One whose arguments never end, or `[…]` on one line.
            let (last, code) = (first, false);
            out.push(Attribute { first, last, code });
        }
    }
    out
}

/// Whether the line of code at `ls` starts inside one of the string literals `strings`.
pub(super) fn in_string(strings: &[Range<usize>], ls: usize) -> bool {
    let next = strings.partition_point(|r| r.end <= ls);
    strings.get(next).is_some_and(|r| r.start < ls)
}

/// What an [`Attribute`] is written as: `@name(…)`, `template <…>`, `#[…]`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Decorator,
    Template,
    Bracket,
}

/// What of these `t` starts with. `[…]` is one in C# alone (`csharp`): elsewhere a list may
/// start so.
fn attribute_kind(t: &str, csharp: bool) -> Option<Kind> {
    if t.starts_with('@') && t[1..].starts_with(|c: char| !c.is_whitespace()) {
        return Some(Kind::Decorator);
    }
    if t.strip_prefix("template")
        .is_some_and(|t| t.trim_start().starts_with('<'))
    {
        return Some(Kind::Template);
    }
    let bracket = t.starts_with("#[") || t.starts_with("#![") || (csharp && t.starts_with('['));
    bracket.then_some(Kind::Bracket)
}

/// Where the attribute, decorator or template's head ends that starts at `at`, its brackets
/// counted outside comments and strings; `None` when none starts there, or it never ends.
fn attribute_end(
    text: &str,
    comments: &[Range<usize>],
    strings: &[Range<usize>],
    at: usize,
    csharp: bool,
) -> Option<usize> {
    let t = &text[at..];
    let kind = attribute_kind(t, csharp)?;
    let (decorator, template) = (kind == Kind::Decorator, kind == Kind::Template);
    let bracket = kind == Kind::Bracket;
    // Past the comment or string that starts at `i`.
    let past = |ranges: &[Range<usize>], i: usize| {
        let r = ranges.get(ranges.partition_point(|r| r.end <= i))?;
        (r.start <= i).then_some(r.end)
    };
    // The brackets open at `i`. `<` and `>` are some in a template's head alone, and there not
    // among others: `(N > 4)` compares.
    let mut open: Vec<char> = Vec::new();
    // The first `>` of a template's head that ends its line: where it ends when one of its `<`
    // compares, `bool = N < 8>`, and code of what it is the head of follows instead of a `>`.
    let mut ends = None;
    let mut i = at;
    while i < text.len() {
        #[cfg(test)]
        crate::growth::step();
        if let Some(end) = past(comments, i).or_else(|| past(strings, i)) {
            i = end;
            continue;
        }
        let c = text[i..].chars().next()?;
        if template && matches!(c, ';' | '{') && open.last() == Some(&'<') {
            match (c, ends) {
                (_, Some(end)) => return Some(end),
                (';', None) => return None,
                _ => {}
            }
        }
        match c {
            '(' | '[' | '{' => open.push(c),
            ')' | ']' | '}' => {
                // The end of what it stands in: `@a` as the last of a list.
                if open.pop().is_none() {
                    return Some(i);
                }
                if open.is_empty() && bracket {
                    return Some(i + 1);
                }
            }
            '<' | '>' if template && open.last().is_none_or(|&o| o == '<') => {
                let next = text[i + 1..].chars().next();
                match c {
                    // `N <= 8`, `1 << N`, `N >= 8`, `->`.
                    '<' if matches!(next, Some('=' | '<')) => i += 1,
                    '>' if next == Some('=') || text[..i].ends_with(['-', '=']) => {}
                    '<' => open.push(c),
                    _ => {
                        open.pop();
                        if open.is_empty() {
                            return Some(i + 1);
                        }
                        if open.iter().all(|&o| o == '<') && line_at(text, i + 1).trim().is_empty()
                        {
                            ends = ends.or(Some(i + 1));
                        }
                    }
                }
            }
            // `@Test (…)` too.
            c if decorator
                && open.is_empty()
                && c.is_whitespace()
                && !line_at(text, i).trim_start().starts_with('(') =>
            {
                return Some(i);
            }
            _ => {}
        }
        i += c.len_utf8();
    }
    (decorator && open.is_empty()).then_some(text.len())
}

/// Where the head of a template that starts at `at` ends: `template <…>`.
pub(super) fn template_end(
    text: &str,
    comments: &[Range<usize>],
    strings: &[Range<usize>],
    at: usize,
) -> Option<usize> {
    (attribute_kind(&text[at..], false)? == Kind::Template)
        .then(|| attribute_end(text, comments, strings, at, false))?
}

/// The attributes and decorators over the code on line `k` (0-based), the nearest first; the
/// one that `k` is a line of is one of them.
pub(super) fn attributes_over(attributes: &[Attribute], k: usize) -> Vec<Attribute> {
    let mut n = attributes.partition_point(|a| a.first <= k);
    let mut out: Vec<Attribute> = Vec::new();
    while let Some(a) = n.checked_sub(1).map(|n| attributes[n]) {
        let next = out.last().map_or(k, |a| a.first);
        let holds = out.is_empty() && a.last >= k;
        if !holds && (a.last + 1 != next || a.code) {
            break;
        }
        out.push(a);
        n -= 1;
    }
    out
}

/// The first line (0-based) of the code on line `k`: that of the attributes and decorators
/// directly over it.
pub(super) fn code_top(attributes: &[Attribute], k: usize) -> usize {
    attributes_over(attributes, k).last().map_or(k, |a| a.first)
}

/// Where the pieces of code of a source file start: its attributes, and in C and C++ its
/// declarations. The one rule for every item put above code, and every place offered.
pub(super) struct Codes {
    pub attributes: Vec<Attribute>,
    declared: Option<Declarations>,
}

impl Codes {
    pub(super) fn of(doc: &TextLines, starts: &[usize]) -> Codes {
        let (comments, strings) = doc.comments();
        let c = matches!(doc.format.name(), "c" | "cpp");
        Codes {
            attributes: attributes_of(doc, starts),
            declared: c.then(|| Declarations::of(doc.text, starts, comments, strings)),
        }
    }

    /// What the code on line `k` (0-based) belongs to: in C and C++ the whole declaration or
    /// statement, elsewhere the line with the attributes and decorators directly over it.
    pub(super) fn at(
        &self,
        doc: &TextLines,
        starts: &[usize],
        k: usize,
    ) -> Result<Declared, Unclear> {
        let declared = self.declared.as_ref();
        let found = declared.and_then(|d| d.at(doc.text, starts, &doc.comments().0, k));
        found.unwrap_or_else(|| {
            Ok(Declared {
                first: code_top(&self.attributes, k),
                line: k,
                code: line_at(doc.text, starts[k]).to_string(),
                maybe: None,
            })
        })
    }

    /// Whether line `k` is the one that names its code, known without reading all of it.
    pub(super) fn names(&self, starts: &[usize], k: usize) -> bool {
        (self.declared.as_ref()).is_none_or(|d| d.names(starts, k))
    }

    /// The name of the code whose own line is `k` ([`code_name`]).
    pub(super) fn name(&self, doc: &TextLines, starts: &[usize], k: usize) -> String {
        match self.at(doc, starts, k) {
            Ok(d) if d.line == k => code_name(&d.code),
            _ => code_name(line_at(doc.text, starts[k])),
        }
    }
}

/// Refuse the item `id` of `path` when nothing may be put next to it.
pub fn check_anchor(model: &Model, path: &Path, id: &str) -> Result<()> {
    Doc::load(model, path)?.editable(id).map(drop)
}

/// Refuse what [`insert_item`] cannot place an item above: Markdown, a line past the end, a
/// blank line and a line in a comment or a string of the source file `path`; and other code
/// than `code` there, as it was read ([`AsRead::code`]).
/// Answers the line that names the code ([`Declared::line`]), 1-based: `line` itself but in C
/// and C++, where a declaration may take several.
pub fn check_code_line(
    model: &Model,
    path: &Path,
    line: usize,
    code: Option<&str>,
) -> Result<usize> {
    let (.., declared) = code_line(model, &Doc::load(model, path)?, path, line, code)?;
    Ok(declared.line + 1)
}

/// Whether each of the items `ids` stands above the first line of the code on `line` (1-based)
/// of the source file at `path`, not among its lines.
pub fn above_code(model: &Model, path: &Path, ids: &[String], line: usize) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let (starts, _, declared) = code_line(model, &doc, path, line, None)?;
    for id in ids {
        if doc.item(id)?.open.start > starts[declared.first] {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The lines of a source file, to tell the code on one from other code that reads the same.
pub(super) struct AsRead<'a> {
    text: &'a str,
    starts: &'a [usize],
    /// How many lines read so.
    equal: std::collections::HashMap<&'a str, usize>,
    /// For each line the one around it: the nearest above, no comment, that is less indented.
    around: Vec<Option<usize>>,
    /// The number of each line together with all those around it, equal where all read the
    /// same, and how many lines have it.
    numbers: Vec<usize>,
    with: Vec<usize>,
}

impl<'a> AsRead<'a> {
    pub fn of(doc: &'a Doc, starts: &'a [usize]) -> AsRead<'a> {
        let comments = &doc.comments().0;
        let mut out = AsRead {
            text: &doc.text,
            starts,
            equal: Default::default(),
            around: Vec::with_capacity(starts.len()),
            numbers: Vec::with_capacity(starts.len()),
            with: Vec::new(),
        };
        let mut known = std::collections::HashMap::new();
        let mut open: Vec<(usize, usize)> = Vec::new();
        for (k, &ls) in starts.iter().enumerate() {
            let line = line_at(out.text, ls);
            let words = out.line(k);
            let indent = line.len() - line.trim_start().len();
            let code = !words.is_empty() && !comment_line(out.text, comments, ls);
            if code {
                while open.last().is_some_and(|o| o.0 >= indent) {
                    open.pop();
                }
            }
            let around = open.last().map(|o| o.1).filter(|_| code);
            *out.equal.entry(words).or_default() += 1;
            let next = out.with.len();
            let n = *known
                .entry((around.map(|k| out.numbers[k]), words))
                .or_insert(next);
            if n == next {
                out.with.push(0);
            }
            out.with[n] += 1;
            out.numbers.push(n);
            out.around.push(around);
            if code {
                open.push((indent, k));
            }
        }
        out
    }

    fn line(&self, k: usize) -> &'a str {
        let line = line_at(self.text, self.starts[k]);
        line.trim_start_matches('\u{feff}').trim()
    }

    /// The line `k` (0-based) below all those around it, the outermost first.
    fn whole(&self, k: usize) -> String {
        let mut lines = vec![self.line(k)];
        let mut at = k;
        while let Some(k) = self.around[at] {
            lines.push(self.line(k));
            at = k;
        }
        lines.reverse();
        lines.join("\n")
    }

    /// What tells the code on the line `k` (0-based) from all other in the file: that line,
    /// not indented; where others read so, below the lines around it; where that is there
    /// twice too, the hash of the file, since nothing tells which is which once it changes.
    pub fn code(&self, k: usize) -> String {
        if self.equal[self.line(k)] == 1 {
            self.line(k).to_string()
        } else if self.with[self.numbers[k]] == 1 {
            self.whole(k)
        } else {
            crate::scan::text_hash(self.text)
        }
    }
}

/// Refuse the `line` of `rel` whose code is another than `was`, as it was read
/// ([`AsRead::code`]), saying what stands there now and where that code is. Only the
/// indentation may differ. A line that others read like is told by those around it alone.
fn still_there(doc: &Doc, starts: &[usize], rel: &str, line: usize, was: &str) -> Result<()> {
    let read = AsRead::of(doc, starts);
    let was: Vec<&str> = was.trim().lines().map(str::trim).collect();
    let (whole, was) = (was.join("\n"), was.last().copied().unwrap_or_default());
    let k = line.checked_sub(1).filter(|k| *k < starts.len());
    let now = k.map(|k| read.line(k));
    let code = k.map(|k| read.code(k)).unwrap_or_default();
    // Read below the lines around it, and the only one that reads so by now.
    let alone = |k: usize| read.equal[read.line(k)] == 1 && read.whole(k) == whole;
    if now.is_some() && code == whole || k.is_some_and(alone) {
        return Ok(());
    }
    let short = |t: &str| {
        let cut: String = t.chars().take(80).collect();
        let more = if t.chars().count() > 80 { "…" } else { "" };
        format!("`{cut}{more}`")
    };
    let changed = crate::api::CHANGED_SINCE_READ;
    if now == Some(was) {
        let what = match code.contains('\n') {
            true => format!(
                "give the lines around it too ({})",
                short(&code.replace('\n', " / "))
            ),
            false => "leave out the code expected there".to_string(),
        };
        bail!(
            Conflict,
            "line {line} of {rel}{changed}: {} may be another one now, {} lines read so: read the file again, or {what}",
            short(was),
            read.equal[was]
        );
    }
    let now = match now {
        Some("") => "is blank now".to_string(),
        Some(now) => format!("holds {} now", short(now)),
        None => "is past the end of the file now".to_string(),
    };
    let at: Vec<usize> = (1..=starts.len())
        .filter(|l| read.line(l - 1) == was)
        .collect();
    let found = match at[..] {
        [] => "which the file no longer has: read the file again".to_string(),
        [l] => format!("which is on line {l} now"),
        [l, ..] => format!("which is there {} times now, first on line {l}", at.len()),
    };
    bail!(
        Conflict,
        "line {line} of {rel}{changed}: it {now}, not {}, {found}",
        short(was)
    )
}

/// The starts of the lines of `doc`, its comments, and what the code on `line` belongs to, when
/// it is one of code, and still `code`, where that is given.
fn code_line(
    model: &Model,
    doc: &Doc,
    path: &Path,
    line: usize,
    code: Option<&str>,
) -> Result<(Vec<usize>, Vec<Range<usize>>, Declared)> {
    let rel = model.rel_path(path);
    if doc.layout.markdown {
        bail!(
            InvalidInput,
            "`line` places an item above code in a source file; in a Markdown file put it `before` or `after` an item"
        );
    }
    let starts = line_starts(&doc.text);
    if let Some(code) = code {
        still_there(doc, &starts, &rel, line, code)?;
    }
    if line == 0 || line > starts.len() {
        bail!(
            InvalidInput,
            "line {line} is past the end of {rel}, which has {} lines",
            starts.len()
        );
    }
    let (comments, strings) = doc.comments();
    let ls = starts[line - 1];
    if line_at(&doc.text, ls).trim().is_empty() {
        bail!(
            InvalidInput,
            "line {line} of {rel} is blank: give the line of the code the item is about"
        );
    }
    if comment_line(&doc.text, comments, ls) {
        bail!(
            InvalidInput,
            "line {line} of {rel} is in a comment: give the line of the code the item is about, or put the item `before` or `after` an item of that comment"
        );
    }
    if in_string(strings, ls) {
        bail!(
            InvalidInput,
            "line {line} of {rel} is inside a string: give the line of the code the item is about"
        );
    }
    if doc.format.name() == "yaml"
        && let Some(what) = yaml::in_a_text(&doc.text, comments, ls..ls)
    {
        bail!(
            NotAllowed,
            "line {line} of {rel} is inside a text of the file: {what}, which a comment would change; give the line of the key or entry the text belongs to"
        );
    }
    let codes = Codes::of(&doc.lines(), &starts);
    let declared = codes.at(&doc.lines(), &starts, line - 1).map_err(|why| match why {
        Unclear::InIf(first) => err!(
            NotAllowed,
            "line {line} of {rel} goes on with code that starts on line {0}, inside an `#if` that ends before it, so tyr cannot tell where all of it starts; give line {0}, or put the item there in an editor",
            first + 1
        ),
        Unclear::Body => err!(
            NotAllowed,
            "line {line} of {rel} opens a body, and tyr cannot tell of what; give the first line of that code"
        ),
    })?;
    // Between a line that goes on and the next, a comment would take that from it.
    if let Some(k) = declared.first.checked_sub(1)
        && let above = line_at(&doc.text, starts[k]).trim_end()
        && leaving::goes_on(doc.format.name(), above)
        && !comment_line(&doc.text, comments, starts[k])
        // In C and C++ a `//` comment goes on too.
        && (matches!(doc.format.name(), "c" | "cpp")
            || !in_string(comments, starts[k] + above.len() - 1))
    {
        bail!(
            NotAllowed,
            "line {} of {rel} goes on from the line above it, which ends in \\; give the first line of that code",
            declared.first + 1
        );
    }
    Ok((starts, comments.clone(), declared))
}

/// Insert `item` above the code at `line` (1-based) of the source file `path`: above the
/// attributes and decorators directly over it, in C and C++ above all of its declaration. When an item's comment ends directly
/// above, the new item joins that comment at its end (as `after` that item); otherwise it
/// gets a comment of its own, indented as the code. Refused: Markdown, a line past the end,
/// a blank line and a line in a comment, and other code there than `code`.
fn insert_at_line(
    model: &Model,
    path: &Path,
    line: usize,
    code: Option<&str>,
    item: &NewItem,
) -> Result<(PathBuf, usize)> {
    let doc = Doc::load(model, path)?;
    let (starts, comments, declared) = code_line(model, &doc, path, line, code)?;
    let k = declared.first;
    let at = starts[k];
    // An item whose comment ends directly above: the new item joins it.
    let above = doc
        .parsed
        .raw
        .iter()
        .filter_map(|it| it.close.as_ref().map(|c| (it, c.end)))
        .filter(|(_, end)| *end <= at)
        .max_by_key(|(_, end)| *end)
        // Not one in a comment after code on its line.
        .filter(|(it, _)| {
            let ls = doc.text[..it.open.start].rfind('\n').map_or(0, |p| p + 1);
            comment_line(&doc.text, &comments, ls)
        });
    if let Some((it, end)) = above {
        let between = &doc.text[end..at];
        let mut rows = between.split('\n');
        let rest = rows.next().unwrap_or_default().trim();
        let closer = |t: &str| {
            t.is_empty()
                || doc
                    .styles
                    .iter()
                    .any(|s| matches!(s, CommentStyle::Block { close, .. } if close == t))
        };
        let middle: Vec<&str> = rows.collect();
        let next_to = match middle.split_last() {
            // `between` ends at the start of line `at`: its last piece is empty.
            Some((_, mid)) => {
                mid.len() <= 1 && mid.iter().all(|m| !m.trim().is_empty() && closer(m.trim()))
            }
            None => false,
        };
        if closer(rest)
            && next_to
            && let Some(id) = it.attr("id")
        {
            return insert_item(
                model,
                &Placement::After {
                    path: path.to_path_buf(),
                    id: id.to_string(),
                },
                item,
            );
        }
    }
    if let Some(out) = join_doc_comment(&doc, &comments, &starts, k, item) {
        let check = Doc::from_text(model, path, out.clone())?;
        let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
        doc.save_checked(&out, model, check)?;
        return Ok((path.to_path_buf(), line));
    }
    let indent: String = line_at(&doc.text, at)
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect();
    let near = doc
        .parsed
        .raw
        .iter()
        .rev()
        .find(|it| it.open.start < at)
        .or(doc.parsed.raw.first())
        .map(|it| it.open.start);
    let style = doc.new_style(near);
    let lines = item_lines(
        &doc.layout,
        doc.tags,
        item,
        avail(doc.line_width, &indent, style.as_ref()),
    );
    let (body, _) = comment_block(&lines, &indent, style.as_ref(), doc.nl);
    let mut out = doc.text.clone();
    out.insert_str(at, &body);
    let check = Doc::from_text(model, path, out.clone())?;
    let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
    doc.save_checked(&out, model, check)?;
    Ok((path.to_path_buf(), line))
}

/// The text with `item` joined to the end of the documentation comment holding no item
/// that ends directly above line `k` (0-based) of `starts`: in its style, after a blank
/// comment line, so that the code's description keeps its summary and the item is a
/// paragraph of its own. A format without documentation comments (`#`) counts every
/// comment as one. `None` when no such comment is there.
fn join_doc_comment(
    doc: &Doc,
    comments: &[Range<usize>],
    starts: &[usize],
    k: usize,
    item: &NewItem,
) -> Option<String> {
    let text = &doc.text;
    if k == 0 || !comment_line(text, comments, starts[k - 1]) {
        return None;
    }
    let first = |ls: usize| {
        let l = line_at(text, ls);
        ls + (l.len() - l.trim_start().len())
    };
    let r = comments
        .iter()
        .find(|r| r.contains(&first(starts[k - 1])))?;
    // The comment's style: the longest marker or opener it starts with.
    let style = doc
        .styles
        .iter()
        .filter(|s| text[r.start..].starts_with(s.name()))
        .max_by_key(|s| s.name().len())?
        .clone();
    let any_doc = doc.styles.iter().any(CommentStyle::is_doc);
    // Not a comment about something else: inner docs (`//!`, `/*!`, the module's).
    if (any_doc && !style.is_doc()) || style.name().ends_with('!') {
        return None;
    }
    // The whole comment: a run of line comments, or the block.
    let mut top = k - 1;
    if matches!(style, CommentStyle::Line { .. }) {
        while top > 0 && comment_line(text, comments, starts[top - 1]) {
            top -= 1;
        }
    }
    let begin = starts[top].min(r.start);
    // Nor a shebang or an encoding line.
    if (top..k).any(|j| {
        let l = line_at(text, starts[j]).trim_start();
        l.starts_with("#!") || (l.starts_with('#') && l.contains("coding"))
    }) {
        return None;
    }
    if doc
        .parsed
        .raw
        .iter()
        .any(|it| begin <= it.open.start && it.open.start < starts[k])
    {
        return None;
    }
    let bl = text[..begin].rfind('\n').map_or(0, |p| p + 1);
    let indent: String = line_at(text, bl)
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect();
    let prefix = line_prefix(&indent, Some(&style));
    let mut lines = vec![String::new()];
    lines.extend(item_lines(
        &doc.layout,
        doc.tags,
        item,
        avail(doc.line_width, &prefix, None),
    ));
    let body = join_lines(&lines, &prefix, doc.nl);
    let mut out = text.clone();
    match &style {
        CommentStyle::Line { .. } => out.insert_str(starts[k], &body),
        CommentStyle::Block { close, star, .. } => {
            let c = r.end.checked_sub(close.len())?;
            let cls = text[..c].rfind('\n').map_or(0, |p| p + 1);
            if text[cls..c].trim().is_empty() {
                out.insert_str(cls, &body);
            } else {
                // The closer ends a line of text: it goes on a line of its own.
                let end = text[..c].trim_end().len();
                let tail = if *star {
                    format!("{indent} ")
                } else {
                    indent.clone()
                };
                out.replace_range(end..c, &format!("{}{body}{tail}", doc.nl));
            }
        }
    }
    Some(out)
}

/// The code on line `t` as `code_below` names it: cut before its arguments, body, type or
/// value (at `(`, `{`, `:` but not `::`, `=`, `;`); a macro call in capitals keeps its
/// arguments (`TEST_F(Suite, Name)`).
fn name_of_code(t: &str) -> &str {
    let b = t.as_bytes();
    let at = (0..b.len()).find(|&i| match b[i] {
        b'(' | b'{' | b'=' | b';' => true,
        b':' => b.get(i + 1) != Some(&b':') && (i == 0 || b[i - 1] != b':'),
        _ => false,
    });
    let Some(p) = at else { return t };
    let name = t[..p].trim_end();
    let macro_call = b[p] == b'('
        && !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_');
    match (macro_call, t[p..].find(')')) {
        (true, Some(q)) => &t[..p + q + 1],
        _ if name.is_empty() => t,
        _ => name,
    }
}

/// The code a source file's item `id` is about: the first line of code below its comment
/// (and the items' comments and the attributes that follow it), cut before its arguments
/// or body (`fn show_and_trace`); `None` in Markdown, or when a blank line or the file's
/// end comes first.
pub fn code_below(model: &Model, path: &Path, id: &str) -> Result<Option<String>> {
    // Known without reading the file again: Markdown has no code.
    if model.file_type_for(path).is_some_and(|ft| ft.is_markdown()) {
        return Ok(None);
    }
    let doc = Doc::load(model, path)?;
    let it = doc.item(id)?;
    let Some(close) = &it.close else {
        return Ok(None);
    };
    let (lines, starts) = (doc.lines(), line_starts(&doc.text));
    let codes = Codes::of(&lines, &starts);
    let below = code_below_tag(&lines, &starts, &codes, close);
    Ok(below.map(|ls| codes.name(&lines, &starts, starts.partition_point(|&s| s <= ls) - 1)))
}

/// What to say of the place of the item `id` of the C or C++ file at `path`: a macro right
/// above it that may be a part of the code below, which only the macro's definition tells.
pub fn unsure_above(model: &Model, path: &Path, id: &str) -> Result<Option<String>> {
    if model.file_type_for(path).is_some_and(|ft| ft.is_markdown()) {
        return Ok(None);
    }
    let doc = Doc::load(model, path)?;
    let (lines, starts) = (doc.lines(), line_starts(&doc.text));
    let codes = Codes::of(&lines, &starts);
    let close = doc.item(id)?.close.clone();
    let below = close.and_then(|close| code_below_tag(&lines, &starts, &codes, &close));
    let Some(k) = below.map(|ls| starts.partition_point(|&s| s <= ls) - 1) else {
        return Ok(None);
    };
    let of = codes.at(&lines, &starts, k).ok().and_then(|d| d.maybe);
    Ok(of.map(|m| {
        format!(
            "`{}` on line {} may be a part of `{}`; the item stands between them: if it is one, move the item above line {}",
            code_name(line_at(&doc.text, starts[m])),
            m + 1,
            codes.name(&lines, &starts, k),
            m + 1
        )
    }))
}

/// The text of a source file below an item's comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Below {
    /// The 1-based line it starts on.
    pub line: usize,
    pub text: String,
    /// Where its comments and its string literals stand, in bytes of `text`.
    pub comments: Vec<Range<usize>>,
    pub strings: Vec<Range<usize>>,
}

/// The text below the comment of item `id` (and the items' comments right after it); `None`
/// in Markdown and at the file's end. What of it is the item's code:
/// [`crate::api::review::card::code`].
pub fn text_below(model: &Model, path: &Path, id: &str) -> Result<Option<Below>> {
    if model.file_type_for(path).is_some_and(|ft| ft.is_markdown()) {
        return Ok(None);
    }
    let doc = Doc::load(model, path)?;
    let it = doc.item(id)?;
    let Some(close) = &it.close else {
        return Ok(None);
    };
    let (comments, strings) = doc.comments();
    let mut ls = doc.line_end(comment_end(comments, close)) + 1;
    while ls < doc.text.len() && comment_line(&doc.text, comments, ls) {
        ls = doc.line_end(ls) + 1;
    }
    let Some(below) = doc.text.get(ls..).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let from_here = |ranges: &[Range<usize>]| {
        (ranges.iter().filter(|r| r.start >= ls))
            .map(|r| r.start - ls..r.end - ls)
            .collect()
    };
    Ok(Some(Below {
        line: doc.text[..ls].matches('\n').count() + 1,
        text: below.to_string(),
        comments: from_here(comments),
        strings: from_here(strings),
    }))
}

/// Where the comment ends that holds an item's closing tag `close`; the tag's own end when
/// it stands in none. `comments` stand in their order.
fn comment_end(comments: &[Range<usize>], close: &Range<usize>) -> usize {
    let at = comments.partition_point(|r| r.end <= close.start);
    let holds = comments.get(at).filter(|r| r.start <= close.start);
    holds.map_or(close.end, |r| r.end.max(close.end))
}

/// Where the line of code starts that an item closed at `close` stands above, as
/// [`code_below`] finds it.
pub(super) fn code_after(doc: &Doc, close: &Range<usize>) -> Option<usize> {
    let (lines, starts) = (doc.lines(), line_starts(&doc.text));
    code_below_tag(&lines, &starts, &Codes::of(&lines, &starts), close)
}

/// [`code_after`] with the file's lines and [`Codes`], for many items of one file. In C and C++
/// the line that names the declaration there.
pub(super) fn code_below_tag(
    doc: &TextLines,
    starts: &[usize],
    codes: &Codes,
    close: &Range<usize>,
) -> Option<usize> {
    let from = doc.line_end(comment_end(&doc.comments().0, close)) + 1;
    code_from(doc, starts, codes, from, close.end).ok()
}

/// The code that what stands above the line at `from` is about, past the comments and
/// attributes there: the line that names it, of a declaration that starts below `above`.
/// `Err` where a blank line or the file's end comes first.
pub(super) fn code_from(
    doc: &TextLines,
    starts: &[usize],
    codes: &Codes,
    from: usize,
    above: usize,
) -> Result<usize, usize> {
    let comments = &doc.comments().0;
    let mut ls = from;
    while ls < doc.text.len() {
        #[cfg(test)]
        crate::growth::step();
        let line = line_at(doc.text, ls);
        if line.trim().is_empty() {
            return Err(ls);
        }
        if !comment_line(doc.text, comments, ls) {
            let k = starts.partition_point(|&s| s <= ls) - 1;
            // All of the declaration stands below the item, not only what is left of it.
            let named = |k: usize| match codes.at(doc, starts, k) {
                Ok(d) if starts[d.first] > above => starts[d.line],
                _ => starts[k],
            };
            let attributes = &codes.attributes;
            let n = attributes.partition_point(|a| a.first < k);
            match attributes.get(n).filter(|a| a.first == k) {
                None => return Ok(named(k)),
                Some(a) if a.code => return Ok(named(a.last)),
                // Past its arguments.
                Some(a) => ls = starts[a.last],
            }
        }
        ls = doc.line_end(ls) + 1;
    }
    Err(doc.text.len())
}

/// The code of `line` behind the end of an attribute's arguments: `void a()` of `) void a()`.
pub(super) fn after_arguments(line: &str) -> &str {
    let after = line.trim_start_matches([')', ']', ' ']);
    match after.starts_with(|c: char| c.is_alphabetic() || c == '_') {
        true => after,
        false => line,
    }
}

/// The code on `line` in a few words: [`name_of_code`], shortened.
pub(super) fn code_name(line: &str) -> String {
    let line = line.trim_start_matches('\u{feff}').trim();
    let line = after_arguments(line);
    let code = Some(after_attributes(line)).filter(|c| !c.is_empty());
    let cut = name_of_code(code.unwrap_or(line));
    let mut name: String = cut.chars().take(60).collect();
    if cut.chars().count() > 60 {
        name.push('…');
    }
    name
}

/// The 1-based line of an item's open tag.
/// The new item as `check` (the file with it written) reads it: whole, with every link, and
/// with no more parse problems in the file than the `before` it had. A tag in the given
/// text, outside `code`, would end or start an item there.
fn written<'a>(
    model: &Model,
    check: &'a Doc,
    item: &NewItem,
    before: usize,
) -> Result<&'a RawItem> {
    // What ends the comment is no tag, though the item then reads as none or without an end.
    let at = (check.item(&item.id).ok())
        .map(|it| it.open.start)
        .or_else(|| check.text.find(&item.id));
    let at = at.unwrap_or_default();
    check.stays_in_comment(at, "the item's text", &item.body)?;
    let attrs = item.attr_fields.iter().map(|(k, v)| (k, v));
    for (name, value) in attrs.chain(item.node_fields.iter().map(|f| (&f.name, &f.value))) {
        check.stays_in_comment(at, &format!("the field `{name}`"), value)?;
    }
    for text in item.links.iter().filter_map(|l| l.text.as_deref()) {
        check.stays_in_comment(at, "the link's text", text)?;
    }
    let Ok(it) = check.item(&item.id) else {
        let rel = model.rel_path(&check.path);
        bail!(
            NotAllowed,
            "{}",
            crate::hint!(
                "the new item would be read as part of another: {rel} has an item without \
             </tyr-item> (`tyr check {}` shows where); close it first",
                crate::api::name_word(&rel)
            )
        );
    };
    if check.format.name() == "yaml" {
        let at = check.text[..it.open.start].rfind('\n').map_or(0, |p| p + 1);
        let end = it.close.as_ref().map_or(it.open.end, |c| c.end);
        if let Some(what) = yaml::in_a_text(&check.text, &check.comments().0, at..end) {
            let rel = model.rel_path(&check.path);
            bail!(
                NotAllowed,
                "the new item would stand inside a text of {rel}: {what}, which it would change; put it above the key or entry the text belongs to, with `line`"
            );
        }
    }
    if it.links.len() > item.links.len() {
        bail!(
            InvalidInput,
            "the item's text holds a <tyr-link> tag; give links with `link`, or write the tag as code, between backticks"
        );
    }
    // Each attribute tyr does not know that the item came with, not one of a tag in its text,
    // is one more where it is read.
    let read: Vec<_> = (it.fields.iter().map(|f| &f.unknown))
        .chain(it.links.iter().map(|l| &l.unknown))
        .collect();
    let before = (item.node_fields.iter().map(|f| &f.unknown))
        .chain(item.links.iter().map(|l| &l.unknown))
        .filter(|u| read.contains(u))
        .fold(before, |n, u| n + u.len());
    if parse_problems(check) > before
        && let Some(message) = crate::parse::unknown_in_text(&item.body)
    {
        bail!(InvalidInput, "{message}");
    }
    if parse_problems(check) > before || it.links.len() != item.links.len() {
        bail!(
            InvalidInput,
            "the item's text holds a tyr tag (such as `</tyr-item>`), which would end or start \
             an item there; write it as code, between backticks"
        );
    }
    Ok(it)
}

fn open_line(text: &str, it: &RawItem) -> usize {
    text[..it.open.start].matches('\n').count() + 1
}

#[cfg(test)]
mod tests;
