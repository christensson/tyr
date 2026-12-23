//! The history of definitions a model takes from other projects (ADR 0048).

use std::path::PathBuf;

use super::history::git_at;
use super::*;

/// The verdicts of project `t/p` as it starts, and with one more.
const TWO: &str = "passed, failed";
const THREE: &str = "passed, failed, error";
/// The line of `tyr diff` and `tyr log` for the change from [`TWO`] to [`THREE`].
const CHANGED: &str =
    r#"field_types[verdict] (from t/p).values: ["passed","failed"] → ["passed","failed","error"]"#;

/// The model of `t/p`: a field type `verdict` with these values, and one nobody takes.
fn platform(values: &str, colours: &str) -> String {
    format!(
        "id: t/p\nitems:\n  - name: req\nfield_types:\n  - {{name: verdict, type: enum, values: [{values}]}}\n  - {{name: colour, type: enum, values: [{colours}]}}\n"
    )
}

/// The model of `t/a`, taking `verdict` from `t/p` in `../p`, with `more` after it.
fn taker(more: &str) -> String {
    format!(
        "id: t/a\nvcs: git\nexternals:\n  - {{id: t/p, path: ../p, uses: {{field_types: [verdict]}}}}\nitems:\n  - name: req\n    fields:\n      - {{name: v, type: verdict}}\n{more}"
    )
}

/// Directories under git, each commit a minute after the one before, whatever the
/// repository.
struct Repos {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    minute: std::cell::Cell<u32>,
}

impl Repos {
    /// `t/p` and `t/a` side by side, each directory of `repositories` (`""`: the one that
    /// holds both) a repository with a first commit; `None` without git.
    fn new(repositories: &[&str]) -> Option<Repos> {
        let tmp = tempfile::tempdir().unwrap();
        let top = common::real_path(tmp.path());
        let r = Repos {
            _tmp: tmp,
            top,
            minute: Default::default(),
        };
        r.write("p/tyr-model.yaml", &platform(TWO, "red"));
        r.write("a/tyr-model.yaml", &taker(""));
        for dir in repositories {
            if !git(&r.top.join(dir), &["init", "-q"]) {
                eprintln!("git is not installed: skipped");
                return None;
            }
            r.commit(dir, "base");
        }
        Some(r)
    }

    fn write(&self, file: &str, text: &str) {
        write_file(&self.top, file, text);
    }

    /// Commit everything in the repository at `dir`; the commit's id.
    fn commit(&self, dir: &str, message: &str) -> String {
        let n = self.minute.replace(self.minute.get() + 1);
        let date = format!("2026-02-01T{:02}:{:02}:00+00:00", 8 + n / 60, n % 60);
        let dir = self.top.join(dir);
        assert!(git(&dir, &["add", "-A"]));
        assert!(
            git_at(&dir, &date, &["commit", "-qm", message]),
            "{message}"
        );
        self.id(dir.to_str().unwrap(), "HEAD")
    }

    /// The id of revision `rev` in the repository at `dir`.
    fn id(&self, dir: &str, rev: &str) -> String {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["rev-parse", rev])
            .current_dir(self.top.join(dir))
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    }

    /// Run tyr in `t/a`: its output, which must be a success.
    fn tyr(&self, args: &[&str]) -> String {
        let r = tyr(&self.top.join("a"), args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.extend(["--format", "json"]);
        serde_json::from_str(&self.tyr(&all)).unwrap()
    }
}

/// The strings of a JSON list; none when it is absent.
fn strings(v: &Value) -> Vec<&str> {
    (v.as_array().into_iter().flatten())
        .map(|x| x.as_str().unwrap())
        .collect()
}

/// <tyr-item id="05be588e-ae39-4f20-809d-c3c7189b8896" type="integrationtest">
/// `diff -c` of a commit lists the change of a definition the model takes from a project
/// in the same repository, made in that project's directory alone or with the model's
/// file, as `diff --base --head` of the commit does; the first commit, which has nothing
/// before it, and a merge compare too, and a commit before which the other project was
/// missing says that the definitions are not compared.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn diff_of_a_commit_shows_taken_definitions() {
    let Some(r) = Repos::new(&[""]) else { return };
    let first = r.id("", "HEAD");
    r.write("p/tyr-model.yaml", &platform(THREE, "red"));
    let only_theirs = r.commit("", "error");
    r.write("p/tyr-model.yaml", &platform(TWO, "red"));
    r.write("a/tyr-model.yaml", &taker("name: A\n"));
    let both = r.commit("", "both");
    let model = |c: &str| {
        let v = r.json(&["diff", "-c", c]);
        assert!(v.get("notes").is_none(), "{v}");
        strings(&v["model"]).join("\n")
    };
    assert_eq!(model(&only_theirs), CHANGED);
    assert_eq!(
        model(&both),
        concat!(
            "name: (none) → A\n",
            r#"field_types[verdict] (from t/p).values: ["passed","failed","error"] → ["passed","failed"]"#
        )
    );
    for c in [&only_theirs, &both] {
        let v = r.json(&["diff", "--base", &format!("{c}^"), "--head", c]);
        assert_eq!(strings(&v["model"]).join("\n"), model(c));
    }
    assert_eq!(
        model(&first),
        "the model file was added\nfield_types[verdict] (from t/p): taken"
    );

    // A merge is compared with the line it was merged into.
    assert!(git(&r.top, &["checkout", "-q", "-b", "side"]));
    r.write("p/tyr-model.yaml", &platform(THREE, "red"));
    r.commit("", "side");
    assert!(git(&r.top, &["checkout", "-q", "-"]));
    r.write("a/notes.txt", "x\n");
    r.commit("", "main");
    assert!(git(
        &r.top,
        &["merge", "-q", "--no-ff", "-m", "Merge", "side"]
    ));
    assert_eq!(model("HEAD"), CHANGED);

    // `t/p` moved in a commit: it is not where it is now before that.
    assert!(git(&r.top, &["mv", "p", "q"]));
    r.write(
        "a/tyr-model.yaml",
        &taker("name: A\n").replace("../p", "../q"),
    );
    let moved = r.commit("", "move");
    let v = r.json(&["diff", "-c", &moved]);
    let lines = strings(&v["model"]);
    assert!(
        matches!(lines[..], [l] if l.starts_with("externals: ")),
        "{lines:?}"
    );
    let notes = strings(&v["notes"]);
    assert_eq!(notes.len(), 1, "{v}");
    let before = format!("the commit before {}", &moved[..8]);
    assert!(
        notes[0].starts_with(&format!(
            "the definitions the model takes are not compared: its model at {before} does not load: "
        )),
        "{notes:?}"
    );
    assert!(!notes[0].contains(&moved), "{notes:?}");
}
