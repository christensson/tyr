//! Whether a gap or finding of the base that the head does not have was repaired, or nothing
//! asks for it any longer, and why (`tyr report --base`, ADR 0041). The rules of the base are
//! judged once on the items of the head, and only when a gap is gone.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::check::coverage_by;
use crate::diagnostic::Code;
use crate::model::Model;

/// Why a gap of the base is none at the head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Gone {
    /// The link is there.
    Closed,
    NotAsked(String),
    /// The item is in this project, which is not available at the head.
    Unknown(String),
}

/// Per rule of the base, by [`key`], what became of its gaps that the head's rule does not have.
pub(super) type Fates = Vec<HashMap<String, Gone>>;

/// An item in both versions: `PROJECT:ID`, with no project for one of this project.
pub(super) fn key(s: &ItemSummary) -> String {
    format!("{}:{}", s.project.as_deref().unwrap_or(""), s.id)
}

const TYPE_NOW: &str = "its type is now";
const REMOVED: &str = "it was removed";
const FILE_LEFT_OUT: &str = "its file is no longer in the project";

/// Why the head has an item or document of the base no more: the texts of the files looked at,
/// each read once.
struct Lost<'a> {
    head: &'a Workspace,
    texts: std::cell::RefCell<HashMap<String, String>>,
}

impl<'a> Lost<'a> {
    fn new(head: &'a Workspace) -> Self {
        let texts = Default::default();
        Lost { head, texts }
    }

    /// `id` stood in `file`: it was removed, or stands there still and the scan no longer
    /// reads the file (ignored, or in a project of its own).
    fn why(&self, file: &str, id: &str) -> &'static str {
        let p = self.head.project();
        if p.known_files
            .binary_search_by(|f| f.as_str().cmp(file))
            .is_ok()
        {
            return REMOVED;
        }
        let mut texts = self.texts.borrow_mut();
        let text = (texts.entry(file.to_string())).or_insert_with(|| {
            crate::store::read_string(&p.model.root.join(file)).unwrap_or_default()
        });
        match !text.is_empty() && text.contains(id) {
            true => FILE_LEFT_OUT,
            false => REMOVED,
        }
    }
}

/// Whom a coverage rule is met by, asks and excuses.
#[derive(Default)]
struct Judged {
    linked: HashSet<ItemRef>,
    /// The items at the other end of the links that cover each.
    by: HashMap<ItemRef, Vec<ItemRef>>,
    missing: HashSet<ItemRef>,
    excepted: HashSet<ItemRef>,
}

/// The items of `ws` judged by the coverage rules of `model`, in their order.
fn judged(ws: &Workspace, model: &Model) -> Vec<Judged> {
    #[cfg(test)]
    crate::growth::step();
    let world = ws.snapshot().world();
    (coverage_by(model, &world, &|_| true, true, true).into_iter())
        .map(|c| {
            let local = |all: &[usize]| all.iter().map(|&i| ItemRef::local(i)).collect::<Vec<_>>();
            // A link from a test that isn't there closes none.
            let gone: HashSet<ItemRef> = c.test_gone.iter().copied().collect();
            Judged {
                linked: (c.covering.iter().map(|(r, _)| *r))
                    .filter(|r| !gone.contains(r))
                    .chain(local(&c.unchecked))
                    .collect(),
                by: c.covering.into_iter().collect(),
                missing: (local(&c.missing).into_iter())
                    .chain(c.missing_external.iter().copied())
                    .collect(),
                excepted: (c.not_needed.iter())
                    .flat_map(|n| n.subjects.iter().copied())
                    .collect(),
            }
        })
        .collect()
}

/// Where the item of a [`key`] is.
enum Place {
    At(ItemRef),
    Nowhere,
    /// The model names its project no more.
    Unused(String),
    Unavailable(String),
}

fn place(ws: &Workspace, key: &str) -> Place {
    let (project, id) = key.split_once(':').unwrap_or(("", key));
    let world = ws.snapshot().world();
    let k = match project {
        "" => 0,
        p => match world.index_of(p) {
            Some(k) => k,
            None => return Place::Unused(p.to_string()),
        },
    };
    match world.member(k) {
        None => Place::Unavailable(project.to_string()),
        Some(m) => match m.graph.by_id.get(id) {
            Some(&item) => Place::At(ItemRef { project: k, item }),
            None => Place::Nowhere,
        },
    }
}

/// The links of `r` that a rule counts: their types and the items at the other end, the latter
/// as a [`key`] too.
fn links_of(ws: &Workspace, r: ItemRef, rule: &RuleCoverage) -> Vec<(ItemRef, (String, String))> {
    let world = ws.snapshot().world();
    (world.edges(r).iter())
        .filter(|e| e.outgoing != (rule.direction == "incoming"))
        .map(|e| (e.other, &world.link(e).link_type))
        .filter(|(_, ty)| rule.link == **ty || rule.any_of.contains(ty))
        .map(|(o, ty)| (o, (ty.clone(), key(&ws.summary_ref(o)))))
        .collect()
}

/// The rule of `base` that `h` of `head` is: its words are the same, else its link and
/// direction are and no other rule has them (its types changed).
pub(super) fn same_rule(
    base: &[RuleCoverage],
    head: &[RuleCoverage],
    h: &RuleCoverage,
) -> Option<usize> {
    let like = |r: &RuleCoverage| r.link == h.link && r.direction == h.direction;
    base.iter().position(|b| {
        b.rule == h.rule
            || (like(b)
                && [base, head]
                    .iter()
                    .all(|side| side.iter().filter(|r| like(r)).count() == 1))
    })
}

/// What became of each gap of the base that its rule does not have at the head.
pub(super) fn fates(
    (base_ws, base): (&Workspace, &[RuleCoverage]),
    (head_ws, head): (&Workspace, &[RuleCoverage]),
    scope: &Scope,
) -> Fates {
    // The head's rule of each of the base, and the gaps it does not have.
    let mut now_as: Vec<Option<usize>> = vec![None; base.len()];
    for (n, h) in head.iter().enumerate() {
        if let Some(b) = same_rule(base, head, h) {
            now_as[b].get_or_insert(n);
        }
    }
    // Of two rules in the same words, the second is what the first is.
    for b in 0..base.len() {
        if now_as[b].is_none() {
            now_as[b] = head.iter().position(|h| h.rule == base[b].rule);
        }
    }
    let gone: Vec<Vec<String>> = (base.iter().zip(&now_as))
        .map(|(b, h)| {
            let still: HashSet<String> = (h.iter().map(|&h| &head[h]))
                .flat_map(|h| h.uncovered.iter().chain(&h.test_gone_items))
                .map(key)
                .collect();
            (b.uncovered.iter().map(key))
                .filter(|k| !still.contains(k))
                .collect()
        })
        .collect();
    let mut out: Fates = vec![HashMap::new(); base.len()];
    if gone.iter().all(Vec::is_empty) {
        return out;
    }
    let (was, is) = (&base_ws.project().model, &head_ws.project().model);
    let now = judged(head_ws, is);
    // The base's rules on the head's items, and the head's on the base's: read when asked for.
    let (by_then, of_then) = (std::cell::OnceCell::new(), std::cell::OnceCell::new());
    let by_then = |b: usize| &by_then.get_or_init(|| judged(head_ws, was))[b];
    let of_then = |h: usize| &of_then.get_or_init(|| judged(base_ws, is))[h];
    let world = head_ws.snapshot().world();
    let base_world = base_ws.snapshot().world();
    let lost = Lost::new(head_ws);
    for (b, keys) in gone.into_iter().enumerate() {
        let h = now_as[b];
        // The other rules at the head about the same link.
        let like: Vec<usize> = (head.iter().enumerate())
            .filter(|(n, r)| {
                Some(*n) != h && r.link == base[b].link && r.direction == base[b].direction
            })
            .map(|(n, _)| n)
            .collect();
        for k in keys {
            let not = |why: &str| Gone::NotAsked(why.to_string());
            // The rule of the head covers it, and not only because it counts more links.
            let covers = |n: usize, r: ItemRef| {
                now[n].linked.contains(&r)
                    && match (place(base_ws, &k), now[n].by.get(&r)) {
                        // The head's model may not know the type it had: by the links themselves.
                        (Place::At(then), Some(by))
                            if base_world.item(then).item_type != world.item(r).item_type =>
                        {
                            let had = links_of(base_ws, then, &head[n]);
                            let new = |l| !had.iter().any(|(_, h)| h == l);
                            (links_of(head_ws, r, &head[n]).iter())
                                .any(|(o, l)| by.contains(o) && new(l))
                        }
                        (Place::At(then), _) => !of_then(n).linked.contains(&then),
                        _ => true,
                    }
            };
            let fate = match place(head_ws, &k) {
                // An item without an id is not known again.
                _ if k.ends_with(':') => Gone::Closed,
                Place::Unavailable(p) => Gone::Unknown(p),
                Place::Unused(p) => not(&format!("project '{p}' is no longer used")),
                Place::Nowhere => not(match place(base_ws, &k) {
                    Place::At(t) if t.is_local() => {
                        let it = base_world.item(t);
                        lost.why(&it.file, &it.id)
                    }
                    _ => REMOVED,
                }),
                Place::At(r) if world.item(r).obsolete => {
                    not(&format!("it is {}", Became::NowObsolete.words()))
                }
                Place::At(r) if by_then(b).linked.contains(&r) => Gone::Closed,
                Place::At(r)
                    if h.into_iter()
                        .chain(like.iter().copied())
                        .any(|n| covers(n, r)) =>
                {
                    Gone::Closed
                }
                Place::At(r) => {
                    let asks = |n: usize| now[n].missing.contains(&r);
                    let then = match place(base_ws, &k) {
                        Place::At(t) => base_world.type_name(t, 0),
                        _ => String::new(),
                    };
                    if h.is_some_and(|n| now[n].linked.contains(&r)) {
                        not("the rule counts a link now that the item had already")
                    } else if h.is_some_and(asks)
                        || r.is_local() && !scope.contains(&world.item(r).file)
                    {
                        not("it is outside the paths given now")
                    } else if h.is_some_and(|n| now[n].excepted.contains(&r)) {
                        not("the rule excepts it now")
                    } else if world.type_name(r, 0) != then {
                        not(&format!("{TYPE_NOW} {}", world.item(r).item_type))
                    } else if let Some(&n) = like.iter().find(|&&n| asks(n)) {
                        not(&format!(
                            "another rule asks for the link now: {}",
                            head[n].sentence
                        ))
                    } else if h.is_some() {
                        not("the rule no longer asks for it")
                    } else {
                        not("the rule is gone")
                    }
                }
            };
            out[b].insert(k, fate);
        }
    }
    out
}

/// Take out of `closed` the findings that nobody repaired: a missing link by what became of its
/// gap, one on an item's own fields or text that the item still has by the base's model, and a
/// link that waits for a review the head's model does not ask for.
pub(super) fn not_repaired(
    (base_ws, base): (&Workspace, &[RuleCoverage]),
    (head_ws, head): (&Workspace, &[Diagnostic]),
    fates: &Fates,
    closed: &mut Vec<Diagnostic>,
) -> Vec<FindingNotAsked> {
    if closed.is_empty() {
        return Vec::new();
    }
    // What the head finds on an item itself: said there, in other words perhaps.
    let still: HashSet<(Code, String, String)> = (head.iter())
        .filter(|d| d.code.of_item_alone())
        .map(|d| (d.code, subject(head_ws, d), field(d)))
        .collect();
    let mut out = Vec::new();
    let lost = Lost::new(head_ws);
    closed.retain(|d| {
        let gone = match d.code {
            Code::MissingIncomingLink | Code::MissingOutgoingLink => {
                link_gone(base_ws, base, fates, d)
            }
            c if c.of_item_alone() => {
                let same = (d.code, subject(base_ws, d), field(d));
                match still.contains(&same) {
                    true => Gone::Closed,
                    false => alone_gone(base_ws, head_ws, &lost, d),
                }
            }
            Code::LinkNotAllowed => link_let_go(base_ws, head_ws, &lost, d),
            Code::SuspectLink | Code::UnreviewedLink => review_let_go(base_ws, head_ws, d),
            _ => Gone::Closed,
        };
        match gone {
            Gone::Closed => return true,
            Gone::NotAsked(reason) => out.push(FindingNotAsked {
                finding: d.clone(),
                reason,
            }),
            // Named in a note.
            Gone::Unknown(_) => {}
        }
        false
    });
    out
}

/// The item of this project a finding names.
fn item_of(ws: &Workspace, d: &Diagnostic) -> Option<usize> {
    let name = d.item.as_deref()?;
    ws.graph().first_with_id(&ws.project().items, name)
}

/// A finding's item by its id, else its file.
fn subject(ws: &Workspace, d: &Diagnostic) -> String {
    match item_of(ws, d) {
        Some(i) => ws.item(i).id.clone(),
        None => format!("file {}", d.file),
    }
}

/// The field a finding names first: `field 'class': …`.
fn field(d: &Diagnostic) -> String {
    match d.code {
        Code::MissingTitle
        | Code::FileTypeNotAllowed
        | Code::PathNotAllowed
        | Code::MissingRequiredWord
        | Code::ForbiddenWord
        | Code::MissingParagraph
        | Code::SeveralRequirements => String::new(),
        _ => (d.message.split('\'').nth(1).unwrap_or_default()).to_string(),
    }
}

fn link_gone(ws: &Workspace, base: &[RuleCoverage], fates: &Fates, d: &Diagnostic) -> Gone {
    let k = match item_of(ws, d) {
        Some(i) => format!(":{}", ws.item(i).id),
        None => match (d.item.as_deref()).and_then(|n| ws.resolve_named(n).ok()) {
            Some(r) => key(&ws.summary_ref(r)),
            None => return Gone::Closed,
        },
    };
    let incoming = d.code == Code::MissingIncomingLink;
    // Of two rules, the one whose words the message has; the longer, where one starts as the
    // other does.
    (base.iter().zip(fates))
        .filter(|(b, _)| (b.direction == "incoming") == incoming)
        .filter_map(|(b, f)| {
            let words = crate::check::needs(incoming, &b.link, &b.any_of, &b.other_types);
            let fate = f.get(&k)?;
            d.message.contains(&words).then_some((words.len(), fate))
        })
        .max_by_key(|(n, _)| *n)
        .map_or(Gone::Closed, |(_, fate)| fate.clone())
}

/// The links written in item `i`, as (index in it, target), the target also of one written by key.
fn targets(ws: &Workspace, i: usize) -> Vec<(usize, ItemRef)> {
    let world = ws.snapshot().world();
    let edges = world.edges(ItemRef::local(i));
    let to: HashMap<usize, ItemRef> = (edges.iter().filter(|e| e.outgoing))
        .map(|e| (e.link, e.other))
        .collect();
    (ws.item(i).links.iter().enumerate())
        .filter_map(|(n, l)| {
            let by_key = || crate::linktext::by_key(&world, 0, l);
            Some((n, to.get(&n).copied().or_else(by_key)?))
        })
        .collect()
}

/// A link that waited for a review: not closed where it is there still, not reviewed, and the
/// head's model asks for no review of its type any more.
fn review_let_go(base_ws: &Workspace, head_ws: &Workspace, d: &Diagnostic) -> Gone {
    let ty = field(d);
    let is = &head_ws.project().model;
    if is.reviewed_type(&ty) {
        return Gone::Closed;
    }
    let was = item_of(base_ws, d).filter(|&i| !base_ws.item(i).id.is_empty());
    let Some((i, &now)) =
        was.and_then(|i| Some((i, head_ws.graph().by_id.get(&base_ws.item(i).id)?)))
    else {
        return Gone::Closed;
    };
    let waited: HashSet<String> = (targets(base_ws, i).into_iter())
        .filter(|(n, _)| {
            let l = &base_ws.item(i).links[*n];
            l.line == d.line && l.link_type == ty
        })
        .map(|(_, r)| key(&base_ws.summary_ref(r)))
        .collect();
    let world = head_ws.snapshot().world();
    let waits = targets(head_ws, now).into_iter().any(|(n, r)| {
        let l = &head_ws.item(now).links[n];
        let reviewed = || {
            let m = world.member(r.project).map(|m| &m.project.model);
            (m.zip(l.reviewed.as_deref()))
                .is_some_and(|(m, recorded)| crate::review::matches(m, recorded, world.item(r)))
        };
        l.link_type == ty && waited.contains(&key(&head_ws.summary_ref(r))) && !reviewed()
    });
    match (waits, is.links.iter().any(|l| l.name == ty)) {
        (false, _) => Gone::Closed,
        (true, true) => Gone::NotAsked(format!("review was turned off for '{ty}'")),
        (true, false) => Gone::NotAsked(format!("the model has no link type '{ty}' any more")),
    }
}

/// A link the base's model did not allow: closed when the item has it no more, or its ends are
/// of types that model allows it between.
fn link_let_go(base_ws: &Workspace, head_ws: &Workspace, lost: &Lost, d: &Diagnostic) -> Gone {
    // Its links as (line, type, target).
    let links = |ws: &Workspace, i: usize| -> Vec<(usize, String, ItemRef)> {
        (targets(ws, i).into_iter())
            .map(|(n, r)| {
                let l = &ws.item(i).links[n];
                (l.line, l.link_type.clone(), r)
            })
            .collect()
    };
    let Some(i) = item_of(base_ws, d).filter(|&i| !base_ws.item(i).id.is_empty()) else {
        return Gone::Closed;
    };
    let was = base_ws.item(i);
    let Some(&now) = head_ws.graph().by_id.get(&was.id) else {
        return Gone::NotAsked(lost.why(&was.file, &was.id).into());
    };
    let named = field(d);
    let refused: HashSet<String> = (links(base_ws, i).into_iter())
        .filter(|(line, ty, _)| *line == d.line && *ty == named)
        .map(|(_, _, r)| key(&base_ws.summary_ref(r)))
        .collect();
    let (then, is) = (&base_ws.project().model, &head_ws.project().model);
    let world = head_ws.snapshot().world();
    let let_go = links(head_ws, now).into_iter().any(|(_, ty, r)| {
        let (from, to) = (&head_ws.item(now).item_type, world.type_name(r, 0));
        ty == named
            && refused.contains(&key(&head_ws.summary_ref(r)))
            && then.link_rule(&ty, from, &to).is_none()
            && is.link_rule(&ty, from, &to).is_some()
    });
    match let_go {
        true => Gone::NotAsked("the model allows the link now".into()),
        false => Gone::Closed,
    }
}

/// A finding of the base on an item's own place, fields or text, or a document's: closed when the
/// base's model finds it no more.
fn alone_gone(base_ws: &Workspace, head_ws: &Workspace, lost: &Lost, d: &Diagnostic) -> Gone {
    let model = &base_ws.project().model;
    let head = head_ws.project();
    let not = |why: String| Gone::NotAsked(why);
    let has =
        |found: Vec<Diagnostic>| (found.iter()).any(|f| f.code == d.code && field(f) == field(d));
    // A document's finding is named by the item that starts where its tag would be.
    let own = |&i: &usize| has(crate::check::alone(model, base_ws.item(i), true));
    let Some(i) = item_of(base_ws, d).filter(own) else {
        return match head.doc(&d.file) {
            None => not(lost.why(&d.file, "").into()),
            Some(doc) => match has(crate::check::document_alone(model, doc)) {
                true => not("the model no longer asks for it".into()),
                false => Gone::Closed,
            },
        };
    };
    let was = base_ws.item(i);
    if was.id.is_empty() {
        return Gone::Closed;
    }
    let Some(&i) = head_ws.graph().by_id.get(&was.id) else {
        return not(lost.why(&was.file, &was.id).into());
    };
    let is = &head.items[i];
    let found = match is.item_type == was.item_type {
        true => crate::check::alone(model, is, true),
        false => {
            let mut as_before = is.clone();
            as_before.item_type = was.item_type.clone();
            crate::check::alone(model, &as_before, true)
        }
    };
    if !has(found) {
        return Gone::Closed;
    }
    // An obsolete item is checked as any other: that it is one took no finding away.
    not(if is.item_type != was.item_type {
        format!("{TYPE_NOW} {}", is.item_type)
    } else {
        "the model no longer asks for it".into()
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::change::tests::git;
    use super::*;
    use crate::api::{Access, report::report};

    const KEY: &str = "fields: [{name: key, type: string, unique: true}]";

    pub(in crate::api::report) fn id(n: usize) -> String {
        format!("{n:08}-0000-4000-8000-000000000000")
    }

    /// Item `n` of type `ty`: with `text`, further attributes and its links, `TYPE N`.
    pub(in crate::api::report) fn item(
        n: usize,
        ty: &str,
        more: &str,
        text: &str,
        links: &[&str],
    ) -> String {
        let links: String = (links.iter())
            .map(|l| {
                let (ty, to) = l.split_once(' ').unwrap();
                let (project, to) = match to.split_once(':') {
                    Some((p, to)) => (format!(" project=\"{p}\""), to),
                    None => (String::new(), to),
                };
                let to = id(to.parse().unwrap());
                format!("<tyr-link type=\"{ty}\" target=\"{to}\"{project}/>\n")
            })
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\" key=\"R-{n}\"{more}>\n{text}\n{links}</tyr-item>\n\n",
            id(n)
        )
    }

    pub(in crate::api::report) fn req(n: usize) -> String {
        item(n, "req", "", "It shall hold.", &[])
    }

    pub(in crate::api::report) fn model(types: &str, links: &str) -> String {
        format!(
            "vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n{types}links:\n{links}"
        )
    }

    pub(in crate::api::report) fn types() -> String {
        (["req", "sys", "test", "note"].iter())
            .map(|t| format!("  - {{name: {t}, {KEY}}}\n"))
            .collect()
    }

    pub(in crate::api::report) type Files<'a> = &'a [(&'a str, String)];

    fn write(p: &std::path::Path, files: Files) {
        for (rel, text) in files {
            let path = p.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    /// The report of `head` over `base` (an empty text takes the file away); `None` without git.
    pub(in crate::api::report) fn over(
        base: Files,
        head: Files,
        paths: &[&str],
    ) -> Option<ReportResult> {
        if !(crate::vcs::command_outside_repository("git").arg("--version"))
            .output()
            .is_ok_and(|o| o.status.success())
        {
            eprintln!("git is not installed: skipped");
            return None;
        }
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        write(p, base);
        git(p, &["init", "-q"]);
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "First"]);
        write(p, head);
        for (rel, _) in head.iter().filter(|(_, text)| text.is_empty()) {
            std::fs::remove_file(p.join(rel)).unwrap();
        }
        let ws = Workspace::open(p, Access::ReadOnly).unwrap();
        let args = ReportArgs {
            base: Some("HEAD".into()),
            strict: true,
            paths: paths.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        };
        Some(report(&ws, &args).unwrap())
    }

    /// Per item, what the report says of its gaps: `closed`, or why it is not asked for. The
    /// findings of missing links say the same.
    fn told(r: &ReportResult) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for g in r.gaps.as_ref().unwrap() {
            out.extend((g.closed.rows.iter()).map(|n| (n.name.clone(), "closed".to_string())));
            let not = g.no_longer_asked.rows.iter();
            out.extend(not.map(|n| (n.item.name.clone(), n.reason.clone())));
        }
        out.sort();
        let f = r.findings.as_ref().unwrap();
        let link = |d: &&Diagnostic| {
            d.code.as_str().ends_with("going-link") || d.code.as_str().ends_with("coming-link")
        };
        let name = |d: &Diagnostic| d.item.clone().unwrap();
        let mut found: Vec<(String, String)> = (f.closed.rows.iter().filter(link))
            .map(|d| (name(d), "closed".to_string()))
            .collect();
        let not = (f.no_longer_asked.rows.iter()).filter(|n| link(&&n.finding));
        found.extend(not.map(|n| (name(&n.finding), n.reason.clone())));
        found.sort();
        assert_eq!(found, out, "findings and gaps differ");
        let v = r.verdict.as_ref().unwrap().change.as_ref().unwrap();
        let closed = out.iter().filter(|(_, w)| w == "closed").count();
        assert_eq!(
            (v.gaps_closed, v.gaps_no_longer_asked),
            (closed, out.len() - closed)
        );
        assert_eq!(v.findings_closed, f.closed.count);
        assert_eq!(v.findings_no_longer_asked, f.no_longer_asked.count);
        out
    }

    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut out: Vec<_> = (all.iter())
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        out.sort();
        out
    }

    const VERIFIES: &str = "  - {name: verifies, from: test, to: req, require_incoming: true}\n";
    const EXPLAINS: &str = "  - {name: explains, from: note, to: req, require_incoming: true}\n";

    /// <tyr-item id="5b1d0a7e-6a7f-4a39-9d3c-2f0f7c5f9b14" type="unittest">
    /// A gap of the base is closed only by the link: one whose item is made obsolete, removed or
    /// given another type, or whose rule is gone, is no longer asked for, with that reason, also
    /// when the item got its test in the same change and is obsolete; an item that got the link
    /// is closed though its rule went. A gap that stays is neither. The findings say the same.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_gap_is_closed_only_by_its_link() {
        let base = (1..=7).map(req).collect::<String>();
        let head = [
            item(1, "req", " obsolete=\"true\"", "It shall hold.", &[]),
            item(3, "sys", "", "It shall hold.", &[]),
            req(4),
            item(5, "req", " obsolete=\"true\"", "It shall hold.", &[]),
            req(6),
            req(7),
            item(14, "test", "", "Shows.", &["verifies 4"]),
            item(15, "test", "", "Shows.", &["verifies 5"]),
            item(16, "note", "", "Says.", &["explains 6"]),
        ];
        let Some(r) = over(
            &[
                (
                    "tyr-model.yaml",
                    model(&types(), &[VERIFIES, EXPLAINS].concat()),
                ),
                ("r.md", base),
            ],
            &[
                (
                    "tyr-model.yaml",
                    model(
                        &types(),
                        &format!("{VERIFIES}  - {{name: explains, from: note, to: req}}\n"),
                    ),
                ),
                ("r.md", head.concat()),
            ],
            &[],
        ) else {
            return;
        };
        let (obsolete, ty) = ("it is now obsolete", "its type is now sys");
        let expected = pairs(&[
            // verifies: R-6 and R-7 still lack it.
            ("R-1", obsolete),
            ("R-2", REMOVED),
            ("R-3", ty),
            ("R-4", "closed"),
            ("R-5", obsolete),
            // explains
            ("R-1", obsolete),
            ("R-2", REMOVED),
            ("R-3", ty),
            ("R-4", "the rule is gone"),
            ("R-5", obsolete),
            ("R-6", "closed"),
            ("R-7", "the rule is gone"),
        ]);
        assert_eq!(told(&r), expected);
        assert_eq!(r.verdict.unwrap().change.unwrap().gaps_introduced, 0);
    }

    /// <tyr-item id="d2a5b1f3-0c55-4a0b-8b0e-61c8c0b8a2c7" type="unittest">
    /// A rule that asks for less closes nothing: an item with a link it had before that the rule
    /// did not count is no longer asked for the one it lacks, one that got such a link is
    /// closed, and one excepted, or now under another rule for the link, is told so. An item
    /// moved out of the paths given is told so, and is closed when it got the link.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_rule_that_asks_for_less_closes_nothing() {
        let notes = [1, 2].map(|n| {
            let links = [format!("verifies {n}")];
            item(10 + n, "note", "", "Says.", &[&links[0]])
        });
        let rule = |from: &str, to: &str, incoming: &str| {
            format!(
                "  - {{name: verifies, from: {from}, to: {to}, require_incoming: {incoming}}}\n"
            )
        };
        let free = "  - {name: verifies, from: note, to: req}\n";
        let base = |links: String, text: String| {
            [("tyr-model.yaml", model(&types(), &links)), ("r.md", text)]
        };
        let reqs = [req(1), req(2), req(3)].concat();
        let Some(r) = over(
            &base(
                rule("test", "req", "true"),
                [reqs.clone(), notes[0].clone()].concat(),
            ),
            &base(
                rule("[test, note]", "req", "true"),
                [reqs.clone(), notes.concat()].concat(),
            ),
            &[],
        ) else {
            return;
        };
        // R-3 lacks it by both rules, in other words: its finding is a new one, as before.
        let had = "the rule counts a link now that the item had already";
        let g = &r.gaps.as_ref().unwrap()[0];
        assert_eq!(
            g.closed.rows.iter().map(|n| &n.name).collect::<Vec<_>>(),
            ["R-2"]
        );
        let not: Vec<_> = (g.no_longer_asked.rows.iter())
            .map(|n| (n.item.name.as_str(), n.reason.as_str()))
            .collect();
        assert_eq!((not, g.introduced.count), (vec![("R-1", had)], 0));

        // Another rule for the same link, beside one of two.
        let two = |a: &str| [rule("test", a, "true"), rule("test", "sys", "true")].concat();
        let r = over(
            &base(two("req"), [req(1), req(2)].concat()),
            &base(
                [rule("note", "req", "true"), rule("test", "sys", "true")].concat(),
                [req(1), req(2), notes[1].clone()].concat(),
            ),
            &[],
        )
        .unwrap();
        let another =
            "another rule asks for the link now: Every req needs a verifies link from note";
        assert_eq!(told(&r), pairs(&[("R-1", another), ("R-2", "closed")]));

        // Excepted.
        let except = "{except: [{items: 'key == \"R-1\"', reason: Not now.}]}";
        let r = over(
            &base(
                [rule("test", "req", "true"), free.into()].concat(),
                [req(1), req(2)].concat(),
            ),
            &base(
                [rule("test", "req", except), free.into()].concat(),
                [req(1), req(2)].concat(),
            ),
            &[],
        )
        .unwrap();
        let g = &r.gaps.as_ref().unwrap()[0];
        assert_eq!(
            (
                g.closed.count,
                g.no_longer_asked.count,
                g.now_excepted.count
            ),
            (0, 0, 1)
        );
        let v = r.verdict.as_ref().unwrap().change.as_ref().unwrap();
        assert_eq!((v.gaps_closed, v.gaps_now_excepted), (0, 1));
        let said = "0 introduced, 0 closed, 1 excepted now";
        assert_eq!(r.markdown().matches(said).count(), 2, "{}", r.markdown());
        let f = r.findings.as_ref().unwrap();
        assert_eq!((f.closed.count, f.no_longer_asked.rows.len()), (0, 1));
        assert_eq!(f.no_longer_asked.rows[0].reason, "the rule excepts it now");

        // Moved out of the paths given.
        let m = || ("tyr-model.yaml", model(&types(), VERIFIES));
        let r = over(
            &[m(), ("a/r.md", [req(1), req(2), req(3)].concat())],
            &[
                m(),
                ("a/r.md", req(3)),
                ("b/r.md", [req(1), req(2)].concat()),
                ("b/t.md", item(12, "test", "", "Shows.", &["verifies 2"])),
            ],
            &["a"],
        )
        .unwrap();
        let outside = "it is outside the paths given now";
        assert_eq!(told(&r), pairs(&[("R-1", outside), ("R-2", "closed")]));
    }

    /// <tyr-item id="0f3f6f0e-2d0c-4c56-9a0d-6e3d5b7c1a98" type="unittest">
    /// The gaps of another project's items are told as those here: closed by a link here, no
    /// longer asked for when the item there is obsolete or removed; and when that project is not
    /// there at the head, neither: a note says that it is not known.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_gap_of_another_project_is_told_as_one_here() {
        let other = |items: String| {
            [
                (
                    "prod/tyr-model.yaml",
                    format!("id: prod\nitems:\n  - {{name: need, {KEY}}}\n"),
                ),
                ("prod/n.md", items),
            ]
        };
        let own = "id: own\nexternals:\n  - {id: prod, path: prod}\n";
        let rule = "  - {name: meets, from: req, to: \"prod:need\", require_incoming: true}\n";
        let m = format!("{own}{}", model(&types(), rule));
        let need = |n, more: &str| item(n, "need", more, "It shall hold.", &[]);
        let base = || {
            let mut all = vec![("tyr-model.yaml", m.clone()), ("r.md", req(9))];
            all.extend(other((1..=4).map(|n| need(n, "")).collect()));
            all
        };
        let mut head = vec![(
            "r.md",
            item(9, "req", "", "It shall hold.", &["meets prod:1"]),
        )];
        let needs = [need(1, ""), need(2, " obsolete=\"true\""), need(4, "")];
        head.extend(other(needs.concat()));
        let Some(r) = over(&base(), &head, &[]) else {
            return;
        };
        let expected = [
            ("prod:R-1", "closed"),
            ("prod:R-2", "it is now obsolete"),
            ("prod:R-3", REMOVED),
        ];
        assert_eq!(told(&r), pairs(&expected));

        let gone = [("tyr-model.yaml", m.replace("path: prod", "path: gone"))];
        let r = over(&base(), &gone, &[]).unwrap();
        assert_eq!(told(&r), []);
        let note = "whether items of project 'prod' that lacked a link at HEAD (4) have it now is not known (it is not available): none is given as closed";
        assert!(r.notes.iter().any(|n| n == note), "{:?}", r.notes);
    }

    /// <tyr-item id="3c1b9e0d-7a52-4f0c-a6d4-90b1f1a5e2d6" type="unittest">
    /// A finding on an item's own fields or text is closed when the item was repaired, though the
    /// model changed too, and no longer asked for when the item would still have it by the
    /// base's model: the rule went, the item was removed or has another type. A document's
    /// likewise. One the head still has in other words is as before.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_wording_finding_is_closed_only_by_a_repair() {
        let types = |rules: &str, class: &str| {
            format!(
                "  - name: req\n{rules}    fields: [{{name: key, type: string, unique: true}}, {{name: class, type: {class}}}]\n  - {{name: sys, {KEY}}}\ndocuments:\n  fields: [{{name: owner, type: string{}}}]\n",
                if rules.is_empty() {
                    ""
                } else {
                    ", required: true"
                }
            )
        };
        let strict = "    required_words: [shall]\n    forbidden_words: [easily, quickly]\n    required_paragraphs: [\"Why:\"]\n    one_requirement: true\n";
        let bad = "It holds easily.";
        let whole = |n, text: &str| item(n, "req", "", &format!("{text}\n\nWhy: so."), &[]);
        let reqs = |n: &[usize]| n.iter().map(|&n| whole(n, bad)).collect::<String>();
        let m = |t: String| {
            (
                "tyr-model.yaml",
                format!("vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n{t}"),
            )
        };
        let two = "It shall hold. It shall stay.";
        let more = [
            item(5, "req", " class=\"9\"", "It shall hold.\n\nWhy: so.", &[]),
            item(6, "req", " class=\"9\"", "It shall hold.\n\nWhy: so.", &[]),
            whole(7, two),
            whole(8, two),
            item(9, "req", "", "It shall hold.", &[]),
        ];
        let base = [
            m(types(strict, "{type: enum, values: [\"1\"]}")),
            ("r.md", [reqs(&[1, 2, 3, 4]), more.concat()].concat()),
        ];
        let head = [
            m(types("", "string")),
            (
                "r.md",
                [
                    whole(1, bad),
                    whole(2, "It shall hold."),
                    item(4, "sys", "", &format!("{bad}\n\nWhy: so."), &[]),
                    item(5, "req", " class=\"9\"", "It shall hold.\n\nWhy: so.", &[]),
                    item(6, "req", " class=\"1\"", "It shall hold.\n\nWhy: so.", &[]),
                    whole(7, two),
                    whole(8, "It shall hold."),
                    item(9, "req", "", "It shall hold.", &[]),
                ]
                .concat(),
            ),
        ];
        let Some(r) = over(&base, &head, &[]) else {
            return;
        };
        let f = r.findings.unwrap();
        let mut said: Vec<(String, String)> = (f.closed.rows.iter())
            .map(|d| (d, "closed"))
            .chain(
                f.no_longer_asked
                    .rows
                    .iter()
                    .map(|n| (&n.finding, n.reason.as_str())),
            )
            .map(|(d, why)| {
                let of = d.item.clone().unwrap_or_else(|| d.file.clone());
                (format!("{of} {}", d.code.as_str()), why.to_string())
            })
            .collect();
        said.sort();
        // The document's `owner` is named by the item on its first line.
        let model = "the model no longer asks for it";
        let expected = pairs(&[
            ("R-1 forbidden-word", model),
            ("R-1 missing-required-word", model),
            ("R-2 forbidden-word", "closed"),
            ("R-2 missing-required-word", "closed"),
            ("R-3 forbidden-word", REMOVED),
            ("R-3 missing-required-word", REMOVED),
            ("R-4 forbidden-word", "its type is now sys"),
            ("R-4 missing-required-word", "its type is now sys"),
            ("R-5 invalid-field-value", model),
            ("R-6 invalid-field-value", "closed"),
            ("R-7 several-requirements", model),
            ("R-8 several-requirements", "closed"),
            ("R-9 missing-paragraph", model),
            ("R-1 missing-field", model),
        ]);
        assert_eq!(said, expected);

        // One of two words is let through, the other still found.
        let less = strict.replace("easily, quickly", "quickly");
        let class = "string";
        let both = "It shall hold easily, quickly.";
        let r = over(
            &[m(types(strict, class)), ("r.md", whole(1, both))],
            &[m(types(&less, class)), ("r.md", whole(1, both))],
            &[],
        )
        .unwrap();
        let f = r.findings.unwrap();
        let counts = (f.introduced.count, f.closed.count, f.no_longer_asked.count);
        assert_eq!(counts, (1, 1, 0));
    }

    /// <tyr-item id="c4e80b16-93d7-4a5f-8b2c-6f1d7e0a9354" type="unittest">
    /// An item that stands where the model allows its type now, and a link it allows now, are
    /// told as let go, those moved away or taken out as closed; the same of a type of file.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_place_or_link_allowed_now_is_no_repair() {
        let test = |n| item(n, "test", "", "It is.", &["verifies 1"]);
        let m = |paths: &str, to: &str| {
            let types =
                types().replacen("{name: req,", &format!("{{name: req, paths: [{paths}],"), 1);
            let links = format!("  - {{name: verifies, from: test, to: [{to}]}}\n");
            ("tyr-model.yaml", model(&types, &links))
        };
        let base = [
            m("a/*", "sys"),
            ("b/r.md", req(1)),
            ("c/r.md", req(2)),
            ("t.md", (3..7).map(test).collect()),
            ("n.md", item(9, "note", "", "It is.", &[])),
        ];
        let head = [
            m("a/*, b/*", "sys, req"),
            ("a/r.md", req(2)),
            ("c/r.md", String::new()),
            (
                "t.md",
                [
                    test(3),
                    item(4, "test", "", "It is.", &[]),
                    item(5, "note", "", "It is.", &["verifies 1"]),
                ]
                .concat(),
            ),
        ];
        let Some(r) = over(&base, &head, &[]) else {
            return;
        };
        let f = r.findings.unwrap();
        let mut said: Vec<(String, String)> = (f.closed.rows.iter())
            .map(|d| (d, "closed"))
            .chain((f.no_longer_asked.rows.iter()).map(|n| (&n.finding, n.reason.as_str())))
            .filter(|(d, _)| d.code.as_str().ends_with("-allowed"))
            .map(|(d, why)| {
                let of = d.item.clone().unwrap();
                (format!("{of} {}", d.code.as_str()), why.to_string())
            })
            .collect();
        said.sort();
        let expected = pairs(&[
            ("R-1 path-not-allowed", "the model no longer asks for it"),
            ("R-2 path-not-allowed", "closed"),
            ("R-3 link-not-allowed", "the model allows the link now"),
            ("R-4 link-not-allowed", "closed"),
            // Another type of its own: refused still, in other words.
            ("R-5 link-not-allowed", "closed"),
            ("R-6 link-not-allowed", REMOVED),
        ]);
        assert_eq!(said, expected);
    }

    /// <tyr-item id="e1b75d3a-48c2-4f96-a07e-5d9c3b2f8a61" type="unittest">
    /// An item whose file the project reads no more is not told as removed, nor one of a project
    /// that the model names no more; one taken out of its file is. Of an item given another type
    /// while its rule counts another link too, only a link it did not have closes the gap.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn why_an_item_is_not_there_and_a_link_it_had() {
        let m = ("tyr-model.yaml", model(&types(), VERIFIES));
        let base = [
            m.clone(),
            ("a.md", req(1)),
            ("b.md", [req(2), req(3)].concat()),
        ];
        let head = [m, (".tyrignore", "a.md\n".into()), ("b.md", req(3))];
        let Some(r) = over(&base, &head, &[]) else {
            return;
        };
        let expected = [("R-1", FILE_LEFT_OUT), ("R-2", REMOVED)];
        assert_eq!(told(&r), pairs(&expected));

        let rule = |to: &str, any: &str| {
            let links = format!(
                "  - {{name: verifies, from: test, to: {to}, require_incoming: {any}}}\n  - {{name: shows, from: note, to: {to}}}\n"
            );
            ("tyr-model.yaml", model(&types(), &links))
        };
        let note = |n, to: usize| item(n, "note", "", "It is.", &[&format!("shows {to}")]);
        let r = over(
            &[
                rule("req", "true"),
                ("r.md", [req(1), req(2), note(5, 1)].concat()),
            ],
            &[
                rule("sys", "{any_of: [shows]}"),
                (
                    "r.md",
                    [
                        item(1, "sys", "", "It shall hold.", &[]),
                        item(2, "sys", "", "It shall hold.", &[]),
                        note(5, 1),
                        note(6, 2),
                    ]
                    .concat(),
                ),
            ],
            &[],
        )
        .unwrap();
        let had = "the rule counts a link now that the item had already";
        assert_eq!(told(&r), pairs(&[("R-1", had), ("R-2", "closed")]));
    }

    /// <tyr-item id="a9b4f7c2-5d1e-4e7a-8c39-1b7d2c6e0f53" type="unittest">
    /// The rules of a version are judged on the other's items only when a gap is gone, and then
    /// once for all of them: with 40 gaps gone as with one, and not at all with none.
    /// <tyr-link type="verifies" target="396137ba-c69b-4aed-b86a-7c9e4dab008b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_rules_are_judged_once_for_all_gaps_gone() {
        let open = |obsolete: usize| {
            let text: String = (1..=40)
                .map(|n| match n <= obsolete {
                    true => item(n, "req", " obsolete=\"true\"", "It shall hold.", &[]),
                    false => req(n),
                })
                .collect();
            let d = tempfile::tempdir().unwrap();
            let links = [VERIFIES, EXPLAINS].concat();
            write(
                d.path(),
                &[("tyr-model.yaml", model(&types(), &links)), ("r.md", text)],
            );
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let scope = Scope::resolve(&ws, &[]).unwrap();
            let rules = crate::api::coverage::rules(&ws, &scope, &[], &[], true);
            (d, ws, rules)
        };
        let (_a, was, base) = open(0);
        let counted = [0, 1, 40].map(|n| {
            let (_d, ws, head) = open(n);
            let scope = Scope::resolve(&ws, &[]).unwrap();
            let (fates, steps) =
                crate::growth::steps(|| fates((&was, &base), (&ws, &head), &scope));
            assert!(fates.iter().all(|f| f.len() == n));
            steps
        });
        assert_eq!(counted[0], 0);
        assert!(counted[1] > 0 && counted[1] == counted[2], "{counted:?}");
    }

    /// <tyr-item id="7e4d9b20-c1f8-4a35-9d6e-3b0c8a5f2e17" type="unittest">
    /// With 4,000 items made obsolete, each with a gap and a finding, the reports on the change
    /// take less than 64 times the steps and allocations of 250 (quadratic: 256), and neither
    /// reads a version of a file more often: what became of an item is told of what was read.
    /// <tyr-link type="verifies" target="396137ba-c69b-4aed-b86a-7c9e4dab008b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_of_many_items_is_reported_in_linear_time() {
        use crate::growth::{LIMIT, growth};
        let open = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            let text = |more: &str| -> String {
                (1..=n)
                    .map(|n| item(n, "req", more, "It holds.", &[]))
                    .collect()
            };
            write(
                d.path(),
                &[
                    ("tyr-model.yaml", model(&types(), VERIFIES)),
                    ("r.md", text("")),
                ],
            );
            git(d.path(), &["init", "-q"]);
            git(d.path(), &["add", "-A"]);
            git(d.path(), &["commit", "-qm", "First"]);
            write(d.path(), &[("r.md", text(" obsolete=\"true\""))]);
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            (d, ws)
        };
        if (crate::vcs::command_outside_repository("git").arg("--version"))
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let (small, large) = (open(250), open(4000));
        for since in [false, true] {
            let parsed = std::cell::RefCell::new(Vec::new());
            let run = |ws: &Workspace, n: usize| {
                let _ = crate::api::history::take_parsed();
                let rev = Some("HEAD".to_string());
                let args = match since {
                    true => ReportArgs {
                        since: rev,
                        ..Default::default()
                    },
                    false => ReportArgs {
                        base: rev,
                        ..Default::default()
                    },
                };
                let r = report(ws, &args).unwrap();
                match r.since {
                    Some(s) => assert_eq!((s.now_obsolete, s.changed.count), (n, n)),
                    None => {
                        let v = r.verdict.unwrap().change.unwrap();
                        assert_eq!((v.gaps_closed, v.gaps_no_longer_asked), (0, n));
                    }
                }
                let read = crate::api::history::take_parsed().len();
                parsed.borrow_mut().push(read);
            };
            let g = growth(250, || run(&small.1, 250), || run(&large.1, 4000));
            assert!(g.ratio() < LIMIT, "since: {since}: {g}");
            let parsed = parsed.into_inner();
            assert_eq!(parsed[0], parsed[1]);
            // Two versions of the file, for `diff` and for `impact`.
            assert!(parsed[0] <= 4, "since: {since}: {parsed:?}");
        }
    }

    /// <tyr-item id="b50d0df3-17b2-42e0-9590-3901f311d694" type="unittest">
    /// A link that waited for a review, never reviewed or suspect, is no longer asked for where the
    /// head's model turns review off for its type or has the type no more, with that reason, and
    /// counts as no review done; it is closed when it is reviewed at the head, or gone with its
    /// item or by itself. A type whose review stays on is judged as before.
    /// <tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_review_turned_off_closes_nothing() {
        let note = |n: usize, link: &str, reviewed: &str| {
            let text = item(n, "note", "", "Says.", &[link]);
            match reviewed {
                "" => text,
                r => text.replace(" target=", &format!(" reviewed=\"{r}\" target=")),
            }
        };
        let on = "  - {name: explains, from: note, to: req, review: true}\n";
        let recorded = |target: String| {
            let d = tempfile::tempdir().unwrap();
            write(
                d.path(),
                &[("tyr-model.yaml", model(&types(), on)), ("r.md", target)],
            );
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            crate::review::fingerprint(&ws.project().model, ws.item(0))
        };
        let was = item(1, "req", "", "It should hold.", &[]);
        let (stale, current) = (recorded(was), recorded(req(1)));
        let base = [
            req(1),
            note(11, "explains 1", ""),
            note(12, "explains 1", &stale),
            note(13, "explains 1", &stale),
            note(14, "explains 1", &stale),
            note(15, "explains 1", &stale),
            note(16, "shows 1", &stale),
            note(17, "shows 1", &stale),
        ];
        let links = |explains: &str| {
            format!("{explains}  - {{name: shows, from: note, to: req, review: true}}\n")
        };
        for (explains, why) in [
            (
                "  - {name: explains, from: note, to: req}\n",
                "review was turned off for 'explains'",
            ),
            ("", "the model has no link type 'explains' any more"),
        ] {
            let head = [
                req(1),
                note(11, "explains 1", ""),
                note(12, "explains 1", &stale),
                note(13, "explains 1", &current),
                item(14, "note", "", "Says.", &[]),
                note(16, "shows 1", &stale),
                note(17, "shows 1", &current),
            ];
            let Some(r) = over(
                &[
                    ("tyr-model.yaml", model(&types(), &links(on))),
                    ("r.md", base.concat()),
                ],
                &[
                    ("tyr-model.yaml", model(&types(), &links(explains))),
                    ("r.md", head.concat()),
                ],
                &[],
            ) else {
                return;
            };
            let f = r.findings.as_ref().unwrap();
            let waits =
                |d: &Diagnostic| d.code == Code::SuspectLink || d.code == Code::UnreviewedLink;
            let mut said: Vec<(String, String)> = (f.closed.rows.iter().filter(|d| waits(d)))
                .map(|d| (d.item.clone().unwrap(), "closed".into()))
                .collect();
            let not = f.no_longer_asked.rows.iter().filter(|n| waits(&n.finding));
            said.extend(not.map(|n| (n.finding.item.clone().unwrap(), n.reason.clone())));
            said.sort();
            let expected = pairs(&[
                ("R-11", why),
                ("R-12", why),
                ("R-13", "closed"),
                ("R-14", "closed"),
                ("R-15", "closed"),
                ("R-17", "closed"),
            ]);
            assert_eq!(said, expected);
            let v = r.verdict.unwrap().change.unwrap();
            assert_eq!(v.findings_no_longer_asked, 2);
            // R-17: reviews of a type that asks for none are not listed.
            assert_eq!(v.reviews_done, 1);
        }
    }
}
