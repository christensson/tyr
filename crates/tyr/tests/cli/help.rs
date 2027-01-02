//! The help, shell completion, the user's configuration and the logo.

use super::*;

/// <tyr-item id="9e4eb8d1-25c2-467d-85f4-146db815ce15" type="integrationtest">
/// Dynamic completion of commands, types, link types and items.
/// <tyr-link type="verifies" target="9eb86eac-40df-4597-9106-bfd00a214602"></tyr-link>
/// </tyr-item>
#[test]
fn completion() {
    let d = example();
    let p = d.path();
    assert_eq!(
        complete(p, &["tyr", "create", ""])[..4],
        ["sys_req", "sw_req", "test", "note"]
    );
    assert_eq!(
        complete(p, &["tyr", "show", "SYS"]),
        ["SYS-BRK-1", "SYS-BRK-2"]
    );
    assert_eq!(
        complete(p, &["tyr", "create", "sw_req", "-f", "asil="]),
        ["asil=QM", "asil=A", "asil=B", "asil=C", "asil=D"]
    );
    let c = complete(p, &["tyr", "link", "SW-BRK-1", ""]);
    assert!(
        c.contains(&"refines".to_string()) && !c.contains(&"verifies".to_string()),
        "{c:?}"
    );
    let c = complete(p, &["tyr", "link", "SW-BRK-1", "refines", ""]);
    assert!(
        c.contains(&"SYS-BRK-2".to_string()) && !c.contains(&"SW-BRK-2".to_string()),
        "{c:?}"
    );
    let c = complete(p, &["tyr", "unlink", "SW-BRK-1", "SYS"]);
    assert_eq!(c, ["SYS-BRK-1"]);
    let outside = tempfile::tempdir().unwrap();
    assert!(complete(outside.path(), &["tyr", "show", "S"]).is_empty());
    // The registration script names the shell function.
    let r = tyr(p, &["completions", "bash"]);
    assert!(r.stdout.contains("complete -o nospace"), "{}", r.stdout);
    for sh in ["zsh", "fish", "powershell", "elvish"] {
        assert_eq!(tyr(p, &["completions", sh]).code, 0);
    }
}

/// <tyr-item id="a36dc1dd-427d-44fe-b3e3-a40e9ecd79ed" type="integrationtest" runs_on="linux, macos">
/// With TYR_CONFIG naming a tyr-config.yml, `tyr edit` and `tyr create --edit` run the
/// configured editor with the item's file, line and column, and `tyr config` shows it.
/// `tyr edit` exits with 1 when the editor leaves an error in the file.
/// <tyr-link type="verifies" target="25751a1c-737f-4248-8754-db20be3db25a"></tyr-link>
/// <tyr-link type="verifies" target="b9a83248-5b50-412d-a7bf-33bd136f1219"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn editor_from_user_config() {
    use std::os::unix::fs::PermissionsExt;
    let d = example();
    let cfg_dir = tempfile::tempdir().unwrap();
    let log = cfg_dir.path().join("args.txt");
    let script = cfg_dir.path().join("fake-editor");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = cfg_dir.path().join("tyr-config.yml");
    std::fs::write(
        &cfg,
        format!(
            "editor:\n  command: ['{}', '{{file}}', '+{{line}}', 'c{{column}}']\n",
            script.display()
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let out = tyr_core::vcs::command_outside_repository(EXE)
            .args(args)
            .current_dir(d.path())
            .env("NO_COLOR", "1")
            .env("TYR_CONFIG", &cfg)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    let (code, out) = run(&["edit", "SW-BRK-2"]);
    assert_eq!(code, 0, "{out}");
    let file = d.path().join("requirements/software/brake-sw.md");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("{} +35 c1\n", file.display())
    );
    assert!(out.contains("ok: 3 items"), "{out}");

    let (code, out) = run(&["create", "note", "notes.md", "--title", "N", "--edit"]);
    assert_eq!(code, 0, "{out}");
    let last = std::fs::read_to_string(&log).unwrap();
    assert!(
        last.ends_with(&format!("{} +2 c1\n", d.path().join("notes.md").display())),
        "{last}"
    );

    // An editor that breaks a link.
    let breaks =
        "#!/bin/sh\nsed 's/7712bd70/00000000/' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"\n";
    std::fs::write(&script, breaks).unwrap();
    let (code, out) = run(&["edit", "SW-BRK-2"]);
    assert!(out.contains("error[dangling-link]"), "{out}");
    assert_eq!(code, 1, "{out}");

    let (_, out) = run(&["config"]);
    assert!(out.contains(&format!("Config {}", cfg.display())), "{out}");
    assert!(out.contains("(from tyr-config.yml)"), "{out}");
    std::fs::remove_file(&cfg).unwrap();
    let (code, out) = run(&["config", "--init"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        std::fs::read_to_string(&cfg)
            .unwrap()
            .contains("windows_paths")
    );
    assert_ne!(run(&["config", "--init"]).0, 0);
}

/// <tyr-item id="6d1f3a8c-4b2e-4f97-a5c0-8e3b7d9f2a14" type="integrationtest" runs_on="windows">
/// On Windows, with TYR_CONFIG naming a tyr-config.yml whose editor is a `.cmd` script,
/// `tyr edit` and `tyr create --edit` run it with the item's file, line and column.
/// <tyr-link type="verifies" target="25751a1c-737f-4248-8754-db20be3db25a"></tyr-link>
/// <tyr-link type="verifies" target="b9a83248-5b50-412d-a7bf-33bd136f1219"></tyr-link>
/// </tyr-item>
#[cfg(windows)]
#[test]
fn editor_from_user_config_on_windows() {
    let d = example();
    let cfg_dir = tempfile::tempdir().unwrap();
    let log = cfg_dir.path().join("args.txt");
    let script = cfg_dir.path().join("fake-editor.cmd");
    // The redirection first, so that echo writes no space before it.
    std::fs::write(
        &script,
        format!("@echo off\r\n>>\"{}\" echo %*\r\n", log.display()),
    )
    .unwrap();
    let cfg = cfg_dir.path().join("tyr-config.yml");
    std::fs::write(
        &cfg,
        format!(
            "editor:\n  command: ['{}', '{{file}}', '+{{line}}', 'c{{column}}']\n",
            script.display()
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let out = tyr_core::vcs::command_outside_repository(EXE)
            .args(args)
            .current_dir(d.path())
            .env("NO_COLOR", "1")
            .env("TYR_CONFIG", &cfg)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    // The lines the script wrote, quotes left out (cmd keeps those it was given).
    let lines = || -> Vec<String> {
        (std::fs::read_to_string(&log).unwrap().lines())
            .map(|l| l.replace('"', "").trim_end().to_string())
            .collect()
    };
    let (code, out) = run(&["edit", "SW-BRK-2"]);
    assert_eq!(code, 0, "{out}");
    let file = d.path().join("requirements/software/brake-sw.md");
    let want = |f: &std::path::Path, line: usize| {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        move |l: &String| l.ends_with(&format!("{name} +{line} c1"))
    };
    let first = lines();
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first.iter().all(want(&file, 35)), "{first:?}");
    assert!(out.contains("ok: 3 items"), "{out}");

    let (code, out) = run(&["create", "note", "notes.md", "--title", "N", "--edit"]);
    assert_eq!(code, 0, "{out}");
    let both = lines();
    assert!(
        both.last().is_some_and(want(&d.path().join("notes.md"), 2)),
        "{both:?}"
    );
}

/// <tyr-item id="c54a9559-3102-4b88-97e3-f7dc9956d3ae" type="integrationtest">
/// The logo stands above the top-level help, for `tyr` alone, `--help` and `-h`: without
/// colour codes when piped or with `--color never`, with them for `--color always`, in
/// ASCII when the locale is not UTF-8; not above a subcommand's help, with `--version`
/// or in an error.
/// <tyr-link type="verifies" target="f07d5a75-15d9-4744-bfb8-86a2c3bcac42"></tyr-link>
/// </tyr-item>
#[test]
fn logo_above_help() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let version = env!("CARGO_PKG_VERSION");
    let utf8 = [("LC_ALL", "en_US.UTF-8")];
    let unicode =
        format!("    ╱│╲\n   ╱ │ ╲    tyr  {version}\n     │      Type Your Requirements\n\n");
    let ascii =
        format!("    /|\\\n   / | \\    tyr  {version}\n     |      Type Your Requirements\n\n");
    for args in [
        &[][..],
        &["--help"],
        &["-h"],
        &["--color", "never", "--help"],
    ] {
        let r = tyr_env(p, args, &utf8);
        // Without a command the help goes to the error stream.
        let out = if r.stdout.is_empty() {
            &r.stderr
        } else {
            &r.stdout
        };
        assert!(out.starts_with(&unicode), "{args:?}: {out}");
        assert!(!out.contains('\x1b'), "{args:?}: {out}");
        assert!(
            out.contains("Requirements management in plain text files"),
            "{out}"
        );
        assert!(out.contains("Usage: tyr"), "{out}");
    }
    for locale in ["C", "POSIX", "en_US.ISO-8859-1"] {
        let r = tyr_env(p, &["--help"], &[("LC_ALL", locale)]);
        if cfg!(unix) {
            assert!(r.stdout.starts_with(&ascii), "{locale}: {}", r.stdout);
        }
    }
    // LC_ALL wins over LANG.
    let r = tyr_env(
        p,
        &["--help"],
        &[("LC_ALL", ""), ("LC_CTYPE", ""), ("LANG", "sv_SE.utf8")],
    );
    assert!(r.stdout.starts_with(&unicode), "{}", r.stdout);

    let r = tyr_env(p, &["--color", "always", "--help"], &utf8);
    assert!(
        r.stdout.contains("\x1b[") && r.stdout.contains('╱'),
        "{}",
        r.stdout
    );
    let r = tyr_env(p, &["--color=always", "-h"], &utf8);
    assert!(r.stdout.contains("\x1b["), "{}", r.stdout);

    // Not where it would be in the way.
    for args in [&["check", "--help"][..], &["--version"], &["log", "-h"]] {
        let r = tyr_env(p, args, &utf8);
        assert_eq!(r.code, 0, "{args:?}");
        assert!(
            !r.stdout.contains('╱') && !r.stdout.contains("Type Your"),
            "{args:?}: {}",
            r.stdout
        );
    }
    let r = tyr_env(p, &["nope"], &utf8);
    assert_eq!(r.code, 2);
    assert!(!r.stderr.contains('╱'), "{}", r.stderr);
}

/// <tyr-item id="ccae6d46-7b71-4f54-9ba0-d8342875636e" type="integrationtest">
/// `tyr` alone prints the short help on standard output and succeeds; it and `tyr --help`
/// list the commands under the headings in their order, each command once, and end with
/// examples.
/// <tyr-link type="verifies" target="2b561d14-1045-41c3-aadb-3d9b2f11f3ee"></tyr-link>
/// </tyr-item>
#[test]
fn top_level_help() {
    let d = tempfile::tempdir().unwrap();
    let headings = [
        "Start:",
        "Find and read:",
        "Your pinned items (not the project's):",
        "Check:",
        "Change:",
        "History (needs vcs: git in the model):",
        "Project:",
        "For tools:",
        "Options:",
        "Examples",
    ];
    for args in [&[][..], &["--help"], &["-h"]] {
        let r = tyr(d.path(), args);
        assert_eq!(r.code, 0, "{args:?}");
        assert!(r.stderr.is_empty(), "{args:?}: {}", r.stderr);
        let out = &r.stdout;
        let mut at = 0;
        for h in headings {
            let found = out[at..]
                .find(&format!("\n{h}"))
                .unwrap_or_else(|| panic!("{args:?}: no {h} after {at}: {out}"));
            at += found + 1;
        }
        let changes = &out[out.find("\nChange:").unwrap()..out.find("\nHistory").unwrap()];
        for c in ["create", "set", "link", "unlink", "obsolete", "edit"] {
            assert!(changes.contains(&format!("\n  {c} ")), "{c}: {changes}");
        }
        assert_eq!(out.matches("\n  tui ").count(), 1, "{out}");
        assert!(out.contains("tyr set SW-BRK-1 status=approved"), "{out}");
    }
}

/// <tyr-item id="e6a7f7f2-58ee-4528-82a1-e0e71d3cc183" type="integrationtest">
/// The user guide's list of commands (`docs/guide/commands.md`) follows `tyr --help`: the
/// same headings in the same order, every command under the heading the help puts it, and
/// each entry starting with the command's summary.
/// <tyr-link type="verifies" target="2b561d14-1045-41c3-aadb-3d9b2f11f3ee"></tyr-link>
/// </tyr-item>
#[test]
fn commands_doc_follows_help() {
    let d = tempfile::tempdir().unwrap();
    let help = tyr(d.path(), &["-h"]).stdout;
    let guide = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/commands.md"),
    )
    .unwrap();
    let start = guide.find("# Commands\n").expect("a Commands title");
    let end = start + guide[start..].find("\n**Paths.**").expect("its end");
    let section = &guide[start..end];
    // The help's groups: a heading line ending in ':', then "  name  summary" lines.
    let body = &help[help.find("\nUsage:").unwrap()..help.find("\nOptions:").unwrap()];
    let mut groups: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in body.lines().skip(2) {
        if let Some(h) = line.strip_suffix(':').filter(|_| !line.starts_with(' ')) {
            groups.push((h.to_string(), Vec::new()));
        } else if let Some(rest) = line.strip_prefix("  ") {
            let (name, summary) = rest.split_once(' ').unwrap();
            groups
                .last_mut()
                .unwrap()
                .1
                .push((name.to_string(), summary.trim().to_string()));
        }
    }
    assert_eq!(groups.len(), 8, "{body}");
    let mut at = 0;
    for (heading, commands) in &groups {
        let label = format!("\n**{heading}**\n");
        let found = section[at..].find(&label).unwrap_or_else(|| {
            panic!("docs/guide/commands.md: no {label:?} after the previous group")
        });
        at += found + label.len();
        let next = section[at..].find("\n**").map_or(section.len(), |n| at + n);
        let table = &section[at..next];
        for (name, summary) in commands {
            if name == "help" {
                continue;
            }
            let row = table
                .lines()
                .find(|l| {
                    // `tyr pin` is not `tyr pins`.
                    let rest = l.strip_prefix(&format!("| `tyr {name}"));
                    rest.is_some_and(|r| r.starts_with([' ', '`']))
                })
                .unwrap_or_else(|| {
                    panic!("docs/guide/commands.md: `tyr {name}` not under {heading}")
                });
            // The command cell ends with "` | "; the rest is what it does.
            let does = row.split_once("` | ").unwrap().1;
            assert!(
                does.starts_with(summary.trim_end_matches('.')),
                "docs/guide/commands.md: `tyr {name}` should start with \"{summary}\": {does}"
            );
        }
    }
}

/// <tyr-item id="4f734c10-b9de-43dd-a5c9-d21cfb742930" type="integrationtest" runs_on="linux, macos">
/// tyr runs its commands on a thread with a stack of its own size: with the main thread
/// limited to 256 KB, help, check, a query, completion and the MCP server's start still work.
/// <tyr-link type="verifies" target="338105a8-f20c-4afb-9622-298371feacdc"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn runs_with_a_small_main_stack() {
    let d = example();
    let run_with = |env: &str, args: &str, input: &str| {
        use std::io::Write;
        let mut child = tyr_core::vcs::command_outside_repository("sh")
            .arg("-c")
            .arg(format!("ulimit -s 256 && exec env {env} \"$0\" {args}"))
            .arg(env!("CARGO_BIN_EXE_tyr"))
            .current_dir(d.path())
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
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
        )
    };
    let run = |args: &str, input: &str| run_with("", args, input);
    for args in ["--help", "check", "list -q 'type == \"sw_req\"'"] {
        let (code, out) = run(args, "");
        assert_eq!(code, Some(0), "{args}: {out}");
    }
    let (code, out) = run_with("COMPLETE=bash _CLAP_COMPLETE_INDEX=1", "-- tyr chec", "");
    assert_eq!((code, out.trim()), (Some(0), "check"));
    #[cfg(feature = "mcp")]
    {
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;
        let (code, out) = run("mcp --readonly", &format!("{init}\n"));
        assert_eq!(code, Some(0), "{out}");
        assert!(out.contains("\"serverInfo\""), "{out}");
    }
}
