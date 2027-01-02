//! What `tyr check --fix` writes, step by step, each file on its own.

use std::collections::BTreeMap;

use super::{Fixed, SelectionChange};
use crate::Result;
use crate::api::Workspace;
use crate::api::scope::Scope;

/// What came into the selections of the files in `scope` and left them since their rows were
/// written, by the selection item.
fn selection_changes(ws: &Workspace, scope: &Scope) -> BTreeMap<usize, crate::query::Changes> {
    let world = ws.snapshot().world();
    let project = ws.project();
    (project.items.iter().enumerate())
        .filter(|&(i, it)| scope.contains(&it.file) && crate::refs::in_selection(&world, Some(i)))
        .filter_map(|(i, _)| Some((i, crate::query::Changes::of(&world, i)?)))
        .collect()
}

/// The files with an unresolved merge conflict.
fn in_conflict(p: &crate::scan::Project) -> std::collections::HashSet<String> {
    p.open_conflicts().into_keys().map(String::from).collect()
}

/// The files that `--fix` leaves as they are while it repairs the others.
struct Left {
    /// Those with a merge conflict, which the check still reports.
    conflicts: std::collections::HashSet<String>,
    /// Those that may not be written ([`crate::edit::writable`]), or where a fix was not
    /// made, by file, with the first reason.
    refused: BTreeMap<String, String>,
    /// Those that another program saved since tyr read them: what the later steps know of
    /// them is out of date.
    saved: std::collections::HashSet<String>,
}

impl Left {
    /// Whether the file `rel` is one to fix.
    fn open(&self, scope: &Scope, rel: &str) -> bool {
        scope.contains(rel) && !self.saved.contains(rel)
    }

    /// What a fix `done` to the file `rel` made; nothing where the file is left. Only a disk
    /// that fails ends the whole: whatever else is wrong with one file, such as a text that
    /// does not read back as meant, says nothing of the others.
    fn unless<T: Default>(&mut self, ws: &Workspace, rel: &str, done: Result<T>) -> Result<T> {
        use crate::ErrorKind;
        match done {
            Err(e) if e.kind == ErrorKind::Conflict && self.conflicts.contains(rel) => {
                Ok(T::default())
            }
            Err(e) if e.kind == ErrorKind::NotAllowed => {
                if !self.refuses(ws, rel) {
                    (self.refused.entry(rel.to_string())).or_insert(e.message);
                }
                Ok(T::default())
            }
            Err(e) if e.kind != ErrorKind::Io => {
                if e.kind == ErrorKind::Conflict {
                    self.saved.insert(rel.to_string());
                }
                let path = ws.project().model.root.join(rel);
                let why = e.message.trim_start_matches("internal error: ");
                // Said of a write of several files; this one may have had other fixes.
                let why = why.trim_end_matches("; nothing was changed");
                let why = why.replace(&path.display().to_string(), rel);
                let why = match why.starts_with(rel) {
                    true => why,
                    false => format!("{rel}: {why}"),
                };
                (self.refused.entry(rel.to_string())).or_insert(why);
                Ok(T::default())
            }
            done => done,
        }
    }

    /// Whether the file `rel` may not be written, which is then kept to be told.
    fn refuses(&mut self, ws: &Workspace, rel: &str) -> bool {
        let model = &ws.project().model;
        let Err(why) = crate::edit::writable(model, &model.root.join(rel)) else {
            return false;
        };
        self.refused.insert(rel.to_string(), why.to_string());
        true
    }

    /// What the check's notes say of the files that may not be written.
    fn notes(self) -> impl Iterator<Item = String> {
        (self.refused.into_values()).map(|why| format!("not fixed: {why}"))
    }
}

/// The items that the fixes written by an item's id leave: another item has the id, or it
/// is in a blockquote or its file has a merge conflict, where edits are refused.
fn left_alone(ws: &Workspace) -> std::collections::HashSet<usize> {
    let p = ws.project();
    let conflicts = in_conflict(p);
    let quoted: std::collections::HashSet<(&str, usize)> = (p.diagnostics.iter())
        .filter(|d| d.code == crate::diagnostic::Code::ItemInQuote)
        .map(|d| (d.file.as_str(), d.line))
        .collect();
    (p.items.iter().enumerate())
        .filter(|(i, it)| {
            ws.graph().shares_id(*i)
                || quoted.contains(&(it.file.as_str(), it.line))
                || conflicts.contains(&it.file)
        })
        .map(|(i, _)| i)
        .collect()
}

/// The reviewed links between items of this project that are current, before the fixes.
#[derive(Default)]
struct Current {
    /// Each link: its item's id, its index among that item's links, its target's id, and the
    /// fingerprint recorded.
    links: Vec<(String, usize, String, Option<String>)>,
    /// What each target said then: its text and fields.
    targets: std::collections::HashMap<String, (String, Vec<(String, String)>)>,
}

/// The fields of `it` as written, by name.
fn written_fields(it: &crate::scan::Item) -> Vec<(String, String)> {
    let mut out: Vec<_> = (it.raw_fields.iter())
        .map(|f| (f.name.clone(), f.value.clone()))
        .collect();
    out.sort();
    out
}

/// The item that link `k` of item `i` reaches, when it is one of this project and the link is
/// reviewed and current.
fn current_to(ws: &Workspace, i: usize, k: usize) -> Option<usize> {
    let project = ws.project();
    let l = project.items.get(i)?.links.get(k)?;
    // The item the link reaches: the first with the id.
    let to = ws.graph().by_id.get(&l.target);
    let to = *to.filter(|_| l.project.is_none())?;
    let target = &project.items[to];
    let review = crate::review::link_review(&project.model, l, target, &project.model);
    (review == Some(crate::review::LinkReview::Current)).then_some(to)
}

fn current_links(ws: &Workspace) -> Current {
    let (project, left) = (ws.project(), left_alone(ws));
    let mut out = Current::default();
    for (i, it) in project.items.iter().enumerate() {
        if left.contains(&i) {
            continue;
        }
        for (k, l) in it.links.iter().enumerate() {
            let Some(to) = current_to(ws, i, k) else {
                continue;
            };
            let target = &project.items[to];
            let link = (it.id.clone(), k, target.id.clone(), l.reviewed.clone());
            out.links.push(link);
            (out.targets.entry(target.id.clone()))
                .or_insert_with(|| (target.data.clone(), written_fields(target)));
        }
    }
    out
}

/// The reviewed links of this project that are current before `tyr ref` with `all` writes
/// keys as references, for [`Reviews::keep`] after it.
pub(in crate::api) struct Reviews {
    current: Current,
    /// Each of them, those `--fix` leaves alone too: its item and its index there.
    all: Vec<(usize, usize)>,
}

impl Reviews {
    pub(in crate::api) fn of(ws: &Workspace) -> Reviews {
        let items = ws.project().items.iter().enumerate();
        let all = items.flat_map(|(i, it)| (0..it.links.len()).map(move |k| (i, k)));
        Reviews {
            current: current_links(ws),
            all: all
                .filter(|&(i, k)| current_to(ws, i, k).is_some())
                .collect(),
        }
    }

    /// Keep them, as [`keep_reviewed`] does, after the items `hosts` got references for `keys`:
    /// how many were written again. An error when one of them cannot be kept.
    pub(in crate::api) fn keep(
        &self,
        ws: &mut Workspace,
        hosts: &std::collections::HashSet<String>,
        keys: &std::collections::HashMap<String, String>,
    ) -> Result<usize> {
        let mut left = Left {
            conflicts: Default::default(),
            refused: BTreeMap::new(),
            saved: Default::default(),
        };
        let files = keep_reviewed(ws, &self.current, hosts, keys, &mut left)?;
        if let Some(why) = left.refused.into_values().next() {
            crate::bail!(
                NotAllowed,
                "a reviewed link cannot be kept reviewed: {why}; nothing was written"
            );
        }
        let lost = (self.all.iter()).find(|&&(i, k)| current_to(ws, i, k).is_none());
        if let Some(&(i, k)) = lost {
            let project = ws.project();
            let it = ws.item(i);
            let link = it.links.get(k).map(|l| l.target.as_str());
            let to = link.and_then(|id| ws.graph().by_id.get(id));
            crate::bail!(
                NotAllowed,
                "the link of {} ({}) to {} cannot be kept reviewed: tyr writes nothing in an item that is in a quote, whose id another item has, or whose file has a merge conflict; nothing was written",
                crate::graph::key_or_short(project, it),
                it.location(),
                to.map_or_else(
                    || "its target".to_string(),
                    |&t| crate::graph::key_or_short(project, ws.item(t))
                )
            );
        }
        Ok(files.iter().map(|(_, n)| n).sum())
    }
}

/// Record again the fingerprint of each link of `current` (as [`current_links`] gave them
/// before the fixes) whose target is one of `hosts` and that the fixes made suspect: what
/// changed in the target's text is a key (of `keys`) that became a reference to the same item.
/// Where anything else of the target is not as it was, somebody saved it meanwhile, and the
/// link asks for a review. The link sources may lie outside the paths the check was given.
/// Returns the files written, with how many links in each.
fn keep_reviewed(
    ws: &mut Workspace,
    current: &Current,
    hosts: &std::collections::HashSet<String>,
    keys: &std::collections::HashMap<String, String>,
    left: &mut Left,
) -> Result<Vec<(String, usize)>> {
    let project = ws.project();
    let world = ws.snapshot().world();
    let by_id = &ws.graph().by_id;
    let same: std::collections::HashSet<&str> = (hosts.iter())
        .filter(|id| {
            let (Some(&t), Some((text, fields))) =
                (by_id.get(id.as_str()), current.targets.get(*id))
            else {
                return false;
            };
            let now = &project.items[t];
            let plain = |data: &str| crate::refs::as_plain_keys(data, keys);
            plain(&now.data) == plain(text) && written_fields(now) == *fields
        })
        .map(String::as_str)
        .collect();
    let mut by_item: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    for (src, k, target, reviewed) in &current.links {
        if !same.contains(target.as_str()) {
            continue;
        }
        let (Some(&s), Some(&t)) = (by_id.get(src), by_id.get(target)) else {
            continue;
        };
        let link = project.items[s].links.get(*k);
        let Some(l) = link.filter(|l| l.target == *target && l.reviewed == *reviewed) else {
            continue;
        };
        let review =
            crate::review::link_review(&project.model, l, &project.items[t], &project.model);
        if review == Some(crate::review::LinkReview::Suspect) {
            let value = crate::review::fingerprint_in(&world, crate::graph::ItemRef::local(t));
            by_item.entry(s).or_default().push((*k, value));
        }
    }
    if by_item.is_empty() {
        return Ok(Vec::new());
    }
    let files = write_reviewed(ws, by_item, left)?;
    ws.refresh_written()?;
    Ok(files)
}

/// Write the fingerprints `by_item` (item → its links and their values), each file once,
/// but for the files that `left` keeps.
/// Returns the files written, with how many links in each.
fn write_reviewed(
    ws: &Workspace,
    mut by_item: BTreeMap<usize, Vec<(usize, String)>>,
    left: &mut Left,
) -> Result<Vec<(String, usize)>> {
    let project = ws.project();
    by_item.retain(|&i, _| {
        let file = &project.items[i].file;
        !left.saved.contains(file) && !left.refuses(ws, file)
    });
    let mut changes: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for (i, values) in by_item {
        let it = &project.items[i];
        let item = crate::edit::ItemChanges {
            id: it.id.clone(),
            changes: vec![crate::edit::Change::Reviewed(values)],
        };
        (changes.entry(&it.file).or_default()).push((it.path.clone(), item));
    }
    let mut files: Vec<(String, usize)> = Vec::new();
    for (file, changes) in changes {
        let written = crate::edit::change_files(&project.model, changes);
        let done = left.unless(ws, file, written.map(|w| w.done))?;
        let n = done.iter().flatten().sum::<usize>();
        if n > 0 {
            files.push((file.to_string(), n));
        }
    }
    Ok(files)
}

/// Write what `check --fix` writes in the files of `scope`: what it did in each, and the notes
/// about what it left. An error that ends it names the files written before.
pub(super) fn fix(ws: &mut Workspace, scope: &Scope) -> Result<(Vec<Fixed>, Vec<String>)> {
    let mut fixed = Vec::new();
    match steps(ws, scope, &mut fixed) {
        Ok(notes) => Ok((fixed, notes)),
        Err(mut e) => {
            if !fixed.is_empty() {
                let files: Vec<&str> = fixed.iter().map(|f| f.file.as_str()).collect();
                e.message += &format!("; fixed before it, and kept: {}", files.join(", "));
            }
            Err(e)
        }
    }
}

/// The steps of [`fix`], each over every file, and the notes.
fn steps(ws: &mut Workspace, scope: &Scope, fixed: &mut Vec<Fixed>) -> Result<Vec<String>> {
    let mut left = Left {
        conflicts: Default::default(),
        refused: BTreeMap::new(),
        saved: Default::default(),
    };
    let mut unfit = None;
    ws.require_write("assign ids")?;
    // Each file on its own: one that fails leaves those before it written.
    let _change = crate::edit::change();
    left.conflicts = in_conflict(ws.project());
    let mut files: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
    for i in crate::check::items_without_id(ws.project()) {
        let it = ws.item(i);
        if left.open(scope, &it.file) {
            files.insert(it.file.clone(), it.path.clone());
        }
    }
    for (rel, path) in files {
        let ids = left.unless(
            ws,
            &rel,
            crate::edit::assign_ids(&ws.project().model, &path),
        )?;
        if !ids.is_empty() {
            fixed.push(Fixed {
                file: rel,
                ids,
                ..Fixed::default()
            });
        }
    }
    // Values written under a derived field's name: computed, never written.
    // By file: its path, and each item's id (none for the document) and field name.
    type Written = (std::path::PathBuf, Vec<(Option<String>, String)>);
    let mut written: BTreeMap<String, Written> = BTreeMap::new();
    {
        let (project, alone) = (ws.project(), left_alone(ws));
        let model = &project.model;
        for (i, it) in project.items.iter().enumerate() {
            let Some(def) = model.item_type(&it.item_type) else {
                continue;
            };
            for f in &it.raw_fields {
                if left.open(scope, &it.file)
                    && !it.id.is_empty()
                    && !alone.contains(&i)
                    && def.field(&f.name).is_some_and(|d| d.derive.is_some())
                {
                    (written.entry(it.file.clone()))
                        .or_insert_with(|| (it.path.clone(), Vec::new()))
                        .1
                        .push((Some(it.id.clone()), f.name.clone()));
                }
            }
        }
        for doc in &project.docs {
            for f in &doc.raw_fields {
                if left.open(scope, &doc.key)
                    && (model.documents.field(&f.name)).is_some_and(|d| d.derive.is_some())
                {
                    (written.entry(doc.key.clone()))
                        .or_insert_with(|| (model.root.join(&doc.key), Vec::new()))
                        .1
                        .push((None, f.name.clone()));
                }
            }
        }
    }
    if !written.is_empty() {
        for (rel, (path, list)) in written {
            let model = &ws.project().model;
            let mut n = 0;
            for (id, name) in &list {
                // Saved by another program since the one before.
                if !left.open(scope, &rel) {
                    break;
                }
                let done = match id {
                    Some(id) => left.unless(
                        ws,
                        &rel,
                        crate::edit::set_field(model, &path, id, name, None, false),
                    )?,
                    None => left.unless(
                        ws,
                        &rel,
                        crate::edit::set_doc_field(model, &path, name, None),
                    )?,
                };
                n += usize::from(done);
            }
            if n > 0 {
                match fixed.iter_mut().find(|f| f.file == rel) {
                    Some(f) => f.derived = n,
                    None => fixed.push(Fixed {
                        file: rel,
                        derived: n,
                        ..Fixed::default()
                    }),
                }
            }
        }
        ws.refresh_written()?;
    }
    let project = ws.project();
    let mut restyle: BTreeMap<String, std::path::PathBuf> = (project.items.iter())
        .filter(|it| {
            left.open(scope, &it.file) && crate::check::wrong_tag_style(project, it).is_some()
        })
        .map(|it| (it.file.clone(), it.path.clone()))
        .collect();
    // Files whose `<tyr-doc>` alone is in the other style.
    for d in &project.docs {
        if left.open(scope, &d.key) && crate::check::wrong_doc_tag_style(project, d).is_some() {
            restyle.insert(d.key.clone(), project.model.root.join(&d.key));
        }
    }
    for (rel, path) in restyle {
        let r = left.unless(
            ws,
            &rel,
            crate::edit::convert_tags(&ws.project().model, &path),
        )?;
        if r.items == 0 && !r.doc {
            continue;
        }
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => {
                f.restyled = r.items;
                f.restyled_doc = r.doc;
            }
            None => fixed.push(Fixed {
                file: rel,
                restyled: r.items,
                restyled_doc: r.doc,
                ..Fixed::default()
            }),
        }
    }
    if !fixed.is_empty() {
        ws.refresh_written()?;
    }
    // Long opening tags, after restyling, which may have moved them into tag blocks.
    let long: std::collections::BTreeSet<String> = ws
        .project()
        .diagnostics
        .iter()
        .filter(|d| d.code == crate::diagnostic::Code::LongTag && left.open(scope, &d.file))
        .map(|d| d.file.clone())
        .collect();
    let mut rewrapped_any = false;
    for rel in long {
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::wrap_long_tags(&ws.project().model, &path),
        )?;
        if n == 0 {
            continue;
        }
        rewrapped_any = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.rewrapped = n,
            None => fixed.push(Fixed {
                file: rel,
                rewrapped: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrapped_any {
        ws.refresh_written()?;
    }
    // Links written by key, and link text: the items are in their final place.
    let stale = crate::linktext::fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, mut list) in stale {
        // Two items with one id: which of them is to go, and its links with it, is not known.
        list.retain(|f| !ws.graph().shares_id(f.host));
        if list.is_empty() || !left.open(scope, &rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let targets = list.iter().filter(|f| f.target.is_some()).count();
        let texts = list.iter().filter(|f| f.text.is_some()).count();
        if left.unless(
            ws,
            &rel,
            crate::edit::update_links(&ws.project().model, &path, &list),
        )? == 0
        {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => {
                f.targets = targets;
                f.link_texts = texts;
            }
            None => fixed.push(Fixed {
                file: rel,
                targets,
                link_texts: texts,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    // Keys written as plain text become references by key, which the reference fix
    // below completes. The reviewed links that were current stay so: a reviewer saw
    // the same text.
    let mut keep_current = Current::default();
    let mut index = std::collections::HashMap::new();
    let mut hosts = std::collections::HashSet::new();
    if ws.project().model.plain_keys == Some(crate::model::PlainKeys::Fix) {
        keep_current = current_links(ws);
        index = crate::check::key_index(ws.project(), ws.graph());
        // An item that could not get an id has none to refer to.
        let keys: std::collections::HashMap<&str, &str> = (index.iter())
            .filter(|(_, id)| !id.is_empty())
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let files: Vec<String> = (ws.project().documents())
            .filter(|f| left.open(scope, f))
            .map(str::to_string)
            .collect();
        let mut wrote = false;
        for rel in files {
            let path = ws.project().model.root.join(&rel);
            let found = left.unless(
                ws,
                &rel,
                crate::edit::fix_plain_keys(&ws.project().model, &path, &keys, None),
            )?;
            let n = found.len();
            if n == 0 {
                continue;
            }
            hosts.extend(found.into_iter().filter_map(|(_, p)| p.host));
            wrote = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.plain_keys = n,
                None => fixed.push(Fixed {
                    file: rel,
                    plain_keys: n,
                    ..Fixed::default()
                }),
            }
        }
        if wrote {
            ws.refresh_written()?;
        }
    }
    // References last: the items they name are now in their final place.
    let stale = crate::refs::fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !left.open(scope, &rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::update_refs(&ws.project().model, &path, &list),
        )?;
        if n == 0 {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.refs = n,
            None => fixed.push(Fixed {
                file: rel,
                refs: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    if !hosts.is_empty() {
        for (rel, n) in keep_reviewed(ws, &keep_current, &hosts, &index, &mut left)? {
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.reviewed = n,
                None => fixed.push(Fixed {
                    file: rel,
                    reviewed: n,
                    ..Fixed::default()
                }),
            }
        }
    }
    // What the rows of the selections say until now, which is what somebody reviewed.
    let reviewed = selection_changes(ws, scope);
    // Queries after the references: the titles they show are final.
    let stale = crate::refs::query_fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !left.open(scope, &rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::update_queries(&ws.project().model, &path, &list),
        )?;
        if n == 0 {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.queries = n,
            None => fixed.push(Fixed {
                file: rel,
                queries: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    let stale = crate::refs::table_fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !left.open(scope, &rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::update_tables(&ws.project().model, &path, &list),
        )?;
        if n == 0 {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.tables = n,
            None => fixed.push(Fixed {
                file: rel,
                tables: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    // Of the selections, what is written now that was not: a text that waits stays.
    if !reviewed.is_empty() {
        let mut left = selection_changes(ws, scope);
        for (i, before) in reviewed {
            let changes = before.without(&left.remove(&i).unwrap_or_default());
            let it = ws.item(i);
            let Some(f) = fixed.iter_mut().find(|f| f.file == it.file) else {
                continue;
            };
            if changes.is_empty() {
                continue;
            }
            let (came, went, more) = changes.named();
            f.selections.push(SelectionChange {
                item: crate::graph::key_or_short(ws.project(), it),
                came: came.to_vec(),
                went: went.to_vec(),
                more,
                rows_came: changes.rows_came,
                rows_went: changes.rows_went,
            });
        }
    }
    // Fingerprints of an older form that still match: the same review, written in the
    // current form, once the targets' text is final.
    let mut by_item: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    {
        let world = ws.snapshot().world();
        let keep = |it: &crate::scan::Item| left.open(scope, &it.file);
        let alone = left_alone(ws);
        let upgrades = crate::review::upgrades(&world, &keep);
        for (i, k, value) in upgrades.into_iter().filter(|u| !alone.contains(&u.0)) {
            by_item.entry(i).or_default().push((k, value));
        }
    }
    if !by_item.is_empty() {
        for (rel, n) in write_reviewed(ws, by_item, &mut left)? {
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.upgraded += n,
                None => fixed.push(Fixed {
                    file: rel,
                    upgraded: n,
                    ..Fixed::default()
                }),
            }
        }
        ws.refresh_written()?;
    }
    // Self-closing tags in documentation comments, last: every other fix writes its
    // own tags paired already.
    let unpaired: std::collections::BTreeSet<String> = ws
        .project()
        .diagnostics
        .iter()
        .filter(|d| d.code == crate::diagnostic::Code::SelfClosingTag && left.open(scope, &d.file))
        .map(|d| d.file.clone())
        .collect();
    let mut paired_any = false;
    for rel in unpaired {
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(ws, &rel, crate::edit::pair_tags(&ws.project().model, &path))?;
        if n == 0 {
            continue;
        }
        paired_any = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.paired = n,
            None => fixed.push(Fixed {
                file: rel,
                paired: n,
                ..Fixed::default()
            }),
        }
    }
    if paired_any {
        ws.refresh_written()?;
    }
    // The list of known gaps at the very end: what the fixes before it wrote closed gaps.
    let file = crate::known_gaps::FILE;
    if left.open(scope, file)
        && let Some((closed, now)) = crate::known_gaps::without_closed(&ws.snapshot().world())
    {
        let model = ws.project().model.clone();
        match (now, model.known_gaps.text.as_deref()) {
            (Some(now), Some(was)) => {
                let was = crate::edit::Was::Text(was.as_bytes());
                let write = crate::edit::write_known_gaps(&model, was, now.as_bytes());
                if left.unless(ws, file, write.map(|()| true))? {
                    fixed.push(Fixed {
                        file: file.to_string(),
                        known_gaps: closed.len(),
                        closed,
                        ..Fixed::default()
                    });
                    ws.refresh_written()?;
                }
            }
            _ => unfit = Some(closed.len()),
        }
    }
    let mut notes: Vec<String> = left.notes().collect();
    notes.extend(unfit.map(|n| {
        format!(
            "{}: {n} closed gap{} not taken out: the file is not written with each item on a line \
             of its own (`- ID`); take them out by hand",
            crate::known_gaps::FILE,
            if n == 1 { "" } else { "s" }
        )
    }));
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{CheckArgs, CheckResult, run};
    use crate::ErrorKind;
    use crate::api::{Access, Workspace};
    use crate::diagnostic::Code;

    /// A project of requirements and tests that verify them, `more` below the model's name.
    fn project(dir: &Path, more: &str, files: &[(&str, &str)]) {
        let model = format!(
            concat!(
                "id: x/own\nfiles: [{{name: markdown, tags: hidden}}]\n{}",
                "items:\n  - name: req\n    fields: [{{name: key, type: string, unique: true}}]\n",
                "  - name: test\n    fields: [{{name: key, type: string, unique: true}}]\n",
                "links:\n  - {{name: verifies, from: test, to: [req, 'x/other:req'], review: true}}\n",
            ),
            more
        );
        let model = match more.contains("externals") {
            true => model,
            false => model.replace("[req, 'x/other:req']", "req"),
        };
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
    }

    fn id(n: u32) -> String {
        format!("aaaaaaaa-0000-4000-8000-{n:012}")
    }

    fn item(ty: &str, id: &str, key: &str, text: &str) -> String {
        format!("<tyr-item id=\"{id}\" type=\"{ty}\" key=\"{key}\">\n{text}\n</tyr-item>\n\n")
    }

    fn link(target: &str) -> String {
        format!("<tyr-link type=\"verifies\" target=\"{target}\"/>")
    }

    fn fix(dir: &Path) -> CheckResult {
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let args = CheckArgs {
            fix: true,
            ..Default::default()
        };
        run(&mut ws, &args).unwrap()
    }

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    fn op(ws: &mut Workspace, name: &str, args: serde_json::Value) -> crate::Result<String> {
        let done = crate::api::ops::find(name)?.run(ws, args)?;
        Ok(done.to_json().to_string())
    }

    /// The messages of `code`.
    fn said(r: &CheckResult, code: Code) -> Vec<String> {
        (r.diagnostics.iter().flatten())
            .filter(|d| d.code == code)
            .map(|d| d.message.clone())
            .collect()
    }

    /// <tyr-item id="9d1323d5-4b2f-4d3f-b12f-d3cc84ab77aa" type="unittest">
    /// Two tests with one id, in one file or two, each with a link by id or by key, with link
    /// text and without: `check --fix` writes none of their links and says why, but the one of
    /// an item with an id of its own beside them. Given an id of its own, the copy's link is
    /// written too, to the item it named.
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// <tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"></tyr-link>
    /// <tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"></tyr-link>
    /// <tyr-link type="verifies" target="3c943c1a-272c-4d93-8361-747647f53bd3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_links_of_copies_stay() {
        let reqs = item("req", &id(1), "R-1", "one") + &item("req", &id(2), "R-2", "two");
        for text in ["", "link_text: true\n"] {
            for (first, second) in [("", "R-2"), ("R-2", ""), ("R-1", "R-2")] {
                for two_files in [false, true] {
                    let what = format!("{text}{first}/{second} {two_files}");
                    let d = tempfile::tempdir().unwrap();
                    let by = |key: &str| match key {
                        "" => link(&id(1)),
                        key => link(key),
                    };
                    let a = item("test", &id(9), "T-1", &by(first));
                    let b = item("test", &id(9), "T-2", &by(second));
                    let own = item("test", &id(8), "T-3", &link("R-2"));
                    let (a, b) = match two_files {
                        true => (a, b + &own),
                        false => (a + &b + &own, String::new()),
                    };
                    project(
                        d.path(),
                        text,
                        &[("r.md", &reqs), ("a.md", &a), ("b.md", &b)],
                    );
                    let r = fix(d.path());
                    let now = read(d.path(), "a.md") + &read(d.path(), "b.md");
                    let was = a + &b;
                    let fixed = match text {
                        "" => link(&id(2)),
                        _ => link(&id(2)).replace("/>", ">R-2</tyr-link>"),
                    };
                    // The last link is the one of T-3.
                    let at = was.rfind("<tyr-link").unwrap();
                    let end = at + link("R-2").len();
                    let want = format!("{}{fixed}{}", &was[..at], &was[end..]);
                    assert_eq!(now, want, "{what}");
                    assert_eq!(r.fixed.len(), 1, "{what}");
                    let keys = [first, second].iter().filter(|k| !k.is_empty()).count();
                    let by_key = said(&r, Code::LinkByKey);
                    assert_eq!(by_key.len(), keys, "{what}: {by_key:?}");
                    for m in &by_key {
                        assert!(m.contains(" shares its id with T-"), "{what}: {m}");
                        assert!(!m.contains("--fix"), "{what}: {m}");
                    }
                    assert!(fix(d.path()).fixed.is_empty(), "{what}");
                    // As `duplicate-id` advises: the second gets an id of its own.
                    let file = if two_files { "b.md" } else { "a.md" };
                    let t = read(d.path(), file);
                    let copy = t.find("key=\"T-2\"").unwrap();
                    let tag = t[..copy].rfind(&format!(" id=\"{}\"", id(9))).unwrap();
                    let without = t[..tag].to_string() + &t[tag + 42..];
                    std::fs::write(d.path().join(file), without).unwrap();
                    fix(d.path());
                    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
                    for (key, named) in [("T-1", first), ("T-2", second)] {
                        let i = ws.resolve(key).unwrap();
                        let to = if named == "R-2" { id(2) } else { id(1) };
                        assert_eq!(ws.item(i).links[0].target, to, "{what} {key}");
                    }
                }
            }
        }
    }

    /// <tyr-item id="15cb3aef-a219-4a65-8c43-83868486a898" type="unittest">
    /// A link and a reference, by key and by id, to an item whose id another item has or is
    /// `foo`, here or in another project, keep target and text; `check` says which item to
    /// settle first, nothing of a reference in the item's own project. One valid id, in capitals
    /// too, is written.
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// <tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"></tyr-link>
    /// <tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"></tyr-link>
    /// <tyr-link type="verifies" target="4c9f7594-a78b-4e85-af06-cc3730eae25b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_target_without_an_id_of_its_own_stays() {
        let refer = |to: &str, more: &str| format!("<tyr-ref target=\"{to}\"{more}>was</tyr-ref>");
        for (ids, why) in [
            (
                [id(5), id(5)],
                "Q-2 shares its id with Q-1 (q.md:1)PROJECT: settle that first",
            ),
            (
                [id(5), "foo".to_string()],
                "the id of Q-2 (q.md:5)PROJECT is 'foo', which is no UUID: give it one first",
            ),
        ] {
            let q = item("req", &ids[0], "Q-1", "one") + &item("req", &ids[1], "Q-2", "two");
            for external in [false, true] {
                let what = format!("{ids:?} {external}");
                let d = tempfile::tempdir().unwrap();
                let (own, other) = (d.path().join("own"), d.path().join("other"));
                for dir in [&own, &other] {
                    std::fs::create_dir(dir).unwrap();
                }
                let (more, project_is) = match external {
                    true => (
                        "link_text: true\nexternals: [{id: x/other, path: ../other}]\n",
                        " project=\"x/other\"",
                    ),
                    false => ("link_text: true\n", ""),
                };
                project(&other, "", &[]);
                let m = read(&other, "tyr-model.yaml").replace("x/own", "x/other");
                std::fs::write(other.join("tyr-model.yaml"), m).unwrap();
                std::fs::write(if external { &other } else { &own }.join("q.md"), &q).unwrap();
                let l = |to: &str| {
                    format!(
                        "<tyr-link type=\"verifies\" target=\"{to}\"{project_is}>was</tyr-link>"
                    )
                };
                let a = item("test", &id(9), "T-1", &l("Q-2"))
                    + &item("test", &id(8), "T-2", &l(&ids[1]))
                    + &refer("Q-2", project_is)
                    + "\n"
                    + &refer(&ids[1], project_is)
                    + "\n";
                project(&own, more, &[("a.md", &a)]);
                let r = fix(&own);
                assert_eq!(read(&own, "a.md"), a, "{what}");
                assert!(r.fixed.is_empty(), "{what}: {:?}", r.fixed);
                let why = match external {
                    true => why.replace("PROJECT", " in project 'x/other'"),
                    false => why.replace("PROJECT", ""),
                };
                // By key it is told; what is stale only where its cause is not reported.
                let first = |code: Code, n: usize| {
                    let all = said(&r, code);
                    assert_eq!(all.len(), n, "{what}: {all:?}");
                    assert!(all.iter().all(|m| !m.contains("--fix")), "{what}: {all:?}");
                    if n > 0 {
                        // By the shared id it is the first that is reached.
                        let first = "Q-1 shares its id with Q-2 (q.md:5)";
                        let told = all[0].contains(&why) || all[0].contains(first);
                        assert!(told, "{what}: {}", all[0]);
                    }
                };
                first(Code::LinkByKey, 1);
                first(Code::StaleLinkText, usize::from(external));
                first(Code::StaleRef, 2 * usize::from(external));
            }
        }
        // The other direction: one valid id is written, in capitals too.
        let d = tempfile::tempdir().unwrap();
        let q = item("req", &id(1).to_uppercase(), "Q-1", "one");
        let a = item("test", &id(9), "T-1", &link("Q-1")) + &refer("Q-1", "") + "\n";
        project(d.path(), "", &[("q.md", &q), ("a.md", &a)]);
        let r = fix(d.path());
        assert_eq!((r.fixed[0].targets, r.fixed[0].refs), (1, 1));
        let now = read(d.path(), "a.md");
        assert_eq!(
            now.matches(&format!("target=\"{}\"", id(1))).count(),
            2,
            "{now}"
        );
    }

    /// <tyr-item id="f0e002f6-9ada-43f1-a939-7894f802b847" type="unittest">
    /// Plain keys: that of an item whose id another item has, or is no UUID, stays plain text, a
    /// sound one's becomes a reference. A link that was current stays reviewed where only that
    /// changed its target's text; one to the first of two items with an id that was suspect
    /// before stays so, though the other has the text that was reviewed, and one without a
    /// review stays without.
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
    /// <tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"></tyr-link>
    /// </tyr-item>
    #[test]
    fn plain_keys_and_reviews_of_shared_ids() {
        let d = tempfile::tempdir().unwrap();
        let files = |first: &str| {
            item("req", &id(1), "R-1", first)
                + &item("req", &id(2), "R-2", "sound")
                + &item("req", "foo", "R-3", "no id")
                + &item("req", &id(4), "R-4", "see R-2")
        };
        let tests = item("test", &id(9), "T-1", "T")
            + &item("test", &id(8), "T-2", "T")
            + &item("test", &id(7), "T-3", &link(&id(4)));
        let plain = "plain_keys: fix\n";
        project(
            d.path(),
            plain,
            &[("r.md", &files("old")), ("t.md", &tests)],
        );
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        for (from, to) in [("T-1", "R-1"), ("T-2", "R-4")] {
            let args = serde_json::json!({"from": from, "to": to});
            op(&mut ws, "link", args).unwrap();
        }
        // The first changed since, and a copy of it as it was stands below.
        let copy = item("req", &id(1), "R-5", "old");
        let r = files("new, see R-2, R-3 and R-5") + &copy;
        std::fs::write(d.path().join("r.md"), &r).unwrap();
        let done = fix(d.path());
        let now = read(d.path(), "r.md");
        assert!(now.contains(", R-3 and R-5\n"), "{now}");
        assert_eq!(now.matches("<tyr-ref").count(), 2, "{now}");
        assert_eq!(done.fixed.iter().map(|f| f.reviewed).sum::<usize>(), 1);
        let suspect = said(&done, Code::SuspectLink);
        assert_eq!(suspect.len(), 1, "{suspect:?}");
        assert!(suspect[0].contains("R-1"), "{suspect:?}");
        let unreviewed = said(&done, Code::UnreviewedLink);
        assert_eq!(unreviewed.len(), 1, "{unreviewed:?}");
        assert!(unreviewed[0].contains("R-4"), "{unreviewed:?}");
    }

    /// <tyr-item id="c6d0b8f5-f830-4816-afa6-4da66b007c03" type="unittest">
    /// A new key of an item is written in the links and references by the old one of two copies
    /// of an item too, each by its place; no link the model allows is said to be left. The key of
    /// an item whose id is no UUID stays while a link or reference names it by it, and changes
    /// when none does.
    /// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_key_reaches_the_links_of_copies() {
        let set = |dir: &Path, item: &str, key: &str| {
            let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
            let args = serde_json::json!({"item": item, "fields": [format!("key={key}")]});
            op(&mut ws, "set", args)
        };
        for (first, second) in [("R-2", "R-2"), (&*id(1), "R-2"), ("R-2", &*id(1))] {
            let d = tempfile::tempdir().unwrap();
            let reqs = item("req", &id(1), "R-1", "one") + &item("req", &id(2), "R-2", "two");
            let a = item("test", &id(9), "T-1", &link(first))
                + &item("test", &id(9), "T-2", &link(second));
            project(d.path(), "", &[("r.md", &reqs), ("a.md", &a)]);
            let r = set(d.path(), "R-2", "R-9").unwrap();
            assert_eq!(read(d.path(), "a.md"), a.replace("R-2", &id(2)), "{r}");
            assert!(!r.contains("\"places\""), "{r}");
        }
        for by in [link("F-1"), "<tyr-ref target=\"F-1\"/>".to_string()] {
            let d = tempfile::tempdir().unwrap();
            let f = item("req", "foo", "F-1", "one");
            let a = item("test", &id(9), "T-1", &by);
            project(d.path(), "", &[("f.md", &f), ("a.md", &a)]);
            let e = set(d.path(), "F-1", "F-2").unwrap_err();
            assert_eq!(e.kind, ErrorKind::NotAllowed, "{e}");
            assert!(e.message.contains("a.md:2 names the item"), "{e}");
            assert!(e.message.contains("is 'foo', which is no UUID"), "{e}");
            assert_eq!((read(d.path(), "f.md"), read(d.path(), "a.md")), (f, a));
            std::fs::write(d.path().join("a.md"), "").unwrap();
            set(d.path(), "F-1", "F-2").unwrap();
        }
    }

    /// <tyr-item id="0a24b5a2-b6bf-4187-9b86-6375d1f14aa1" type="unittest">
    /// `link`, `create` with a link and `ref` refuse a target whose id is no UUID, or that has
    /// none, saying how it gets one, and write nothing; done as said, they write it.
    /// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_link_to_an_id_that_is_none() {
        let d = tempfile::tempdir().unwrap();
        let q = item("req", "foo", "F-1", "one")
            + &item("req", "", "F-2", "two").replace(" id=\"\"", "");
        let a = item("test", &id(9), "T-1", "x");
        project(d.path(), "", &[("q.md", &q), ("a.md", &a)]);
        let calls = |to: &str| {
            [
                ("link", serde_json::json!({"from": "T-1", "to": to})),
                (
                    "create",
                    serde_json::json!({"type": "test", "file": "a.md", "title": "N", "link": [to]}),
                ),
                (
                    "ref",
                    serde_json::json!({"from": "T-1", "to": [to], "list": true}),
                ),
            ]
        };
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        for (to, says) in [
            (
                "F-1",
                "the id of F-1 (q.md:1) is 'foo', which is no UUID, and a link or reference \
                 holds its target's id: take `id=\"foo\"` out of its tag, then `tyr check --fix` \
                 writes one",
            ),
            ("F-2", "F-2 (q.md:5) has no id yet"),
        ] {
            for (name, args) in calls(to) {
                let e = op(&mut ws, name, args);
                let e = e.unwrap_err().to_string();
                assert!(e.contains(says), "{name}: {e}");
            }
        }
        assert_eq!(
            (read(d.path(), "q.md"), read(d.path(), "a.md")),
            (q.clone(), a)
        );
        std::fs::write(d.path().join("q.md"), q.replace(" id=\"foo\"", "")).unwrap();
        fix(d.path());
        ws.refresh().unwrap();
        for to in ["F-1", "F-2"] {
            for (name, args) in calls(to) {
                op(&mut ws, name, args).unwrap();
            }
        }
    }

    /// <tyr-item id="45e5eb6e-d153-4c1e-859a-86e06702fca0" type="unittest">
    /// `check --fix` over files that need every kind of fix, one of which fails at one step, at
    /// each in turn, the first, a middle or the last file: every other file is as without the
    /// failure, the file is named once with why, and the next `--fix` does what was left, after
    /// which another writes nothing. A disk error ends it, naming the files written before.
    /// Among the fixes are the two that write a fingerprint: again after a key of the target's
    /// text became a reference, and in the current form for one of the older form.
    /// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_file_stops_no_other() {
        let model = concat!(
            "files:\n  - {name: markdown, tags: fenced, line_width: 110}\n  - {name: rust}\n",
            "link_text: true\nplain_keys: fix\nitems:\n  - name: req\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "      - {name: status, type: string, suspect: false}\n",
            "      - {name: note, type: string}\n",
            "      - {name: code, derive: 'C-{key}'}\n",
            "  - name: test\n    fields: [{name: key, type: string, unique: true}]\n",
            "links:\n  - {name: verifies, from: test, to: req, review: true}\n",
        );
        let shared = "Reviewed in the older form and unchanged: still reviewed, and `tyr check --fix` writes the current form.";
        let build = || {
            let d = tempfile::tempdir().unwrap();
            let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
            write("tyr-model.yaml", model);
            let tag = format!("<tyr-item id=\"{}\" type=\"req\" key=\"R-1\">", id(1));
            let block = |t: &str| format!("```xml tyr\n{t}\n```\n\n");
            let s = block(&tag) + shared + "\n\n" + &block("</tyr-item>");
            write("s.md", &s);
            for (n, f) in ["a", "b", "c"].iter().enumerate() {
                let n = 10 * (n as u32 + 1);
                let long = "long ".repeat(20);
                let mut t = format!(
                    "<tyr-item type=\"req\" key=\"N-{n}\" note=\"{long}\">\nNone.\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\" key=\"L-{n}\" code=\"x\">\nSee R-1.\n</tyr-item>\n\n",
                    id(n)
                );
                t += &format!(
                    "<tyr-item id=\"{}\" type=\"test\" key=\"T-{n}\">\nA test.\n\n<tyr-link type=\"verifies\" target=\"{}\" reviewed=\"sha256:5250093fae27de05\"/>\n</tyr-item>\n\n",
                    id(n + 1),
                    id(1)
                );
                t += &format!(
                    "<tyr-item id=\"{}\" type=\"test\" key=\"U-{n}\">\nBy key.\n\n<tyr-link type=\"verifies\" target=\"R-1\"/>\n</tyr-item>\n\n<tyr-ref target=\"R-1\"/>\n\n",
                    id(n + 2)
                );
                t += "<tyr-list>\n<tyr-query q='key == \"R-1\"'/>\n</tyr-list>\n\n<tyr-table columns=\"key\">\n<tyr-query q='key == \"R-1\"'/>\n</tyr-table>\n";
                write(&format!("{f}.md"), &t);
                let rs = format!(
                    "/// <tyr-item id=\"{}\" type=\"test\" key=\"V-{n}\">\n/// Paired.\n/// <tyr-link type=\"verifies\" target=\"{}\"/>\n/// </tyr-item>\nfn a() {{}}\n",
                    id(n + 3),
                    id(1)
                );
                write(&format!("{f}.rs"), &rs);
            }
            // Reviewed, and the text it saw is about to hold a reference.
            let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            for n in [10, 20, 30] {
                let args = serde_json::json!({"from": format!("T-{n}"), "to": format!("L-{n}")});
                op(&mut ws, "link", args).unwrap();
            }
            d
        };
        // New ids differ from run to run.
        let prints = regex::Regex::new("v2:sha256:[0-9a-f]+").unwrap();
        let new = regex::Regex::new("[0-9a-f]{8}-[0-9a-f-]{27}").unwrap();
        let state = |d: &Path, f: &str| {
            let t = read(d, f);
            let same = |c: &regex::Captures| match c[0].starts_with("aaaaaaaa-0000") {
                true => c[0].to_string(),
                false => "NEW".to_string(),
            };
            new.replace_all(&t, same).to_string()
        };
        let files = ["a.md", "a.rs", "b.md", "b.rs", "c.md", "c.rs", "s.md"];
        let whole = build();
        let all = fix(whole.path());
        let of = |f: &str| all.fixed.iter().find(|x| x.file == f).unwrap();
        let (a, rs) = (of("a.md"), of("a.rs"));
        for (step, n) in [
            ("ids", a.ids.len()),
            ("derived", a.derived),
            ("restyled", a.restyled),
            ("rewrapped", a.rewrapped),
            ("targets", a.targets),
            ("link_texts", a.link_texts),
            ("plain_keys", a.plain_keys),
            ("refs", a.refs),
            ("reviewed", a.reviewed),
            ("queries", a.queries),
            ("tables", a.tables),
            ("upgraded", a.upgraded),
            ("paired or texts", rs.paired + rs.link_texts),
        ] {
            assert!(n > 0, "{step} is not tried");
        }
        assert!(fix(whole.path()).fixed.is_empty());
        for failing in &files[..6] {
            let mut steps = 0;
            for nth in 0.. {
                let what = format!("{failing} at load {nth}");
                let d = build();
                crate::edit::failing::at(&d.path().join(failing), nth, ErrorKind::Internal);
                let r = fix(d.path());
                let ended = crate::edit::failing::ended();
                if !ended || r.notes.is_empty() {
                    // Behind the last step: the check that follows reads the file too.
                    assert_eq!(state(d.path(), failing), state(whole.path(), failing));
                    break;
                }
                steps += 1;
                for f in files.iter().filter(|f| *f != failing) {
                    let (now, want) = (state(d.path(), f), state(whole.path(), f));
                    assert_eq!(now, want, "{what}: {f}");
                }
                let named = format!("not fixed: {failing} did not read back");
                assert_eq!(r.notes, [named], "{what}");
                let again = fix(d.path());
                // Where the key became a reference and the fingerprint could not follow, the
                // link asks for a review.
                let behind = (r.fixed.iter())
                    .any(|f| f.file == *failing && f.plain_keys > 0 && f.reviewed == 0);
                let suspect = said(&again, Code::SuspectLink).len();
                assert_eq!(suspect, usize::from(behind), "{what}");
                let print = |d: &Path| match behind {
                    true => prints.replace_all(&state(d, failing), "F").to_string(),
                    false => state(d, failing),
                };
                assert_eq!(print(d.path()), print(whole.path()), "{what}, again");
                assert!(fix(d.path()).fixed.is_empty(), "{what}");
            }
            let least = if failing.ends_with(".md") { 10 } else { 1 };
            assert!(steps >= least, "{failing}: {steps}");
        }
        // A disk that fails ends it, and says what is written.
        let d = build();
        crate::edit::failing::at(&d.path().join("b.md"), 0, ErrorKind::Io);
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let args = CheckArgs {
            fix: true,
            ..Default::default()
        };
        let e = run(&mut ws, &args).err().unwrap();
        assert_eq!(e.kind, ErrorKind::Io);
        assert!(
            e.message.ends_with("fixed before it, and kept: a.md"),
            "{e}"
        );
        assert!(state(d.path(), "a.md").contains("id=\"NEW\""));
    }

    /// <tyr-item id="4478a636-26d5-41f2-ad0e-3c6954c5ab3a" type="unittest">
    /// A file that another program saves while `check --fix` works is left as it was saved, by
    /// the later steps too, and named; the others are fixed. A reference or link that another
    /// stands in the place of by now is never written: the write is refused.
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_saved_meanwhile_is_left() {
        let d = tempfile::tempdir().unwrap();
        let reqs = item("req", &id(1), "R-1", "one") + &item("req", &id(2), "R-2", "two");
        let text = |n: u32| {
            item("test", &id(n), &format!("T-{n}"), &link("R-1")) + "<tyr-ref target=\"R-1\"/>\n"
        };
        let (a, b) = (text(8), text(9));
        project(d.path(), "", &[("r.md", &reqs), ("a.md", &a), ("b.md", &b)]);
        // Saved with a reference and a link before those read.
        let saved = "<tyr-ref target=\"R-2\"/>\n\n".to_string()
            + &a.replace(&link("R-1"), &(link("R-2") + "\n" + &link("R-1")));
        let (to, new) = (d.path().join("a.md"), saved.clone());
        crate::store::BEFORE_REPLACE.set(Some(Box::new(move |p| {
            if p.ends_with("a.md") {
                std::fs::write(&to, &new).unwrap();
            }
        })));
        let r = fix(d.path());
        crate::store::BEFORE_REPLACE.set(None);
        assert_eq!(read(d.path(), "a.md"), saved);
        assert_eq!(r.notes, ["not fixed: a.md changed meanwhile"]);
        assert_eq!(r.fixed.len(), 1);
        assert!(!read(d.path(), "b.md").contains("target=\"R-1\""));

        // Read before the save, written after it.
        std::fs::write(d.path().join("a.md"), &a).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let world = ws.snapshot().world();
        let (refs, links) = (crate::refs::fixes(&world), crate::linktext::fixes(&world));
        let path = ws.project().model.root.join("a.md");
        std::fs::write(&path, &saved).unwrap();
        let model = &ws.project().model;
        let by_ref = crate::edit::update_refs(model, &path, &refs["a.md"]);
        let by_link = crate::edit::update_links(model, &path, &links["a.md"]);
        for e in [by_ref, by_link] {
            assert_eq!(e.unwrap_err().kind, ErrorKind::Conflict);
        }
        assert_eq!(read(d.path(), "a.md"), saved);

        // Rows are written only for the list or table that was read.
        let table = |key: &str| {
            format!(
                "<tyr-list>\n<tyr-query q='key == \"{key}\"'/>\n</tyr-list>\n\n<tyr-table columns=\"key\">\n<tyr-query q='key == \"{key}\"'/>\n</tyr-table>\n\n"
            )
        };
        std::fs::write(&path, table("R-1")).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let world = ws.snapshot().world();
        let queries = crate::refs::query_fixes(&world);
        let tables = crate::refs::table_fixes(&world);
        let saved = table("R-2") + &table("R-1");
        std::fs::write(&path, &saved).unwrap();
        for e in [
            crate::edit::update_queries(model, &path, &queries["a.md"]),
            crate::edit::update_tables(model, &path, &tables["a.md"]),
        ] {
            assert_eq!(e.unwrap_err().kind, ErrorKind::Conflict);
        }
        assert_eq!(read(d.path(), "a.md"), saved);
    }

    /// <tyr-item id="f68cf407-f48b-45ed-ad2a-37e2fa87cedb" type="unittest">
    /// A reviewed link's fingerprint follows plain keys that became references, and nothing
    /// else: where the target was saved with another text or field before its keys were
    /// written, the link asks for a review.
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// <tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_review_of_a_text_saved_meanwhile() {
        for (from, to) in [
            ("", ""),
            ("limit is 5", "limit is 500"),
            ("key=\"R-1\"", "key=\"R-7\""),
        ] {
            let d = tempfile::tempdir().unwrap();
            let a = item("req", &id(3), "R-3", "see R-2");
            let z = item("req", &id(1), "R-1", "limit is 5, see R-2 and `R-2`")
                + &item("req", &id(2), "R-2", "two");
            let t = item("test", &id(9), "T-1", "T");
            project(
                d.path(),
                "plain_keys: fix\n",
                &[("a.md", &a), ("t.md", &t), ("z.md", &z)],
            );
            let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            let args = serde_json::json!({"from": "T-1", "to": "R-1"});
            op(&mut ws, "link", args).unwrap();
            // Saved after the scan, while the file before it is written.
            let new = if from.is_empty() {
                z
            } else {
                z.replace(from, to)
            };
            let path = d.path().join("z.md");
            let mut once = Some(());
            crate::store::BEFORE_REPLACE.set(Some(Box::new(move |p| {
                if p.ends_with("a.md") && once.take().is_some() {
                    std::fs::write(&path, &new).unwrap();
                }
            })));
            let r = fix(d.path());
            crate::store::BEFORE_REPLACE.set(None);
            assert!(read(d.path(), "z.md").contains("see <tyr-ref"), "{to}");
            let reviewed: usize = r.fixed.iter().map(|f| f.reviewed).sum();
            assert_eq!(reviewed, usize::from(from.is_empty()), "{to}");
            let suspect = said(&r, Code::SuspectLink).len();
            assert_eq!(suspect, usize::from(!from.is_empty()), "{to}");
        }
    }

    /// <tyr-item id="55c73aaa-1891-401b-9d10-918561cb58ce" type="unittest">
    /// `check --fix` over many items with one id and links by key to them takes steps and
    /// allocations in line with the items.
    /// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_items_with_one_id_grow_linearly() {
        let run = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            let r: String = (0..n)
                .map(|k| item("req", &id(1), &format!("R-{k}"), "one"))
                .collect();
            let t: String = (0..n)
                .map(|k| item("test", &id(9), &format!("T-{k}"), &link(&format!("R-{k}"))))
                .collect();
            project(d.path(), "", &[("r.md", &r), ("t.md", &t)]);
            d
        };
        let (small, large) = (run(60), run(960));
        let g = crate::growth::growth(
            60,
            || assert!(fix(small.path()).fixed.is_empty()),
            || assert!(fix(large.path()).fixed.is_empty()),
        );
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
