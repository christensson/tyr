//! What `check` says of links, references' targets and copies, and what to do about them:
//! a text per diagnostic, for links within the project and into another alike.

use std::collections::BTreeMap;

use super::diag;
use crate::api::{command_word, name_word};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::edit::places::NoTest;
use crate::graph::{Graph, World, unique_name};
use crate::scan::{Item, Project};

/// What a message on another project's item says in the place of a command while the copy of
/// that project is not the version named: the fault may be the copy's.
pub(crate) const FIRST_GET_IT: &str =
    "; first get the version of it that this model names (see `external-version-differs`)";

/// `message` without what it says to do about another project's copy, which depends on
/// whether the copy is the version named: the same finding in two versions of a project has
/// the same rest.
pub(crate) fn without_the_copy(message: &str) -> &str {
    let ends = [
        FIRST_GET_IT,
        ". Is that copy up to date (`tyr projects`",
        ": read both items, then confirm",
        " (link_text: true; `tyr check --fix`",
        "; `tyr check --fix`",
        "; review it, then `tyr check --fix`",
    ];
    let at = ends.iter().filter_map(|e| message.find(e)).min();
    &message[..at.unwrap_or(message.len())]
}

/// What is wrong with an item that stands at no test function, and the ways to mend it.
pub(super) fn no_test_function(
    (project, graph): (&Project, &Graph),
    it: &Item,
    why: &NoTest,
) -> String {
    let name = match it.id.is_empty() {
        true => it.location(),
        false => unique_name(project, graph, it),
    };
    let name = name_word(&name);
    let gone = crate::hint!("if the test is gone, delete it (`tyr delete {}`)", name);
    match why {
        NoTest::Above(code) => crate::hint!(
            "stands above no test function, but above {code}: move it above its test (`tyr move {} --line N`) or, {gone}",
            name
        ),
        NoTest::Parted(code, line) => format!(
            "stands above no test function: a blank line parts it from {code} on line {line}; if that is its test, take the blank line away, and {gone}"
        ),
        NoTest::Off(condition, line) => format!(
            "its test is switched off by `{condition}` on line {line}, so it never runs: switch it on, or, {gone}"
        ),
        NoTest::Nothing => crate::hint!(
            "stands above no test function: no code follows right below its comment; move it above its test (`tyr move {} --line N`) or, {gone}",
            name
        ),
    }
}

/// `message` with [`FIRST_GET_IT`] in the place of its advice.
pub(crate) fn first_get_it(message: &str) -> String {
    format!("{}{FIRST_GET_IT}", without_the_copy(message))
}

/// The files with an unresolved merge conflict, of each project of the world: found once
/// for a check. While one is open, no message gives a command that takes the reader's word
/// for what stands there.
pub(crate) struct Conflicts<'a>(Vec<BTreeMap<&'a str, usize>>);

impl<'a> Conflicts<'a> {
    pub(crate) fn of(w: &World<'a>) -> Conflicts<'a> {
        Conflicts(
            (w.members.iter())
                .map(|m| m.map(|m| m.project.open_conflicts()).unwrap_or_default())
                .collect(),
        )
    }

    /// For findings that need no other item: no file is looked at.
    pub(super) fn none() -> Conflicts<'a> {
        Conflicts(Vec::new())
    }

    /// What to do of two that stand in `files` of the opened project, when a conflict is open
    /// in one of them: which of the two is left is not known before.
    pub(super) fn resolve_first(&self, files: [&str; 2]) -> Option<String> {
        let open = self.0.first()?;
        let file = files.into_iter().find(|f| open.contains_key(f))?;
        Some(format!(
            "{file} holds an unresolved merge conflict. Resolve that first, then see whether \
             two are left"
        ))
    }

    /// The end of a message on an item that project `k` lacks, when a conflict there may
    /// hide it; `pid`: its id, when it is not the opened project.
    pub(crate) fn hiding(&self, k: usize, pid: Option<&str>) -> Option<String> {
        let files = self.0.get(k)?;
        let first = files.keys().next()?;
        let (what, there) = match pid {
            Some(pid) => (
                format!("is not in project '{pid}' as found here"),
                " of that project",
            ),
            None => ("is not read".to_string(), ""),
        };
        Some(match files.len() - 1 {
            0 => format!(
                "which {what}: {first}{there} holds an unresolved merge conflict, which may \
                 hide it. Resolve that first"
            ),
            n => format!(
                "which {what}: {first} and {n} more{there} hold unresolved merge conflicts, \
                 which may hide it. Resolve them first"
            ),
        })
    }

    /// The end of a message on a link to `target` (as the message names it: `to`) of
    /// project `k`, when its file holds a conflict; `pid` as for [`Conflicts::hiding`].
    fn around(&self, k: usize, pid: Option<&str>, target: &Item, to: &str) -> Option<String> {
        self.0.get(k)?.get(target.file.as_str())?;
        let there = match pid {
            Some(pid) => format!(" of project '{pid}'"),
            None => String::new(),
        };
        Some(format!(
            "{}{there}, which holds {to}, has an unresolved merge conflict. Resolve that first, \
             then judge the link",
            target.file
        ))
    }

    /// As [`Conflicts::around`], for `it` of the opened project, which holds the link.
    fn own(&self, it: &Item) -> Option<String> {
        self.0.first()?.get(it.file.as_str())?;
        Some(format!(
            "{}, which holds the link, has an unresolved merge conflict. Resolve that first, \
             then judge the link",
            it.file
        ))
    }
}

/// Where a link's target is: a project of the world by its place there, and its id when it is
/// not the opened one.
#[derive(Clone, Copy)]
pub(super) struct There<'a> {
    pub project: &'a Project,
    pub graph: &'a crate::graph::Graph,
    pub k: usize,
    pub pid: Option<&'a str>,
    pub conflicts: &'a Conflicts<'a>,
    /// The copy of that project is not the version this one's model names.
    pub other_version: bool,
}

impl There<'_> {
    /// `it`, an item there, as a message names it and as a command does.
    fn names(&self, it: &Item) -> (String, crate::shell::Word) {
        let name = self.name(it);
        let word = name_word(&self.seen_from_here(&name));
        (name, word)
    }

    fn name(&self, it: &Item) -> String {
        crate::graph::unique_name(self.project, self.graph, it)
    }

    /// The name of an item there, as an argument names it in the opened project.
    fn seen_from_here(&self, name: &str) -> String {
        match self.pid {
            Some(pid) => format!("{pid}:{name}"),
            None => name.to_string(),
        }
    }

    /// For a link of `it` (of the opened project) to `target`: the conflict in the way.
    fn conflict(&self, it: &Item, target: &Item, to: &str) -> Option<String> {
        (self.conflicts.around(self.k, self.pid, target, to)).or_else(|| self.conflicts.own(it))
    }
}

/// For a link of a reviewed type written in `it` (of `src`) to `target` (of `dst`): a
/// fingerprint tyr cannot read, a suspect link, or one never reviewed. Nothing for other
/// link types, from an obsolete item, or for a link that is not reviewable (an obsolete
/// target, a link the model does not allow): that one is retargeted or removed.
pub(super) fn review_diags(
    out: &mut Vec<Diagnostic>,
    (src, src_graph): (&Project, &crate::graph::Graph),
    it: &Item,
    l: &crate::scan::Link,
    there: &There,
    target: &Item,
) {
    if it.obsolete
        || !src.model.reviewed_type(&l.link_type)
        || crate::review::not_reviewable(src, it, l, target).is_some()
    {
        return;
    }
    let from = name_word(&crate::graph::unique_name(src, src_graph, it));
    let (to, to_command) = there.names(target);
    let conflict = there.conflict(it, target, &to);
    if let Some(r) = &l.reviewed
        && !crate::review::is_fingerprint(r)
    {
        out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Error,
            Code::MalformedTag,
            match conflict {
                Some(c) => {
                    format!("reviewed=\"{r}\" is not a fingerprint (v2:sha256: and hex digits): {c}")
                }
                None if there.other_version => format!(
                    "reviewed=\"{r}\" is not a fingerprint (v2:sha256: and hex digits){FIRST_GET_IT}"
                ),
                None => crate::hint!(
                    "reviewed=\"{r}\" is not a fingerprint (v2:sha256: and hex digits): read \
                     both items, then confirm the link again (`tyr review {} --to {}`)",
                    from,
                    to_command
                ),
            },
        ));
        return;
    }
    match crate::review::link_review(&src.model, l, target, &there.project.model) {
        Some(crate::review::LinkReview::Suspect) => out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Warning,
            Code::SuspectLink,
            match conflict {
                Some(c) => format!("'{}' link to {to} is suspect: {c}", l.link_type),
                None if there.other_version => format!(
                    "'{}' link to {to} is suspect: {to} reads otherwise in project '{}' as found \
                     here than when the link was reviewed{FIRST_GET_IT}",
                    l.link_type,
                    there.pid.unwrap_or_default()
                ),
                None => {
                    // Another project's copy may be older than the review, not newer.
                    let why = match there.pid {
                        Some(pid) => format!(
                            "{to} reads otherwise in project '{pid}' as found here than when the \
                             link was reviewed. Is that copy up to date (`tyr projects`)? Then \
                             see"
                        ),
                        None => format!("{to} changed since the link was reviewed. See"),
                    };
                    crate::hint!(
                        "'{}' link to {to} is suspect: {why} what changed (`tyr review --list \
                         --to {}`); if the link still holds, confirm it (`tyr review \
                         {} --to {}`)",
                        l.link_type,
                        to_command,
                        from,
                        to_command
                    )
                }
            },
        )),
        Some(crate::review::LinkReview::Current)
            if l.reviewed
                .as_deref()
                .is_some_and(crate::review::is_old_form) =>
        {
            out.push(diag(
                it,
                l.line,
                l.col,
                Severity::Warning,
                Code::OldFingerprint,
                format!(
                    "'{}' link to {to} records its fingerprint in an older form; the link \
                     stays reviewed, and `tyr check --fix` writes it in the current form",
                    l.link_type
                ),
            ))
        }
        Some(crate::review::LinkReview::Unreviewed) => out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Warning,
            Code::UnreviewedLink,
            match conflict {
                Some(c) => format!("'{}' link to {to} has not been reviewed: {c}", l.link_type),
                None if there.other_version => format!(
                    "'{}' link to {to} has not been reviewed{FIRST_GET_IT}",
                    l.link_type
                ),
                None => crate::hint!(
                    "'{}' link to {to} has not been reviewed: read both items, then confirm it \
                     (`tyr review {} --to {}`)",
                    l.link_type,
                    from,
                    to_command
                ),
            },
        )),
        _ => {}
    }
}

/// `dangling-link`: the link `l` of `it` (`from` in commands) to an item that is not
/// `there`. An item lost, or a copy of the project that is behind, is likelier than a wrong
/// link, so removing the link comes last and is named as the loss it is.
pub(super) fn dangling_link(
    w: &World,
    l: &crate::scan::Link,
    it: &Item,
    from: &str,
    there: &There,
) -> String {
    if let Some(write) = crate::refs::project_in_target(w, &l.target, l.project.as_deref()) {
        return format!("link '{}' points to {}: {write}", l.link_type, l.target);
    }
    if let Some(hidden) = there.conflicts.hiding(there.k, there.pid) {
        return format!("link '{}' points to {}, {hidden}", l.link_type, l.target);
    }
    if let Some(c) = there.conflicts.own(it) {
        return format!(
            "link '{}' points to {}, which is not found, but {c}",
            l.link_type, l.target
        );
    }
    if there.other_version {
        return format!(
            "link '{}' points to {}, which is not in project '{}' as found here{FIRST_GET_IT}",
            l.link_type,
            l.target,
            there.pid.unwrap_or_default()
        );
    }
    let there = match there.pid {
        Some(pid) => format!(
            "is not in project '{pid}' as found here. Is that copy up to date (`tyr projects` \
             shows where it is and its commit)? If it is, link what took the item's place,"
        ),
        None => "no item here has. If the item was lost in an edit or a merge, bring it back; \
                 if another took its place, link that one instead;"
            .to_string(),
    };
    // A key can be an item's here too: the command names the project then.
    let to = match &l.project {
        Some(p) if uuid::Uuid::parse_str(&l.target).is_err() => format!("{p}:{}", l.target),
        _ => l.target.clone(),
    };
    crate::hint!(
        "link '{}' points to {}, which {there} or remove the link, which ends this trace \
         (`{}`)",
        l.link_type,
        l.target,
        crate::api::unlink_command(from, &l.link_type, &to)
    )
}

/// `link-to-obsolete`: the link `l` of `it` (`from` in commands) to the item `target` `there`, and its remedy.
pub(super) fn obsolete_message(
    l: &crate::scan::Link,
    it: &Item,
    from: &str,
    there: &There,
    target: &Item,
) -> String {
    let name = there.name(target);
    let to = there.seen_from_here(&name);
    let shown = match there.pid {
        Some(pid) => format!("{name} in project '{pid}'"),
        None => name.clone(),
    };
    if let Some(c) = there.conflict(it, target, &name) {
        return format!(
            "'{}' link to {shown}, which is obsolete as read here, but {c}",
            l.link_type
        );
    }
    if there.other_version {
        return format!(
            "'{}' link to {shown}, which is obsolete as found here{FIRST_GET_IT}",
            l.link_type
        );
    }
    let first = match there.pid {
        Some(_) => " as found here. Is that copy up to date (`tyr projects`)? If it is,",
        None => ":",
    };
    crate::hint!(
        "'{}' link to {shown}, which is obsolete{first} point it at the item that replaced it \
         (`{}`); without a replacement, removing it (`{}`) ends this trace",
        l.link_type,
        crate::api::point_command(&[from.to_string()], Some(&l.link_type), &to),
        crate::api::unlink_command(from, &l.link_type, &to)
    )
}

/// How often ids are used twice: for `duplicate-id`, whose commands name lines.
pub(super) struct Copies {
    /// The items that have this id.
    pub of_this: usize,
    /// The later items of all ids: a deletion moves the lines of the others.
    pub all: usize,
}

/// That `it` has the id of the earlier item `first`, in what the two differ, and the ways
/// out: a command for each of the two that `delete` takes, whichever is to go; of two in source
/// files the id of its own first, since a copied test is most often a new one. With a third one the first is left out: following the message of each of the others
/// would delete it, and then what has moved to its line. While a conflict is open in the
/// file of either, no command.
pub(super) fn duplicate_id(
    (project, graph): (&Project, &crate::graph::Graph),
    first: &Item,
    it: &Item,
    copies: &Copies,
    conflicts: &Conflicts,
) -> String {
    let more = copies.of_this > 2;
    let used = match more {
        true => format!(
            "id {} is used by {} items, first at {}",
            it.short_id(),
            copies.of_this,
            first.location()
        ),
        false => format!("id {} is also used at {}", it.short_id(), first.location()),
    };
    let differ = match first.hash() == it.hash() {
        true => String::new(),
        false => differences((project, graph), first, it, more),
    };
    if let Some(says) = conflicts.resolve_first([&it.file, &first.file]) {
        return format!("{used}{differ}. {says}");
    }
    let which: &[&Item] = if more { &[it] } else { &[it, first] };
    let deletes: Vec<String> = (which.iter())
        .map(|x| match x.location() {
            at if at.contains(' ') => crate::hint!("`tyr delete {}`", command_word(&at)),
            at => crate::hint!("`tyr delete {}`", name_word(&at)),
        })
        .collect();
    let which = format!(" ({})", deletes.join(" or "));
    let delete = match (differ.is_empty(), more) {
        (true, false) => "delete one of the two",
        (false, false) => {
            "carry over what you need to the one you keep, run `tyr check` again, since that moves \
             lines, then delete the other"
        }
        (true, true) => "keep one of them; delete this one",
        (false, true) => {
            "keep one of them; carry over what it needs from this one, run `tyr check` again, since \
             that moves lines, then delete this one"
        }
    };
    let again = match copies.all > 1 {
        true => ", and run `tyr check` again after each deletion, since it moves the lines below",
        false => "",
    };
    let own =
        "give this one an id of its own (remove `id=\"…\"` from its tag, then `tyr check --fix`)";
    let in_code = |x: &Item| {
        let ft = project.model.file_type_for(&x.path);
        !ft.is_some_and(|ft| ft.is_markdown())
    };
    match in_code(first) && in_code(it) {
        true => format!("{used}{differ}: {own}, or {delete}{which}{again}"),
        false => format!("{used}{differ}: {delete}{which}{again}, or {own}"),
    }
}

/// `, and the two differ in title and text; only this one has the link 'refines' to R-1`:
/// what would be lost with either of two items with one id. `it` is the one reported, `more`
/// that there are others than these two.
fn differences(
    (project, graph): (&Project, &crate::graph::Graph),
    first: &Item,
    it: &Item,
    more: bool,
) -> String {
    /// How many links of each are named.
    const LINKS: usize = 3;
    let listed = |all: &[String]| match all {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    };
    let mut what: Vec<String> = Vec::new();
    let mut add = |differs: bool, name: &str| {
        if differs && !what.iter().any(|w| w == name) {
            what.push(name.to_string());
        }
    };
    add(first.item_type != it.item_type, "type");
    add(first.obsolete != it.obsolete, "obsolete");
    let value = |x: &Item, name: &str| -> Vec<String> {
        (x.raw_fields.iter())
            .filter(|f| f.name == name)
            .map(|f| f.value.clone())
            .collect()
    };
    for f in first.raw_fields.iter().chain(&it.raw_fields) {
        add(value(first, &f.name) != value(it, &f.name), &f.name);
    }
    // The heading that gives the title apart from the rest of the text.
    let apart = |x: &Item| {
        let head = (crate::markdown::heading_lines(&x.data).into_iter())
            .next()
            .map(|(k, level, _)| (k, level));
        let rest: Vec<String> = (x.data.lines().enumerate())
            .filter(|(k, _)| head.is_none_or(|(h, _)| h != *k))
            .map(|(_, l)| l.to_string())
            .collect();
        (head.map(|(_, level)| level), rest)
    };
    if first.data != it.data {
        let ((la, ta), (lb, tb)) = (apart(first), apart(it));
        add(la.is_some() && lb.is_some() && la != lb, "level");
        // Without a heading the title is of the text.
        let title = first.title != it.title;
        add(title && (la.is_some() || lb.is_some()), "title");
        // Where nothing else shows it, such as a setext heading for another.
        let only_text = ta != tb || (la == lb && first.title == it.title);
        add(only_text, "text");
    }
    let has = |x: &Item, l: &crate::scan::Link| {
        (x.links.iter())
            .find(|o| {
                (&o.link_type, &o.target, &o.project) == (&l.link_type, &l.target, &l.project)
            })
            .cloned()
    };
    let changed = |a: &crate::scan::Link, b: &crate::scan::Link| a.reviewed != b.reviewed;
    add(
        (first.links.iter()).any(|l| has(it, l).is_some_and(|o| changed(l, &o))),
        "the review of a link",
    );
    // Each with the field or link it is on.
    let unknown = |x: &Item| -> Vec<(String, Vec<(String, String)>)> {
        let fields = (x.raw_fields.iter()).map(|f| (f.name.clone(), f.unknown.clone()));
        let links = (x.links.iter()).map(|l| (l.target.clone(), l.unknown.clone()));
        fields.chain(links).filter(|(_, u)| !u.is_empty()).collect()
    };
    add(
        unknown(first) != unknown(it),
        "an attribute tyr does not know",
    );
    let only = |x: &Item, other: &Item| -> Option<String> {
        let mut links: Vec<String> = (x.links.iter())
            .filter(|l| has(other, l).is_none())
            .map(|l| {
                let target = match &l.project {
                    Some(p) => format!("{p}:{}", crate::scan::short_id(&l.target)),
                    None => match graph.by_id.get(&l.target) {
                        Some(&t) => crate::graph::unique_name(project, graph, &project.items[t]),
                        None => crate::scan::short_id(&l.target).to_string(),
                    },
                };
                format!("'{}' to {target}", l.link_type)
            })
            .collect();
        if links.is_empty() {
            return None;
        }
        let word = if links.len() == 1 { "link" } else { "links" };
        if links.len() > LINKS {
            let n = links.len() - LINKS;
            links.truncate(LINKS);
            links.push(format!("{n} more"));
        }
        Some(format!("the {word} {}", listed(&links)))
    };
    let mut links = Vec::new();
    if let Some(l) = only(it, first) {
        links.push(format!("only this one has {l}"));
    }
    if let Some(l) = only(first, it) {
        links.push(format!("only the one at {} has {l}", first.location()));
    }
    let who = if more {
        "the first and this one"
    } else {
        "the two"
    };
    match (what.is_empty(), links.is_empty()) {
        // As in the order of their fields or links.
        (true, true) => format!(", and {who} differ"),
        (true, false) => format!(", and {}", links.join(", ")),
        (false, true) => format!(", and {who} differ in {}", listed(&what)),
        (false, false) => format!(
            ", and {who} differ in {}; {}",
            listed(&what),
            links.join(", ")
        ),
    }
}
