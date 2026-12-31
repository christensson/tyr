//! Events on another project's items (ADR 0047): a link of `outcome.through` named
//! `PROJECT:LINK` is that project's, the items none reaches are found by its link rules,
//! and a run's commit is compared with the commit of the project its targets are in.

use std::collections::BTreeSet;

use crate::graph::{ItemRef, World};
use crate::model::{EventType, Model, qualified, split_qualified};

/// A link of `outcome.through`, as the world reads it.
pub(super) struct Via {
    /// The link type as written in the project it is of.
    pub(super) name: String,
    /// For `PROJECT:LINK`: that project's index in the world, `None` when it is not
    /// loaded (then no link matches); absent for a link of this model, which a link of
    /// that name in any project meets.
    pub(super) project: Option<Option<usize>>,
    /// The item types (as the opened project names them) such links may reach from a
    /// target: the items none reaches are listed too.
    pub(super) reach: Vec<String>,
}

impl Via {
    /// `link` of `def`, with the rules of the model it is of: this one, or for
    /// `PROJECT:LINK` that project's.
    pub(super) fn new(world: &World, model: &Model, def: &EventType, link: &str) -> Via {
        let Some((p, name)) = split_qualified(link) else {
            let reach = (model.links.iter())
                .filter(|l| l.name == link)
                .filter(|l| l.from.is_empty() || l.from.iter().any(|f| def.targets_type(f)))
                .flat_map(|l| l.to.iter().cloned())
                .collect();
            return Via {
                name: link.to_string(),
                project: None,
                reach,
            };
        };
        let k = world.index_of(p).filter(|&k| world.member(k).is_some());
        let own = world.ids[0];
        // A type as the external's model writes it, as the opened project names it.
        let seen_here = |t: &str| match split_qualified(t) {
            Some((q, x)) if Some(q) == own => x.to_string(),
            Some(_) => t.to_string(),
            None => qualified(p, t),
        };
        let reach = match k.and_then(|k| world.member(k)) {
            None => Vec::new(),
            Some(m) => (m.project.model.links.iter())
                .filter(|l| l.name == name)
                .filter(|l| {
                    l.from.is_empty() || l.from.iter().any(|f| def.targets_type(&seen_here(f)))
                })
                .flat_map(|l| l.to.iter().map(|t| seen_here(t)))
                .collect(),
        };
        Via {
            name: name.to_string(),
            project: Some(k),
            reach,
        }
    }

    /// Whether a link of type `link_type` written on `from` is this one.
    pub(super) fn meets(&self, from: ItemRef, link_type: &str) -> bool {
        link_type == self.name && self.project.is_none_or(|k| k == Some(from.project))
    }

    /// Whether an item of type `ty` (as the opened project names it) may be reached.
    pub(super) fn reaches(&self, ty: &str) -> bool {
        self.reach.iter().any(|t| {
            *t == ty
                || split_qualified(t).is_some_and(|(p, x)| {
                    x == "*" && split_qualified(ty).is_some_and(|(q, _)| q == p)
                })
        })
    }
}

/// The links of the targets of `def` that `vias` follow into a project other than the opened
/// one, by their items and places, with its id: whether or not a link rule names it.
pub(super) fn links<'a>(
    world: &World<'a>,
    def: &EventType,
    vias: &[Via],
) -> Vec<(ItemRef, usize, &'a str)> {
    let mut out = Vec::new();
    for (project, m) in world.members.iter().enumerate() {
        let Some(m) = m else { continue };
        for (item, it) in m.project.items.iter().enumerate() {
            let r = ItemRef { project, item };
            if it.links.is_empty()
                || it.obsolete
                || m.graph.is_copy(item)
                || !def.targets_type(&world.type_name(r, 0))
            {
                continue;
            }
            for (n, l) in it.links.iter().enumerate() {
                let id = l.project.as_deref().or(world.ids[project]);
                if let Some(id) = id.filter(|id| world.index_of(id).is_some_and(|k| k > 0))
                    && vias.iter().any(|v| v.meets(r, &l.link_type))
                {
                    out.push((r, n, id));
                }
            }
        }
    }
    out
}

/// The other projects whose items a run judged by `model` gives a status, through the links of
/// its event types: those loaded, by their places in `world`, and the ids of the others.
pub(crate) fn judged_projects(world: &World, model: &Model) -> (BTreeSet<usize>, BTreeSet<String>) {
    let (mut loaded, mut away) = (BTreeSet::new(), BTreeSet::new());
    for def in &model.events {
        for link in def.outcome.iter().flat_map(|o| &o.through) {
            let via = Via::new(world, model, def, link);
            // What the links of a project that is not loaded reach is not known.
            let of = matches!(via.project, Some(None)).then_some(link);
            let names = via.reach.iter().chain(of);
            let mut ids: BTreeSet<&str> =
                (names.filter_map(|n| Some(split_qualified(n)?.0))).collect();
            ids.extend(
                links(world, def, std::slice::from_ref(&via))
                    .into_iter()
                    .map(|(_, _, id)| id),
            );
            for id in ids {
                match world.index_of(id).filter(|&k| world.member(k).is_some()) {
                    Some(k) => {
                        loaded.insert(k);
                    }
                    None => {
                        away.insert(id.to_string());
                    }
                }
            }
        }
    }
    (loaded, away)
}

/// The project whose commit a source of type `source` names: the one every target type
/// of the event types that accept it is of. `Some(0)`, the opened project, unless they
/// are all of one external project; `None` when that one is not loaded (nothing to
/// compare with).
pub(super) fn commit_project(world: &World, model: &Model, source: &str) -> Option<usize> {
    let projects: BTreeSet<Option<&str>> = (model.events.iter())
        .filter(|e| e.from_source(source))
        .flat_map(|e| e.targets.iter())
        .map(|t| split_qualified(t).map(|(p, _)| p))
        .collect();
    match projects.into_iter().collect::<Vec<_>>().as_slice() {
        [Some(p)] => world.index_of(p).filter(|&k| world.member(k).is_some()),
        _ => Some(0),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{EventsArgs, EventsResult, Status, run};
    use crate::api::{Access, Workspace};
    use crate::diagnostic::Code;

    /// The opened project: no link rule of its own reaches the product's requirements.
    const MAIN: &str = concat!(
        "id: demo/main\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "externals:\n  - {id: demo/ext, path: ../ext, readonly: true}\n",
        "field_types:\n  - {name: verdict, type: enum, values: [passed, failed]}\n",
        "items:\n  - name: need\n",
        "event_sources:\n",
        "  - {name: rig, default_event: result, fields: [{name: commit, type: string, role: commit}]}\n",
        "events:\n  - name: result\n    sources: [rig]\n",
        "    targets: [demo/ext:test]\n",
        "    fields: [{name: status, type: verdict}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: [demo/ext:verifies]}\n",
    );

    const EXT: &str = concat!(
        "id: demo/ext\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: test\n  - name: req\n  - name: note\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
        "  - {name: notes, from: test, to: note}\n",
    );

    fn id(n: u8) -> String {
        format!("{n:08x}-0000-4000-8000-00000000000e")
    }

    /// The product: R1 verified by T1, R2 by T2, R3 by none; T1 also `notes` N4.
    fn ext_items() -> String {
        let mut text = String::new();
        for r in [1u8, 2, 3] {
            text += &format!(
                "<tyr-item id=\"{}\" type=\"req\">\nR{r}\n</tyr-item>\n\n",
                id(r)
            );
        }
        text += &format!(
            "<tyr-item id=\"{}\" type=\"note\">\nN4\n</tyr-item>\n\n",
            id(4)
        );
        for (t, r) in [(0x11u8, 1u8), (0x12, 2)] {
            let notes = match t {
                0x11 => format!("<tyr-link type=\"notes\" target=\"{}\"/>\n", id(4)),
                _ => String::new(),
            };
            text += &format!(
                "<tyr-item id=\"{}\" type=\"test\">\nT{t}\n<tyr-link type=\"verifies\" target=\"{}\"/>\n{notes}</tyr-item>\n\n",
                id(t),
                id(r)
            );
        }
        text
    }

    fn setup(top: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let (dir, ext) = (top.join("main"), top.join("ext"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), MAIN).unwrap();
        std::fs::write(dir.join("n.md"), "<tyr-item type=\"need\" id=\"00000099-0000-4000-8000-00000000000e\">\nNeed\n</tyr-item>\n").unwrap();
        std::fs::write(ext.join("tyr-model.yaml"), EXT).unwrap();
        std::fs::write(ext.join("e.md"), ext_items()).unwrap();
        (dir, ext)
    }

    fn judge(dir: &Path, log: &str) -> EventsResult {
        std::fs::write(dir.join("run.log"), log).unwrap();
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            ..Default::default()
        };
        run(&ws, &args).unwrap()
    }

    fn event(t: u8, status: &str) -> String {
        format!("<tyr-event target=\"{}\" status=\"{status}\"/>\n", id(t))
    }

    /// <tyr-item id="0b5e3c71-2a9d-4f86-8c14-7e6a5d3b9f20" type="unittest">
    /// Events on an external project's tests through `PROJECT:verifies` judge its
    /// requirements by its own links and rules, without a link rule in the opened model:
    /// a requirement whose test failed fails, one whose test passed passes, one without a
    /// test has no link, and an item another of its link types reaches is not listed;
    /// the heading names the qualified link.
    /// <tyr-link type="verifies" target="535a76ff-a8bd-4a13-b79b-d7f964efd213"></tyr-link>
    /// </tyr-item>
    #[test]
    fn through_an_external_link() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, _) = setup(&top);
        let log = [
            "<tyr-event-source type=\"rig\"/>\n",
            &event(0x11, "passed"),
            &event(0x12, "failed"),
        ]
        .concat();
        let r = judge(&dir, &log);
        let t = &r.types[0];
        assert_eq!(t.through[0].link, "demo/ext:verifies");
        let statuses: Vec<(String, Status)> = (t.through[0].items.iter())
            .map(|i| (i.item.title.clone(), i.status))
            .collect();
        let s = |n: &str, st| (n.to_string(), st);
        assert_eq!(
            statuses,
            [
                s("R2", Status::Fail),
                s("R3", Status::NoLink),
                s("R1", Status::Pass)
            ]
        );
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    }

    /// <tyr-item id="6f1d8a24-93c5-4b7e-a0d2-5c8e1f7b3a96" type="unittest">
    /// A run's `role: commit` field is compared with the last commit of the external
    /// project its event types' targets are in: that commit gives no warning, another
    /// one an `events-other-commit` warning that names the project.
    /// <tyr-link type="verifies" target="535a76ff-a8bd-4a13-b79b-d7f964efd213"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_commit_of_the_targets_project() {
        use crate::vcs::testing::{git, has_git};
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, ext) = setup(&top);
        std::fs::write(ext.join("tyr-model.yaml"), format!("vcs: git\n{EXT}")).unwrap();
        git(&ext, &["init", "-q"]);
        git(&ext, &["add", "-A"]);
        git(&ext, &["commit", "-qm", "base"]);
        let head = git(&ext, &["rev-parse", "HEAD"]).trim().to_string();
        let log = |c: &str| {
            [
                format!("<tyr-event-source type=\"rig\" commit=\"{c}\"/>\n"),
                event(0x11, "passed"),
            ]
            .concat()
        };
        assert!(judge(&dir, &log(&head)).diagnostics.is_empty());
        let r = judge(&dir, &log("0000000"));
        let found: Vec<(Code, &str)> = (r.diagnostics.iter())
            .map(|d| (d.code, d.message.as_str()))
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, Code::EventsOtherCommit);
        assert!(
            found[0]
                .1
                .contains(&format!("not the last commit {} of demo/ext", &head[..12])),
            "{}",
            found[0].1
        );
    }

    /// <tyr-item id="a8cdff53-fd42-452b-8bd8-3be626f4e8b5" type="unittest">
    /// Through `PROJECT:LINK`, of a link type which that project reviews, a requirement is an
    /// outdated pass when its test's link is suspect there, and passes when the link is
    /// reviewed or never was.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_suspect_link_of_the_external() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, ext) = setup(&top);
        let model = EXT.replace("to: req}", "to: req, review: true}");
        std::fs::write(ext.join("tyr-model.yaml"), model).unwrap();
        let log = [
            "<tyr-event-source type=\"rig\"/>\n",
            &event(0x11, "passed"),
            &event(0x12, "passed"),
        ]
        .concat();
        let status = |r: &EventsResult, title: &str| {
            let items = &r.types[0].through[0].items;
            items.iter().find(|i| i.item.title == title).unwrap().status
        };
        assert_eq!(status(&judge(&dir, &log), "R1"), Status::Pass, "unreviewed");
        let link = format!("target=\"{}\"/>", id(1));
        let reviewed = link.replace("/>", " reviewed=\"v2:sha256:0123456789abcdef\"/>");
        let text = ext_items().replacen(&link, &reviewed, 1);
        std::fs::write(ext.join("e.md"), text).unwrap();
        let r = judge(&dir, &log);
        assert_eq!(status(&r, "R1"), Status::OutdatedPass);
        assert_eq!(status(&r, "R2"), Status::Pass);
        assert!(!r.all_pass);
    }

    /// <tyr-item id="c4a7e2b9-1d6f-4c38-9e05-8b3f6a2d7c14" type="unittest">
    /// `through: [PROJECT:LINK]` is accepted with a target type of that project, and
    /// refused for a project not listed under externals, a name that is no link name, and
    /// no target type of that project; `tyr check` reports a link type the external's
    /// model lacks as `unknown-link-type`.
    /// <tyr-link type="verifies" target="535a76ff-a8bd-4a13-b79b-d7f964efd213"></tyr-link>
    /// </tyr-item>
    #[test]
    fn through_names_an_external_link() {
        let load = |text: &str| {
            crate::model::Model::from_str(
                text,
                Path::new("/proj"),
                Path::new("/proj/tyr-model.yaml"),
            )
        };
        assert!(load(MAIN).is_ok());
        let with = |from: &str, to: &str| MAIN.replace(from, to);
        for (text, want) in [
            (
                with(
                    "through: [demo/ext:verifies]",
                    "through: [demo/other:verifies]",
                ),
                "'demo/other' is not listed under externals",
            ),
            (
                with(
                    "through: [demo/ext:verifies]",
                    "through: ['demo/ext:veri fies']",
                ),
                "'veri fies' is not a link name",
            ),
            (
                with("targets: [demo/ext:test]", "targets: [need]"),
                "no target type is of 'demo/ext'",
            ),
            (
                with("through: [demo/ext:verifies]", "through: [verifies]"),
                "through: 'verifies' is not a link name",
            ),
        ] {
            let e = load(&text).unwrap_err().to_string();
            assert!(e.contains(want), "{text}: {e}");
        }
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, _) = setup(&top);
        std::fs::write(
            dir.join("tyr-model.yaml"),
            with("demo/ext:verifies", "demo/ext:checks"),
        )
        .unwrap();
        let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let r = crate::api::check::run(&mut ws, &Default::default()).unwrap();
        let found: Vec<(Code, &str)> = (r.diagnostics.iter().flatten())
            .map(|d| (d.code, d.message.as_str()))
            .collect();
        assert_eq!(
            found,
            [(
                Code::UnknownLinkType,
                "events 'result': outcome: through 'demo/ext:checks': project 'demo/ext' has no link type 'checks'"
            )]
        );
    }

    /// <tyr-item id="ec3bf044-23b1-4183-85b4-c67ce4cabd9a" type="unittest">
    /// A project that is not available, or whose model does not load, is an `external-unavailable`
    /// warning of a run whose targets, `PROJECT:LINK` or links go into it, also without a link
    /// there, so that `--strict` fails: its items without a test are in no list. Nothing is said
    /// of a listed one that the run does not concern: where only another event type, or the links
    /// of an item type that is no target, go into it, or where the event type judges nothing.
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_missing_project_of_the_run() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, lib) = (top.join("app"), top.join("lib"));
        std::fs::create_dir_all(&dir).unwrap();
        let model = |to: &str, more: &str| {
            let text = format!(
                concat!(
                    "id: demo/app\n",
                    "externals: [{{id: demo/lib, path: ../lib}}, {{id: demo/horn, path: ../horn}}]\n",
                    "files: [{{name: markdown, tags: hidden}}]\n",
                    "items: [{{name: req}}, {{name: test}}, {{name: note}}]\n",
                    "links:\n  - {{name: verifies, from: test, to: [{}]}}\n",
                    "  - {{name: verifies, from: note, to: 'demo/horn:req'}}\n",
                    "event_sources: [{{name: run, default_event: result}}]\n",
                    "events:\n  - name: result\n    targets: [test]\n",
                    "    fields: [{{name: status, type: {{type: enum, values: [passed]}}}}]\n",
                    "    outcome: {{field: status, pass: [passed], through: verifies}}\n{}",
                ),
                to, more
            );
            std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
        };
        let items = |link: &str| {
            let text = format!(
                concat!(
                    "<tyr-item id=\"{0}\" type=\"req\">\nR\n</tyr-item>\n\n",
                    "<tyr-item id=\"{1}\" type=\"test\">\nT\n",
                    "<tyr-link type=\"verifies\" target=\"{0}\"/>\n{2}</tyr-item>\n",
                ),
                id(1),
                id(0x11),
                link
            );
            std::fs::write(dir.join("i.md"), text).unwrap();
        };
        let source = "<tyr-event-source type=\"run\"/>\n".to_string();
        let warned = || -> Vec<String> {
            let r = judge(&dir, &(source.clone() + &event(0x11, "passed")));
            assert!(r.all_pass && r.errors == 0, "{:?}", r.diagnostics);
            assert_eq!(r.warnings, r.diagnostics.len());
            (r.diagnostics.into_iter())
                .inspect(|d| assert_eq!(d.code, Code::ExternalUnavailable))
                .map(|d| d.message)
                .collect()
        };
        items("");
        model("req", "");
        assert!(warned().is_empty(), "no target goes there");
        model("req, 'demo/lib:req'", "");
        let w = warned();
        let judged = "does not exist): the items there that events 'result' judges are in no list, tested or not (see";
        assert!(w.len() == 1 && w[0].contains(judged), "{w:?}");
        assert!(
            w[0].starts_with("project 'demo/lib' is not available ("),
            "{w:?}"
        );
        // With a link into it, which is counted.
        items(&format!(
            "<tyr-link type=\"verifies\" target=\"{}\" project=\"demo/lib\"/>\n",
            id(2)
        ));
        let w = warned();
        let into = "1 link of its targets goes into it";
        assert!(w.len() == 1 && w[0].contains(into), "{w:?}");
        // Its model does not load.
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(lib.join("tyr-model.yaml"), "id: demo/lib\nitems: 3\n").unwrap();
        let w = warned();
        assert!(w.len() == 1 && w[0].contains("invalid model"), "{w:?}");
        // It is there.
        let there = format!("id: demo/lib\n{}", EXT.split_once('\n').unwrap().1);
        std::fs::write(lib.join("tyr-model.yaml"), there).unwrap();
        let req = format!("<tyr-item id=\"{}\" type=\"req\">\nL\n</tyr-item>\n", id(2));
        std::fs::write(lib.join("l.md"), req).unwrap();
        assert!(warned().is_empty());
        // A link into it that no rule's `to` names.
        std::fs::remove_dir_all(&lib).unwrap();
        model("req", "");
        let text = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
        let any = text.replace("from: test, to: [req]}", "from: test}");
        std::fs::write(dir.join("tyr-model.yaml"), any).unwrap();
        let w = warned();
        assert!(w.len() == 1 && w[0].contains(into), "{w:?}");
        // Another event type goes to the missing `horn`: a run without its events is not asked
        // about it, nor is a type without an outcome.
        items("");
        let other = |outcome: &str| {
            format!(
                concat!(
                    "  - name: other\n    targets: ['demo/horn:test', test]\n",
                    "    fields: [{{name: status, type: {{type: enum, values: [passed]}}}}]\n{}",
                ),
                outcome
            )
        };
        let judging = other("    outcome: {field: status, pass: [passed]}\n");
        let own = event(0x11, "passed").replace("<tyr-event ", "<tyr-event type=\"other\" ");
        for (more, log, want) in [
            (&judging, "", 0),
            (&judging, &own, 1),
            (&other(""), &own, 0),
        ] {
            model("req", more);
            let r = judge(&dir, &(source.clone() + &event(0x11, "passed") + log));
            assert_eq!(r.warnings, want, "{more}: {:?}", r.diagnostics);
        }
    }

    /// <tyr-item id="ef00ebd7-7c7c-44dc-98b1-e405084156c4" type="unittest">
    /// Two items of another project with one id are a warning, once for that project, with where
    /// they stand there, and no pass counts for the id.
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn two_items_with_one_id_in_another_project() {
        let d = tempfile::tempdir().unwrap();
        let (dir, ext) = setup(&crate::store::canonical(d.path()).unwrap());
        let again = format!(
            "<tyr-item id=\"{}\" type=\"test\">\nAgain\n</tyr-item>\n",
            id(0x12)
        );
        std::fs::write(ext.join("f.md"), again.clone() + "\n" + &again).unwrap();
        let log = ["<tyr-event-source type=\"rig\"/>\n", &event(0x12, "passed")].concat();
        let r = judge(&dir, &log);
        assert_eq!((r.errors, r.warnings), (0, 1), "{:?}", r.diagnostics);
        let d = &r.diagnostics[0];
        assert_eq!(
            (d.code, d.file.as_str()),
            (Code::DuplicateId, "tyr-model.yaml")
        );
        for said in [
            "`tyr check` in that project",
            "(f.md:1) has the id of ",
            "e.md:",
            "(1 more there)",
        ] {
            assert!(d.message.contains(said), "{}", d.message);
        }
        let outcome = r.types[0].targets[0].outcome;
        assert_eq!(outcome, Some(super::super::Verdict::NotConcluded));
    }

    /// <tyr-item id="910fe0fa-a875-4a7f-925c-11a17a0e66e4" type="unittest">
    /// Judged at a version (`--head`) of which the state of a missing project is not known, that
    /// project is told once.
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_missing_project_is_told_once_at_a_version() {
        use crate::vcs::testing::{git, has_git};
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let (dir, ext) = setup(&crate::store::canonical(d.path()).unwrap());
        std::fs::remove_dir_all(&ext).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), format!("vcs: git\n{MAIN}")).unwrap();
        git(&dir, &["init", "-q"]);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "base"]);
        std::fs::write(dir.join("run.log"), "<tyr-event-source type=\"rig\"/>\n").unwrap();
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        for (head, code) in [
            (None, Code::ExternalUnavailable),
            (Some("HEAD".to_string()), Code::ExternalVersionUnnamed),
        ] {
            let args = EventsArgs {
                paths: vec!["run.log".into()],
                types: vec!["result".into()],
                head,
                ..Default::default()
            };
            let r = run(&ws, &args).unwrap();
            let codes: Vec<Code> = r.diagnostics.iter().map(|d| d.code).collect();
            assert_eq!(codes, [code], "{:?}", r.diagnostics);
        }
    }
}
