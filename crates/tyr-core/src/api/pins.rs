//! `tyr pins`, `tyr pin`, `tyr unpin`: the items and documents the user pinned in this
//! project and its external projects (ADR 0032), kept in the user's state directory
//! ([`crate::pins`]), never in the project. The list is the project opened's: a
//! workspace opened as one of its externals (`--project`, a UI looking at it) reads and
//! writes that list, and names its pins relative to itself ([`Owner`]). The three are
//! personal: they take no project write lock and run on a read-only workspace too; `pin`
//! and `unpin` are the user's, so the MCP server offers only `pins` (an assistant points
//! at items with `tyr point` instead, ADR 0023).

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{Access, ItemSummary, Workspace};
use crate::pins::Entry;
use crate::{Result, bail};

/// The operations that change only the user's own state, not the project.
pub const PERSONAL: [&str; 3] = ["pins", "pin", "unpin"];

/// Arguments of `pins`: none.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinsArgs {}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinArgs {
    /// Items to pin: id, unique id prefix, key, PROJECT:KEY for an external project's
    /// item, a document's path, or PROJECT:path for an external project's.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Put them at this place in the list, 1 the first (moving one already pinned); by
    /// default a new pin goes last and one already pinned stays where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnpinArgs {
    /// Items to unpin, named as for `pin`; a pinned item no longer in the project by the
    /// key it had.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Unpin every item.
    #[serde(default)]
    pub all: bool,
}

/// A pinned item or document as it is now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Pin {
    #[serde(flatten)]
    pub item: ItemSummary,
    /// A document (type `tyr-doc`), named by its path.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doc: bool,
    /// No longer in the project: deleted, or its id changed. Shown by the key and title it
    /// had when last pinned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// In an external project that is not available now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unavailable: bool,
}

impl Pin {
    /// Its name in messages: key, else short id, else path; `PROJECT:KEY` and
    /// `PROJECT:path` for another project's item and document.
    pub fn name(&self) -> String {
        let s = &self.item;
        let own = match self.doc {
            true => s.file.clone(),
            false => (s.key.clone())
                .or_else(|| (!s.short_id.is_empty()).then(|| s.short_id.clone()))
                .unwrap_or_else(|| crate::scan::short_id(&s.id).to_string()),
        };
        match &s.project {
            Some(p) => format!("{p}:{own}"),
            None => own,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PinsResult {
    /// The pinned items and documents, in the user's order.
    pub pins: Vec<Pin>,
    /// The file they are kept in, in the user's state directory; empty without one.
    pub file: String,
    /// The project opened, whose list this is, when it is not this one: its id or directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened: Option<String>,
    /// Why the list may be incomplete or will not change: no state directory, a file
    /// that cannot be read or that a newer tyr wrote; or that they are many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PinResult {
    /// Pinned now (or moved, with `at`), by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<String>,
    /// Unpinned now, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpinned: Vec<String>,
    /// Named but left as they were: already pinned (`pin`), or not pinned (`unpin`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unchanged: Vec<String>,
    /// The list as it is now.
    #[serde(flatten)]
    pub list: PinsResult,
}

/// Whose list the pins are, and how the workspace looked at names them: the list of the
/// project opened, which a workspace opened as one of its externals shares. Its entries
/// name the project opened's items without a project and an external's by its id; the
/// answers name them as the workspace looked at does: its own items without a project,
/// the project opened's as `HOME:KEY` (its id, else `_`).
pub struct Owner<'a> {
    here: &'a Workspace,
    /// The project opened, when `here` is one of its externals.
    home: Option<Arc<Workspace>>,
    /// `here`'s id among `home`'s externals.
    as_id: String,
    /// How `here` names `home`: its id, else `_`.
    home_name: String,
    /// Why the list is `here`'s own though another project opened it.
    note: Option<String>,
}

impl<'a> Owner<'a> {
    /// The list `here` shows: the project opened's, kept open by the front end
    /// ([`Workspace::with_home_workspace`]) or opened now, else `here`'s own.
    pub fn of(here: &'a Workspace) -> Owner<'a> {
        let alone = |note| Owner {
            here,
            home: None,
            as_id: String::new(),
            home_name: String::new(),
            note,
        };
        let Some(dir) = here.home_dir() else {
            return alone(None);
        };
        let home = match here.home_workspace() {
            Some(h) => Ok(h.clone()),
            None => {
                Workspace::open_in(dir, Access::ReadOnly, here.locations().clone()).map(Arc::new)
            }
        };
        let as_id =
            (here.home_id().map(str::to_string)).or_else(|| here.project().model.id.clone());
        match (home, as_id) {
            (Ok(h), Some(id)) if h.snapshot().world().index_of(&id).is_some() => Owner {
                here,
                home_name: h.project().model.id.clone().unwrap_or_else(|| "_".into()),
                home: Some(h),
                as_id: id,
                note: None,
            },
            _ => alone(Some(
                "the project that opened this one could not be read: these are this project's own pins"
                    .into(),
            )),
        }
    }

    /// The workspace whose list it is.
    fn ws(&self) -> &Workspace {
        self.home.as_deref().unwrap_or(self.here)
    }

    /// The root of the project whose list it is: its pins file's.
    pub fn root(&self) -> PathBuf {
        self.ws().project().model.root.clone()
    }

    /// The pins `entries` (as kept) as they are now, named as the workspace looked at
    /// names them.
    pub fn describe(&self, entries: &[Entry]) -> Vec<Pin> {
        entries.iter().map(|e| self.describe_one(e)).collect()
    }

    fn describe_one(&self, e: &Entry) -> Pin {
        let Some(h) = &self.home else {
            return describe_in(self.here, e);
        };
        if e.project.as_deref() == Some(self.as_id.as_str()) {
            // This project's own, from its own snapshot.
            let mine = Entry {
                project: None,
                ..e.clone()
            };
            return describe_in(self.here, &mine);
        }
        let mut p = describe_in(h, e);
        if p.item.project.is_none() {
            p.item.project = Some(self.home_name.clone());
        }
        p
    }

    /// Whether `p`, the project of a reference, names the project opened rather than one
    /// the workspace looked at knows.
    fn names_home(&self, p: &str) -> bool {
        let last = self.home_name.rsplit('/').next();
        self.home.is_some()
            && (p == "_" || p == self.home_name || last == Some(p))
            && matches!(self.here.project_index(p), Ok(None))
    }

    /// What the file keeps of `pin` (named as the workspace looked at names it). An item
    /// of a project the project opened does not use is refused.
    fn stored(&self, pin: &Pin) -> Result<Entry> {
        let mut e = entry(pin);
        let Some(h) = &self.home else {
            return Ok(e);
        };
        e.project = match e.project {
            None => Some(self.as_id.clone()),
            Some(p) if p == self.home_name => None,
            Some(p) if h.snapshot().world().index_of(&p).is_some() => Some(p),
            Some(p) => {
                let opened = h.project().model.id.clone();
                bail!(
                    InvalidInput,
                    "{}",
                    crate::hint!(
                        "{} is in project {p}, which {} does not use: pin it with `{}`",
                        pin.name(),
                        opened.as_deref().unwrap_or("the project opened"),
                        super::projects::in_own_directory(
                            &self.here.project().model.root,
                            &crate::words!("pin {}", super::name_word(&pin.name()))
                        )
                    )
                )
            }
        };
        Ok(e)
    }

    /// A kept entry named as the workspace looked at names it.
    fn seen(&self, e: &Entry) -> Entry {
        let mut e = e.clone();
        if self.home.is_some() {
            e.project = match e.project {
                None => Some(self.home_name.clone()),
                Some(p) if p == self.as_id => None,
                p => p,
            };
        }
        e
    }

    /// The list read, as the answer gives it.
    fn result(&self, read: &crate::pins::Pins) -> PinsResult {
        let opened = (self.home.as_ref()).map(|h| {
            let m = &h.project().model;
            (m.id.clone()).unwrap_or_else(|| m.root.display().to_string())
        });
        PinsResult {
            pins: self.describe(&read.entries),
            file: (read.file.as_ref())
                .map(|f| f.display().to_string())
                .unwrap_or_default(),
            opened,
            note: read.note.clone().or_else(|| self.note.clone()),
        }
    }
}

/// The pinned items of the user in this project and its external projects: the list of
/// the project opened.
pub fn pins(ws: &Workspace, _: &PinsArgs) -> Result<PinsResult> {
    let o = Owner::of(ws);
    let read = crate::pins::read(&o.root());
    Ok(o.result(&read))
}

/// The pins `entries`, as kept in the list `ws` shows ([`Owner`]), as they are now:
/// found by id (a document by its id or path), else gone or unavailable, named as last
/// written. Opens the project that opened `ws` when the front end does not keep it
/// ([`Workspace::with_home_workspace`]).
pub fn describe(ws: &Workspace, entries: &[Entry]) -> Vec<Pin> {
    Owner::of(ws).describe(entries)
}

/// The root of the project whose pins `ws` shows: the project opened's, for one opened as
/// its external.
pub fn list_root(ws: &Workspace) -> PathBuf {
    match (ws.home_workspace(), ws.home_dir()) {
        (Some(h), _) => h.project().model.root.clone(),
        (None, Some(d)) => d.to_path_buf(),
        _ => ws.project().model.root.clone(),
    }
}

/// `e` (as `ws` names it) as it is in `ws`.
fn describe_in(ws: &Workspace, e: &Entry) -> Pin {
    let w = ws.snapshot().world();
    let pin = |item, doc| Pin {
        item,
        doc,
        gone: false,
        unavailable: false,
    };
    let k = match &e.project {
        None => Some(0),
        Some(id) => w.index_of(id),
    };
    let m = k.and_then(|k| w.member(k).map(|m| (k, m)));
    if let Some(path) = &e.doc {
        let found = m.and_then(|(k, m)| {
            let docs = &m.project.docs;
            let d = (docs.iter().find(|d| d.id == e.id))
                .or_else(|| docs.iter().find(|d| &d.key == path))?;
            Some(super::list::doc_summary(&w, k, d))
        });
        if let Some(s) = found {
            return pin(s, true);
        }
        let mut p = match m {
            Some(_) => gone(e),
            None => unavailable(e),
        };
        p.doc = true;
        p.item.short_id = String::new();
        p.item.item_type = crate::model::DOC_TYPE.to_string();
        p.item.file = path.clone();
        return p;
    }
    let Some((k, m)) = m else {
        return unavailable(e);
    };
    match m.graph.by_id.get(&e.id) {
        Some(&i) => pin(
            ws.summary_ref(crate::graph::ItemRef {
                project: k,
                item: i,
            }),
            false,
        ),
        None => gone(e),
    }
}

fn gone(e: &Entry) -> Pin {
    Pin {
        item: ItemSummary {
            id: e.id.clone(),
            short_id: crate::scan::short_id(&e.id).to_string(),
            key: e.key.clone(),
            item_type: String::new(),
            title: e.title.clone(),
            file: String::new(),
            line: 0,
            end_line: 0,
            obsolete: false,
            project: e.project.clone(),
        },
        doc: false,
        gone: true,
        unavailable: false,
    }
}

fn unavailable(e: &Entry) -> Pin {
    let mut p = gone(e);
    p.gone = false;
    p.unavailable = true;
    p
}

/// What the file keeps of `pin`, its key and title as they are now, its project as the
/// workspace that described it names it.
fn entry(pin: &Pin) -> Entry {
    let s = &pin.item;
    Entry {
        id: s.id.clone(),
        project: s.project.clone(),
        doc: pin.doc.then(|| s.file.clone()),
        key: if pin.doc { None } else { s.key.clone() },
        title: s.title.clone(),
    }
}

/// The item or document `reference` names, to pin it, named as the workspace looked at
/// names it: `HOME:REF` names the project opened's item from one of its externals.
fn resolve(o: &Owner, reference: &str) -> Result<Pin> {
    let r = reference.trim();
    if let Some(h) = &o.home
        && let Some((p, rest)) = r.split_once(':')
        && o.names_home(p)
    {
        let mut pin = resolve_in(h, rest)?;
        if pin.item.project.is_none() {
            pin.item.project = Some(o.home_name.clone());
        }
        return Ok(pin);
    }
    resolve_in(o.here, r)
}

/// The item or document `reference` names in `ws`: an item of it or of one of its
/// externals, a document by its path, `PROJECT:path` an external's document.
fn resolve_in(ws: &Workspace, reference: &str) -> Result<Pin> {
    let doc = |w: &crate::graph::World, k: usize, d: &crate::scan::Document| Pin {
        item: super::list::doc_summary(w, k, d),
        doc: true,
        gone: false,
        unavailable: false,
    };
    let found = match ws.resolve_named(reference) {
        Ok(r) => r,
        Err(e) if e.kind == crate::ErrorKind::NotFound => {
            let w = ws.snapshot().world();
            if let Some(i) = ws.doc_index(reference) {
                return Ok(doc(&w, 0, &ws.project().docs[i]));
            }
            if let Some((p, path)) = reference.trim().split_once(':')
                && let Ok(Some(k)) = ws.project_index(p)
                && let Some(m) = w.member(k)
                && let Some(d) = m.project.doc(path.trim_start_matches("./"))
            {
                return Ok(doc(&w, k, d));
            }
            return Err(e);
        }
        Err(e) => return Err(e),
    };
    let item = ws.summary_ref(found);
    if item.id.is_empty() {
        let name = item.key.clone().unwrap_or_else(|| reference.to_string());
        bail!(
            InvalidInput,
            "{name} has no id yet, which a pin keeps: run `tyr check --fix` first"
        );
    }
    Ok(Pin {
        item,
        doc: false,
        gone: false,
        unavailable: false,
    })
}

/// Refresh the key and title kept of each pin found.
fn refreshed(o: &Owner, entries: &mut [Entry]) {
    for e in entries.iter_mut() {
        let p = o.describe_one(e);
        if !p.gone
            && !p.unavailable
            && let Ok(x) = o.stored(&p)
        {
            *e = x;
        }
    }
}

/// Pin items: new ones go last, or at `at`; one already pinned stays unless `at` moves
/// it.
pub fn pin(ws: &Workspace, args: &PinArgs) -> Result<PinResult> {
    if args.items.is_empty() {
        bail!(
            InvalidInput,
            "name the items to pin, such as `tyr pin SW-1`; `tyr pins` lists the pinned ones"
        );
    }
    if args.at == Some(0) {
        bail!(
            InvalidInput,
            "at counts from 1, the first place in the list"
        );
    }
    let o = Owner::of(ws);
    let named: Vec<(String, Entry)> = (args.items.iter())
        .map(|r| {
            let p = resolve(&o, r)?;
            Ok((p.name(), o.stored(&p)?))
        })
        .collect::<Result<_>>()?;
    let u = crate::pins::update(&o.root(), |entries| {
        refreshed(&o, entries);
        let (mut pinned, mut unchanged) = (Vec::new(), Vec::new());
        let mut at = args.at.map(|a| a - 1);
        for (name, e) in &named {
            let was = entries.iter().position(|x| x.same(e));
            match (was, at) {
                (Some(_), None) => unchanged.push(name.clone()),
                (Some(i), Some(a)) => {
                    let x = entries.remove(i);
                    let a = a.min(entries.len());
                    entries.insert(a, x);
                    at = Some(a + 1);
                    match i == a {
                        true => unchanged.push(name.clone()),
                        false => pinned.push(name.clone()),
                    }
                }
                (None, None) => {
                    entries.push(e.clone());
                    pinned.push(name.clone());
                }
                (None, Some(a)) => {
                    let a = a.min(entries.len());
                    entries.insert(a, e.clone());
                    at = Some(a + 1);
                    pinned.push(name.clone());
                }
            }
        }
        Ok((pinned, unchanged))
    })?;
    let (pinned, unchanged) = u.value;
    Ok(PinResult {
        pinned,
        unpinned: Vec::new(),
        unchanged,
        list: o.result(&u.pins),
    })
}

/// Unpin items, or all of them.
pub fn unpin(ws: &Workspace, args: &UnpinArgs) -> Result<PinResult> {
    if args.items.is_empty() && !args.all {
        bail!(
            InvalidInput,
            "name the items to unpin, or unpin them all with `tyr unpin --all`; `tyr pins` lists them"
        );
    }
    if !args.items.is_empty() && args.all {
        bail!(InvalidInput, "give items or `--all`, not both");
    }
    let o = Owner::of(ws);
    let u = crate::pins::update(&o.root(), |entries| {
        refreshed(&o, entries);
        let (mut unpinned, mut unchanged) = (Vec::new(), Vec::new());
        if args.all {
            for e in entries.drain(..) {
                unpinned.push(o.describe_one(&e).name());
            }
            return Ok((unpinned, unchanged));
        }
        for r in &args.items {
            match find(&o, entries, r)? {
                Some(i) => unpinned.push(o.describe_one(&entries.remove(i)).name()),
                None => unchanged.push(r.trim().to_string()),
            }
        }
        Ok((unpinned, unchanged))
    })?;
    let (unpinned, unchanged) = u.value;
    Ok(PinResult {
        pinned: Vec::new(),
        unpinned,
        unchanged,
        list: o.result(&u.pins),
    })
}

/// The pin `reference` names: by what the file keeps, named as the workspace looked at
/// names it (id, id prefix of 8 or more, key, `PROJECT:KEY`, `PROJECT:ID`, a document's
/// path, `PROJECT:path`), so that a pin no longer in the project can be unpinned, else by
/// what it names in the workspace.
fn find(o: &Owner, entries: &[Entry], reference: &str) -> Result<Option<usize>> {
    let r = reference.trim();
    // `OWN:KEY`, as an external project looking at this list names this project's pins.
    let r = match r.split_once(':') {
        Some((p, rest)) if matches!(o.here.project_index(p), Ok(Some(0))) => rest,
        _ => r,
    };
    let lower = r.to_ascii_lowercase();
    let seen: Vec<Entry> = entries.iter().map(|e| o.seen(e)).collect();
    let path = r.trim_start_matches("./");
    let kept = |e: &Entry| {
        let key = e.key.as_deref();
        e.id == r
            || (lower.len() >= 8 && e.doc.is_none() && e.id.starts_with(&lower))
            || (e.project.is_none() && e.doc.as_deref() == Some(path))
            || (e.project.is_none() && key == Some(r))
            // `PROJECT:ID`, as the UIs name another project's item, and `PROJECT:path`.
            || e.project.as_deref().is_some_and(|p| {
                let pair = r.split_once(':');
                pair == Some((p, &e.id))
                    || e.doc.as_deref().is_some_and(|d| {
                        pair.is_some_and(|(q, x)| q == p && x.trim_start_matches("./") == d)
                    })
            })
            || e.project.as_deref().zip(key).is_some_and(|(p, k)| {
                r.split_once(':') == Some((p, k))
                    || (r == k
                        && !seen
                            .iter()
                            .any(|x| x.project.is_none() && x.key.as_deref() == Some(r)))
            })
    };
    let matching: Vec<usize> = (0..seen.len()).filter(|&i| kept(&seen[i])).collect();
    // An id that several projects have names this one's; another's is `PROJECT:ID`.
    let own = || {
        let one =
            (matching.iter()).all(|&i| seen[i].doc.is_none() && seen[i].id == seen[matching[0]].id);
        (matching.iter().copied()).find(|&i| one && seen[i].project.is_none())
    };
    match matching.as_slice() {
        [i] => return Ok(Some(*i)),
        [] => {}
        _ if own().is_some() => return Ok(own()),
        _ => bail!(
            Ambiguous,
            "'{r}' names several pinned items; give the whole id or PROJECT:KEY"
        ),
    }
    let p = match resolve(o, r) {
        Ok(p) => p,
        Err(e) if e.kind == crate::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let e = entry(&p);
    Ok(seen.iter().position(|x| x.same(&e)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Access, Workspace};

    fn brake() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for name in ["brake", "brake-customer-reqs"] {
            copy(&src.join(name), &dir.path().join(name));
        }
        let ws = Workspace::open(&dir.path().join("brake"), Access::ReadOnly).unwrap();
        (dir, ws)
    }

    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let t = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy(&e.path(), &t);
            } else {
                let text = std::fs::read_to_string(e.path()).unwrap_or_default();
                // Not a git repository: no `vcs:`.
                std::fs::write(&t, text.replace("vcs: git\n", "")).unwrap();
            }
        }
    }

    fn names(r: &PinsResult) -> Vec<String> {
        r.pins.iter().map(Pin::name).collect()
    }

    fn pin_(ws: &Workspace, items: &[&str], at: Option<usize>) -> Result<PinResult> {
        pin(
            ws,
            &PinArgs {
                items: items.iter().map(|s| s.to_string()).collect(),
                at,
            },
        )
    }

    /// <tyr-item id="a9625118-1179-49b7-8038-6f5f7fd6a8b6" type="unittest">
    /// Pinning items, a document and an external project's item, on a read-only
    /// workspace, keeps the order given; pinning one already pinned leaves it unless `at`
    /// moves it; unpin takes items off by key, path or `PROJECT:ID`, `all` takes every one; none named
    /// is refused with the command to use.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pin_reorder_and_unpin() {
        let (_d, ws) = brake();
        assert_eq!(pins(&ws, &PinsArgs {}).unwrap().pins, []);
        let r = pin_(
            &ws,
            &["SYS-BRK-1", "SW-BRK-1", "requirements/overview.md"],
            None,
        )
        .unwrap();
        assert_eq!(
            r.pinned,
            ["SYS-BRK-1", "SW-BRK-1", "requirements/overview.md"]
        );
        assert!(r.list.pins[2].doc);
        let r = pin_(&ws, &["SW-BRK-1"], None).unwrap();
        assert_eq!(
            (r.pinned.len(), r.unchanged.as_slice()),
            (0, &["SW-BRK-1".to_string()][..])
        );
        let r = pin_(&ws, &["SW-BRK-1"], Some(1)).unwrap();
        assert_eq!(
            names(&r.list),
            ["SW-BRK-1", "SYS-BRK-1", "requirements/overview.md"]
        );
        let ext = pin_(&ws, &["CUS-BRK-1"], Some(2)).unwrap();
        let ext_name = ext.pinned[0].clone();
        assert!(ext_name.ends_with(":CUS-BRK-1"), "{ext_name}");
        assert_eq!(names(&ext.list)[1], ext_name);
        assert_eq!(names(&pins(&ws, &PinsArgs {}).unwrap()).len(), 4);
        let u = unpin(
            &ws,
            &UnpinArgs {
                items: vec!["requirements/overview.md".into(), "SYS-BRK-2".into()],
                all: false,
            },
        )
        .unwrap();
        assert_eq!(u.unpinned, ["requirements/overview.md"]);
        assert_eq!(u.unchanged, ["SYS-BRK-2"]);
        // Another project's item by `PROJECT:ID`, as the UIs name it.
        let x = &ext.list.pins[1].item;
        let by_id = format!("{}:{}", x.project.as_deref().unwrap(), x.id);
        let u = unpin(
            &ws,
            &UnpinArgs {
                items: vec![by_id],
                all: false,
            },
        )
        .unwrap();
        assert_eq!(u.unpinned, std::slice::from_ref(&ext_name));
        let e = pin_(&ws, &[], None).unwrap_err();
        assert!(e.message.contains("`tyr pins`"), "{}", e.message);
        let e = unpin(&ws, &UnpinArgs::default()).unwrap_err();
        assert!(e.message.contains("`tyr unpin --all`"), "{}", e.message);
        let all = unpin(
            &ws,
            &UnpinArgs {
                items: vec![],
                all: true,
            },
        )
        .unwrap();
        assert_eq!(all.unpinned.len(), 2);
        assert_eq!(all.list.pins, []);
    }

    /// <tyr-item id="f352dc31-4648-4591-ad7d-b7f3d896cd8d" type="unittest">
    /// A pinned item deleted from the project stays pinned, shown as gone by the key and
    /// title it had, and is unpinned by its id beside a live pin of the same key; a
    /// document gone is named and unpinned by its path.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn gone_items_stay_pinned() {
        let (d, mut ws) = brake();
        pin_(&ws, &["SYS-BRK-1", "requirements/overview.md"], None).unwrap();
        let i = ws.resolve("SYS-BRK-1").unwrap();
        let id = ws.item(i).id.clone();
        let path = ws.item(i).path.clone();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            text.replace(&id, "00000000-0000-4000-8000-000000000000"),
        )
        .unwrap();
        ws = Workspace::open(&d.path().join("brake"), Access::ReadOnly).unwrap();
        let r = pins(&ws, &PinsArgs {}).unwrap();
        assert!(r.pins[0].gone);
        assert_eq!(r.pins[0].name(), "SYS-BRK-1");
        assert!(!r.pins[0].item.title.is_empty());
        // The item pinned again under its new id: two pins of one key, told apart by id.
        pin_(&ws, &["SYS-BRK-1"], None).unwrap();
        let u = unpin(
            &ws,
            &UnpinArgs {
                items: vec![r.pins[0].item.short_id.clone()],
                all: false,
            },
        )
        .unwrap();
        assert_eq!(u.unpinned, ["SYS-BRK-1"]);
        assert!(!u.list.pins.iter().any(|p| p.gone));
        // A document gone is named by its whole path, and unpinned by it.
        let overview = d.path().join("brake/requirements/overview.md");
        std::fs::rename(&overview, overview.with_extension("txt")).unwrap();
        ws = Workspace::open(&d.path().join("brake"), Access::ReadOnly).unwrap();
        let r = pins(&ws, &PinsArgs {}).unwrap();
        let doc = r.pins.iter().find(|p| p.doc).unwrap();
        assert!(doc.gone);
        assert_eq!(doc.name(), "requirements/overview.md");
        let u = unpin(
            &ws,
            &UnpinArgs {
                items: vec!["requirements/overview.md".into()],
                all: false,
            },
        )
        .unwrap();
        assert_eq!(u.unpinned, ["requirements/overview.md"]);
        let u = unpin(
            &ws,
            &UnpinArgs {
                items: vec!["SYS-BRK-1".into()],
                all: false,
            },
        )
        .unwrap();
        assert_eq!(u.unpinned, ["SYS-BRK-1"]);
    }

    const HOME: &str = "tyr/brake-example";
    const EXT: &str = "tyr/brake-customer-reqs";

    /// The external project of the copy `d`, opened through brake (`--project`).
    fn external(d: &tempfile::TempDir) -> Workspace {
        Workspace::open(&d.path().join("brake-customer-reqs"), Access::ReadOnly)
            .unwrap()
            .with_home(Some(crate::api::Home {
                dir: d.path().join("brake"),
                vcs: None,
                id: EXT.into(),
                read_only: None,
            }))
    }

    fn unpin_(ws: &Workspace, items: &[&str]) -> PinResult {
        let items = items.iter().map(|s| s.to_string()).collect();
        unpin(ws, &UnpinArgs { items, all: false }).unwrap()
    }

    /// <tyr-item id="586673e7-1d18-48fc-a392-69854c28886e" type="unittest">
    /// A pin made in the project opened and one made in its external project, opened
    /// through it, go to one list, which both show in one order, each naming the pins
    /// relative to itself and the external saying whose list it is; `at` moves a pin
    /// across projects, either unpins the other's pin by `PROJECT:KEY` (the opened project
    /// its own by the name the external gives it too), and the external's
    /// document is pinned with its project, the file then written as version 2.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_list_for_project_and_externals() {
        let (d, home) = brake();
        let ext = external(&d);
        pin_(&home, &["SYS-BRK-1"], None).unwrap();
        let r = pin_(&ext, &["CUS-BRK-2"], None).unwrap();
        assert_eq!(r.pinned, ["CUS-BRK-2"]);
        let (h, e) = (pins(&home, &PinsArgs {}).unwrap(), r.list);
        assert_eq!(names(&h), ["SYS-BRK-1", &format!("{EXT}:CUS-BRK-2")]);
        assert_eq!(names(&e), [&format!("{HOME}:SYS-BRK-1"), "CUS-BRK-2"]);
        assert_eq!((h.opened, e.opened.as_deref()), (None, Some(HOME)));
        assert_eq!(h.file, e.file);
        assert!(e.pins.iter().all(|p| !p.gone && !p.unavailable));
        // Named from the external: the opened project's item as `HOME:KEY`.
        let r = pin_(&ext, &[&format!("{HOME}:SYS-BRK-1")], None).unwrap();
        assert_eq!(r.unchanged, [format!("{HOME}:SYS-BRK-1")]);
        let r = pin_(&ext, &["CUS-BRK-2"], Some(1)).unwrap();
        assert_eq!(names(&r.list), ["CUS-BRK-2", &format!("{HOME}:SYS-BRK-1")]);
        // The external's document, kept with its project: version 2.
        let r = pin_(&ext, &["requirements/customer.md"], None).unwrap();
        assert_eq!(r.pinned, ["requirements/customer.md"]);
        let h = pins(&home, &PinsArgs {}).unwrap();
        let doc = format!("{EXT}:requirements/customer.md");
        assert_eq!(names(&h)[2], doc);
        assert!(h.pins[2].doc && !h.pins[2].gone);
        let text = |r: &PinsResult| std::fs::read_to_string(&r.file).unwrap();
        assert!(text(&h).contains("\"version\": 2"), "{}", text(&h));
        let u = unpin_(&home, &[&doc, &format!("{EXT}:CUS-BRK-2")]);
        assert_eq!(u.unpinned, [doc.clone(), format!("{EXT}:CUS-BRK-2")]);
        assert!(
            text(&u.list).contains("\"version\": 1"),
            "{}",
            text(&u.list)
        );
        let u = unpin_(&ext, &[&format!("{HOME}:SYS-BRK-1")]);
        assert_eq!(u.unpinned, [format!("{HOME}:SYS-BRK-1")]);
        // As the external names it, in the opened project too.
        pin_(&home, &["SYS-BRK-2"], None).unwrap();
        let u = unpin_(&home, &[&format!("{HOME}:SYS-BRK-2")]);
        assert_eq!(u.unpinned, ["SYS-BRK-2"]);
        assert_eq!(pins(&home, &PinsArgs {}).unwrap().pins, []);
    }

    /// <tyr-item id="b6e329b6-b66f-45e3-b98a-d31baa3f559d" type="unittest">
    /// Of an item here and one of another project with the same id, both pinned, the id, its
    /// first characters and `OWN:ID` unpin the one here and `PROJECT:ID` the other, in either
    /// order of the list, seen from the opened project and from the other one.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_id_of_two_projects_unpins_the_one_here() {
        let (d, home) = brake();
        let item = |ws: &Workspace, key: &str| {
            let p = ws.project();
            (p.items.iter())
                .find(|i| crate::graph::key_or_short(p, i) == key)
                .unwrap()
                .clone()
        };
        let id = item(&home, "SYS-BRK-1").id;
        let there = external(&d);
        let other = item(&there, "CUS-BRK-2");
        let file = there.project().model.root.join(&other.file);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace(&other.id, &id)).unwrap();
        let home = Workspace::open(&d.path().join("brake"), Access::ReadOnly).unwrap();
        let ext = external(&d);
        let (own, others) = (format!("{HOME}:{id}"), format!("{EXT}:{id}"));
        let (sys, cus) = ("SYS-BRK-1", format!("{EXT}:CUS-BRK-2"));
        for order in [[&id, &others], [&others, &id]] {
            for (name, want) in [
                (&id, sys),
                (&id[..8].to_string(), sys),
                (&own, sys),
                (&others, &cus),
            ] {
                pin_(&home, &order.map(String::as_str), None).unwrap();
                let u = unpin_(&home, &[name]);
                assert_eq!(u.unpinned, [want], "{name}");
                unpin(
                    &home,
                    &UnpinArgs {
                        items: vec![],
                        all: true,
                    },
                )
                .unwrap();
            }
            for (name, want) in [(&id, "CUS-BRK-2"), (&own, &format!("{HOME}:SYS-BRK-1"))] {
                pin_(&home, &order.map(String::as_str), None).unwrap();
                assert_eq!(unpin_(&ext, &[name]).unpinned, [want], "{name}");
                unpin(
                    &home,
                    &UnpinArgs {
                        items: vec![],
                        all: true,
                    },
                )
                .unwrap();
            }
        }
    }

    /// <tyr-item id="3fe2c218-1492-4218-a7b1-afbe23c5e583" type="unittest">
    /// An external project opened on its own keeps its own list, which the project that
    /// uses it does not show; one whose opening project cannot be read shows its own list
    /// with a note saying so.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn external_alone_keeps_its_own_list() {
        let (d, home) = brake();
        let alone =
            Workspace::open(&d.path().join("brake-customer-reqs"), Access::ReadOnly).unwrap();
        pin_(&home, &["SYS-BRK-1"], None).unwrap();
        let r = pin_(&alone, &["CUS-BRK-1"], None).unwrap();
        assert_eq!(
            (names(&r.list), r.list.opened),
            (vec!["CUS-BRK-1".into()], None)
        );
        let h = pins(&home, &PinsArgs {}).unwrap();
        assert_eq!(names(&h), ["SYS-BRK-1"]);
        assert_ne!(h.file, r.list.file);
        let lost = alone.clone().with_home(Some(crate::api::Home {
            dir: d.path().join("nowhere"),
            vcs: None,
            id: EXT.into(),
            read_only: None,
        }));
        let r = pins(&lost, &PinsArgs {}).unwrap();
        assert_eq!(names(&r), ["CUS-BRK-1"]);
        assert!(r.note.unwrap().contains("could not be read"));
    }

    /// <tyr-item id="a2973d9e-801a-4205-865e-94e52bc064b1" type="unittest">
    /// From an external project, an item of a project the opened one does not use (the
    /// external's own external, the opened project read without externals) is refused
    /// with the command that pins it in the external's own list.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unknown_external_refused() {
        let (d, _home) = brake();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let supplier = d.path().join("supplier");
        copy(&src.join("brake-customer-reqs"), &supplier);
        let model = supplier.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(&model, text.replace(EXT, "tyr/supplier")).unwrap();
        let model = d.path().join("brake-customer-reqs/tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        let with = "externals:\n  - id: tyr/supplier\n    path: ../supplier\n";
        std::fs::write(&model, format!("{text}\n{with}")).unwrap();
        let locations = crate::resolver::Locations {
            skip: true,
            ..Default::default()
        };
        let brake = d.path().join("brake");
        let opened = Workspace::open_with(&brake, Access::ReadOnly, locations).unwrap();
        let ext = external(&d).with_home_workspace(Some(std::sync::Arc::new(opened)));
        let e = pin_(&ext, &["tyr/supplier:CUS-BRK-1"], None).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::InvalidInput);
        assert!(
            e.message.contains("which tyr/brake-example does not use"),
            "{}",
            e.message
        );
        assert!(e.message.contains("`tyr -C "), "{}", e.message);
        assert!(
            e.message.ends_with(" pin tyr/supplier:CUS-BRK-1`"),
            "{}",
            e.message
        );
        // Its own items still go to the opened project's list.
        let r = pin_(&ext, &["CUS-BRK-1"], None).unwrap();
        assert_eq!(r.list.opened.as_deref(), Some(HOME));
    }
}
