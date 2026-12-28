//! The results of a run in the web UI: what a browser gets, for which project, and when it is
//! told to ask again.

use super::*;
use serde_json::Value;
use std::time::{Duration, SystemTime};
use tyr_core::api::events::results::{
    self as core, FILES_CHANGED, Kept, NONE_NAMED_WEB, PROJECT_UNREAD, ResultsArgs, Shown,
};
use tyr_core::api::wire::Source;
use tyr_core::api::{Access, Workspace};

const RUN: &str = "test-results/run.log";
/// The example's test that failed in its run.
const FAILED: &str = "4a31d54d-6205-4eeb-931e-fb5d033a8e4b";
/// The one that did not run, and its requirement.
const NOT_RUN: &str = "1cb97a70-cc5a-4ccf-91ee-d78f779ec5da";
const NOT_TESTED: &str = "8b8e724f-75cb-4fca-b665-e6c6a4643fa8";
/// The requirement of a test that passed in it.
const CHANGED: &str = "90d90628-8b5a-426d-8caf-9f707e50f4ff";

/// Writes `text` to `path` as if ten minutes ago, so that no look waits for more of it.
fn write_settled(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    age(path, 600);
}

fn age(path: &Path, secs: u64) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(secs))
        .unwrap();
}

/// Writes `text` as a run that is written still, for as long as the test takes: its time never
/// lies long enough back.
fn write_on(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(3600))
        .unwrap();
}

/// What git prints for `args` in `dir`, with no settings of the machine's.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn named(root: &Path, paths: &[&str]) -> crate::results::Named {
    let ws = Workspace::open(root, Access::ReadOnly).unwrap();
    let paths = paths.iter().map(|p| p.to_string()).collect();
    let args = ResultsArgs { paths, head: None };
    crate::results::Named {
        places: core::places(&ws, &args),
        opened: ws.as_opened(),
        args,
    }
}

struct Served {
    port: u16,
    bearer: String,
    hub: Arc<Hub>,
}

impl Served {
    /// The project at `root` with the results of the files `paths`; its own looks and walks are
    /// left to the test.
    async fn new(root: &Path, paths: &[&str]) -> Served {
        let mut opts = Options::new(root.to_path_buf());
        opts.results = (!paths.is_empty()).then(|| named(root, paths));
        let server = Server::bind(opts, None).await.unwrap();
        let s = Served {
            port: server.addr.port(),
            bearer: format!("Bearer {}", server.auth.token),
            hub: server.hub.clone(),
        };
        tokio::spawn(server.run());
        s
    }

    async fn post(&self, project: &str, body: &str, more: &[(&str, &str)]) -> Answer {
        let (port, bearer) = (self.port, self.bearer.clone());
        let path = format!("/api/v1/projects/{project}/ops/results");
        let body = body.to_string();
        let more: Vec<(String, String)> = (more.iter())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        blocking(move || {
            let mut headers = vec![("Content-Type", "application/json")];
            headers.extend(more.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            if more.is_empty() {
                headers.push(("Authorization", bearer.as_str()));
            }
            http(port, "POST", &path, &headers, &body)
        })
        .await
    }

    /// What a browser reads of the results for `project`.
    async fn ask(&self, project: &str) -> Shown {
        let a = self.post(project, "{}", &[]).await;
        assert_eq!(a.status, 200, "{}", a.body);
        let v: Value = serde_json::from_str(&a.body).unwrap();
        Shown::read(&v["result"]).unwrap_or_else(|| panic!("{v}"))
    }
}

/// The word of the row of item `id` itself, not of one below another.
fn word<'a>(s: &'a Shown, id: &str) -> Vec<&'a str> {
    let rows = s.results.rows.iter();
    rows.filter(|r| r.id == id)
        .map(|r| r.word.as_str())
        .collect()
}

/// The next event on the results: why they are out of date.
fn told(rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Option<Option<String>> {
    while let Ok(e) = rx.try_recv() {
        if let Event::Results { stale, .. } = e {
            return Some(stale);
        }
    }
    None
}

/// Looks at the files until the windows are told, as the server does every 2 s: a look of its
/// own may be under way.
async fn look(s: &Served, rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Option<String> {
    for _ in 0..1000 {
        s.hub.look_at_results(true);
        if let Some(why) = told(rx) {
            return why;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the windows were not told");
}

/// <tyr-item id="ca42d09e-d73e-4422-9f04-dfbb6979d89c" type="unittest">
/// A browser gets exactly what the core judges of the files named. A failed test, one that did
/// not run and one that passed before it was changed are no pass, neither they nor the
/// requirements they verify, and each stands among what is open.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_gets_what_the_core_judged() {
    let (d, root) = example();
    let git = |args: &[&str]| git(d.path(), args);
    let model = root.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("vcs: git\n{text}")).unwrap();
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    let commit = git(&["rev-parse", "HEAD"]);
    let log = root.join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    // The first test did not run.
    let ran: String = (text.replace("3f9a1c2e", &commit).lines())
        .filter(|l| !l.contains(NOT_RUN))
        .map(|l| format!("{l}\n"))
        .collect();
    write_settled(&log, &ran);
    // The requirement whose test passed says something else since the run.
    let src = root.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&src).unwrap();
    let at = text.find(CHANGED).unwrap();
    let line = at + text[at..].find("while the brakes").unwrap();
    std::fs::write(&src, format!("{}always, {}", &text[..line], &text[line..])).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "two"]);

    let s = Served::new(&root, &[RUN]).await;
    let got = s.ask("_").await;
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let args = ResultsArgs {
        paths: vec![RUN.into()],
        head: None,
    };
    let mut want = core::results(&ws, &args, &Kept::default());
    // The counts for the first page stay in the server.
    assert!(want.tested.take().is_some());
    assert_eq!(got.results, want);
    assert!(got.at > 0 && got.stale.is_none() && got.none.is_none());
    assert!(want.failed, "{}", want.verdict);
    let of = |id: &str| word(&got, id);
    assert!(
        of(FAILED).iter().all(|w| w.starts_with("fail")),
        "{:?}",
        of(FAILED)
    );
    // The group each stands in; what passed comes last.
    let mut groups: Vec<(&str, &str)> = Vec::new();
    let mut group = "";
    for r in &got.results.rows {
        if r.level == 0 {
            group = &r.word;
        }
        if r.level == 1 {
            groups.push((group, &r.id));
        }
        assert!(group != "pass" || r.level != 2 || r.word == "pass", "{r:?}");
    }
    let of = |id: &str| -> Vec<&str> {
        let here = groups.iter().filter(|(_, i)| *i == id);
        here.map(|(g, _)| *g).collect()
    };
    assert_eq!(of(CHANGED), ["outdated pass"], "{groups:?}");
    assert_eq!(of("53f01fb8-6050-41b0-82f1-4868135b4f67"), ["fail"]);
    assert_eq!(of(NOT_TESTED), ["none"], "{groups:?}");
}

/// <tyr-item id="66737b4c-e159-4012-a5f2-85201f571b85" type="unittest">
/// No request chooses the files: arguments are refused, whatever they name, and so is a request
/// from a page of another origin, or without a session. Results are those of the project the
/// files were named for: asked for another one, or where none were named, the answer holds no
/// row and no verdict and says why.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_names_no_file_and_gets_no_other_projects_results() {
    let (d, root) = example();
    std::fs::write(d.path().join("secret.txt"), "not for a browser").unwrap();
    let s = Served::new(&root, &[RUN]).await;
    for body in [
        r#"{"paths":["../secret.txt"]}"#,
        r#"{"events":["test-results/hil.xml"]}"#,
        r#"{"head":"HEAD"}"#,
        r#"["../secret.txt"]"#,
        r#""../secret.txt""#,
    ] {
        let a = s.post("_", body, &[]).await;
        assert_eq!(a.status, 400, "{body}: {}", a.body);
        assert!(!a.body.contains("not for a browser"), "{}", a.body);
        assert!(a.body.contains("tyr webui --events"), "{}", a.body);
    }
    let foreign = [
        ("Origin", "http://evil.example"),
        ("Authorization", "Bearer x"),
    ];
    let a = s.post("_", "{}", &foreign).await;
    assert!((401..=403).contains(&a.status), "{}: {}", a.status, a.body);
    let a = s.post("_", "{}", &[("Accept", "*/*")]).await;
    assert_eq!(a.status, 401, "{}", a.body);

    assert!(!s.ask("_").await.results.rows.is_empty());
    let other = "tyr%2Fbrake-customer-reqs";
    let there = s.ask(other).await;
    let name = &s.hub.home().name;
    assert_eq!(there.none, Some(core::named_elsewhere(name)), "{there:?}");
    assert_eq!((there.results, there.at), Default::default());

    let s = Served::new(&root, &[]).await;
    let none = s.ask("_").await;
    assert_eq!(none.none.as_deref(), Some(NONE_NAMED_WEB));
    assert_eq!((none.results, none.at), Default::default());
}

/// <tyr-item id="51bad438-1319-4e49-abdf-7407a73f219f" type="unittest">
/// The open windows are told once when a result file changes, not of another file beside it, and
/// not when none is open; the next answer is of the files as they are then. While a run is
/// written, and while the project on disk can't be read, the answer is the older one and says why
/// it is out of date. Files gone leave the refusal alone.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn results_follow_their_files() {
    let (_d, root) = example();
    let log = root.join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text);
    let s = Served::new(&root, &[RUN]).await;
    let first = s.ask("_").await;
    assert_eq!(word(&first, FAILED)[0], "fail");
    // Judged once, and answered again as it was.
    assert_eq!(s.ask("_").await, first);

    let mut rx = s.hub.subscribe(&Principal::local());
    let passes = text.replace("status=\"failed\"", "status=\"passed\"");
    write_settled(&log, &passes);
    age(&log, 500);
    s.hub.look_at_results(true);
    assert_eq!(told(&mut rx), None, "no window is open");
    s.hub.window(true);
    write_settled(&root.join("test-results/other.txt"), "x");
    assert_eq!(look(&s, &mut rx).await.as_deref(), Some(FILES_CHANGED));
    s.hub.look_at_results(true);
    assert_eq!(told(&mut rx), None, "told twice");
    let second = s.ask("_").await;
    assert_eq!(second.stale, None);
    assert!(!word(&second, FAILED).contains(&"fail"), "{second:?}");
    // Another file beside it is not looked at.
    write_settled(&root.join("test-results/other.txt"), "xy");
    s.hub.look_at_results(true);
    assert_eq!(told(&mut rx), None);

    // Written just now: not judged yet, and what is given instead says so.
    write_on(&log, &text);
    let waits = s.ask("_").await;
    assert_eq!(waits.stale.as_deref(), Some(FILES_CHANGED));
    assert_eq!((&waits.results, waits.at), (&second.results, second.at));
    assert_eq!(told(&mut rx), Some(Some(FILES_CHANGED.into())));
    age(&log, 400);
    look(&s, &mut rx).await;
    let third = s.ask("_").await;
    assert_eq!((third.stale, &third.results), (None, &first.results));

    // The project can't be read: nothing is judged by the one before.
    let model = root.join("tyr-model.yaml");
    let good = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, "items: [").unwrap();
    write_settled(&log, &passes);
    age(&log, 300);
    s.hub.rescan(Source::Disk).await;
    let unread = s.ask("_").await;
    assert_eq!(unread.stale.as_deref(), Some(PROJECT_UNREAD));
    assert_eq!(unread.results, first.results);
    std::fs::write(&model, good).unwrap();
    s.hub.rescan(Source::Disk).await;
    let again = s.ask("_").await;
    assert_eq!((again.stale, &again.results), (None, &second.results));

    std::fs::remove_file(&log).unwrap();
    assert_eq!(look(&s, &mut rx).await.as_deref(), Some(FILES_CHANGED));
    let gone = s.ask("_").await.results;
    assert!(gone.refused.is_some(), "{gone:?}");
    assert!(gone.rows.is_empty() && gone.verdict.is_empty(), "{gone:?}");
}

/// <tyr-item id="bd5844f3-179a-48f1-b05d-86ef9a27f7d1" type="unittest">
/// A window that got the older answer while a run was written is told when another one's question
/// had it judged, so that none stays on results that are out of date.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_judgement_reaches_the_other_windows() {
    let (_d, root) = example();
    let log = root.join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text);
    let s = Served::new(&root, &[RUN]).await;
    s.ask("_").await;
    let mut rx = s.hub.subscribe(&Principal::local());
    write_on(
        &log,
        &text.replace("status=\"failed\"", "status=\"passed\""),
    );
    assert!(s.ask("_").await.stale.is_some());
    assert!(told(&mut rx).is_some());
    age(&log, 400);
    assert_eq!(s.ask("_").await.stale, None);
    let why = told(&mut rx).expect("the other window stays on the older one");
    assert_eq!(why.as_deref(), Some(FILES_CHANGED));
    assert_eq!(told(&mut rx), None);
    // Asked again upon it, nothing is judged or told anew.
    s.ask("_").await;
    assert_eq!(told(&mut rx), None);
}

/// <tyr-item id="2b17a2ed-ba86-429e-b35c-5a5e404408db" type="unittest">
/// A judgement that ends unfinished, since who asked is gone, has told the windows before that
/// the files changed; the next question is answered by the files as they are.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_judgement_cut_off_was_told() {
    let (_d, root) = example();
    let log = root.join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text);
    let s = Served::new(&root, &[RUN]).await;
    s.ask("_").await;
    let mut rx = s.hub.subscribe(&Principal::local());
    write_settled(
        &log,
        &text.replace("status=\"failed\"", "status=\"passed\""),
    );
    age(&log, 500);
    let run = s.hub.run.clone().unwrap();
    // Stopped once it judges, as the hub stops a read nobody waits for.
    let waiting = tyr_core::stop::Waiting::default();
    let flag = waiting.flag();
    let waiting = std::sync::Mutex::new(Some(waiting));
    let (home, hub) = (s.hub.home(), s.hub.clone());
    let cut_off = blocking(move || {
        tyr_core::stop::with(&flag, || {
            let (ws, _) = home.workspace().unwrap();
            let (long, args) = (ws.clone(), serde_json::json!({"query": "title == \"\""}));
            run.answer(&home, ws, false, |ev| {
                hub.emit(ev);
                drop(waiting.lock().unwrap().take());
                // A small run may be judged before it looks whether to stop: as a long one does.
                let list = tyr_core::api::ops::find("list").unwrap();
                for _ in 0..100_000 {
                    list.run(&mut long.clone(), args.clone()).unwrap();
                }
            })
        })
    });
    assert!(cut_off.await.is_none(), "it was judged to the end");
    assert_eq!(told(&mut rx), Some(Some(FILES_CHANGED.into())));
    let now = s.ask("_").await;
    assert_eq!(now.stale, None);
    assert!(!word(&now, FAILED).contains(&"fail"), "{now:?}");
}

/// <tyr-item id="fd0f83a2-5329-49fe-b660-54b91841ca8f" type="unittest">
/// A pass of a test in a library of its own repository is out of date once a change of its
/// requirement is committed there, while no file of an item changes and nothing is committed in
/// the project itself: the next answer is judged anew.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_in_a_library_is_seen() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path().canonicalize().unwrap();
    let (main, lib) = (top.join("main"), top.join("lib"));
    std::fs::create_dir_all(main.join("logs")).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    let types = concat!(
        "items:\n",
        "  - {name: req, files: [markdown]}\n",
        "  - {name: test, files: [markdown]}\n",
        "links:\n",
        "  - {name: verifies, from: test, to: req, direction: up}\n",
    );
    let model = format!("id: demo/lib\nvcs: git\n{types}");
    std::fs::write(lib.join("tyr-model.yaml"), model).unwrap();
    let req = "00000001-0000-4000-8000-000000000001";
    let test = "00000002-0000-4000-8000-000000000002";
    let items = [
        &format!("<tyr-item id=\"{req}\" type=\"req\">\n\n## Limit\n"),
        "\nThe pump holds 5 kPa.\n\n</tyr-item>\n",
        &format!("\n<tyr-item id=\"{test}\" type=\"test\">\n\n## Read it\n"),
        &format!("\n<tyr-link type=\"verifies\" target=\"{req}\"/>\n</tyr-item>\n"),
    ]
    .concat();
    std::fs::write(lib.join("lib.md"), &items).unwrap();
    let events = concat!(
        "externals:\n",
        "  - {id: demo/lib, path: ../lib}\n",
        "event_sources:\n",
        "  - name: run\n",
        "    default_event: result\n",
        "    fields:\n",
        "      - {name: commit, type: string, required: true, role: commit}\n",
        "events:\n",
        "  - name: result\n",
        "    sources: [run]\n",
        "    targets: ['demo/lib:test']\n",
        "    fields:\n",
        "      - {name: status, type: string, required: true}\n",
        "    outcome:\n",
        "      field: status\n",
        "      pass: [passed]\n",
        "      fail: [failed]\n",
        "      through: ['demo/lib:verifies']\n",
    );
    let model = format!("id: demo/main\nvcs: git\n{types}{events}");
    std::fs::write(main.join("tyr-model.yaml"), model).unwrap();
    for dir in [&main, &lib] {
        git(dir, &["init", "-q"]);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "one"]);
    }
    let commit = git(&lib, &["rev-parse", "HEAD"]);
    let log = [
        &format!("<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n"),
        &format!("<tyr-event target=\"{test}\" status=\"passed\"/>\n"),
    ]
    .map(String::as_str)
    .concat();
    write_settled(&main.join("logs/run.log"), &log);
    std::fs::write(lib.join("lib.md"), items.replace("5 kPa", "7 kPa")).unwrap();
    let s = Served::new(&main, &["logs/run.log"]).await;
    let before = s.ask("_").await;
    assert_eq!(before.results.refused, None);
    assert!(!before.results.failed, "{before:?}");
    git(&lib, &["add", "-A"]);
    git(&lib, &["commit", "-qm", "two"]);
    let after = s.ask("_").await;
    assert!(after.results.failed, "{after:?}");
    assert_eq!(after.results.rows[0].word, "outdated pass", "{after:?}");
}
