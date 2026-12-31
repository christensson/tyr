//! What the tests of the command line, of MCP and of the web server share: copies of the
//! examples and tyr run on them.

#![allow(dead_code)]

#[path = "../../../tyr-core/tests/common/contradicting.rs"]
pub mod contradicting;

use std::path::{Path, PathBuf};
use std::process::Output;

pub const EXE: &str = env!("CARGO_BIN_EXE_tyr");

/// A temporary copy of the examples: `examples/brake`, with the project it links into,
/// `examples/brake-customer-reqs`, beside it as in the repository.
pub struct Example {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    root: PathBuf,
}

impl Example {
    /// The root of the copy of `examples/brake`.
    pub fn path(&self) -> &Path {
        &self.root
    }
    /// The directory holding both projects.
    pub fn top(&self) -> &Path {
        &self.top
    }
}

/// `p` with symlinks and short names resolved, as the operating system reports a working
/// directory: macOS's temporary directory is under the symlink `/var` (`/private/var`),
/// and Windows' may be a short `RUNNER~1` name. Without the `\\?\` prefix that
/// `canonicalize` gives on Windows, which a working directory does not have.
pub fn real_path(p: &Path) -> PathBuf {
    let c = p.canonicalize().unwrap();
    match c.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.starts_with("UNC") => PathBuf::from(s),
        _ => c,
    }
}

pub fn example() -> Example {
    let tmp = tempfile::tempdir().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["brake", "brake-customer-reqs"] {
        copy_dir(&examples.join(name), &tmp.path().join(name));
    }
    let top = real_path(tmp.path());
    let root = top.join("brake");
    // The copy is in no repository: without version control, unless a test sets it up.
    let model = root.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    assert!(
        text.contains("\nvcs: git\n"),
        "the example no longer sets vcs: git"
    );
    std::fs::write(&model, text.replace("\nvcs: git\n", "\n")).unwrap();
    Example {
        _tmp: tmp,
        top,
        root,
    }
}

/// A temporary copy of the examples `names`, side by side as in the repository; its
/// `path()` is the first of them.
pub fn examples(names: &[&str]) -> Example {
    let tmp = tempfile::tempdir().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in names {
        copy_dir(&examples.join(name), &tmp.path().join(name));
    }
    let top = real_path(tmp.path());
    let root = top.join(names[0]);
    Example {
        _tmp: tmp,
        top,
        root,
    }
}

/// The brake example without review: no `review: true` or `suspect: false` in its model,
/// and no `reviewed` attribute on its links, as every project is before it opts in.
pub fn example_without_review() -> Example {
    let e = example();
    let model = e.path().join("tyr-model.yaml");
    let m: String = std::fs::read_to_string(&model)
        .unwrap()
        .lines()
        .filter(|l| l.trim_start() != "review: true" && !l.contains("review: true  "))
        .map(|l| match l.find(", suspect: false}") {
            Some(i) => format!("{}}}\n", &l[..i]),
            None => format!("{l}\n"),
        })
        .collect();
    std::fs::write(&model, m).unwrap();
    for f in [
        "requirements/system/brake.md",
        "requirements/software/brake-sw.md",
        "src/lib.rs",
        "tests/test_latency.cpp",
        "tests/test_light.py",
    ] {
        let p = e.path().join(f);
        let mut t = std::fs::read_to_string(&p).unwrap();
        while let Some(i) = t.find(" reviewed=\"") {
            let end = i + " reviewed=\"".len();
            let close = end + t[end..].find('"').unwrap() + 1;
            t.replace_range(i..close, "");
        }
        std::fs::write(&p, t).unwrap();
    }
    e
}

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            // Not `fs::copy`, which keeps the time on Windows: over a committed file of the same
            // size git would see no change.
            std::fs::write(t, std::fs::read(e.path()).unwrap()).unwrap();
        }
    }
}

pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Run {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.stdout))
    }
}

/// The state directory every tyr a test starts uses (pinned items): under the build's
/// target directory, never the user's own.
pub fn state_dir() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("tyr-state")
}

pub fn tyr(dir: &Path, args: &[&str]) -> Run {
    tyr_env(dir, args, &[])
}

/// Run tyr with extra environment variables. The user's own configuration and project
/// locations are kept out: `TYR_CONFIG` points into `dir` unless given.
pub fn tyr_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Run {
    let out: Output = tyr_core::vcs::command_outside_repository(EXE)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("COMPLETE")
        .env_remove("TYR_PROJECTS")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .env("TYR_STATE_DIR", state_dir())
        .envs(env.iter().copied())
        .output()
        .unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Run tyr with `input` on its standard input.
pub fn tyr_stdin(dir: &Path, args: &[&str], input: &str) -> Run {
    use std::io::Write;
    let mut child = tyr_core::vcs::command_outside_repository(EXE)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("COMPLETE")
        .env_remove("TYR_PROJECTS")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .env("TYR_STATE_DIR", state_dir())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Ask for completions the way the bash script does. `words` are the words on the command
/// line; the last one is completed.
pub fn complete(dir: &Path, words: &[&str]) -> Vec<String> {
    let out = tyr_core::vcs::command_outside_repository(EXE)
        .arg("--")
        .args(words)
        .current_dir(dir)
        .env("COMPLETE", "bash")
        .env("TYR_STATE_DIR", state_dir())
        .env("_CLAP_IFS", "\n")
        .env("_CLAP_COMPLETE_INDEX", (words.len() - 1).to_string())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

pub fn path(dir: &Path, rel: &str) -> PathBuf {
    dir.join(rel)
}

/// Leave the record of a write to the project at `root` that was cut off, as a killed tyr
/// leaves it: of `files`, each with whether it was written.
#[allow(dead_code)]
pub fn cut_off(root: &Path, files: &[(&str, bool)]) {
    let place = tyr_core::lock::cut_off::note_of(root).unwrap();
    let mut text =
        String::from("{\"write\":1,\"pid\":1,\"what\":\"tyr set SW-BRK-2 key=SW-BRK-9\"}\n");
    for (f, written) in files {
        let now = tyr_core::model::sha256_hex(&std::fs::read(root.join(f)).unwrap());
        let (this, other) = (&now[..24], "0".repeat(24));
        let (was, now) = match written {
            true => (other.as_str(), this),
            false => (this, other.as_str()),
        };
        text += &format!("{{\"path\":\"{f}\",\"was\":\"{was}\",\"now\":\"{now}\"}}\n");
    }
    std::fs::create_dir_all(state_dir()).unwrap();
    std::fs::write(state_dir().join(place.file_name().unwrap()), text).unwrap();
}

/// A project of one item in `p`, `R-1`, whose last commit is a merge that dropped what the
/// other branch changed; `git` runs git there. Nothing is committed where that fails.
pub fn merge_that_drops(p: &Path, git: &dyn Fn(&[&str]) -> bool) {
    let model = concat!(
        "vcs: git\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let write = |text: &str| {
        let item = format!(
            "<tyr-item id=\"5c41d0a7-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\n{text}\n</tyr-item>\n"
        );
        std::fs::write(p.join("a.md"), item).unwrap();
    };
    write("It opens.");
    if !git(&["init", "-q", "-b", "main"]) {
        return;
    }
    let sure = |args: &[&str]| assert!(git(args), "git {args:?}");
    sure(&["add", "-A"]);
    sure(&["commit", "-q", "-m", "First"]);
    sure(&["switch", "-q", "-c", "side"]);
    write("It opens at once.");
    sure(&["commit", "-q", "-a", "-m", "Side"]);
    sure(&["switch", "-q", "main"]);
    sure(&["commit", "-q", "--allow-empty", "-m", "Main"]);
    sure(&["merge", "-q", "-s", "ours", "-m", "Merge", "side"]);
}

/// A project `home` and its external `acme/lib` below `top`, each with two requirements and
/// two tests of its own whose links wait for a review, both tests linked to the first
/// requirement and one to the second.
pub fn waiting_links(top: &Path) -> PathBuf {
    let item = |n: usize, ty: &str, key: &str, to: &[usize]| {
        let link = |t: &usize| {
            format!(
                "<tyr-link type=\"verifies\" target=\"{t:08x}-1111-4111-8111-111111111111\"/>\n"
            )
        };
        let links: String = to.iter().map(link).collect();
        format!(
            "<tyr-item id=\"{n:08x}-1111-4111-8111-111111111111\" type=\"{ty}\" key=\"{key}\">\n\nThe text of {key}.\n\n{links}\n</tyr-item>\n\n"
        )
    };
    for (dir, id, externals, first) in [
        (
            "home",
            "home",
            "externals:\n  - {id: acme/lib, path: ../lib}\n",
            1,
        ),
        ("lib", "acme/lib", "", 11),
    ] {
        let p = top.join(dir);
        std::fs::create_dir_all(p.join("tests")).unwrap();
        let model = format!(
            "id: {id}\n{externals}files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n    fields: [{{name: key, type: string, unique: true}}]\n  - name: test\n    fields: [{{name: key, type: string, unique: true}}]\nlinks:\n  - {{name: verifies, from: test, to: req, review: true}}\n"
        );
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let reqs = item(first, "req", "R-1", &[]) + &item(first + 1, "req", "R-2", &[]);
        std::fs::write(p.join("reqs.md"), reqs).unwrap();
        let tests = item(first + 2, "test", "T-1", &[first, first + 1])
            + &item(first + 3, "test", "T-2", &[first]);
        std::fs::write(p.join("tests/t.md"), tests).unwrap();
    }
    top.join("home")
}

/// Over MCP (`call`: a tool with its arguments) links are reviewed only where the call names
/// them, in [`waiting_links`] and, by `project`, in its external; what is refused writes nothing.
pub fn reviews_only_named_links(
    top: &Path,
    mut call: impl FnMut(&str, serde_json::Value) -> serde_json::Value,
) {
    use serde_json::json;
    let text = |dir: &str| std::fs::read_to_string(top.join(dir).join("tests/t.md")).unwrap();
    for (dir, project) in [("home", None), ("lib", Some("acme/lib"))] {
        let was = text(dir);
        let mut ask = |mut args: serde_json::Value| {
            if let Some(p) = project {
                args["project"] = json!(p);
            }
            call("tyr_review", args)
        };
        for args in [
            json!({"items": ["."]}),
            json!({"items": "."}),
            json!({"items": ["tests"]}),
            json!({"items": ["tests/t.md"]}),
            json!({"items": ["./tests/../tests/t.md"]}),
            json!({"items": ["tests/*.md"]}),
            json!({"items": ["{tests,reqs.md}"]}),
            json!({"items": ["T-1", "tests"]}),
            json!({"items": ["."], "to": "R-1"}),
            json!({"items": ["."], "link": "verifies"}),
            json!({"items": ["."], "by_assistant": false}),
            json!({"items": ["T-1"], "query": "true"}),
            json!({"items": ["."], "query": "type == \"test\""}),
            json!({"items": ["T-1", "T-2"]}),
            json!({"items": ["R-1", "R-2", "T-1", "T-2"]}),
        ] {
            let r = ask(args.clone());
            let e = &r["structuredContent"]["error"];
            assert_eq!(e["kind"], "not-allowed", "{args}: {r}");
            let m = e["message"].as_str().unwrap();
            for part in [
                "`tyr_review (list: true)`",
                "`tyr_review (ITEM, to: TARGET)`",
                "`group`",
                "in a terminal (`tyr review .`)",
            ] {
                assert!(m.contains(part), "{args}: {m}");
            }
            assert_eq!(text(dir), was, "{args}");
        }
        // A list of the same is only read.
        let r = ask(json!({"items": ["."], "list": true}));
        let links = r["structuredContent"]["links"].as_array().unwrap();
        assert_eq!(links.len(), 3, "{r}");
        for (args, reviewed) in [
            (json!({"items": ["T-1"], "to": "R-2"}), 1),
            (json!({"items": ["T-1", "T-2"], "to": "R-1"}), 3),
        ] {
            let r = ask(args.clone());
            assert_ne!(r["isError"], true, "{args}: {r}");
            assert_eq!(text(dir).matches("reviewed=").count(), reviewed, "{args}");
        }
        std::fs::write(top.join(dir).join("tests/t.md"), &was).unwrap();
        let r = ask(json!({"items": ["T-1", "T-1"]}));
        assert_ne!(r["isError"], true, "{r}");
        assert_eq!(text(dir).matches("reviewed=").count(), 2);
    }
}

/// A call that writes for every operation that does, on [`example`]: what a read-only server
/// must refuse. A test holds it to the tools a writing server offers.
pub fn writes() -> Vec<(&'static str, serde_json::Value)> {
    use serde_json::json;
    vec![
        ("init", json!({"index": "requirements"})),
        (
            "create",
            json!({"type": "note", "file": "x.md", "title": "New", "text": "A note."}),
        ),
        ("set", json!({"item": "SW-BRK-1", "title": "Other"})),
        ("obsolete", json!({"item": "SW-BRK-3"})),
        ("move", json!({"items": ["SW-BRK-4"], "after": "SW-BRK-1"})),
        ("delete", json!({"items": ["SW-BRK-3"], "force": true})),
        ("link", json!({"from": "SW-BRK-3", "to": "SYS-BRK-1"})),
        ("unlink", json!({"from": "SW-BRK-1", "to": "SYS-BRK-1"})),
        (
            "ref",
            json!({"from": "SW-BRK-1", "to": ["SW-BRK-2"], "list": true}),
        ),
        ("review", json!({"items": ["SW-BRK-1"], "to": "SYS-BRK-1"})),
        ("assign_ids", json!({})),
        (
            "edit_doc",
            json!({"file": "requirements/overview.md", "replace": "Brake controller", "with": "X"}),
        ),
        (
            "edit_model",
            json!({"replace": "name: Brake controller", "with": "name: X"}),
        ),
    ]
}

/// Every file under `dir` with its bytes.
pub fn files_under(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for p in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        match p.is_dir() {
            true => out.extend(files_under(&p)),
            false => {
                let bytes = std::fs::read(&p).unwrap();
                out.insert(p, bytes);
            }
        }
    }
    out
}
