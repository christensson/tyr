//! `link --instead-of`: the links to one item point at another, each in its place, all or
//! nothing (ADR 0064). None is born reviewed: choosing a target for many links is no
//! reading of each.

use super::many::{self, Plan};
use super::{LinkArgs, LinkManyResult, LinkOutput, LinkResult, removing, resolve_target};
use crate::api::chosen;
use crate::api::set::many::write_all;
use crate::api::{ItemSummary, Workspace};
use crate::edit::{Change, FilesPlan, NewLink};
use crate::graph::{ItemRef, World};
use crate::scan::{Item, Link, canonical_id};
use crate::{Result, bail, err};

/// The item the links led to, to be shown after the write too.
struct Old {
    summary: ItemSummary,
    /// It is an item of this project.
    local: bool,
}

/// The links of a call as they will be, with the files made in memory.
struct Pointed {
    done: LinkManyResult,
    files: FilesPlan,
    old: Old,
    to: super::Target,
    /// The types of the links, each once.
    link_types: Vec<String>,
    /// The first source: the only one, when the call names one.
    first: usize,
}

/// What `link` with `instead_of: old` would change; the project stays as it is.
pub(super) fn look(ws: &Workspace, args: &LinkArgs, old: &str) -> Result<LinkManyResult> {
    Ok(planned(ws, args, old)?.done)
}

pub(super) fn run(ws: &mut Workspace, args: &LinkArgs, old: &str) -> Result<LinkOutput> {
    ws.require_write("point links at another item")?;
    let one = names_one(args);
    let made = planned(ws, args, old)?;
    if one {
        return Ok(LinkOutput::One(Box::new(write_one(ws, made)?)));
    }
    let Pointed {
        mut done,
        files,
        old,
        ..
    } = made;
    done.findings = write_all(ws, files)?;
    done.instead_of = Some(old.now(ws));
    Ok(LinkOutput::Many(Box::new(done)))
}

/// Whether the call names one link: the answer is then about that one.
fn names_one(args: &LinkArgs) -> bool {
    !args.count_without
        && many::one(&args.from, args.query.as_deref(), &args.to, &args.expected).is_some()
}

impl Old {
    /// Its summary in `ws`, read after the write: its line may have moved.
    fn now(self, ws: &Workspace) -> ItemSummary {
        let now = self.local.then(|| ws.summary_of(&self.summary.id));
        now.flatten().unwrap_or(self.summary)
    }
}

/// Write the links of one item, and answer about them.
fn write_one(ws: &Workspace, made: Pointed) -> Result<LinkResult> {
    let from = ws.item(made.first).id.clone();
    let to_local = made.to.item.is_local();
    // The check of the source and both local targets: the old one may lack a link now.
    let mut ids = vec![from.as_str()];
    ids.extend(to_local.then_some(made.to.id.as_str()));
    ids.extend(made.old.local.then_some(made.old.summary.id.as_str()));
    // A finding of the old target says so: it is not among what the answer is about.
    let old = (made.old.local).then(|| (ids.len() - 1, made.old.summary.name()));
    let findings = |ws: &Workspace| -> Result<Vec<String>> {
        let (each, stale) = ws.findings_each(&ids, false, true)?;
        let mut out: Vec<String> = Vec::new();
        for (k, lines) in each.into_iter().enumerate() {
            let named = old.as_ref().filter(|(at, _)| *at == k);
            out.extend((lines.into_iter()).map(|line| match named {
                Some((_, name)) => line.replacen("]: ", &format!("]: {name}: "), 1),
                None => line,
            }));
        }
        out.extend(stale);
        Ok(out)
    };
    let before = findings(ws)?;
    made.files.write(&ws.project().model)?;
    let fresh = ws.after_write();
    let now = fresh.as_ref().unwrap_or(ws);
    let findings = match &fresh {
        Some(now) => crate::api::new_findings(&before, findings(now).unwrap_or_default()),
        None => Vec::new(),
    };
    let to = to_local.then(|| now.summary_of(&made.to.id)).flatten();
    Ok(LinkResult {
        from: (now.summary_of(&from)).unwrap_or_else(|| ws.summary(made.first)),
        link_types: made.link_types,
        to: to.unwrap_or_else(|| ws.summary_ref(made.to.item)),
        changed: true,
        reviewed: false,
        unreviewed: made.done.unreviewed > 0,
        to_review: None,
        instead_of: Some(made.old.now(now)),
        kept: made.done.kept,
        dropped: made.done.dropped,
        not_reviewed: made.done.not_reviewed,
        hint: None,
        still: made.done.still,
        findings,
    })
}

/// Look at every link the call is about before one is written.
fn planned(ws: &Workspace, args: &LinkArgs, old: &str) -> Result<Pointed> {
    let [to] = args.to.as_slice() else {
        bail!(
            InvalidInput,
            "`instead_of` takes one `to`: the item that the links to '{old}' are to point at"
        );
    };
    let to = resolve_target(ws, to)?;
    let named = [old.to_string()];
    // It may be gone, or its project not available: the id its links are written with.
    let old = removing::targets(ws, &[], &named)?.remove(0).exact(ws)?;
    if old.item == Some(to.item) {
        bail!(
            InvalidInput,
            "{} is both the item to point the links at and the one they point at now",
            old.name(ws)
        );
    }
    let given = args.link_type.as_deref();
    removing::known_type(ws, given)?;
    let what = "write a link into";
    let query = args.query.as_deref();
    let chosen = chosen::chosen(ws, &args.from, query, &args.expected, what)?;
    let one = names_one(args);
    // Those without the link are counted, not refused.
    let counts = query.is_some() || args.count_without;
    let total = chosen.items.len() + chosen.refused.len();
    let mut refused = chosen.refused;

    let w = ws.snapshot().world();
    let model = &ws.project().model;
    let to_name = ws.name_across(to.item);
    let text = (model.link_text).then(|| crate::linktext::text_for(&w, to.item));
    let obsolete = w.item(to.item).obsolete;
    let mut plan = Plan::default();
    let mut link_types: Vec<String> = Vec::new();
    let mut not_reviewed: Vec<String> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let (mut kept, mut without, mut unreviewed, mut looked_at) = (0, 0, 0, 0);
    for &f in &chosen.items {
        let from = ws.item(f);
        let name = chosen::name(ws, f);
        let links = old.links(&w, from, given);
        let itself = to.item == ItemRef::local(f);
        if links.is_empty() && (counts || !itself) {
            if counts {
                without += 1;
                continue;
            }
            let there = leads(&w, from, given, to.item);
            let why = format!(
                "{}{}{}",
                if one {
                    format!("{name} has ")
                } else {
                    String::new()
                },
                old.missing(ws, &w, f, given),
                match there {
                    true => format!("; it links to {to_name} already"),
                    false => String::new(),
                }
            );
            refused.push((name, err!(NotFound, "{why}")));
            continue;
        }
        let mut types: Vec<&str> = Vec::new();
        for l in &links {
            if !types.contains(&l.link_type.as_str()) {
                types.push(&l.link_type);
            }
        }
        // Each type on its own: a link keeps the one it has.
        let allowed = match itself {
            true => super::check_link(ws, f, &to, given).map(drop),
            false => (types.iter()).try_for_each(|t| match model.has_link(t) {
                true => super::check_link(ws, f, &to, Some(t)).map(drop),
                false => Err(err!(
                    InvalidInput,
                    "{}its link of type '{t}' cannot be pointed, as the model has no such type; \
                     name the link type of those to point (the model defines: {})",
                    if one {
                        format!("{name}: ")
                    } else {
                        String::new()
                    },
                    model.link_names().join(", ")
                )),
            }),
        };
        if let Err(e) = allowed {
            refused.push((name, e));
            continue;
        }
        looked_at += links.len();
        let mut changes = Vec::new();
        for lt in types {
            let of: Vec<&Link> = (links.iter().copied())
                .filter(|l| l.link_type == lt)
                .collect();
            note(&mut link_types, lt);
            for l in &of {
                (l.unknown.iter()).for_each(|(a, _)| note(&mut dropped, a));
                if l.text.is_some() && !model.link_text {
                    note(&mut dropped, "text");
                }
            }
            if leads(&w, from, Some(lt), to.item) {
                // The one that is there stays as it is, with its own review.
                kept += 1;
                changes.extend(removing::changes(&of));
                continue;
            }
            plan.add(lt, &to_name, &name);
            match model.reviewed_type(lt) {
                true if !obsolete => unreviewed += 1,
                true => {}
                false => note(&mut not_reviewed, lt),
            }
            changes.push(Change::Retarget {
                link_type: lt.to_string(),
                target: canonical_id(&of[0].target),
                project: of[0].project.clone(),
                to: NewLink {
                    link_type: lt.to_string(),
                    target: to.id.clone(),
                    project: to.project.clone(),
                    reviewed: None,
                    text: text.clone(),
                    unknown: Vec::new(),
                },
            });
            // The same link written twice points there once.
            if of.len() > 1 {
                changes.extend(removing::changes(&of));
            }
        }
        plan.out.push((f, changes));
    }
    if !refused.is_empty() {
        return Err(match one {
            true => refused.remove(0).1,
            false => chosen::in_the_way(total, refused),
        });
    }
    if looked_at == 0 {
        let none = match given {
            Some(t) => format!("'{t}' link"),
            None => "link".to_string(),
        };
        bail!(
            NotFound,
            "none of the items{} has a {none} to {}",
            match query {
                Some(_) => format!(" the query finds ({without})"),
                None => format!(" ({without})"),
            },
            old.name(ws)
        );
    }
    let (done, files) = plan.made(ws, 0, chosen.obsolete, total)?;
    removing::as_looked_at(&files, looked_at)?;
    let summary = match old.item {
        Some(r) => ws.summary_ref(r),
        None => {
            let l = (ws.project().items.iter().flat_map(|it| &it.links)).find(|l| {
                removing::written_as(l, old.typed)
                    && (old.projects.as_ref()).is_none_or(|all| all.contains(&l.project))
            });
            match l {
                Some(l) => ItemSummary::missing(&l.target, l.project.clone()),
                None => ItemSummary::missing(&old.id, None),
            }
        }
    };
    let local = old.item.is_some_and(|r| r.is_local());
    Ok(Pointed {
        done: LinkManyResult {
            unreviewed,
            without,
            instead_of: Some(summary.clone()),
            kept,
            dropped,
            not_reviewed,
            ..done
        },
        files,
        old: Old { summary, local },
        to,
        link_types,
        first: chosen.items[0],
    })
}

/// Whether a link of `from` leads to item `to`, of `link_type` only when given. One that
/// leads nowhere does not, whatever it is written with.
fn leads(w: &World, from: &Item, link_type: Option<&str>, to: ItemRef) -> bool {
    (from.links.iter())
        .filter(|l| link_type.is_none_or(|t| l.link_type == t))
        .any(|l| removing::leads_as_written(w, l) == Some(to))
}

/// Add `word` to `all`, once.
fn note(all: &mut Vec<String>, word: &str) {
    if !all.iter().any(|a| a == word) {
        all.push(word.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorKind;
    use crate::api::Access;

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n",
        "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        "links:\n  - {name: refines, review: true}\n"
    );

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-0000000000aa")
    }

    fn item(n: usize, links: &[usize]) -> String {
        let links: String = (links.iter())
            .map(|t| {
                format!(
                    "<tyr-link type=\"refines\" target=\"{}\" reviewed=\"v2:sha256:0011223344556677\"/>\n",
                    id(*t)
                )
            })
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\nText.\n\n{links}</tyr-item>\n\n",
            id(n)
        )
    }

    fn point(ws: &mut Workspace, from: Vec<String>) -> Result<LinkOutput> {
        let args = LinkArgs {
            from,
            to: vec!["R-2".into()],
            instead_of: Some("R-1".into()),
            ..Default::default()
        };
        super::super::run_link(ws, &args)
    }

    /// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a60" type="unittest">
    /// When another program changed a file since the project was read, nothing is written in any
    /// file: where the link to OLD is gone, and where the item has got the link to TO, which it
    /// would then have twice. A look before the write leaves the files as they are, too.
    /// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_changed_meanwhile_points_no_link() {
        for now in [vec![], vec![1, 2]] {
            let d = tempfile::tempdir().unwrap();
            let p = d.path();
            std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
            let a = item(1, &[]) + &item(2, &[]) + &item(3, &[1]);
            std::fs::write(p.join("a.md"), &a).unwrap();
            std::fs::write(p.join("b.md"), item(4, &[1])).unwrap();
            let mut ws = Workspace::open(p, Access::ReadWrite).unwrap();
            let args = LinkArgs {
                from: vec!["R-3".into(), "R-4".into()],
                to: vec!["R-2".into()],
                instead_of: Some("R-1".into()),
                ..Default::default()
            };
            let looked = super::super::look(&ws, &args).unwrap();
            assert_eq!((looked.links, looked.unreviewed), (2, 2));
            let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap();
            assert_eq!(read("a.md"), a);
            std::fs::write(p.join("b.md"), item(4, &now)).unwrap();
            let e = point(&mut ws, args.from).unwrap_err();
            assert_eq!(e.kind, ErrorKind::Conflict, "{e}");
            assert!(e.message.contains("changed since it was read"), "{e}");
            assert_eq!((read("a.md"), read("b.md")), (a, item(4, &now)));
        }
    }

    /// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a61" type="unittest">
    /// Pointing sixteen times as many links of one file at another item takes about sixteen
    /// times the steps and allocations: the file is parsed once, not once per item.
    /// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
    /// <tyr-link type="verifies" target="a4ea218a-3234-45ff-bd8f-a68d6407150e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_links_are_pointed_in_one_pass() {
        let run = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
            let text: String = (3..n + 3).map(|k| item(k, &[1])).collect();
            let text = item(1, &[]) + &item(2, &[]) + &text;
            std::fs::write(d.path().join("a.md"), text).unwrap();
            let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            (d, ws)
        };
        let (mut small, mut large) = (run(20), run(320));
        let all = |n: usize| (3..n + 3).map(|k| format!("R-{k}")).collect::<Vec<_>>();
        let g = crate::growth::growth(
            16,
            || drop(point(&mut small.1, all(20)).unwrap()),
            || drop(point(&mut large.1, all(320)).unwrap()),
        );
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
        let text = std::fs::read_to_string(large.0.path().join("a.md")).unwrap();
        assert_eq!(
            text.matches(&format!("target=\"{}\"/>", id(2))).count(),
            320
        );
    }
}
