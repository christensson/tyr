//! References and lists (ADR 0015).
//!
//! A `<tyr-ref target="…"/>` names an item in text: in an item's text, or in a document's
//! text outside items. Its content is tyr's: the target's key (else short id), with its
//! title for `show="key-title"`, as a Markdown link to where the target is written when the
//! reference is in a Markdown file. `tyr check` reports content that is no longer what tyr
//! writes, and `tyr check --fix` rewrites it. A `<tyr-list>` holds references whose items
//! the document view shows as blocks.

use std::collections::BTreeMap;
use std::path::Path;

use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::formats::Views;
use crate::graph::{ItemRef, World};
use crate::model::AnchorStyle;
use crate::parse::Parsed;
use crate::scan::{Item, LineIndex, Project, Ref, RefList};

/// How a reference shows its target (`show="…"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Show {
    /// The target's key, else its short id.
    #[default]
    Key,
    /// The key (else short id), a colon and the title: `SW-12: Debounce pedal input`.
    KeyTitle,
}

impl Show {
    pub const NAMES: [&str; 2] = ["key", "key-title"];

    pub fn name(self) -> &'static str {
        match self {
            Show::Key => "key",
            Show::KeyTitle => "key-title",
        }
    }

    pub fn parse(s: &str) -> Option<Show> {
        match s.trim() {
            "key" => Some(Show::Key),
            "key-title" => Some(Show::KeyTitle),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Anchors

/// The anchor rendered Markdown gives a heading with the plain text `text`, before the
/// number that tells repeated headings apart: lower case, characters other than letters,
/// digits, `_`, `-` and spaces dropped, each space a `-`; GitLab also makes runs of `-` one.
pub fn slug(text: &str, style: AnchorStyle) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            out.extend(c.to_lowercase());
        } else if c == ' ' {
            out.push('-');
        }
    }
    if style == AnchorStyle::Gitlab {
        let mut collapsed = String::with_capacity(out.len());
        for c in out.chars() {
            if !(c == '-' && collapsed.ends_with('-')) {
                collapsed.push(c);
            }
        }
        out = collapsed;
    }
    out
}

/// Give each item the anchor of its first heading, numbering repeated anchors in the file
/// as renderers do (`intro`, `intro-1`, `intro-2`).
pub(crate) fn set_anchors(items: &mut [Item], text: &str, style: AnchorStyle) {
    if items.is_empty() {
        return;
    }
    // As github-slugger: a taken anchor gets the next free number.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut anchors: Vec<(usize, String)> = Vec::new();
    for (line, _, heading) in crate::markdown::headings(text) {
        let plain = crate::parse::decode_entities(&without_tags(&heading));
        let base = slug(&crate::formats::clean_title(&plain).replace('`', ""), style);
        let mut anchor = base.clone();
        while seen.contains_key(&anchor) {
            let n = seen.get_mut(&base).expect("base is taken");
            *n += 1;
            anchor = format!("{base}-{n}");
        }
        seen.insert(anchor.clone(), 0);
        anchors.push((line + 1, anchor));
    }
    for it in items.iter_mut() {
        it.anchor = anchors
            .iter()
            .find(|(l, _)| it.line < *l && *l <= it.end_line)
            .map(|(_, a)| a.clone())
            .filter(|a| !a.is_empty());
    }
}

// ---------------------------------------------------------------------------------------------
// Scanning

/// The references and lists of a parsed file, reporting a reference without a target, an
/// unknown `show`, and references and lists where they do not render.
pub(crate) fn scan_refs(
    parsed: &Parsed,
    views: &Views,
    text: &str,
    rel: &str,
    idx: &LineIndex,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Ref>, Vec<RefList>) {
    let mut report = |offset: usize, sev: Severity, code: Code, message: String| {
        let (line, col) = idx.pos(text, offset);
        diagnostics.push(Diagnostic {
            item: None,
            file: rel.to_string(),
            line,
            col,
            severity: sev,
            code,
            message,
        });
    };
    let mut refs = Vec::new();
    for r in &parsed.refs {
        let (line, col) = idx.pos(text, r.span.start);
        let target = r.target.as_deref().map(str::trim).unwrap_or_default();
        if target.is_empty() {
            report(
                r.span.start,
                Severity::Error,
                Code::MalformedTag,
                "<tyr-ref> needs a target attribute: the id or key of the item it names".into(),
            );
        }
        let show = match r.show.as_deref() {
            None => Show::Key,
            Some(s) => Show::parse(s).unwrap_or_else(|| {
                report(
                    r.span.start,
                    Severity::Error,
                    Code::MalformedTag,
                    format!(
                        "<tyr-ref> has show=\"{s}\"; it takes {}",
                        Show::NAMES.join(" or ")
                    ),
                );
                Show::Key
            }),
        };
        if views.in_tag_block(r.span.start) {
            report(
                r.span.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-ref> in an ```xml tyr block, where rendered Markdown shows it as code; \
                 move it into the text"
                    .into(),
            );
        } else if text[r.span.clone()].contains('\n') {
            report(
                r.span.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-ref> is written over several lines; write it on one line, where \
                 rendered Markdown shows its link"
                    .into(),
            );
        }
        refs.push(Ref {
            file: rel.to_string(),
            line,
            col,
            target: crate::scan::canonical_id(target),
            project: r
                .project
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string),
            show,
            content: r.content.clone().map(|c| text[c].to_string()),
            item: r.item,
            list: r.list,
        });
    }
    let mut lists = Vec::new();
    for l in &parsed.lists {
        let (line, col) = idx.pos(text, l.open.start);
        if views.in_tag_block(l.open.start) {
            report(
                l.open.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-list> in an ```xml tyr block, where rendered Markdown shows its items as \
                 code; move it into the text"
                    .into(),
            );
        }
        lists.push(RefList {
            file: rel.to_string(),
            line,
            col,
            end_line: idx.pos(text, l.close.start).0,
            item: l.item,
            layout: l.layout.clone(),
        });
    }
    (refs, lists)
}

// ---------------------------------------------------------------------------------------------
// Targets

/// What a reference's target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// The item, and whether the reference names it by key or short id rather than by id.
    Found { item: ItemRef, by_key: bool },
    /// No item in the project has the id or key.
    Dangling,
    /// The reference names a project the model does not list under `externals`.
    UnknownProject(&'a str),
    /// The project is listed but not loaded.
    Unavailable(&'a str),
    /// The reference has no target attribute (reported when the file is read).
    Missing,
}

/// The target of a reference written in the text of project `k` (0: the opened one): a
/// bare target is an item of that project.
pub fn target_in<'a>(
    w: &World<'_>,
    k: usize,
    target: &str,
    project: Option<&'a str>,
) -> Target<'a> {
    if k == 0 || project.is_some() {
        return target_of(w, target, project);
    }
    if target.is_empty() {
        return Target::Missing;
    }
    match w.member(k).and_then(|m| resolve(m.graph, target)) {
        Some((item, by_key)) => Target::Found {
            item: ItemRef { project: k, item },
            by_key,
        },
        None => Target::Dangling,
    }
}

/// How a reference that names no item reads: its target and why, as `tyr show` words a
/// broken link (`SW-9 (missing)`, `CUS-1 (not found in project tyr/lib)`).
pub fn broken(target: &str, project: Option<&str>) -> String {
    match project {
        Some(p) => format!("{target} (not found in project {p})"),
        None => format!("{target} (missing)"),
    }
}

/// The target of reference `r` of the opened project.
pub fn target<'a>(w: &World<'a>, r: &'a Ref) -> Target<'a> {
    target_of(w, &r.target, r.project.as_deref())
}

/// The item that `target` (in `project`, for another project's) names, as a reference of
/// the opened project would.
pub fn target_of<'a>(w: &World<'_>, target: &str, project: Option<&'a str>) -> Target<'a> {
    if target.is_empty() {
        return Target::Missing;
    }
    let own = w.own();
    let k = match project {
        None => 0,
        Some(p) if own.project.model.id.as_deref() == Some(p) => 0,
        Some(p) => {
            if !own.project.model.externals.iter().any(|x| x.id == p) {
                return Target::UnknownProject(p);
            }
            match w.index_of(p) {
                Some(k) if w.member(k).is_some() => k,
                _ => return Target::Unavailable(p),
            }
        }
    };
    let m = w.member(k).expect("checked");
    match resolve(m.graph, target) {
        Some((i, by_key)) => Target::Found {
            item: ItemRef {
                project: k,
                item: i,
            },
            by_key,
        },
        None => Target::Dangling,
    }
}

/// The item a reference's target names in a project: by id, else by the value of a unique
/// field (a key) or a unique id prefix of at least 8 characters, as tyr shows short ids. The
/// flag says it is named by key or short id.
pub fn resolve(graph: &crate::graph::Graph, target: &str) -> Option<(usize, bool)> {
    if let Some(&i) = graph.by_id.get(target) {
        return Some((i, false));
    }
    if let Some([i]) = graph.unique_values.get(target).map(Vec::as_slice) {
        return Some((*i, true));
    }
    let lower = target.to_lowercase();
    if lower.len() >= 8 {
        let mut hits = graph.by_id.iter().filter(|(id, _)| id.starts_with(&lower));
        if let (Some((_, &i)), None) = (hits.next(), hits.next()) {
            return Some((i, true));
        }
    }
    None
}

/// How an item is named in a reference and in messages: its key, else its short id.
pub fn name(project: &Project, it: &Item) -> String {
    crate::graph::item_key(project, it).unwrap_or_else(|| it.short_id().to_string())
}

/// The text tyr writes in reference `r` to `t`: the target's name (with its title for
/// `key-title`), as a Markdown link to where the target is written when `r` is in a
/// Markdown file and a link can be made.
pub fn expected(w: &World, r: &Ref, t: ItemRef) -> String {
    let label = label(w, t, r.show);
    let own = w.own().project;
    let markdown = own
        .model
        .file_type_for(Path::new(&r.file))
        .is_some_and(|ft| ft.is_markdown());
    if !markdown {
        return label;
    }
    match link(w, r, t) {
        Some(url) => format!("[{}]({url})", escape_label(&label)),
        None => escape_label(&label),
    }
}

/// The address of `t`'s place, relative to the file `r` is in: the file, with the anchor of
/// its heading (Markdown) or the line of its opening tag (`#L12`). `None` for an item of an
/// external project the model gives no `path` for, whose place differs between checkouts.
fn link(w: &World, r: &Ref, t: ItemRef) -> Option<String> {
    let own = w.own().project;
    let m = w.member(t.project)?;
    let it = w.item(t);
    let root = if t.project == 0 {
        own.model.root.clone()
    } else {
        let pid = m.project.model.id.as_deref()?;
        let decl = own.model.externals.iter().find(|x| x.id == pid)?;
        own.model.root.join(decl.path.as_deref()?)
    };
    let target = crate::resolver::lexical(&root.join(&it.file));
    let host = crate::resolver::lexical(&own.model.root.join(&r.file));
    let rel = crate::resolver::relative_to(&target, host.parent()?)?;
    let markdown = m
        .project
        .model
        .file_type(&it.file_type)
        .is_some_and(|ft| ft.is_markdown());
    let fragment = if markdown {
        it.anchor
            .as_ref()
            .map(|a| format!("#{a}"))
            .unwrap_or_default()
    } else {
        format!("#L{}", it.line)
    };
    Some(format!("{}{fragment}", escape_url(&rel)))
}

/// Text for a Markdown link label: brackets and backslashes escaped, `<` as an entity so that
/// no tag starts in it.
fn escape_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '[' | ']' => {
                out.push('\\');
                out.push(c);
            }
            '<' => out.push_str("&lt;"),
            _ => out.push(c),
        }
    }
    out
}

/// A relative path as a Markdown link destination: characters that end or break it
/// percent-encoded.
fn escape_url(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            c if c.is_ascii_control() => out.push_str(&format!("%{:02X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Showing

/// The address a shown reference links to: `tyr:` and the item's id, with its project
/// before a colon for another project's item (`tyr:tyr/lib:1234…`). Front ends go to the
/// item when it is followed.
pub fn address(w: &World, t: ItemRef) -> String {
    let id = &w.item(t).id;
    match w.member(t.project).and_then(|m| m.project.model.id.clone()) {
        Some(p) if t.project != 0 => format!("tyr:{p}:{id}"),
        _ => format!("tyr:{id}"),
    }
}

/// The label a reference shows for `t`: its name, with its title for `key-title`.
pub fn label(w: &World, t: ItemRef, show: Show) -> String {
    let m = w.member(t.project).expect("a found target");
    let it = w.item(t);
    let name = name(m.project, it);
    match show {
        Show::KeyTitle if !it.title.is_empty() => format!("{name}: {}", it.title),
        _ => name,
    }
}

/// Text as a reader should see it: each reference made a Markdown link to the item it
/// names as it is now (`[SW-12: Title](tyr:…)`, whatever text it holds), a reference to an
/// item that does not exist shown as its target and `(missing)`, and list tags left out.
/// Front ends render the result as Markdown.
pub fn display(w: &World, text: &str) -> String {
    display_in(w, 0, text)
}

/// [`display`] for text of project `k`, whose bare targets are that project's items.
pub fn display_in(w: &World, k: usize, text: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?(/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    if !text.contains("<tyr-") {
        return text.to_string();
    }
    let out = outside_code(text, &RE, |text, c| {
        let whole = c.get(0).expect("whole match");
        let node = &text[whole.range()];
        // The opening tag: the whole node when self-closing, else up to its `>`.
        let end = c.get(1).expect("end").len();
        let open_end = if end == 2 && node.ends_with("/>") {
            node.len()
        } else {
            node.len() - end + 1
        };
        let attrs = crate::parse::attr_spans(node, 0..open_end)
            .map(|(a, _)| a)
            .unwrap_or_default();
        let get = |k: &str| {
            attrs
                .iter()
                .find(|a| a.name == k)
                .map(|a| a.value.trim().to_string())
        };
        let target = crate::scan::canonical_id(&get("target").unwrap_or_default());
        let project = get("project").filter(|p| !p.is_empty());
        let show = get("show")
            .and_then(|s| Show::parse(&s))
            .unwrap_or_default();
        match target_in(w, k, &target, project.as_deref()) {
            Target::Found { item, .. } => format!(
                "[{}]({})",
                escape_label(&label(w, item, show)),
                address(w, item)
            ),
            _ if target.is_empty() => String::new(),
            _ => escape_label(&broken(&target, project.as_deref())),
        }
    });
    without_tags(&out).into_owned()
}

/// The references written in item `i` of the opened project, in order.
pub fn refs_in(project: &Project, i: usize) -> Vec<&Ref> {
    project.refs.iter().filter(|r| r.item == Some(i)).collect()
}

/// The references of the opened project to item `t`, in file order.
pub fn referrers<'a>(w: &World<'a>, t: ItemRef) -> Vec<&'a Ref> {
    w.own()
        .project
        .refs
        .iter()
        .filter(|r| matches!(target(w, r), Target::Found { item, .. } if item == t))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Checking and fixing

/// What `tyr check --fix` changes in one reference: its target attribute (for one written
/// by key) and its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefFix {
    /// The reference's place among the file's references, in file order.
    pub nth: usize,
    /// The id to write as `target`, when the reference names its target by key or short id.
    pub target: Option<String>,
    pub content: String,
}

/// The stale references of the opened project, by file, with what to write.
pub fn fixes(w: &World) -> BTreeMap<String, Vec<RefFix>> {
    let own = w.own().project;
    let mut out: BTreeMap<String, Vec<RefFix>> = BTreeMap::new();
    let mut nth = 0;
    let mut file = "";
    for r in &own.refs {
        if r.file != file {
            file = &r.file;
            nth = 0;
        }
        let n = nth;
        nth += 1;
        let Target::Found { item, by_key } = target(w, r) else {
            continue;
        };
        let content = expected(w, r, item);
        if by_key || r.content.as_deref() != Some(content.as_str()) {
            out.entry(r.file.clone()).or_default().push(RefFix {
                nth: n,
                target: by_key.then(|| w.item(item).id.clone()),
                content,
            });
        }
    }
    out
}

/// Whether a reference is current, as `tyr check` sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Current,
    /// `stale-ref`: its text is empty or out of date, or it names its target by key or
    /// short id.
    Stale,
    /// `dangling-ref`: no item has the target.
    Dangling,
    /// Not checked: no target attribute, an unknown project, or one not available.
    Unchecked,
}

/// The state of reference `r` of the opened project.
pub fn state(w: &World, r: &Ref) -> State {
    match target(w, r) {
        Target::Found { by_key: true, .. } => State::Stale,
        Target::Found { item, .. } => {
            if r.content.as_deref() == Some(expected(w, r, item).as_str()) {
                State::Current
            } else {
                State::Stale
            }
        }
        Target::Dangling => State::Dangling,
        Target::Missing | Target::UnknownProject(_) | Target::Unavailable(_) => State::Unchecked,
    }
}

/// The diagnostics about the references of the opened project. Adds to `unchecked` the
/// references into each external project that is not loaded.
pub fn check(w: &World, out: &mut Vec<Diagnostic>, unchecked: &mut BTreeMap<String, usize>) {
    let own = w.own().project;
    for r in &own.refs {
        let d = |sev, code, message| Diagnostic {
            item: None,
            file: r.file.clone(),
            line: r.line,
            col: r.col,
            severity: sev,
            code,
            message,
        };
        let (item, by_key) = match target(w, r) {
            Target::Missing => continue,
            Target::Unavailable(p) => {
                *unchecked.entry(p.to_string()).or_insert(0) += 1;
                continue;
            }
            Target::UnknownProject(p) => {
                out.push(d(
                    Severity::Error,
                    Code::UnknownProject,
                    format!(
                        "reference names project '{p}', which the model does not list under \
                         externals"
                    ),
                ));
                continue;
            }
            Target::Dangling => {
                out.push(d(
                    Severity::Error,
                    Code::DanglingRef,
                    match &r.project {
                        Some(p) => format!(
                            "reference to {} in project '{p}', which does not exist there",
                            r.target
                        ),
                        None => format!("reference to {}, which does not exist", r.target),
                    },
                ));
                continue;
            }
            Target::Found { item, by_key } => (item, by_key),
        };
        let m = w.member(item.project).expect("a found target");
        let it = w.item(item);
        let mut shown = name(m.project, it);
        if item.project != 0
            && let Some(p) = m.project.model.id.as_deref()
        {
            shown = format!("{p}:{shown}");
        }
        let in_obsolete = r.item.is_some_and(|i| own.items[i].obsolete);
        if it.obsolete && !in_obsolete {
            out.push(d(
                Severity::Warning,
                Code::RefToObsolete,
                format!("reference to {shown}, which is obsolete"),
            ));
        }
        let want = expected(w, r, item);
        let message = if by_key {
            Some(format!(
                "reference names {shown} by {}; `tyr check --fix` writes its id",
                if r.target.len() >= 8 && it.id.starts_with(&r.target.to_lowercase()) {
                    "short id"
                } else {
                    "key"
                }
            ))
        } else {
            match r.content.as_deref() {
                None => Some(format!(
                    "reference to {shown} has no text; `tyr check --fix` writes it"
                )),
                Some(c) if c.trim().is_empty() => Some(format!(
                    "reference to {shown} has no text; `tyr check --fix` writes it"
                )),
                Some(c) if c != want => Some(format!(
                    "reference to {shown} is out of date: it reads \"{c}\" where tyr \
                         writes \"{want}\"; `tyr check --fix` rewrites it"
                )),
                Some(_) => None,
            }
        };
        if let Some(message) = message {
            out.push(d(Severity::Warning, Code::StaleRef, message));
        }
    }
}

/// `text` with each match of `re` that is not in code replaced by `f(text, captures)`. The
/// regex runs on the text with its code blanked, so the captures' ranges index `text`.
fn outside_code<'a>(
    text: &'a str,
    re: &regex::Regex,
    f: impl Fn(&str, &regex::Captures) -> String,
) -> std::borrow::Cow<'a, str> {
    let blanked = crate::formats::code_blanked(text);
    let mut out = String::new();
    let mut last = 0;
    for c in re.captures_iter(&blanked) {
        let m = c.get(0).expect("whole match");
        out.push_str(&text[last..m.start()]);
        out.push_str(&f(text, &c));
        last = m.end();
    }
    if last == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    out.push_str(&text[last..]);
    std::borrow::Cow::Owned(out)
}

/// Text with its reference and list tags removed and their content kept: what titles are
/// taken from.
pub fn without_tags(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"</?tyr-(?:ref|list)\b(?:[^>"']|"[^"]*"|'[^']*')*>"#)
            .expect("valid regex")
    });
    if !data.contains("<tyr-ref") && !data.contains("<tyr-list") {
        return std::borrow::Cow::Borrowed(data);
    }
    outside_code(data, &RE, |_, _| String::new())
}

/// Text with every reference left out, tags and content: what stays the same when
/// `tyr check --fix` rewrites references.
pub fn without_refs(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?(?:/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    if !data.contains("<tyr-ref") {
        return std::borrow::Cow::Borrowed(data);
    }
    outside_code(data, &RE, |_, _| String::new())
}

/// The text of an item for its review fingerprint: each reference made `<tyr-ref/>`, its
/// attributes and content left out, so that a change in its target's title or place, or
/// the id `tyr check --fix` writes for a key, does not make links to the item suspect. The
/// fingerprint counts what each reference names through [`Item::ref_targets`].
pub fn without_contents(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?\s*(?:/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    if !data.contains("<tyr-ref") {
        return std::borrow::Cow::Borrowed(data);
    }
    outside_code(data, &RE, |_, _| "<tyr-ref/>".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="69839314-c1bf-44b3-820e-ed06d53acdf0" type="unittest">
    /// Anchors are named as GitHub and GitLab name them, and repeated headings in a file are
    /// numbered; an item takes the anchor of its first heading.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"/>
    /// </tyr-item>
    #[test]
    fn anchors() {
        assert_eq!(
            slug("Brake on pedal press", AnchorStyle::Github),
            "brake-on-pedal-press"
        );
        assert_eq!(
            slug("A - B: `c_d` (é)!", AnchorStyle::Github),
            "a---b-c_d-é"
        );
        assert_eq!(slug("A - B: `c_d` (é)!", AnchorStyle::Gitlab), "a-b-c_d-é");
        let text = "# Intro\n\n<tyr-item id=\"1\" type=\"r\">\n\n## Intro\n\nText.\n\n</tyr-item>\n\n## **Intro**\n\n<tyr-item id=\"2\" type=\"r\">\nNo heading.\n</tyr-item>\n\n<tyr-item id=\"3\" type=\"r\">\n\n### Intro\n\n</tyr-item>\n";
        let model = crate::model::Model::from_str(
            "items:\n  - name: r\n",
            Path::new("/p"),
            Path::new("/p/tyr-model.yaml"),
        )
        .unwrap();
        let fs = crate::scan::scan_text(&model, Path::new("/p/a.md"), "a.md", text).unwrap();
        let anchors: Vec<_> = fs.items.iter().map(|i| i.anchor.as_deref()).collect();
        assert_eq!(anchors, [Some("intro-1"), None, Some("intro-3")]);
        // A taken anchor gets the next free number, and a reference in a heading counts by
        // its text, as GitHub renders it.
        let text = "# Intro-1\n\n# Intro\n\n<tyr-item id=\"1\" type=\"r\">\n\n# Intro\n\n</tyr-item>\n\n<tyr-item id=\"2\" type=\"r\">\n\n# Uses <tyr-ref target=\"x\">[X-1 &lt;b&gt;](a.md)</tyr-ref> here\n\n</tyr-item>\n";
        let fs = crate::scan::scan_text(&model, Path::new("/p/a.md"), "a.md", text).unwrap();
        let anchors: Vec<_> = fs.items.iter().map(|i| i.anchor.as_deref()).collect();
        assert_eq!(anchors, [Some("intro-2"), Some("uses-x-1-b-here")]);
        assert_eq!(escape_url("a b/100%(1).md"), "a%20b/100%25%281%29.md");
    }

    /// <tyr-item id="158e24bf-5290-49eb-bb6f-a942f5d15b90" type="unittest">
    /// A reference's attributes and text are left out of the text the fingerprint reads,
    /// self-closing or not, and titles are read without reference and list tags.
    /// <tyr-link type="verifies" target="28f2a3ec-ce79-43b6-b5aa-28db3fde576d"/>
    /// </tyr-item>
    #[test]
    fn text_without_references() {
        let a = "As <tyr-ref target=\"x\" show=\"key\">[X-1](a.md)</tyr-ref> says.";
        let b = "As <tyr-ref target=\"x\" show=\"key\" /> says.";
        assert_eq!(without_contents(a), without_contents(b));
        // What a reference names is counted apart (`Item::ref_targets`), resolved.
        assert_eq!(without_contents(a), "As <tyr-ref/> says.");
        assert_eq!(without_tags(a), "As [X-1](a.md) says.");
        assert_eq!(
            without_tags("<tyr-list>\n- <tyr-ref target=\"x\"/>\n</tyr-list>"),
            "\n- \n"
        );
        assert_eq!(without_refs(a), "As  says.");
    }
}
