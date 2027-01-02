//! The MCP server: only in a build with it (feature `mcp`).
#![cfg(feature = "mcp")]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

use common::*;
use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
    /// The server's answer to `initialize`.
    info: Value,
}

impl Client {
    fn start(dir: &std::path::Path, readonly: bool) -> Client {
        Client::start_with(dir, if readonly { &["--readonly"] } else { &[] })
    }

    fn start_with(dir: &std::path::Path, flags: &[&str]) -> Client {
        Client::start_env(dir, flags, &[])
    }

    fn start_env(dir: &std::path::Path, flags: &[&str], env: &[(&str, &str)]) -> Client {
        let mut cmd = tyr_core::vcs::command_outside_repository(EXE);
        cmd.arg("-C").arg(dir).arg("mcp").args(flags);
        cmd.env("TYR_STATE_DIR", common::state_dir());
        cmd.envs(env.iter().copied());
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client {
            child,
            stdin,
            stdout,
            next: 0,
            info: Value::Null,
        };
        let init = c.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
        );
        assert_eq!(init["serverInfo"]["name"], "tyr");
        c.info = init;
        c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        c
    }

    fn send(&mut self, v: Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "server closed"
            );
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == id {
                return v["result"].clone();
            }
        }
    }

    fn tools(&mut self) -> Vec<String> {
        self.request("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name": name, "arguments": args}))
    }
}

/// The tools that come from the operations: the server's own, `tyr_guide` and `tyr_point`
/// (the UI's, with the `webui` feature), last, checked and left out.
fn operation_tools(mut tools: Vec<String>) -> Vec<String> {
    if cfg!(feature = "webui") {
        assert_eq!(tools.pop().as_deref(), Some("tyr_point"));
    }
    assert_eq!(tools.pop().as_deref(), Some("tyr_guide"));
    tools
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// <tyr-item id="0c2845d9-ed1c-4be7-80db-55fe23c92bb2" type="integrationtest">
/// The MCP server's tools match the CLI and report errors as tool errors with a kind;
/// `tyr_link` takes `unreviewed`, which `tyr_unlink` does not; `tyr_check` takes
/// `unscanned`.
/// <tyr-link type="verifies" target="b871e9fa-e97a-44a2-b1d2-be741cda3ec3"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// <tyr-link type="verifies" target="0649049f-6c02-47b5-addd-a54162fe25dc"></tyr-link>
/// <tyr-link type="verifies" target="4e032bad-5c82-4203-a4cc-806ecb70e3fc"></tyr-link>
/// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
/// </tyr-item>
#[test]
fn read_write_server() {
    let d = example();
    let mut c = Client::start(d.path(), false);
    assert_eq!(
        operation_tools(c.tools()),
        [
            "tyr_init",
            "tyr_model",
            "tyr_edit_model",
            "tyr_check",
            "tyr_info",
            "tyr_coverage",
            "tyr_events",
            "tyr_projects",
            "tyr_list",
            "tyr_show",
            "tyr_doc",
            "tyr_trace",
            "tyr_impact",
            "tyr_report",
            "tyr_log",
            "tyr_diff",
            "tyr_create",
            "tyr_set",
            "tyr_edit_doc",
            "tyr_link",
            "tyr_unlink",
            "tyr_ref",
            "tyr_obsolete",
            "tyr_delete",
            "tyr_move",
            "tyr_review",
            "tyr_pins",
            "tyr_assign_ids"
        ]
    );

    // One tool per operation of the registry.
    let schema = tyr(d.path(), &["schema"]).json();
    let ops: Vec<String> = schema["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| format!("tyr_{}", o["name"].as_str().unwrap()))
        // The user's own: an assistant points at items instead.
        .filter(|n| n != "tyr_pin" && n != "tyr_unpin")
        // A person's decision.
        .filter(|n| n != "tyr_known_gaps")
        .collect();
    assert_eq!(operation_tools(c.tools()), ops);

    // tyr_list returns the same items as `tyr list --format json`.
    let r = c.call("tyr_list", json!({"query": "asil == \"D\""}));
    let cli = tyr(
        d.path(),
        &["list", "-q", "asil == \"D\"", "--format", "json"],
    )
    .json();
    assert_eq!(r["structuredContent"], cli);
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("SW-BRK-1")
    );

    // And sorts as it does.
    let r = c.call("tyr_list", json!({"sort": ["-asil", "key"], "limit": 3}));
    let cli = tyr(
        d.path(),
        &[
            "list",
            "--sort=-asil,key",
            "--limit",
            "3",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(r["structuredContent"], cli);
    assert_eq!(cli["items"][0]["key"], "SW-BRK-1", "{cli}");

    // Paths are relative to the project root.
    let r = c.call("tyr_list", json!({"paths": ["requirements/system"]}));
    let keys: Vec<&str> = r["structuredContent"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["SYS-BRK-1", "SYS-BRK-2"], "{r}");
    assert_eq!(
        r["structuredContent"]["scope"],
        json!(["requirements/system/"])
    );
    let r = c.call("tyr_info", json!({"paths": ["nope"]}));
    assert_eq!(r["isError"], true, "{r}");
    // Coverage takes the same arguments as the command line.
    let r = c.call(
        "tyr_coverage",
        json!({"rules": ["verifies"], "types": ["sw_req"], "summary": true}),
    );
    let rules = r["structuredContent"]["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 1, "{r}");
    assert_eq!(rules[0]["link"], "verifies");
    assert!(rules[0].get("uncovered").is_none(), "{r}");
    let r = c.call("tyr_coverage", json!({"rules": ["frob"]}));
    assert_eq!(r["isError"], true, "{r}");

    let r = c.call("tyr_create", json!({"type": "test", "file": "tests/test_new.py", "title": "New", "link": ["verifies=SW-BRK-2"]}));
    assert_eq!(r["isError"], false, "{r}");
    let id = r["structuredContent"]["id"].as_str().unwrap().to_string();
    let r = c.call("tyr_link", json!({"from": id, "to": "SYS-BRK-2"}));
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call("tyr_check", json!({}));
    assert_eq!(r["structuredContent"]["ok"], true, "{r}");
    let r = c.call(
        "tyr_unlink",
        json!({"from": id, "link_type": "verifies", "to": "SYS-BRK-2"}),
    );
    assert_eq!(r["structuredContent"]["changed"], true, "{r}");
    // A link brought in as needing a review: no fingerprint, unreviewed until reviewed.
    let r = c.call(
        "tyr_link",
        json!({"from": id, "to": "SYS-BRK-2", "unreviewed": true}),
    );
    let res = &r["structuredContent"];
    assert!(
        res["unreviewed"] == true && res.get("reviewed").is_none(),
        "{r}"
    );
    let r = c.call("tyr_check", json!({}));
    assert!(r.to_string().contains("unreviewed-link"), "{r}");
    std::fs::write(
        d.path().join("tests/extra.inc"),
        "// <tyr-item type=\"test\">\n",
    )
    .unwrap();
    let r = c.call("tyr_check", json!({"unscanned": true}));
    let diags = r["structuredContent"]["diagnostics"].as_array().unwrap();
    assert!(
        diags
            .iter()
            .any(|d| d["code"] == "unscanned-tag" && d["file"] == "tests/extra.inc"),
        "{r}"
    );
    // Only link takes it: unlink's arguments are the link's ends and type.
    let ops = &schema["operations"];
    let args = |name: &str| {
        ops.as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == name)
            .unwrap()["args"]["properties"]
            .clone()
    };
    assert!(args("link")["unreviewed"].is_object());
    assert!(args("unlink").get("unreviewed").is_none());

    // Errors are tool errors with the CLI's message.
    let r = c.call("tyr_show", json!({"item": "nope"}));
    assert_eq!(r["isError"], true);
    assert_eq!(r["structuredContent"]["error"]["kind"], "not-found", "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("no item matches")
    );
    let r = c.call(
        "tyr_create",
        json!({"type": "note", "file": "../escape.md"}),
    );
    assert_eq!(r["isError"], true);
    assert_eq!(
        r["structuredContent"]["error"]["kind"], "not-allowed",
        "{r}"
    );
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("outside the project root")
    );
    assert!(!d.path().parent().unwrap().join("escape.md").exists());
}

/// <tyr-item id="b3b80544-249b-4d49-a1f4-8bd0d6443108" type="integrationtest">
/// The read-only MCP server offers only read tools and refuses a call of every tool that
/// writes, `tyr_review` among them; no file changes.
/// <tyr-link type="verifies" target="3b349e56-e393-4539-a85f-d0f388fd3743"></tyr-link>
/// <tyr-link type="verifies" target="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn readonly_server() {
    let d = example();
    let mut c = Client::start(d.path(), true);
    assert_eq!(
        operation_tools(c.tools()),
        [
            "tyr_model",
            "tyr_check",
            "tyr_info",
            "tyr_coverage",
            "tyr_events",
            "tyr_projects",
            "tyr_list",
            "tyr_show",
            "tyr_doc",
            "tyr_trace",
            "tyr_impact",
            "tyr_report",
            "tyr_log",
            "tyr_diff",
            "tyr_pins"
        ]
    );
    let r = c.call("tyr_create", json!({"type": "note", "file": "x.md"}));
    assert_eq!(r["isError"], true);
    assert_eq!(r["structuredContent"]["error"]["kind"], "read-only", "{r}");
    assert!(!d.path().join("x.md").exists());
    let r = c.call("tyr_review", json!({"items": ["."]}));
    assert_eq!(r["structuredContent"]["error"]["kind"], "read-only", "{r}");
    let r = c.call("tyr_model", json!({}));
    assert_eq!(r["structuredContent"]["items"][0]["name"], "sys_req");
    let before = files_under(d.top());
    for (op, args) in writes() {
        let r = c.call(&format!("tyr_{op}"), args);
        assert_eq!(
            r["structuredContent"]["error"]["kind"], "read-only",
            "{op}: {r}"
        );
    }
    assert!(files_under(d.top()) == before);
}

/// <tyr-item id="012ba721-ed49-45b3-9eea-e3cdf4fc61cf" type="integrationtest">
/// An MCP server started in the directory of a `tyr-index.yaml` serves the project it
/// names: its tools read and write that project with paths relative to its root.
/// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
/// <tyr-link type="verifies" target="6b4ed0c4-364e-4ac7-a293-8dd583a733a4"></tyr-link>
/// </tyr-item>
#[test]
fn serves_the_project_an_index_names() {
    let d = example();
    std::fs::write(d.top().join("tyr-index.yaml"), "projects: [brake]\n").unwrap();
    let mut c = Client::start(d.top(), false);
    let r = c.call("tyr_list", json!({"type": ["sys_req"]}));
    assert_eq!(
        r["structuredContent"]["items"][0]["key"], "SYS-BRK-1",
        "{r}"
    );
    let r = c.call(
        "tyr_create",
        json!({"type": "note", "file": "notes/new.md", "title": "New"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert!(d.path().join("notes/new.md").is_file());
    assert!(!d.top().join("notes").exists());
}

/// <tyr-item id="858345de-8a54-4a10-bb9e-31bcdce78b26" type="integrationtest">
/// `tyr_init` with `index` writes the index in the server's directory and a starter model
/// in the directory it names, both in its result; the other tools then work in that
/// project, and `tyr_init` beside the index is refused.
/// <tyr-link type="verifies" target="ddc4291b-c8b2-4549-9795-4196bfefebf2"></tyr-link>
/// <tyr-link type="verifies" target="6b4ed0c4-364e-4ac7-a293-8dd583a733a4"></tyr-link>
/// </tyr-item>
#[test]
fn init_an_index_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    let mut c = Client::start(&top, false);
    let r = c.call("tyr_init", json!({"index": "software/reqs"}));
    assert_eq!(r["isError"], false, "{r}");
    let s = &r["structuredContent"];
    let model = top.join("software").join("reqs").join("tyr-model.yaml");
    assert_eq!(s["path"], model.display().to_string(), "{r}");
    assert_eq!(s["index"], top.join("tyr-index.yaml").display().to_string());
    assert_eq!(s["opens"], "software/reqs");
    let r = c.call(
        "tyr_create",
        json!({"type": "sys_req", "file": "reqs/system.md", "title": "First", "fields": {"key": "REQ-SYS-#"}}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert!(top.join("software/reqs/reqs/system.md").is_file());
    let r = c.call("tyr_init", json!({}));
    assert_eq!(r["structuredContent"]["error"]["kind"], "conflict", "{r}");
}

/// <tyr-item id="a0e48fbc-0efc-43a9-a915-d193eac94754" type="integrationtest">
/// Over MCP, where no model is found the error names the projects below with the tools:
/// `tyr_check` on a server started there and `tyr_init` with `index`, not shell commands.
/// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
/// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
/// </tyr-item>
#[test]
fn projects_below_are_named_with_tools() {
    let d = example();
    let mut c = Client::start(d.top(), false);
    let r = c.call("tyr_list", json!({}));
    assert_eq!(r["isError"], true, "{r}");
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("open one with `tyr_check` on `tyr -C ")
            // The directory is in quotes where the temporary one needs them.
            && (text.replace("brake' mcp", "brake mcp")).contains(
                "brake mcp`, or write tyr-index.yaml to open one from here with \
                 `tyr_init (index: brake)`"
            ),
        "{text}"
    );
    assert!(!text.contains("check`, or"), "{text}");
}

/// <tyr-item id="c7baaa0c-b694-4b34-aa31-df770a5f865c" type="integrationtest">
/// In a directory without a model the read-write MCP server starts, says so in its
/// instructions, answers other tools with a message naming `init`, describes the model file
/// with `tyr_model` and `schema`, and starts a project with `tyr_init` that the other tools
/// then work in; the read-only server refuses to start there.
/// <tyr-link type="verifies" target="e7ce328a-539f-4072-b913-98b6b0976f98"></tyr-link>
/// </tyr-item>
#[test]
fn start_a_project_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let mut c = Client::start(d.path(), false);
    let info = c.info.clone();
    assert!(
        info["instructions"]
            .as_str()
            .unwrap()
            .contains("call tyr_init"),
        "{info}"
    );
    let r = c.call("tyr_list", json!({}));
    assert_eq!(r["isError"], true);
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("`init` creates one"),
        "{r}"
    );
    let r = c.call("tyr_model", json!({"schema": true}));
    assert_eq!(r["structuredContent"]["title"], "tyr-model.yaml", "{r}");
    assert!(r["structuredContent"]["$defs"]["LinkType"].is_object());

    let r = c.call("tyr_init", json!({}));
    assert_eq!(r["isError"], false, "{r}");
    assert!(d.path().join("tyr-model.yaml").is_file());
    let r = c.call("tyr_init", json!({}));
    assert_eq!(r["structuredContent"]["error"]["kind"], "conflict", "{r}");
    let r = c.call("tyr_model", json!({}));
    assert_eq!(r["structuredContent"]["items"][0]["name"], "sys_req", "{r}");
    let r = c.call(
        "tyr_create",
        json!({"type": "sys_req", "file": "reqs/system.md", "title": "First", "text": "The system shall start.", "fields": {"key": "REQ-SYS-#"}}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call("tyr_list", json!({}));
    assert_eq!(r["structuredContent"]["items"][0]["title"], "First", "{r}");
    drop(c);

    // A read-only server could do nothing here: it does not start.
    let e = tempfile::tempdir().unwrap();
    let out = tyr_core::vcs::command_outside_repository(EXE)
        .arg("-C")
        .arg(e.path())
        .args(["mcp", "--readonly"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("`init` creates one"));
}

/// <tyr-item id="d81f4c67-0e2a-4d95-b7c3-3a5b9f12e864" type="integrationtest">
/// Over MCP an argument a tool does not take is refused by name, and nothing is written;
/// so do the server's own tools, down to the names of a place. `project` goes with every
/// tool, as before.
/// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
/// </tyr-item>
#[test]
fn unknown_arguments_are_refused() {
    let d = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read(&file).unwrap();
    let mut c = Client::start(d.path(), false);
    let mut tools = vec![
        (
            "tyr_move",
            json!({"items": ["SW-BRK-1"], "file": "requirements/software/b.md"}),
            "There are items, query, ",
        ),
        (
            "tyr_list",
            json!({"limitt": 3}),
            "unknown argument 'limitt'; did you mean 'limit'?",
        ),
        (
            "tyr_guide",
            json!({"sections": "all"}),
            "unknown argument 'sections'; did you mean 'section'?",
        ),
    ];
    if cfg!(feature = "webui") {
        tools.push((
            "tyr_point",
            json!({"item": "SW-BRK-1", "mesage": "Look"}),
            "unknown argument 'mesage'; did you mean 'message'?",
        ));
        tools.push((
            "tyr_point",
            json!({"targets": [{"kind": "item", "item": "SW-BRK-1", "nota": "Look"}]}),
            "place 1 (item): unknown argument 'nota'; did you mean 'note'?",
        ));
    }
    for (tool, args, says) in tools {
        let r = c.call(tool, args);
        assert_eq!(r["isError"], true, "{r}");
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(says), "{tool}: {text}");
    }
    assert_eq!(std::fs::read(&file).unwrap(), before);
    let id = "tyr/brake-example";
    let r = c.call("tyr_show", json!({"item": "SW-BRK-1", "project": id}));
    assert_eq!(r["isError"], false, "{r}");
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d05" type="integrationtest">
/// `tyr_create` with `like` alone writes the item after that one, and with `items` each may be
/// like another, also like one made in the same call; the answer gives what was taken as data
/// and its commands as tools. `like` around a list is refused, and nothing written.
/// With `prose` a piece is split off the original, once.
/// <tyr-link type="verifies" target="cd9361b6-be87-4132-b775-186cc5e12726"></tyr-link>
/// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
/// </tyr-item>
#[test]
fn create_like_over_mcp() {
    let d = example();
    let file = "requirements/software/brake-sw.md";
    let was = read(d.path(), file);
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"like": "SW-BRK-1", "items": [{"title": "A"}]}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(read(d.path(), file), was);
    let r = c.call(
        "tyr_create",
        json!({"like": "SW-BRK-1", "title": "Warn early"}),
    );
    let made = &r["structuredContent"];
    assert_eq!(made["place"]["after"], "SW-BRK-1", "{r}");
    let like = &made["like"];
    assert_eq!(
        like["fields"],
        json!({"asil": "D", "latency_ms": "10"}),
        "{r}"
    );
    assert_eq!(like["links"][0]["review"], true, "{r}");
    assert_eq!(
        like["left_out"],
        json!([{"name": "status", "why": "decided"}]),
        "{r}"
    );
    let point = like["hint"].as_str().unwrap();
    assert!(
        point.contains("`tyr_link (1cb97a70, SW-BRK-3, instead_of: SW-BRK-1)`")
            && point.contains("`tyr_link (1cb97a70, verifies, SW-BRK-3, unreviewed: true)`"),
        "{point}"
    );
    let r = c.call(
        "tyr_create",
        json!({"items": [
            {"like": "SW-BRK-2", "title": "One", "fields": {"asil": "A"}},
            {"like": "SW-BRK-4", "title": "Two"}
        ]}),
    );
    let made = &r["structuredContent"]["created"];
    assert_eq!(made[1]["place"]["after"], "SW-BRK-4", "{r}");
    assert_eq!(made[1]["like"]["fields"], json!({"asil": "A"}), "{r}");

    // A piece of its text, once: a second call finds it no more.
    let piece = "> [!WARNING]\n> ASIL D: a change to this budget needs a safety review.";
    let args = json!({"like": "SW-BRK-1", "prose": piece, "title": "Review the budget"});
    let r = c.call("tyr_create", args.clone());
    let split = &r["structuredContent"]["like"]["split"];
    assert_eq!(split["to_review"], 1, "{r}");
    assert_eq!(split["own_to_review"], 1, "{r}");
    assert_eq!(
        split["own_hint"], "one that no longer fits: `tyr_unlink (SW-BRK-1, refines, SYS-BRK-1)`",
        "{r}"
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("`tyr_review (SW-BRK-1, list: true)`"),
        "{text}"
    );
    assert!(!split["text"].as_str().unwrap().contains("WARNING"), "{r}");
    let was = read(d.path(), file);
    assert_eq!(was.matches(piece).count(), 1);
    let r = c.call("tyr_create", args);
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(read(d.path(), file), was);
}

/// <tyr-item id="4f1c2a7e-5b3d-4e8a-9c6f-2d7b1e0a9c41" type="integrationtest">
/// One `tyr_create` call with `items` writes them in order with counting keys and fields as
/// an object, links to an item of the same call, keeps the level of a title given as a
/// heading in the text, and on an error creates none and names the item.
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// </tyr-item>
#[test]
fn create_many_in_one_call() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n      - {name: why, type: string}\nlinks:\n  - {name: refines, from: req, to: req}\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "items": [
            {"title": "One", "fields": {"why": "a=b, said the customer"}},
            {"title": "Two", "link": ["refines=R-1"]},
            {"title": "Three", "field": ["key=R-#"]}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let made = r["structuredContent"]["created"].as_array().unwrap();
    let keys: Vec<&str> = made.iter().map(|m| m["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["R-1", "R-2", "R-3"], "{r}");
    let r = c.call("tyr_list", json!({"select": ["key", "title", "why"]}));
    let rows = &r["structuredContent"]["rows"];
    assert_eq!(
        rows[0],
        json!(["R-1", "One", "a=b, said the customer"]),
        "{r}"
    );
    assert_eq!(rows[2][1], "Three");
    let r = c.call("tyr_trace", json!({"item": "R-2"}));
    assert!(r.to_string().contains("R-1"), "{r}");
    // A title given as a heading in the text keeps its level under its section.
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "h.md", "items": [
            {"heading": "### Brakes", "text": "#### Hold\n\nIt holds."}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let text = std::fs::read_to_string(d.path().join("h.md")).unwrap();
    assert!(
        text.starts_with("### Brakes\n") && text.contains("#### Hold\n\nIt holds.\n"),
        "{text}"
    );

    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "items": [
            {"title": "Four"},
            {"title": "Five", "field": ["nope=1"]}
        ]}),
    );
    assert_eq!(r["isError"], true, "{r}");
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(
        msg.contains("item 2 of 2") && msg.ends_with("; nothing was changed"),
        "{msg}"
    );
    let text = std::fs::read_to_string(d.path().join("r.md")).unwrap();
    assert!(text.contains("Three") && !text.contains("Four"), "{text}");

    // A key the pattern cannot number by itself: the message names the PREFIX-# form.
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-[A-Z]+-\\d+'}, required: true, unique: true}\n      - {name: why, type: string}\n",
    )
    .unwrap();
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "s.md", "title": "Six"}),
    );
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(msg.contains("PREFIX-#"), "{msg}");
    // A key that may be left out: the answer says how to add one, naming the tool, and
    // `set` takes `#` as `create` does.
    let model = std::fs::read_to_string(d.path().join("tyr-model.yaml")).unwrap();
    let optional = model.replace("required: true, ", "");
    std::fs::write(d.path().join("tyr-model.yaml"), optional).unwrap();
    let r = c.call(
        "tyr_create",
        json!({"items": [{"type": "req", "file": "n.md", "title": "Seven", "fields": {"key": "R-N-7"}},
            {"type": "req", "file": "n.md", "title": "Eight"}]}),
    );
    let made = &r["structuredContent"]["created"];
    assert!(made[0].get("no_key").is_none(), "{r}");
    let id = made[1]["id"].as_str().unwrap()[..8].to_string();
    let how = format!("no key: `tyr_set ({id}, key=R-N-#)` gives it the next free one");
    assert_eq!(made[1]["no_key"], how, "{r}");
    assert!(
        r["content"][0]["text"].as_str().unwrap().contains(&how),
        "{r}"
    );
    let r = c.call("tyr_set", json!({"item": id, "fields": {"key": "R-N-#"}}));
    assert_eq!(r["structuredContent"]["item"]["key"], "R-N-8", "{r}");
    std::fs::write(d.path().join("tyr-model.yaml"), &model).unwrap();
    // A title keeps its characters, and is given as written where that differs.
    let r = c.call(
        "tyr_set",
        json!({"item": "R-2", "title": r"Range \+4 [°C]"}),
    );
    assert_eq!(r["structuredContent"]["changed"][0]["new"], "Range +4 [°C]");
    let r = &c.call("tyr_show", json!({"item": "R-2"}))["structuredContent"];
    assert_eq!(r["title"], "Range +4 [°C]", "{r}");
    assert_eq!(r["title_source"], r"Range \+4 [°C]", "{r}");
    // set takes fields as an object too.
    let r = c.call("tyr_set", json!({"item": "R-1", "fields": {"why": "x=y"}}));
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call("tyr_show", json!({"item": "R-1"}));
    assert!(r.to_string().contains("x=y"), "{r}");
    // Several text edits in one call, with the changed lines.
    let r = c.call(
        "tyr_set",
        json!({"item": "R-1", "edits": [{"replace": "One", "with": "Uno"}, {"replace": "Uno", "with": "Eins"}]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert!(
        r["structuredContent"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l
                .as_str()
                .is_some_and(|l| l.starts_with('+') && l.contains("Eins"))),
        "{r}"
    );
}

/// <tyr-item id="bbf88729-275e-4481-8338-a98834339c40" type="integrationtest">
/// One `tyr_create` call with `items` that each have `prose` makes items of a document's
/// text in one write, keys counting down the document, the wording unchanged; one
/// `tyr_delete` with `keep_text` gives the document back as it was.
/// <tyr-link type="verifies" target="f7e0d976-16ef-4dda-9327-eac251e976d3"></tyr-link>
/// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
/// </tyr-item>
#[test]
fn items_of_a_documents_text_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n",
    )
    .unwrap();
    let legacy = "# Spec\n\n## One\n\nIt shall a.\n\n## Two\n\nIt shall b.\n";
    std::fs::write(d.path().join("spec.md"), legacy).unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "spec.md", "items": [
            {"prose": "## Two\n\nIt shall b.", "fields": {"key": "R-#"}},
            {"prose": "## One\n\nIt shall a.", "fields": {"key": "R-#"}}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let made = r["structuredContent"]["created"].as_array().unwrap();
    let keys: Vec<&str> = made.iter().map(|m| m["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["R-2", "R-1"], "{r}");
    let text = std::fs::read_to_string(d.path().join("spec.md")).unwrap();
    let words: Vec<&str> = (text.lines())
        .filter(|l| !l.contains("tyr") && !l.starts_with("```") && !l.is_empty())
        .collect();
    assert_eq!(
        words,
        ["# Spec", "## One", "It shall a.", "## Two", "It shall b."]
    );
    let r = c.call("tyr_list", json!({"select": ["key", "title"]}));
    assert_eq!(
        r["structuredContent"]["rows"][0],
        json!(["R-1", "One"]),
        "{r}"
    );
    // Turned back into text, the document is as it was.
    let r = c.call(
        "tyr_delete",
        json!({"items": ["R-1", "R-2"], "keep_text": true}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"]["kept"][1]["heading"], "## Two",
        "{r}"
    );
    let text = std::fs::read_to_string(d.path().join("spec.md")).unwrap();
    assert_eq!(text, legacy);
}

/// <tyr-item id="73168193-62fe-4ba8-bb2e-ab75c0e72c61" type="integrationtest">
/// Over MCP, `tyr_create` with `items` of a long document's text answers, looked at with
/// `check` and written, with the first 40 texts left out between them and how many more, in an
/// answer that is not cut; with `check` the server that may not write answers too, and the
/// file is as it was.
/// <tyr-link type="verifies" target="a690e053-74bf-4709-b994-1f1336eeb492"></tyr-link>
/// </tyr-item>
#[test]
fn a_long_document_says_what_was_left_out() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("spec.md");
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true}\n",
    )
    .unwrap();
    let long: String = (1..=300)
        .map(|k| format!("R-{k} The lamp shall {}.\n\n", "light up again ".repeat(8)))
        .collect();
    std::fs::write(&file, &long).unwrap();
    let texts: Vec<&str> = long.trim_end().split("\n\n").collect();
    // Every third, as an assistant that takes the ones it saw.
    let items: Vec<Value> = (texts.iter().step_by(3))
        .map(|t| json!({"prose": t, "fields": {"key": "R-#"}}))
        .collect();
    let mut args = json!({"type": "req", "file": "spec.md", "items": items, "check": true});
    let said = |r: &Value| {
        assert_eq!(r["isError"], false, "{r}");
        let r = &r["structuredContent"];
        assert_eq!(r["created"].as_array().unwrap().len(), 100);
        assert_eq!(r["created"][1]["number"], "R-4", "{r}");
        assert_eq!(r["left_out"].as_array().unwrap().len(), 40);
        assert_eq!(
            (&r["left_out_more"], &r["around"]),
            (&json!(158), &json!(2))
        );
        assert!(
            r["left_out"][0]["text"]
                .as_str()
                .unwrap()
                .starts_with("R-2 The")
        );
        r["checked"].clone()
    };
    for write in [false, true] {
        let mut c = Client::start(d.path(), !write);
        assert_eq!(said(&c.call("tyr_create", args.clone())), true);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), long);
        if write {
            args["check"] = false.into();
            assert!(said(&c.call("tyr_create", args.clone())).is_null());
            assert!(
                std::fs::read_to_string(&file)
                    .unwrap()
                    .contains("<tyr-item")
            );
        }
    }
}

/// <tyr-item id="e2b8f05a-6c1d-4a37-9f42-7d3c0b5e8a16" type="integrationtest">
/// `tyr_create {file, line}` puts an item above the code at that line of a source file and
/// returns the code below it; with `items`, the later ones follow the first, and lines of
/// their own mean the file as it was read before the call. With `expected` a line that holds
/// other code by now is refused and no item is written.
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// </tyr-item>
#[test]
fn create_at_a_line_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: test\n").unwrap();
    std::fs::write(
        d.path().join("t.py"),
        "@pytest.mark.slow\ndef test_x():\n    pass\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "test", "file": "t.py", "line": 2, "items": [
            {"title": "One."}, {"title": "Two."}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let made = r["structuredContent"]["created"].as_array().unwrap();
    assert_eq!(made[0]["code_below"], "def test_x", "{r}");
    assert_eq!(made[1]["code_below"], "def test_x", "{r}");
    let text = std::fs::read_to_string(d.path().join("t.py")).unwrap();
    let (one, two) = (text.find("# One.").unwrap(), text.find("# Two.").unwrap());
    assert!(
        one < two && text.ends_with("# </tyr-item>\n@pytest.mark.slow\ndef test_x():\n    pass\n"),
        "{text}"
    );
    let py = "def test_a():\n    pass\n\n\ndef test_b():\n    pass\n";
    std::fs::write(d.path().join("u.py"), py).unwrap();
    let r = c.call(
        "tyr_create",
        json!({"type": "test", "items": [
            {"title": "A.", "file": "u.py", "line": 1}, {"title": "B.", "file": "u.py", "line": 5}
        ]}),
    );
    let made = &r["structuredContent"]["created"];
    assert_eq!(made[0]["code_below"], "def test_a", "{r}");
    assert_eq!(made[1]["code_below"], "def test_b", "{r}");

    // `expected`: the code of the line as read, of the call or of each item; none is written
    // when one is another now.
    let now = "def test_c():\n    pass\n\n\ndef test_a():\n    pass\n";
    std::fs::write(d.path().join("v.py"), now).unwrap();
    for args in [
        json!({"type": "test", "file": "v.py", "line": 1, "expected": "def test_a():", "title": "A."}),
        json!({"type": "test", "file": "v.py", "line": 1, "expected": "def test_a():",
            "items": [{"title": "A."}, {"title": "B."}]}),
        json!({"type": "test", "file": "v.py", "items": [
            {"title": "C.", "line": 1, "expected": "def test_c():"},
            {"title": "A.", "line": 1, "expected": "def test_a():"}
        ]}),
    ] {
        let r = c.call("tyr_create", args);
        let said = r["content"][0]["text"].as_str().unwrap();
        assert!(r["isError"] == true, "{r}");
        assert!(
            said.contains("changed since it was read") && said.contains("line 5 now"),
            "{said}"
        );
        let text = std::fs::read_to_string(d.path().join("v.py")).unwrap();
        assert_eq!(text, now);
    }
    // Never taken and compared with nothing.
    for items in [
        json!([{"title": "A.", "line": 1}]),
        json!([{"title": "A."}]),
    ] {
        let r = c.call(
            "tyr_create",
            json!({"type": "test", "file": "v.py", "expected": "def test_a():", "items": items}),
        );
        let said = r["content"][0]["text"].as_str().unwrap();
        assert!(said.contains("give each item its own"), "{r}");
    }
    // The second line moves with the item written above it.
    let r = c.call(
        "tyr_create",
        json!({"type": "test", "file": "v.py", "items": [
            {"title": "C.", "line": 1, "expected": "def test_c():"},
            {"title": "A.", "line": 5, "expected": "def test_a():"}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
}

/// <tyr-item id="9a3e6c1d-2f4b-4c8e-a7d5-6b1f0e2c3d84" type="integrationtest">
/// Over MCP, hints name tools, diagnostics name their item, `create` without a place is
/// refused, a new item's strict findings are reported and its long opening tag is wrapped.
/// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
/// <tyr-link type="verifies" target="f717bac5-4d24-45e4-8d9b-312f19cc71ad"></tyr-link>
/// </tyr-item>
#[test]
fn messages_an_assistant_can_act_on() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "files:\n  - {name: markdown, line_width: 60}\nitems:\n  - name: req\n    required_words: [shall]\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n      - {name: owner, type: string}\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("old.md"),
        "<tyr-item type=\"req\" key=\"R-9\">\nOld\n</tyr-item>\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_create", json!({"type": "req", "title": "Lost"}));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"].as_str().unwrap().contains("`file`"),
        "{r}"
    );

    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "title": "Brakes", "text": "The brakes stop it.",
               "fields": {"owner": "the chassis and braking team"}}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let findings = r["structuredContent"]["findings"].to_string();
    assert!(findings.contains("shall"), "{r}");
    let file = std::fs::read_to_string(d.path().join("r.md")).unwrap();
    // Each attribute after id and type on a line of its own.
    assert!(file.contains("\n  key=\"R-10\"\n  owner="), "{file}");

    let r = c.call("tyr_check", json!({"strict": true}));
    let diags = r["structuredContent"]["diagnostics"].as_array().unwrap();
    let word = diags
        .iter()
        .find(|d| d["code"] == "missing-required-word" && d["file"] == "r.md")
        .unwrap();
    assert_eq!(word["item"], "R-10", "{r}");
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("`tyr_assign_ids`") && !text.contains("tyr check --fix"),
        "{text}"
    );
}

/// <tyr-item id="77879186-8f96-49cc-9c35-7e375564ba6f" type="integrationtest">
/// A tool's description names the other tools as they are called, and its own arguments as
/// they are; an empty `items` creates nothing and is refused; a list with `select` says how
/// many items it found.
/// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// </tyr-item>
#[test]
fn answers_that_do_not_mislead() {
    let d = example();
    let mut c = Client::start(d.path(), false);
    let list = c.request("tools/list", json!({}));
    let tools = list["tools"].as_array().unwrap();
    let names: Vec<&str> = (tools.iter()).filter_map(|t| t["name"].as_str()).collect();
    for t in tools {
        let own = t["inputSchema"]["properties"].as_object().unwrap();
        let said = t["description"].as_str().unwrap();
        for word in said.split('`').skip(1).step_by(2) {
            assert!(
                own.contains_key(word) || !names.contains(&format!("tyr_{word}").as_str()),
                "{}: `{word}` is a tool: {said}",
                t["name"]
            );
        }
    }
    // Words that are values stay what they are.
    for name in ["tyr_log", "tyr_diff"] {
        let t = tools.iter().find(|t| t["name"] == name).unwrap();
        let fields = &t["inputSchema"]["properties"]["fields"]["description"];
        assert!(!fields.as_str().unwrap().contains("tyr_"), "{fields}");
    }
    let delete = tools.iter().find(|t| t["name"] == "tyr_delete").unwrap();
    assert!(
        delete["description"]
            .as_str()
            .unwrap()
            .contains("source file"),
        "{delete}"
    );

    let r = c.call("tyr_create", json!({"type": "sw_req", "items": []}));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r.to_string().contains("nothing was created"), "{r}");

    let r = c.call("tyr_list", json!({"type": ["sw_req"], "select": ["key"]}));
    assert_eq!(r["structuredContent"]["count"], 2, "{r}");
}

/// <tyr-item id="42e1cce2-54cd-4276-ba4e-0d53753d1dfa" type="integrationtest">
/// On stdio, with `--files` and `--write-externals` too, `tyr_init` with `force` is refused and
/// leaves the model, or the index, as it is, naming `tyr_edit_model`; without a model there, `tyr_init`
/// writes one as before.
/// <tyr-link type="verifies" target="e7ce328a-539f-4072-b913-98b6b0976f98"></tyr-link>
/// </tyr-item>
#[test]
fn an_assistant_never_starts_a_model_over() {
    let d = example();
    let before = files_under(d.top());
    for flags in [&[][..], &["--files"], &["--write-externals"]] {
        let mut c = Client::start_with(d.path(), flags);
        for args in [
            json!({"force": true}),
            json!({"force": true, "index": "requirements"}),
            json!({"force": true, "project": "brake-customer-reqs"}),
        ] {
            let r = c.call("tyr_init", args);
            let e = &r["structuredContent"]["error"];
            assert_eq!(e["kind"], "not-allowed", "{flags:?}: {r}");
            assert_eq!(
                e["message"],
                "nothing was written: writing over a model or an index that is there (`force`) is a \
                 person's decision, on the command line; change the model with `tyr_edit_model \
                 (replace: OLD, with: NEW)`"
            );
        }
    }
    assert!(files_under(d.top()) == before);
    let empty = tempfile::tempdir().unwrap();
    let mut c = Client::start(empty.path(), false);
    let r = c.call("tyr_init", json!({"force": false}));
    assert_ne!(r["isError"], true, "{r}");
    assert!(empty.path().join("tyr-model.yaml").exists());
}

/// <tyr-item id="fa47cc0a-ddec-4166-aa57-8a482accf19d" type="integrationtest">
/// Where a model is there and cannot be read, the MCP server does not say that there is
/// none: its standard error and its instructions give the reason and how to repair it, for a
/// project it needs that is not found, to ask the user where that is. `tyr_init` refuses,
/// names no `force` and leaves the model as it is; repaired as the instructions say, the
/// tools work. With only a project missing, the instructions say to leave the model alone,
/// `tyr_projects` answers, and the other tools fail with the kind `unavailable`.
/// <tyr-link type="verifies" target="e7ce328a-539f-4072-b913-98b6b0976f98"></tyr-link>
/// </tyr-item>
#[test]
fn a_broken_model_is_repaired_not_replaced() {
    let lib = "externals:\n  - {id: demo/lib, uses: {field_types: [level]}}\n";
    let good = "id: demo/app\nitems:\n  - name: req\n";
    let typo = good.replace("items:", "itms:");
    for (model, is, says) in [
        (
            typo.clone(),
            "There is a tyr-model.yaml here, and it cannot be read: ",
            "Repair it with tyr_edit_model (tyr_model {raw: true} shows it); until then the \
             other tools answer with this error. Do not start a new one.",
        ),
        (
            good.to_string() + lib,
            "There is a tyr-model.yaml here, but this project needs the project demo/lib, which \
             tyr can't find on this machine\nGet a copy of it, then say where it is: `tyr \
             projects add demo/lib PATH`\n",
            "Ask the user where it is: the command is theirs to run. Until then tyr_projects \
             answers, and the other tools with this error. Do not change the model for it, and do not start a new one.",
        ),
        (
            good.replace("name: req", "{name: req, files: nope}") + lib,
            "it cannot be read: this project needs the project demo/lib, ",
            "Ask the user where the missing project is: that command is theirs to run. Repair \
             the model's own faults with tyr_edit_model",
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("tyr-model.yaml");
        std::fs::write(&file, &model).unwrap();
        // No client: the server says what it serves, and ends.
        let out = tyr_core::vcs::command_outside_repository(EXE)
            .arg("-C")
            .arg(d.path())
            .arg("mcp")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let served = match says.contains("Do not change the model") {
            true => {
                err.starts_with("tyr mcp: this project needs the project demo/lib, ")
                    && err.contains("\nServing (read-write) on stdio meanwhile")
            }
            false => {
                err.contains("tyr-model.yaml cannot be read: ")
                    && err.contains("; serving it for repair (read-write) on stdio")
            }
        };
        assert!(served && !err.contains("no project"), "{err}");
        let mut c = Client::start(d.path(), false);
        let text = c.info["instructions"].as_str().unwrap().to_string();
        assert!(
            text.contains(is)
                && text.contains(says)
                && text.to_lowercase().contains("do not start a new one.")
                && !text.contains("There is no tyr-model.yaml"),
            "{text}"
        );
        for _ in 0..2 {
            let r = c.call("tyr_init", json!({}));
            assert_eq!(r["isError"], true, "{r}");
            let text = r["content"][0]["text"].as_str().unwrap();
            assert!(
                text.ends_with(
                    "tyr-model.yaml already exists, so nothing was written: change it with \
                     `tyr_edit_model (replace: OLD, with: NEW)`"
                ) && !text.contains("force"),
                "{text}"
            );
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), model);
        let r = c.call("tyr_projects", json!({}));
        let only_missing = says.contains("Do not change the model");
        assert_eq!(r["isError"], !only_missing, "{r}");
        if only_missing {
            let lib = &r["structuredContent"]["projects"][1];
            assert_eq!(lib["id"], "demo/lib", "{r}");
            assert_eq!(lib["takes"], "field types level", "{r}");
            let r = c.call("tyr_check", json!({}));
            assert_eq!(
                r["structuredContent"]["error"]["kind"], "unavailable",
                "{r}"
            );
        }
        if model == typo {
            let r = c.call(
                "tyr_edit_model",
                json!({"replace": "itms:", "with": "items:"}),
            );
            assert_eq!(r["isError"], false, "{r}");
            assert_eq!(c.call("tyr_info", json!({}))["isError"], false);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), good);
        }
    }
}

/// <tyr-item id="5d8b2f3a-7c1e-4a9d-b6e0-3f4a2c1d9e57" type="integrationtest">
/// The server's instructions name the order of work, the batch create, text changes, small
/// answers, review and the longer guide, in under 300 words; with external projects, in file
/// mode, read-only and before there is a model they say what is special there too, in under 500
/// words. `tyr guide` prints the skill
/// without its front matter.
/// <tyr-link type="verifies" target="b839dd54-f52a-41d1-a0a1-ba54bc4a6cf2"></tyr-link>
/// </tyr-item>
#[test]
fn guidance_for_an_assistant() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let c = Client::start(d.path(), false);
    let text = c.info["instructions"].as_str().unwrap();
    for word in [
        "tyr_model first",
        "`items`",
        "replace",
        "group_by",
        "tyr_review",
        "tyr_guide",
    ] {
        assert!(text.contains(word), "{word}: {text}");
    }
    assert!(text.split_whitespace().count() < 300, "{text}");
    assert!(!text.contains("has externals") && !text.contains("in file mode"));
    let linked = tempfile::tempdir().unwrap();
    let model =
        "id: acme/lamp\nexternals:\n  - {id: acme/regs, path: ../regs}\nitems:\n  - name: req\n";
    std::fs::write(linked.path().join("tyr-model.yaml"), model).unwrap();
    let bare = tempfile::tempdir().unwrap();
    let externals = "This project has externals";
    for (dir, flags, modes) in [
        (&linked, &[][..], &[externals][..]),
        (&linked, &["--files"], &[externals, "runs in file mode"]),
        (&linked, &["--readonly"], &[externals, "is read-only"]),
        (&bare, &["--files"], &["tyr_init", "runs in file mode"]),
    ] {
        let more = Client::start_with(dir.path(), flags);
        let text = more.info["instructions"].as_str().unwrap();
        for part in modes.iter().chain(&["tyr_model first", "tyr_guide"]) {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(text.split_whitespace().count() < 500, "{text}");
    }
    // The guide is a prompt, the same text as `tyr guide`.
    let mut c = c;
    let r = c.request("prompts/list", json!({}));
    assert_eq!(r["prompts"][0]["name"], "tyr-guide", "{r}");
    let r = c.request("prompts/get", json!({"name": "tyr-guide"}));
    let prompt = r["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        prompt.starts_with("# Working with requirements in tyr"),
        "{r}"
    );
    drop(c);
    let out = tyr_core::vcs::command_outside_repository(EXE)
        .arg("guide")
        .output()
        .unwrap();
    assert!(out.status.success());
    let guide = String::from_utf8(out.stdout).unwrap();
    assert!(
        guide.starts_with("# Working with requirements in tyr"),
        "{guide}"
    );
    assert!(guide.contains("tyr_create {type, file, items"), "{guide}");
}

/// <tyr-item id="86877782-5a61-4461-93d3-9f51230e4109" type="integrationtest">
/// `tyr_guide` answers without a project and on a read-only server: without `section`, or
/// with an empty one, the introduction and the sections with their sizes, in under 3 kB;
/// with `section` that section as `tyr guide` prints it, named in any letter case or by its
/// heading line, and with `all` the whole guide. An unknown section is refused as not
/// found, naming the sections. The tool is marked read-only and takes no `project`, and
/// file mode's instructions name a section it gives.
/// <tyr-link type="verifies" target="19692e7c-7e74-4bb3-925d-ca9c531d7ff0"></tyr-link>
/// </tyr-item>
#[test]
fn guide_by_section() {
    let out = tyr_core::vcs::command_outside_repository(EXE)
        .arg("guide")
        .output()
        .unwrap();
    let guide = String::from_utf8(out.stdout).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let example = example();
    for (dir, flags) in [
        (empty.path(), &["--files"][..]),
        (example.path(), &["--readonly"][..]),
    ] {
        let mut c = Client::start_with(dir, flags);
        let list = c.request("tools/list", json!({}));
        let tool = (list["tools"].as_array().unwrap().iter())
            .find(|t| t["name"] == "tyr_guide")
            .unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
        let args = tool["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(args.keys().collect::<Vec<_>>(), ["section"]);

        let r = c.call("tyr_guide", json!({}));
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(
            text.len() < 3000
                && guide.starts_with(r["structuredContent"]["intro"].as_str().unwrap()),
            "{r}"
        );
        let sections = r["structuredContent"]["sections"].as_array().unwrap();
        assert!(sections.len() > 5, "{r}");
        for s in sections {
            let title = s["section"].as_str().unwrap();
            assert!(text.contains(&format!("- {title} (")), "{title}: {text}");
            let r = c.call("tyr_guide", json!({"section": title.to_uppercase()}));
            let part = r["content"][0]["text"].as_str().unwrap();
            assert!(part.starts_with(&format!("## {title}\n")), "{r}");
            assert!(guide.contains(part), "{title}");
            assert_eq!(part.len() as u64, s["bytes"], "{title}");
            assert_eq!(
                r["structuredContent"],
                json!({"section": title, "text": part})
            );
        }
        let empty = c.call("tyr_guide", json!({"section": " "}));
        assert_eq!(empty["structuredContent"], r["structuredContent"]);
        let r = c.call("tyr_guide", json!({"section": " ## The model "}));
        assert_eq!(r["structuredContent"]["section"], "The model", "{r}");
        let r = c.call("tyr_guide", json!({"section": "all"}));
        assert_eq!(r["content"][0]["text"], guide, "the whole guide");

        let r = c.call("tyr_guide", json!({"section": "Baking"}));
        assert_eq!(r["isError"], true, "{r}");
        let error = &r["structuredContent"]["error"];
        assert_eq!(error["kind"], "not-found", "{r}");
        for s in sections {
            let title = s["section"].as_str().unwrap();
            assert!(error["message"].as_str().unwrap().contains(title), "{r}");
        }

        if flags == ["--files"] {
            let text = c.info["instructions"].as_str().unwrap();
            let named = (text.split("tyr_guide {section: \"").nth(1))
                .and_then(|t| t.split('"').next())
                .unwrap();
            let r = c.call("tyr_guide", json!({"section": named}));
            assert_ne!(r["isError"], true, "{r}");
        }
    }
}

/// <tyr-item id="d2f6a9c3-5e8b-4f1a-9c7d-0b3e6a2f8d15" type="integrationtest">
/// Over MCP the model is read as written (`raw`) and changed with `tyr_edit_model`: a valid
/// change is written with its comments kept, an invalid one writes nothing and reports
/// every problem, `check` only validates, a broken model can be repaired, and `edits`
/// makes several changes in one call. Turning `review: true` on for a link type with
/// links, the hint says how many are not reviewed yet, the `tyr_review` that lists them
/// and the one that confirms them unread; taking it, or the type, away while a link waits says how
/// many nothing asks to review any more.
/// <tyr-link type="verifies" target="eea5b798-13dc-4ce0-9996-c1792659452c"></tyr-link>
/// </tyr-item>
#[test]
fn change_the_model_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let model = d.path().join("tyr-model.yaml");
    std::fs::write(
        &model,
        "# Levels: one for now.\nitems:\n  - name: req   # a requirement\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_model", json!({"raw": true}));
    assert!(
        r["structuredContent"]["text"]
            .as_str()
            .unwrap()
            .starts_with("# Levels"),
        "{r}"
    );

    let r = c.call(
        "tyr_edit_model",
        json!({"replace": "  - name: req   # a requirement\n", "with": "  - name: req   # a requirement\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req}\n"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["item_types"], 2, "{r}");
    assert_eq!(r["structuredContent"]["changed"], true, "{r}");
    // The hint names the tool, not the command.
    assert!(
        r["structuredContent"]["hint"]
            .as_str()
            .is_some_and(|h| h.contains("tyr_check (summary: true)")),
        "{r}"
    );
    assert_eq!(r["structuredContent"]["lines_added"], 3, "{r}");
    assert!(r["structuredContent"].get("lines_removed").is_none(), "{r}");
    let text = std::fs::read_to_string(&model).unwrap();
    assert!(
        text.contains("# Levels") && text.contains("# a requirement"),
        "{text}"
    );

    // Two problems at once, and nothing written.
    let r = c.call(
        "tyr_edit_model",
        json!({"replace": "to: req}", "with": "to: ghost}\nvcs: svn"}),
    );
    assert_eq!(r["isError"], true, "{r}");
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(
        msg.contains("2 problems") && msg.contains("ghost") && msg.contains("vcs"),
        "{msg}"
    );
    assert_eq!(std::fs::read_to_string(&model).unwrap(), text);

    let r = c.call(
        "tyr_edit_model",
        json!({"content": "items: []\n", "check": true}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(std::fs::read_to_string(&model).unwrap(), text);

    // The whole file: its hint names the arguments that refuse one over another's change.
    let whole = text.replace("# a requirement", "# one");
    let r = c.call("tyr_edit_model", json!({"content": whole}));
    let hint = r["structuredContent"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("tyr_edit_model (content: TEXT, expected: HASH)")
            && hint.contains("tyr_model (raw: true)"),
        "{hint}"
    );

    // A model broken by hand is repaired through the tool.
    std::fs::write(&model, "items:\n  - name: req\n    files: [nope]\n").unwrap();
    assert_eq!(c.call("tyr_list", json!({}))["isError"], true);
    let r = c.call(
        "tyr_edit_model",
        json!({"replace": "    files: [nope]\n", "with": ""}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(c.call("tyr_list", json!({}))["isError"], false);

    // Several changes in one call, each seeing the ones before it.
    let r = c.call(
        "tyr_edit_model",
        json!({"edits": [
            {"replace": "  - name: req\n", "with": "  - name: req\n  - name: test\n"},
            {"replace": "  - name: test\n", "with": "  - name: test\nlinks:\n  - {name: verifies, from: test, to: req}\n"}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["link_rules"], 1, "{r}");

    // Turning review on for a link type with links: the hint says how to record them.
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "reqs.md", "title": "Quiet", "text": "Quiet."}),
    );
    let id = r["structuredContent"]["id"].as_str().unwrap().to_string();
    let r = c.call(
        "tyr_create",
        json!({"type": "test", "file": "reqs.md", "title": "Listen", "text": "Listen.",
            "link": [format!("verifies={id}")]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call(
        "tyr_edit_model",
        json!({"replace": "to: req}", "with": "to: req, review: true}"}),
    );
    let hint = r["structuredContent"]["hint"].as_str().unwrap_or_default();
    assert!(
        hint.starts_with(
            "1 link of 'verifies' is not reviewed yet (`tyr_review (list: true)`); \
             a person may confirm it unread once, when review is turned on (`tyr review .`); "
        ),
        "{r}"
    );

    // Turning it off, or the type, while the link waits: the hint says that nothing asks any more.
    // `check` writes nothing and says nothing; once off, there is nothing to say.
    let on = std::fs::read_to_string(&model).unwrap();
    let left = "1 link of 'verifies' was waiting for a review; nothing asks for it any more; ";
    let hint =
        |r: &Value| -> String { r["structuredContent"]["hint"].as_str().unwrap_or("").into() };
    let off = json!({"replace": ", review: true}", "with": "}"});
    let mut check = off.clone();
    check["check"] = true.into();
    let r = c.call("tyr_edit_model", check);
    assert_eq!(r["isError"], false, "{r}");
    assert!(!hint(&r).contains("waiting"), "{r}");
    let r = c.call("tyr_edit_model", off);
    assert!(hint(&r).starts_with(left), "{r}");
    let rule = "links:\n  - {name: verifies, from: test, to: req}\n";
    let r = c.call("tyr_edit_model", json!({"replace": rule, "with": ""}));
    assert_eq!(r["isError"], false, "{r}");
    assert!(!hint(&r).contains("waiting"), "{r}");
    std::fs::write(&model, on).unwrap();
    let rule = rule.replace("req}", "req, review: true}");
    let r = c.call("tyr_edit_model", json!({"replace": rule, "with": ""}));
    assert!(hint(&r).starts_with(left), "{r}");
}

/// <tyr-item id="e9b4c7a2-3d1f-4b8e-a6c5-7f2d0e1b9a64" type="integrationtest">
/// A whole document in two calls: `tyr_create` with `doc_title`, `intro` and a `heading`
/// per item writes title, introduction, sections and items; `tyr_edit_doc` with `edits`
/// changes several places at once, and a failing part leaves every file as it was.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn a_document_in_two_calls() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "reqs.md", "doc_title": "Operator needs", "intro": "What operators asked for.",
               "items": [
                   {"title": "Cab noise", "heading": "Comfort"},
                   {"title": "Seat"},
                   {"title": "Lights", "heading": "Safety"}
               ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let text = std::fs::read_to_string(d.path().join("reqs.md")).unwrap();
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
    assert!(
        text.starts_with("# Operator needs\n\nWhat operators asked for.\n"),
        "{text}"
    );
    assert!(
        at("## Comfort") < at("Cab noise")
            && at("Seat") < at("## Safety")
            && at("## Safety") < at("Lights")
    );
    // The line reported is where the item is now.
    let line = r["structuredContent"]["created"][2]["line"]
        .as_u64()
        .unwrap() as usize;
    assert!(
        text.lines().nth(line - 1).unwrap().contains("<tyr-item"),
        "{line}: {text}"
    );

    // Not for a file that exists.
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "reqs.md", "title": "X", "doc_title": "Again"}),
    );
    assert_eq!(r["isError"], true, "{r}");

    let r = c.call(
        "tyr_edit_doc",
        json!({"file": "reqs.md", "edits": [
            {"replace": "What operators asked for.", "with": "What operators asked for in the 2026 survey."},
            {"replace": "## Safety", "with": "## Safety and lighting"}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["edits"], 2);
    assert_eq!(r["structuredContent"]["files"], json!(["reqs.md"]));
    let text = std::fs::read_to_string(d.path().join("reqs.md")).unwrap();
    assert!(
        text.contains("2026 survey") && text.contains("## Safety and lighting"),
        "{text}"
    );

    let r = c.call(
        "tyr_edit_doc",
        json!({"file": "reqs.md", "edits": [
            {"replace": "## Comfort", "with": "## Cab comfort"},
            {"replace": "not there", "with": "x"}
        ]}),
    );
    assert_eq!(r["isError"], true, "{r}");
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(
        msg.contains("edit 2 of 2") && msg.contains("nothing was changed"),
        "{msg}"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("reqs.md")).unwrap(),
        text
    );
}

/// <tyr-item id="4e93acac-9cae-4e8b-b5c1-8d213cfc6d94" type="integrationtest">
/// `tyr_edit_doc` with `edits` that name a file that is not text (Latin-1, a picture), as
/// `file` or as `to`, is refused naming it, and every file keeps its bytes, the one a good
/// edit before it names too.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn refused_edits_leave_files_that_are_not_text() {
    let d = tempfile::tempdir().unwrap();
    let at = |f: &str| d.path().join(f);
    std::fs::write(at("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let files: [(&str, &[u8]); 3] = [
        ("good.md", b"# Good\n\nOld text.\n\n## Two\n\nEnd.\n"),
        ("latin.md", b"# Gr\xfcn\n\nOld text.\n"),
        ("logo.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\xff\xfe"),
    ];
    for (f, bytes) in files {
        std::fs::write(at(f), bytes).unwrap();
    }
    let mut c = Client::start(d.path(), false);
    for f in ["latin.md", "logo.png"] {
        for last in [
            json!({"file": f, "replace": "Old", "with": "New"}),
            json!({"file": "good.md", "move": "Two", "to": f}),
        ] {
            let edits = json!([{"file": "good.md", "replace": "Old", "with": "New"}, last]);
            let r = c.call("tyr_edit_doc", json!({"edits": edits}));
            assert_eq!(r["isError"], true, "{r}");
            let msg = r["content"][0]["text"].as_str().unwrap();
            let why = format!("edit 2 of 2: '{f}' is not valid UTF-8; nothing was changed");
            assert!(msg.contains(&why), "{msg}");
            for (f, bytes) in files {
                assert_eq!(std::fs::read(at(f)).unwrap(), bytes, "{f}: {edits}");
            }
        }
    }
}

/// <tyr-item id="67e76d90-dda4-4d6a-8a99-b7de19307313" type="integrationtest">
/// A read tool's result over 40 kB is refused with its size and how to narrow it, while
/// `select` and `count` answer the same question small; write tools are not limited.
/// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
/// </tyr-item>
#[test]
fn results_kept_to_a_readable_size() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let mut text = String::new();
    for n in 0..120 {
        text.push_str(&format!(
            "<tyr-item id=\"{:08x}-0000-4000-8000-000000000000\" type=\"req\">\nItem {n}\n\n{}\n</tyr-item>\n\n",
            n + 1,
            "The system shall do a thing that takes a long sentence to say. ".repeat(6)
        ));
    }
    std::fs::write(d.path().join("r.md"), text).unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_list", json!({"full": true}));
    assert_eq!(r["isError"], true, "{}", r.to_string().len());
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(msg.contains("kB") && msg.contains("select"), "{msg}");
    // The texts it asked for are in the data only: refused, not told by titles alone.
    assert!(msg.contains("leave out `full`"), "{msg}");
    let r = c.call("tyr_list", json!({"select": ["title"]}));
    assert_eq!(r["isError"], false);
    assert_eq!(
        r["structuredContent"]["rows"].as_array().unwrap().len(),
        120
    );
    let r = c.call("tyr_list", json!({"count": true}));
    assert_eq!(r["structuredContent"]["count"], 120);
    // A write is reported whatever its size. The answer names the file twice for each item.
    let file = format!("{}.md", "n".repeat(120));
    let new: Vec<Value> = (0..120)
        .map(|n| json!({"title": format!("New {n}"), "text": "It shall."}))
        .collect();
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": file, "items": new}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert!(r["structuredContent"].to_string().len() > 40_000);
}

/// <tyr-item id="5a9d3e71-c2b8-4f06-8e4a-1d7b6c9f2e58" type="integrationtest">
/// One server for a project and its externals: tools take `project` when there are
/// externals; a write there is refused naming `--write-externals`, and with it `init`
/// starts the library with its id and `create` writes into it, checked against its own
/// model; `edit_model` says when the library does not exist yet and, once it does, which of
/// its item types the model names wrongly; `list` keeps its own `project` and sees the
/// links from here.
/// <tyr-link type="verifies" target="d34143d7-0713-4626-996b-6d01e4ad46f2"></tyr-link>
/// </tyr-item>
#[test]
fn one_server_for_a_project_and_its_externals() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("tyr-model.yaml"),
        "id: home\nexternals:\n  - {id: acme/regs, path: ../regs}\nitems:\n  - name: req\nlinks:\n  - {name: complies_with, from: req, to: 'acme/regs:*'}\n",
    )
    .unwrap();

    // Before there is a model, tools offer `project` already: the model may name externals.
    let empty = d.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let mut c = Client::start(&empty, false);
    let tools = c.request("tools/list", json!({}));
    assert!(
        tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "tyr_init"
                && t["inputSchema"]["properties"]["project"].is_object()),
        "{tools}"
    );
    drop(c);

    let mut c = Client::start(&home, false);
    assert!(
        c.info["instructions"]
            .as_str()
            .unwrap()
            .contains("not started with --write-externals"),
        "{}",
        c.info
    );
    let tools = c.request("tools/list", json!({}));
    let create = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "tyr_create")
        .unwrap();
    assert!(
        create["inputSchema"]["properties"]["project"].is_object(),
        "{create}"
    );
    let r = c.call("tyr_init", json!({"project": "regs"}));
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(r["structuredContent"]["error"]["kind"], "read-only", "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("--write-externals"),
        "{r}"
    );
    assert!(!d.path().join("regs").exists());
    drop(c);

    let mut c = Client::start_with(&home, &["--write-externals"]);
    // The model change says the library is not there yet, and how to start it.
    let r = c.call("tyr_edit_model", json!({"check": true}));
    assert_eq!(r["isError"], false, "{r}");
    assert!(
        r["structuredContent"]["externals"][0]
            .as_str()
            .is_some_and(|x| x.contains("does not exist yet")
                && x.contains("`tyr_init (project: acme/regs)`")),
        "{r}"
    );
    let r = c.call("tyr_init", json!({"project": "regs"}));
    assert_eq!(r["isError"], false, "{r}");
    let model = std::fs::read_to_string(d.path().join("regs/tyr-model.yaml")).unwrap();
    assert!(model.contains("\nid: acme/regs\n"), "{model}");
    // Once it exists, its item types are checked.
    let r = c.call(
        "tyr_edit_model",
        json!({"replace": "to: 'acme/regs:*'", "with": "to: 'acme/regs:ghost'", "check": true}),
    );
    assert!(
        r["structuredContent"]["externals"][0]
            .as_str()
            .is_some_and(|x| x.contains("no item type 'ghost'")),
        "{r}"
    );
    // Created in the library, with the library's model (its key pattern).
    let r = c.call(
        "tyr_create",
        json!({"project": "regs", "type": "sys_req", "file": "regs.md", "fields": {"key": "REQ-EU-#"}, "title": "Brakes shall hold on a slope."}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["key"], "REQ-EU-1", "{r}");
    assert!(d.path().join("regs/regs.md").is_file());
    // An item type of the opened project is not one of the library's.
    let r = c.call(
        "tyr_create",
        json!({"project": "regs", "type": "req", "file": "x.md"}),
    );
    assert_eq!(r["isError"], true, "{r}");

    // Linked from here; list keeps its own `project` and sees that link.
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "reqs.md", "title": "Hold.", "link": ["complies_with=REQ-EU-1"]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call(
        "tyr_list",
        json!({"project": "regs", "query": "linked_from(\"complies_with\")", "count": true}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["count"], 1, "{r}");
    let r = c.call("tyr_check", json!({"project": "regs"}));
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call("tyr_check", json!({"project": "nowhere"}));
    assert_eq!(r["structuredContent"]["error"]["kind"], "not-found", "{r}");
}

/// <tyr-item id="76f6e469-20f6-44c3-abc5-71eb1fde7e87" type="integrationtest">
/// What `project` is stands once, in the instructions and not in each tool: they say it is
/// an external's id also where the project has no externals or no model yet, and on a
/// read-only server that every tool runs there with it. A wrong one is refused with the
/// projects there are, one that fits several with those, one that is no text with what to
/// give; a write to an external's item without it is refused with the `project` to pass, or
/// for an external marked `readonly: true` with the server to use.
/// <tyr-link type="verifies" target="d34143d7-0713-4626-996b-6d01e4ad46f2"></tyr-link>
/// <tyr-link type="verifies" target="b839dd54-f52a-41d1-a0a1-ba54bc4a6cf2"></tyr-link>
/// </tyr-item>
#[test]
fn project_is_explained_once_and_by_its_errors() {
    let d = tempfile::tempdir().unwrap();
    let at = |name: &str, model: &str, items: &str| {
        let dir = d.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        if !model.is_empty() {
            std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
            std::fs::write(dir.join("a.md"), items).unwrap();
        }
        dir
    };
    let item = |n: u8| {
        format!(
            "```xml tyr\n<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"req\"/>\n```\n"
        )
    };
    let library = |id: &str| format!("id: {id}\nitems:\n  - name: req\n");
    at("a", &library("acme/regs"), &item(1));
    at("b", &library("other/regs"), &item(2));
    at("c", &library("acme/fixed"), &item(3));
    let empty = at("empty", "", "");
    let alone = at("alone", "id: alone\nitems:\n  - name: req\n", "");
    let home = at(
        "home",
        "id: home\nexternals:\n  - {id: acme/regs, path: ../a}\n  - {id: other/regs, path: ../b}\n  - {id: acme/fixed, path: ../c, readonly: true}\nitems:\n  - name: req\n",
        "",
    );
    let told = |c: &Client| c.info["instructions"].as_str().unwrap().to_string();
    let undescribed = |c: &mut Client| {
        let tools = c.request("tools/list", json!({}));
        for t in tools["tools"].as_array().unwrap() {
            let project = &t["inputSchema"]["properties"]["project"];
            // `list` keeps its own, which means something else.
            if t["name"] != "tyr_list" && project.is_object() {
                assert_eq!(*project, json!({"type": "string"}), "{t}");
            }
        }
    };
    for dir in [&empty, &alone, &home] {
        let mut c = Client::start(dir, false);
        let text = told(&c);
        assert!(text.contains("`project` is an external's id"), "{text}");
        undescribed(&mut c);
    }
    let mut c = Client::start(&home, true);
    let text = told(&c);
    assert!(text.contains("read-only"), "{text}");
    assert!(
        text.contains("every tool but tyr_list and tyr_guide also takes `project`"),
        "{text}"
    );
    assert!(!text.contains("--write-externals"), "{text}");
    undescribed(&mut c);
    drop(c);

    let mut c = Client::start(&home, false);
    let mut refused = |tool: &str, args: Value, says: &str| {
        let r = c.call(tool, args);
        assert_eq!(r["isError"], true, "{r}");
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(says), "{says}: {text}");
    };
    refused(
        "tyr_check",
        json!({"project": "nowhere"}),
        "(this project knows: home, acme/regs, other/regs, acme/fixed); `tyr_projects` lists them",
    );
    refused(
        "tyr_check",
        json!({"project": "regs"}),
        "'regs' matches several projects (acme/regs, other/regs); give the whole id",
    );
    // `tyr_list` and `tyr_point` keep their own `project`, and say the same.
    for (tool, args) in [
        ("tyr_check", json!({"project": 5})),
        ("tyr_list", json!({"project": 5})),
        #[cfg(feature = "webui")]
        ("tyr_point", json!({"project": 5, "message": "Look."})),
    ] {
        refused(
            tool,
            args,
            "`project` must be text: an external's id or its last part (`tyr_projects` lists them)",
        );
    }
    refused(
        "tyr_obsolete",
        json!({"item": "00000001"}),
        "it belongs to project 'acme/regs'; do it there (`project: acme/regs`)",
    );
    refused(
        "tyr_obsolete",
        json!({"item": "00000003"}),
        "it belongs to project 'acme/fixed'; do it there (`tyr -C ",
    );
}

/// <tyr-item id="968d7db4-4793-4e89-8e8c-83ab90958534" type="integrationtest">
/// A write over MCP into an external project (`project`, with `--write-externals`) answers
/// what the opened project's links to the item now give, its commands named as tools.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn writes_into_an_external_report_this_projects_links() {
    let d = example();
    let mut c = Client::start_with(d.path(), &["--write-externals"]);
    let r = c.call(
        "tyr_set",
        json!({"project": "brake-customer-reqs", "item": "CUS-BRK-2", "replace": "150 ms", "with": "120 ms"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let findings = r["structuredContent"]["findings"].to_string();
    assert!(
        findings.contains(
            "warning[suspect-link]: in project 'tyr/brake-example', the link from SYS-BRK-1 to \
             CUS-BRK-2 is suspect now (`tyr_review (SYS-BRK-1, to: CUS-BRK-2)` once it is \
             checked)"
        ),
        "{r}"
    );
    let r = c.call(
        "tyr_delete",
        json!({"project": "brake-customer-reqs", "items": ["CUS-BRK-1"]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert!(
        r["structuredContent"]["findings"]
            .to_string()
            .contains("SYS-BRK-1's 'satisfies' link points to CUS-BRK-1, which is gone"),
        "{r}"
    );
}

/// <tyr-item id="2348dea7-b734-49e7-a085-a27c3b91f116" type="integrationtest">
/// An external the opened project's model marks `readonly: true` is not written over MCP,
/// even with `--write-externals`: the refusal names the model's entry and the tool on a
/// server started in its own directory; it is still read. A server started with `--project`
/// there serves it read-only.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_readonly_external_is_not_written_even_with_write_externals() {
    let d = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "    path: ../brake-customer-reqs\n",
        "    path: ../brake-customer-reqs\n    readonly: true\n",
    );
    std::fs::write(&model, text).unwrap();
    let ext = d.top().join("brake-customer-reqs");
    let mut c = Client::start_with(d.path(), &["--write-externals"]);
    let r = c.call(
        "tyr_set",
        json!({"project": "brake-customer-reqs", "item": "CUS-BRK-2", "replace": "150 ms", "with": "120 ms"}),
    );
    assert_eq!(r["isError"], true, "{r}");
    let e = &r["structuredContent"]["error"];
    assert_eq!(e["kind"], "read-only", "{r}");
    assert_eq!(
        e["message"].as_str().unwrap(),
        format!(
            "project 'tyr/brake-customer-reqs' is read-only from this one: its entry under \
             `externals` in this project's model says `readonly: true`; change it in its own \
             directory (`tyr_set` on `{}`)",
            tyr_core::api::projects::in_own_directory(&ext, &"mcp".into()).or_why()
        )
    );
    let r = c.call(
        "tyr_show",
        json!({"project": "brake-customer-reqs", "item": "CUS-BRK-2"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    // A server started there with `--project` serves it read-only: only the read tools, and no
    // word that the assistant edits the files itself.
    for flag in ["--write-externals", "--files"] {
        let mut c = Client::start_with(d.path(), &["--project", "brake-customer-reqs", flag]);
        let tools = c.tools();
        assert!(tools.contains(&"tyr_show".to_string()), "{tools:?}");
        assert!(!tools.contains(&"tyr_set".to_string()), "{tools:?}");
        let text = c.info["instructions"].as_str().unwrap();
        assert!(
            text.contains("read-only") && !text.contains("file mode"),
            "{text}"
        );
    }
}

/// <tyr-item id="c38fb804-3adc-4e6d-9805-189e4853fe0b" type="integrationtest">
/// A server on standard input started with `--project` asks the model of the project that opened
/// it before each write: marked `readonly: true` meanwhile it refuses, unmarked it writes. One
/// started while the mark was there stays read-only, and says to start it again.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_server_asks_the_project_that_opened_it() {
    let d = example();
    let model = d.path().join("tyr-model.yaml");
    let plain = std::fs::read_to_string(&model).unwrap();
    let path = "    path: ../brake-customer-reqs\n";
    let marked = plain.replace(path, &format!("{path}    readonly: true\n"));
    assert_ne!(plain, marked);
    let file = (d.top()).join("brake-customer-reqs/requirements/customer.md");
    let text = || std::fs::read_to_string(&file).unwrap();
    let set = |c: &mut Client, title: &str| {
        let r = c.call("tyr_set", json!({"item": "CUS-BRK-2", "title": title}));
        let refused = r["isError"] == true;
        assert_eq!(text().contains(title), !refused, "{r}");
        refused.then(|| {
            let e = &r["structuredContent"]["error"];
            assert_eq!(e["kind"], "read-only", "{r}");
            e["message"].as_str().unwrap().to_string()
        })
    };
    let args = ["--project", "brake-customer-reqs"];
    let mut c = Client::start_with(d.path(), &args);
    assert_eq!(set(&mut c, "One"), None);
    std::fs::write(&model, &marked).unwrap();
    let why = set(&mut c, "Two").unwrap();
    assert!(
        why.contains("`readonly: true`") && why.contains("`tyr_set` on"),
        "{why}"
    );
    std::fs::write(&model, format!("{plain}nonsense: 1\n")).unwrap();
    let why = set(&mut c, "Three").unwrap();
    assert!(
        why.contains("the model in ") && why.contains(" can't be read, so"),
        "{why}"
    );
    std::fs::write(&model, &plain).unwrap();
    assert_eq!(set(&mut c, "Four"), None);

    std::fs::write(&model, &marked).unwrap();
    let mut c = Client::start_with(d.path(), &args);
    assert!(set(&mut c, "Five").unwrap().contains("`readonly: true`"));
    std::fs::write(&model, &plain).unwrap();
    assert!(set(&mut c, "Six").unwrap().contains("start it again"));
}

/// <tyr-item id="71395d4d-1be8-4954-9dab-999eba61833e" type="integrationtest">
/// A write of an external over MCP that waits for that project's lock while the model is marked
/// `readonly: true` is refused once it has the lock, and changes nothing.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_mark_counts_for_a_call_that_waits() {
    let d = example();
    let ext = d.top().join("brake-customer-reqs");
    let file = ext.join("requirements/customer.md");
    let was = std::fs::read_to_string(&file).unwrap();
    let mut c = Client::start_with(d.path(), &["--write-externals"]);
    let held = tyr_core::lock::WriteLock::acquire(&ext).unwrap();
    let call = std::thread::spawn(move || {
        let args = json!({"project": "brake-customer-reqs", "item": "CUS-BRK-2", "title": "No"});
        c.call("tyr_set", args)
    });
    // Long enough for the call to be past its first look and wait for the lock.
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert!(!call.is_finished());
    let model = d.path().join("tyr-model.yaml");
    let path = "    path: ../brake-customer-reqs\n";
    let text = std::fs::read_to_string(&model).unwrap();
    let marked = text.replace(path, &format!("{path}    readonly: true\n"));
    std::fs::write(&model, marked).unwrap();
    drop(held);
    let r = call.join().unwrap();
    assert_eq!(r["structuredContent"]["error"]["kind"], "read-only", "{r}");
    assert!(r.to_string().contains("readonly: true"), "{r}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), was);
}

/// <tyr-item id="c7e264dd-d072-49a1-aa40-08f2fcc0d45a" type="integrationtest">
/// `tyr_delete` refuses an item that a tag holds, naming the tag and `tyr_obsolete`, the one
/// beside it with it, and nothing is deleted; a draft goes, and with `force` the released one.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn a_released_item_is_not_deleted_by_the_way() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    std::fs::write(
        p.join("tyr-model.yaml"),
        "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n",
    )
    .unwrap();
    let mut c = Client::start(p, false);
    let make = |c: &mut Client, title: &str| {
        let one = json!({"type": "req", "file": "r.md", "items": [{"title": title}]});
        let r = c.call("tyr_create", one);
        assert_eq!(r["isError"], false, "{r}");
    };
    make(&mut c, "One");
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    assert!(git(p, &["tag", "v1.0"]));
    make(&mut c, "Two");
    let r = c.call("tyr_delete", json!({"items": ["R-1", "R-2"]}));
    assert_eq!(r["isError"], true, "{r}");
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(
        msg.contains("R-1 is in v1.0: retire it (`tyr_obsolete")
            && !msg.contains("R-2 is")
            && !msg.contains("tyr delete"),
        "{msg}"
    );
    let text = std::fs::read_to_string(p.join("r.md")).unwrap();
    assert!(text.contains("One") && text.contains("Two"), "{text}");
    let r = c.call("tyr_delete", json!({"items": ["R-2"]}));
    assert_eq!(r["isError"], false, "{r}");
    assert!(r["structuredContent"].get("note").is_none(), "{r}");
    let r = c.call("tyr_delete", json!({"items": ["R-1"], "force": true}));
    assert_eq!(r["isError"], false, "{r}");
}

/// <tyr-item id="3f7c1a9e-6b2d-4e85-9a0c-8d4e2b7f1c36" type="integrationtest">
/// `tyr_delete` with several items: refused, naming the link, while an item outside the set
/// links in, and nothing is deleted; with that item included, all go in one call whatever
/// their order, and the emptied file with them. One item as a string still works, also in a
/// source file, whose code is named as left without an item, with the links gone; where code is
/// in the way, the refusal names the line.
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// </tyr-item>
#[test]
fn delete_several_in_one_call() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\nlinks:\n  - {name: refines, from: req, to: req}\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "items": [
            {"title": "One"},
            {"title": "Two", "link": ["refines=R-1"]},
            {"title": "Three", "link": ["refines=R-1"]},
            {"title": "Four"}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let before = std::fs::read_to_string(d.path().join("r.md")).unwrap();

    let r = c.call("tyr_delete", json!({"items": ["R-1", "R-2"]}));
    assert_eq!(r["isError"], true, "{r}");
    let msg = r["content"][0]["text"].as_str().unwrap();
    assert!(
        msg.contains("R-1 is linked from R-3") && !msg.contains("R-2,"),
        "{msg}"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("r.md")).unwrap(),
        before
    );

    let r = c.call("tyr_delete", json!({"items": ["R-1", "R-3", "R-2"]}));
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"]["deleted"].as_array().unwrap().len(),
        3
    );
    let r = c.call("tyr_delete", json!({"item": "R-4"}));
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"]["files_removed"],
        json!(["r.md"]),
        "{r}"
    );
    assert!(!d.path().join("r.md").exists());

    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    files: [markdown, c]\nlinks:\n  - {name: refines, from: req, to: req}\n",
    )
    .unwrap();
    let one = "11111111-0000-4000-8000-000000000000";
    let two = "22222222-0000-4000-8000-000000000000";
    std::fs::write(
        d.path().join("r.md"),
        format!("<tyr-item id=\"{one}\" type=\"req\">\nOne\n</tyr-item>\n"),
    )
    .unwrap();
    let test = |code: &str| {
        let t = format!(
            "/**\n * Alarm.\n *\n * <tyr-item id=\"{two}\" type=\"req\">\n * Two.\n * <tyr-link type=\"refines\" target=\"{one}\"></tyr-link>\n{code} * </tyr-item>\n */\nvoid test_high(void) {{}}\n"
        );
        std::fs::write(d.path().join("t.c"), t).unwrap();
    };
    test(" */ int x; /*\n");
    let r = c.call("tyr_delete", json!({"item": "22222222"}));
    let msg = r["content"][0]["text"].as_str().unwrap();
    let why = "22222222 cannot be deleted from its comment: code stands between its tags, on line 7; edit t.c:4-8";
    assert!(r["isError"] == true && msg.contains(why), "{r}");
    test("");
    let r = c.call("tyr_delete", json!({"item": "22222222"}));
    let s = &r["structuredContent"];
    assert_eq!(
        s["code_left"],
        json!([{"item": "22222222", "name": "void test_high", "file": "t.c", "line": 4}]),
        "{r}"
    );
    let gone = json!([{"item": "22222222", "type": "refines", "target": "11111111", "left": 0}]);
    assert_eq!(s["links_gone"], gone, "{r}");
    let now = std::fs::read_to_string(d.path().join("t.c")).unwrap();
    assert_eq!(now, "/**\n * Alarm.\n */\nvoid test_high(void) {}\n");
}

/// <tyr-item id="d8ba73a1-9dae-45e3-85a4-f6794f82f5b1" type="integrationtest">
/// `tyr_move` moves several items in the order given, and `tyr_edit_doc {move}` a section
/// with its items, each to another file and back, leaving the files as they were.
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
/// </tyr-item>
#[test]
fn move_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "doc_title": "Reqs", "items": [
            {"title": "One", "heading": "First"}, {"title": "Two"}, {"title": "Three"}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
    let before = read("r.md");

    let r = c.call("tyr_move", json!({"items": ["R-3", "R-2"], "to": "s.md"}));
    assert_eq!(r["isError"], false, "{r}");
    let moved: Vec<&str> = (r["structuredContent"]["moved"].as_array().unwrap().iter())
        .map(|m| m["key"].as_str().unwrap())
        .collect();
    assert_eq!(moved, ["R-3", "R-2"]);
    let s = read("s.md");
    assert!(s.find("R-3").unwrap() < s.find("R-2").unwrap(), "{s}");
    let r = c.call("tyr_move", json!({"items": ["R-2", "R-3"], "after": "R-1"}));
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"]["files_removed"],
        json!(["s.md"]),
        "{r}"
    );
    assert_eq!(read("r.md"), before);

    let r = c.call(
        "tyr_edit_doc",
        json!({"file": "r.md", "move": "First", "to": "t.md"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert!(read("t.md").contains("R-3"));
    let r = c.call(
        "tyr_edit_doc",
        json!({"file": "t.md", "move": "First", "to": "r.md"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(read("r.md"), before);
    let r = c.call("tyr_check", json!({}));
    assert_eq!(r["structuredContent"]["errors"], 0, "{r}");
}

/// <tyr-item id="00e63435-ce17-427d-9447-fc3449b5ac6e" type="integrationtest">
/// Over MCP a multiple field takes a list in the object form and the `+=` and `-=` strings
/// in the list form, a query uses `in`, and the model says the field holds several values.
/// <tyr-link type="verifies" target="7c2584fc-10f7-47f2-9ec7-5fe171caa675"></tyr-link>
/// <tyr-link type="verifies" target="5b3c7569-7b97-4016-a6d8-5ff9ee343ffc"></tyr-link>
/// <tyr-link type="verifies" target="b871e9fa-e97a-44a2-b1d2-be741cda3ec3"></tyr-link>
/// </tyr-item>
#[test]
fn multiple_fields_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n      - {name: market, type: {type: enum, values: [eu, uk, us]}, multiple: true}\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_model", json!({}));
    let m = r["structuredContent"].to_string();
    assert!(m.contains(r#""multiple":true"#), "{m}");
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "items": [
            {"title": "One", "fields": {"market": ["us", "eu"]}},
            {"title": "Two", "fields": ["market+=uk"]}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let text = std::fs::read_to_string(d.path().join("r.md")).unwrap();
    assert!(text.contains(r#"market="eu, us""#), "{text}");

    let r = c.call(
        "tyr_set",
        json!({"item": "R-1", "fields": ["market+=uk", "key=R-1"]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["changed"][0]["added"], json!(["uk"]));
    let r = c.call("tyr_set", json!({"item": "R-2", "fields": {"market": []}}));
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call(
        "tyr_set",
        json!({"item": "R-1", "fields": {"market": ["eu,uk"]}}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("holds a comma"),
        "{r}"
    );
    let r = c.call("tyr_set", json!({"item": "R-1", "fields": ["market-=us"]}));
    assert_eq!(r["structuredContent"]["changed"][0]["new"], "eu, uk");

    let r = c.call(
        "tyr_list",
        json!({"query": "\"uk\" in market", "select": ["key", "market"]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"]["rows"],
        json!([["R-1", ["eu", "uk"]]])
    );
    let r = c.call("tyr_list", json!({"query": "market == \"uk\""}));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("use \"uk\" in market"),
        "{r}"
    );
}

/// <tyr-item id="33333980-4605-4873-a284-e8ace416f259" type="integrationtest">
/// Over MCP, `tyr_check` reports a stale reference with a hint naming `tyr_assign_ids`
/// and counts references; `tyr_assign_ids` rewrites it and says how many, with the check's
/// counts per code in place of every finding; `tyr_doc` lists
/// the document that holds only references, and its parts with the items its lists name
/// and its query finds; `tyr_show` gives references both ways and the queries that find
/// an item.
/// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
/// <tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"></tyr-link>
/// <tyr-link type="verifies" target="ccd33080-cd78-41b6-add1-bfd99f347f73"></tyr-link>
/// <tyr-link type="verifies" target="4c9f7594-a78b-4e85-af06-cc3730eae25b"></tyr-link>
/// <tyr-link type="verifies" target="eb32e96a-37e6-4455-a9b3-92ab943aaaa5"></tyr-link>
/// <tyr-link type="verifies" target="72bd15ff-9d80-4b71-ac77-3e9688d99285"></tyr-link>
/// </tyr-item>
#[test]
fn references_over_mcp() {
    let d = example();
    std::fs::write(
        d.path().join("requirements/notes.md"),
        "# Overview\n\nSee <tyr-ref target=\"SYS-BRK-1\"/>.\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_check", json!({}));
    let s = &r["structuredContent"];
    assert_eq!(s["refs"], 9, "{r}");
    let stale = s["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "stale-ref")
        .unwrap();
    assert!(
        stale["message"]
            .as_str()
            .unwrap()
            .contains("tyr_assign_ids"),
        "{stale}"
    );
    // `paths` limits the fix to those files.
    std::fs::write(
        d.path().join("requirements/other.md"),
        "# Other\n\nSee <tyr-ref target=\"SYS-BRK-1\"/>.\n",
    )
    .unwrap();
    let r = c.call(
        "tyr_assign_ids",
        json!({"paths": ["requirements/notes.md"]}),
    );
    assert_eq!(
        r["structuredContent"]["fixed"],
        json!([{"file": "requirements/notes.md", "refs": 1}]),
        "{r}"
    );
    // The check's counts with it, not every finding, which `tyr_check` gives.
    let s = &r["structuredContent"];
    assert_eq!((&s["ok"], &s["errors"]), (&json!(true), &json!(0)), "{r}");
    assert!(s["summary"].is_array() && s["diagnostics"].is_null(), "{r}");
    let other = std::fs::read_to_string(d.path().join("requirements/other.md")).unwrap();
    assert!(other.contains("SYS-BRK-1\"/>"), "{other}");
    std::fs::remove_file(d.path().join("requirements/other.md")).unwrap();
    let r = c.call("tyr_doc", json!({}));
    assert_eq!(
        r["structuredContent"]["documents"][0],
        json!({"file": "requirements/notes.md", "items": 0, "obsolete": 0, "refs": 1}),
        "{r}"
    );
    // A document's parts: the items its lists name and its query finds, marked listed.
    let r = c.call("tyr_doc", json!({"file": "requirements/overview.md"}));
    let parts = r["structuredContent"]["parts"].as_array().unwrap();
    let listed: Vec<&serde_json::Value> = parts.iter().filter(|p| p["listed"] == true).collect();
    assert_eq!(listed.len(), 5, "{r}");
    assert_eq!(listed[0]["item"]["item"], "SW-BRK-1", "{r}");
    assert_eq!(listed[3]["item"]["item"], "SYS-BRK-2", "{r}");
    // And its table, with its columns and rows.
    assert_eq!(
        listed[4]["table"]["columns"],
        json!(["key", "title", "asil"]),
        "{r}"
    );
    assert_eq!(
        listed[4]["table"]["headings"],
        json!(["Key", "Title", "Asil"]),
        "{r}"
    );
    assert_eq!(
        listed[4]["table"]["rows"][1]["cells"],
        json!(["SYS-BRK-2", "Brake light", "B"]),
        "{r}"
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains(concat!(
            "  41  2 items · where type == \"sys_req\"\n",
            "      Key        Title                 Asil\n      ---------"
        )),
        "{text}"
    );
    // tyr_show names the queries that find an item.
    let r = c.call("tyr_show", json!({"item": "SYS-BRK-2"}));
    assert_eq!(
        r["structuredContent"]["listed_by"][0]["file"], "requirements/overview.md",
        "{r}"
    );
    // tyr_show gives references both ways.
    let r = c.call("tyr_show", json!({"item": "SW-BRK-2"}));
    let s = &r["structuredContent"];
    assert_eq!(s["refs"][0]["item"]["key"], "SYS-BRK-2", "{r}");
    assert_eq!(s["referenced_by"].as_array().unwrap().len(), 2, "{r}");
}

/// <tyr-item id="ea7eaa17-19b3-4b52-a76d-86de7aecebe0" type="integrationtest">
/// `tyr_ref` takes `to` as a list: several items added to a document's list in one call;
/// a mention that is not in the text is refused with hints naming `tyr_ref`; it writes a
/// table of the items a query finds.
/// <tyr-link type="verifies" target="15bd7c8b-0138-4327-8548-5009a7a6e88f"></tyr-link>
/// <tyr-link type="verifies" target="f13a314b-93b1-4286-b32b-731d138e0626"></tyr-link>
/// </tyr-item>
#[test]
fn references_written_over_mcp() {
    let d = example();
    std::fs::write(d.path().join("requirements/notes.md"), "# Notes\n").unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_ref",
        json!({"from": "requirements/notes.md", "to": ["SW-BRK-1", "SW-BRK-2"], "list": true}),
    );
    let s = &r["structuredContent"];
    assert_eq!(s["to"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(s["changed"], true, "{r}");
    let text = std::fs::read_to_string(d.path().join("requirements/notes.md")).unwrap();
    assert_eq!(text.matches("<tyr-ref ").count(), 2, "{text}");
    let r = c.call("tyr_ref", json!({"from": "SW-BRK-2", "to": ["SYS-BRK-1"]}));
    let msg = r.to_string();
    assert!(
        msg.contains("tyr_ref") && !msg.contains("`tyr ref"),
        "{msg}"
    );
    // A table of the items a query finds.
    let r = c.call(
        "tyr_ref",
        json!({"from": "requirements/notes.md", "query": "type == \"sys_req\"", "columns": ["key", "title"]}),
    );
    let s = &r["structuredContent"];
    assert_eq!(s["table"], true, "{r}");
    assert_eq!(s["query"]["found"], 2, "{r}");
    let text = std::fs::read_to_string(d.path().join("requirements/notes.md")).unwrap();
    assert!(
        text.contains(
            "| [SYS-BRK-2](system/brake.md#brake-light)          | Brake light          |"
        ),
        "{text}"
    );
}

/// <tyr-item id="cbe83e44-3f16-42de-bbf3-fe91db99274d" type="integrationtest">
/// With `--files` the instructions tell the assistant to edit the files itself, relative
/// to the project root, naming the place both as text and as data give it, and settle them with `tyr_assign_ids`; text results of show, list
/// and create give each item of the project as `file:line-end` (its `end_line` is in JSON
/// either way), an external item keeps `file:line`; an item written by hand with a link by
/// key is settled by `tyr_assign_ids`, and `--files` is refused with `--readonly`.
/// <tyr-link type="verifies" target="4936565d-16c7-4fe8-87a7-608f961f8deb"></tyr-link>
/// </tyr-item>
#[test]
fn file_mode() {
    let d = example();
    let p = d.path();
    let mut plain = Client::start(p, false);
    let r = plain.call("tyr_show", json!({"item": "SW-BRK-1"}));
    let item = &r["structuredContent"];
    let (line, end) = (
        item["line"].as_u64().unwrap(),
        item["end_line"].as_u64().unwrap(),
    );
    assert!(end > line, "{r}");
    let place = format!("requirements/software/brake-sw.md:{line}");
    let text = r["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains(&place) && !text.contains(&format!("{place}-")),
        "{text}"
    );

    let mut c = Client::start_with(p, &["--files"]);
    let how = c.info["instructions"].as_str().unwrap().to_string();
    assert!(
        how.contains("file mode")
            && how.contains("tyr_assign_ids")
            && how.contains(&format!("relative to the project root {}", p.display()))
            // The data copy may be all the assistant sees.
            && how.contains("`file:line-end` in their text and as `file`, `line` and `end_line`")
            && !how.contains("never by hand")
            && !how.contains("write with tyr_create"),
        "{how}"
    );
    let r = c.call("tyr_show", json!({"item": "SW-BRK-1"}));
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.contains(&format!("{place}-{end}")), "{text}");
    let r = c.call("tyr_list", json!({"query": "type == \"sw_req\""}));
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.contains(&format!("{place}-{end}")), "{text}");
    // An external item's file is not the project's: no range.
    let r = c.call("tyr_show", json!({"item": "CUS-BRK-1"}));
    let text = r["content"][0]["text"].as_str().unwrap();
    let ext = format!(
        "requirements/customer.md:{}",
        r["structuredContent"]["line"].as_u64().unwrap()
    );
    assert!(
        text.contains(&ext) && !text.contains(&format!("{ext}-")),
        "{text}"
    );
    // A created item's range.
    let r = c.call(
        "tyr_create",
        json!({"type": "sw_req", "file": "requirements/software/brake-sw.md", "title": "Made",
               "text": "The brake software shall make it.", "fields": {"key": "SW-BRK-#", "asil": "B"}}),
    );
    let made = &r["structuredContent"];
    let range = format!(
        "requirements/software/brake-sw.md:{}-{}",
        made["line"].as_u64().unwrap(),
        made["end_line"].as_u64().unwrap()
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.contains(&range), "{text}\n{r}");
    c.call("tyr_delete", json!({"items": [made["id"]]}));

    // An item written by hand, its link by key: settled by tyr_assign_ids.
    let f = p.join("requirements/software/brake-sw.md");
    let mut doc = std::fs::read_to_string(&f).unwrap();
    doc.push_str(concat!(
        "\n```xml tyr\n<tyr-item type=\"sw_req\" asil=\"B\">\n```\n\n### Hand written\n\n",
        "The brake software shall log each brake request.\n\n```xml tyr\n",
        "<tyr-field name=\"key\">SW-BRK-9</tyr-field>\n",
        "<tyr-link type=\"refines\" target=\"SYS-BRK-1\"/>\n</tyr-item>\n```\n"
    ));
    std::fs::write(&f, doc).unwrap();
    let r = c.call("tyr_assign_ids", json!({}));
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call("tyr_check", json!({}));
    // Only what the new item still lacks: a test, and a review of its link.
    let codes: Vec<&str> = r["structuredContent"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["missing-incoming-link", "unreviewed-link"], "{r}");
    let r = c.call("tyr_trace", json!({"item": "SW-BRK-9"}));
    assert!(r.to_string().contains("SYS-BRK-1"), "{r}");

    let r = tyr(p, &["mcp", "--files", "--readonly"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
}

/// <tyr-item id="063fdbad-3851-4058-b621-4976eeeb94a3" type="integrationtest">
/// Over MCP only tyr's own messages name commands as tools: a document's prose, an item's
/// text and a field named `notes` that mention `tyr check --fix` come back as written from `tyr_doc`,
/// `tyr_show` and `tyr_list`, in the text and in the structured result, while a
/// diagnostic's hint still names `tyr_assign_ids`.
/// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
/// </tyr-item>
#[test]
fn the_projects_text_is_not_renamed() {
    let d = example();
    let p = d.path();
    std::fs::write(
        p.join("requirements/notes.md"),
        "# Notes\n\nRun `tyr check --fix` after editing.\n",
    )
    .unwrap();
    // A field named like one of tyr's messages holds the project's text too.
    let model = p.join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    let m = m.replacen(
        "      - {name: latency_ms",
        "      - {name: notes, type: string}\n      - {name: latency_ms",
        1,
    );
    std::fs::write(&model, m).unwrap();
    let mut c = Client::start(p, false);
    let r = c.call(
        "tyr_set",
        json!({"item": "SW-BRK-2", "replace": "drive the brake light", "with": "drive (see `tyr check --fix`) the brake light", "fields": {"notes": "run `tyr check --fix` here"}}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let calls = [
        ("tyr_doc", json!({"file": "requirements/notes.md"})),
        ("tyr_show", json!({"item": "SW-BRK-2"})),
        (
            "tyr_list",
            json!({"query": "key == \"SW-BRK-2\"", "full": true}),
        ),
    ];
    for (tool, args) in calls {
        let r = c.call(tool, args);
        let all = r.to_string();
        assert!(
            all.contains("`tyr check --fix`") && !all.contains("tyr_assign_ids"),
            "{tool}: {all}"
        );
    }
    // tyr's own hint is still named as the tool.
    let sw = p.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    std::fs::write(
        &sw,
        text.replace(
            "target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\" reviewed",
            "target=\"SYS-BRK-2\" reviewed",
        ),
    )
    .unwrap();
    let r = c.call("tyr_check", json!({}));
    let all = r.to_string();
    assert!(
        all.contains("`tyr_assign_ids`") && !all.contains("`tyr check --fix` writes"),
        "{all}"
    );
}

/// Run git in `dir` without the user's or the system's configuration.
fn git(dir: &std::path::Path, args: &[&str]) -> bool {
    tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .is_ok_and(|o| o.status.success())
}

/// <tyr-item id="1a7c4ae7-3d3a-4186-b318-93032cb99b53" type="integrationtest">
/// When no item changed, `tyr_impact` names the tool that shows what a change would reach, in
/// the text and in the structured result.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn an_empty_impact_names_the_tool() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    let r = Client::start(p, true).call("tyr_impact", json!({}));
    let says = "`tyr_trace (ITEM, down: true)` shows what a change of an item would reach";
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.contains(says), "{text}");
    let note = r["structuredContent"]["note"].as_str().unwrap();
    assert!(note.contains(says), "{note}");
}

/// <tyr-item id="26fd1438-b72a-4f9e-a02a-8fc361e2d377" type="integrationtest">
/// `tyr_diff` takes a document as `item`, by its path, and gives the fields of it that
/// changed; `tyr_log` lists it among what changed.
/// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
/// </tyr-item>
#[test]
fn a_documents_fields_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model =
        "vcs: git\ndocuments:\n  fields: [{name: state, type: string}]\nitems: [{name: req}]\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let write = |state: &str| {
        let text = format!("# Reqs\n\n```xml tyr\n<tyr-doc state=\"{state}\"/>\n```\n");
        std::fs::write(p.join("r.md"), text).unwrap();
    };
    write("draft");
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    write("approved");
    let mut c = Client::start(p, true);
    let r = c.call("tyr_diff", json!({"item": "r.md"}));
    let d = &r["structuredContent"]["items"][0];
    assert_eq!(d["item"]["type"], "tyr-doc", "{r}");
    assert_eq!(
        d["fields"],
        json!([{"name": "state", "old": "draft", "new": "approved"}]),
        "{r}"
    );
    let r = c.call("tyr_log", json!({}));
    let row = &r["structuredContent"]["working_tree"][0];
    assert_eq!(row["item"]["file"], "r.md", "{r}");
}

/// <tyr-item id="43a81d21-f27e-470d-873d-72a98b31da6b" type="integrationtest">
/// `tyr_diff` takes a `query`: the structured answer has what it found and what is left out,
/// the text the same in words, and a version that cannot be asked is told as `incomplete`.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn a_diff_by_a_query_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let write = |fields: &str, state: &str| {
        let model = format!("vcs: git\nitems:\n  - name: req\n    fields: [{fields}]\n");
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let id = "11111111-3333-4333-8333-333333333333";
        let text = format!(
            "# R\n\n```xml tyr\n<tyr-item id=\"{id}\" type=\"req\" state=\"{state}\">\n```\n\nOne.\n\n```xml tyr\n</tyr-item>\n```\n"
        );
        std::fs::write(p.join("r.md"), text).unwrap();
    };
    write("{name: state, type: string}", "draft");
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    write(
        "{name: state, type: string}, {name: part, type: string}",
        "approved",
    );
    let mut c = Client::start(p, true);
    let r = c.call("tyr_diff", json!({"query": "state == \"approved\""}));
    let s = &r["structuredContent"];
    assert_eq!(s["items"][0]["query"], "entered", "{r}");
    assert_eq!(s["found"]["base"], 0, "{r}");
    assert_eq!(s["left_out"], json!({"model": 1}), "{r}");
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("came in"), "{text}");
    let r = c.call("tyr_diff", json!({"query": "part == \"x\""}));
    let why = r["structuredContent"]["incomplete"][0].as_str().unwrap();
    assert!(why.contains("cannot be asked at HEAD"), "{why}");
}

/// <tyr-item id="c4e2a7d1-5b3f-4e8a-9c61-2f7d0b8e4a35" type="integrationtest">
/// A log over MCP goes on where it stopped: an answer cut by `limit` carries `next`, and a
/// call with the same arguments and that `next` lists the older commits, until the
/// history's beginning gives none, also for an item whose file was renamed; `depth: 0`
/// gives only the uncommitted changes.
/// <tyr-link type="verifies" target="7812c71b-bf8a-4ef0-aa2d-f39ada53e196"></tyr-link>
/// </tyr-item>
#[test]
fn log_goes_on_over_mcp() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let file = "requirements/system/brake.md";
    let mut last = String::new();
    for n in 0..3 {
        let text = read(p, file);
        let (from, to) = (format!("the brake pedal{last}."), format!(" ({n})"));
        assert!(text.contains(&from), "{from}");
        let text = text.replacen(&from, &format!("the brake pedal{to}."), 1);
        std::fs::write(p.join(file), text).unwrap();
        last = to;
        assert!(git(p, &["add", "-A"]));
        assert!(git(p, &["commit", "-q", "-m", &format!("Change {n}")]));
    }
    let mut c = Client::start(p, true);
    let mut args = json!({"limit": 2});
    let mut summaries = Vec::new();
    for _ in 0..5 {
        let r = c.call("tyr_log", args.clone());
        assert_eq!(r["isError"], false, "{r}");
        let s = &r["structuredContent"];
        for commit in s["commits"].as_array().unwrap() {
            summaries.push(commit["summary"].as_str().unwrap().to_string());
        }
        assert!(s["looked_at"].as_u64().unwrap() > 0, "{s}");
        match s["next"].as_str() {
            Some(next) => args = json!({"limit": 2, "next": next}),
            None => break,
        }
    }
    assert_eq!(summaries, ["Change 2", "Change 1", "Change 0", "First"]);
    // All of the history at once; a depth of 0 gives the uncommitted changes only, and
    // its `next` the history from the newest commit.
    let r = c.call("tyr_log", json!({"depth": "all", "limit": 10}));
    let s = &r["structuredContent"];
    assert!(
        s["next"].is_null() && s["commits"].as_array().unwrap().len() == 4,
        "{r}"
    );
    std::fs::write(p.join(file), read(p, file).replacen(" (2).", " (3).", 1)).unwrap();
    let r = c.call("tyr_log", json!({"depth": 0}));
    let s = &r["structuredContent"];
    assert_eq!(s["commits"].as_array().unwrap().len(), 0, "{r}");
    assert_eq!(s["looked_at"], 0, "{r}");
    assert_eq!(s["working_tree"][0]["item"]["key"], "SYS-BRK-1", "{r}");
    let next = s["next"].as_str().unwrap();
    let r = c.call("tyr_log", json!({"limit": 1, "next": next}));
    let s = &r["structuredContent"];
    assert_eq!(s["commits"][0]["summary"], "Change 2", "{r}");
    assert!(
        s["working_tree"].as_array().is_none_or(|w| w.is_empty()),
        "{r}"
    );
    // A `next` given with other arguments is refused.
    let r = c.call("tyr_log", json!({"limit": 2}));
    let next = r["structuredContent"]["next"].as_str().unwrap().to_string();
    let r = c.call("tyr_log", json!({"item": "SYS-BRK-1", "next": next}));
    assert_eq!(r["isError"], true, "{r}");
    // An item's log goes on in the file the item came from.
    let to = "requirements/system/brakes.md";
    std::fs::write(p.join(file), read(p, file).replacen(" (3).", " (2).", 1)).unwrap();
    assert!(git(p, &["mv", file, to]));
    assert!(git(p, &["commit", "-q", "-m", "Rename"]));
    let mut args = json!({"item": "SYS-BRK-1", "limit": 1});
    let mut summaries = Vec::new();
    for _ in 0..10 {
        let r = c.call("tyr_log", args);
        let s = &r["structuredContent"];
        let commits = s["commits"].as_array().unwrap();
        summaries.extend(commits.iter().map(|c| c["summary"].clone()));
        match s["next"].as_str() {
            Some(next) => args = json!({"item": "SYS-BRK-1", "limit": 1, "next": next}),
            None => break,
        }
    }
    assert_eq!(
        summaries,
        ["Rename", "Change 2", "Change 1", "Change 0", "First"]
    );
}

/// <tyr-item id="932e8ce4-c290-4e8f-b659-696470a414ee" type="integrationtest">
/// The stdio server ends cleanly when its input closes right after a call: no panic,
/// exit status 0.
/// <tyr-link type="verifies" target="b871e9fa-e97a-44a2-b1d2-be741cda3ec3"></tyr-link>
/// </tyr-item>
#[test]
fn ends_cleanly_when_input_closes() {
    let d = example();
    for call in ["tyr_check", "tyr_info"] {
        let mut child = tyr_core::vcs::command_outside_repository(EXE)
            .arg("-C")
            .arg(d.path())
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for m in [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": call, "arguments": {}}}),
        ] {
            writeln!(stdin, "{m}").unwrap();
        }
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!err.contains("panicked"), "{call}: {err}");
        assert!(out.status.success(), "{call}: {:?} {err}", out.status);
    }
}

/// <tyr-item id="8b747ae9-8166-46c0-9386-660e12268c7e" type="integrationtest">
/// `tools/list` stays small, as every session reads it: under 36 kB for the example with
/// its externals, 1 kB of it kept in reserve, and each tool within 450 bytes and 115 per
/// argument; tool descriptions of at most 400 characters, each argument described on one
/// line, without the schema dialect, the argument type's name, a `null` variant of an
/// optional value, `$defs` or `oneOf`.
/// <tyr-link type="verifies" target="b839dd54-f52a-41d1-a0a1-ba54bc4a6cf2"></tyr-link>
/// </tyr-item>
#[test]
fn tool_list_kept_small() {
    let d = example();
    let mut c = Client::start(d.path(), false);
    let list = c.request("tools/list", json!({}));
    let size = list.to_string().len();
    // The cap is SW-MCP-6's. The reserve makes the test fail while there is still room:
    // shorten texts then, or ask the maintainer before using the reserve.
    const CAP: usize = 36_000;
    const RESERVE: usize = 1_000;
    /// Every argument of a schema, those of nested objects too.
    fn arguments(v: &Value) -> usize {
        match v {
            Value::Object(m) => {
                let own = m.get("properties").and_then(Value::as_object);
                own.map_or(0, |p| p.len()) + m.values().map(arguments).sum::<usize>()
            }
            Value::Array(a) => a.iter().map(arguments).sum(),
            _ => 0,
        }
    }
    let budget = |t: &Value| 450 + 115 * arguments(&t["inputSchema"]);
    let bytes = |t: &Value| t.to_string().len();
    const WHERE: &str = "tool descriptions are in api/ops.rs, argument texts in the comments of the *Args types, tyr_guide's in mcp/guide.rs, tyr_point's in mcp.rs and api/point.rs";
    let mut largest: Vec<&Value> = list["tools"].as_array().unwrap().iter().collect();
    largest.sort_by_key(|t| std::cmp::Reverse(bytes(t)));
    let largest: Vec<String> = (largest.iter().take(6))
        .map(|t| format!("{} {} of {}", t["name"], bytes(t), budget(t)))
        .collect();
    assert!(
        size <= CAP - RESERVE,
        "tools/list is {size} bytes: {} into the reserve of {RESERVE} under the cap of {CAP}. Shorten the longest texts ({WHERE}); using the reserve is the maintainer's decision. The largest tools, bytes of budget: {}",
        size - (CAP - RESERVE),
        largest.join(", ")
    );
    fn args(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    match (k.as_str(), x) {
                        ("description", Value::String(s)) => out.push(s.clone()),
                        _ => args(x, out),
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| args(x, out)),
            _ => {}
        }
    }
    for t in list["tools"].as_array().unwrap() {
        let about = t["description"].as_str().unwrap();
        assert!(about.len() <= 400, "{}: {about}", t["name"]);
        let schema = &t["inputSchema"];
        assert!(
            schema.get("$schema").is_none() && schema.get("title").is_none(),
            "{t}"
        );
        assert!(!schema.to_string().contains(r#"{"type":"null"}"#), "{t}");
        for word in [r#""$defs""#, r##""#/$defs"##, r#""oneOf""#] {
            assert!(!schema.to_string().contains(word), "{}: {word}", t["name"]);
        }
        assert!(
            bytes(t) <= budget(t),
            "{} takes {} bytes, over its budget of {} (450 and 115 for each of its {} arguments): shorten its texts ({WHERE})",
            t["name"],
            bytes(t),
            budget(t),
            arguments(schema)
        );
        let mut docs = Vec::new();
        args(&schema["properties"], &mut docs);
        for a in docs {
            assert!(!a.contains('\n') && a.len() <= 160, "{}: {a}", t["name"]);
        }
    }
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a04" type="integrationtest">
/// Over MCP, `tyr_set` takes `items` or a `query`: looked at with `check` it writes nothing
/// and answers what the write then does.
/// <tyr-link type="verifies" target="d8527060-e25a-4d8c-b460-9d4bbff04cd7"></tyr-link>
/// <tyr-link type="verifies" target="146c16b3-6d2c-460f-bfcd-e78b6d3a04b7"></tyr-link>
/// </tyr-item>
#[test]
fn set_many_over_mcp() {
    let d = example();
    let file = "requirements/software/brake-sw.md";
    let was = read(d.path(), file);
    let mut c = Client::start(d.path(), false);
    let all = json!({"query": "type == \"sw_req\"", "fields": {"status": "review"}});
    let mut look = all.clone();
    look["check"] = json!(true);
    let r = c.call("tyr_set", look);
    let looked = r["structuredContent"].clone();
    assert_eq!(looked["checked"], true, "{r}");
    assert_eq!(read(d.path(), file), was);
    let r = c.call("tyr_set", all);
    assert_eq!(r["structuredContent"]["items"], looked["items"], "{r}");
    assert_eq!(r["structuredContent"]["changed"], looked["changed"], "{r}");
    assert_ne!(read(d.path(), file), was);
    let r = c.call(
        "tyr_set",
        json!({"items": ["SW-BRK-1", "SW-BRK-2"], "fields": {"status": "nope"}}),
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    assert_eq!(r["isError"], true, "{r}");
    assert!(text.contains("2 of 2 items cannot be"), "{r}");
    // An argument given as null is one left out.
    for (tool, args) in [
        (
            "tyr_set",
            json!({"items": "SW-BRK-1", "fields": {"status": "draft"}, "expected": null}),
        ),
        (
            "tyr_link",
            json!({"from": "SW-BRK-1", "to": "SYS-BRK-1", "expected": null}),
        ),
        (
            "tyr_unlink",
            json!({"from": "SW-BRK-1", "to": "SYS-BRK-1", "expected": null}),
        ),
    ] {
        let r = c.call(tool, args);
        assert_ne!(r["isError"], true, "{tool}: {r}");
        assert!(r.get("structuredContent").is_some(), "{tool}: {r}");
    }
}

/// <tyr-item id="f8d5e890-3818-4f2a-b1aa-0fc19722a6c4" type="integrationtest">
/// `tyr_info` with `events`, a text or a list of them, gives what `tyr info --events --format
/// json` gives, and its text says how far the project is; a result file given as a path is
/// refused with the arguments that read it.
/// <tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"></tyr-link>
/// </tyr-item>
#[test]
fn info_of_a_run_over_mcp() {
    let d = example();
    let mut c = Client::start(d.path(), true);
    let run = "test-results/*";
    let mut cli = tyr(d.path(), &["info", "--events", run, "--format", "json"]).json();
    cli["timing"].take();
    for events in [json!(run), json!([run])] {
        let mut r = c.call("tyr_info", json!({"events": events}));
        assert_ne!(r["isError"], true, "{r}");
        r["structuredContent"]["timing"].take();
        assert_eq!(r["structuredContent"], cli);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("\nTested      4 items: 3 pass, 1 fail  ("),
            "{text}"
        );
    }
    let left = c.call(
        "tyr_info",
        json!({"events": ["test-results/run.log"], "paths": ["test-results/hil.xml"]}),
    );
    assert_eq!(left["isError"], true, "{left}");
    let text = left["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("`tyr_info (events: test-results/run.log, events: test-results/hil.xml)`"),
        "{text}"
    );
}

/// <tyr-item id="2712a3a8-0ccc-4c66-9d02-27a75bacfa37" type="integrationtest">
/// `tyr_report` gives what `tyr report --format json` gives, and its text is the Markdown
/// report; `summary` keeps the answer small. A result file given as a path beside `events`
/// is refused, with the arguments that read it.
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn report_over_mcp_as_on_the_command_line() {
    let d = example();
    let mut c = Client::start(d.path(), true);
    let r = c.call("tyr_report", json!({"limit": 2}));
    assert_ne!(r["isError"], true, "{r}");
    let cli = tyr(d.path(), &["report", "--limit", "2", "--format", "json"]).json();
    assert_eq!(r["structuredContent"], cli);
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("<!-- tyr-report -->"), "{text}");
    let s = c.call("tyr_report", json!({"summary": true}));
    assert!(s.to_string().len() < 3100, "{s}");
    let wrong = c.call("tyr_report", json!({"since": "HEAD"}));
    assert_eq!(wrong["isError"], true, "{wrong}");
    let left = c.call(
        "tyr_report",
        json!({"events": ["test-results/run.log"], "paths": ["test-results/hil.xml"]}),
    );
    assert_eq!(left["isError"], true, "{left}");
    let text = left["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("test-results/hil.xml holds no item to report on")
            && text.contains(
                "`tyr_report (events: test-results/run.log, events: test-results/hil.xml)`"
            ),
        "{text}"
    );
}

/// <tyr-item id="309b6df9-ae0e-46d0-82f0-83d05b49fd54" type="integrationtest">
/// `tyr_review` with `expected`, the hash `tyr_show` gave its `to`, is refused as a conflict
/// when that item changed since, writing nothing; with the hash it has now it marks the link.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn review_only_as_read() {
    let d = example();
    let sys = d.path().join("requirements/system/brake.md");
    let sw = d.path().join("requirements/software/brake-sw.md");
    let change = |from: &str, to: &str| {
        let text = std::fs::read_to_string(&sys).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(&sys, text.replacen(from, to, 1)).unwrap();
    };
    change("when the driver presses", "once the driver presses");
    let mut c = Client::start(d.path(), false);
    let hash = |c: &mut Client| {
        let r = c.call("tyr_show", json!({"item": "SYS-BRK-1"}));
        r["structuredContent"]["hash"].as_str().unwrap().to_string()
    };
    let mark = |h: &str| json!({"items": ["SW-BRK-1"], "to": "SYS-BRK-1", "expected": h});
    let was = hash(&mut c);
    change(
        "once the driver presses",
        "a minute after the driver presses",
    );
    let before = std::fs::read_to_string(&sw).unwrap();
    let r = c.call("tyr_review", mark(&was));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r.to_string()
            .contains("SYS-BRK-1 changed since it was read"),
        "{r}"
    );
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
    let now = hash(&mut c);
    let r = c.call("tyr_review", mark(&now));
    assert_eq!(r["structuredContent"]["reviewed"], true, "{r}");
}

/// <tyr-item id="0ae4c04c-faf1-4fab-99a2-0441488f1824" type="integrationtest">
/// `tyr_review {}` lists the links to review, as `tyr review` without arguments does,
/// and marks nothing; in a model that reviews no link type it lists nothing and says why
/// (`note`), not an error.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_without_items_lists() {
    let d = example();
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(
        &sys,
        text.replacen("when the driver presses", "once the driver presses", 1),
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_review", json!({}));
    assert_ne!(r["isError"], true, "{r}");
    let v = &r["structuredContent"];
    assert_eq!(v["reviewed"], false, "{r}");
    assert_eq!(v["links"][0]["state"], "suspect", "{r}");
    assert_eq!(v["links"][0]["target"]["key"], "SYS-BRK-1", "{r}");

    let d = example_without_review();
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_review", json!({}));
    assert_ne!(r["isError"], true, "{r}");
    let note = "no link type is reviewed: add `review: true` to a link type in tyr-model.yaml";
    assert_eq!(r["structuredContent"]["note"], note, "{r}");
    assert_eq!(r["structuredContent"]["links"], json!([]), "{r}");
    let text = r["content"][0]["text"].as_str().unwrap_or_default();
    assert_eq!(text, format!("nothing to review ({note})\n"), "{r}");
}

/// <tyr-item id="445028fd-0717-470c-bb3c-a11fef16ac2a" type="integrationtest">
/// An assistant takes reviews back with `tyr_review` and `undo`, of several items in one call
/// too: the answer gives each link's state, and the links are listed as waiting.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn review_undone() {
    let d = example();
    let mut c = Client::start(d.path(), false);
    let none = &c.call("tyr_review", json!({}))["structuredContent"]["links"];
    assert_eq!(*none, json!([]));
    let undo = json!({"items": ["SW-BRK-1", "SYS-BRK-1"], "undo": true});
    let r = c.call("tyr_review", undo);
    assert_ne!(r["isError"], true, "{r}");
    let v = &r["structuredContent"];
    assert_eq!(
        (&v["undone"], &v["reviewed"]),
        (&json!(true), &json!(false))
    );
    let links = v["links"].as_array().unwrap();
    assert!(links.len() >= 2, "{r}");
    for l in links {
        assert_eq!(
            (&l["state"], &l["was"]),
            (&json!("unreviewed"), &json!("reviewed"))
        );
    }
    let listed = c.call("tyr_review", json!({}));
    let listed = listed["structuredContent"]["links"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(listed, links.len());
}

/// <tyr-item id="2706e9c6-0c75-4221-94f2-bba27ae3a5ac" type="integrationtest">
/// `tyr_pins` with `project` naming an external project gives the same list, in the same
/// order, as without, named from that project and saying whose list it is.
/// <tyr-link type="verifies" target="99838051-83b5-4151-9499-b80be64c111c"></tyr-link>
/// </tyr-item>
#[test]
fn pins_the_same_whichever_project() {
    let d = example();
    let r = tyr(d.path(), &["pin", "SW-BRK-1", "CUS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let mut c = Client::start(d.path(), true);
    let home = c.call("tyr_pins", json!({}))["structuredContent"].clone();
    let ext =
        c.call("tyr_pins", json!({"project": "brake-customer-reqs"}))["structuredContent"].clone();
    let ids = |v: &Value| -> Vec<Value> {
        (v["pins"].as_array().unwrap().iter())
            .map(|p| p["id"].clone())
            .collect()
    };
    assert_eq!(ids(&home).len(), 2, "{home}");
    assert_eq!(ids(&home), ids(&ext), "{home} {ext}");
    assert_eq!(ext["opened"], "tyr/brake-example", "{ext}");
    assert_eq!(ext["pins"][0]["project"], "tyr/brake-example", "{ext}");
    assert!(ext["pins"][1].get("project").is_none(), "{ext}");
    assert_eq!(
        home["pins"][1]["project"], "tyr/brake-customer-reqs",
        "{home}"
    );
}

/// <tyr-item id="6df040eb-b782-43bb-a901-6e01c44e1f87" type="integrationtest">
/// `tyr_pins` lists the items pinned with `tyr pin`, on a read-only server too, as
/// `tyr pins --format json` does; `tyr_pin` and `tyr_unpin` are not offered and a call
/// naming them is refused as not allowed, pointing at `tyr_point`, the pins unchanged.
/// <tyr-link type="verifies" target="99838051-83b5-4151-9499-b80be64c111c"></tyr-link>
/// </tyr-item>
#[test]
fn pins_are_read_never_written() {
    let d = example();
    let r = tyr(d.path(), &["pin", "SW-BRK-1", "requirements/overview.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for readonly in [false, true] {
        let mut c = Client::start(d.path(), readonly);
        let tools = c.tools();
        assert!(tools.iter().any(|t| t == "tyr_pins"), "{tools:?}");
        assert!(!tools.iter().any(|t| t == "tyr_pin" || t == "tyr_unpin"));
        let r = c.call("tyr_pins", json!({}));
        let cli = tyr(d.path(), &["pins", "--format", "json"]).json();
        assert_eq!(r["structuredContent"], cli, "{r}");
        assert_eq!(cli["pins"][0]["key"], "SW-BRK-1");
        for name in ["tyr_pin", "tyr_unpin"] {
            let r = c.call(name, json!({"items": ["SW-BRK-1"]}));
            assert_eq!(r["isError"], true, "{r}");
            let e = &r["structuredContent"]["error"];
            assert_eq!(e["kind"], "not-allowed", "{r}");
            assert!(e["message"].as_str().unwrap().contains("tyr_point"), "{r}");
        }
    }
    let j = tyr(d.path(), &["pins", "--format", "json"]).json();
    assert_eq!(j["pins"].as_array().unwrap().len(), 2, "{j}");
}

/// <tyr-item id="4de06a1c-9e1d-4c55-8f7e-3d1f7a2b6c15" type="integrationtest">
/// Over MCP no tool accepts a gap: `tyr_known_gaps` is not offered and a call of it is
/// refused, naming the command to propose; a write tool that names the list as its file is
/// refused, and `tyr_assign_ids` leaves an open gap open. `tyr_check`, `tyr_coverage` and
/// `tyr_info` count the known ones, in the text and in the result.
/// <tyr-link type="verifies" target="e901bcb1-be1e-4b07-93c9-62fe693cefc2"></tyr-link>
/// <tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"></tyr-link>
/// </tyr-item>
#[test]
fn an_assistant_accepts_no_gap() {
    let d = example();
    let mut c = Client::start(d.path(), false);
    assert!(!c.tools().iter().any(|t| t == "tyr_known_gaps"));
    for args in [
        json!({"add": true, "rules": ["verifies"], "reason": "x"}),
        json!({}),
    ] {
        let e = c.call("tyr_known_gaps", args);
        let e = &e["structuredContent"]["error"];
        assert_eq!(e["kind"], "not-allowed", "{e}");
        assert!(
            e["message"]
                .as_str()
                .unwrap()
                .contains("`tyr known-gaps --add`"),
            "{e}"
        );
    }
    let file = d.path().join("tyr-known-gaps.yaml");
    let create = json!({"type": "sw_req", "file": "tyr-known-gaps.yaml", "fields": {"key": "SW-BRK-#", "asil": "D"}, "text": "T shall.", "title": "T"});
    let r = c.call("tyr_create", create);
    assert_eq!(r["isError"], true, "{r}");
    assert!(!file.exists());
    // A gap: a requirement without a test; and the list as a person wrote it.
    let r = c.call(
        "tyr_create",
        json!({"type": "sw_req", "after": "SW-BRK-1", "fields": {"key": "SW-BRK-#", "asil": "D"}, "text": "T shall.", "title": "T"}),
    );
    assert_ne!(r["isError"], true, "{r}");
    let gaps = c.call("tyr_coverage", json!({}))["structuredContent"]["rules"].clone();
    let open = |rules: &Value| -> usize {
        rules
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["uncovered"].as_array().map_or(0, Vec::len))
            .sum()
    };
    assert!(open(&gaps) > 0, "{gaps}");
    c.call("tyr_assign_ids", json!({}));
    assert!(!file.exists());
    let flags: Vec<String> = (gaps.as_array().unwrap().iter())
        .filter(|r| r["uncovered"].is_array())
        .flat_map(|r| {
            [
                "--rule".to_string(),
                r["link"].as_str().unwrap().to_string(),
            ]
        })
        .collect();
    let mut add = vec!["known-gaps", "--add", "--reason", "Later."];
    add.extend(flags.iter().map(String::as_str));
    let r = tyr(d.path(), &add);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let n = open(&gaps);
    let said = |r: &Value| r["content"][0]["text"].as_str().unwrap().to_string();
    let r = c.call("tyr_check", json!({}));
    assert_eq!(
        r["structuredContent"]["known_gaps"]
            .as_array()
            .map(|g| { g.iter().map(|g| g["count"].as_u64().unwrap()).sum::<u64>() }),
        Some(n as u64),
        "{r}"
    );
    assert!(said(&r).contains("known gap"), "{r}");
    let r = c.call("tyr_coverage", json!({}));
    assert_eq!(open(&r["structuredContent"]["rules"]), n);
    assert!(said(&r).contains("\nknown gaps: "), "{r}");
    let r = c.call("tyr_info", json!({}));
    assert_eq!(r["structuredContent"]["check"]["known_gaps"], n);
    assert!(said(&r).contains("known gap"), "{r}");
}

/// <tyr-item id="a0ce7108-77c9-4970-bda4-d1812b0f6601" type="integrationtest">
/// Over MCP, `tyr_coverage` counts what a rule's exceptions excuse, with the items that
/// have the link all the same, and `tyr_events` the items that need none.
/// <tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"></tyr-link>
/// <tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_exceptions_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-except"),
        p,
    );
    let mut c = Client::start(p, true);
    let r = c.call("tyr_coverage", json!({}));
    let rule = &r["structuredContent"]["rules"][0];
    assert_eq!((&rule["covered"], &rule["total"]), (&json!(1), &json!(2)));
    let x = &rule["not_needed"][0];
    assert_eq!(x["items"], "verified_by == \"review\"", "{r}");
    assert_eq!((&x["count"], &x["linked"]), (&json!(3), &json!(2)), "{r}");
    let r = c.call("tyr_events", json!({"paths": ["run.log"]}));
    let through = &r["structuredContent"]["types"][0]["through"][0];
    assert_eq!(through["counts"]["no_link_needed"], 1, "{r}");
    assert_eq!(through["exceptions"][0]["count"], 1, "{r}");
}

/// <tyr-item id="7384f2e2-cb54-43bb-96d1-187775cd3cc9" type="integrationtest">
/// Over MCP, `tyr_events` with `strict` is not ok where the project of the requirements is
/// missing, and where two tests, or two requirements, have one id, and says which.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_run_lacks_over_mcp() {
    for (case, code, said) in [
        (
            "events-external-unavailable",
            "external-unavailable",
            "'lib'",
        ),
        ("events-duplicate-id", "duplicate-id", "T-1"),
        ("events-duplicate-item", "duplicate-id", "R-1"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let p = &common::real_path(d.path());
        common::copy_dir(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../validation/cases")
                .join(case),
            p,
        );
        let mut c = Client::start(p, true);
        let r = c.call("tyr_events", json!({"paths": ["run.log"], "strict": true}));
        let r = &r["structuredContent"];
        assert_eq!(r["ok"], false, "{case}: {r}");
        let found = r["diagnostics"].as_array().unwrap();
        assert_eq!((found.len(), &found[0]["code"]), (1, &json!(code)), "{r}");
        assert!(found[0]["message"].as_str().unwrap().contains(said), "{r}");
    }
}

/// <tyr-item id="00e89c80-f362-4a85-9775-91be05197970" type="integrationtest">
/// Over MCP, `tyr_list` refuses a query that can never match with the message of the
/// command line, never as an empty list, and names the call that lists the other project.
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// </tyr-item>
#[test]
fn impossible_queries_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    for e in ["wiper-vehicle", "wiper-platform"] {
        common::copy_dir(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples")
                .join(e),
            &top.join(e),
        );
    }
    let mut c = Client::start(&top.join("wiper-vehicle"), true);
    for (args, want) in [
        (
            json!({"project": "tyr/wiper-platform", "query": "\"rian\" in needs"}),
            "'rian' is no value of needs (rain, heated_nozzle); did you mean 'rain'?",
        ),
        (
            json!({"query": "type == \"prd_req\""}),
            "another project has it: `tyr_list (project: tyr/wiper-platform)`",
        ),
    ] {
        let r = c.call("tyr_list", args);
        assert_eq!(r["isError"], true, "{r}");
        let e = &r["structuredContent"]["error"];
        assert_eq!(e["kind"], "invalid-input", "{r}");
        assert!(e["message"].as_str().unwrap().contains(want), "{r}");
    }
}

/// <tyr-item id="0d959cc6-d136-40ea-a10d-e3db0e942293" type="integrationtest">
/// Over MCP, `tyr_events` with `query` lists only the requirements of that level, with
/// `query` and `matching` beside `counts` and an `ok` of the whole run; its text says that
/// it is filtered.
/// <tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"></tyr-link>
/// </tyr-item>
#[test]
fn part_of_a_run_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-query-strict"),
        p,
    );
    let mut c = Client::start(p, true);
    let q = "\"asil_b\" in safety";
    let r = c.call(
        "tyr_events",
        json!({"paths": ["run.log"], "strict": true, "query": q}),
    );
    let v = &r["structuredContent"];
    assert_eq!((&v["query"], &v["ok"]), (&json!(q), &json!(false)), "{r}");
    let x = &v["types"][0]["through"][0];
    assert_eq!(x["items"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(x["counts"], json!({"fail": 1, "pass": 1}), "{r}");
    assert_eq!(
        x["matching"],
        json!({"count": 1, "counts": {"pass": 1}}),
        "{r}"
    );
}

/// <tyr-item id="cf5d54a5-aba0-4a69-a21b-7c7801f1d6bc" type="integrationtest">
/// Over MCP, `tyr_events` and `tyr_report` take `group_by` and give the counts per value,
/// `null` for the items without one; `summary` beside it is refused.
/// <tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"></tyr-link>
/// </tyr-item>
#[test]
fn counts_per_value_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-group-by"),
        p,
    );
    let mut c = Client::start(p, true);
    let r = c.call(
        "tyr_events",
        json!({"paths": ["run.log"], "group_by": ["safety"]}),
    );
    let x = &r["structuredContent"]["types"][0]["through"][0];
    assert_eq!(x["groups_overlap"], true, "{r}");
    let last = json!({"values": {"safety": null}, "count": 1, "counts": {"no_link": 1}});
    assert_eq!(x["groups"][2], last, "{r}");
    let r = c.call(
        "tyr_report",
        json!({"events": ["run.log"], "group_by": ["safety"], "sections": ["events"]}),
    );
    let x = &r["structuredContent"]["events"]["types"][0]["through"][0];
    assert_eq!(x["groups"][2], last, "{r}");
    assert_eq!(x["items"].as_array().unwrap().len(), 4, "{r}");
    let r = c.call(
        "tyr_events",
        json!({"paths": ["run.log"], "group_by": ["safety"], "summary": true}),
    );
    assert_eq!(r["isError"], true, "{r}");
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d08" type="integrationtest">
/// Over MCP, the warning of a run on another version gives the call that judges it there, and `tyr_events` with that `head` does.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_at_its_version_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/events-change-reworded");
    common::copy_dir(&case.join("base"), p);
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "base"]));
    assert!(git(p, &["tag", "v1"]));
    let commit = std::fs::read_to_string(p.join(".git/refs/tags/v1")).unwrap();
    let commit = commit.trim();
    common::copy_dir(&case, p);
    let log = std::fs::read_to_string(p.join("run.log")).unwrap();
    std::fs::write(p.join("run.log"), log.replace("<base>", commit)).unwrap();
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "head"]));
    let mut c = Client::start(p, true);
    let r = c.call("tyr_events", json!({"paths": ["run.log"]}));
    let said = format!("`tyr_events (run.log, head: {})`", &commit[..12]);
    let message = &r["structuredContent"]["diagnostics"][0]["message"];
    assert!(message.as_str().unwrap().contains(&said), "{r}");
    let r = c.call(
        "tyr_events",
        json!({"paths": ["run.log"], "head": &commit[..12]}),
    );
    let v = &r["structuredContent"];
    assert_eq!(v["head"]["commit"], json!(commit), "{r}");
    assert_eq!(v["diagnostics"].as_array().unwrap().len(), 0, "{r}");
}

/// <tyr-item id="5008db81-4b73-493d-8fe0-4cdbe20aa239" type="integrationtest">
/// `tyr_create` and `tyr_move` take `under`, `first` and `line`, and answer each item's
/// place as data an assistant can check without reading the file; `first` without `under`,
/// and `under` with another place or without a file, are refused.
/// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
/// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
/// <tyr-link type="verifies" target="bebb5b27-ed56-46b5-a6c4-9fcdd7d6cf06"></tyr-link>
/// </tyr-item>
#[test]
fn items_under_headings_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("r.md"),
        "# Reqs\n\n## A\n\n### Tests\n\n## B\n\nIntro.\n\n### Tests\n",
    )
    .unwrap();
    let mut c = Client::start(d.path(), false);
    let r = c.call(
        "tyr_create",
        json!({"type": "req", "file": "r.md", "under": "B", "items": [
            {"title": "One"}, {"title": "Two"}, {"title": "Three", "under": "A"}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let made = &r["structuredContent"]["created"];
    // The heading's line once all are written: the third went above it.
    let now = read(d.path(), "r.md");
    let line = now.lines().position(|l| l == "## B").unwrap() + 1;
    assert!(line > 7, "{now}");
    assert_eq!(
        made[1]["place"],
        json!({"text": "under B, after R-1", "under": "B", "line": line, "after": "R-1"})
    );
    assert_eq!(
        made[2]["place"],
        json!({"text": "under A", "under": "A", "line": 3})
    );

    let r = c.call(
        "tyr_move",
        json!({"items": ["R-3", "R-1"], "under": "Tests", "line": 20, "first": true}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let moved = &r["structuredContent"]["moved"];
    assert_eq!(moved[0]["place"]["text"], "under Tests (in B)", "{r}");
    assert_eq!(moved[1]["place"]["after"], "R-3", "{r}");
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("moved R-3 under Tests (in B), r.md:"),
        "{text}"
    );

    for (tool, args, says) in [
        (
            "tyr_create",
            json!({"type": "req", "file": "r.md", "first": true}),
            "`first` goes with `under`",
        ),
        (
            "tyr_create",
            json!({"type": "req", "under": "A"}),
            "give `file`",
        ),
        (
            "tyr_create",
            json!({"type": "req", "file": "r.md", "under": "A", "before": "R-1"}),
            "not both",
        ),
        (
            "tyr_create",
            json!({"type": "req", "file": "r.md", "under": "A", "prose": "Intro."}),
            "does not go with `prose`",
        ),
        (
            "tyr_move",
            json!({"items": ["R-1"], "to": "r.md", "first": true}),
            "`first` goes with `under`",
        ),
        (
            "tyr_move",
            json!({"items": ["R-1"], "to": "r.md", "line": 3}),
            "in a Markdown document it goes with `under`",
        ),
        (
            "tyr_move",
            json!({"items": ["R-1"], "under": "Tests"}),
            "say which with `line`",
        ),
        (
            "tyr_move",
            json!({"items": ["R-1"], "under": "A", "expected_line": "x"}),
            "`expected_line` is the code on the `line`",
        ),
    ] {
        let r = c.call(tool, args.clone());
        assert_eq!(r["isError"], true, "{args}: {r}");
        let m = r["structuredContent"]["error"]["message"].as_str().unwrap();
        assert!(m.contains(says), "{args}: {m}");
    }
}

/// <tyr-item id="c23c55f5-def1-4de2-b24c-777d3bda4fb3" type="integrationtest">
/// Over MCP, a write where the runtime directory cannot be used is a tool error of kind
/// `io` naming the directory and `TYR_RUNTIME_DIR`, and changes no file; a read works.
/// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_without_a_runtime_directory_is_a_tool_error() {
    let d = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&file).unwrap();
    // Below a file: it cannot be created.
    let rt = file.join("rt");
    let env = [("TYR_RUNTIME_DIR", rt.to_str().unwrap())];
    let mut c = Client::start_env(d.path(), &[], &env);
    let r = c.call("tyr_set", json!({"item": "SW-BRK-1", "title": "Unlocked"}));
    assert_eq!(r["isError"], true, "{r}");
    let error = &r["structuredContent"]["error"];
    assert_eq!(error["kind"], "io", "{r}");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with("nothing written, no write lock: cannot create ")
            && message.contains("set `TYR_RUNTIME_DIR` to a private directory"),
        "{message}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    let r = c.call("tyr_show", json!({"item": "SW-BRK-1"}));
    assert_ne!(r["isError"], true, "{r}");
}

/// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a09" type="integrationtest">
/// Over MCP `tyr_review` with `list` and `limit: 0` answers with the group of links whose targets
/// had only a value renamed and no other link, in under 1,500 bytes for 40 links, the group's
/// command written as a tool call; `group` marks them, and again is a conflict. A read-only server
/// lists the group and refuses to mark it.
/// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
/// <tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"></tyr-link>
/// </tyr-item>
#[test]
fn a_group_of_links_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let git = |args: &[&str]| {
        tyr_core::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(p)
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !git(&["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let write = |value: &str| {
        let model = format!(
            "vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n    fields:\n      - {{name: key, type: string, unique: true}}\n      - {{name: priority, type: {{type: enum, values: [{value}, low]}}}}\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, review: true}}\n"
        );
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let reqs: String = (0..40)
            .map(|n| format!("<tyr-item id=\"{n:08x}-1111-4111-8111-111111111111\" type=\"req\" key=\"R-{n}\" priority=\"{value}\">\n\nText {n}.\n\n</tyr-item>\n\n"))
            .collect();
        std::fs::write(p.join("r.md"), reqs).unwrap();
    };
    write("high");
    let tests: String = (0..40)
        .map(|n| format!("<tyr-item id=\"{n:08x}-2222-4111-8111-111111111111\" type=\"test\">\n\nTest {n}.\n\n<tyr-link type=\"verifies\" target=\"{n:08x}-1111-4111-8111-111111111111\"/>\n\n</tyr-item>\n\n"))
        .collect();
    std::fs::write(p.join("t.md"), tests).unwrap();
    // Only a person reviews a whole path.
    assert_eq!(tyr(p, &["review", "."]).code, 0);
    let mut c = Client::start(p, false);
    assert!(git(&["add", "-A"]) && git(&["commit", "-qm", "First"]));
    write("essential");
    let list = json!({"list": true, "limit": 0});
    let r = c.call("tyr_review", list.clone());
    let v = &r["structuredContent"];
    let g = &v["groups"][0];
    assert_eq!((&g["links"], &v["count"]), (&json!(40), &json!(40)), "{r}");
    assert_eq!(v["links"], json!([]), "{r}");
    let text = r["content"][0]["text"].as_str().unwrap();
    let id = g["group"].as_str().unwrap();
    assert!(
        text.contains(&format!("`tyr_review (group: {id})`")),
        "{text}"
    );
    assert!(text.len() < 1500, "{} bytes: {text}", text.len());

    let mut reader = Client::start(p, true);
    let r = reader.call("tyr_review", list);
    assert_eq!(r["structuredContent"]["groups"][0]["group"], id, "{r}");
    let r = reader.call("tyr_review", json!({"group": id}));
    assert_eq!(r["isError"], true, "{r}");

    let r = c.call("tyr_review", json!({"group": id}));
    assert!(r["isError"] != true, "{r}");
    assert_eq!(
        r["structuredContent"]["links"].as_array().unwrap().len(),
        40
    );
    let r = c.call("tyr_review", json!({"group": id}));
    assert_eq!(r["structuredContent"]["error"]["kind"], "conflict", "{r}");
    assert!(r.to_string().contains("`tyr_review (list: true)`"), "{r}");
}

/// <tyr-item id="e4e8e164-9d89-480d-a11f-a20f7fa3bbb0" type="integrationtest">
/// After a write cut off, `tyr_check` says so in its text and as `note`, the rest of its
/// report as without it; the next write has it first of its findings, or, of several items,
/// as `note`; then nothing says it. A refused write has it at the end of its error.
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_cut_off_is_said_over_mcp() {
    let d = common::example();
    let p = d.path();
    let files = [
        ("requirements/overview.md", true),
        ("requirements/software/brake-sw.md", false),
    ];
    let mut c = Client::start(p, false);
    let whole = c.call("tyr_check", json!({}));
    common::cut_off(p, &files);
    let mut r = c.call("tyr_check", json!({}));
    let text = r["content"][0]["text"].as_str().unwrap().to_string();
    let note = r["structuredContent"]["note"].take();
    let note = note.as_str().unwrap();
    assert!(
        note.contains("was cut off: requirements/overview.md is written, "),
        "{note}"
    );
    let before = whole["content"][0]["text"].as_str().unwrap();
    assert_eq!(text, format!("{before}{note}\n"));
    r["structuredContent"]
        .as_object_mut()
        .unwrap()
        .remove("note");
    assert_eq!(r["structuredContent"], whole["structuredContent"]);

    let set = |item: Value, status: &str| json!({"item": item, "fields": {"status": status}});
    let r = c.call("tyr_set", set("SW-BRK-1".into(), "nonsense"));
    assert_eq!(r["isError"], true);
    let error = r["content"][0]["text"].as_str().unwrap();
    assert!(error.trim_end().ends_with(note), "{error}");
    let r = c.call("tyr_set", set("SW-BRK-1".into(), "draft"));
    assert_eq!(r["structuredContent"]["findings"][0], note, "{r}");
    let r = c.call("tyr_set", set("SW-BRK-1".into(), "approved"));
    assert!(!r.to_string().contains("cut off"), "{r}");
    common::cut_off(p, &files);
    let both = json!({"items": ["SW-BRK-1", "SW-BRK-2"], "fields": {"status": "review"}});
    let r = c.call("tyr_set", both);
    assert_eq!(r["structuredContent"]["note"], note, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains(note));
}

/// <tyr-item id="a5e0c792-3f4b-4d86-8a17-e6b92d5f1c08" type="integrationtest">
/// After a merge that dropped a change, `tyr_check` says it in its text and as `note` in the
/// words of `tyr check`, the rest of its report as before the merge; a commit later it does not.
/// <tyr-link type="verifies" target="6e498ef3-8136-4006-b290-28d1878a9c36"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_merge_did_not_keep_is_said_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    common::merge_that_drops(p, &|args| git(p, args));
    if !p.join(".git").exists() {
        return;
    }
    let mut c = Client::start(p, true);
    let r = c.call("tyr_check", json!({}));
    let note = r["structuredContent"]["note"].as_str().unwrap();
    assert!(
        note.contains("does not keep what a branch changed: R-1; "),
        "{note}"
    );
    let said = common::tyr(p, &["check"]);
    assert_eq!(format!("{note}\n"), said.stderr);
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.ends_with(&said.stderr), "{text}");
    assert!(git(p, &["commit", "-q", "--allow-empty", "-m", "Next"]));
    let r = c.call("tyr_check", json!({}));
    assert!(r["structuredContent"].get("note").is_none(), "{r}");
}

/// <tyr-item id="5910a64c-fadf-4baa-b5b2-ae564c4aade8" type="integrationtest">
/// An item too long to show names what is long in it and the call that gives that: its text
/// in parts, its links in pieces, or the file that has its field.
/// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_long_in_an_item() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: note, type: string}\nlinks:\n  - {name: refines, from: req, to: req}\n",
    )
    .unwrap();
    let id = |n: usize| format!("{n:08x}-0000-4000-8000-000000000000");
    let long = "word ".repeat(12_000);
    let mut text = format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"TEXT\">\n{long}\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\" key=\"FIELD\" note=\"{long}\">\nF\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\" key=\"LINKS\">\nL\n</tyr-item>\n",
        id(1),
        id(2),
        id(3)
    );
    for n in 0..1000 {
        text.push_str(&format!(
            "\n<tyr-item id=\"{}\" type=\"req\">\nItem {n}\n<tyr-link type=\"refines\" target=\"{}\"/>\n</tyr-item>\n",
            id(n + 10),
            id(3)
        ));
    }
    std::fs::write(d.path().join("a.md"), text).unwrap();
    let mut c = Client::start(d.path(), true);
    for (item, how) in [
        ("TEXT", "`tyr_doc (a.md, item_text: true, from_line: 1)`"),
        ("FIELD", "only the file has them whole: a.md:5"),
        ("LINKS", "`tyr_list (linked_to: LINKS, limit: 100)`"),
    ] {
        let r = c.call("tyr_show", json!({"item": item}));
        assert_eq!(r["isError"], true, "{item}");
        let said = r["content"][0]["text"].as_str().unwrap();
        assert!(said.ends_with(how), "{said}");
    }
    let r = c.call("tyr_list", json!({"linked_to": "LINKS", "limit": 100}));
    let said = r["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("100 of 1000"), "{said}");
}

/// <tyr-item id="d7258ece-aba3-48e5-812a-b6827eb61f31" type="integrationtest">
/// A document larger than an answer comes in parts, each under 40 kB: following `next_line`
/// gives every line, table row, item and item text once, also a line of 60 kB, an item of
/// 90 kB and the items one query lists; the first part names the headings, and `from_line`
/// with one starts there. No part of it is refused.
/// <tyr-link type="verifies" target="f770d495-a836-47d4-8f52-a23fde07fea8"></tyr-link>
/// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
/// </tyr-item>
#[test]
fn a_long_document_in_parts() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let mut prose = String::from("# Report\n");
    for n in 1..=60 {
        prose.push_str(&format!("\n## Chapter {n}\n"));
        for k in 0..5 {
            prose.push_str(&format!("\nc{n}p{k} {}\n", "words that go on ".repeat(15)));
        }
    }
    prose.push_str("\n| a | b |\n|---|---|\n");
    (0..3000).for_each(|k| prose.push_str(&format!("| r{k} | {k} |\n")));
    prose.push_str("\n## One line\n\n");
    (0..10_000).for_each(|k| prose.push_str(&format!("w{k} ")));
    prose.push_str("\n\n## Last\n\nThe end.\n");
    std::fs::write(d.path().join("report.md"), &prose).unwrap();
    let mut items = String::from("# Items\n");
    for n in 0..700 {
        let body = format!("b{n} ").repeat(if n == 300 { 18_000 } else { 3 });
        items.push_str(&format!(
            "\n<tyr-item id=\"{:08x}-0000-4000-8000-000000000000\" type=\"req\">\nItem {n}\n\n{body}\n</tyr-item>\n",
            n + 1
        ));
    }
    std::fs::write(d.path().join("items.md"), items).unwrap();
    std::fs::write(
        d.path().join("lists.md"),
        concat!(
            "# Lists\n\n<tyr-list>\n<tyr-query q=\"true\"/>\n</tyr-list>\n\nBetween.\n\n",
            "<tyr-table columns=\"id, title\">\n<tyr-query q=\"true\"/>\n</tyr-table>\n\nAfter.\n",
        ),
    )
    .unwrap();
    let mut c = Client::start(d.path(), true);
    // Every part of a file, read on until there is none.
    let mut read = |args: Value| -> Vec<Value> {
        let mut parts = Vec::new();
        let mut from = Value::Null;
        loop {
            let mut a = args.clone();
            if !from.is_null() {
                a["from_line"] = from.clone();
            }
            let r = c.call("tyr_doc", a);
            assert_eq!(r["isError"], false, "{args} {from}: {r}");
            let (v, text) = (&r["structuredContent"], &r["content"][0]["text"]);
            let text = text.as_str().unwrap();
            assert!(v.to_string().len() <= 40_000 && text.len() <= 40_000);
            parts.push(v.clone());
            assert!(parts.len() < 60, "{args}: no end at {from}");
            if v["next_line"].is_null() {
                assert!(text.ends_with("the end of the file.\n"), "{args}");
                return parts;
            }
            let on = match &v["next_line"] {
                Value::String(s) => s.clone(),
                n => n.to_string(),
            };
            let last = text.lines().last().unwrap();
            assert!(last.ends_with(&format!("`from_line: {on}`.")), "{last}");
            assert_ne!(v["next_line"], from);
            from = v["next_line"].clone();
        }
    };
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
    let all = |parts: &[Value], of: &dyn Fn(&Value) -> Vec<String>| -> Vec<String> {
        (parts.iter())
            .flat_map(|v| v["parts"].as_array().unwrap())
            .flat_map(of)
            .collect()
    };
    let parts = read(json!({"file": "report.md"}));
    let got = all(&parts, &|p| words(p["text"].as_str().unwrap_or("")));
    assert_eq!(got, words(&prose));
    let hash = &parts[0]["parts"][0]["hash"];
    assert!(parts.iter().all(|v| v["parts"][0]["hash"] == *hash));
    assert_eq!(parts[0]["lines"], prose.lines().count());
    let headings = parts[0]["headings"].as_array().unwrap();
    assert_eq!(headings.len(), 63);
    assert!(parts[1..].iter().all(|v| v["headings"].is_null()));
    let forty = &headings[40];
    assert_eq!(forty["text"], "Chapter 40");

    let own = |p: &Value| vec![p["item"]["title"].as_str().unwrap_or("").to_string()];
    let titles: Vec<String> = (0..700).map(|n| format!("Item {n}")).collect();
    let parts = read(json!({"file": "items.md"}));
    assert_eq!(all(&parts, &own)[1..], titles);
    let parts = read(json!({"file": "items.md", "item_text": true}));
    let got = all(&parts, &|p| words(p["item"]["text"].as_str().unwrap_or("")));
    let of = |t: &str| got.iter().filter(|w| *w == t).count();
    assert_eq!((of("b299"), of("b300"), of("b301")), (3, 18_000, 3));
    let parts = read(json!({"file": "lists.md"}));
    let listed = all(&parts, &own);
    assert_eq!(listed.iter().filter(|t| !t.is_empty()).count(), 700);
    let rows = all(&parts, &|p| {
        (p["table"]["rows"].as_array().into_iter().flatten())
            .map(|r| r["cells"][1].as_str().unwrap().to_string())
            .collect()
    });
    assert_eq!(rows, titles);

    let r = c.call(
        "tyr_doc",
        json!({"file": "report.md", "from_line": forty["line"]}),
    );
    let first = &r["structuredContent"]["parts"][0];
    assert!(
        first["text"]
            .as_str()
            .unwrap()
            .starts_with("## Chapter 40\n")
    );
    assert_eq!(first["continued"], true);
}

/// <tyr-item id="4ab19871-398c-4cf4-bf3d-6f667027711b" type="integrationtest">
/// Where only the data of an answer is over 40 kB, the text comes alone, whole: its first
/// line says that the data was left out and what narrows that tool, the verdict and counts
/// are in it, and there is no structured result; with less asked, the data is back.
/// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
/// </tyr-item>
#[test]
fn the_text_alone_where_the_data_is_too_large() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-group-by"),
        p,
    );
    // 200 requirements whose test has no event in the run.
    let mut more = String::new();
    for n in 1..=200 {
        let (req, test) = (format!("{n:08x}-0000-4000-8000-00000000000a"), n + 5000);
        more.push_str(&format!(
            "\n<tyr-item id=\"{req}\" type=\"req\" key=\"OPEN-{n}\">\nOpen {n}\n</tyr-item>\n\n<tyr-item id=\"{test:08x}-0000-4000-8000-00000000000b\" type=\"test\" key=\"TEST-{n}\">\nTest {n}\n<tyr-link type=\"verifies\" target=\"{req}\"/>\n</tyr-item>\n"
        ));
    }
    std::fs::write(p.join("open.md"), more).unwrap();
    let mut c = Client::start(p, true);
    let ask = json!({"paths": ["run.log"], "summary": true});
    let r = c.call("tyr_events", ask);
    assert_eq!(r["isError"], false, "{r}");
    assert!(r["structuredContent"].is_null(), "the text alone");
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.len() <= 40_000, "{}", text.len());
    let first = text.lines().next().unwrap();
    assert!(
        first.starts_with("The text alone: the data of this answer (") && first.contains("`paths`"),
        "{first}"
    );
    assert!(!first.contains("`summary"), "asked for already: {first}");
    for whole in [
        "3 targets: 1 fail, 2 pass; 201 without a result",
        "not all pass: 3 events",
    ] {
        assert!(text.contains(whole), "{whole}: {text}");
    }
    assert!(
        (1..=200).all(|n| text.contains(&format!("OPEN-{n} "))),
        "{text}"
    );
    // Less asked for: the data again.
    let less = json!({"paths": ["run.log"], "summary": true, "query": "key == \"OPEN-7\""});
    let r = c.call("tyr_events", less);
    assert!(r["structuredContent"].is_object(), "{r}");
}

/// <tyr-item id="ea7aeabd-cc06-4db6-bf90-b30eb3d7ac7e" type="integrationtest">
/// `tyr_set` with `check` and a new title or text answers what the write then says, on a
/// read-only server too, and changes no file; an argument of the wrong type is named; one that
/// another tool has names that tool, also where the server does not offer it; and `tyr_doc` of
/// a file of an external project names the call that reads it.
/// <tyr-link type="verifies" target="146c16b3-6d2c-460f-bfcd-e78b6d3a04b7"></tyr-link>
/// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
/// <tyr-link type="verifies" target="f770d495-a836-47d4-8f52-a23fde07fea8"></tyr-link>
/// </tyr-item>
#[test]
fn an_answer_to_go_on_from() {
    let d = common::example();
    let p = d.path();
    let mut c = Client::start(p, true);
    let title = json!({"item": "SYS-BRK-1", "title": "Brake at once", "check": true});
    let looked = c.call("tyr_set", title.clone());
    assert_eq!(looked["isError"], false, "{looked}");
    let looked = &looked["structuredContent"];
    let old = c.call("tyr_show", json!({"item": "SYS-BRK-1"}));
    assert_eq!(old["structuredContent"]["title"], "Brake on pedal press");
    let mut says = |tool: &str, args: Value| {
        let r = c.call(tool, args);
        assert_eq!(r["isError"], true, "{r}");
        r["content"][0]["text"].as_str().unwrap().to_string()
    };
    assert_eq!(
        says("tyr_trace", json!({"item": "SYS-BRK-1", "depth": "x"})),
        "invalid arguments: `depth`: expected a number, got \"x\""
    );
    assert_eq!(
        says(
            "tyr_doc",
            json!({"file": "requirements/overview.md", "move": "Limits"})
        ),
        "invalid arguments: unknown argument 'move'; `tyr_edit_doc` has it, which this read-only server does not offer"
    );
    let there = "`tyr_doc (requirements/customer.md, project: tyr/brake-customer-reqs)`";
    for file in [
        "requirements/customer.md",
        "../brake-customer-reqs/requirements/customer.md",
    ] {
        let said = says("tyr_doc", json!({"file": file}));
        assert!(said.ends_with(&format!("has it: {there}")), "{said}");
    }
    let said = says("tyr_doc", json!({"file": "requirements/none.md"}));
    assert!(!said.contains("external"), "{said}");

    let mut c = Client::start(p, false);
    let mut args = title;
    args["check"] = json!(false);
    let did = c.call("tyr_set", args);
    let did = &did["structuredContent"];
    for k in ["changed", "lines", "findings", "suspect"] {
        assert_eq!(looked[k], did[k], "{k}");
    }
    assert!(did["suspect"].as_u64() > Some(0), "{did}");
    let said = c.call("tyr_model", json!({"replace": "a", "with": "b"}));
    let said = said["content"][0]["text"].as_str().unwrap();
    assert!(
        said.ends_with("'replace'; `tyr_edit_model` has it")
            || said.ends_with("'with'; `tyr_edit_model` has it"),
        "{said}"
    );
}

/// <tyr-item id="bbf539ff-c0f2-430b-b906-b15fe1d4ac11" type="integrationtest">
/// `tyr_unlink` with several `from`, one of which has no link to `to`, is an error that names
/// the pair and writes nothing; without that one the links go, and none is counted as left.
/// Where a target holds the link, the refusal gives the tool call that removes both, which does.
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn unlink_takes_out_every_link_or_none() {
    let d = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_link", json!({"from": "SW-BRK-2", "to": "SYS-BRK-1"}));
    assert_eq!(r["isError"], false, "{r}");
    let was = std::fs::read_to_string(&file).unwrap();
    let all = json!({"from": ["SW-BRK-1", "SW-BRK-2", "SYS-BRK-2"], "to": ["SYS-BRK-1"]});
    let r = c.call("tyr_unlink", all);
    let error = &r["structuredContent"]["error"];
    assert_eq!(
        (&r["isError"], &error["kind"]),
        (&true.into(), &"not-found".into()),
        "{r}"
    );
    assert_eq!(
        error["message"], "nothing was changed: SYS-BRK-2 has no link to SYS-BRK-1",
        "{r}"
    );
    let r = c.call(
        "tyr_unlink",
        json!({"from": "SW-BRK-1", "to": ["SW-BRK-2", "SYS-BRK-1"]}),
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    // On Windows a command holds no double quote within a word.
    let query = match cfg!(windows) {
        true => "\"key in ['SW-BRK-1', 'SW-BRK-2']\"",
        false => "'key in [\"SW-BRK-1\", \"SW-BRK-2\"]'",
    };
    assert!(
        text.contains(&format!(
            "but SW-BRK-2 links to SYS-BRK-1. If that was meant: `tyr_unlink (query: {query}, \
             SYS-BRK-1)`"
        )),
        "{text}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), was);
    let both = json!({"query": "key in [\"SW-BRK-1\", \"SW-BRK-2\"]", "to": ["SYS-BRK-1"]});
    let r = c.call("tyr_unlink", both);
    let done = &r["structuredContent"];
    assert_eq!(
        (&done["links"], &done["unchanged"]),
        (&2.into(), &0.into()),
        "{r}"
    );
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a59" type="integrationtest">
/// `tyr_link` with `instead_of` points the links of several `from`, or of a `query`, at the one
/// `to`, none reviewed, and says so in its data and its text; two `to`, and both `from` and a
/// `query`, are refused in the arguments' names, and nothing is written.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn links_pointed_at_another_item() {
    let d = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let mut c = Client::start(d.path(), false);
    let r = c.call("tyr_link", json!({"from": "SW-BRK-2", "to": "SYS-BRK-1"}));
    assert_eq!(r["isError"], false, "{r}");
    let was = std::fs::read_to_string(&file).unwrap();
    let from = json!(["SW-BRK-1", "SW-BRK-2"]);
    for (args, says) in [
        (
            json!({"from": from, "to": ["SYS-BRK-2", "SYS-BRK-3"], "instead_of": "SYS-BRK-1"}),
            "`instead_of` takes one `to`",
        ),
        (
            json!({"from": from, "query": "true", "to": "SYS-BRK-2", "instead_of": "SYS-BRK-1"}),
            "not both",
        ),
    ] {
        let r = c.call("tyr_link", args);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(r["isError"] == true && text.contains(says), "{r}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), was);
    }
    let query = "key in [\"SW-BRK-1\", \"SW-BRK-2\"]";
    let r = c.call(
        "tyr_link",
        json!({"query": query, "to": "SYS-BRK-2", "instead_of": "SYS-BRK-1"}),
    );
    let done = &r["structuredContent"];
    assert_eq!(done["instead_of"]["key"], "SYS-BRK-1", "{r}");
    assert!(done.get("reviewed").is_none(), "{r}");
    let told = done["links"].as_u64().unwrap() + done["kept"].as_u64().unwrap_or(0);
    assert_eq!((told, &done["unreviewed"]), (2, &done["links"]), "{r}");
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("→ SYS-BRK-2 (was SYS-BRK-1)")
            && text.contains("`tyr_review (list: true, to: SYS-BRK-2)`"),
        "{text}"
    );
}

/// <tyr-item id="c94e6b17-20fd-4a83-8d5e-6f3a91b7e05c" type="integrationtest">
/// With a feature that the product lacks in a selection's query, `tyr_assign_ids` leaves its
/// rows as they are written, and says that the query is invalid, not that its rows are stale.
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// </tyr-item>
#[test]
fn rows_wait_over_mcp() {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let p = d.top().join("wiper-vehicle");
    let file = path(&p, "requirements/scope.md");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("| [PRD-"), "{text}");
    let spoiled = text.replace("\"heated_nozzle\"", "\"heated_nossle\"");
    assert_ne!(spoiled, text);
    std::fs::write(&file, &spoiled).unwrap();
    let mut c = Client::start(&p, false);
    let r = c.call("tyr_assign_ids", json!({}));
    assert_eq!(r["isError"], false, "{r}");
    let r = r.to_string();
    assert!(r.contains("invalid-query") && !r.contains("stale-"), "{r}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), spoiled);
}

/// <tyr-item id="5d5aff65-1fb9-4351-9d2a-c3c4d916bf29" type="integrationtest">
/// Over MCP too, a customer of a product hears nothing of another one that only the product
/// lists: check, coverage, events, a report, info and a list over the product by the links
/// into it name it nowhere, and the last leaves out what only that customer uses.
/// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
/// </tyr-item>
#[test]
fn another_customer_is_not_named_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    common::copy_dir(&repo.join("validation/cases/events-unlisted-links"), p);
    // The product's own words speak of `other`: what is looked for is its id and its item.
    let file = p.join("product/p.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("`other`", "someone else")).unwrap();
    let mut c = Client::start(p, true);
    let query = "linked_from(\"met_by\")";
    for (tool, args) in [
        ("tyr_check", json!({"strict": true, "stamp": true})),
        ("tyr_coverage", json!({"stamp": true})),
        ("tyr_events", json!({"paths": ["run.log"]})),
        ("tyr_report", json!({"events": ["run.log"]})),
        ("tyr_info", json!({})),
        ("tyr_list", json!({"project": "product", "query": query})),
    ] {
        let r = c.call(tool, args);
        assert_ne!(r["isError"], true, "{tool}: {r}");
        let all = r.to_string();
        assert!(!all.contains("O-1"), "{tool}: {all}");
        for named in [
            "\"other\"",
            "'other'",
            "external other",
            "other:",
            "../other",
        ] {
            let named = named.replace('"', "\\\"");
            assert!(!all.contains(&named), "{tool} says {named}: {all}");
        }
        assert!(
            !r["structuredContent"].to_string().contains("\"other\""),
            "{tool}: {r}"
        );
        if tool == "tyr_list" {
            assert!(all.contains("PRD-1") && all.contains("PRD-3") && !all.contains("PRD-2"));
        }
    }
}

/// <tyr-item id="6d0351c1-4498-4202-8043-15a9ed588a0f" type="integrationtest">
/// The server on stdio stays with the project it was started in: with that folder gone, every tool
/// but the guide answers that it is, and neither lists nor writes the project above it, nor
/// starts a new one with `tyr_init`; a client that starts meanwhile isn't told of the one above. When
/// the folder is back the tools answer again, also when the model's id was changed over it.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_that_goes_is_not_the_one_above() {
    let d = tempfile::tempdir().unwrap();
    let outer = common::real_path(d.path()).join("outer");
    let sub = outer.join("sub");
    let project = |dir: &std::path::Path, id: &str, item: &str| {
        std::fs::create_dir_all(dir).unwrap();
        let model = format!("name: {id}\nid: demo/{id}\nitems:\n  - name: req\n");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let text =
            format!("<tyr-item id=\"{item}\" type=\"req\">\n\n### The {id}\n\n</tyr-item>\n");
        std::fs::write(dir.join("i.md"), text).unwrap();
    };
    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    project(&outer, "outer", A);
    project(&sub, "sub", B);
    std::fs::create_dir(sub.join("docs")).unwrap();
    let mut c = Client::start(&sub.join("docs"), false);
    let edit = json!({"replace": "id: demo/sub", "with": "id: demo/mine"});
    let r = c.call("tyr_edit_model", edit);
    assert_eq!(r["isError"], false, "{r}");
    let list = |c: &mut Client| c.call("tyr_list", json!({}))["structuredContent"].clone();
    assert_eq!(list(&mut c)["items"][0]["title"], "The sub");
    let above = || std::fs::read_to_string(outer.join("i.md")).unwrap();
    let was = above();
    let away = outer.parent().unwrap().join("away");
    std::fs::rename(&sub, &away).unwrap();
    for (tool, args) in [
        ("tyr_list", json!({})),
        ("tyr_set", json!({"item": A, "title": "Written"})),
        (
            "tyr_create",
            json!({"type": "req", "file": "i.md", "title": "New"}),
        ),
        ("tyr_model", json!({"raw": true})),
        ("tyr_edit_model", json!({"replace": "demo/", "with": "x/"})),
        ("tyr_init", json!({})),
    ] {
        let r = c.call(tool, args);
        assert_eq!(r["isError"], true, "{tool}: {r}");
        let said = r["structuredContent"]["error"]["message"].as_str().unwrap();
        let gone = format!("the folder {} is gone", sub.display());
        assert!(said.starts_with(&gone), "{tool}: {said}");
        assert!(said.contains("Nothing is read or written until the folder is back"));
    }
    assert_eq!(c.call("tyr_guide", json!({}))["isError"], false);
    assert_eq!(above(), was);
    assert!(!sub.exists());
    std::fs::rename(&away, &sub).unwrap();
    assert_eq!(list(&mut c)["items"][0]["title"], "The sub");
    project(&sub, "third", B);
    let r = c.call("tyr_set", json!({"item": B, "title": "Written"}));
    assert_eq!(r["isError"], false, "{r}");
    project(&sub, "another", A);
    let r = c.call("tyr_set", json!({"item": A, "title": "Written"}));
    let said = r["structuredContent"]["error"]["message"].as_str().unwrap();
    assert!(
        said.contains("another project now ('demo/another', not 'demo/third')"),
        "{said}"
    );
    assert_eq!(above(), was);
}

/// <tyr-item id="1a2ca778-cd59-433f-b819-ab54f2c2ba03" type="integrationtest">
/// The server on stdio knows its project by its items from the start: an id changed before the
/// first call, or with a fault in the model, doesn't turn it into another one, and the fault is
/// repaired. An external project in whose folder another stands, without an id, isn't written.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_is_known_by_its_items() {
    let d = tempfile::tempdir().unwrap();
    let dir = common::real_path(d.path()).join("outer");
    let sub = dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let text = "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\">\n\n### One\n\n</tyr-item>\n";
    std::fs::write(dir.join("i.md"), text).unwrap();
    std::fs::write(sub.join("i.md"), text.replace('1', "2")).unwrap();
    let model = |dir: &std::path::Path, id: &str, more: &str| {
        let model = format!("{id}items:\n  - name: req\n{more}");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    };
    let uses = "externals:\n  - {id: demo/sub, path: sub}\n";
    model(&dir, "id: demo/a\n", uses);
    model(&sub, "id: demo/sub\n", "");
    let mut c = Client::start_with(&dir, &["--write-externals"]);
    model(&dir, "id: demo/b\n", uses);
    let r = c.call("tyr_list", json!({}));
    assert_eq!(r["isError"], false, "{r}");
    let fault = "links:\n  - {name: uses, from: nope, to: req, direction: up}\n";
    model(&dir, "id: demo/c\n", &format!("{uses}{fault}"));
    assert_eq!(c.call("tyr_list", json!({}))["isError"], true);
    let r = c.call(
        "tyr_edit_model",
        json!({"replace": "from: nope", "with": "from: req"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(c.call("tyr_list", json!({}))["isError"], false);

    let write = json!({"project": "demo/sub", "item": "22222222", "title": "Written"});
    model(&sub, "", "");
    let r = c.call("tyr_set", write.clone());
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        !std::fs::read_to_string(sub.join("i.md"))
            .unwrap()
            .contains("Written")
    );
    let id =
        json!({"project": "demo/sub", "replace": "items:\n", "with": "id: demo/sub\nitems:\n"});
    let r = c.call("tyr_edit_model", id);
    assert_eq!(r["isError"], false, "{r}");
    let r = c.call("tyr_set", write);
    assert_eq!(r["isError"], false, "{r}");
}

/// <tyr-item id="1f360f2a-dd19-4e0c-a8c8-98885c28dd47" type="integrationtest">
/// Over MCP, `tyr_review` refuses to mark links it does not name, writing nothing: for `.`, a
/// directory, a document's path, a glob, a query, several items without `to`, all of them named,
/// and whatever the call says of who asks, here and in an external project; the refusal gives the
/// calls that work. It lists the same, and marks the links of one item and those of several to one
/// target.
/// <tyr-link type="verifies" target="ecd4e88d-d75b-4c9f-9c8d-1d9113e653cc"></tyr-link>
/// </tyr-item>
#[test]
fn an_assistant_reviews_only_links_it_names() {
    let d = tempfile::tempdir().unwrap();
    let home = common::waiting_links(d.path());
    let mut c = Client::start_with(&home, &["--write-externals"]);
    common::reviews_only_named_links(d.path(), |name, args| c.call(name, args));
}

/// <tyr-item id="10a29cea-814e-4b7f-b203-95c53580b871" type="integrationtest">
/// The text that `tyr_events` and `tyr_report` answer names no tester, neither of a run nor of a
/// result, and says how many more fields the file has; the data beside it keeps them.
/// <tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"></tyr-link>
/// </tyr-item>
#[test]
fn no_tester_in_the_text_over_mcp() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/events-fields-beside");
    common::copy_dir(&case, p);
    let mut c = Client::start(p, true);
    for (tool, args) in [
        ("tyr_events", json!({"paths": ["run.log"]})),
        ("tyr_events", json!({"paths": ["run.log"], "summary": true})),
        ("tyr_report", json!({"events": ["run.log"]})),
        ("tyr_info", json!({"events": ["run.log"]})),
    ] {
        let r = c.call(tool, args.clone());
        assert_ne!(r["isError"], true, "{tool}: {r}");
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("Example"), "{tool} {args}: {text}");
        if tool != "tyr_info" {
            let data = r["structuredContent"].to_string();
            assert!(data.contains("Maria Example"), "{tool} {args}: {data}");
            // The list of sources, which a summary counts.
            let listed = args["summary"] != true;
            assert_eq!(text.contains("3 fields in the file"), listed, "{text}");
        }
    }
}
