//! Whose a commit of the project's log is: named where it changed only other projects, so that
//! nobody takes it for one of this project.

use super::CommitLog;

/// The most projects named at a commit.
const NAMED: usize = 2;

/// The other projects a commit of the project's log changed, `demo/a, demo/b`; `None` when it
/// changed this project too. `there`: the project whose own repository it is in; `model`: it
/// changed this project's model, or a definition that takes; `items`: the project of each item
/// changed, `None` this one.
pub fn whose<'a>(
    there: Option<&'a str>,
    model: bool,
    items: impl Iterator<Item = Option<&'a str>>,
) -> Option<String> {
    let mut named: Vec<&str> = Vec::new();
    for p in items {
        let p = p.or(there)?;
        if !named.contains(&p) {
            named.push(p);
        }
    }
    if there.is_none() && model {
        return None;
    }
    if named.is_empty() {
        named.extend(there);
    }
    let more = match named.len().saturating_sub(NAMED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    named.truncate(NAMED);
    (!named.is_empty()).then(|| format!("{}{more}", named.join(", ")))
}

impl CommitLog {
    /// The other projects this one changed, where it did not change the project: [`whose`].
    pub fn whose(&self) -> Option<String> {
        let items = self.changed.iter().map(|c| c.item.project.as_deref());
        whose(self.project.as_deref(), !self.model.is_empty(), items)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::whose;
    use crate::api::history::{LogArgs, log};
    use crate::api::{Access, Workspace};
    use crate::vcs::testing::{git, has_git};

    fn model(id: &str, more: &str) -> String {
        format!("id: {id}\nvcs: git\n{more}items:\n  - name: req\n")
    }

    fn item(n: usize, text: &str) -> String {
        format!(
            "```xml tyr\n<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"req\">\n```\n\n{text}\n\n```xml tyr\n</tyr-item>\n```\n"
        )
    }

    fn write(top: &Path, files: &[(&str, String)]) {
        for (f, text) in files {
            let p = top.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }

    fn commit(top: &Path, subject: &str, files: &[(&str, String)]) {
        write(top, files);
        git(top, &["add", "-A"]);
        git(top, &["commit", "-q", "-m", subject]);
    }

    /// The commits offered, and those of the whole log with whom they name.
    fn read(root: &Path) -> (Vec<String>, Vec<String>) {
        let ws = Workspace::open(root, Access::ReadOnly).unwrap();
        let of = |own: bool| {
            let args = LogArgs {
                limit: Some(100),
                own,
                ..Default::default()
            };
            log(&ws, &args).unwrap().commits
        };
        let offered = of(true);
        assert!(offered.iter().all(|c| c.whose().is_none()));
        assert!(
            (offered.iter().flat_map(|c| &c.changed)).all(|c| c.item.project.is_none()),
            "only this project's items are counted"
        );
        let all = of(false).into_iter().map(|c| match c.whose() {
            Some(p) => format!("{} [{p}]", c.commit.summary),
            None => c.commit.summary,
        });
        (
            offered.into_iter().map(|c| c.commit.summary).collect(),
            all.collect(),
        )
    }

    /// <tyr-item id="1e889ce1-1621-4161-a173-59b8fda00459" type="unittest">
    /// The commits offered as versions of a project in a subfolder are those that changed its
    /// items or its model: one of a renamed file, one that changed another project too, and a
    /// merge that differs from both sides are there, one that changed only another project of
    /// the same repository, or of a repository of its own, is not. In the log such a commit
    /// names that project, and no other commit names one; a definition the model takes from
    /// another project is this project's change too.
    /// <tyr-link type="verifies" target="9e13d790-2e51-4f75-8e2c-0f75b366b139"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_commit_is_offered_where_it_changed_the_project() {
        if !has_git() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let top = &tmp.path().join("shared");
        let other = &tmp.path().join("own");
        std::fs::create_dir_all(top).unwrap();
        std::fs::create_dir_all(other).unwrap();
        git(top, &["init", "-q", "-b", "main"]);
        git(other, &["init", "-q"]);
        let p = "externals:\n  - {id: t/b, path: ../b, uses: {field_types: [level]}}\n  - {id: t/c, path: ../../own}\n";
        let b = |v: &str| {
            let types = format!("field_types:\n  - {{name: level, type: enum, values: [{v}]}}\n");
            model("t/b", &types)
        };
        let first = [
            ("a/tyr-model.yaml", model("t/a", p)),
            ("a/r.md", item(1, "One.")),
            ("a/s.md", item(2, "Two.")),
            ("b/tyr-model.yaml", b("low")),
            ("b/r.md", item(3, "Three.")),
        ];
        commit(top, "First", &first);
        commit(
            other,
            "Theirs",
            &[
                ("tyr-model.yaml", model("t/c", "")),
                ("r.md", item(4, "Four.")),
            ],
        );
        commit(top, "Own", &[("a/r.md", item(1, "One more."))]);
        commit(top, "Only b", &[("b/r.md", item(3, "Three more."))]);
        commit(
            top,
            "Both",
            &[
                ("a/r.md", item(1, "One again.")),
                ("b/r.md", item(3, "Three again.")),
            ],
        );
        git(top, &["mv", "a/s.md", "a/t.md"]);
        commit(top, "Renamed", &[]);
        commit(top, "Taken", &[("b/tyr-model.yaml", b("low, high"))]);
        commit(top, "Readme", &[("README.md", "Text.\n".into())]);
        git(top, &["switch", "-q", "-c", "side"]);
        commit(top, "Side", &[("a/r.md", item(1, "One of the side."))]);
        git(top, &["switch", "-q", "main"]);
        commit(top, "Main", &[("a/r.md", item(1, "One of main."))]);
        git(top, &["merge", "-q", "--no-commit", "-s", "ours", "side"]);
        commit(top, "Merge", &[("a/r.md", item(1, "One of both."))]);

        let (offered, all) = read(&top.join("a"));
        let sorted = |mut l: Vec<String>| {
            l.sort();
            l
        };
        assert_eq!(offered[0], "Merge");
        let own = [
            "Both", "First", "Main", "Merge", "Own", "Renamed", "Side", "Taken",
        ];
        assert_eq!(sorted(offered), own);
        assert_eq!(
            sorted(all),
            [
                "Both",
                "First",
                "Main",
                "Merge",
                "Only b [t/b]",
                "Own",
                "Renamed",
                "Side",
                "Taken",
                "Theirs [t/c]"
            ]
        );
        // One project alone names none, in a repository of its own at the root.
        let (offered, all) = read(other);
        assert_eq!(
            (offered, all),
            (vec!["Theirs".into()], vec!["Theirs".into()])
        );
    }

    /// <tyr-item id="395bcd63-3456-4401-a1e5-ba55c1401c5a" type="unittest">
    /// The commits offered as versions take as many programs of git however many projects in
    /// repositories of their own the model lists, and are found below any number of their
    /// commits.
    /// <tyr-link type="verifies" target="9e13d790-2e51-4f75-8e2c-0f75b366b139"></tyr-link>
    /// </tyr-item>
    #[test]
    fn other_projects_cost_the_offered_commits_nothing() {
        if !has_git() {
            return;
        }
        let runs = |n: usize| {
            let tmp = tempfile::tempdir().unwrap();
            let own = &tmp.path().join("p");
            let listed: String = (0..n)
                .map(|k| format!("  - {{id: t/c{k}, path: ../c{k}}}\n"))
                .collect();
            std::fs::create_dir_all(own).unwrap();
            git(own, &["init", "-q"]);
            let first = [
                (
                    "tyr-model.yaml",
                    model("t/p", &format!("externals:\n{listed}")),
                ),
                ("r.md", item(1, "One.")),
            ];
            commit(own, "Own", &first);
            for k in 0..n {
                let c = &tmp.path().join(format!("c{k}"));
                std::fs::create_dir_all(c).unwrap();
                git(c, &["init", "-q"]);
                let id = format!("t/c{k}");
                let first = [
                    ("tyr-model.yaml", model(&id, "")),
                    ("r.md", item(k + 2, "C.")),
                ];
                commit(c, "Theirs", &first);
            }
            let ws = Workspace::open(own, Access::ReadOnly).unwrap();
            let _ = crate::vcs::take_runs();
            let args = LogArgs {
                limit: Some(1),
                own: true,
                ..Default::default()
            };
            let r = log(&ws, &args).unwrap();
            assert_eq!(r.commits[0].commit.summary, "Own");
            crate::vcs::take_runs().len()
        };
        assert_eq!(runs(2), runs(22));
    }

    /// <tyr-item id="bf607a99-9514-49be-9868-34dbbbaa365e" type="unittest">
    /// A commit names the projects it changed only where this one is not among them, by its
    /// items or its model; at most two, then how many more.
    /// <tyr-link type="verifies" target="8c828fcf-2e3f-45c9-a006-1f2bf8e7cc82"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_commit_names_other_projects_alone() {
        let of = |there, model, items: &[Option<&str>]| whose(there, model, items.iter().copied());
        assert_eq!(of(None, false, &[None]), None);
        assert_eq!(of(None, true, &[]), None);
        assert_eq!(of(None, true, &[Some("t/b")]), None);
        assert_eq!(of(None, false, &[Some("t/b"), None]), None);
        let one = |s: &str| Some(s.to_string());
        assert_eq!(of(None, false, &[Some("t/b"), Some("t/b")]), one("t/b"));
        assert_eq!(of(Some("t/c"), true, &[]), one("t/c"));
        assert_eq!(
            of(Some("t/c"), false, &[Some("t/c"), Some("t/d")]),
            one("t/c, t/d")
        );
        let four = [Some("t/a"), Some("t/b"), Some("t/c"), Some("t/d")];
        assert_eq!(of(None, false, &four), one("t/a, t/b and 2 more"));
    }
}
