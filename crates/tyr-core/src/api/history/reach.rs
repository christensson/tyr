//! What a change reaches: the walk of `impact` over the links.

use super::*;

/// The items the changed ones reach, breadth-first over this project and those its model
/// lists (`listed`): downstream, and upstream of a change in another project
/// ([`ImpactResult::upstream`]).
///
/// An item of another project is listed only when it was reached through this project: a
/// product hears of its customers' items, a customer not of the product's own tests. No
/// other project is walked, although one a listed project lists is loaded too: a customer
/// would hear of another customer. A changed item is walked on from, but not listed again.
pub(super) fn affected(
    ws: &Workspace,
    w: &World,
    listed: &Listed,
    changed: &[ChangedItem],
) -> (Vec<AffectedItem>, Vec<AffectedItem>, Vec<Reached>) {
    let project_of = |c: &ChangedItem| match &c.item.project {
        None => Some(0),
        Some(p) => w.index_of(p),
    };
    let name = |s: &ItemSummary| {
        let own = s.key.as_deref().unwrap_or(&s.short_id);
        match &s.project {
            Some(p) => format!("{p}:{own}"),
            None => own.to_string(),
        }
    };
    let skipped: HashSet<(usize, String)> = (changed.iter())
        .filter_map(|c| Some((project_of(c)?, crate::scan::canonical_id(&c.item.id))))
        .collect();
    let is_changed =
        |r: ItemRef| skipped.contains(&(r.project, crate::scan::canonical_id(&w.item(r).id)));
    let entry = |r: ItemRef, distance: usize, link: &str, via: String| AffectedItem {
        item: ws.summary_ref(r),
        distance,
        link: link.to_string(),
        via,
    };
    // Where the walk is: an item, whether it was reached through this project, and how far.
    let mut queue: VecDeque<(ItemRef, bool, usize)> = VecDeque::new();
    let mut seen: HashSet<(ItemRef, bool)> = HashSet::new();
    let mut out: Vec<(ItemRef, AffectedItem)> = Vec::new();
    let mut upstream: Vec<(ItemRef, AffectedItem)> = Vec::new();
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
                upstream.push((o, entry(o, 1, &w.link(&e).link_type, name(&c.item))));
            }
        }
    }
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
                        out.push((r, entry(r, 1, &l.link_type, via)));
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
            if !seen.insert((o, through)) {
                continue;
            }
            if through && !is_changed(o) {
                let via = name(&ws.summary_ref(r));
                out.push((o, entry(o, d + 1, &w.link(&e).link_type, via)));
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
    (sorted(out), sorted(upstream), reaches)
}
