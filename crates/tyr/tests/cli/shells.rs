//! Commands that tyr shows, run by the shells of this system.

use super::*;
use std::process::Command;

/// The shells a user may paste a command into.
#[cfg(windows)]
fn shells() -> Vec<&'static str> {
    // PowerShell 7 is not part of Windows.
    let there = |s: &&str| {
        Command::new(s)
            .args(["-NoProfile", "-Command", "exit 0"])
            .output()
    };
    let newer = ["pwsh"].into_iter().filter(|s| there(s).is_ok());
    ["cmd", "powershell"].into_iter().chain(newer).collect()
}

/// `shell` made to run `line`; `dir`: a folder for its files.
#[cfg(windows)]
fn run(shell: &str, line: &str, dir: &std::path::Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(shell);
    if shell == "cmd" {
        // As typed: with `/s` the outer quotes alone go.
        c.raw_arg(format!("/d /s /c \"{line}\""));
        return c;
    }
    // Windows PowerShell reads a file without the mark in the system's code page.
    let script = dir.join("line.ps1");
    std::fs::write(&script, format!("\u{feff}{line}\r\nexit $LASTEXITCODE\r\n")).unwrap();
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script);
    c
}

#[cfg(not(windows))]
fn shells() -> Vec<&'static str> {
    vec!["sh"]
}

#[cfg(not(windows))]
fn run(shell: &str, line: &str, _: &std::path::Path) -> Command {
    let mut c = Command::new(shell);
    c.args(["-c", line]);
    c
}

/// <tyr-item id="27bd311a-02ec-4686-b304-0c5ae882dea3" type="integrationtest">
/// A command with the words tyr writes, run by the shells of the system (`cmd.exe`, Windows
/// PowerShell and PowerShell 7 on Windows, `sh` elsewhere), gives tyr exactly those words: a
/// title and a text set so are those set without a shell, for spaces, quotes, `$`, a
/// variable's name between `%`, `&`, `|`, `--%`, a `\` at the end and nothing at all, a query finds
/// what it finds without one, and nothing else is run. On Windows the words with a double or curly
/// quote, a backtick, `$$`, a line break, or a space and a `\` at the end, and only those, have no
/// command.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn shells_hand_over_the_words_shown() {
    let project = || {
        let d = market_project();
        (d.path().join("reqs.md"), d)
    };
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_tyr"));
    let old = std::env::var_os("PATH").unwrap_or_default();
    let dirs = [bin.parent().unwrap().to_path_buf()];
    let path = std::env::join_paths(dirs.into_iter().chain(std::env::split_paths(&old))).unwrap();
    // Its titles are set without a shell in between.
    let (direct_file, direct) = project();
    let scratch = tempfile::tempdir().unwrap();
    let all: Vec<_> = shells().into_iter().map(|s| (s, project())).collect();
    // All of them, told together: a run on Windows is slow to come by.
    let mut wrong: Vec<String> = Vec::new();
    let run_in = |shell: &str, line: &str, d: &std::path::Path| {
        let mut c = run(shell, line, scratch.path());
        let out = c.current_dir(d).env("PATH", &path).output().unwrap();
        let said = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.success(), said(&out.stdout), said(&out.stderr))
    };
    // Each word, and whether Windows has a form for it.
    for (word, on_windows) in [
        ("plain", true),
        ("it's two words", true),
        ("R&D | c, d; (e) <f> ^g", true),
        ("costs $HOME $(echo x> stray.txt) $5", true),
        ("(a) costs $5 & echo x> stray.txt", true),
        ("$(echo x> stray.txt)", true),
        ("5 $ a$", true),
        ("100 %PATH% of %OS%", true),
        ("%PATH%", true),
        ("C:\\R&D\\", true),
        ("C:\\My $reqs\\%OS%\\x", true),
        ("HEAD^ @{u} !", true),
        ("-a.b", true),
        ("--%", true),
        ("the \"on\" lamp & echo x> stray.txt", false),
        ("a \"b\" | c", false),
        ("a \\\"b\\\\\" c", false),
        ("`tyr check` & more", false),
        ("“curly” quotes", false),
        ("a $$ b", false),
        ("C:\\My reqs\\", false),
    ] {
        let text = format!("Of {word}.");
        let title = format!("--title={word}");
        let want = tyr(direct.path(), &["set", "R-1", &title, "--text", &text]);
        assert_eq!(want.code, 0, "{word}: {}", want.stderr);
        let read = |f: &std::path::Path| {
            let text = std::fs::read_to_string(f).unwrap();
            // The ids are new in each project.
            let lines = text.lines().filter(|l| !l.contains("<tyr-item id="));
            lines.map(str::to_string).collect::<Vec<_>>()
        };
        let parts = [
            tyr_core::api::option_word("--title", word),
            tyr_core::api::flag_word("--title", word),
            tyr_core::api::option_word("--text", &text),
        ];
        // The text ends in a full stop, never in a `\\`.
        let text_on_windows = on_windows || word.ends_with('\\');
        for (part, there) in parts.iter().zip([on_windows, on_windows, text_on_windows]) {
            if part.text().is_some() != (there || !cfg!(windows)) {
                wrong.push(format!("{word}: written as {:?}", part.text()));
            }
        }
        let [option, flag, of_text] = &parts;
        for title in [option, flag] {
            let line = tyr_core::words!("tyr set R-1 {} {}", title, of_text);
            // `--title -a.b` would be two flags, in any shell.
            let apart = title.text().is_some_and(|t| t.starts_with("--title "));
            let two_flags = word.starts_with('-') && apart;
            let Some(line) = line.text().filter(|_| !two_flags) else {
                continue;
            };
            for (shell, (file, d)) in &all {
                let (ok, _, said) = run_in(shell, line, d.path());
                if !ok {
                    wrong.push(format!("{shell}: {line}: {said}"));
                } else if read(file) != read(&direct_file) {
                    let (got, want) = (read(file), read(&direct_file));
                    wrong.push(format!("{shell}: {line}: {got:#?} is not {want:#?}"));
                }
                let stray = d.path().join("stray.txt");
                if stray.exists() {
                    wrong.push(format!("{shell}: {line}: ran a second command"));
                    std::fs::remove_file(stray).unwrap();
                }
            }
        }
    }
    // The last words above have no command on Windows: one title for all.
    for d in all.iter().map(|(_, (_, d))| d).chain([&direct]) {
        assert_eq!(tyr(d.path(), &["set", "R-1", "--title", "One"]).code, 0);
    }
    let query = "key in [\"R-1\", \"R-2\"] && title.matches(\"^.+$\") || title == \"$x %OS%\"";
    let want = tyr(direct.path(), &["list", "--query", query]);
    assert!(want.stdout.contains("R-1"), "{}", want.stderr);
    let all_items = tyr(direct.path(), &["list", "--search", ""]);
    // The ids are new in each project.
    let listed = |out: &str| -> Vec<String> {
        let names = out.lines().map(|l| l.split_once(' ').unwrap_or_default().1);
        names.map(str::to_string).collect()
    };
    for (word, want) in [
        (tyr_core::api::query_word(query), want.stdout),
        // An empty text, which Windows PowerShell drops as a word of its own.
        (tyr_core::api::option_word("--search", ""), all_items.stdout),
    ] {
        let want = listed(&want);
        assert!(!want.is_empty());
        let line = tyr_core::words!("tyr list {}", word);
        let Some(line) = line.text() else {
            wrong.push(format!("no command for {want:?}"));
            continue;
        };
        for (shell, (_, d)) in &all {
            let (_, got, said) = run_in(shell, line, d.path());
            let got = listed(&got);
            if got != want {
                wrong.push(format!("{shell}: {line}: {got:?} is not {want:?}: {said}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// <tyr-item id="1f58c8b0-4ff7-47aa-b171-a4f51da81f41" type="integrationtest" runs_on="linux, macos">
/// A command as a form of the web UI shows it, run by `sh`, leaves the same files as the operation
/// with what the form sends: a title, a text and a field with quotes, a `\`, a `$`, an empty line, a
/// line break at the end, and a first `-`, `#` or `@`; a text that is only `-`; several items of
/// chosen texts; a text written in a document; a field of several items, and a link of several with
/// an obsolete one among them. Nothing else is run.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn form_commands_do_what_the_forms_do() {
    let all: serde_json::Value = serde_json::from_str(include_str!("form_commands.json")).unwrap();
    let project = || {
        let d = tempfile::tempdir().unwrap();
        write_file(
            d.path(),
            "tyr-model.yaml",
            "items:\n  - name: req\n    files: [markdown]\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: why, type: markdown}\n      - {name: status, type: string}\n  - name: spec\n    files: [markdown]\n    fields:\n      - {name: status, type: text}\nlinks:\n  - {name: refines, from: req, to: req, review: true}\n",
        );
        let mut text =
            String::from("# Needs\n\nBefore.\n\nIt's `one` $HOME \\\nEOF\n\"two\"\n\n- a\n- b\n");
        for (id, name) in all["names"].as_object().unwrap() {
            let gone = all["obsolete"]
                .as_array()
                .unwrap()
                .contains(&id.as_str().into());
            let gone = if gone { " obsolete=\"true\"" } else { "" };
            text += &format!(
                "\n```xml tyr\n<tyr-item id=\"{id}\" type=\"req\"{gone}>\n```\n\n## {}\n\nText.\n\n```xml tyr\n<tyr-field name=\"key\">{}</tyr-field>\n</tyr-item>\n```\n",
                name.as_str().unwrap(),
                name.as_str().unwrap()
            );
        }
        write_file(d.path(), "reqs.md", &text);
        d
    };
    // The ids of new items are new in each project.
    let read = |d: &std::path::Path| {
        let text = std::fs::read_to_string(d.join("reqs.md")).unwrap();
        let known = |l: &str| (all["names"].as_object().unwrap().keys()).any(|id| l.contains(id));
        let line = |l: &str| match l.split_once("<tyr-item id=\"") {
            Some((before, rest)) if !known(l) => format!("{before}<tyr-item id=\"{}", &rest[36..]),
            _ => l.to_string(),
        };
        text.split_inclusive('\n').map(line).collect::<String>()
    };
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_tyr"));
    let old = std::env::var_os("PATH").unwrap_or_default();
    let dirs = [bin.parent().unwrap().to_path_buf()];
    let path = std::env::join_paths(dirs.into_iter().chain(std::env::split_paths(&old))).unwrap();
    for form in all["forms"].as_array().unwrap() {
        let (asked, shown) = (project(), project());
        let before = read(asked.path());
        let command = form["command"].as_str().unwrap();
        let op = tyr_core::api::ops::find(form["op"].as_str().unwrap()).unwrap();
        let done = op.run_in(
            asked.path(),
            tyr_core::api::Access::ReadWrite,
            Default::default(),
            form["args"].clone(),
        );
        done.unwrap_or_else(|e| panic!("{command}: {e}"));
        let out = run("sh", command, shown.path())
            .current_dir(shown.path())
            .env("PATH", &path)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{command}: {said}");
        let (want, got) = (read(asked.path()), read(shown.path()));
        assert_ne!(want, before, "{command}");
        assert!(got == want, "{command}:\n{got}\nis not\n{want}");
        assert!(!shown.path().join("stray.txt").exists(), "{command}");
    }
}
