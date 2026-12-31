//! What `--readonly` promises of a server: the browser's writes and the assistant's refused, a web
//! UI that runs already not taken for one, and `force` left to the command line.

use serde_json::{Value, json};

use super::*;

/// The tools of a server, by whether each says that it only reads.
fn tools(mcp: &Mcp) -> (Vec<String>, Vec<String>) {
    let all = mcp.request("tools/list", json!({}));
    let all = all["tools"].as_array().unwrap();
    let (read, write): (Vec<&Value>, Vec<&Value>) =
        (all.iter()).partition(|t| t["annotations"]["readOnlyHint"] == true);
    let names = |of: Vec<&Value>| {
        (of.iter())
            .map(|t| t["name"].as_str().unwrap().into())
            .collect()
    };
    (names(read), names(write))
}

/// POST `args` to operation `op` of the web API: the status and the whole answer.
fn web_op(port: u16, bearer: &str, op: &str, args: &Value) -> (u16, String) {
    let headers = [
        ("Authorization", bearer),
        ("Content-Type", "application/json"),
    ];
    let path = format!("/api/v1/projects/_/ops/{op}");
    http(port, "POST", &path, &headers, &args.to_string())
}

/// <tyr-item id="d5ec36f5-02f1-4ce1-b7e5-1847d4660484" type="integrationtest">
/// Every tool that writes is neither offered nor run by the MCP endpoint of a server started
/// read-only: `tyr webui --readonly --mcp`, `tyr mcp --port --readonly`, a web UI opened on an
/// external the model marks `readonly: true`, and `--mcp-readonly`, which leaves the browser its
/// writes. Each call is refused as read-only, in the project and in its external, and no file of
/// either changes; the line that gives the address says `MCP (read-only)`. The browser's writes
/// are refused with `--readonly`, those only the UIs have among them. Reads, `tyr_pins`,
/// `tyr_point` and pinning go on, and without the flag the same endpoint offers every write.
/// <tyr-link type="verifies" target="1d0f7da4-f404-44d2-9a74-94f90d7cd78d"></tyr-link>
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// <tyr-link type="verifies" target="3b349e56-e393-4539-a85f-d0f388fd3743"></tyr-link>
/// <tyr-link type="verifies" target="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5"></tyr-link>
/// </tyr-item>
#[test]
fn nothing_is_written_by_a_read_only_server() {
    let external = ["--project", "brake-customer-reqs", "webui", "--no-open"];
    let web = ["webui", "--no-open"];
    for (args, browser_writes) in [
        ([&web[..], &["--readonly", "--mcp"]].concat(), Some(false)),
        (
            [&web[..], &["--mcp", "--mcp-readonly"]].concat(),
            Some(true),
        ),
        (
            [&external[..], &["--mcp", "--mcp-files"]].concat(),
            Some(false),
        ),
        (vec!["mcp", "--readonly"], None),
    ] {
        let d = example();
        if args[0] == "--project" {
            mark_readonly(d.path());
        }
        let before = files_under(d.top());
        let runtime = tempfile::tempdir().unwrap();
        let args = [&args[..], &["--port", "0"]].concat();
        let lines = if browser_writes.is_some() { 4 } else { 2 };
        let s = start(d.path(), runtime.path(), &args, lines);
        let port = port_of(&s.lines[0]);
        if browser_writes.is_some() {
            assert!(s.lines[2].contains("MCP (read-only): "), "{:?}", s.lines);
        }
        let token = s.lines[lines - 1].split("Bearer ").nth(1).unwrap();
        let mcp = Mcp::open(port, token.trim_end_matches('"'));
        let (read, write) = tools(&mcp);
        assert_eq!((read.len(), write), (17, Vec::new()), "{args:?}");
        for (op, call) in writes() {
            for project in [None, Some("brake-customer-reqs")] {
                let mut call = call.clone();
                if let Some(p) = project {
                    call["project"] = p.into();
                }
                let r = mcp.call(&format!("tyr_{op}"), call);
                let kind = &r["structuredContent"]["error"]["kind"];
                // The external has no external to name.
                let unknown = project.is_some() && args[0] == "--project" && kind == "not-found";
                assert!(kind == "read-only" || unknown, "{args:?} {op}: {r}");
            }
        }
        for (tool, call) in [
            ("tyr_check", json!({})),
            ("tyr_list", json!({})),
            ("tyr_pins", json!({})),
            ("tyr_guide", json!({})),
        ] {
            let r = mcp.call(tool, call);
            assert_ne!(r["isError"], true, "{args:?} {tool}: {r}");
        }
        assert!(files_under(d.top()) == before, "{args:?}: written");
        let Some(browser_writes) = browser_writes else {
            continue;
        };
        let r = mcp.call("tyr_point", json!({"perspective": "check"}));
        assert_ne!(r["isError"], true, "{r}");
        let web = web_bearer(runtime.path());
        if browser_writes {
            let set = json!({"item": "SW-BRK-1", "title": "By the user"});
            let (status, answer) = web_op(port, &web, "set", &set);
            assert_eq!(status, 200, "{answer}");
            assert!(files_under(d.top()) != before);
            continue;
        }
        // Those only the UIs have run under the same check, whatever they are given.
        let of_uis = [("split", json!({})), ("undo_split", json!({}))];
        for (op, call) in writes().into_iter().chain(of_uis) {
            let (status, answer) = web_op(port, &web, op, &call);
            assert_eq!(status, 403, "{args:?} {op}: {answer}");
            assert_eq!(body(&answer)["error"]["kind"], "read-only", "{answer}");
        }
        let item = if args[0] == "--project" {
            "CUS-BRK-1"
        } else {
            "SW-BRK-1"
        };
        for (op, call) in [
            ("pin", json!({"items": [item]})),
            ("unpin", json!({"items": [item]})),
            ("review", json!({"list": true})),
        ] {
            let (status, answer) = web_op(port, &web, op, &call);
            assert_eq!(status, 200, "{args:?} {op}: {answer}");
        }
        assert!(files_under(d.top()) == before, "{args:?}: written");
    }

    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let (s, port, token, _) = webui_with_mcp(d.path(), runtime.path(), &[]);
    assert!(s.lines[2].contains("MCP: "), "{:?}", s.lines);
    let mcp = Mcp::open(port, &token);
    let (read, write) = tools(&mcp);
    assert_eq!(read.len(), 17);
    // The calls above are of every tool that writes.
    let ours: Vec<String> = (writes().iter())
        .map(|(op, _)| format!("tyr_{op}"))
        .collect();
    assert_eq!(
        write.iter().collect::<std::collections::BTreeSet<_>>(),
        ours.iter().collect()
    );
    let r = mcp.call("tyr_set", json!({"item": "SW-BRK-1", "title": "Written"}));
    assert_ne!(r["isError"], true, "{r}");
}

/// <tyr-item id="584bf75a-a61f-45ce-ac3f-984a4f01c935" type="integrationtest">
/// A second `tyr webui` that asks for what the running one is not is refused with exit status 2,
/// opens nothing and prints no login address: `--readonly` beside a web UI that changes files,
/// also for an external the model marks `readonly: true` that is served in its own directory, and
/// another port. The refusal names the address, the difference and the flags to start again with.
/// One that asks for nothing else, or for what is so, opens the running one, which is said to be
/// read-only where it is.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// <tyr-link type="verifies" target="1d0f7da4-f404-44d2-9a74-94f90d7cd78d"></tyr-link>
/// </tyr-item>
#[test]
fn a_running_web_ui_that_differs_is_not_opened() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let dir = runtime.path().join("tyr");
    let env = [("TYR_RUNTIME_DIR", dir.to_str().unwrap())];
    let again = |at: &Path, flags: &[&str]| {
        let r = tyr_env(at, &[flags, &["--no-open"]].concat(), &env);
        (r.code, r.stdout, r.stderr)
    };
    let refused = |at: &Path, flags: &[&str], port: u16, why: &str| {
        let (code, out, err) = again(at, flags);
        assert_eq!((code, out.as_str()), (2, ""), "{flags:?}: {err}");
        let runs = format!(" runs already at http://127.0.0.1:{port}/, {why}\n");
        assert!(err.ends_with(&runs), "{flags:?}: {err}");
    };
    let opened = |at: &Path, flags: &[&str], says: &str| {
        let (code, out, err) = again(at, flags);
        assert_eq!(code, 0, "{flags:?}: {err}");
        let first = out.lines().next().unwrap();
        assert!(first.starts_with("tyr webui: already serving "), "{out}");
        assert!(first.ends_with(says), "{out}");
        assert!(out.contains("/auth?code="), "{out}");
    };
    const WRITES: &str = "and it changes files: stop it (Ctrl+C) and start again with --readonly";
    let web = ["webui", "--no-open", "--port", "0"];
    {
        let s = start(d.path(), runtime.path(), &web, 2);
        let port = port_of(&s.lines[0]);
        refused(d.path(), &["webui", "--readonly"], port, WRITES);
        let other = if port == 5000 { "5001" } else { "5000" };
        let why = format!(
            "and it is on port {port}: stop it (Ctrl+C) and start again with --port {other}"
        );
        refused(d.path(), &["webui", "--port", other], port, &why);
        opened(d.path(), &["webui", "SW-BRK-1"], "/");
        opened(d.path(), &["webui", "--port", &port.to_string()], "/");
    }
    {
        let args = [&web[..], &["--readonly", "--mcp"]].concat();
        let _s = start(d.path(), runtime.path(), &args, 4);
        opened(d.path(), &["webui"], "/ (read-only)");
        let same = ["webui", "--readonly", "--mcp", "--mcp-readonly"];
        opened(d.path(), &same, "/ (read-only)");
    }
    // Served in its own directory, where it may be changed.
    mark_readonly(d.path());
    let customer = d.top().join("brake-customer-reqs");
    let s = start(&customer, runtime.path(), &web, 2);
    let from_here = ["--project", "brake-customer-reqs", "webui"];
    let r = tyr_env(d.path(), &[&from_here[..], &["--no-open"]].concat(), &env);
    assert_eq!(r.code, 2, "{}", r.stdout);
    let why = format!("http://127.0.0.1:{}/, {WRITES}\n", port_of(&s.lines[0]));
    assert!(r.stderr.ends_with(&why), "{}", r.stderr);
    opened(&customer, &["webui"], "/");
}

/// <tyr-item id="397ef23b-506f-4ea1-a91f-9581b6ba6bc0" type="integrationtest">
/// `init` with `force` is refused over MCP over HTTP and by the web UI's API of a server that
/// writes, for the model and with `index`, naming `tyr_edit_model`, or the command, as the way to
/// change the model, and writes nothing; so is a list of arguments, which names none. No tool lists `force` for it.
/// <tyr-link type="verifies" target="e7ce328a-539f-4072-b913-98b6b0976f98"></tyr-link>
/// </tyr-item>
#[test]
fn a_server_never_starts_a_model_over() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let before = files_under(d.top());
    let (_s, port, token, web) = webui_with_mcp(d.path(), runtime.path(), &["--write-externals"]);
    let mcp = Mcp::open(port, &token);
    for call in [
        json!({"force": true}),
        json!({"force": true, "index": "requirements"}),
        json!({"force": true, "project": "brake-customer-reqs"}),
    ] {
        let r = mcp.call("tyr_init", call.clone());
        let e = &r["structuredContent"]["error"];
        assert_eq!(e["kind"], "not-allowed", "{r}");
        let why = e["message"].as_str().unwrap();
        assert!(
            why.contains("a person's decision") && why.contains("tyr_edit_model"),
            "{why}"
        );
        let (status, answer) = web_op(port, &web, "init", &call);
        assert_eq!(status, 422, "{answer}");
        assert!(answer.contains("tyr model --replace"), "{answer}");
    }
    // Nor by arguments given as a list, which name none; gaps are not accepted so either.
    for (op, call) in [
        ("init", json!([true])),
        (
            "known_gaps",
            json!([[], ["verifies"], [], true, "Because."]),
        ),
    ] {
        let (status, answer) = web_op(port, &web, op, &call);
        assert_eq!(status, 400, "{answer}");
        assert!(answer.contains("not a JSON object"), "{answer}");
    }
    let all = mcp.request("tools/list", json!({}));
    let init = (all["tools"].as_array().unwrap().iter()).find(|t| t["name"] == "tyr_init");
    let takes = &init.unwrap()["inputSchema"]["properties"];
    assert!(
        takes["index"].is_object() && takes["force"].is_null(),
        "{takes}"
    );
    assert!(files_under(d.top()) == before);
}

/// <tyr-item id="ae9edc14-6876-4e61-b588-ee2d9ac4f532" type="integrationtest" runs_on="linux">
/// The MCP endpoint of `tyr tui --mcp`, started in a terminal, writes nothing with `--readonly` nor
/// with `--mcp-readonly`: no tool that writes is offered, each is refused as read-only, and no
/// file changes. Without them `tyr_set` writes.
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// <tyr-link type="verifies" target="1d0f7da4-f404-44d2-9a74-94f90d7cd78d"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[cfg(feature = "tui")]
#[test]
fn the_terminal_uis_assistant_only_reads() {
    for (flag, writes_too) in [("--readonly", false), ("--mcp-readonly", false), ("", true)] {
        let d = example();
        let before = files_under(d.top());
        let runtime = tempfile::tempdir().unwrap();
        let run = format!("stty cols 120 rows 40; exec '{EXE}' tui --mcp --no-mouse {flag}");
        // A terminal of its own, from util-linux.
        let child = tyr_core::vcs::command_outside_repository("script")
            .args(["-qec", &run, "/dev/null"])
            .current_dir(d.path())
            .env("TERM", "xterm")
            .env(
                "TYR_CONFIG",
                d.path().join(".no-user-config/tyr-config.yml"),
            )
            .env("TYR_RUNTIME_DIR", runtime.path().join("tyr"))
            .env("TYR_STATE_DIR", common::state_dir())
            .env_remove("TYR_MCP_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(child) = child else {
            eprintln!("script is not installed: skipped");
            return;
        };
        let _s = Running {
            child,
            lines: Vec::new(),
        };
        let of = |name: &str| {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
            loop {
                let found = (std::fs::read_dir(runtime.path().join("tyr"))
                    .into_iter()
                    .flatten())
                .flatten()
                .find(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    n.starts_with(name) && (n.ends_with(".json") || n.ends_with(".token"))
                });
                if let Some(e) = found {
                    return std::fs::read_to_string(e.path()).unwrap();
                }
                assert!(
                    std::time::Instant::now() < until,
                    "{name}: never registered"
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        let about: Value = serde_json::from_str(&of("ui-")).unwrap();
        let port = about["port"].as_u64().unwrap() as u16;
        let mcp = Mcp::open(port, of("mcp-").trim());
        if writes_too {
            let r = mcp.call("tyr_set", json!({"item": "SW-BRK-1", "title": "Written"}));
            assert_ne!(r["isError"], true, "{r}");
            continue;
        }
        assert_eq!(tools(&mcp).1, Vec::<String>::new(), "{flag}");
        for (op, call) in writes() {
            let r = mcp.call(&format!("tyr_{op}"), call);
            let kind = &r["structuredContent"]["error"]["kind"];
            assert_eq!(kind, "read-only", "{flag} {op}: {r}");
        }
        assert!(files_under(d.top()) == before, "{flag}: written");
    }
}
