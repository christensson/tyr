//! A split taken back (ADR 0064): every file it wrote as it was before, byte for byte, with the
//! reviews its links had. Kept in this process alone, until one of the files is another, so that
//! no older state ever goes over what somebody wrote since.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::form::{all_of, called};
use crate::api::Workspace;
use crate::edit::Back;
use crate::graph::ItemRef;
use crate::users::Listed;
use crate::{Result, bail, linktext, refs};

/// How many splits are kept: the last ones made here, in all projects.
const MOST: usize = 10;

struct Kept {
    token: String,
    root: PathBuf,
    /// The item that was split, and the ids and names of those it made.
    item: String,
    old: String,
    made: Vec<(String, String)>,
    back: Back,
}

static KEPT: Mutex<VecDeque<Kept>> = Mutex::new(VecDeque::new());

fn kept() -> MutexGuard<'static, VecDeque<Kept>> {
    // A panic elsewhere leaves whole entries: each is pushed and taken out in one step.
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keep what takes a split of `item`, called `old`, back: the name to ask for it by.
pub(super) fn keep(
    ws: &Workspace,
    back: Back,
    item: &str,
    old: &str,
    made: Vec<(String, String)>,
) -> String {
    let token = uuid::Uuid::new_v4().to_string();
    let split = Kept {
        token: token.clone(),
        root: ws.project().model.root.clone(),
        item: item.to_string(),
        old: old.to_string(),
        made,
        back,
    };
    // Tests split side by side in one process: none may push out what another still asks for.
    let most = if cfg!(test) { usize::MAX } else { MOST };
    add(&mut kept(), split, most);
    token
}

/// `split` is the last one kept; the oldest go where there are more than `most`.
fn add(all: &mut VecDeque<Kept>, split: Kept, most: usize) {
    all.push_back(split);
    while all.len() > most {
        all.pop_front();
    }
}

/// What `ops/undo_split`, a write of the UIs alone, takes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndoArgs {
    /// [`super::form::Done::undo`] of the split.
    pub undo: String,
}

/// What the read `ops/may_undo_split` takes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MayArgs {
    pub undo: String,
    /// [`super::form::Done::new`]: whether anything is left of a split not known here any more.
    #[serde(default)]
    pub new: String,
}

/// Whether a split may be taken back now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct May {
    pub may: bool,
    /// Why not. Neither where its new items are gone, as after `git checkout`: there is no split
    /// to speak of.
    pub why: Option<String>,
}

/// The last split of an item: how to ask for it to be taken back.
pub struct Offer {
    pub args: UndoArgs,
    /// What the item split is called.
    pub old: String,
    /// Why it cannot be taken back now.
    pub why: Option<String>,
}

/// What a split taken back leaves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Undone {
    /// In words, for both UIs.
    pub said: String,
    /// The id of the item that was split.
    pub item: String,
}

/// Why `k` cannot be taken back now.
fn why_not(ws: &Workspace, k: &Kept) -> Option<String> {
    if let Some(file) = k.back.changed() {
        return Some(format!("{file} was changed since"));
    }
    // Something written since in another file would lead to nothing: here, or in a project that
    // uses this one, of an obsolete item too.
    let w = ws.snapshot().world();
    let listed = Listed::new(&w);
    let made = |to: Option<ItemRef>| {
        let id = &w.item(to.filter(ItemRef::is_local)?).id;
        k.made.iter().find(|(m, _)| m == id).map(|(_, new)| new)
    };
    let leads = |it: &str, new: &str| format!("{it} leads to {new} by now");
    (0..w.members.len())
        .filter(|&n| listed.sees(n))
        .find_map(|n| {
            let p = w.member(n)?.project;
            let link = p.items.iter().enumerate().find_map(|(item, it)| {
                if n == 0 && k.back.has(&it.path) {
                    return None;
                }
                // By its id or its key.
                let to = |l| linktext::by_id(&w, n, l).or_else(|| linktext::by_key(&w, n, l));
                let new = it.links.iter().find_map(|l| made(to(l)))?;
                let from = ws.summary_ref(ItemRef { project: n, item });
                Some(leads(&called(&from), new))
            });
            link.or_else(|| {
                p.refs.iter().find_map(|r| {
                    if n == 0 && k.back.has(&p.model.root.join(&r.file)) {
                        return None;
                    }
                    let new = made(refs::item_of(&w, n, r))?;
                    let there = w.ids[n].filter(|_| n > 0);
                    let there = there.map(|id| format!("{id}:")).unwrap_or_default();
                    Some(leads(&format!("{there}{}:{}", r.file, r.line), new))
                })
            })
        })
}

const UNKNOWN: &str = "tyr was started again since, or many others were split";

/// Whether an item that `k` made is there.
fn stands(ws: &Workspace, k: &Kept) -> bool {
    let made = |id: &str| k.made.iter().any(|(m, _)| m == id);
    ws.project().items.iter().any(|it| made(&it.id))
}

/// Whether the split may be taken back now: while tyr runs that made it, none of its files is
/// another and nothing else leads to the new item.
pub fn may(ws: &Workspace, args: &MayArgs) -> May {
    let root = &ws.project().model.root;
    let all = kept();
    let k = (all.iter()).find(|k| k.token == args.undo && k.root == *root);
    let (why, stands) = match k {
        Some(k) => (why_not(ws, k), stands(ws, k)),
        None => (Some(UNKNOWN.to_string()), ws.resolve(&args.new).is_ok()),
    };
    May {
        may: why.is_none(),
        why: why.filter(|_| stands),
    }
}

/// The last split that made item `id` or took from it and may be taken back now; else the last
/// one of which something is left, and why it can't be.
pub fn of(ws: &Workspace, id: &str) -> Option<Offer> {
    let root = &ws.project().model.root;
    let all = kept();
    let mut left = None;
    for k in all.iter().rev().filter(|k| k.root == *root) {
        if k.item != id && !k.made.iter().any(|(m, _)| m == id) {
            continue;
        }
        let offer = |why| Offer {
            args: UndoArgs {
                undo: k.token.clone(),
            },
            old: k.old.clone(),
            why,
        };
        match why_not(ws, k) {
            None => return Some(offer(None)),
            why if left.is_none() && stands(ws, k) => left = Some(offer(why)),
            _ => {}
        }
    }
    left
}

/// Take the split back: every file it wrote as it was before, or, refused or failing, none.
pub fn run(ws: &mut Workspace, args: &UndoArgs) -> Result<Undone> {
    ws.require_write("undo a split")?;
    ws.refresh()?;
    let root = ws.project().model.root.clone();
    // Taken out while it runs; what is refused may be asked for again, once the files are back.
    let mut all = kept();
    let at = all
        .iter()
        .position(|k| k.token == args.undo && k.root == root);
    let Some(k) = at.and_then(|at| all.remove(at)) else {
        bail!(Conflict, "not undone: {UNKNOWN}; nothing written");
    };
    drop(all);
    let done = match why_not(ws, &k) {
        Some(why) => Err(crate::err!(Conflict, "not undone: {why}; nothing written")),
        None => ws.together(|ws| {
            k.back.write(&ws.project().model)?;
            crate::edit::written();
            ws.refresh_written()
        }),
    };
    if let Err(e) = done {
        kept().push_back(k);
        return Err(e);
    }
    let gone: Vec<String> = k.made.iter().map(|(_, n)| n.clone()).collect();
    let are = if gone.len() == 1 { "is" } else { "are" };
    Ok(Undone {
        said: format!(
            "The split is undone: {} is as it was, {} {are} gone.",
            k.old,
            all_of(&gone)
        ),
        item: k.item,
    })
}

#[cfg(test)]
mod tests {
    use super::super::pieces::Answer::*;
    use super::super::tests::{TEXT, files, project};
    use super::super::{form, run as split};
    use super::*;
    use crate::ErrorKind;
    use std::path::Path;

    const YES: May = May {
        may: true,
        why: None,
    };
    const GONE: May = May {
        may: false,
        why: None,
    };

    fn no(why: &str) -> May {
        let why = Some(why.to_string());
        May { may: false, why }
    }

    fn asked(ws: &Workspace, undo: &str) -> May {
        let new = "R-3".into();
        let undo = undo.to_string();
        may(ws, &MayArgs { undo, new })
    }

    /// R-1 split, its links dealt out in every way: what stood before, and how to undo it.
    fn done(
        d: &Path,
        ws: &mut Workspace,
    ) -> (std::collections::BTreeMap<String, String>, UndoArgs) {
        let was = files(d);
        let mut f = form::Form::new(form::shown(ws, "R-1").unwrap());
        f.given[1] = Some(New);
        f.links = vec![Some(Stays), Some(New), Some(Both), None];
        f.title = "Log it".into();
        let args = serde_json::from_value(f.args()).unwrap();
        let undo = split(ws, &args).unwrap().done().undo.unwrap();
        assert_ne!(files(d), was);
        assert_eq!(asked(ws, &undo), YES);
        for item in ["R-1", "R-3"] {
            let id = &ws.item(ws.resolve(item).unwrap()).id;
            let offer = of(ws, id).unwrap();
            assert_eq!((offer.args.undo, offer.why), (undo.clone(), None));
            assert_eq!(offer.old, "R-1");
        }
        (was, UndoArgs { undo })
    }

    /// <tyr-item id="b0d58424-acea-470d-b0fe-72485d83811c" type="unittest">
    /// A split taken back leaves every file it wrote byte for byte as it stood, reviews
    /// included, and can be taken back once; the item can be split again. Another project, and
    /// a server started again, know nothing of it.
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_is_taken_back() {
        let (d, mut ws) = project(TEXT);
        // Bytes tyr would write otherwise.
        let t = d.path().join("t12.md");
        let odd = std::fs::read_to_string(&t).unwrap().replace('\n', "\r\n");
        std::fs::write(&t, format!("\u{feff}{odd}\r\n\r\n")).unwrap();
        ws.refresh().unwrap();
        let (was, args) = done(d.path(), &mut ws);
        let (_other, mut there) = project(TEXT);
        assert_eq!(asked(&there, &args.undo), GONE);
        assert_eq!(
            run(&mut there, &args).unwrap_err().kind,
            ErrorKind::Conflict
        );
        let r = run(&mut ws, &args).unwrap();
        assert_eq!(
            r.said,
            "The split is undone: R-1 is as it was, R-3 is gone."
        );
        assert_eq!(files(d.path()), was);
        assert!(ws.resolve("R-3").is_err());
        assert_eq!(asked(&ws, &args.undo), GONE);
        assert!(
            ws.project()
                .items
                .iter()
                .all(|it| of(&ws, &it.id).is_none())
        );
        let e = run(&mut ws, &args).unwrap_err();
        assert!(e.message.ends_with("; nothing written"), "{}", e.message);
        assert_eq!(files(d.path()), was);
        done(d.path(), &mut ws);
    }

    /// <tyr-item id="eb5de25e-4fa5-4e94-8e60-595fc637d038" type="unittest">
    /// With one of its files another by now, however little, also one put in place of a file or
    /// removed, a split is not taken back, nor offered: every file stays as it is and the changed
    /// one is named. So it is while an item written since leads to the new one, with its second
    /// link too. Once that is as the split left it, it can be taken back.
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_since_is_never_undone() {
        let (d, mut ws) = project(TEXT);
        let (was, args) = done(d.path(), &mut ws);
        let left = files(d.path());
        let refused = |ws: &mut Workspace, why: &str| {
            let now = files(d.path());
            ws.refresh().unwrap();
            // One of them removed, with the new item: there is nothing to speak of.
            let left = ws.resolve("R-3").is_ok();
            let want = if left { no(why) } else { GONE };
            assert_eq!(asked(ws, &args.undo), want);
            for it in &ws.project().items {
                let offer = of(ws, &it.id).map(|o| (o.args.undo, o.why));
                let ours = it
                    .fields
                    .get("key")
                    .is_some_and(|k| k == "R-1" || k == "R-3");
                let want = (args.undo.clone(), Some(why.to_string()));
                assert_eq!(offer, (ours && left).then_some(want));
            }
            let e = run(ws, &args).unwrap_err();
            assert_eq!(e.kind, ErrorKind::Conflict);
            assert_eq!(e.message, format!("not undone: {why}; nothing written"));
            assert_eq!(files(d.path()), now);
        };
        for f in ["reqs.md", "t12.md", "t13.md"] {
            let p = d.path().join(f);
            std::fs::write(&p, format!("{} ", left[f])).unwrap();
            refused(&mut ws, &format!("{f} was changed since"));
            std::fs::remove_file(&p).unwrap();
            refused(&mut ws, &format!("{f} was changed since"));
            std::fs::write(&p, &left[f]).unwrap();
        }
        // A file the split did not write is nobody's business, but for what it leads to.
        ws.refresh().unwrap();
        let new = ws.item(ws.resolve("R-3").unwrap()).id.clone();
        let link = format!("<tyr-link type=\"verifies\" target=\"{new}\"/>");
        let p = d.path().join("later.md");
        std::fs::write(&p, super::super::tests::test(20, &link)).unwrap();
        refused(&mut ws, "“Test 20” leads to R-3 by now");
        std::fs::write(
            &p,
            super::super::tests::test(20, &link.replace(&new, "R-3")),
        )
        .unwrap();
        refused(&mut ws, "“Test 20” leads to R-3 by now");
        // Not with its first link.
        let links = format!("{}\n{link}", link.replace(&new, "R-2"));
        std::fs::write(&p, super::super::tests::test(20, &links)).unwrap();
        refused(&mut ws, "“Test 20” leads to R-3 by now");
        for of in [new.as_str(), "R-3"] {
            let text = format!("# Notes\n\nSee <tyr-ref target=\"{of}\"/>.\n");
            std::fs::write(&p, text).unwrap();
            refused(&mut ws, "later.md:3 leads to R-3 by now");
        }
        std::fs::remove_file(&p).unwrap();
        std::fs::write(
            d.path().join("t11.md"),
            format!("{}\nMore.\n", left["t11.md"]),
        )
        .unwrap();
        ws.refresh().unwrap();
        run(&mut ws, &args).unwrap();
        let mut now = files(d.path());
        now.insert("t11.md".into(), was["t11.md"].clone());
        assert_eq!(now, was);
    }

    /// <tyr-item id="8d905ee4-ebdb-40e6-bf99-15b70f51c899" type="unittest">
    /// A split is not taken back, nor offered, while something else would lead to nothing after
    /// it: in a project that uses this one a reference, an entry of a list or a table, a link by
    /// id or by key, and here and there a link of an obsolete item. The place is named. One in
    /// a project that this one does not list, and one to another item, is no reason.
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_leads_to_a_new_item_elsewhere_keeps_the_split() {
        let (d, _) = project(TEXT);
        let model = d.path().join("tyr-model.yaml");
        let own = std::fs::read_to_string(&model).unwrap();
        let listing = |id: &str| format!("id: p\nexternals:\n  - {{id: {id}, path: {id}}}\n{own}");
        std::fs::write(&model, listing("u")).unwrap();
        for id in ["u", "z"] {
            let there = own.replace("[req]}", "[req, \"p:req\"]}").replace(
                "to: [req], review: true, require_incoming: true",
                "to: [req, \"p:req\"], review: true",
            );
            std::fs::create_dir(d.path().join(id)).unwrap();
            let there = format!("id: {id}\nexternals:\n  - {{id: p, path: ..}}\n{there}");
            std::fs::write(d.path().join(id).join("tyr-model.yaml"), there).unwrap();
        }
        let mut ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
        let (was, args) = done(d.path(), &mut ws);
        let new = ws.item(ws.resolve("R-3").unwrap()).id.clone();
        let old = ws.item(ws.resolve("R-1").unwrap()).id.clone();
        let there = d.path().join("u/later.md");
        let test = |project: &str, target: &str| {
            let link = format!("<tyr-link type=\"verifies\"{project} target=\"{target}\"/>");
            super::super::tests::test(20, &link)
        };
        let of_p = " project=\"p\"";
        let obsolete = |t: String| t.replace("type=\"test\"", "type=\"test\" obsolete=\"true\"");
        let reference = |of: &str| format!("<tyr-ref project=\"p\" target=\"{of}\"/>");
        let list = |tag: &str| {
            let columns = if tag == "table" {
                " columns=\"key\""
            } else {
                ""
            };
            format!("<tyr-{tag}{columns}>\n{}\n</tyr-{tag}>\n", reference(&new))
        };
        let here = d.path().join("later.md");
        for (file, text, why) in [
            (
                &there,
                format!("# N\n\nSee {}.\n", reference(&new)),
                "u:later.md:3",
            ),
            (
                &there,
                format!("# N\n\nSee {}.\n", reference("R-3")),
                "u:later.md:3",
            ),
            (&there, list("list"), "u:later.md:2"),
            (&there, list("table"), "u:later.md:2"),
            (&there, test(of_p, &new), "“Test 20”"),
            (&there, test(of_p, "R-3"), "“Test 20”"),
            (&there, obsolete(test(of_p, &new)), "“Test 20”"),
            (&here, obsolete(test("", &new)), "“Test 20”"),
            (&here, obsolete(test("", "R-3")), "“Test 20”"),
        ] {
            std::fs::write(file, &text).unwrap();
            ws.refresh().unwrap();
            let reason = format!("{why} leads to R-3 by now");
            assert_eq!(asked(&ws, &args.undo), no(&reason), "{text}");
            let e = run(&mut ws, &args).unwrap_err();
            let want = format!("not undone: {why} leads to R-3 by now; nothing written");
            assert_eq!(e.message, want, "{text}");
            std::fs::remove_file(file).unwrap();
        }
        // Of the item split, and of a project whose items are no business of this one.
        std::fs::write(
            &there,
            format!("See {}.\n{}", reference(&old), test(of_p, &old)),
        )
        .unwrap();
        std::fs::write(d.path().join("z/later.md"), test(of_p, &new)).unwrap();
        ws.refresh().unwrap();
        run(&mut ws, &args).unwrap();
        assert_eq!(files(d.path()), was);
    }

    /// <tyr-item id="c355893a-ee7c-42bd-96a7-a8284da59d84" type="unittest">
    /// The files as they were before the split, put back by another program: the split is neither
    /// offered nor is there a reason to give, and it is offered again once they are as it left
    /// them. A split this process does not know, as after a restart, is refused for that while its
    /// new item stands, and passed over once that is gone. A file in a folder is named with `/`.
    /// Of two splits of one item the last is the one told of, and the other once that is gone.
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_that_is_gone_is_not_spoken_of() {
        let (d, _) = project(TEXT);
        std::fs::create_dir_all(d.path().join("docs/in")).unwrap();
        std::fs::rename(d.path().join("reqs.md"), d.path().join("docs/in/reqs.md")).unwrap();
        let mut ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
        let reqs = d.path().join("docs/in/reqs.md");
        let read = || std::fs::read_to_string(&reqs).unwrap();
        let before = read();
        let (_, first) = done(d.path(), &mut ws);
        let split = read();
        let id = ws.item(ws.resolve("R-1").unwrap()).id.clone();
        let mut write = |text: &str| {
            std::fs::write(&reqs, text).unwrap();
            ws.refresh().unwrap();
            let offer = of(&ws, &id).map(|o| o.why);
            (asked(&ws, &first.undo), offer)
        };
        let changed = "docs/in/reqs.md was changed since";
        assert_eq!(write(&before), (GONE, None));
        assert_eq!(
            write(&format!("{split}\n")),
            (no(changed), Some(Some(changed.into())))
        );
        assert_eq!(write(&split), (YES, Some(None)));
        assert_eq!(asked(&ws, "of a tyr that ended"), no(UNKNOWN));

        // R-1 split again: its first split is under that one.
        let mut f = form::Form::new(form::shown(&ws, "R-1").unwrap());
        f.given.fill(Some(Both));
        f.links.fill(Some(Stays));
        f.edit(true, "It counts.".into());
        f.title = "Count it".into();
        let args = serde_json::from_value(f.args()).unwrap();
        let second = super::super::run(&mut ws, &args).unwrap().done();
        let undo = second.undo.unwrap();
        assert_eq!(asked(&ws, &first.undo), no(changed));
        let last = read();
        assert_eq!(of(&ws, &id).unwrap().args.undo, undo);
        std::fs::write(&reqs, format!("{last}\n")).unwrap();
        ws.refresh().unwrap();
        let offer = of(&ws, &id).unwrap();
        assert_eq!((offer.args.undo, offer.why), (undo, Some(changed.into())));
        std::fs::write(&reqs, &split).unwrap();
        ws.refresh().unwrap();
        let offer = of(&ws, &id).unwrap();
        assert_eq!((offer.args.undo, offer.why), (first.undo.clone(), None));
        std::fs::write(&reqs, &before).unwrap();
        ws.refresh().unwrap();
        assert_eq!(asked(&ws, "of a tyr that ended"), GONE);
    }

    /// <tyr-item id="62e243c5-920f-4c90-b4ba-ab4aadbc206d" type="unittest">
    /// Of eleven splits the last ten are kept, in their order; the first is forgotten.
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_last_ten_splits_are_kept() {
        // Not the list of the process, which the other tests' splits are in.
        let mut all = VecDeque::new();
        for n in 1..=11 {
            // Kept as a split keeps it, then taken from there.
            let (d, mut ws) = project(TEXT);
            let (_, args) = done(d.path(), &mut ws);
            let mut ours = kept();
            let at = ours.iter().position(|k| k.token == args.undo).unwrap();
            let mut split = ours.remove(at).unwrap();
            drop(ours);
            split.token = n.to_string();
            add(&mut all, split, MOST);
        }
        let left: Vec<&str> = all.iter().map(|k| k.token.as_str()).collect();
        assert_eq!(left, ["2", "3", "4", "5", "6", "7", "8", "9", "10", "11"]);
    }

    /// <tyr-item id="041d1669-10c1-4bd2-910c-38cfbeae8931" type="unittest">
    /// Another program that writes the last of the files while the split is taken back stops it:
    /// what it wrote stays, and every file put back before is again as the split left it.
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_undo_that_is_stopped_writes_nothing() {
        let (d, mut ws) = project(TEXT);
        let (_, args) = done(d.path(), &mut ws);
        let left = files(d.path());
        let p = d.path().join("t13.md");
        let theirs = format!("{}\nTheirs.\n", left["t13.md"]);
        let (write, text) = (p.clone(), theirs.clone());
        let mut seen = false;
        // Right before the first of them is written.
        crate::store::BEFORE_REPLACE.set(Some(Box::new(move |at| {
            if !std::mem::replace(&mut seen, true) && at != write {
                std::fs::write(&write, &text).unwrap();
            }
        })));
        let e = run(&mut ws, &args).unwrap_err();
        crate::store::BEFORE_REPLACE.set(None);
        assert!(e.message.contains("t13.md"), "{}", e.message);
        let mut now = files(d.path());
        assert_eq!(
            now.insert("t13.md".into(), left["t13.md"].clone()),
            Some(theirs)
        );
        assert_eq!(now, left);
    }
}
