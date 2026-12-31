//! What `tyr tui` and `--tui` refuse, and that it ends with its terminal.

use super::*;

/// <tyr-item id="e83cfc72-4d0e-4de2-bda7-305e42c9bff3" type="integrationtest">
/// `tyr diff --tui` and `tyr log --tui` report what cannot be compared as an ordinary
/// error, without starting the terminal UI: no version control, an unknown revision or
/// item, also for all items with versions, and options that have no meaning there
/// (`--exit-code`, `--patch`).
/// <tyr-link type="verifies" target="1b9ae097-34d2-4877-a5f7-e55332b79d7d"></tyr-link>
/// </tyr-item>
#[test]
fn diff_tui_refusals() {
    let d = example();
    let p = d.path();
    if cfg!(not(feature = "tui")) {
        let r = tyr(p, &["diff", "SYS-BRK-1", "--tui"]);
        assert_eq!(r.code, 2);
        assert!(r.stderr.contains("without the terminal UI"), "{}", r.stderr);
        return;
    }
    for args in [&["diff", "SYS-BRK-1", "--tui"][..], &["diff", "--tui"]] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
    }
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "nope", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown revision 'nope'"), "{}", r.stderr);
    for args in [
        &["diff", "NOPE-1", "--tui"][..],
        &["log", "NOPE-1", "--tui"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains("no item") && r.stderr.contains("'NOPE-1'"),
            "{}",
            r.stderr
        );
    }
    let r = tyr(p, &["diff", "CUS-BRK-1", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("tyr/brake-customer-reqs"), "{}", r.stderr);
    // All items with versions are compared too: an unknown one is refused.
    let r = tyr(p, &["diff", "--base", "nope", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown revision 'nope'"), "{}", r.stderr);
    assert_ne!(
        tyr(p, &["diff", "SYS-BRK-1", "--tui", "--exit-code"]).code,
        0
    );
    assert_ne!(tyr(p, &["log", "--tui", "-p"]).code, 0);
}

/// <tyr-item id="cbaa37bb-5454-468a-aaf1-4572b8c902a0" type="integrationtest">
/// `--tui` on `list`, `trace`, `check`, `coverage`, `review` and `impact` refuses what its
/// view cannot honour, naming the argument, before the terminal UI starts: the shapes of
/// `list`, `--depth`/`--link`, `--fix` with the commands to run instead, `--summary`,
/// a confirming `review` with the listing command, `--head`, `--format`, `--project` of
/// `list`, a url field's value, an unknown rule, item or revision, a project without
/// version control or a reviewed link type; a build without the terminal UI refuses them.
/// <tyr-link type="verifies" target="b7492f43-1ad8-46f5-b5c5-60bacd2ca573"></tyr-link>
/// </tyr-item>
#[test]
fn command_tui_refusals() {
    let d = example();
    let p = d.path();
    let refused = |args: &[&str], says: &str| {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    };
    if cfg!(not(feature = "tui")) {
        for args in [
            &["list", "--tui"][..],
            &["trace", "SW-BRK-1", "--tui"],
            &["check", "--tui"],
            &["coverage", "--tui"],
            &["review", "--tui"],
            &["impact", "--tui"],
        ] {
            refused(args, "without the terminal UI");
        }
        return;
    }
    for (args, says) in [
        (&["list", "--count", "--tui"][..], "'--count'"),
        (&["list", "--select", "key", "--tui"], "'--select"),
        (&["list", "--group-by", "type", "--tui"], "'--group-by"),
        (&["list", "--limit", "2", "--tui"], "'--limit"),
        (&["trace", "SW-BRK-1", "--depth", "1", "--tui"], "'--depth"),
        (
            &["trace", "SW-BRK-1", "--link", "refines", "--tui"],
            "'--link",
        ),
        (&["check", "--summary", "--tui"], "'--summary'"),
        (&["coverage", "--summary", "--tui"], "'--summary'"),
        (&["review", "--to", "SYS-BRK-1", "--tui"], "'--to"),
        (&["impact", "--head", "HEAD", "--tui"], "'--head"),
        (&["list", "--readonly"], "--tui"),
        (
            &["check", "--fix", "--tui"],
            "`tyr check --fix`, then open it with `tyr check --tui`",
        ),
        (
            &["review", "SW-BRK-1", "--tui"],
            "`tyr review --list SW-BRK-1 --tui`",
        ),
        (&["list", "--tui", "--format", "json"], "--format"),
        (&["--format", "json", "check", "--tui"], "--format"),
        (
            &["--project", "tyr/brake-customer-reqs", "list", "--tui"],
            "`tyr --project tyr/brake-customer-reqs tui`",
        ),
        (
            &["list", "-f", "standard=https://example.com/x", "--tui"],
            "url field 'standard'",
        ),
        (&["list", "-t", "nope", "--tui"], "unknown item type 'nope'"),
        (
            &["coverage", "--rule", "nope", "--tui"],
            "unknown link type 'nope'",
        ),
        (&["trace", "NOPE-1", "--tui"], "'NOPE-1'"),
        (&["review", "--list", "NOPE-1", "--tui"], "NOPE-1"),
        // The copy has no version control.
        (&["impact", "--tui"], "vcs: git"),
    ] {
        refused(args, says);
    }
    let w = example_without_review();
    let r = tyr(w.path(), &["review", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("review: true"), "{}", r.stderr);
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    refused(
        &["impact", "--base", "nope", "--tui"],
        "unknown revision 'nope'",
    );
}

/// Run tyr as [`tyr_env`] does, with standard input empty and the output captured, killed
/// after `secs` seconds: `None` when it had not ended by then.
fn tyr_within(
    dir: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
    secs: u64,
) -> Option<Run> {
    let mut child = tyr_core::vcs::command_outside_repository(EXE)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("COMPLETE")
        .env_remove("TYR_PROJECTS")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    Some(Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// <tyr-item id="d2481a7f-4ed5-487b-bc0c-ee56f98936da" type="integrationtest">
/// Without a terminal (standard input empty, output captured, as an agent or a script
/// runs it) `tyr tui`, `tyr tui --mcp` and `--tui` (also `tyr model --tui`) refuse at once with exit status 2,
/// saying standard input and output are not one and pointing to `tyr show ITEM` and
/// `tyr point`; `--mcp` registers no UI. An argument's error still comes first, also
/// with `--mcp`.
/// <tyr-link type="verifies" target="10b15aa2-0e18-495c-9585-f5551b8971ec"></tyr-link>
/// </tyr-item>
#[test]
fn tui_needs_a_terminal() {
    if cfg!(not(feature = "tui")) {
        return;
    }
    let d = example();
    let p = d.path();
    let rt = p.join(".runtime");
    let rt_s = rt.to_string_lossy().into_owned();
    let env = [("TYR_RUNTIME_DIR", rt_s.as_str())];
    let mcp = cfg!(feature = "mcp-http");
    let mut runs = vec![
        &["tui"][..],
        &["tui", "SW-BRK-1"],
        &["show", "SW-BRK-1", "--tui"],
        &["check", "--tui"],
        &["model", "--tui"],
    ];
    if mcp {
        runs.push(&["tui", "--mcp"]);
    }
    for args in runs {
        let r = tyr_within(p, args, &env, 20)
            .unwrap_or_else(|| panic!("{args:?} still runs after 20 s"));
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(
            r.stderr.contains(
                "the terminal UI needs a terminal: standard input and output are not one"
            ) && r.stderr.contains(
                "An agent reads with `tyr show ITEM` and shows the user places with `tyr point`"
            ),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stdout.is_empty(), "{args:?}: {}", r.stdout);
    }
    let registered = std::fs::read_dir(&rt)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("ui-"))
                .count()
        })
        .unwrap_or(0);
    assert_eq!(registered, 0);
    // What the arguments ask wrongly is said first.
    let mut wrong = vec![
        (&["tui", "NOPE-1"][..], "'NOPE-1'"),
        (&["tui", "-q", "((("], "((("),
    ];
    if mcp {
        wrong.push((&["tui", "NOPE-1", "--mcp"], "'NOPE-1'"));
        wrong.push((&["tui", "--mcp", "-q", "((("], "((("));
    }
    for (args, says) in wrong {
        let r = tyr_within(p, args, &env, 20).expect("still runs");
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains(says) && !r.stderr.contains("needs a terminal"),
            "{args:?}: {}",
            r.stderr
        );
    }
}

/// <tyr-item id="a3d56dd9-93b5-484f-b488-891c05630d0b" type="integrationtest" runs_on="linux">
/// On Linux, with `script` installed: `tyr tui` on a pseudo-terminal, SIGHUP ignored,
/// stops within a few seconds once the terminal goes away (`script` killed), instead of
/// reading its ended input forever.
/// <tyr-link type="verifies" target="10b15aa2-0e18-495c-9585-f5551b8971ec"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
fn tui_stops_when_the_terminal_goes_away() {
    /// Kills what the test started when it ends, also when it fails: a process by its id.
    struct KillOnDrop(Vec<String>);

    impl Drop for KillOnDrop {
        fn drop(&mut self) {
            for pid in &self.0 {
                let _ = std::process::Command::new("kill")
                    .args(["-9", pid])
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
    }

    if cfg!(not(feature = "tui")) {
        return;
    }
    let has_script = std::process::Command::new("script")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !has_script {
        eprintln!("script is not installed: skipped");
        return;
    }
    let d = example();
    let p = d.path();
    let pid_file = p.join("tui.pid");
    // `script` runs it with $SHELL, which writes its own id and becomes tyr.
    let command = format!(
        "trap '' HUP; stty cols 100 rows 30; echo $$ > '{}'; exec '{EXE}' tui",
        pid_file.display()
    );
    let script = tyr_core::vcs::command_outside_repository("script")
        .args(["-qfec", &command, "/dev/null"])
        .current_dir(p)
        .env("SHELL", "/bin/sh")
        .env("NO_COLOR", "1")
        .env("TERM", "xterm-256color")
        .env_remove("COMPLETE")
        .env_remove("TYR_PROJECTS")
        .env("TYR_CONFIG", p.join(".no-user-config/tyr-config.yml"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut started = KillOnDrop(vec![script.id().to_string()]);
    let wait = |what: &str, secs: u64, done: &dyn Fn() -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    };
    wait("the TUI did not start", 20, &|| {
        std::fs::read_to_string(&pid_file).is_ok_and(|s| s.ends_with('\n'))
    });
    let pid = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .to_string();
    started.0.push(pid.clone());
    // Running, and on its terminal (the process's name is tyr's).
    let comm = format!("/proc/{pid}/comm");
    wait("not tyr", 20, &|| {
        std::fs::read_to_string(&comm).is_ok_and(|c| c.trim() == "tyr")
    });
    std::thread::sleep(std::time::Duration::from_secs(1));
    let mut script = script;
    script.kill().unwrap();
    script.wait().unwrap();
    // Gone, or a zombie its new parent has not reaped yet.
    wait(
        "tyr tui still runs 10 s after its terminal went away",
        10,
        &|| {
            std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |s| {
                s.rsplit(')')
                    .next()
                    .is_some_and(|r| r.trim_start().starts_with('Z'))
            })
        },
    );
}

/// <tyr-item id="3c77db1b-6801-4f41-8ad8-25e94536a277" type="integrationtest">
/// `tyr tui ITEM` and `tyr show ITEM --tui` report what cannot be opened as an ordinary
/// error, without starting the terminal UI: a reference to nothing, an item given twice,
/// `--tui` with `--format`, and a build without the terminal UI.
/// <tyr-link type="verifies" target="ae6375b9-1cab-4457-adfe-bed416432fce"></tyr-link>
/// </tyr-item>
#[test]
fn tui_on_item_refusals() {
    let d = example();
    let p = d.path();
    if cfg!(not(feature = "tui")) {
        for args in [&["tui", "SW-BRK-1"][..], &["show", "SW-BRK-1", "--tui"]] {
            let r = tyr(p, args);
            assert_eq!(r.code, 2, "{args:?}");
            assert!(r.stderr.contains("without the terminal UI"), "{}", r.stderr);
        }
        return;
    }
    for args in [
        &["tui", "NOPE-1"][..],
        &["tui", "--id", "NOPE-1"],
        &["show", "NOPE-1", "--tui"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains("no item, file or directory 'NOPE-1'"),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stdout.is_empty(), "{args:?}: {}", r.stdout);
    }
    let r = tyr(p, &["tui", "SW-BRK-1", "--id", "SYS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("not both"), "{}", r.stderr);
    let r = tyr(p, &["show", "SW-BRK-1", "--tui", "--format", "json"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("cannot be combined with --format"),
        "{}",
        r.stderr
    );
    // Without --tui, show is as before.
    let r = tyr(p, &["show", "SW-BRK-1"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout.contains("Pedal to actuator latency"),
        "{}",
        r.stdout
    );
}
