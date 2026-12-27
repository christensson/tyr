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
}
