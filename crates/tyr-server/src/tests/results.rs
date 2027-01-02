//! The results of a run in the web UI: what a browser gets, for which project, and when it is
//! told to ask again.

use super::*;
use serde_json::Value;
use std::time::{Duration, SystemTime};
use tyr_core::api::events::results::{
    self as core, FILES_CHANGED, Kept, LOOKING, NONE_NAMED_WEB, PROJECT_CHANGED, PROJECT_UNREAD,
    ResultsArgs, Shown,
};
use tyr_core::api::how_far::{HowFar, Kind, Page};
use tyr_core::api::info::{self, InfoArgs};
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
pub(super) fn git(dir: &Path, args: &[&str]) -> String {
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
    named_as(&ws, args)
}

fn named_as(ws: &Workspace, args: ResultsArgs) -> crate::results::Named {
    crate::results::Named {
        places: core::places(ws, &args),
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
        Served::with(root, (!paths.is_empty()).then(|| named(root, paths))).await
    }

    async fn with(root: &Path, results: Option<crate::results::Named>) -> Served {
        let mut opts = Options::new(root.to_path_buf());
        opts.results = results;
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
        self.post_to("results", project, body, more).await
    }

    async fn post_to(&self, op: &str, project: &str, body: &str, more: &[(&str, &str)]) -> Answer {
        let (port, bearer) = (self.port, self.bearer.clone());
        let path = format!("/api/v1/projects/{project}/ops/{op}");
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
        self.get(project, serde_json::json!({})).await
    }

    /// What it reads for the question `ask`.
    async fn get(&self, project: &str, ask: Value) -> Shown {
        let a = self.post(project, &ask.to_string(), &[]).await;
        assert_eq!(a.status, 200, "{}", a.body);
        let v: Value = serde_json::from_str(&a.body).unwrap();
        Shown::read(&v["result"]).unwrap_or_else(|| panic!("{v}"))
    }
}

impl Served {
    /// The first page of `project` for the question `ask`.
    async fn page(&self, project: &str, ask: Value) -> Page {
        let a = self
            .post_to("how_far", project, &ask.to_string(), &[])
            .await;
        assert_eq!(a.status, 200, "{}", a.body);
        let v: Value = serde_json::from_str(&a.body).unwrap();
        Page::read(&v["result"]).unwrap_or_else(|| panic!("{v}"))
    }

    /// The same once the windows were told that the run was judged.
    async fn page_after(&self, rx: &mut Events, ask: Value) -> Page {
        for _ in 0..3000 {
            if let Ok(Event::Results { .. }) = rx.try_recv() {
                let page = self.page("_", ask.clone()).await;
                if page.at > 0 && !tested(&page)[0].contains("out of date") {
                    return page;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the windows were not told");
    }
}

type Events = tokio::sync::broadcast::Receiver<Event>;

/// The rows of a page's Tested line.
fn tested(p: &Page) -> Vec<String> {
    let lines = p.lines.lines.iter().filter(|l| l.kind == Kind::Tested);
    lines
        .flat_map(|l| l.rows.iter().map(|r| r.text()))
        .collect()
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
        if let Event::Results { stale, windows, .. } = e {
            assert_eq!(windows, [0; 0], "told to windows that named none");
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
/// A request takes the arguments it has and no others: no path outside its line of files. It is refused from a page of another origin, or without a session. Results are those of the project the
/// files were named for: asked for another one, or where none were named, the answer holds no
/// row and no verdict and says why.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_gets_no_other_projects_results() {
    let (d, root) = example();
    std::fs::write(d.path().join("secret.txt"), "not for a browser").unwrap();
    let s = Served::new(&root, &[RUN]).await;
    for body in [
        r#"{"paths":["../secret.txt"]}"#,
        r#"{"events":["test-results/hil.xml"]}"#,
        r#"{"head":["HEAD"]}"#,
        r#"{"base":"HEAD"}"#,
        r#"{"files":["../secret.txt"]}"#,
        r#"["../secret.txt"]"#,
        r#""../secret.txt""#,
    ] {
        let a = s.post("_", body, &[]).await;
        assert_eq!(a.status, 400, "{body}: {}", a.body);
        assert!(!a.body.contains("not for a browser"), "{}", a.body);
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
    let name = &s.hub.home().name();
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
    let run = s.hub.runs.all().remove(0);
    // Stopped once it judges, as the hub stops a read nobody waits for.
    let waiting = tyr_core::stop::Waiting::default();
    let flag = waiting.flag();
    let waiting = std::sync::Mutex::new(Some(waiting));
    let (home, hub) = (s.hub.home(), s.hub.clone());
    let cut_off = blocking(move || {
        tyr_core::stop::with(&flag, || {
            let (ws, _) = home.workspace().unwrap();
            let (long, args) = (ws.clone(), serde_json::json!({"query": "title == \"\""}));
            run.answer(&Default::default(), ws, false, |stale| {
                hub.emit(hub.runs.event(&run, &home, stale).unwrap());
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

/// <tyr-item id="b618310f-0b12-4b95-8fd2-4250c4002533" type="unittest">
/// Every item of the brake example, asked for by itself, has the status `tyr events` gives it for
/// the same files, or an answer that says that the run says nothing of it, and nothing of the
/// rest of the run comes with it.
/// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn an_item_has_the_status_of_the_whole_run() {
    let (_d, root) = example();
    let s = Served::new(&root, &["test-results/*"]).await;
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let args = tyr_core::api::events::EventsArgs {
        paths: vec!["test-results/*".into()],
        strict: true,
        ..Default::default()
    };
    let run = tyr_core::api::events::run(&ws, &args).unwrap();
    let (mut judged, mut silent) = (0, 0);
    for item in &ws.project().items {
        let got = s.get("_", serde_json::json!({"item": item.id})).await;
        assert!(got.at > 0 && got.stale.is_none() && got.none.is_none());
        let own = |level: u8| -> Vec<&str> {
            let rows = got.results.rows.iter().filter(|r| r.level == level);
            let rows = rows.filter(|r| r.id == item.id && r.name.is_empty());
            rows.map(|r| r.word.as_str()).collect()
        };
        let through = run.types.iter().flat_map(|t| &t.through);
        let status = through
            .flat_map(|x| &x.items)
            .filter(|i| i.item.id == item.id);
        let status: Vec<&str> = status.map(|i| i.status.word()).collect();
        assert_eq!(own(1), status, "{}", item.title);
        let targets = run.types.iter().flat_map(|t| &t.targets);
        let outcome = targets.filter(|t| t.item.id == item.id);
        let outcome: Vec<&str> = outcome.filter_map(|t| Some(t.outcome?.word())).collect();
        assert_eq!(own(2), outcome, "{}", item.title);
        judged += status.len() + outcome.len();
        silent += usize::from(got.results.rows[0].text == core::NOTHING_OF_IT);
    }
    assert!(judged > 4 && silent > 0, "{judged} {silent}");
}

/// The windows the next event on the results is for.
fn told_windows(rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Option<Vec<u64>> {
    while let Ok(e) = rx.try_recv() {
        if let Event::Results { windows, .. } = e {
            return Some(windows);
        }
    }
    None
}

/// <tyr-item id="33c8f9b4-4e3a-4a1d-a2b5-fe710579d4ca" type="unittest">
/// Windows that name files of their own get the results of those, each its own, and one that
/// names none those of the start. A change is told to the windows that named the file and to no
/// other. The files of a window are forgotten when it names others, empties its line or is gone,
/// but not while another window shows them; an older question that comes late does not bring them
/// back, and nothing is kept for a window that is not open.
/// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_window_gets_its_own_files() {
    let (_d, root) = example();
    let hil = root.join("test-results/hil.xml");
    for file in [&hil, &root.join(RUN)] {
        write_settled(file, &std::fs::read_to_string(file).unwrap());
    }
    let named = "'my run.log'";
    let mine = root.join("my run.log");
    let text = std::fs::read_to_string(root.join(RUN)).unwrap();
    write_settled(
        &mine,
        &text.replace("status=\"failed\"", "status=\"passed\""),
    );
    let s = Served::new(&root, &["test-results/hil.xml"]).await;
    let ask = |w: u64, turn: u64, files: &str| serde_json::json!({"window": w, "turn": turn, "files": files});
    let files = |s: &Shown| -> Vec<String> {
        let rows = s.results.rows.iter().filter(|r| r.level == 1);
        let read = rows.filter(|r| r.text.contains(" in ") && !r.file.is_empty());
        read.map(|r| r.file.clone()).collect()
    };
    for _ in 0..3 {
        s.hub.window(true);
    }
    let [one, two, none] = [(); 3].map(|()| s.hub.runs.window());
    let first = s.get("_", ask(one, 1, named)).await;
    let second = s.get("_", ask(two, 1, RUN)).await;
    let third = s.get("_", ask(none, 0, "")).await;
    assert_eq!(files(&first), ["my run.log"]);
    assert_eq!(files(&second), [RUN]);
    assert_eq!(files(&third), ["test-results/hil.xml"]);
    assert_eq!(word(&first, FAILED)[0], "pass");
    assert_eq!(word(&second, FAILED)[0], "fail");
    let item = serde_json::json!({"window": one, "turn": 1, "files": named, "item": FAILED});
    assert_eq!(word(&s.get("_", item).await, FAILED), ["pass"]);
    assert_eq!(s.hub.runs.all().len(), 3);

    let mut rx = s.hub.subscribe(&Principal::local());
    write_settled(&mine, &text);
    age(&mine, 500);
    s.hub.look_at_results(true);
    let windows = loop {
        if let Some(w) = told_windows(&mut rx) {
            break w;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        s.hub.look_at_results(true);
    };
    assert_eq!(windows, [one]);
    assert_eq!(told_windows(&mut rx), None);
    assert_eq!(
        word(&s.get("_", ask(one, 1, named)).await, FAILED)[0],
        "fail"
    );

    // The other window shows the same files too, and then alone.
    s.get("_", ask(two, 2, named)).await;
    assert_eq!(s.hub.runs.all().len(), 2);
    s.hub.runs.gone(one);
    assert_eq!(s.hub.runs.all().len(), 2);
    // An answer, but nothing kept: the window names others since, or is gone.
    let late = s.get("_", ask(two, 1, RUN)).await;
    assert_eq!(files(&late), [RUN]);
    let all = s.hub.runs.all();
    assert!(
        all.iter().any(|r| r.named.args.paths == ["my run.log"]),
        "the older question took the place of the newer"
    );
    s.get("_", ask(one, 5, RUN)).await;
    assert_eq!(s.hub.runs.all().len(), 2);
    s.get("_", ask(two, 3, "  ")).await;
    assert_eq!(s.hub.runs.all().len(), 1);
}

/// <tyr-item id="5f55d909-6382-4f4d-b044-838e70797fd1" type="unittest">
/// A line of files that is tried is refused with why, whether it can't be read as a line, finds no
/// file or names a directory, and the files the window showed are kept for it and looked at on;
/// one that is good is kept from then on. A fifth list of files is refused, saying why; a window
/// may still name the files that another one shows, others in place of its own, and others once a
/// window is gone. While the project cannot be read no line is taken: whether its files can be
/// judged is not known.
/// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_line_changes_nothing() {
    let (_d, root) = example();
    for n in 0..5 {
        write_settled(&root.join(format!("{n}.log")), "nothing\n");
    }
    let s = Served::new(&root, &[]).await;
    let w = s.hub.runs.window();
    let ask = |w: u64, files: &str, tries: bool| serde_json::json!({"window": w, "turn": 1, "files": files, "try": tries});
    let named = || -> Vec<String> {
        let all = s.hub.runs.all();
        all.iter()
            .map(|r| core::line(&r.named.args.paths))
            .collect()
    };
    s.get("_", ask(w, "0.log", false)).await;
    for (line, why) in [
        ("'0.log", "the quote ' is not closed"),
        ("gone.log", "no such file: gone.log"),
        ("*.none", "no file matches '*.none'"),
        ("test-results", "test-results is a directory"),
    ] {
        let got = s.get("_", ask(w, line, true)).await;
        let said = got.results.refused.unwrap();
        assert!(said.starts_with(why), "{said}");
        assert_eq!(named(), ["0.log"], "{line}");
    }
    assert_eq!(
        s.get("_", ask(w, "1.log", true)).await.results.refused,
        None
    );
    assert_eq!(named(), ["0.log", "1.log"]);
    s.get(
        "_",
        serde_json::json!({"window": w, "turn": 2, "files": "1.log"}),
    )
    .await;
    assert_eq!(named(), ["1.log"]);

    let more = [(); 4].map(|()| s.hub.runs.window());
    for (w, file) in more.iter().zip(["2.log", "3.log", "4.log"]) {
        s.get("_", ask(*w, file, false)).await;
    }
    for tries in [true, false] {
        let full = s.get("_", ask(more[3], "0.log", tries)).await;
        assert!(
            full.results
                .refused
                .unwrap()
                .contains("the most there can be")
        );
        assert_eq!(named().len(), 4);
    }
    // One of the four may show others in place of its own, and a refusal costs it nothing.
    let gone = s.get("_", ask(more[2], "gone.log", true)).await;
    assert!(gone.results.refused.is_some() && named().contains(&"4.log".to_string()));
    let other = s.get("_", ask(more[2], "0.log", true)).await;
    assert_eq!(other.results.refused, None);
    s.get("_", ask(more[2], "4.log", false)).await;
    assert_eq!(named().len(), 4);
    let same = s.get("_", ask(more[3], "4.log", false)).await;
    assert_eq!((same.results.refused, named().len()), (None, 4));
    s.hub.runs.gone(more[0]);
    let now = s.get("_", ask(more[3], "0.log", false)).await;
    assert_eq!((now.results.refused, named().len()), (None, 4));

    let model = root.join("tyr-model.yaml");
    std::fs::write(&model, "items: [").unwrap();
    s.hub.rescan(Source::Disk).await;
    let was = named();
    let line = ask(more[2], "'none here.log'", true);
    let unread = s.get("_", line).await.results.refused;
    assert_eq!((unread.as_deref(), named()), (Some(PROJECT_UNREAD), was));
}

/// The brake example in git: tagged v1 where its run was made, and since then the requirement of
/// a test that passed changed. The commit of v1.
fn changed_since_v1(dir: &Path, root: &Path) -> String {
    let git = |args: &[&str]| git(dir, args);
    let model = root.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("vcs: git\n{text}")).unwrap();
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    git(&["tag", "v1"]);
    let commit = git(&["rev-parse", "HEAD"]);
    let log = root.join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text.replace("3f9a1c2e", &commit));
    let src = root.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&src).unwrap();
    let at = text.find(CHANGED).unwrap();
    let line = at + text[at..].find("while the brakes").unwrap();
    std::fs::write(&src, format!("{}always, {}", &text[..line], &text[line..])).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "two"]);
    commit
}

/// <tyr-item id="bb073048-fe97-4e22-9550-2c0d782e55ca" type="unittest">
/// The same files are judged at the version a window named and, in another window, by the project
/// as it is now: each gets its own verdict, of the whole run, of one item and on the first page,
/// each saying the version where there is one. The answer of now names the commit the run was made
/// on, that at this commit none, and nor does one of files made on several. Files and version are judged once for the windows that name both.
/// Those of the start are shown at its version, and with an empty one by the project as it is now.
/// When the tag moves, the windows are told, and get what holds at it now.
/// <tyr-link type="verifies" target="ca6c8fd3-2164-4dfd-8c69-266f73219473"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn results_are_of_the_version_named() {
    let (d, root) = example();
    let commit = changed_since_v1(d.path(), &root);
    let s = Served::new(&root, &[RUN]).await;
    for _ in 0..3 {
        s.hub.window(true);
    }
    let [then, now, too] = [(); 3].map(|()| s.hub.runs.window());
    let ask =
        |w: u64, head: &str| serde_json::json!({"window": w, "turn": 1, "files": "", "head": head});
    let own = |s: &Shown| -> Vec<String> {
        let rows = s
            .results
            .rows
            .iter()
            .filter(|r| r.level == 1 && r.id == CHANGED);
        rows.map(|r| r.word.clone()).collect()
    };
    // The group a requirement stands in.
    let group = |s: &Shown| {
        let k = (s.results.rows.iter()).position(|r| r.level == 1 && r.id == CHANGED);
        let above = &s.results.rows[..k.unwrap()];
        above.iter().rfind(|r| r.level == 0).unwrap().word.clone()
    };
    let old = s.get("_", ask(then, "v1")).await;
    let new = s.get("_", ask(now, "")).await;
    assert_eq!(
        (group(&old), group(&new)),
        ("pass".into(), "outdated pass".into())
    );
    assert_eq!(old.results.version.as_deref(), Some("v1"));
    assert!(
        old.results.against.starts_with("at v1 ("),
        "{}",
        old.results.against
    );
    assert!(
        old.results
            .command
            .or_why()
            .ends_with(" --head v1 --strict"),
        "{}",
        old.results.command.or_why()
    );
    assert_eq!((&new.results.version, &old.results.made_on), (&None, &None));
    assert_eq!(new.results.made_on.as_deref(), Some(&commit[..12]));
    // Beside a file of the last commit it is not the whole run that was made there.
    let head = git(d.path(), &["rev-parse", "HEAD"]);
    let text = std::fs::read_to_string(root.join(RUN)).unwrap();
    write_settled(&root.join("now.log"), &text.replace(&commit, &head));
    let both = serde_json::json!({"files": format!("{RUN} now.log")});
    let both = s.get("_", both).await.results;
    assert!(both.alert.unwrap().contains("1 of 2 sources"));
    assert_eq!(both.made_on, None);
    // As the core judges it there.
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let mut args = ResultsArgs {
        paths: vec![RUN.into()],
        head: Some("v1".into()),
    };
    let mut want = core::results(&ws, &args, &Kept::default());
    want.tested = None;
    assert_eq!(old.results, want);
    // Another window at v1: nothing more is judged or looked at.
    s.get("_", ask(too, "v1")).await;
    let heads = || -> Vec<Option<String>> {
        (s.hub.runs.all().iter())
            .map(|r| r.named.args.head.clone())
            .collect()
    };
    assert_eq!(heads(), [None, Some("v1".into()), None]);

    // One item, and the first page.
    let mut rx = s.hub.subscribe(&Principal::local());
    for (w, head, word) in [(then, "v1", "pass"), (now, "", "outdated pass")] {
        let mut item = ask(w, head);
        item["item"] = CHANGED.into();
        let got = s.get("_", item).await;
        assert_eq!(own(&got), [word]);
        assert_eq!(
            got.results.version.as_deref(),
            Some(head).filter(|h| !h.is_empty())
        );
        let page = s.page("_", ask(w, head)).await;
        let page = match page.at {
            0 => s.page_after(&mut rx, ask(w, head)).await,
            _ => page,
        };
        let said = tested(&page)
            .iter()
            .any(|r| r.starts_with("judged at v1 ("));
        assert_eq!(said, w == then, "{:?}", tested(&page));
    }

    // The tag is of the last commit now.
    while told_windows(&mut rx).is_some() {}
    git(d.path(), &["tag", "-f", "v1"]);
    s.hub.look_at_results(true);
    let windows = loop {
        if let Some(w) = told_windows(&mut rx) {
            break w;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        s.hub.look_at_results(true);
    };
    assert_eq!(windows, [then, too]);
    let moved = s.get("_", ask(then, "v1")).await;
    assert_eq!(group(&moved), "outdated pass");

    // Named for the start.
    args.head = Some(commit.clone());
    let s = Served::with(&root, Some(named_as(&ws, args))).await;
    let start = s.ask("_").await;
    assert_eq!(start.results.version, Some(commit));
    assert_eq!(group(&start), "pass");
    let w = s.hub.runs.window();
    let now = s.get("_", ask(w, "")).await;
    assert_eq!(
        (now.results.version.as_deref(), group(&now)),
        (None, "outdated pass".into())
    );
}

/// <tyr-item id="cdbd7a96-9583-48d7-ab9d-0fb7edade4b0" type="unittest">
/// A version that is tried is refused, saying why, where there is none of the name, where it
/// starts as an option of git or names a file, and in a project without version control; the
/// files shown stay as they are, and git is asked to write nothing. No results stand for a
/// version that is gone.
/// <tyr-link type="verifies" target="ca6c8fd3-2164-4dfd-8c69-266f73219473"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_version_there_is_not_is_refused() {
    let (d, root) = example();
    changed_since_v1(d.path(), &root);
    let s = Served::new(&root, &[RUN]).await;
    let w = s.hub.runs.window();
    let ask = |head: &str, tries: bool| serde_json::json!({"window": w, "turn": 1, "files": "", "head": head, "try": tries});
    s.get("_", ask("v1", false)).await;
    let written = root.join("written");
    let output = format!("--output={}", written.display());
    for bad in [
        "none",
        output.as_str(),
        "-p",
        "--all",
        "HEAD:tyr-model.yaml",
        "v1 --all",
    ] {
        for tries in [true, false] {
            let got = s.get("_", ask(bad, tries)).await.results;
            let said = got.refused.unwrap_or_default();
            assert!(
                said.contains("revision") && said.contains(bad),
                "{bad}: {said}"
            );
            assert!(got.rows.is_empty() && got.verdict.is_empty());
            if tries {
                let heads: Vec<_> = (s.hub.runs.all().iter())
                    .map(|r| r.named.args.head.clone())
                    .collect();
                assert_eq!(heads, [None, Some("v1".to_string())], "{bad}");
            }
        }
        s.get("_", ask("v1", false)).await;
    }
    assert!(!written.exists());
    git(d.path(), &["tag", "-d", "v1"]);
    s.hub.look_at_results(true);
    let gone = s.get("_", ask("v1", false)).await.results;
    assert!(gone.refused.is_some() && gone.rows.is_empty(), "{gone:?}");

    let (_d, root) = example();
    let s = Served::new(&root, &[RUN]).await;
    let got = s.get("_", ask("HEAD", true)).await.results;
    assert!(got.refused.unwrap().contains("version control"));
}

/// <tyr-item id="fa83ac44-7475-4980-a3b1-962301d3ca79" type="unittest">
/// A window learns its number as its event stream opens, and names files by it; once the stream is
/// closed they are forgotten.
/// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_windows_files_are_forgotten() {
    let (_d, root) = example();
    let s = Served::new(&root, &[]).await;
    let (port, bearer) = (s.port, s.bearer.clone());
    let (stream, window) = blocking(move || {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = format!(
            "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {bearer}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();
        let (mut got, mut some) = (Vec::new(), [0u8; 4096]);
        loop {
            let n = s.read(&mut some).unwrap();
            assert!(n > 0, "closed: {}", String::from_utf8_lossy(&got));
            got.extend(&some[..n]);
            let text = String::from_utf8_lossy(&got).into_owned();
            let after = text.split_once("\"window\":").map(|(_, t)| t);
            let end = |t: &str| t.find(|c: char| !c.is_ascii_digit());
            if let Some((t, end)) = after.and_then(|t| Some((t, end(t)?))) {
                break (s, t[..end].parse::<u64>().unwrap());
            }
        }
    })
    .await;
    assert!(window > 0);
    let ask = serde_json::json!({"window": window, "turn": 1, "files": RUN});
    assert_eq!(s.get("_", ask).await.none, None);
    assert_eq!(s.hub.runs.all().len(), 1);
    drop(stream);
    for _ in 0..500 {
        if s.hub.runs.all().is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the files of a closed window are kept");
}

/// The lines of `h` but what a run says.
fn but_tested(h: &HowFar) -> Vec<(Kind, Vec<String>)> {
    let lines = h.lines.iter().filter(|l| l.kind != Kind::Tested);
    lines
        .map(|l| (l.kind, l.rows.iter().map(|r| r.text()).collect()))
        .collect()
}

/// <tyr-item id="b4636693-0a16-4000-8424-cb9d9f328573" type="unittest">
/// The first page has the lines and numbers of `tyr info` for the same project, for each project
/// served, and what `tyr info --events` counts of the files named at the start, with when they
/// were judged. Another project than the one files are named for has no line of a run, nor has
/// any where none are named; nothing of the run but that line reaches the browser.
/// <tyr-link type="verifies" target="afbdabbf-57bc-4d50-a06e-cfd9671693ff"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_first_page_says_what_info_does() {
    let (_d, root) = example();
    let log = root.join(RUN);
    write_settled(&log, &std::fs::read_to_string(&log).unwrap());
    let s = Served::new(&root, &[RUN]).await;
    let mut rx = s.hub.subscribe(&Principal::local());
    let info = |root: &Path, events: &[&str]| {
        let ws = Workspace::open(root, Access::ReadOnly).unwrap();
        let args = InfoArgs {
            events: events.iter().map(|e| e.to_string()).collect(),
            ..Default::default()
        };
        info::run(&ws, &args).unwrap()
    };
    let first = s.page("_", Value::Null).await;
    let want = info(&root, &[RUN]);
    assert_eq!(but_tested(&first.lines), but_tested(&want.how_far));
    assert!(first.lines.lines.len() >= 4, "{first:?}");
    for field in [
        "items",
        "links",
        "items_by_type",
        "documents",
        "check",
        "coverage",
    ] {
        let want = serde_json::to_value(&want).unwrap();
        assert_eq!(first.info[field], want[field], "{field}");
    }
    assert_eq!(first.info.get("tested"), None);
    let judged = s.page_after(&mut rx, Value::Null).await;
    let line = |l: &&tyr_core::api::how_far::Line| l.kind == Kind::Tested;
    let want: Vec<String> = (want.how_far.lines.iter().find(line).unwrap().rows.iter())
        .map(|r| r.text())
        .collect();
    let got = tested(&judged);
    assert_eq!(got[..got.len() - 1], want);
    assert!(
        got.last().unwrap().ends_with(core::NOT_THE_EVIDENCE),
        "{got:?}"
    );
    assert!(want.iter().any(|r| r.contains(" fail")), "{want:?}");

    let other = s.page("tyr%2Fbrake-customer-reqs", Value::Null).await;
    let there = info(&root.parent().unwrap().join("brake-customer-reqs"), &[]);
    assert_eq!(but_tested(&other.lines), but_tested(&there.how_far));
    assert_eq!((tested(&other).len(), other.at), (0, 0));
    let s = Served::new(&root, &[]).await;
    assert!(tested(&s.page("_", Value::Null).await).is_empty());
    for body in [
        r#"{"paths": ["a.log"]}"#,
        r#"{"item": "x"}"#,
        "[1, 2, 3, 4]",
    ] {
        let a = s.post_to("how_far", "_", body, &[]).await;
        assert_eq!(a.status, 400, "{body}: {}", a.body);
    }
}

/// <tyr-item id="dbe15803-8449-449d-9ebe-9cf6016b8451" type="unittest">
/// The first page waits for no judgement: while one goes on it has every other line, and says
/// `judging…` before the first, and after that the older numbers with why they may be out of
/// date; the windows are told once it is done. It never has an older run's numbers without
/// their doubt: not after a result file changed, was removed or is written still, after a change
/// of the project, nor while that can't be read.
/// <tyr-link type="verifies" target="afbdabbf-57bc-4d50-a06e-cfd9671693ff"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_first_page_waits_for_no_judgement() {
    let (_d, root) = example();
    let log = root.join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text);
    let s = Served::new(&root, &[RUN]).await;
    s.hub.window(true);
    let mut rx = s.hub.subscribe(&Principal::local());
    let run = s.hub.runs.all().remove(0);
    let judges = run.turn.clone().lock_owned().await;
    let first = s.page("_", Value::Null).await;
    assert_eq!(
        (tested(&first), first.at),
        (vec!["judging…".to_string()], 0)
    );
    assert!(first.lines.lines.len() >= 4, "{first:?}");
    drop(judges);
    let judged = s.page_after(&mut rx, Value::Null).await;
    let mut numbers = tested(&judged);
    assert!(
        numbers.iter().all(|r| !r.contains("out of date")),
        "{numbers:?}"
    );
    // Judged once: asked again, nothing goes on and nobody is told.
    s.page("_", Value::Null).await;
    drop(run.turn.clone().lock_owned().await);
    while rx.try_recv().is_ok() {}
    s.page("_", Value::Null).await;
    drop(run.turn.clone().lock_owned().await);
    assert_eq!(told(&mut rx), None);

    // The older numbers, after the doubt.
    let doubted = |p: &Page, why: &str, numbers: &[String]| {
        let rows = tested(p);
        assert_eq!(rows[0], format!("may be out of date: {why}"));
        assert_eq!(rows[1..rows.len() - 1], numbers[..numbers.len() - 1]);
    };
    let passes = text.replace("status=\"failed\"", "status=\"passed\"");
    write_settled(&log, &passes);
    age(&log, 500);
    let judges = run.turn.clone().lock_owned().await;
    // Nobody looked at the files yet: who judges now may find others.
    doubted(&s.page("_", Value::Null).await, LOOKING, &numbers);
    drop(judges);
    let now = tested(&s.page_after(&mut rx, Value::Null).await);
    assert!(now.iter().all(|r| !r.contains(" fail")), "{now:?}");
    write_settled(&log, &text);
    age(&log, 400);
    assert_eq!(tested(&s.page_after(&mut rx, Value::Null).await), numbers);

    let src = root.join("requirements/system/brake.md");
    let was = std::fs::read_to_string(&src).unwrap();
    std::fs::write(
        &src,
        was.replace("while the brakes", "always while the brakes"),
    )
    .unwrap();
    s.hub.rescan(Source::Disk).await;
    let judges = run.turn.clone().lock_owned().await;
    doubted(&s.page("_", Value::Null).await, PROJECT_CHANGED, &numbers);
    drop(judges);
    numbers = tested(&s.page_after(&mut rx, Value::Null).await);
    assert!(numbers[0].contains("outdated pass"), "{numbers:?}");

    write_on(&log, &passes);
    doubted(&s.page("_", Value::Null).await, FILES_CHANGED, &numbers);
    write_settled(&log, &text);
    age(&log, 400);
    let model = root.join("tyr-model.yaml");
    let good = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, "items: [").unwrap();
    s.hub.rescan(Source::Disk).await;
    doubted(&s.page("_", Value::Null).await, PROJECT_UNREAD, &numbers);
    std::fs::write(&model, good).unwrap();
    s.hub.rescan(Source::Disk).await;

    while rx.try_recv().is_ok() {}
    std::fs::remove_file(&log).unwrap();
    s.page("_", Value::Null).await;
    let gone = tested(&s.page_after(&mut rx, Value::Null).await);
    assert_eq!(gone.len(), 1, "a number beside the refusal: {gone:?}");
}

/// <tyr-item id="845fd48c-48ce-424c-955c-3dca7960ac14" type="unittest">
/// The line of a run is of the files the asking window named: each window has its own, one that
/// named none has those of the start, and a line of files that can't be read is refused with
/// why and no number. For a window that is not open yet nothing is judged.
/// <tyr-link type="verifies" target="afbdabbf-57bc-4d50-a06e-cfd9671693ff"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_first_page_is_of_the_windows_files() {
    let (_d, root) = example();
    let (log, mine) = (root.join(RUN), root.join("mine.log"));
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text);
    write_settled(
        &mine,
        &text.replace("status=\"failed\"", "status=\"passed\""),
    );
    let s = Served::new(&root, &[RUN]).await;
    let [one, two] = [(); 2].map(|()| s.hub.runs.window());
    let ask = |w: u64, files: &str| serde_json::json!({"window": w, "turn": 1, "files": files});
    let mut rx = s.hub.subscribe(&Principal::local());
    let early = s.page("_", ask(0, "mine.log")).await;
    assert_eq!(tested(&early), ["judging…"]);
    assert_eq!(s.hub.runs.all().len(), 1);
    assert_eq!(
        tested(&s.page("_", ask(one, "mine.log")).await),
        ["judging…"]
    );
    assert_eq!(tested(&s.page("_", ask(two, "")).await), ["judging…"]);
    let own = tested(&s.page_after(&mut rx, ask(one, "mine.log")).await);
    let mut rx = s.hub.subscribe(&Principal::local());
    let start = loop {
        let page = s.page("_", ask(two, "")).await;
        if page.at > 0 {
            break tested(&page);
        }
        let _ = tokio::time::timeout(Duration::from_millis(50), rx.recv()).await;
    };
    let fails = |rows: &[String]| rows.iter().any(|r| r.contains(" fail"));
    assert!(!fails(&own) && fails(&start), "{own:?} {start:?}");
    let bad = tested(&s.page("_", ask(one, "'mine.log")).await);
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("quote"), "{bad:?}");
}

/// <tyr-item id="213d71b4-4322-4c7a-bcf4-4e9324e2643a" type="unittest">
/// Windows that ask how far the project is each time they are told of a judgement come to rest,
/// also while a look at the files is slow: two of them that look at a time are no judgement, and
/// one that is judged beside is told of once.
/// <tyr-link type="verifies" target="afbdabbf-57bc-4d50-a06e-cfd9671693ff"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn windows_that_ask_come_to_rest() {
    let (_d, root) = example();
    let log = root.join(RUN);
    write_settled(&log, &std::fs::read_to_string(&log).unwrap());
    let s = Arc::new(Served::new(&root, &[RUN]).await);
    s.hub.window(true);
    *s.hub.runs.all()[0].slow.lock().unwrap() = Duration::from_millis(40);
    let window = |s: Arc<Served>| async move {
        let mut rx = s.hub.subscribe(&Principal::local());
        let (mut asks, mut last) = (0, s.page("_", Value::Null).await);
        // At rest: not told for longer than a look takes.
        while let Ok(Ok(e)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
            if matches!(e, Event::Results { .. }) {
                asks += 1;
                assert!(asks < 30, "asked on and on");
                last = s.page("_", Value::Null).await;
            }
        }
        last
    };
    let windows = [(); 3].map(|()| tokio::spawn(window(s.clone())));
    for w in windows {
        let rows = tested(&w.await.unwrap());
        assert!(
            rows.len() > 2 && !rows[0].contains("out of date"),
            "{rows:?}"
        );
    }
}
