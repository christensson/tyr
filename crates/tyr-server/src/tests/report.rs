//! A report for the browser to save (`save_report`): of the files as they are, and no page.

use super::results::git;
use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use tyr_core::api::wire::SavedReport;

const PATH: &str = "/api/v1/projects/_/ops/save_report";
const DOC: &str = "requirements/system/brake.md";

/// What is answered to `args` for the project `p`.
fn ask(port: u16, token: &str, p: &str, args: Value) -> Result<SavedReport, (u16, Value)> {
    let bearer = format!("Bearer {token}");
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let p = p.replace('/', "%2F");
    let path = format!("/api/v1/projects/{p}/ops/save_report");
    let r = http(port, "POST", &path, &headers, &args.to_string());
    let v: Value = serde_json::from_str(&r.body).unwrap();
    match r.status {
        200 => Ok(serde_json::from_value(v["result"].clone()).unwrap()),
        n => {
            assert!(v["result"].is_null(), "{v}");
            Err((n, v["error"].clone()))
        }
    }
}

fn has_git() -> bool {
    let out = tyr_core::vcs::command_outside_repository("git")
        .arg("--version")
        .output();
    out.is_ok_and(|o| o.status.success())
}

fn change(root: &Path, file: &str, from: &str, to: &str) {
    let file = root.join(file);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(from), "{from}");
    std::fs::write(&file, text.replacen(from, to, 1)).unwrap();
}

/// <tyr-item id="77adcc50-a70b-42ab-a914-5a80350f505a" type="unittest">
/// A report for the browser is JSON that is not stored and not taken for another type, so that no
/// address of the server's is a page with the text of others: asked with GET there is none, without a
/// session, from another origin and without a JSON body it is refused. A project that may only be read has
/// it too.
/// <tyr-link type="verifies" target="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_never_a_page() {
    let (_d, root) = example();
    change(
        &root,
        DOC,
        "### Brake on",
        "### <script>alert(1)</script> on",
    );
    let mut options = Options::new(root);
    options.readonly = true;
    let server = Server::bind(options, None).await.unwrap();
    let (port, auth) = (server.addr.port(), server.auth.clone());
    tokio::spawn(server.run());
    blocking(move || {
        let json = ("Content-Type", "application/json");
        let code = auth.new_code();
        let login = http(port, "GET", &format!("/auth?code={code}"), &[], "");
        let cookie = (login.head.lines())
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .starts_with("set-cookie: ")
                    .then(|| &l[12..])
            })
            .and_then(|c| c.split(';').next())
            .unwrap();
        let cookie = ("Cookie", cookie);
        let own = format!("http://127.0.0.1:{port}");
        let own = ("Origin", own.as_str());
        let r = http(
            port,
            "POST",
            PATH,
            &[cookie, own, json],
            r#"{"form": "html"}"#,
        );
        assert_eq!(r.status, 200, "{}", r.body);
        let head = r.head.to_ascii_lowercase();
        for h in [
            "content-type: application/json",
            "x-content-type-options: nosniff",
            "cache-control: no-store",
        ] {
            assert!(head.contains(h), "{h}: {head}");
        }
        let v: Value = serde_json::from_str(&r.body).unwrap();
        let text = v["result"]["text"].as_str().unwrap();
        assert!(
            text.starts_with("<!DOCTYPE html>") && text.contains("&lt;script&gt;"),
            "the title is text"
        );
        assert!(!text.contains("<script"));
        let bad = http(
            port,
            "POST",
            PATH,
            &[cookie, own, json],
            r#"{"from": "html"}"#,
        );
        assert!(
            bad.status == 400 && bad.head.contains("nosniff"),
            "{}",
            bad.head
        );

        let r = http(port, "GET", PATH, &[cookie, own], "");
        assert!(
            r.status >= 400 && !r.body.contains("DOCTYPE"),
            "{}",
            r.status
        );
        for (status, headers) in [
            (401, vec![own, json]),
            (403, vec![cookie, ("Origin", "http://example.org"), json]),
            (415, vec![cookie, own]),
        ] {
            let r = http(port, "POST", PATH, &headers, "{}");
            assert_eq!(r.status, status, "{}", r.body);
        }
    })
    .await;
}

/// <tyr-item id="b44b9186-4843-432a-90ac-3e62f6a0186f" type="unittest">
/// A report asked for right after a file was rewritten, here or in a project it uses, holds the new
/// text; one right after a commit made outside names that commit and no uncommitted change; of a model
/// that can't be read there is none, and the refusal says why.
/// <tyr-link type="verifies" target="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_of_the_files_as_they_are() {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (d, root) = example();
    let model = std::fs::read_to_string(root.join("tyr-model.yaml")).unwrap();
    std::fs::write(root.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "First"]);
    let (port, token, _, hub) = serve(&root).await;
    let library = (hub.projects().iter())
        .find(|p| !p.home)
        .map(|p| p.id.clone())
        .unwrap();
    blocking(move || {
        let get = |p: &str| ask(port, &token, p, json!({"form": "markdown"}));
        let first = get("_").unwrap();
        assert!(!first.uncommitted, "{}", first.name);
        change(&root, DOC, "### Brake on", "### Brake quickly on");
        let second = get("_").unwrap();
        assert!(second.text.contains("Brake quickly on") && second.uncommitted);
        assert!(second.name.ends_with("-uncommitted.md"), "{}", second.name);
        git(&root, &["commit", "-qam", "Second"]);
        let third = get("_").unwrap();
        assert!(
            !third.uncommitted && third.name != first.name,
            "{}",
            third.name
        );

        let customer = d.path().join("brake-customer-reqs");
        let file = customer.join("requirements").join("customer.md");
        let text = std::fs::read_to_string(&file).unwrap();
        let heading = text
            .lines()
            .find(|l| l.starts_with("### "))
            .unwrap()
            .to_string();
        std::fs::write(&file, text.replacen(&heading, "### Another title", 1)).unwrap();
        assert!(get(&library).unwrap().text.contains("Another title"));

        change(&root, "tyr-model.yaml", "items:", "itemz:");
        let (_, why) = get("_").unwrap_err();
        assert!(why["message"].as_str().unwrap().contains("itemz"), "{why}");
    })
    .await;
}

/// <tyr-item id="0c6b39b7-2ce0-4a6e-8158-360d0708e238" type="unittest">
/// While a report is made another tab reads and writes; the report is then made once more and holds
/// what was written. One whose files change each time it is made is refused as busy, without a text,
/// after the second time.
/// <tyr-link type="verifies" target="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_of_one_state() {
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    blocking(move || {
        let made = Arc::new(AtomicUsize::new(0));
        let (tx, begun) = std::sync::mpsc::channel();
        let (go, goes) = std::sync::mpsc::channel::<()>();
        let goes = std::sync::Mutex::new(goes);
        let n = made.clone();
        // The report is read by now, and is made when the write is done: the first read waits.
        *hub.reading.lock().unwrap() = Some(Arc::new(move || {
            if n.fetch_add(1, SeqCst) == 0 {
                tx.send(()).unwrap();
                goes.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(60))
                    .unwrap();
            }
        }));
        let (t, h) = (token.clone(), hub.clone());
        let report = std::thread::spawn(move || ask(port, &t, "_", json!({})));
        begun.recv_timeout(Duration::from_secs(60)).unwrap();
        let asks = |name: &str, args: &str| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(op_request(port, &token, name, args).as_bytes())
                .unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        };
        asks("list", "{}");
        asks(
            "set",
            r#"{"items": ["SYS-BRK-1"], "title": "Written meanwhile"}"#,
        );
        go.send(()).unwrap();
        assert!(
            report
                .join()
                .unwrap()
                .unwrap()
                .text
                .contains("Written meanwhile")
        );

        let n = made.clone();
        n.store(0, SeqCst);
        let doc = root.join(DOC);
        let text = std::fs::read_to_string(&doc).unwrap();
        // Written once the report is made, and read by the server's own look before the files are
        // compared. Written before the report is read, that look could make it the newest state.
        let looks = h.clone();
        *h.reading.lock().unwrap() = None;
        *h.made.lock().unwrap() = Some(Arc::new(move || {
            let k = n.fetch_add(1, SeqCst);
            std::fs::write(&doc, format!("{text}{}", "\n".repeat(k + 1))).unwrap();
            looks.settle();
        }));
        let (status, why) = (ask(port, &token, "_", json!({})).map(|r| r.says)).unwrap_err();
        assert!(status == 503 && why["kind"] == "busy", "{why}");
        assert!(why["message"].as_str().unwrap().contains("twice"), "{why}");
        assert_eq!(made.load(SeqCst), 2);
    })
    .await;
}

/// <tyr-item id="9e59b634-8ef7-4275-a932-98a01b96ecd7" type="unittest">
/// A commit made once the report had read the history has it made once more, and refused as busy
/// when another follows: of the project itself, and of one it uses whose model names no version
/// control and whose repository is its own.
/// <tyr-link type="verifies" target="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_meanwhile_is_seen() {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (d, root) = example();
    let model = std::fs::read_to_string(root.join("tyr-model.yaml")).unwrap();
    std::fs::write(root.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    let customer = d.path().join("brake-customer-reqs");
    for dir in [&root, &customer] {
        git(dir, &["init", "-q"]);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "First"]);
    }
    let (port, token, _, hub) = serve(&root).await;
    let library = (hub.projects().iter())
        .find(|p| !p.home)
        .map(|p| p.id.clone())
        .unwrap();
    blocking(move || {
        for (p, dir) in [("_", &root), (library.as_str(), &customer)] {
            for (commits, refused) in [(1, false), (2, true)] {
                let (n, at) = (Arc::new(AtomicUsize::new(0)), dir.clone());
                let made = n.clone();
                *hub.made.lock().unwrap() = Some(Arc::new(move || {
                    if n.fetch_add(1, SeqCst) < commits {
                        git(&at, &["commit", "-q", "--allow-empty", "-m", "Meanwhile"]);
                    }
                }));
                let r = ask(port, &token, p, json!({}));
                assert_eq!(made.load(SeqCst), 2, "{p}");
                match r {
                    Err((503, why)) if refused => assert_eq!(why["kind"], "busy"),
                    r => assert!(r.is_ok() && !refused, "{p}, {commits}"),
                }
            }
        }
    })
    .await;
}

/// <tyr-item id="05cdaf77-acdd-4417-a73e-0980ff75febf" type="unittest">
/// What is asked is what is made: a baseline as the files are or of a version, a change since the
/// version given (up to a version with no word of the files' uncommitted changes), or since the last commit for a blank one, strict or not, in either form, each named in the
/// command too. Test results that no one named, or for a project they are not of, and a version that
/// does not exist are refused, never left out.
/// <tyr-link type="verifies" target="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_what_is_asked() {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (_d, root) = example();
    let model = std::fs::read_to_string(root.join("tyr-model.yaml")).unwrap();
    std::fs::write(root.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "First"]);
    git(&root, &["tag", "v1"]);
    change(&root, DOC, "### Brake on", "### Brake quickly on");
    let (port, token, _, hub) = serve(&root).await;
    let library = (hub.projects().iter())
        .find(|p| !p.home)
        .map(|p| p.id.clone())
        .unwrap();
    blocking(move || {
        let asks = |args: Value| ask(port, &token, "_", args);
        for (args, kind, options) in [
            (json!({"form": "markdown"}), "baseline", ""),
            (
                json!({"form": "markdown", "strict": true}),
                "baseline",
                "--strict",
            ),
            (
                json!({"form": "markdown", "head": " v1 "}),
                "baseline",
                "--head v1",
            ),
            (
                json!({"form": "markdown", "base": "v1"}),
                "change",
                "--base v1",
            ),
            (
                json!({"form": "markdown", "base": "v1", "head": "v1"}),
                "change",
                "--base v1 --head v1",
            ),
            (
                json!({"form": "markdown", "base": ""}),
                "change",
                "--base HEAD",
            ),
            (
                json!({"form": "markdown", "run": true, "files": "test-results/run.log"}),
                "baseline",
                "--events test-results/run.log",
            ),
        ] {
            let r = asks(args).unwrap();
            assert!(
                r.text.contains(&format!("\n# tyr report: {kind}\n")),
                "{}",
                r.command.or_why()
            );
            let space = if options.is_empty() { "" } else { " " };
            assert_eq!(
                r.command,
                format!("tyr report{space}{options} --out {}", r.name)
            );
            let new = r.text.contains("quickly");
            assert_eq!(
                new,
                !options.contains("--head v1"),
                "{}",
                r.command.or_why()
            );
            assert_eq!(r.uncommitted, new, "{}", r.command.or_why());
            let says = r.says.unwrap_or_default();
            assert!(says.contains("error") && !says.ends_with('\n'), "{says:?}");
            assert!(r.text.contains(&says), "{}", r.command.or_why());
        }
        for (args, why) in [
            (json!({"run": true}), "no result files named"),
            (json!({"run": true, "files": " "}), "no result files named"),
            (json!({"run": true, "files": "gone/*.xml"}), "gone/*.xml"),
            (
                json!({"run": true, "files": "test-results/run.log", "base": "v1"}),
                "change",
            ),
            (json!({"head": "v9"}), "v9"),
            (json!({"base": "v9"}), "v9"),
        ] {
            let (_, said) = asks(args.clone()).unwrap_err();
            assert!(
                said["message"].as_str().unwrap().contains(why),
                "{args}: {said}"
            );
        }
        let r = ask(port, &token, &library, json!({"form": "markdown"})).unwrap();
        assert!(
            r.command
                .or_why()
                .starts_with(&format!("tyr --project {library} report ")),
            "{}",
            r.command.or_why()
        );
        let run = json!({"run": true, "files": "test-results/run.log"});
        let (_, said) = ask(port, &token, &library, run).unwrap_err();
        assert!(
            said["message"].as_str().unwrap().contains("are named for"),
            "{said}"
        );
    })
    .await;
}
