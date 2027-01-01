//! A report saved in the browser is the file that the command shown beside it writes.

use super::*;

/// `tyr webui ARGS` started in `dir`: its port and bearer.
fn served(dir: &Path, runtime: &Path, args: &[&str]) -> (Running, u16, String) {
    let all = [args, &["--no-open", "--port", "0"]].concat();
    let s = start(dir, runtime, &all, 1);
    let port = port_of(&s.lines[0]);
    let bearer = web_bearer(runtime);
    (s, port, bearer)
}

/// Runs `command`, which begins with `tyr`, in `dir` as a shell would.
fn run_command(dir: &Path, runtime: &Path, command: &str) {
    let mut shell = match cfg!(unix) {
        true => {
            let mut sh = tyr_core::vcs::command_outside_repository("sh");
            let rest = command.strip_prefix("tyr ").unwrap();
            sh.args(["-c", &format!("\"$TYR\" {rest}")]).env("TYR", EXE);
            sh
        }
        false => {
            let words = tyr_core::api::events::results::names(command).unwrap();
            let mut tyr = tyr_core::vcs::command_outside_repository(EXE);
            tyr.args(&words[1..]);
            tyr
        }
    };
    let out = shell
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .env("TYR_RUNTIME_DIR", runtime.join("tyr"))
        .env("TYR_STATE_DIR", common::state_dir())
        .env_remove("TYR_PROJECTS")
        .output()
        .unwrap();
    assert!(out.status.success(), "{command}: {out:?}");
}

/// Each report of `asks` of `project`, as a page and as Markdown: what is given is byte for byte
/// what the command shown writes in `dir`, which replaces an earlier one. The commands.
fn same(
    (port, bearer): (u16, &str),
    (dir, runtime): (&Path, &Path),
    project: &str,
    asks: &[serde_json::Value],
) -> Vec<String> {
    let path = format!(
        "/api/v1/projects/{}/ops/save_report",
        project.replace('/', "%2F")
    );
    let headers = [
        ("Authorization", bearer),
        ("Content-Type", "application/json"),
    ];
    let mut commands = Vec::new();
    for ask in asks {
        for form in ["html", "markdown"] {
            let mut ask = ask.clone();
            ask["form"] = form.into();
            let (status, answer) = http(port, "POST", &path, &headers, &ask.to_string());
            assert_eq!(status, 200, "{ask}: {answer}");
            let made = body(&answer)["result"].clone();
            let (name, text) = (
                made["name"].as_str().unwrap(),
                made["text"].as_str().unwrap(),
            );
            let command = made["command"].as_str().unwrap().to_string();
            let file = dir.join(name);
            // Another report stands there, as an earlier one: the command replaces it, and a
            // command that writes elsewhere leaves it.
            let strict = ask["strict"] == true;
            ask["strict"] = (!strict).into();
            let (_, other) = http(port, "POST", &path, &headers, &ask.to_string());
            let other = body(&other)["result"]["text"].clone();
            let other = other.as_str().unwrap();
            assert!(other != text, "{command}");
            std::fs::write(&file, other).unwrap();
            run_command(dir, runtime, &command);
            let written = std::fs::read(&file).unwrap();
            assert!(written == text.as_bytes(), "{command} writes another file");
            std::fs::remove_file(&file).unwrap();
            commands.push(command);
        }
    }
    commands
}

/// <tyr-item id="ed7b4ccc-45bc-4eea-946b-28b8f4b5e49b" type="integrationtest">
/// A report for the browser is byte for byte the file that the command given beside it writes, run where
/// `tyr webui` was started: as a page and as Markdown, a baseline of the files as they are, strict and of a
/// tag, one with the files of a run that the server or the window named, a change since a tag, and one
/// of a linked project; started in a folder of the project, with `-C`, with `--project` and with
/// `--no-externals`; with a space, a quote and letters outside ASCII in the names of the project and the run.
/// <tyr-link type="verifies" target="2debd554-a239-40d1-ab60-4db02a674e15"></tyr-link>
/// <tyr-link type="verifies" target="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da"></tyr-link>
/// </tyr-item>
#[test]
fn a_report_is_what_the_command_writes() {
    use serde_json::json;
    let d = example();
    let p = d.path();
    let git = |args: &[&str]| {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(p)
            .output();
        o.is_ok_and(|o| o.status.success())
    };
    if !git(&["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let model: String = (model.lines())
        .filter(|l| !l.starts_with("name:"))
        .map(|l| format!("{l}\n"))
        .collect();
    let model = format!("name: \"Erik's bräke\"\n{model}vcs: git\n");
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let logs = p.join("test-results");
    std::fs::copy(logs.join("run.log"), logs.join("it's å run.log")).unwrap();
    assert!(git(&["init", "-q"]));
    assert!(git(&["add", "-A"]));
    assert!(git(&["commit", "-q", "-m", "First"]));
    assert!(git(&["tag", "v1"]));
    let doc = p.join("requirements").join("system").join("brake.md");
    let text = std::fs::read_to_string(&doc).unwrap();
    let text = text.replacen("### Brake on", "### Bråke 漢 on", 1);
    assert!(text.contains("漢"));
    std::fs::write(&doc, text).unwrap();

    // Started in a folder of the project, its run named from there.
    let rt = tempfile::tempdir().unwrap();
    let (s, port, bearer) = served(&logs, rt.path(), &["webui", "--events", "hil.xml"]);
    let at = (port, bearer.as_str());
    let asks = [
        json!({}),
        json!({"strict": true}),
        json!({"head": "v1"}),
        json!({"base": "v1"}),
        json!({"base": "", "strict": true}),
        json!({"run": true}),
        json!({"run": true, "files": "\"it's å*.log\" hil.xml", "head": "v1"}),
    ];
    let commands = same(at, (&logs, rt.path()), "_", &asks);
    assert!(commands[0].starts_with("tyr report --out Erik-s-br-ke-baseline-"));
    assert!(commands[10].contains(" --events hil.xml "), "{commands:?}");
    assert!(
        commands[12].contains(" --events \"it's å*.log\" "),
        "{commands:?}"
    );
    let library = "tyr/brake-customer-reqs";
    let commands = same(at, (&logs, rt.path()), library, &[json!({})]);
    let of = format!("tyr --project {library} report ");
    assert!(commands[0].starts_with(&of), "{commands:?}");
    drop(s);

    // Started elsewhere.
    let top = p.parent().unwrap();
    let own = p.file_name().unwrap().to_str().unwrap();
    let rt = tempfile::tempdir().unwrap();
    let args = ["-C", own, "webui", "--no-externals"];
    let (s, port, bearer) = served(top, rt.path(), &args);
    let file = format!("{own}/test-results/hil.xml");
    let asks = [json!({}), json!({"run": true, "files": file})];
    let commands = same((port, &bearer), (top, rt.path()), "_", &asks);
    let of = format!("tyr -C {own} report --no-externals ");
    assert!(commands.iter().all(|c| c.starts_with(&of)), "{commands:?}");
    drop(s);

    // Of a linked project, opened as one: its model names no version control, and its history is
    // read through that of the project it is opened from, here in the repository around both.
    let around = |args: &[&str]| {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(top)
            .output();
        assert!(o.unwrap().status.success(), "{args:?}");
    };
    around(&["init", "-q"]);
    around(&["add", "brake-customer-reqs"]);
    around(&["commit", "-q", "-m", "First"]);
    let rt = tempfile::tempdir().unwrap();
    let (s, port, bearer) = served(p, rt.path(), &["--project", library, "webui"]);
    let asks = [json!({}), json!({"base": ""})];
    let commands = same((port, &bearer), (p, rt.path()), "_", &asks);
    let of = format!("tyr --project {library} report ");
    assert!(commands[0].starts_with(&of), "{commands:?}");
    // The name has the commit, which only that history tells.
    assert!(!commands[0].ends_with("-baseline.html"), "{commands:?}");
    drop(s);
}
