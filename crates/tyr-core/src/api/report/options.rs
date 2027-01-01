//! The options a report was made with, for its manifest: two reports of one commit that differ
//! say so themselves.

use std::path::{Component, Path};

use super::{DIFF_LIMIT, DiffMarks, ReportArgs};
use crate::api::events::{as_given, glob_dir, plain, shown, slashed};
use crate::api::{Workspace, command_word as word, flag_word, operands};
use crate::shell::Word;

/// The options of `args` that change what a report for `ws` says, as on the command line. No
/// path of the machine is among them.
pub(super) fn given(ws: &Workspace, args: &ReportArgs) -> Vec<String> {
    let args = ReportArgs {
        paths: Vec::new(), // The manifest's `scope`.
        // A baseline of a version is that of a checkout of it, which has no such option: the
        // manifest names the commit.
        head: args.head.clone().filter(|_| args.base.is_some()),
        events: (args.events.iter().map(|e| e.trim()))
            .filter(|e| !e.is_empty())
            .map(|e| file(ws, e))
            .collect(),
        ..args.clone()
    };
    (args.options(ws.locations.skip).into_iter())
        .map(
            |(name, value)| match option(name, value.as_deref()).text() {
                Some(option) => option.to_string(),
                // A record of what was asked: the value on one line, with its line breaks as `\n`.
                None => format!("--{name} {:?}", value.unwrap_or_default()),
            },
        )
        .collect()
}

/// An option as on the command line.
fn option(name: &str, value: Option<&str>) -> Word {
    match value {
        // Else it would be read as the next flag.
        Some(v) if v.starts_with('-') => flag_word(&format!("--{name}"), v),
        Some(v) => crate::words!("--{name} {}", word(v)),
        None => Word::plain(format!("--{name}")),
    }
}

impl ReportArgs {
    /// The command that writes this report into the file `out`, whose ending says its form. `global`:
    /// the options of every command, each name with its value (`--project`, `lib`); `skip`: as a
    /// tyr started with `--no-externals`. The files of a run stand in it as they are given here, so
    /// it is for the directory they are relative to.
    pub fn command(&self, global: &[(&str, &str)], skip: bool, out: &str) -> Word {
        let typed = |path: &str| shown(Path::new(path));
        let mut all = vec![Word::plain("tyr")];
        all.extend(
            global
                .iter()
                .map(|(name, value)| crate::words!("{name} {}", word(&typed(value)))),
        );
        all.push(Word::plain("report"));
        // With `/` on Windows too, as the manifest has them.
        let args = ReportArgs {
            events: self.events.iter().map(|e| typed(e)).collect(),
            ..self.clone()
        };
        let options = args.options(skip);
        all.extend(options.iter().map(|(name, v)| option(name, v.as_deref())));
        all.push(crate::words!("--out {}", word(&typed(out))));
        let paths: Vec<Word> = self.paths.iter().map(|p| word(p)).collect();
        if !paths.is_empty() {
            all.push(operands(&paths));
        }
        Word::all(&all)
    }

    /// Every option but the paths that is not at its default, by its name, with its value if it
    /// takes one; `skip`: without the external projects.
    fn options(&self, skip: bool) -> Vec<(&'static str, Option<String>)> {
        // Every field: a new one is not forgotten here.
        let ReportArgs {
            paths: _,
            since,
            base,
            head,
            strict,
            summary,
            limit,
            sections,
            fields,
            diff_marks,
            diff_limit,
            events,
            group_by,
        } = self;
        let mut out = Vec::new();
        let mut flag = |name: &'static str, value: Option<String>| out.push((name, value));
        if skip {
            flag("no-externals", None);
        }
        for (name, rev) in [("since", since), ("base", base), ("head", head)] {
            if let Some(rev) = rev {
                flag(name, Some(rev.clone()));
            }
        }
        for (name, on) in [("strict", strict), ("summary", summary)] {
            if *on {
                flag(name, None);
            }
        }
        if let Some(n) = limit {
            flag("limit", Some(n.to_string()));
        }
        for s in sections {
            flag("section", Some(s.name().to_string()));
        }
        for f in fields {
            flag("field", Some(f.clone()));
        }
        match diff_marks {
            DiffMarks::Html => {}
            DiffMarks::Markdown => flag("diff-marks", Some("markdown".to_string())),
        }
        if let Some(n) = diff_limit.filter(|n| *n != DIFF_LIMIT) {
            flag("diff-limit", Some(n.to_string()));
        }
        for e in events {
            flag("events", Some(e.clone()));
        }
        if !group_by.is_empty() {
            flag("group-by", Some(group_by.join(",")));
        }
        out
    }
}

/// A file or glob of a run as the manifest may name it: relative to the project's root when
/// inside it, a relative one elsewhere as given, and an absolute one elsewhere, or one that climbs
/// to the top of the disk, without its directories: they say where this machine keeps its files.
fn file(ws: &Workspace, raw: &str) -> String {
    let raw = &*plain(Path::new(raw));
    let given = as_given(raw);
    let real = |p: &Path| crate::store::canonical(p).ok();
    // What stands before a glob's first wildcard is a directory; a plain path is one or a file.
    let (dir, rest) = match glob_dir(&ws.bases(), raw) {
        Some(dir) => (dir, &raw[dir.len()..]),
        None => (raw, ""),
    };
    let inside = real(&ws.project().model.root).and_then(|root| {
        let at = ws.bases().iter().find_map(|b| real(&b.join(dir)))?;
        let rel = slashed(at.strip_prefix(&root).ok()?);
        Some(match (rel.as_str(), rest) {
            ("", "") => ".".to_string(),
            (_, "") => rel,
            ("", rest) => rest.replace('\\', "/"),
            (rel, rest) => format!("{rel}/{}", rest.replace('\\', "/")),
        })
    });
    let path = Path::new(raw);
    let up = |c: &Component| matches!(c, Component::ParentDir);
    let ups = path.components().filter(up).count();
    let names = |b: &Path| {
        let normal = |c: &Component| matches!(c, Component::Normal(_));
        b.components().filter(normal).count()
    };
    let from_top = path.is_absolute()
        || path.has_root()
        || ws.bases().iter().any(|b| ups > 0 && ups >= names(b));
    match inside {
        Some(name) => name,
        None if !from_top => given,
        None => {
            let whole = shown(path);
            let last = whole.trim_end_matches('/').rsplit('/').next();
            let name = match rest {
                "" => last.unwrap_or_default().to_string(),
                rest => rest.replace('\\', "/"),
            };
            format!("…/{name}")
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::api::Access;
    use crate::resolver::Locations;

    fn project() -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        for dir in ["p/logs", "p/sub", "elsewhere"] {
            std::fs::create_dir_all(top.join(dir)).unwrap();
        }
        let model = "files:\n  - {name: markdown}\nitems:\n  - name: req\n";
        std::fs::write(top.join("p/tyr-model.yaml"), model).unwrap();
        std::fs::write(top.join("p/logs/a b.log"), "").unwrap();
        std::fs::write(top.join("elsewhere/run.log"), "").unwrap();
        (d, top)
    }

    fn said(ws: &Workspace, args: Value) -> Vec<String> {
        given(ws, &serde_json::from_value(args).unwrap())
    }

    /// <tyr-item id="3b8b2f5e-7f0c-4a53-8c0b-5d8f7f2f61a4" type="unittest">
    /// Each option of a report that changes what it says stands in its manifest as on the
    /// command line, in one order; one given its default, and none, say nothing. Every argument
    /// of the operation is tried, so that none is left out unseen: only the paths, which are
    /// the scope, and the version of a baseline, whose commit is named, have no option there.
    /// <tyr-link type="verifies" target="f13b4e0e-d871-40a6-8a66-76b412b7835f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_option_is_said() {
        let (_d, top) = project();
        let ws = Workspace::open(&top.join("p"), Access::ReadOnly).unwrap();
        let each = [
            ("since", json!("v2.0"), "--since v2.0"),
            ("base", json!("main"), "--base main"),
            ("strict", json!(true), "--strict"),
            ("summary", json!(true), "--summary"),
            ("limit", json!(5), "--limit 5"),
            ("sections", json!(["items"]), "--section items"),
            ("fields", json!(["asil"]), "--field asil"),
            ("diff_marks", json!("markdown"), "--diff-marks markdown"),
            ("diff_limit", json!(9), "--diff-limit 9"),
            ("events", json!(["logs/*.log"]), "--events \"logs/*.log\""),
            ("group_by", json!(["asil", "rig"]), "--group-by asil,rig"),
        ];
        for (name, value, option) in &each {
            assert_eq!(said(&ws, json!({*name: value})), [*option], "{name}");
        }
        for silent in [
            json!({}),
            json!({"paths": ["logs"]}),
            json!({"head": "v1.0"}),
            json!({"diff_marks": "html", "diff_limit": 300, "strict": false}),
        ] {
            assert!(said(&ws, silent.clone()).is_empty(), "{silent}");
        }
        assert_eq!(
            said(&ws, json!({"head": "v1.0", "base": "main"})),
            ["--base main", "--head v1.0"]
        );
        let schema = serde_json::to_value(schemars::schema_for!(ReportArgs)).unwrap();
        let mut all: Vec<&str> = (schema["properties"].as_object().unwrap().keys())
            .map(String::as_str)
            .filter(|n| !["paths", "head"].contains(n))
            .collect();
        let mut tried: Vec<&str> = each.iter().map(|(n, ..)| *n).collect();
        all.sort_unstable();
        tried.sort_unstable();
        assert_eq!(all, tried);
        // Not an argument of the operation, but it changes the report.
        let skip = Locations {
            skip: true,
            ..Default::default()
        };
        let ws = Workspace::open_with(&top.join("p"), Access::ReadOnly, skip).unwrap();
        assert_eq!(
            said(&ws, json!({"strict": true})),
            ["--no-externals", "--strict"]
        );
        // One that Windows has no command for is on record all the same.
        let said = crate::shell::as_on_windows(|| said(&ws, json!({"fields": ["a\nb", "a b"]})));
        assert_eq!(said[1..], [r#"--field "a\nb""#, r#"--field "a b""#]);
    }

    /// <tyr-item id="1f6edd49-6613-47b0-8f04-49745668a7a8" type="unittest">
    /// The command of a report has each of its options, the version of a baseline, the run's files as
    /// they were given and the paths too, the options of every command, `--no-externals` and the file; words with
    /// a space or a sign of the shell's in quotes, and a value or path that begins with `-` so that it is
    /// read as no flag.
    /// <tyr-link type="verifies" target="2debd554-a239-40d1-ab60-4db02a674e15"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_command_has_every_option() {
        let command = |args: Value, global: &[(&str, &str)], skip| {
            let args: ReportArgs = serde_json::from_value(args).unwrap();
            args.command(global, skip, "r.md")
        };
        assert_eq!(command(json!({}), &[], false), "tyr report --out r.md");
        assert_eq!(
            command(
                json!({
                    "head": "v1.0", "since": "HEAD^", "strict": true, "summary": true, "limit": 5,
                    "sections": ["items"], "fields": ["asil"], "diff_marks": "markdown",
                    "diff_limit": 9, "events": ["/logs/*.xml", "it's å.log", "-x.log"],
                    "group_by": ["asil", "rig"], "paths": ["reqs", "-a b"],
                }),
                &[("-C", "a b"), ("--project", "lib")],
                true
            ),
            concat!(
                "tyr -C \"a b\" --project lib report --no-externals --since \"HEAD^\" --head v1.0 ",
                "--strict --summary --limit 5 --section items --field asil --diff-marks markdown ",
                "--diff-limit 9 --events \"/logs/*.xml\" --events \"it's å.log\" ",
                "--events=-x.log --group-by asil,rig --out r.md -- reqs \"-a b\""
            )
        );
        assert_eq!(
            command(json!({"base": "main", "head": "$x"}), &[], false),
            crate::shell::command_here("tyr report --base main --head '$x' --out r.md")
        );
    }

    /// <tyr-item id="c6f2d0b9-1a4e-4c7d-9f35-0e8a7b61d2c3" type="unittest">
    /// The files of a run are named in the options the same from every directory of the project
    /// and by their whole path, relative to its root; elsewhere a relative path is as given,
    /// and of an absolute one, or one that climbs to the top of the disk, no directory is shown.
    /// <tyr-link type="verifies" target="f13b4e0e-d871-40a6-8a66-76b412b7835f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_path_of_the_machine_is_said() {
        let (_d, top) = project();
        let root = Workspace::open(&top.join("p"), Access::ReadOnly).unwrap();
        let below = Workspace::open(&top.join("p/sub"), Access::ReadOnly).unwrap();
        let whole = |p: &str| top.join(p).to_string_lossy().into_owned();
        let one = |ws: &Workspace, raw: &str| said(ws, json!({"events": [raw]})).concat();
        for (ws, raw) in [
            (&root, "logs/a b.log".to_string()),
            (&root, "./logs/a b.log".to_string()),
            (&below, "../logs/a b.log".to_string()),
            (&below, whole("p/logs/a b.log")),
        ] {
            assert_eq!(one(ws, &raw), "--events \"logs/a b.log\"", "{raw}");
        }
        for (ws, raw) in [
            (&root, "logs/*.log".to_string()),
            (&below, "../logs/*.log".to_string()),
            (&below, whole("p/logs/*.log")),
        ] {
            assert_eq!(one(ws, &raw), "--events \"logs/*.log\"", "{raw}");
        }
        assert_eq!(one(&root, "*.log"), "--events \"*.log\"");
        assert_eq!(
            one(&root, "../elsewhere/run.log"),
            "--events ../elsewhere/run.log"
        );
        assert_eq!(
            one(&root, &whole("elsewhere/run.log")),
            "--events \"…/run.log\""
        );
        assert_eq!(
            one(&root, &whole("elsewhere/*.log")),
            "--events \"…/*.log\""
        );
        assert_eq!(
            one(&root, &whole("gone/x/*/r.log")),
            "--events \"…/*/r.log\""
        );
        let climbs = "../".repeat(top.components().count() + 3);
        let climbs = one(&root, &format!("{climbs}srv/keep/r.log"));
        assert_eq!(climbs, "--events \"…/r.log\"");
        // A blank one names no file.
        assert_eq!(one(&root, " "), "");
    }
}
