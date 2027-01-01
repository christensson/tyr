//! What a change reaches: the walk of `impact` over the links.

use super::*;
use crate::graph::WorldEdge;
use crate::review::{LinkReview, edge_review};

/// What [`affected`] finds, as [`ImpactResult`] gives it.
pub(super) struct Reach {
    pub(super) affected: Vec<AffectedItem>,
    pub(super) also_changed: usize,
    pub(super) upstream: Vec<AffectedItem>,
    pub(super) reaches: Vec<Reached>,
}

/// How an affected item is marked, in every front end: whether the link it was reached by
/// still needs a review (`review`, then `reviewed`, of an [`AffectedItem`]).
pub fn review_mark(review: Option<&str>, reviewed: bool) -> Option<&str> {
    review.or(reviewed.then_some("reviewed since"))
}

/// What changed in a modified item, in every front end: `text, fields`; of one that affects
/// nothing downstream, why: `only fields that need no review`. One made obsolete or put in
/// force again says that first, and `fields` only where others changed too (`other_fields`).
pub fn modified_words(
    parts: &[String],
    affects: bool,
    became: Option<Became>,
    other_fields: bool,
) -> String {
    let parts = parts.iter().map(String::as_str);
    let parts: Vec<&str> = parts
        .filter(|p| became.is_none() || other_fields || *p != "fields")
        .collect();
    if affects {
        let all: Vec<&str> = became.map(Became::words).into_iter().chain(parts).collect();
        return all.join(", ");
    }
    let words: Vec<&str> = (parts.iter())
        .filter_map(|p| match *p {
            "fields" => Some("fields that need no review"),
            "links" => Some("its links"),
            crate::api::diff::REVIEW_REMOVED => Some("a review removed"),
            "file" => Some("its file"),
            // Its white space: the way it is written.
            _ => None,
        })
        .collect();
    match (became.map(Became::words), words.is_empty()) {
        (Some(b), true) => b.to_string(),
        (Some(b), false) => format!("{b}, {}", words.join(" and ")),
        (None, true) => "only the way it is written".to_string(),
        (None, false) => format!("only {}", words.join(" and ")),
    }
}

/// [`modified_words`] below the heading of what became of the item (`Change::GROUPS`), which
/// says that already: the rest.
pub fn below_heading(words: &str, became: Option<Became>) -> &str {
    let rest = became.and_then(|b| words.strip_prefix(b.words()));
    rest.map_or(words, |r| r.trim_start_matches(", "))
}

/// How many items downstream are not listed as affected because they changed themselves
/// ([`ImpactResult::also_changed`]), in words.
pub fn also_changed(n: usize) -> String {
    format!(
        "{n} more changed {}",
        if n == 1 { "itself" } else { "themselves" }
    )
}

/// [`also_changed`] as a line below the items affected, or in their place when there are
/// `none`.
pub fn also_changed_line(n: usize, none: bool) -> String {
    match none {
        true => {
            let who = if n == 1 { "itself" } else { "themselves" };
            format!("(none but {n} that changed {who}, listed above)")
        }
        false => format!("{}: listed above", also_changed(n)),
    }
}

/// Which of two links to one item says more of what is to do: a suspect one, then an
/// unreviewed one.
fn urgency(review: Option<&str>) -> usize {
    match review {
        Some("suspect") => 2,
        Some(_) => 1,
        None => 0,
    }
}

/// An item as `via` names it: its key, else its short id, `PROJECT:KEY` in another project.
fn name(s: &ItemSummary) -> String {
    let own = s.key.as_deref().unwrap_or(&s.short_id);
    match &s.project {
        Some(p) => format!("{p}:{own}"),
        None => own.to_string(),
    }
}

/// What refers to a modified item that affects others, in the order of the files
/// ([`ImpactResult::refers`]). A list or a table only shows an item, so its entries do not
/// count; an obsolete item needs no look, and one that changed itself or is affected is
/// listed already.
pub(super) fn refers(
    (ws, ends): (&Workspace, &Ends),
    w: &World,
    changed: &[ChangedItem],
    affected: &[AffectedItem],
    working_tree: bool,
) -> Vec<Refers> {
    let modified: HashMap<ItemRef, &ChangedItem> = (changed.iter())
        .filter(|c| c.affects && c.change == Change::Modified)
        .filter_map(|c| {
            let project = (c.item.project.as_deref()).map_or(Some(0), |p| w.index_of(p))?;
            let id = crate::scan::canonical_id(&c.item.id);
            let item = *w.member(project)?.graph.by_id.get(&id)?;
            Some((ItemRef { project, item }, c))
        })
        .collect();
    if modified.is_empty() {
        return Vec::new();
    }
    let ours = |s: &&ItemSummary| s.project.is_none();
    let listed: HashSet<&str> = (affected.iter().map(|a| &a.item).filter(ours))
        .map(|s| s.id.as_str())
        .collect();
    let mut themselves: HashMap<&str, Vec<&ChangedItem>> = HashMap::new();
    for c in changed.iter().filter(|c| c.affects && ours(&&c.item)) {
        themselves.entry(&c.item.id).or_default().push(c);
    }
    let listed = |it: &crate::scan::Item| {
        listed.contains(it.id.as_str())
            || (themselves.get(it.id.as_str())).is_some_and(|all| is_among(all, it, working_tree))
    };
    let project = ws.project();
    let mut out: Vec<Refers> = Vec::new();
    // Where `out` has an item, or a line of a document.
    let mut place: HashMap<(Option<usize>, &str, usize), usize> = HashMap::new();
    for r in project.refs.iter().filter(|r| r.list.is_none()) {
        let host = r.item.map(|i| &project.items[i]);
        if host.is_some_and(|it| it.obsolete || listed(it)) {
            continue;
        }
        let crate::refs::Target::Found { item, .. } = crate::refs::target(w, r) else {
            continue;
        };
        let Some(c) = modified.get(&item) else {
            continue;
        };
        let key = match r.item {
            Some(i) => (Some(i), "", 0),
            None => (None, r.file.as_str(), r.line),
        };
        let at = *place.entry(key).or_insert_with(|| {
            out.push(Refers {
                item: r.item.map(|i| ends.item(ItemRef::local(i))),
                file: r.file.clone(),
                line: r.line,
                to: Vec::new(),
            });
            out.len() - 1
        });
        let to = name(&c.item);
        if !out[at].to.contains(&to) {
            out[at].to.push(to);
        }
    }
    out
}

/// Whether `it` is one of the changed items `all`, which have its id. Another item may have had
/// that id for a while: in the `working_tree` the place tells which one changed.
fn is_among(all: &[&ChangedItem], it: &crate::scan::Item, working_tree: bool) -> bool {
    let here = |c: &&ChangedItem| {
        c.change != Change::Removed && c.item.file == it.file && c.item.line == it.line
    };
    !working_tree || all.iter().any(here)
}

/// The items the changed ones reach, breadth-first over this project and those its model
/// lists (`listed`): downstream, and upstream of a change in another project
/// ([`ImpactResult::upstream`]).
///
/// An item of another project is listed only when it was reached through this project: a
/// product hears of its customers' items, a customer not of the product's own tests. No
/// other project is walked, although one a listed project lists is loaded too: a customer
/// would hear of another customer.
///
/// A changed item that affects others is walked on from, and only counted where a change
/// reaches it; the link it was reached by is noted in `changed` when it waits for a review.
/// One that was only reviewed is listed as any other. Of several links that reach an item,
/// also one to a removed item, one that waits for a review is named before one that does
/// not, from however far; `distance` stays that of the nearest. `reviews`: the links reviewed
/// since the base. `ends` names the items, as the versions compared called them.
pub(super) fn affected(
    ends: &Ends,
    w: &World,
    listed: &Listed,
    reviews: &Reviews,
    listed_changes: &mut [ChangedItem],
    working_tree: bool,
) -> Reach {
    let changed = &*listed_changes;
    let project_of = |c: &ChangedItem| match &c.item.project {
        None => Some(0),
        Some(p) => w.index_of(p),
    };
    // Each with the places of the items that have the id.
    let mut skipped: HashMap<(usize, String), Vec<&ChangedItem>> = HashMap::new();
    for c in changed.iter().filter(|c| c.affects) {
        if let Some(k) = project_of(c) {
            let id = crate::scan::canonical_id(&c.item.id);
            skipped.entry((k, id)).or_default().push(c);
        }
    }
    let id_of = |r: ItemRef| (r.project, crate::scan::canonical_id(&w.item(r).id));
    let is_changed = |r: ItemRef| {
        (skipped.get(&id_of(r))).is_some_and(|all| is_among(all, w.item(r), working_tree))
    };
    let entry = |r: ItemRef, distance: usize, link: &str, via: String| AffectedItem {
        item: ends.item(r),
        distance,
        link: link.to_string(),
        via,
        review: None,
        reviewed: false,
    };
    // The same for the item at the other end of `e`, seen from `from`, with how its link
    // stands.
    let state = |from: ItemRef, e: &WorldEdge| edge_review(w, from, e);
    let reached = |from: ItemRef, e: &WorldEdge, distance: usize, via: String| {
        let review = state(from, e);
        let (source, target) = match e.outgoing {
            true => (from, e.other),
            false => (e.other, from),
        };
        let l = w.link(e);
        let since = || {
            let ((k, id), to) = (id_of(source), crate::scan::canonical_id(&l.target));
            reviews.contains(&(k, id, l.link_type.clone(), to))
        };
        AffectedItem {
            review: review.and_then(LinkReview::word).map(str::to_string),
            reviewed: review == Some(LinkReview::Current) && is_changed(target) && since(),
            ..entry(e.other, distance, &l.link_type, via)
        }
    };
    // Where the walk is: an item, whether it was reached through this project, and how far.
    let mut queue: VecDeque<(ItemRef, bool, usize)> = VecDeque::new();
    let mut seen: HashSet<(ItemRef, bool)> = HashSet::new();
    let mut out: Vec<(ItemRef, AffectedItem)> = Vec::new();
    let mut upstream: Vec<(ItemRef, AffectedItem)> = Vec::new();
    // The changed items reached, each with the state of the link most in need of a review.
    let mut themselves: HashMap<(usize, String), Option<&'static str>> = HashMap::new();
    // Every item reached, a changed one too, for the projects.
    let mut hit: Vec<ItemRef> = Vec::new();
    let starts = || {
        (changed.iter().filter(|c| c.affects))
            .filter_map(|c| Some((c, project_of(c)?)))
            .filter(|(_, k)| listed.sees(*k))
    };
    // Removed items have no place in the graph: every link of the walked projects that
    // still names one.
    let removed: HashMap<(usize, String), &ChangedItem> = starts()
        .filter(|(c, _)| c.change == Change::Removed)
        .map(|(c, k)| ((k, crate::scan::canonical_id(&c.item.id)), c))
        .collect();
    for (c, k) in starts().filter(|(c, _)| c.change != Change::Removed) {
        let id = crate::scan::canonical_id(&c.item.id);
        let Some(&item) = w.member(k).and_then(|m| m.graph.by_id.get(&id)) else {
            continue;
        };
        let r = ItemRef { project: k, item };
        if seen.insert((r, k == 0)) {
            queue.push_back((r, k == 0, 0));
        }
        for e in w.neighbours(r, Direction::Up) {
            let o = e.other;
            let ours = k == 0 || o.project == 0;
            if !e.outgoing && o.project != k && ours && listed.sees(o.project) {
                upstream.push((o, reached(r, &e, 1, name(&c.item))));
            }
        }
    }
    // Where `out` has an item.
    let mut place: HashMap<ItemRef, usize> = HashMap::new();
    let walked = (0..w.members.len()).filter(|&k| listed.sees(k) && !removed.is_empty());
    for (k, m) in walked.filter_map(|k| Some((k, w.member(k)?))) {
        for (item, it) in m.project.items.iter().enumerate() {
            for l in &it.links {
                let local = crate::graph::is_local(m.project, l);
                let to = match (&l.project, local) {
                    (Some(p), false) => w.index_of(p),
                    _ => Some(k),
                };
                let target = to.map(|to| (to, crate::scan::canonical_id(&l.target)));
                let Some((to, c)) = target.and_then(|t| Some((t.0, *removed.get(&t)?))) else {
                    continue;
                };
                let r = ItemRef { project: k, item };
                if !local && it.obsolete {
                    continue;
                }
                let via = name(&c.item);
                // Inside a project whatever names it is affected; from another one its link
                // says which of the two is upstream.
                let down = !local && {
                    let ty = crate::model::qualified(w.ids[to].unwrap_or(""), &c.item.item_type);
                    (m.project.model).direction(&l.link_type, &it.item_type, &ty) == Direction::Down
                };
                let through = k == 0 || to == 0;
                if down {
                    if through {
                        upstream.push((r, entry(r, 1, &l.link_type, via)));
                    }
                } else if seen.insert((r, through)) {
                    if through {
                        hit.push(r);
                    }
                    if through && !is_changed(r) {
                        place.insert(r, out.len());
                        out.push((r, entry(r, 1, &l.link_type, via)));
                    } else if through {
                        themselves.entry(id_of(r)).or_default();
                    }
                    queue.push_back((r, through, 1));
                }
            }
        }
    }
    while let Some((r, through, d)) = queue.pop_front() {
        let mut edges = w.neighbours(r, Direction::Down);
        edges.sort_by_key(|e| {
            let it = w.item(e.other);
            (e.other.project, &it.file, it.line)
        });
        for e in edges {
            let o = e.other;
            let through = through || o.project == 0;
            // Retired items need no review.
            if !listed.sees(o.project) || w.item(o).obsolete {
                continue;
            }
            if through {
                hit.push(o);
            }
            if through && o != r && is_changed(o) {
                let word = state(r, &e).and_then(LinkReview::word);
                let had = themselves.entry(id_of(o)).or_default();
                if urgency(word) > urgency(*had) {
                    *had = word;
                }
            }
            if !seen.insert((o, through)) {
                // Reached before: named by the link that waits for a review.
                if let Some(&at) = place.get(&o).filter(|_| through)
                    && urgency(state(r, &e).and_then(LinkReview::word))
                        > urgency(out[at].1.review.as_deref())
                {
                    let nearest = out[at].1.distance;
                    out[at].1 = reached(r, &e, nearest, name(&ends.item(r)));
                }
                continue;
            }
            if through && !is_changed(o) {
                place.insert(o, out.len());
                out.push((o, reached(r, &e, d + 1, name(&ends.item(r)))));
            }
            queue.push_back((o, through, d + 1));
        }
    }
    let mut had: HashSet<ItemRef> = out.iter().map(|(r, _)| *r).collect();
    upstream.retain(|(r, _)| !w.item(*r).obsolete);
    hit.extend(upstream.iter().map(|(r, _)| *r));
    upstream.retain(|(r, _)| !is_changed(*r) && had.insert(*r));
    let mut reaches: Vec<Reached> = Vec::new();
    let mut counted: HashSet<ItemRef> = HashSet::new();
    for r in hit {
        let Some(p) = w.ids[r.project].filter(|_| !r.is_local() && counted.insert(r)) else {
            continue;
        };
        match reaches.iter_mut().find(|x| x.project == p) {
            Some(x) => x.items += 1,
            None => reaches.push(Reached {
                project: p.to_string(),
                items: 1,
            }),
        }
    }
    let sorted = |mut list: Vec<(ItemRef, AffectedItem)>| {
        list.sort_by(|(a, x), (b, y)| {
            (x.distance, a.project, &x.item.file, x.item.line).cmp(&(
                y.distance,
                b.project,
                &y.item.file,
                y.item.line,
            ))
        });
        list.into_iter().map(|(_, a)| a).collect()
    };
    let (affected, upstream) = (sorted(out), sorted(upstream));
    let also_changed = themselves.len();
    for c in listed_changes {
        let of = project_of(c).map(|k| (k, crate::scan::canonical_id(&c.item.id)));
        c.review = of
            .and_then(|of| themselves.get(&of).copied().flatten())
            .map(str::to_string);
    }
    Reach {
        affected,
        also_changed,
        upstream,
        reaches,
    }
}
