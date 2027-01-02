//! A project whose folder goes while it is served: never the one above it (SW-ARCH-13).

use super::*;
use crate::hub::Scan;
use serde_json::{Value, json};
use tyr_core::Gone;

const A: &str = "11111111-1111-4111-8111-111111111111";
const B: &str = "22222222-2222-4222-8222-222222222222";

fn project(dir: &Path, id: &str, item: &str, more: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let model = format!("name: {id}\nid: demo/{id}\nitems:\n  - name: req\n{more}");
    std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    let text = format!(
        "<tyr-item id=\"{item}\" type=\"req\">\n\n### The {id}\n\nIt turns.\n\n</tyr-item>\n"
    );
    std::fs::write(dir.join("i.md"), text).unwrap();
}

/// A project `outer` that uses the project in its folder `sub`, and one beside them.
fn nested() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let outer = d.path().canonicalize().unwrap().join("outer");
    let uses = "externals:\n  - {id: demo/sub, path: sub}\n";
    project(&outer, "outer", A, uses);
    project(&outer.join("sub"), "sub", B, "");
    (d, outer)
}

async fn hub(root: &Path) -> Arc<Hub> {
    let r = root.to_path_buf();
    blocking(move || {
        let h = Hub::open(&r, false, true, Locations::default()).unwrap();
        h.settle();
        Arc::new(h)
    })
    .await
}

/// A write from a browser: what it answers.
async fn write(hub: &Arc<Hub>, project: &str, op: &str, args: Value) -> tyr_core::Result<Value> {
    let who = Principal::local();
    hub.run(project, op, args, Source::Web, &who).await.0
}

async fn look(hub: &Arc<Hub>) {
    hub.rescan_by(Source::Disk, "", Scan::Look(Default::default()))
        .await
}

fn gone(hub: &Hub, project: &str) -> Option<Gone> {
    let p = hub.project(project).unwrap().served();
    assert!(p.unavailable.is_none());
    p.broken.and_then(|b| b.gone)
}

fn titles(hub: &Hub, project: &str) -> Vec<String> {
    let (ws, _) = hub.project(project).unwrap().workspace().unwrap();
    (ws.project().items.iter())
        .map(|i| i.title.clone())
        .collect()
}

/// <tyr-item id="82bb1449-caf7-44ae-b74d-da66febdeba3" type="unittest">
/// A served project whose folder goes, in the folder of another project, stays what it was: the
/// windows are told that the folder is gone, what was read is served on, and every write from a
/// browser or an assistant is refused, the model's too, as is reading its text; an assistant's
/// reads get the error. The project above isn't written. When the folder is back with another
/// item, that one is served and written, by the same server; and so it is after another project stood
/// there.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_goes_is_not_the_project_above() {
    let (_d, outer) = nested();
    let sub = outer.join("sub");
    let hub = hub(&sub).await;
    let mut rx = hub.subscribe(&Principal::local());
    let above =
        || ["i.md", "tyr-model.yaml"].map(|f| std::fs::read_to_string(outer.join(f)).unwrap());
    let before = above();
    for other in [false, true] {
        std::fs::remove_dir_all(&sub).unwrap();
        if other {
            project(&sub, "other", A, "");
        }
        let what = if other { Gone::Another } else { Gone::Folder };
        look(&hub).await;
        look(&hub).await;
        assert_eq!(gone(&hub, "_"), Some(what));
        let mut told = Vec::new();
        while let Ok(e) = rx.try_recv() {
            match e {
                Event::Projects { projects } => told.push(projects[0].broken.is_some()),
                Event::Changed { items, .. } => panic!("{items:?}"),
                _ => {}
            }
        }
        assert_eq!(told, [true]);
        assert_eq!(hub.home().id, "demo/sub");
        assert_eq!(titles(&hub, "_"), ["The sub"]);

        let agent = Principal::agent();
        let by = crate::By {
            source: Source::Mcp,
            who: &agent,
            look: true,
            form: false,
            access: None,
            saw: Default::default(),
        };
        for item in [A, B] {
            let args = json!({"item": item, "title": "Written"});
            let e = write(&hub, "_", "set", args.clone()).await.unwrap_err();
            assert_eq!(e.gone, Some(what), "{e}");
            let (r, _) = hub.run_then("_", "set", args, &by, |_| ()).await;
            assert_eq!(r.unwrap_err().gone, Some(what));
        }
        let edit = json!({"replace": "name: ", "with": "name: X"});
        let new = json!({"type": "req", "file": "new.md", "title": "New"});
        for (op, args) in [
            ("edit_model", edit),
            ("create", new),
            ("model", json!({"raw": true})),
            ("init", json!({})),
        ] {
            let e = write(&hub, "_", op, args).await.unwrap_err();
            assert_eq!(e.gone, Some(what), "{op}: {e}");
        }
        let (r, _) = hub.run_then("_", "list", json!({}), &by, |_| ()).await;
        let said = r.unwrap_err().message;
        assert_eq!(said, hub.home().served().broken.unwrap().message);
        assert_eq!(above(), before);
        assert_eq!(sub.exists(), other);
        if other {
            let text = std::fs::read_to_string(sub.join("i.md")).unwrap();
            assert!(text.contains("The other"), "{text}");
            std::fs::remove_dir_all(&sub).unwrap();
        }

        project(&sub, "sub", B, "");
        look(&hub).await;
        assert_eq!(gone(&hub, "_"), None);
        assert!(hub.home().served().broken.is_none());
        let args = json!({"item": B, "title": "Back"});
        write(&hub, "_", "set", args).await.unwrap();
        assert_eq!(titles(&hub, "_"), ["Back"]);
        project(&sub, "sub", B, "");
        look(&hub).await;
        while rx.try_recv().is_ok() {}
    }
    assert_eq!(above(), before);
}

/// <tyr-item id="035c6c55-8db1-49d8-ba67-d1990b9f6128" type="unittest">
/// A project served beside the one above it, which uses it, is told as gone by itself: the other is
/// served and written on. So is one that could not be loaded at the start: the project above its
/// place is not served under its name, nor another project in its place; it is served once it is there.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn projects_in_each_others_folders_stay_apart() {
    let (_d, outer) = nested();
    let sub = outer.join("sub");
    let served = hub(&outer).await;
    std::fs::remove_dir_all(&sub).unwrap();
    look(&served).await;
    assert_eq!(gone(&served, "_"), None);
    assert_eq!(gone(&served, "demo/sub"), Some(Gone::Folder));
    assert_eq!(titles(&served, "demo/sub"), ["The sub"]);
    let args = |item| json!({"item": item, "title": "Written"});
    let e = write(&served, "demo/sub", "set", args(A)).await;
    assert_eq!(e.unwrap_err().gone, Some(Gone::Folder));
    write(&served, "_", "set", args(A)).await.unwrap();
    assert_eq!(titles(&served, "_"), ["Written"]);

    // Started without it.
    let served = hub(&outer).await;
    let missing = || served.project("demo/sub").unwrap().served().unavailable;
    for other in [false, true] {
        if other {
            project(&sub, "other", B, "");
        }
        look(&served).await;
        look(&served).await;
        assert!(missing().is_some(), "{other}");
        assert!(write(&served, "demo/sub", "set", args(A)).await.is_err());
    }
    project(&sub, "sub", B, "");
    look(&served).await;
    assert_eq!(missing(), None);
    write(&served, "demo/sub", "set", args(B)).await.unwrap();
    assert_eq!(titles(&served, "demo/sub"), ["Written"]);
}

/// <tyr-item id="a4dfa92d-b8c4-446d-88a5-764dc3f18287" type="unittest">
/// A split can't be taken back into a folder that is gone, and nothing is written above it; once
/// the folder is back as it was, the split is taken back.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_split_is_not_undone_elsewhere() {
    use tyr_core::api::split::form::Form;
    use tyr_core::api::split::pieces::Answer;
    let (_d, outer) = nested();
    let sub = outer.join("sub");
    let hub = hub(&sub).await;
    let file = sub.join("i.md");
    let whole = std::fs::read_to_string(&file)
        .unwrap()
        .replace("It turns.", "It turns.\n\nIt stops.");
    std::fs::write(&file, &whole).unwrap();
    look(&hub).await;
    let (ws, _) = hub.home().workspace().unwrap();
    let mut form = Form::new(tyr_core::api::split::form::shown(&ws, B).unwrap());
    form.given.fill(Some(Answer::Both));
    form.edit(true, "It stops.".into());
    form.title = "Stop it".into();
    form.links.fill(Some(Answer::New));
    let done = write(&hub, "_", "split", form.args()).await.unwrap();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("### Stop it")
    );
    let undo = json!({"undo": done["undo"]});
    let above = std::fs::read_to_string(outer.join("i.md")).unwrap();
    let away = outer.parent().unwrap().join("away");
    std::fs::rename(&sub, &away).unwrap();
    let e = write(&hub, "_", "undo_split", undo.clone()).await;
    assert_eq!(e.unwrap_err().gone, Some(Gone::Folder));
    assert!(!sub.exists());
    assert_eq!(std::fs::read_to_string(outer.join("i.md")).unwrap(), above);
    std::fs::rename(&away, &sub).unwrap();
    write(&hub, "_", "undo_split", undo).await.unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), whole);
}

/// The project `id` in `dir` with these items, each as its number and text.
fn with_items(dir: &Path, id: &str, items: &[(u32, &str)]) {
    project(dir, id, A, "");
    let text: String = (items.iter())
        .map(|(n, text)| {
            let id = format!("{n:08x}-1111-4111-8111-111111111111");
            format!("<tyr-item id=\"{id}\" type=\"req\">\n\n### R-{n}\n\n{text}\n\n</tyr-item>\n\n")
        })
        .collect();
    std::fs::write(dir.join("i.md"), text).unwrap();
}

fn kept(hub: &Hub, project: &str) -> Option<tyr_core::api::wire::Kept> {
    hub.project(project).unwrap().served().kept
}

/// Once nothing has come for a while.
fn later(hub: &Hub) {
    let now = std::time::Instant::now();
    hub.look_at_kept(now + tyr_core::api::kept::QUIET);
}

/// <tyr-item id="ed33bdaf-be76-417d-b5b7-26a222119558" type="unittest">
/// While a served project's folder is gone the windows are told how many items there are to save,
/// also where a write is refused meanwhile. Once it is back without some, they are told which, but
/// only when nothing more comes; the project is written on; and once those are let go, or are
/// back, there is nothing to save, in every window. Of a project that is back as it was, or whose
/// folder stayed and was edited, nothing is told. Of the project of before nothing stays in memory.
/// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn items_of_a_folder_that_went_are_held() {
    let (_d, outer) = nested();
    let sub = outer.join("sub");
    let all = [(1, "It turns."), (2, "It stops."), (3, "Ü.")];
    with_items(&sub, "sub", &all);
    let hub = hub(&outer).await;
    let sub_kept = || kept(&hub, "demo/sub").map(|k| (k.items, k.lacks));
    let of = |n, lacks: &str| Some((n, lacks.to_string()));
    let (all_of, both, one) = (
        || of(3, ""),
        || of(2, "without 1 item and with 1 changed: 00000003, 00000002"),
        || of(1, "with 1 item changed: 00000002"),
    );
    let gone_with = async |items: &[(u32, &str)]| {
        std::fs::remove_dir_all(&sub).unwrap();
        look(&hub).await;
        look(&hub).await;
        let set = json!({"item": "00000001", "title": "X"});
        assert!(write(&hub, "demo/sub", "set", set).await.is_err());
        look(&hub).await;
        let seen = (sub_kept(), kept(&hub, "_"));
        with_items(&sub, "sub", items);
        look(&hub).await;
        seen
    };
    let project = {
        let (ws, _) = hub.project("demo/sub").unwrap().workspace().unwrap();
        Arc::downgrade(&ws.snapshot().project)
    };
    assert_eq!(gone_with(&all).await, (all_of(), None));
    later(&hub);
    assert_eq!(sub_kept(), None);

    let less = [(1, "It turns."), (2, "It stands.")];
    let mut rx = hub.subscribe(&Principal::local());
    assert_eq!(gone_with(&less).await.0, all_of());
    assert_eq!(sub_kept(), None, "more may come");
    while rx.try_recv().is_ok() {}
    later(&hub);
    assert_eq!(sub_kept(), both());
    let told = rx.try_recv().unwrap();
    let Event::Projects { projects } = &told else {
        panic!("{told:?}")
    };
    assert!(projects.iter().any(|p| p.kept.is_some()));
    assert_eq!(project.strong_count(), 0);
    let set = json!({"item": "00000001", "title": "Written"});
    write(&hub, "demo/sub", "set", set).await.unwrap();
    assert_eq!(sub_kept(), both());

    // The third comes back.
    with_items(&sub, "sub", &[(1, "It turns."), (2, "It stands."), all[2]]);
    look(&hub).await;
    assert_eq!(sub_kept(), one());
    let p = hub.project("demo/sub").unwrap();
    let since = kept(&hub, "demo/sub").unwrap().since;
    let seen = |items| tyr_core::api::wire::LetGo { since, items };
    assert!(hub.let_go(&p, &seen(2)).is_err());
    assert_eq!(sub_kept(), one());
    hub.let_go(&p, &seen(1)).unwrap();
    assert_eq!(sub_kept(), None);
    assert!(p.kept_file().is_err());

    // Another branch in the same folder.
    with_items(&sub, "sub", &[(9, "Another.")]);
    look(&hub).await;
    later(&hub);
    assert_eq!(sub_kept(), None);
}

/// <tyr-item id="6deee6cd-836e-4f9b-a52c-bee7c850d056" type="unittest">
/// The file of what is held is handed out for the project named, and let go, only to a request that
/// is signed in, by the server's own name, and from no page of another site or port; to be saved,
/// not shown or kept by the browser; without anything held it is not found. No file is written.
/// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_file_of_items_goes_to_who_is_signed_in() {
    let (_d, outer) = nested();
    let sub = outer.join("sub");
    let (port, token, auth, hub) = serve(&outer).await;
    std::fs::remove_dir_all(&sub).unwrap();
    look(&hub).await;
    let code = auth.new_code();
    let mut files: Vec<_> = std::fs::read_dir(&outer)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    blocking(move || {
        let host = format!("127.0.0.1:{port}");
        let r = http(port, "GET", &format!("/auth?code={code}"), &[], "");
        let head = r.head.clone();
        let cookie = (head.lines())
            .find_map(|l| {
                l.to_lowercase()
                    .starts_with("set-cookie: ")
                    .then(|| &l[12..])
            })
            .unwrap();
        let cookie = ("Cookie", cookie.split(';').next().unwrap());
        let bearer = format!("Bearer {token}");
        let token = ("Authorization", bearer.as_str());
        let path = "/api/v1/projects/demo%2Fsub/kept/tyr-kept-demo-sub-2026-12-31.md";
        let from = |site| ("Sec-Fetch-Site", site);
        for headers in [
            &[token][..],
            &[cookie],
            &[cookie, from("same-origin")],
            &[cookie, from("none")],
        ] {
            let r = http(port, "GET", path, headers, "");
            assert_eq!(r.status, 200, "{}", r.head);
            assert!(
                r.body.starts_with("Items only: ") && r.body.contains(B),
                "{}",
                r.body
            );
            assert!(!r.body.contains(A), "{}", r.body);
            let head = r.head.to_lowercase();
            for line in [
                "content-type: text/markdown; charset=utf-8",
                "content-disposition: attachment",
                "cache-control: no-store",
                "x-content-type-options: nosniff",
                "cross-origin-resource-policy: same-origin",
            ] {
                assert!(head.lines().any(|l| l == line), "{line}: {head}");
            }
        }
        for (headers, status) in [
            (&[][..], 401),
            (&[("Cookie", "x=y")], 401),
            (&[cookie, from("same-site")], 403),
            (&[cookie, from("cross-site")], 403),
            (&[token, ("Host", "evil.example")], 421),
        ] {
            let r = http(port, "GET", path, headers, "");
            assert_eq!(
                (r.status, r.body.contains(B)),
                (status, false),
                "{headers:?}"
            );
        }
        for project in ["_", "demo%2Fouter", "none"] {
            let r = http(
                port,
                "GET",
                &path.replace("demo%2Fsub", project),
                &[token],
                "",
            );
            assert_eq!(r.status, 404, "{}", r.body);
        }
        let json = ("Content-Type", "application/json");
        let drop = "/api/v1/projects/demo%2Fsub/ops/let_go";
        let origin = format!("http://{host}");
        for (headers, status) in [
            (&[json][..], 401),
            (&[json, cookie, ("Origin", "http://127.0.0.1:1")], 403),
            // Never while the project is gone.
            (&[json, cookie, ("Origin", &origin)], 409),
        ] {
            let r = http(port, "POST", drop, headers, "{\"since\": 0, \"items\": 1}");
            assert_eq!(r.status, status, "{}", r.body);
        }
        assert_eq!(http(port, "GET", path, &[token], "").status, 200);
        assert!(!sub.exists());
        let mut now: Vec<_> = std::fs::read_dir(&outer)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        now.sort();
        assert_eq!(now, files);
    })
    .await;
}
