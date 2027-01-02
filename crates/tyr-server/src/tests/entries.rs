//! What the opened project's model says of another one while the server runs: its mark, its folder
//! and whether it is listed count for the next write, from a browser and an assistant (SW-PROJ-8).

use super::*;
use serde_json::{Value, json};
use std::sync::Mutex;
use tyr_core::ErrorKind;
use tyr_core::api::Access;
use tyr_core::api::wire::ServedProject;

const ITEM: &str = "33333333-3333-4333-8333-333333333333";

/// A product `home` that uses `lib`, which uses `deep`; and a second copy of `lib` in `moved`.
struct Set {
    _d: tempfile::TempDir,
    top: PathBuf,
}

const LIB: &str = "{id: demo/lib, path: ../lib}";
const MARKED: &str = "{id: demo/lib, path: ../lib, readonly: true}";

impl Set {
    fn new(entry: &str) -> Set {
        let d = tempfile::tempdir().unwrap();
        let set = Set {
            top: d.path().canonicalize().unwrap(),
            _d: d,
        };
        let deep = "externals:\n  - {id: demo/deep, path: ../deep, readonly: true}\n";
        set.project("lib", "lib", deep);
        set.project("moved", "lib", deep);
        set.project("deep", "deep", "");
        set.project("home", "home", &format!("externals:\n  - {entry}\n"));
        set
    }

    fn project(&self, dir: &str, id: &str, more: &str) {
        let dir = self.top.join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let model = format!("name: {id}\nid: demo/{id}\nitems:\n  - name: req\n{more}");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let text = format!(
            "<tyr-item id=\"{ITEM}\" type=\"req\">\n\n### Of {id}\n\nIt turns.\n\n</tyr-item>\n"
        );
        std::fs::write(dir.join("i.md"), text).unwrap();
    }

    fn model(&self) -> PathBuf {
        self.top.join("home/tyr-model.yaml")
    }

    /// The opened project's model saved in an editor, `entry` its one external.
    fn save(&self, entry: &str) {
        let rest = "name: home\nid: demo/home\nitems:\n  - name: req\nexternals:\n";
        std::fs::write(self.model(), format!("{rest}  - {entry}\n")).unwrap();
    }

    fn text(&self, dir: &str) -> String {
        std::fs::read_to_string(self.top.join(dir).join("i.md")).unwrap()
    }

    async fn hub(&self, readonly: bool, writable: bool) -> Arc<Hub> {
        let r = self.top.join("home");
        blocking(move || {
            let h = Hub::open(&r, readonly, writable, Locations::default()).unwrap();
            h.settle();
            Arc::new(h)
        })
        .await
    }
}

/// A write in `project` that gives its item the title `title`.
async fn write(
    hub: &Arc<Hub>,
    project: &str,
    title: &str,
    source: Source,
) -> tyr_core::Result<Value> {
    let args = json!({"item": ITEM, "title": title});
    (hub.run(project, "set", args, source, &Principal::local())
        .await)
        .0
}

/// [`write`] from a browser and from an assistant, both refused as read-only, with nothing of
/// the project in `dir` changed: what each says.
async fn refused(set: &Set, hub: &Arc<Hub>, project: &str, dir: &str) -> [String; 2] {
    let was = set.text(dir);
    let mut said = Vec::new();
    for source in [Source::Web, Source::Mcp] {
        let e = write(hub, project, "Refused", source).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::ReadOnly, "{e}");
        said.push(e.message);
    }
    assert_eq!(set.text(dir), was);
    said.try_into().unwrap()
}

/// The lists of projects told since the last call.
fn lists(rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Vec<Vec<ServedProject>> {
    let mut out = Vec::new();
    while let Ok(e) = rx.try_recv() {
        if let Event::Projects { projects } = e {
            out.push(projects);
        }
    }
    out
}

fn lib(list: &[ServedProject]) -> &ServedProject {
    list.iter().find(|p| p.id == "demo/lib").unwrap()
}

/// <tyr-item id="73d37575-b1f6-4ec2-b99b-865c179b72ba" type="unittest">
/// `readonly: true` saved in the opened project's model stops the next write in that project,
/// a browser's and an assistant's, also when no look at the files came between, and when the
/// save kept the file's length and time; taken away, the next write goes through, though one was
/// refused before. Every window is told once for each, and the refusal names the command of who
/// asked. The opened project itself is written throughout.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_counts_for_the_next_write() {
    let set = Set::new(LIB);
    let hub = set.hub(false, true).await;
    let mut rx = hub.subscribe(&Principal::local());
    write(&hub, "demo/lib", "One", Source::Web).await.unwrap();
    assert!(set.text("lib").contains("### One"));
    assert!(lists(&mut rx).is_empty());

    for round in 0..2 {
        // Through the hub, as the web UI saves it; then in an editor.
        match round {
            0 => {
                let text = std::fs::read_to_string(set.model()).unwrap();
                let args = json!({"content": text.replace(LIB, MARKED)});
                let who = Principal::local();
                let done = hub.run("_", "edit_model", args, Source::Web, &who).await;
                done.0.unwrap();
            }
            _ => set.save(MARKED),
        }
        let [web, mcp] = refused(&set, &hub, "demo/lib", "lib").await;
        assert!(
            web.contains("`readonly: true`") && web.contains(" webui`"),
            "{web}"
        );
        assert!(mcp.contains(" set`"), "{mcp}");
        let told = lists(&mut rx);
        assert_eq!(told.len(), 1);
        assert!(lib(&told[0]).readonly && lib(&told[0]).maintained_in.is_some());
        write(&hub, "_", &format!("Own {round}"), Source::Web)
            .await
            .unwrap();

        set.save(LIB);
        let title = format!("Again {round}");
        write(&hub, "demo/lib", &title, Source::Mcp).await.unwrap();
        assert!(set.text("lib").contains(&title));
        let told = lists(&mut rx);
        assert_eq!(told.len(), 1);
        assert!(!lib(&told[0]).readonly && lib(&told[0]).maintained_in.is_none());
    }

    // As long as before, and of the same time: a clock that counts in seconds.
    let (on, off) = ("readonly: true }", "readonly: false}");
    let entry = |mark: &str| format!("{{id: demo/lib, path: ../lib, {mark}");
    set.save(&entry(off));
    write(&hub, "demo/lib", "Before", Source::Web)
        .await
        .unwrap();
    let time = std::fs::metadata(set.model()).unwrap().modified().unwrap();
    set.save(&entry(on));
    let file = std::fs::File::options()
        .write(true)
        .open(set.model())
        .unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    refused(&set, &hub, "demo/lib", "lib").await;
}

/// <tyr-item id="8016fa8e-b5f8-4b5f-9bd2-fa7e08603e03" type="unittest">
/// A write that waits for its turn, or for the project's write lock, while the opened project's
/// model is saved with `readonly: true` is refused, and changes nothing.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_counts_for_a_write_that_waits() {
    let set = Set::new(LIB);
    let hub = set.hub(false, true).await;
    let was = set.text("lib");
    let waits = |hub: &Arc<Hub>| {
        let hub = hub.clone();
        tokio::spawn(async move { write(&hub, "demo/lib", "Late", Source::Web).await })
    };
    // For the gate, as while the save that marks it is published.
    let gate = hub.enter().await;
    let late = waits(&hub);
    while hub.queued.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        tokio::task::yield_now().await;
    }
    set.save(MARKED);
    drop(gate);
    assert_eq!(late.await.unwrap().unwrap_err().kind, ErrorKind::ReadOnly);

    // For the lock, which another tyr holds: every look before it was too early.
    set.save(LIB);
    let mut rx = hub.subscribe(&Principal::local());
    let lib = set.top.join("lib");
    let held = blocking(move || tyr_core::lock::WriteLock::acquire(&lib).unwrap()).await;
    let late = waits(&hub);
    while !matches!(rx.recv().await.unwrap(), Event::Waiting { .. }) {}
    set.save(MARKED);
    drop(held);
    assert_eq!(late.await.unwrap().unwrap_err().kind, ErrorKind::ReadOnly);

    // Listed in another folder meanwhile: written in neither.
    set.save(LIB);
    let lib = set.top.join("lib");
    let held = blocking(move || tyr_core::lock::WriteLock::acquire(&lib).unwrap()).await;
    let late = waits(&hub);
    while !matches!(rx.recv().await.unwrap(), Event::Waiting { .. }) {}
    set.save("{id: demo/lib, path: ../moved}");
    drop(held);
    assert_eq!(late.await.unwrap().unwrap_err().kind, ErrorKind::Conflict);
    assert_eq!((set.text("lib"), set.text("moved")), (was.clone(), was));
}

/// <tyr-item id="5d04bfea-a490-400b-a898-f8a0a096bb79" type="unittest">
/// A server started with `--readonly`, or without leave to write other projects, stays so when
/// the opened project's model takes `readonly: true` away or lists a project anew, and one who may
/// only read by the authenticator does too.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn no_entry_gives_more_than_the_server() {
    for (readonly, writable) in [(true, true), (false, false)] {
        let set = Set::new(MARKED);
        let hub = set.hub(readonly, writable).await;
        refused(&set, &hub, "demo/lib", "lib").await;
        set.save(LIB);
        refused(&set, &hub, "demo/lib", "lib").await;
        assert!(hub.project("demo/lib").unwrap().served().readonly);
    }
    let set = Set::new(MARKED);
    let hub = set.hub(false, true).await;
    set.save(LIB);
    let who = Principal::local();
    let by = By {
        source: Source::Web,
        who: &who,
        look: false,
        form: false,
        access: Some(Arc::new(|_| Access::ReadOnly)),
        saw: Default::default(),
    };
    let args = json!({"item": ITEM, "title": "Refused"});
    let out = hub.run_then("demo/lib", "set", args, &by, |_| ()).await.0;
    assert!(
        out.unwrap_err()
            .message
            .contains("may only read this project")
    );
    assert!(set.text("lib").contains("### Of lib"));
}

/// <tyr-item id="971ba2a2-f33e-4c0a-a371-2a8f3db7adca" type="unittest">
/// A project whose `path` changes is served from the new folder: the next write lands there and
/// the old folder stays as it was, windows learn of a later revision, and nothing of the old folder
/// is held as gone. A folder that is not there, or none, makes it unavailable, never the old one,
/// and put right it is served again.
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_project_listed_elsewhere_is_served_from_there() {
    let set = Set::new(LIB);
    let hub = set.hub(false, true).await;
    let mut rx = hub.subscribe(&Principal::local());
    write(&hub, "demo/lib", "One", Source::Web).await.unwrap();
    let revision = hub.project("demo/lib").unwrap().revision();
    let (old, elsewhere) = (set.text("lib"), "{id: demo/lib, path: ../moved}");

    set.save(elsewhere);
    write(&hub, "demo/lib", "Two", Source::Web).await.unwrap();
    assert!(set.text("moved").contains("### Two"));
    assert_eq!(set.text("lib"), old);
    let told = lists(&mut rx);
    assert_eq!(told.len(), 1);
    assert!(lib(&told[0]).revision > revision && lib(&told[0]).kept.is_none());
    assert_eq!(hub.project("demo/lib").unwrap().dir, set.top.join("moved"));

    let new = set.text("moved");
    for entry in ["{id: demo/lib, path: ../nowhere}", "{id: demo/lib}"] {
        set.save(entry);
        assert!(write(&hub, "demo/lib", "Lost", Source::Mcp).await.is_err());
        let p = hub.project("demo/lib").unwrap();
        assert!(p.served().unavailable.is_some());
        assert_eq!(
            (set.text("lib"), set.text("moved")),
            (old.clone(), new.clone())
        );
    }
    // Found by a look too, with the project the new folder uses.
    set.save(LIB);
    hub.rescan(Source::Disk).await;
    write(&hub, "demo/lib", "Three", Source::Web).await.unwrap();
    assert!(set.text("lib").contains("### Three") && set.text("moved") == new);
}

/// <tyr-item id="657ad7ca-f559-4532-9641-0504dfe41343" type="unittest">
/// A project the opened one's model no longer lists stays served and can be read, and nothing is
/// written in it until it is listed again; one that only a listed project lists is written through
/// every change of the model, whatever that one's own entry says. A changed `name` is told.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_project_no_longer_listed_is_only_read() {
    let set = Set::new(LIB);
    let hub = set.hub(false, true).await;
    let mut rx = hub.subscribe(&Principal::local());
    for (n, entry) in [MARKED, LIB].into_iter().enumerate() {
        set.save(entry);
        let title = format!("Deep {n}");
        write(&hub, "demo/deep", &title, Source::Web).await.unwrap();
        assert!(set.text("deep").contains(&title));
    }
    lists(&mut rx);

    // Listed by the library's model alone: that one is asked as it is too.
    let listed = std::fs::read_to_string(set.top.join("lib/tyr-model.yaml")).unwrap();
    for (entry, why) in [
        ("{id: demo/deep, path: ../moved}", "try again"),
        ("{id: demo/home, path: ../home}", "no longer listed"),
    ] {
        set.project("lib", "lib", &format!("externals:\n  - {entry}\n"));
        let [web, _] = refused(&set, &hub, "demo/deep", "deep").await;
        assert!(web.contains(why), "{web}");
    }
    std::fs::write(set.top.join("lib/tyr-model.yaml"), listed).unwrap();
    hub.rescan(Source::Disk).await;
    write(&hub, "demo/deep", "Deep again", Source::Web)
        .await
        .unwrap();
    lists(&mut rx);

    set.save("{id: demo/deep, path: ../deep}");
    let [web, _] = refused(&set, &hub, "demo/lib", "lib").await;
    assert!(
        web.contains("is no longer listed under `externals`"),
        "{web}"
    );
    let told = lists(&mut rx);
    assert!(lib(&told[0]).readonly && lib(&told[0]).maintained_in.is_none());
    let who = Principal::local();
    let read = hub.run("demo/lib", "show", json!({"item": ITEM}), Source::Web, &who);
    read.await.0.unwrap();
    set.save(LIB);
    write(&hub, "demo/lib", "Back", Source::Web).await.unwrap();

    lists(&mut rx);
    set.project("lib", "lib", "description: Of the library\n");
    let model = set.top.join("lib/tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("name: lib", "name: The library")).unwrap();
    hub.rescan(Source::Disk).await;
    assert_eq!(lib(lists(&mut rx).last().unwrap()).name, "The library");
}

/// <tyr-item id="732520d5-1536-494b-ba4e-d27f6b094ca2" type="unittest">
/// While the opened project's model can't be read, or isn't there, nothing is written in the
/// projects it lists, saying why; mended, the next write goes through. Where only a project that it
/// takes definitions from can't be read, its entries still say what may be written: that one's
/// model can be repaired from here.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_model_not_read_lets_nothing_be_written() {
    let set = Set::new(LIB);
    let hub = set.hub(false, true).await;
    for broken in [Some("{id: demo/lib, path: ../lib, readonly: maybe}"), None] {
        match broken {
            Some(entry) => set.save(entry),
            None => std::fs::remove_file(set.model()).unwrap(),
        }
        let [web, _] = refused(&set, &hub, "demo/lib", "lib").await;
        assert!(web.contains("this project's model can't be read"), "{web}");
        set.save(LIB);
        write(&hub, "demo/lib", "Mended", Source::Web)
            .await
            .unwrap();
    }

    let verdict = "field_types:\n  - {name: verdict, type: enum, values: [good]}\n";
    set.project("lib", "lib", verdict);
    let good = std::fs::read_to_string(set.top.join("lib/tyr-model.yaml")).unwrap();
    let uses = |mark: &str| {
        set.save(&format!(
            "{{id: demo/lib, path: ../lib{mark}, uses: {{field_types: [verdict]}}}}"
        ))
    };
    uses("");
    hub.rescan(Source::Disk).await;
    std::fs::write(
        set.top.join("lib/tyr-model.yaml"),
        "id: demo/lib\nitems: 3\n",
    )
    .unwrap();
    hub.rescan(Source::Disk).await;
    assert!(hub.home().served().broken.is_some());
    let repair = || async {
        let args = json!({"content": good});
        (hub.run(
            "demo/lib",
            "edit_model",
            args,
            Source::Web,
            &Principal::local(),
        )
        .await)
            .0
    };
    uses(", readonly: true");
    assert_eq!(repair().await.unwrap_err().kind, ErrorKind::ReadOnly);
    uses("");
    repair().await.unwrap();
}

/// <tyr-item id="bfd35e7d-3283-4bda-a10d-3a3f498793c3" type="unittest">
/// A server of a project opened with `--project` asks the project that opened it before each
/// write: marked there meanwhile, or no longer to be judged, every write is refused, at once and
/// without a look between. One started while the mark was there stays read-only once it is gone, and
/// says to start it again.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_server_asks_the_project_that_opened_it() {
    for started in [false, true] {
        let set = Set::new(if started { MARKED } else { LIB });
        let r = set.top.join("lib");
        let from = tyr_core::api::Home {
            dir: set.top.join("home"),
            vcs: None,
            id: "demo/lib".into(),
            read_only: None,
        };
        let opener = Opener::new(&from, &r, Locations::default()).started_read_only(started);
        let hub = blocking(move || {
            let mut h = Hub::open(&r, started, true, Locations::default()).unwrap();
            h.opened_by = Some(opener);
            h.settle();
            Arc::new(h)
        })
        .await;
        if started {
            let [web, _] = refused(&set, &hub, "_", "lib").await;
            assert!(web.contains("`readonly: true`"), "{web}");
            set.save(LIB);
            let [web, _] = refused(&set, &hub, "_", "lib").await;
            assert!(web.contains("start it again"), "{web}");
            continue;
        }
        write(&hub, "_", "One", Source::Web).await.unwrap();
        for entry in [
            MARKED,
            "{id: demo/deep, path: ../deep}",
            "{id: demo/lib, path: ../moved}",
            "3",
        ] {
            set.save(entry);
            refused(&set, &hub, "_", "lib").await;
            refused(&set, &hub, "demo/deep", "deep").await;
        }
        set.save(LIB);
        write(&hub, "_", "Two", Source::Mcp).await.unwrap();
        assert!(set.text("lib").contains("### Two"));
    }
}

/// <tyr-item id="a7c0dab4-ae30-49c1-b4c1-9c7f627a3c1e" type="unittest">
/// The opened project's model is saved while a look has come to it and a write waits: marked
/// `readonly: true`, the write is refused and changes nothing; with another folder, it is made
/// there and nowhere else. The look that goes on serves what the model says then.
/// <tyr-link type="verifies" target="7ab11d94-0f46-49e8-91d8-bd699dd3a42d"></tyr-link>
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn an_entry_changed_while_a_look_is_paused_counts() {
    for entry in [MARKED, "{id: demo/lib, path: ../moved}"] {
        let set = Arc::new(Set::new(LIB));
        let hub = set.hub(false, true).await;
        let was = set.text("lib");
        let late: Arc<Mutex<Option<tokio::task::JoinHandle<_>>>> = Default::default();
        let (s, h, l) = (set.clone(), hub.clone(), late.clone());
        let on = tokio::runtime::Handle::current();
        *hub.looked.lock().unwrap() = Some(Box::new(move |n| {
            if n > 0 {
                return;
            }
            s.save(entry);
            let hub = h.clone();
            let write = async move { write(&hub, "demo/lib", "Late", Source::Web).await };
            *l.lock().unwrap() = Some(on.spawn(write));
            while h.queued.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                std::thread::yield_now();
            }
        }));
        let turns = hub.rounds.lock().unwrap().len();
        hub.rescan_by(Source::Disk, "", crate::hub::Scan::Look(Default::default()))
            .await;
        assert!(hub.rounds.lock().unwrap().len() > turns + 1, "not paused");
        *hub.looked.lock().unwrap() = None;
        let late = late.lock().unwrap().take().unwrap();
        let out = late.await.unwrap();
        assert_eq!(set.text("lib"), was, "{entry}");
        let lib = hub.project("demo/lib").unwrap();
        let (ws, _) = lib.workspace().unwrap();
        if entry == MARKED {
            assert_eq!(out.unwrap_err().kind, ErrorKind::ReadOnly);
            assert!(lib.served().readonly);
            assert_eq!(set.text("moved"), was);
        } else {
            out.unwrap();
            assert!(set.text("moved").contains("Late"));
            assert_eq!(lib.dir, set.top.join("moved"));
            assert!(ws.project().items[0].data.contains("Late"));
        }
    }
}
