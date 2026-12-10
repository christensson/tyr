//! `tyr pins`, `tyr pin`, `tyr unpin`: the items and documents the user pinned in this
//! project (ADR 0032), kept in the user's state directory ([`crate::pins`]), never in the
//! project. The three are personal: they take no project write lock and run on a
//! read-only workspace too; `pin` and `unpin` are the user's, so the MCP server offers
//! only `pins` (an assistant points at items with `tyr point` instead, ADR 0023).

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::pins::Entry;
use crate::{Result, bail};

/// The operations that change only the user's own state, not the project.
pub const PERSONAL: [&str; 3] = ["pins", "pin", "unpin"];

/// Arguments of `pins`: none.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct PinsArgs {}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PinArgs {
    /// Items to pin: id, unique id prefix, key, PROJECT:KEY for an external project's
    /// item, or a document's path.
    #[serde(default)]
    pub items: Vec<String>,
    /// Put them at this place in the list, 1 the first (moving one already pinned); by
    /// default a new pin goes last and one already pinned stays where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UnpinArgs {
    /// Items to unpin, named as for `pin`; a pinned item no longer in the project by the
    /// key it had.
    #[serde(default)]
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
    /// Its name in messages: key, else short id, else path; `PROJECT:KEY` for an
    /// external project's item.
    pub fn name(&self) -> String {
        let s = &self.item;
        if self.doc {
            return s.file.clone();
        }
        let own = (s.key.clone())
            .or_else(|| (!s.short_id.is_empty()).then(|| s.short_id.clone()))
            .unwrap_or_else(|| crate::scan::short_id(&s.id).to_string());
        match &s.project {
            Some(p) if !self.doc => format!("{p}:{own}"),
            _ => own,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PinsResult {
    /// The pinned items and documents, in the user's order.
    pub pins: Vec<Pin>,
    /// The file they are kept in, in the user's state directory; empty without one.
    pub file: String,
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

/// The pinned items of the user in this project.
pub fn pins(ws: &Workspace, _: &PinsArgs) -> Result<PinsResult> {
    let read = crate::pins::read(&ws.project().model.root);
    Ok(result(ws, &read))
}

fn result(ws: &Workspace, read: &crate::pins::Pins) -> PinsResult {
    PinsResult {
        pins: describe(ws, &read.entries),
        file: (read.file.as_ref())
            .map(|f| f.display().to_string())
            .unwrap_or_default(),
        note: read.note.clone(),
    }
}

/// The pins `entries` as they are in the workspace now: found by id (a document by its id
/// or path), else gone or unavailable, named as last written.
pub fn describe(ws: &Workspace, entries: &[Entry]) -> Vec<Pin> {
    entries.iter().map(|e| describe_one(ws, e)).collect()
}

fn describe_one(ws: &Workspace, e: &Entry) -> Pin {
    let w = ws.snapshot().world();
    let pin = |item, doc| Pin {
        item,
        doc,
        gone: false,
        unavailable: false,
    };
    if let Some(path) = &e.doc {
        let docs = &ws.project().docs;
        let found =
            (docs.iter().find(|d| d.id == e.id)).or_else(|| docs.iter().find(|d| &d.key == path));
        if let Some(d) = found {
            return pin(super::list::doc_summary(&w, 0, d), true);
        }
        let mut p = gone(e);
        p.doc = true;
        p.item.short_id = String::new();
        p.item.item_type = crate::model::DOC_TYPE.to_string();
        p.item.file = path.clone();
        return p;
    }
    let k = match &e.project {
        None => 0,
        Some(id) => match w.index_of(id) {
            Some(k) => k,
            None => return unavailable(e),
        },
    };
    let Some(m) = w.member(k) else {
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

/// What the file keeps of `pin`, its key and title as they are now.
fn entry(pin: &Pin) -> Entry {
    let s = &pin.item;
    Entry {
        id: s.id.clone(),
        project: if pin.doc { None } else { s.project.clone() },
        doc: pin.doc.then(|| s.file.clone()),
        key: if pin.doc { None } else { s.key.clone() },
        title: s.title.clone(),
    }
}

/// The item or document `reference` names, to pin it.
fn resolve(ws: &Workspace, reference: &str) -> Result<Pin> {
    let found = match ws.resolve_any(reference) {
        Ok(r) => r,
        Err(e) if e.kind == crate::ErrorKind::NotFound => {
            if let Some(i) = ws.doc_index(reference) {
                let w = ws.snapshot().world();
                let d = &ws.project().docs[i];
                return Ok(Pin {
                    item: super::list::doc_summary(&w, 0, d),
                    doc: true,
                    gone: false,
                    unavailable: false,
                });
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

/// Refresh the key and title kept of each pin found in the workspace.
fn refreshed(ws: &Workspace, entries: &mut [Entry]) {
    for e in entries.iter_mut() {
        let p = describe_one(ws, e);
        if !p.gone && !p.unavailable {
            *e = entry(&p);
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
    let named: Vec<Pin> = (args.items.iter())
        .map(|r| resolve(ws, r))
        .collect::<Result<_>>()?;
    let root = ws.project().model.root.clone();
    let u = crate::pins::update(&root, |entries| {
        refreshed(ws, entries);
        let (mut pinned, mut unchanged) = (Vec::new(), Vec::new());
        let mut at = args.at.map(|a| a - 1);
        for p in &named {
            let e = entry(p);
            let was = entries.iter().position(|x| x.same(&e));
            match (was, at) {
                (Some(_), None) => unchanged.push(p.name()),
                (Some(i), Some(a)) => {
                    let x = entries.remove(i);
                    let a = a.min(entries.len());
                    entries.insert(a, x);
                    at = Some(a + 1);
                    match i == a {
                        true => unchanged.push(p.name()),
                        false => pinned.push(p.name()),
                    }
                }
                (None, None) => {
                    entries.push(e);
                    pinned.push(p.name());
                }
                (None, Some(a)) => {
                    let a = a.min(entries.len());
                    entries.insert(a, e);
                    at = Some(a + 1);
                    pinned.push(p.name());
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
        list: result(ws, &u.pins),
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
    let root = ws.project().model.root.clone();
    let u = crate::pins::update(&root, |entries| {
        refreshed(ws, entries);
        let (mut unpinned, mut unchanged) = (Vec::new(), Vec::new());
        if args.all {
            for e in entries.drain(..) {
                unpinned.push(describe_one(ws, &e).name());
            }
            return Ok((unpinned, unchanged));
        }
        for r in &args.items {
            match find(ws, entries, r)? {
                Some(i) => unpinned.push(describe_one(ws, &entries.remove(i)).name()),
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
        list: result(ws, &u.pins),
    })
}

/// The pin `reference` names: by what the file keeps (id, id prefix of 8 or more, key,
/// `PROJECT:KEY`, `PROJECT:ID`, a document's path), so that a pin no longer in the project can be
/// unpinned, else by what it names in the workspace.
fn find(ws: &Workspace, entries: &[Entry], reference: &str) -> Result<Option<usize>> {
    let r = reference.trim();
    let lower = r.to_ascii_lowercase();
    let kept = |e: &Entry| {
        let key = e.key.as_deref();
        e.id == r
            || (lower.len() >= 8 && e.doc.is_none() && e.id.starts_with(&lower))
            || e.doc.as_deref() == Some(r.trim_start_matches("./"))
            || (e.project.is_none() && key == Some(r))
            // `PROJECT:ID`, as the UIs name another project's item.
            || e.project.as_deref().is_some_and(|p| r.split_once(':') == Some((p, &e.id)))
            || e.project.as_deref().zip(key).is_some_and(|(p, k)| {
                r.split_once(':') == Some((p, k))
                    || (r == k
                        && !entries
                            .iter()
                            .any(|x| x.project.is_none() && x.key.as_deref() == Some(r)))
            })
    };
    let matching: Vec<usize> = (0..entries.len()).filter(|&i| kept(&entries[i])).collect();
    match matching.as_slice() {
        [i] => return Ok(Some(*i)),
        [] => {}
        _ => bail!(
            Ambiguous,
            "'{r}' names several pinned items; give the whole id or PROJECT:KEY"
        ),
    }
    let p = match resolve(ws, r) {
        Ok(p) => p,
        Err(e) if e.kind == crate::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let e = entry(&p);
    Ok(entries.iter().position(|x| x.same(&e)))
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
}
