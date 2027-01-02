//! Most of the terminal UI's tests, with the helpers they share; those of a concern of its own
//! are in `tests/`.

use super::app::{Mode, Pane, Side, Split};
use super::*;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

mod became;
mod chapter;
mod commits;
mod document_fields;
mod gone;
mod groups;
mod header;
mod heading;
mod itemize;
mod known_gaps;
mod like;
mod linked;
mod links;
mod listed;
mod many;
mod narrow;
mod opener;
mod places_gone;
mod project;
mod questions;
mod readonly;
mod results;
mod review;
mod seen;
mod shown;
mod split;
mod strict;
mod undo;

/// <tyr-item id="758c9be4-a672-45b3-9e0e-78efd4b3f327" type="unittest">
/// A write of the terminal UI waits for the project's write lock, held by another
/// writer, at most 3 s on its UI thread (shortened here), then refuses in the status
/// line naming the holder by pid, and writes nothing; with the lock free it writes. Asked for
/// in a question, the write is refused there: it stays open and takes the answer again.
/// <tyr-link type="verifies" target="cfc525ad-4883-449c-91a3-991c91e3f31b"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_waiting_for_the_lock_gives_up() {
    let (d, mut app) = example();
    let three = std::time::Duration::from_secs(3);
    assert_eq!((app.lock_wait, app::WAIT), (three, three));
    app.lock_wait = std::time::Duration::from_millis(500);
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    let i = app.ws.resolve("SW-BRK-2").unwrap();
    let e = app::FieldEdit {
        item: "SW-BRK-2".into(),
        name: "SW-BRK-2".into(),
        hash: app.ws.item(i).hash(),
        field: "status".into(),
        markdown: false,
        value: String::new(),
    };
    let start = std::time::Instant::now();
    let said = app.write_field(&e, "review", None);
    let waited = start.elapsed();
    assert!(waited >= app.lock_wait && waited < app::WAIT, "{waited:?}");
    // The seconds are `waited` rounded: 1 s, or more under load.
    let held_for = "another write of this tyr held this project's write lock for the ";
    let named = format!(" s this write waited (pid {}: ", std::process::id());
    assert!(said.contains(held_for) && said.contains(&named), "{said}");
    let file = d.path().join("requirements/software/brake-sw.md");
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("status=\"review\"")
    );
    app.focus_key_for_test("SW-BRK-1");
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    answer(&mut app, "latency");
    let before = std::fs::read(&file).unwrap();
    answer(&mut app, "12");
    let (_, typed, error) = question(&app);
    let error = error.unwrap();
    assert!(
        error.contains(held_for) && error.contains(&named),
        "{error}"
    );
    assert_eq!(
        (typed.as_str(), std::fs::read(&file).unwrap()),
        ("12", before)
    );
    drop(held);
    app.handle_key(key(KeyCode::Enter));
    assert!(app.status.contains("latency_ms: 10 → 12"), "{}", app.status);
    let said = app.write_field(&e, "review", None);
    assert!(said.contains("status"), "{said}");
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("status=\"review\"")
    );
}

use std::path::Path;
use tyr_core::api::point::{Answer, Mark, Place, PointRequest, Target};

fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}

fn typed(app: &mut App, s: &str) {
    for c in s.chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
}

/// A copy of `examples/brake`, with the project it links into beside it.
struct Example {
    _tmp: tempfile::TempDir,
    root: std::path::PathBuf,
}

impl Example {
    fn path(&self) -> &Path {
        &self.root
    }
}

fn example() -> (Example, App) {
    let tmp = tempfile::tempdir().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["brake", "brake-customer-reqs"] {
        copy_dir(&examples.join(name), &tmp.path().join(name));
    }
    // The copy is in no repository: without version control, unless a test sets it
    // up (`with_history`).
    let model = tmp.path().join("brake/tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    assert!(
        text.contains("\nvcs: git\n"),
        "the example no longer sets vcs: git"
    );
    std::fs::write(&model, text.replace("\nvcs: git\n", "\n")).unwrap();
    let d = Example {
        root: tmp.path().join("brake"),
        _tmp: tmp,
    };
    let s = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(s, Some("SYS-BRK-1")).unwrap();
    (d, app)
}

/// A request from an agent for `places`, asked at `asked`.
fn request(id: &str, asked: u64, places: Vec<Place>) -> PointRequest {
    PointRequest {
        request: id.into(),
        project: "_".into(),
        from: "the agent (MCP)".into(),
        asked,
        message: Some("I **changed** it".into()),
        marks: vec![Mark::default(); places.len()],
        targets: places
            .into_iter()
            .map(|place| Target { place, note: None })
            .collect(),
        answer: Answer::Open,
    }
}

fn item(item: &str, perspective: Option<&str>) -> Place {
    Place::Item {
        item: item.into(),
        perspective: perspective.map(Into::into),
    }
}

/// <tyr-item id="0fe421a3-ce26-40b9-b0b9-6036eaea9187" type="unittest">
/// An agent's request says how long ago it was asked in the Activity's words, in the
/// `!` list and in its dialog's title ("2 min", not "2 min ago").
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn request_ages_in_activity_words() {
    let (_d, mut app) = example();
    let asked = app::tyr_server_now() - 150;
    app.incoming(Incoming::Point(request(
        "r1",
        asked,
        vec![item("SW-BRK-1", None)],
    )));
    app.incoming(Incoming::Point(request(
        "r2",
        asked,
        vec![item("SW-BRK-2", None)],
    )));
    app.handle_key(key(KeyCode::Char('!')));
    let s = screen(&app, 160, 30);
    assert!(s.contains("the agent (MCP), 2 min"), "{s}");
    app.handle_key(key(KeyCode::Enter));
    let s = screen(&app, 160, 30);
    assert!(s.contains("⚑ the agent (MCP) · 2 min "), "{s}");
    assert!(!s.contains("ago"), "{s}");
}

/// <tyr-item id="2ffa34b1-4283-4b51-aa48-fd370e486c86" type="unittest">
/// With `--mcp`, an agent's request shows in the status line with its message's first
/// line and waits under `!` and in the header's ⚑ count: `!` lists the waiting ones
/// newest first (one alone opens at once), enter opens its dialog with the message and
/// places, enter goes to a place (item, file, perspective) and marks it seen, `!` comes
/// back to it, `d` answers done, delete dismissed; a request answered elsewhere leaves
/// the count, one pointed at again is said again, Ctrl+D pages instead of answering,
/// the model perspective opens the Model, a file of another project is
/// named, `P` shows the MCP address and `!` without requests the address but not the
/// token. A change the server reports while a dialog is open is read once the dialog
/// closes.
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn agents_requests_are_answered() {
    let (_d, mut app) = example();
    app.handle_key(key(KeyCode::Char('!')));
    assert!(app.status.contains("tyr tui --mcp"), "{}", app.status);
    app.mcp = Some("MCP at http://127.0.0.1:1/mcp, token secret".into());
    app.handle_key(key(KeyCode::Char('!')));
    assert!(app.status.contains("127.0.0.1:1/mcp"), "{}", app.status);
    assert!(!app.status.contains("secret"), "{}", app.status);
    app.handle_key(key(KeyCode::Char('P')));
    // The server first, the projects after it.
    assert!(
        app.status.starts_with("MCP at http://127.0.0.1:1/mcp"),
        "{}",
        app.status
    );
    app.incoming(Incoming::Point(request(
        "r1",
        100,
        vec![item("SW-BRK-1", None)],
    )));
    app.incoming(Incoming::Point(request(
        "r2",
        200,
        vec![item("SW-BRK-2", Some("doc"))],
    )));
    app.incoming(Incoming::Point(request(
        "r3",
        300,
        vec![Place::Perspective {
            perspective: "model".into(),
        }],
    )));
    assert_eq!(
        app.status,
        "⚑ the agent (MCP) points you at the model perspective: I changed it — ! to look"
    );
    assert_eq!(app.waiting_requests(), 3);
    assert!(screen(&app, 160, 30).contains("⚑ 3"));
    // Answered in another window: out of the count, still listed.
    let mut done = request("r3", 300, vec![]);
    done.answer = Answer::Done;
    app.incoming(Incoming::Point(done));
    assert_eq!(app.waiting_requests(), 2);
    assert_eq!(app.requests.len(), 3);
    // Esc keeps them.
    app.handle_key(key(KeyCode::Char('!')));
    assert!(matches!(app.mode, Mode::Requests(_)));
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));
    // Enter opens the newest; its dialog shows the message and the place.
    app.handle_key(key(KeyCode::Char('!')));
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(&app.mode, Mode::Request(v) if v.id == "r2"));
    // Ctrl+D pages, as everywhere: it does not answer.
    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert!(matches!(&app.mode, Mode::Request(v) if v.id == "r2"));
    assert_eq!(app.waiting_requests(), 2);
    let s = screen(&app, 140, 30);
    assert!(
        s.contains("⚑ the agent (MCP)") && s.contains("I changed it"),
        "{s}"
    );
    assert!(s.contains("SW-BRK-2") && s.contains("enter go"), "{s}");
    // Enter goes there and marks it seen; `!` comes back to it, `d` answers it.
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.focus, Some(app.ws.resolve_any("SW-BRK-2").unwrap()));
    assert_eq!(app.perspective, app::Perspective::Document);
    assert!(app.status.starts_with("⚑ SW-BRK-2"), "{}", app.status);
    app.handle_key(key(KeyCode::Char('!')));
    assert!(matches!(&app.mode, Mode::Request(v) if v.id == "r2"));
    assert!(screen(&app, 140, 30).contains("✓"));
    app.handle_key(key(KeyCode::Char('d')));
    // Pointed at again: said once more.
    app.incoming(Incoming::Point(request(
        "r1",
        150,
        vec![item("SW-BRK-1", None)],
    )));
    assert!(
        app.status.contains("points you again at SW-BRK-1"),
        "{}",
        app.status
    );
    // One left: `!` opens it at once; delete dismisses it.
    app.handle_key(key(KeyCode::Char('!')));
    assert!(matches!(&app.mode, Mode::Request(v) if v.id == "r1"));
    app.handle_key(key(KeyCode::Delete));
    assert_eq!(app.waiting_requests(), 0);
    assert_eq!(
        app.answers,
        [
            serde_json::json!({"request": "r2", "seen": 0}),
            serde_json::json!({"request": "r2", "answer": "done"}),
            serde_json::json!({"request": "r1", "answer": "dismissed"}),
        ]
    );
    // The model perspective opens the Model.
    app.incoming(Incoming::Point(request(
        "r4",
        400,
        vec![Place::Perspective {
            perspective: "model".into(),
        }],
    )));
    app.open_request("r4");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.perspective, app::Perspective::Model);
    assert!(
        !app.status.contains("no model perspective"),
        "{}",
        app.status
    );
    // A file, while an item of another file is focused: that file opens.
    let file = |f: &str| Place::Document {
        file: f.into(),
        line: None,
    };
    app.incoming(Incoming::Point(request(
        "r5",
        500,
        vec![file("requirements/system/brake.md")],
    )));
    app.open_request("r5");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.perspective, app::Perspective::Document);
    assert_eq!(
        app.doc.as_ref().map(|d| d.doc.file.as_str()),
        Some("requirements/system/brake.md")
    );
    // A file of another project is named, not opened as one of this project.
    let mut r = request("r6", 600, vec![file("requirements/overview.md")]);
    r.project = "elsewhere".into();
    app.incoming(Incoming::Point(r));
    app.open_request("r6");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.status.contains("project elsewhere"), "{}", app.status);

    // A change while a dialog is open waits for it to close.
    let (to_ui, rx) = std::sync::mpsc::channel();
    let (answers, _from_ui) = std::sync::mpsc::channel();
    let link = Link {
        rx,
        answers,
        about: String::new(),
        stop: Box::new(|| {}),
        ended: std::sync::mpsc::channel().1,
    };
    app.set_perspective(app::Perspective::Browse);
    app.handle_key(key(KeyCode::Char('?')));
    assert!(!matches!(app.mode, Mode::Browse));
    let file = app.ws.project().model.root.join("requirements/overview.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&file, format!("{text}\nMore prose.\n")).unwrap();
    to_ui.send(Incoming::Changed(None)).unwrap();
    let mut due = false;
    exchange(&mut app, Some(&link), &mut due);
    assert!(due, "kept for later");
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));
    exchange(&mut app, Some(&link), &mut due);
    assert!(!due);
    assert!(app.status.contains("rescanned"), "{}", app.status);
}

/// <tyr-item id="7376385d-e0c7-4879-a52f-ff0aedaa5470" type="unittest">
/// A commit that changes no file on disk is noticed by the idle tick, once: the Log lists
/// it, the quick filter of changed items is filtered again and the status line says so;
/// without version control nothing is watched. With `--mcp` the server's word that the
/// history changed reads the Log again, once, or waits while a dialog is open.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_commit_is_noticed() {
    use super::app::Perspective;
    let (_d, mut app) = example();
    assert!(!app.files_changed());
    app.incoming(Incoming::History);
    assert!(!app.status.contains("history"), "{}", app.status);

    let Some((d, mut app)) = with_history() else {
        return;
    };
    let p = d.path().to_path_buf();
    // What git writes on a commit dates from earlier, so that the commit moves each
    // time stamp, also on coarse file systems.
    let before = std::time::SystemTime::now() - std::time::Duration::from_secs(10);
    for f in ["index", "logs/HEAD"] {
        let f = std::fs::File::options()
            .write(true)
            .open(p.join(".git").join(f))
            .unwrap();
        f.set_modified(before).unwrap();
    }
    app.reload().unwrap();
    pick_quick(&mut app, "Changed");
    assert_eq!(app.tree.match_count(), Some(1));
    // The log of all items; committing the uncommitted change leaves the files as
    // they are.
    press(&mut app, KeyCode::Char('7'));
    view(&mut app, 'a');
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(log_rows(&app), ["uncommitted 1", "Second 1", "First 9"]);
    assert!(!app.files_changed(), "nothing changed");
    assert!(git(&p, &["commit", "-qam", "Third"]));
    assert!(app.files_changed());
    assert!(app.status.contains("history changed"), "{}", app.status);
    app.load();
    assert_eq!(log_rows(&app), ["Third 1", "Second 1", "First 9"]);
    assert_eq!(
        app.tree.match_count(),
        Some(0),
        "nothing changed since Third"
    );
    assert!(!app.files_changed(), "once");

    // From the MCP server, as `tyr tui --mcp` gets it.
    let (to_ui, rx) = std::sync::mpsc::channel();
    let (answers, _from_ui) = std::sync::mpsc::channel();
    let link = Link {
        rx,
        answers,
        about: String::new(),
        stop: Box::new(|| {}),
        ended: std::sync::mpsc::channel().1,
    };
    // An empty commit, from the MCP server's watch.
    assert!(git(&p, &["commit", "-q", "--allow-empty", "-m", "Fourth"]));
    app.handle_key(key(KeyCode::Char('?')));
    to_ui.send(Incoming::History).unwrap();
    let mut due = false;
    exchange(&mut app, Some(&link), &mut due);
    assert!(due, "kept for later");
    assert!(!app.pending());
    app.handle_key(key(KeyCode::Esc));
    exchange(&mut app, Some(&link), &mut due);
    assert!(!due);
    assert!(app.pending(), "the log is read again");
    app.load();
    assert!(app.status.contains("history changed"), "{}", app.status);
    // The server's word again, for another project it serves: nothing changed here.
    to_ui.send(Incoming::History).unwrap();
    exchange(&mut app, Some(&link), &mut due);
    assert!(!app.pending());
}

/// <tyr-item id="ac867317-0c17-458c-a263-fabd7dec8ce0" type="unittest">
/// A request with two places, a suspect link and a change: the dialog lists both;
/// enter goes to Review with that link selected (once the list is read), `n` to the
/// next place not seen, Impact on the changed item; both are then marked seen, and the
/// status line says which place of how many and that `!` leads back.
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn agents_tour_goes_to_a_link_and_a_change() {
    use super::app::Perspective;
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    // The last link waiting for review, so that the selection has to move to it.
    press(&mut app, KeyCode::Char('5'));
    if app.pending() {
        app.load();
    }
    let l = app
        .rev
        .as_ref()
        .and_then(|r| r.links.iter().rfind(|l| l.state == "suspect"))
        .expect("a suspect link")
        .clone();
    let (from, ty, to) = (l.item.id.clone(), l.link_type.clone(), l.target.id.clone());
    press(&mut app, KeyCode::Char('1'));
    app.rev = None;
    app.incoming(Incoming::Point(request(
        "t1",
        100,
        vec![
            Place::Link {
                item: from.clone(),
                link_type: ty.clone(),
                target: to.clone(),
            },
            Place::Change {
                item: "SYS-BRK-1".into(),
                base: None,
            },
        ],
    )));
    press(&mut app, KeyCode::Char('!'));
    let s = screen(&app, 140, 30);
    assert!(
        s.contains("The places (2)") && s.contains("changes in SYS-BRK-1"),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Review);
    if app.pending() {
        app.load();
    }
    let cur = app.rev.as_ref().and_then(|r| r.current()).expect("a link");
    assert_eq!(
        (
            cur.item.id.as_str(),
            cur.link_type.as_str(),
            cur.target.id.as_str()
        ),
        (from.as_str(), ty.as_str(), to.as_str())
    );
    assert!(app.status.starts_with("⚑ 1/2 "), "{}", app.status);
    assert!(
        app.status.ends_with("! back to the request"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Char('!'));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.perspective, Perspective::Impact, "{}", app.status);
    assert_eq!(app.focus, Some(app.ws.resolve_any("SYS-BRK-1").unwrap()));
    assert!(
        app.status.starts_with("⚑ 2/2 changes in SYS-BRK-1"),
        "{}",
        app.status
    );
    let r = &app.requests[0];
    assert!(r.marks.iter().all(|m| m.seen));
    assert_eq!(r.next(), None);
    assert_eq!(
        app.answers,
        [
            serde_json::json!({"request": "t1", "seen": 0}),
            serde_json::json!({"request": "t1", "seen": 1}),
        ]
    );
}

/// <tyr-item id="66bff500-8f9f-431c-adf5-3aae3d78040e" type="unittest">
/// An item revealed in the tree out of view (`/`, a link, the focus moved elsewhere) is
/// shown a third down, with rows below it, not on the last line; ↑ ↓ then move the
/// selection inside the view, which scrolls only at its edges.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn revealed_row_sits_a_third_down() {
    let (_d, mut app) = example();
    app.tree.unfold_all(&app.ws);
    let n = app.tree.rows.len();
    assert_eq!(app.tree.view_offset(6), 0);
    // An item's first row, out of a view of six rows, three rows from the end.
    let rows = &app.tree.rows;
    let first = |i: usize| rows.iter().position(|r| r.item() == rows[i].item()) == Some(i);
    let p = (6..n - 3)
        .rev()
        .find(|&i| rows[i].item().is_some() && first(i))
        .expect("an item's first row");
    let r = app.tree.rows[p].item().unwrap();
    app.set_focus_ref(r, true);
    assert_eq!(app.tree.sel, p);
    assert_eq!(app.tree.view_offset(6), p - 2);
    // Up and down inside the view: it stays.
    app.tree.sel = p - 1;
    assert_eq!(app.tree.view_offset(6), p - 2);
    app.tree.sel = p + 3;
    assert_eq!(app.tree.view_offset(6), p - 2);
    // Past its edge, by a step: one row on, the selection on the last line.
    app.tree.sel = p + 4;
    assert_eq!(app.tree.view_offset(6), p - 1);
}

/// <tyr-item id="b0a3da4e-b950-4c74-af8e-63814d948456" type="unittest">
/// `p` pins an external project's item and, on its file row, its document, which `'`
/// lists as PROJECT:KEY and PROJECT:path, Enter on the document (in `'` or `/`)
/// focusing its first item in Document; a pin the core writes while looking at the external project shows after
/// a look; with `--project` the TUI shows the opened project's list, named from the
/// external project.
/// <tyr-link type="verifies" target="49fe7fea-1cc6-4c29-9292-10e7db96a7fa"></tyr-link>
/// </tyr-item>
#[test]
fn pins_of_externals_and_their_documents() {
    let (d, mut app) = example();
    let ext = "tyr/brake-customer-reqs";
    let r = app.ws.resolve_any("CUS-BRK-1").unwrap();
    app.set_focus_ref(r, true);
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, format!("pinned {ext}:CUS-BRK-1 (1 pinned)"));
    // The external's document, on its file row.
    app.set_focus_ref(app.ws.resolve_any("SYS-BRK-1").unwrap(), true);
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('t'));
    view(&mut app, 'm');
    app.tree.unfold_all(&app.ws);
    app.pane = super::app::Pane::Tree;
    app.tree.sel = (app.tree.rows.iter())
        .position(|r| r.document() == Some((1, "requirements/customer.md")))
        .expect("the external's file row");
    press(&mut app, KeyCode::Char('p'));
    let doc = format!("{ext}:requirements/customer.md");
    assert_eq!(app.status, format!("pinned {doc} (2 pinned)"));
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, format!("unpinned {doc} (1 pinned)"));
    press(&mut app, KeyCode::Char('p'));
    // A pin made while looking at the external project (`--project`, a UI there).
    std::thread::sleep(std::time::Duration::from_millis(10));
    let home = tyr_core::api::Home {
        dir: d.path().to_path_buf(),
        vcs: None,
        id: ext.into(),
        read_only: None,
    };
    let there = d.path().parent().unwrap().join("brake-customer-reqs");
    let open = || Workspace::open(&there, tyr_core::api::Access::ReadOnly).unwrap();
    let args = tyr_core::api::pins::PinArgs {
        items: vec!["CUS-BRK-2".into()],
        at: None,
    };
    tyr_core::api::pins::pin(&open().with_home(Some(home.clone())), &args).unwrap();
    assert!(app.look_at_pins());
    press(&mut app, KeyCode::Char('\''));
    let s = screen(&app, 160, 40);
    assert!(s.contains(&format!("1  {ext}:CUS-BRK-1")), "{s}");
    assert!(s.contains(&format!("doc  {doc}")), "{s}");
    assert!(s.contains(&format!("3  {ext}:CUS-BRK-2")), "{s}");
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, super::app::Perspective::Document);
    assert_eq!(app.focus, Some(app.ws.resolve_any("CUS-BRK-1").unwrap()));
    let d0 = app.doc.as_ref().unwrap();
    assert_eq!(
        (d0.project, d0.doc.file.as_str()),
        (1, "requirements/customer.md")
    );
    // `/` offers it among the pins, going there alike.
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Char('/'));
    let Mode::Search(p) = &app.mode else {
        panic!("no picker")
    };
    assert_eq!(p.options[1].label, format!("doc  {doc}"));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, super::app::Perspective::Document);
    // `--project`: the opened project's list, named from the external project.
    let mut app = App::new(open().with_home(Some(home)), None).unwrap();
    press(&mut app, KeyCode::Char('\''));
    let s = screen(&app, 160, 40);
    assert!(s.contains("1  CUS-BRK-1"), "{s}");
    assert!(s.contains("doc  requirements/customer.md"), "{s}");
    assert!(s.contains("3  CUS-BRK-2"), "{s}");
    press(&mut app, KeyCode::Esc);
    app.set_focus_ref(app.ws.resolve_any("CUS-BRK-3").unwrap(), true);
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, "pinned CUS-BRK-3 (4 pinned)");
}

/// <tyr-item id="b28fee0c-91d3-4397-b0ba-c810a256617e" type="unittest">
/// `p` pins the focused item, saying so with the count, and the item pane says
/// (pinned); `'` lists the pins numbered, the focused one selected; J moves it, Enter
/// goes to one, `p` there unpins; `/` offers the pins first while nothing is typed; a
/// pin written by another front end shows after a look; `'` without pins says how to
/// pin; on a request's place `p` pins it. At 70 columns the rows end in `…`.
/// <tyr-link type="verifies" target="49fe7fea-1cc6-4c29-9292-10e7db96a7fa"></tyr-link>
/// </tyr-item>
#[test]
fn pins_with_p_and_go_to_them_with_quote() {
    let (d, mut app) = example();
    press(&mut app, KeyCode::Char('\''));
    assert_eq!(app.status, "no pinned items: p pins the focused item");
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, "pinned SYS-BRK-1 (1 pinned)");
    assert!(screen(&app, 160, 40).contains("(pinned)"));
    let r = app.ws.resolve_any("SW-BRK-1").unwrap();
    app.set_focus_ref(r, true);
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, "pinned SW-BRK-1 (2 pinned)");
    press(&mut app, KeyCode::Char('\''));
    let Mode::Pins(v) = &app.mode else {
        panic!("no list of pins")
    };
    assert_eq!(v.sel, 1);
    let s = screen(&app, 160, 40);
    assert!(s.contains(" Pinned · 2 "), "{s}");
    assert!(s.contains("1  SYS-BRK-1"), "{s}");
    assert!(s.contains("2  SW-BRK-1"), "{s}");
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(app.status, "moved SW-BRK-1 (2 pinned)");
    assert!(screen(&app, 160, 40).contains("1  SW-BRK-1"));
    let narrow = screen(&app, 70, 30);
    assert!(narrow.contains('…'), "{narrow}");
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.focus, Some(app.ws.resolve_any("SYS-BRK-1").unwrap()));

    // `/`: the pins first.
    press(&mut app, KeyCode::Char('/'));
    let Mode::Search(p) = &app.mode else {
        panic!("no picker")
    };
    assert_eq!(p.headers[0].1, "Pinned");
    assert!(
        p.options[0].label.starts_with("SW-BRK-1"),
        "{}",
        p.options[0].label
    );
    press(&mut app, KeyCode::Esc);

    // Another front end pins.
    std::thread::sleep(std::time::Duration::from_millis(10));
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let args = tyr_core::api::pins::PinArgs {
        items: vec!["requirements/overview.md".into()],
        at: None,
    };
    tyr_core::api::pins::pin(&ws, &args).unwrap();
    assert!(app.look_at_pins());
    assert!(!app.look_at_pins());
    assert_eq!(app.pins.read.entries.len(), 3);

    // Unpinned from the list.
    press(&mut app, KeyCode::Char('\''));
    press(&mut app, KeyCode::Char('G'));
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, "unpinned requirements/overview.md (2 pinned)");
    press(&mut app, KeyCode::Esc);

    // A request's place.
    app.incoming(crate::tui::Incoming::Point(request(
        "p1",
        1,
        vec![item("SYS-BRK-2", None)],
    )));
    press(&mut app, KeyCode::Char('!'));
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.status, "pinned SYS-BRK-2 (3 pinned)");
}

/// <tyr-item id="f8d6bb5f-95b3-4cbe-89ca-90560a5a3aa6" type="unittest">
/// A write from the terminal UI checks the project once (but the first, whose findings
/// before it check the state opened; the files aged): its findings and the Check it
/// shows after it read one check, and that Check is the one a fresh workspace gives.
/// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_is_checked_once() {
    let (d, _) = example();
    // Aged: a model copied a moment ago is racy, and a write would scan everything again.
    fn age(dir: &Path, t: std::time::SystemTime) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                age(&e.path(), t);
            } else {
                let f = std::fs::File::options().write(true).open(e.path()).unwrap();
                f.set_modified(t).unwrap();
            }
        }
    }
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    age(d.path().parent().unwrap(), t);
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SYS-BRK-1")).unwrap();
    let top = app.ws.project().model.root.clone();
    for (k, value) in ["draft", "review", "draft", "approved"]
        .into_iter()
        .enumerate()
    {
        let runs = tyr_core::check::runs(&top);
        let i = app.ws.resolve("SW-BRK-1").unwrap();
        let e = app::FieldEdit {
            item: "SW-BRK-1".into(),
            name: "SW-BRK-1".into(),
            hash: app.ws.item(i).hash(),
            field: "status".into(),
            markdown: false,
            value: String::new(),
        };
        let said = app.write_field(&e, value, None);
        assert!(said.contains("status"), "{said}");
        if k > 0 {
            assert_eq!(tyr_core::check::runs(&top) - runs, 1, "{value}");
        }
        let fresh = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
        let options = app.check.options.clone();
        let shown = check::Check::compute(&fresh, &app.scope, &app.scope_paths, &options);
        assert_eq!(format!("{:?}", app.check), format!("{:?}", shown));
    }
}

/// <tyr-item id="2028b6ff-2007-40e9-a3d5-f81a51bcde8c" type="unittest">
/// A field's value saved in the editor as Latin-1, which tyr cannot read, stays in its file
/// byte for byte, and the error names the file.
/// <tyr-link type="verifies" target="d06dae5f-4f77-4eb9-ae8a-f84a76a2dbe9"></tyr-link>
/// </tyr-item>
#[test]
fn a_value_that_cannot_be_read_stays_in_its_file() {
    let e = app::FieldEdit {
        item: "SW-BRK-2".into(),
        name: "latin".into(),
        hash: String::new(),
        field: "rationale".into(),
        markdown: true,
        value: "Old.".into(),
    };
    let typed: &[u8] = b"Gr\xfcn.\n";
    let mut file = None;
    let said = crate::tui::edit_in_editor(&e, |p| {
        file = Some(p.to_path_buf());
        Ok(std::fs::write(p, typed)?)
    });
    let (said, file) = (said.unwrap_err().to_string(), file.unwrap());
    assert!(said.contains(&*file.to_string_lossy()), "{said}");
    assert_eq!(std::fs::read(&file).unwrap(), typed);
    std::fs::remove_file(&file).unwrap();
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// Run git in `dir` without the user's or system's configuration or git's
/// environment (`GIT_DIR`, …); false when it fails or git is missing.
fn git(dir: &Path, args: &[&str]) -> bool {
    tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Press a key, and read what the view then waits for, as the event loop does.
fn press(app: &mut App, c: KeyCode) {
    if app.handle_key(key(c)) == Action::Load {
        app.load();
    }
}

/// Change setting `c` of the view menu (`z`), and read what the view then waits for.
fn view(app: &mut App, c: char) {
    press(app, KeyCode::Char('z'));
    assert!(matches!(app.mode, Mode::View(_)), "{}", app.status);
    press(app, KeyCode::Char(c));
}

/// Press a key with modifiers, and read what the view then waits for.
fn press_key(app: &mut App, k: KeyEvent) {
    if app.handle_key(k) == Action::Load {
        app.load();
    }
}

/// The Log perspective's state, or why it is not shown.
fn hist(app: &App) -> &super::log::History {
    app.history()
        .unwrap_or_else(|| panic!("not in the Log perspective: {}", app.status))
}

fn diff_of(app: &App) -> &super::diff::DiffView {
    &hist(app).diff
}

/// Choose the quick filter whose label starts with `text`.
fn pick_quick(app: &mut App, text: &str) {
    app.handle_key(key(KeyCode::Char('f')));
    assert!(matches!(app.mode, Mode::QuickFilter(_)));
    typed(app, text);
    app.handle_key(key(KeyCode::Enter));
}

/// The log's rows: the commit's summary, or `uncommitted`, and how many items each
/// changed.
fn log_rows(app: &App) -> Vec<String> {
    hist(app)
        .log
        .rows
        .iter()
        .map(|r| match &r.commit {
            Some(c) => format!("{} {}", c.summary, r.changed.len()),
            None => format!("uncommitted {}", r.changed.len()),
        })
        .collect()
}

/// The example in a git repository: SYS-BRK-1 added in "First", its text and status
/// changed in "Second", and its text changed again without a commit. `None` when git
/// is missing.
fn with_history() -> Option<(Example, App)> {
    let (d, mut app) = example();
    let p = d.path().to_path_buf();
    if !git(&p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let file = p.join("requirements/system/brake.md");
    let edit = |from: &str, to: &str| {
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(&file, text.replacen(from, to, 1)).unwrap();
    };
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    assert!(git(&p, &["init", "-q"]));
    assert!(git(&p, &["add", "-A"]));
    assert!(git(&p, &["commit", "-qm", "First"]));
    edit("when the driver presses", "as soon as the driver presses");
    edit(
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    assert!(git(&p, &["commit", "-qam", "Second"]));
    edit("as soon as the driver presses", "once the driver presses");
    app.reload().unwrap();
    Some((d, app))
}

/// <tyr-item id="e5018e8b-b5eb-4e2a-ab6a-c783dd442612" type="unittest">
/// The Review perspective counts a link the external project writes to an item here
/// that waits for review there, with the command that opens it there: under "Nothing to
/// review." and, once this project has links to review, below its list, or below the
/// panes when the list is hidden.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// <tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"></tyr-link>
/// </tyr-item>
#[test]
fn review_counts_an_externals_links_here() {
    use super::app::Perspective;
    let (d, mut app) = example();
    let ext = d.path().parent().unwrap().join("brake-customer-reqs");
    let model = ext.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let more = concat!(
        "externals:\n  - id: tyr/brake-example\n    path: ../brake\n",
        "links:\n  - name: allocated_to\n    from: customer_req\n",
        "    to: tyr/brake-example:sys_req\n    review: true\n",
    );
    std::fs::write(&model, text + more).unwrap();
    // Written without a fingerprint: unreviewed.
    let cus = ext.join("requirements/customer.md");
    let text = std::fs::read_to_string(&cus).unwrap();
    let link = "<tyr-link type=\"allocated_to\" project=\"tyr/brake-example\" \
                target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n</tyr-item>";
    std::fs::write(&cus, text.replacen("</tyr-item>", link, 1)).unwrap();
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.perspective, Perspective::Review);
    app.load();
    let flat = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = screen(&app, 160, 40);
    assert!(s.contains("Nothing to review."), "{s}");
    let words = "1 link from tyr/brake-customer-reqs waits for review there";
    assert!(flat(s.replace('│', " ")).contains(words), "{s}");
    assert!(s.contains("--list --tui`)"), "{s}");

    // With links here: below the list.
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    let text = text.replacen("when the driver presses", "once the driver presses", 1);
    std::fs::write(&sys, text).unwrap();
    app.reload().unwrap();
    app.load();
    let s = screen(&app, 160, 40);
    assert!(
        !s.contains("Nothing to review.") && s.contains("2 links to review"),
        "{s}"
    );
    let left: String = (s.lines())
        .map(|l| l.chars().take(48).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(flat(left.replace('│', " ")).contains(words), "{s}");
    // The list hidden (under 120 columns at start): below the panes.
    press(&mut app, KeyCode::Char('t'));
    let s = screen(&app, 100, 30);
    assert!(s.contains("SW-BRK-1"), "{s}");
    assert!(flat(s.clone()).contains(words), "{s}");
}

/// <tyr-item id="46aa7904-28c7-454c-a1e3-ea74f5be3f57" type="unittest">
/// In the Review perspective a suspect link to an item of another project in the same
/// repository shows what changed in it since the reviewed commit, read through that
/// repository, as for a target of this project.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn review_external_target_diffed() {
    use super::app::Perspective;
    let (d, mut app) = example();
    let p = d.path().to_path_buf();
    let top = p.parent().unwrap().to_path_buf();
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    assert!(git(&top, &["init", "-q"]));
    assert!(git(&top, &["add", "-A"]));
    assert!(git(&top, &["commit", "-qm", "First"]));
    let cus = top.join("brake-customer-reqs/requirements/customer.md");
    let text = std::fs::read_to_string(&cus).unwrap();
    assert!(text.contains("150 ms"));
    std::fs::write(&cus, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&top, &["commit", "-qam", "Amend"]));
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.perspective, Perspective::Review);
    app.load();
    let s = screen(&app, 160, 40);
    assert!(s.contains("CUS-BRK-2 changed (suspect)"), "{s}");
    assert!(s.contains("╭ CUS-BRK-2 since"), "{s}");
    assert!(s.contains("150 ms") && s.contains("120 ms"), "{s}");
}

/// <tyr-item id="937e3ac5-e075-47b6-894a-eac6291c8514" type="unittest">
/// In the Review perspective a suspect link to an item of another project that is in
/// no repository, from a project with version control, shows the target as it is now
/// under the reason that there is no version control, not that the version reviewed
/// is missing from the history.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn review_external_target_without_history() {
    use tyr_core::api::review::{NO_VCS, NOT_IN_HISTORY};
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let top = d.path().parent().unwrap();
    let cus = top.join("brake-customer-reqs/requirements/customer.md");
    let text = std::fs::read_to_string(&cus).unwrap();
    assert!(text.contains("150 ms"));
    std::fs::write(&cus, text.replacen("150 ms", "120 ms", 1)).unwrap();
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('5'));
    // The last row: SYS-BRK-1's link to CUS-BRK-2.
    press(&mut app, KeyCode::Char('G'));
    app.load();
    let s = screen(&app, 160, 40);
    assert!(s.contains("╭ CUS-BRK-2  rendered"), "{s}");
    assert!(s.contains(NO_VCS) && !s.contains(NOT_IN_HISTORY), "{s}");
    assert!(s.contains("120 ms"), "{s}");
}

/// <tyr-item id="0796b29c-28ad-4124-a758-2b90bbe62941" type="unittest">
/// In the Review perspective `d` on a link to an item of another project goes by
/// whether that item has a history, not by this project's version control: for one in
/// no repository it says there is none, also when this project has version control;
/// for one in a repository of its own it says where its log is, also when this
/// project has none.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn review_log_of_an_external_target() {
    use super::app::Perspective;
    // The last row: the link to CUS-BRK-2, changed since its review.
    let to_customer = |d: &Example, app: &mut App| {
        let top = d.path().parent().unwrap();
        let cus = top.join("brake-customer-reqs/requirements/customer.md");
        let text = std::fs::read_to_string(&cus).unwrap();
        assert!(text.contains("150 ms"));
        std::fs::write(&cus, text.replacen("150 ms", "120 ms", 1)).unwrap();
        app.reload().unwrap();
        press(app, KeyCode::Char('5'));
        press(app, KeyCode::Char('G'));
        app.load();
        let s = screen(app, 160, 40);
        assert!(s.contains("satisfies → CUS-BRK-2"), "{s}");
        press(app, KeyCode::Char('d'));
        assert_eq!(app.perspective, Perspective::Review);
    };
    // This project with version control, the customer's in no repository.
    let Some((d, mut app)) = with_history() else {
        return;
    };
    to_customer(&d, &mut app);
    assert!(
        app.status.starts_with("CUS-BRK-2 has no history: project ")
            && app.status.contains("has no version control"),
        "{}",
        app.status
    );
    drop(app);
    // This project without, the customer's in a repository of its own.
    let (d, mut app) = example();
    let cus = d.path().parent().unwrap().join("brake-customer-reqs");
    let model = std::fs::read_to_string(cus.join("tyr-model.yaml")).unwrap();
    std::fs::write(cus.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    assert!(git(&cus, &["init", "-q"]));
    assert!(git(&cus, &["add", "-A"]));
    assert!(git(&cus, &["commit", "-qm", "First"]));
    to_customer(&d, &mut app);
    assert!(
        app.status.contains("run `tyr log CUS-BRK-2` there"),
        "{}",
        app.status
    );
}

/// <tyr-item id="b8cd6b99-d34e-4eb3-8e75-bb95200ce299" type="unittest">
/// The Log of an item whose place in its document changed lists the commits that changed
/// the item and no uncommitted changes, before and after the move is committed.
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn log_of_an_item_moved_in_its_document() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let p = d.path();
    assert!(git(p, &["commit", "-qam", "Third"]));
    // Its lines go to the end of the document as they are.
    let file = p.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let first = text.find("```xml tyr\n<tyr-item id=\"7712bd70").unwrap();
    let close = "</tyr-item>\n```\n";
    let last = first + text[first..].find(close).unwrap() + close.len();
    let moved = format!(
        "{}{}\n{}",
        &text[..first],
        &text[last..],
        &text[first..last]
    );
    std::fs::write(&file, moved).unwrap();
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('7'));
    let rows = ["Third 0", "Second 0", "First 0"];
    assert_eq!(log_rows(&app), rows);
    assert!(git(p, &["commit", "-qam", "Move"]));
    app.reload().unwrap();
    assert_eq!(log_rows(&app), rows);
}

/// <tyr-item id="c60fff07-985f-4d3d-946a-1184916f2cd5" type="unittest">
/// The Log perspective: not there without version control; the focused item's
/// commits with a row for uncommitted changes, the selected commit over what it
/// changed; switching to all items, with the items each commit changed stacked in the
/// diff and listed in the commit pane, which scrolls the diff to one and goes to it;
/// the log of the tree's scope; the log of
/// all items for an external item; kept as it was when the perspective is left and
/// entered again; the panes as drawn, the log hidden with t.
/// <tyr-link type="verifies" target="0edd2537-b09a-4ef1-a304-ecf0f67f3f43"></tyr-link>
/// </tyr-item>
#[test]
fn log_perspective() {
    use super::app::Perspective;
    use super::log::{LogView, Pane as LogPane, Subject};
    let (_d, mut app) = example();
    for k in ['6', 'd'] {
        press(&mut app, KeyCode::Char(k));
        assert_eq!(app.perspective, Perspective::Browse);
        assert!(
            app.status.contains("needs version control"),
            "{}",
            app.status
        );
    }
    let s = screen(&app, 140, 30);
    assert!(s.contains("4 Check") && !s.contains("7 Log"), "{s}");
    let Some((_d, mut app)) = with_history() else {
        return;
    };

    // The number opens it; L does not.
    press(&mut app, KeyCode::Char('L'));
    assert_eq!(app.perspective, Perspective::Browse);
    // The focused item: uncommitted changes, then its commits, newest first.
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(log_rows(&app), ["uncommitted 0", "Second 0", "First 0"]);
    let s = screen(&app, 140, 36);
    assert!(s.contains("6 Impact (1)") && s.contains("7 Log"), "{s}");
    assert!(
        s.contains("Log of SYS-BRK-1") && s.contains("z a: all items"),
        "{s}"
    );
    assert!(
        s.contains("Uncommitted changes") && s.contains("Second"),
        "{s}"
    );
    assert!(s.contains("Diff: uncommitted changes"), "{s}");
    assert!(
        s.contains("the item did not change") || s.contains("1 item changed"),
        "{s}"
    );
    // The commit pane is above the diff, beside the log.
    let at = |s: &str, t: &str| {
        s.lines()
            .enumerate()
            .find_map(|(y, l)| l.find(t).map(|x| (y, l[..x].chars().count())))
            .unwrap_or_else(|| panic!("no {t}: {s}"))
    };
    let (log_y, log_x) = at(&s, "Log of");
    let (commit_y, commit_x) = at(&s, "Uncommitted changes ─");
    let (diff_y, diff_x) = at(&s, "Diff:");
    assert!(
        log_y == commit_y && commit_x > log_x && diff_y > commit_y,
        "{s}"
    );
    assert_eq!(diff_x, commit_x, "{s}");
    press(&mut app, KeyCode::Down);
    let s = screen(&app, 140, 36);
    assert!(
        s.contains(" Commit ") && s.contains("Second") && s.contains("tyr"),
        "{s}"
    );
    assert!(s.contains("Diff: commit "), "{s}");

    // All items: each commit with the items it changed.
    view(&mut app, 'a');
    assert_eq!(hist(&app).log.subject, Subject::Project);
    let all = log_rows(&app);
    assert_eq!(all[..2], ["uncommitted 1", "Second 1"]);
    assert!(
        all[2].starts_with("First ") && all[2] != "First 1",
        "{all:?}"
    );
    let s = screen(&app, 140, 36);
    assert!(
        s.contains("Log: all items") && s.contains("z a: this item"),
        "{s}"
    );
    assert!(s.contains("modified   SYS-BRK-1"), "{s}");
    // Help opens over the perspective, its section first, and returns to it.
    press(&mut app, KeyCode::Char('?'));
    assert!(matches!(app.mode, Mode::Help));
    let s = screen(&app, 140, 60);
    assert!(s.contains("│Log (needs vcs"), "{s}");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.perspective, Perspective::Log);

    // The first commit added several items: stacked in the diff, listed in the
    // commit pane, which scrolls the diff to one of them and goes to it.
    press(&mut app, KeyCode::End);
    let n = diff_of(&app).result.as_ref().unwrap().items.len();
    assert!(n > 2, "{n}");
    let s = screen(&app, 140, 36);
    assert!(s.contains(&format!("{n} items changed:")), "{s}");
    let starts = super::diff::lines(diff_of(&app), diff_of(&app).seen.get().0).starts;
    assert_eq!(starts.len(), n);
    press(&mut app, KeyCode::Tab);
    assert_eq!(hist(&app).pane, LogPane::Commit);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(hist(&app).item_sel, 2);
    let max = diff_of(&app).seen.get().1;
    assert_eq!(diff_of(&app).scroll, starts[2].min(max));
    let want = diff_of(&app).result.as_ref().unwrap().items[2]
        .item
        .id
        .clone();
    // Keys of browsing that move the focus or change the hidden tree do nothing here.
    let focus = app.focus;
    for k in [KeyCode::Char('f'), KeyCode::Char('P'), KeyCode::Backspace] {
        press(&mut app, k);
        assert!(matches!(app.mode, Mode::Browse), "{k:?}");
        assert_eq!(app.focus, focus, "{k:?}");
    }
    // d: the selected item in its own log, the same commit compared.
    let commit = diff_of(&app).versions.clone();
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(hist(&app).log.subject, Subject::Item(want.clone()));
    assert_eq!(diff_of(&app).versions, commit);
    view(&mut app, 'a');
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Browse);
    assert_eq!(app.focused_id().as_deref(), Some(want.as_str()));

    // The log is kept as it was when the perspective is entered again.
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(hist(&app).log.subject, Subject::Project);
    assert_eq!(hist(&app).log.selected, 2);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);

    // Another item: its own log; m and back.
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('m'));
    app.hist = None;
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(log_rows(&app), ["First 0"]);
    view(&mut app, 'a');
    view(&mut app, 'a');
    assert_eq!(log_rows(&app), ["First 0"]);
    // Hidden log: the commit and diff take the width; t shows it again.
    press(&mut app, KeyCode::Char('t'));
    assert!(!app.tree.visible);
    assert_eq!(hist(&app).pane, LogPane::Diff);
    let s = screen(&app, 120, 30);
    assert!(!s.contains("Log of") && s.contains("Diff: commit"), "{s}");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('t'));
    assert!(app.tree.visible);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);

    // All items: nothing to switch to.
    let mut v = LogView::new(Subject::Project, None);
    v.load(&app.ws, &[]).unwrap();
    assert!(!v.switch(), "no item to switch to");

    // The log is limited to the tree's scope.
    app.set_scope(&["requirements/software".to_string()])
        .unwrap();
    app.focus = None;
    app.hist = None;
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(log_rows(&app).len(), 1);
    let s = screen(&app, 120, 30);
    assert!(s.contains("Log: requirements/software/"), "{s}");
    view(&mut app, 'a');
    assert!(
        app.status.contains("no item of this project"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Esc);

    // An item of an external project: the log of all items, saying why.
    app.set_scope(&[]).unwrap();
    app.focus_key_for_test("CUS-BRK-1");
    app.hist = None;
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(hist(&app).log.subject, Subject::Project);
    assert!(
        app.status.contains("tyr/brake-customer-reqs"),
        "{}",
        app.status
    );
}

/// <tyr-item id="5d8a2c47-93e1-4b6f-a0d5-7c1e9b3f6a28" type="unittest">
/// The Log reads the history a page at a time: moving past the last row adds the next
/// page, which that row names with how far back it read; a page that found no commit
/// says so and the same key reads on; the beginning of the history ends it; a rescan
/// keeps the pages read and the selection on its commit, a mark on uncommitted
/// changes that are gone goes, and a new commit reads the first page again, the
/// marked commit kept as the version compared with.
/// <tyr-link type="verifies" target="0edd2537-b09a-4ef1-a304-ecf0f67f3f43"></tyr-link>
/// </tyr-item>
#[test]
fn log_reads_older_history_a_page_at_a_time() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let p = d.path().to_path_buf();
    // Second, then a commit that changed no item, then Third (the uncommitted edit).
    std::fs::write(p.join("notes.txt"), "1\n").unwrap();
    assert!(git(&p, &["add", "notes.txt"]));
    assert!(git(&p, &["commit", "-qm", "Notes"]));
    assert!(git(&p, &["commit", "-qam", "Third"]));
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('7'));
    view(&mut app, 'a');
    // Pages of one commit, looking at one commit of the history each.
    let h = app.hist.as_mut().unwrap();
    h.log.page = (1, 1);
    h.log.rows.clear();
    h.log.added = None;
    h.log.loading = true;
    app.load();
    assert_eq!(log_rows(&app), ["Third 1"]);
    assert!(hist(&app).log.more());
    let s = screen(&app, 140, 30);
    assert!(s.contains("↓ older history (read back to 20"), "{s}");
    // Notes changed no item: the page adds nothing, and says so.
    press(&mut app, KeyCode::Down);
    assert_eq!(log_rows(&app), ["Third 1"]);
    assert!(
        app.status
            .contains("no older commit changed an item back to 20")
            && app.status.contains("↓ reads on"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(log_rows(&app), ["Third 1", "Second 1"]);
    assert_eq!(hist(&app).log.selected, 1);
    press(&mut app, KeyCode::Down);
    let rows = log_rows(&app);
    assert!(rows.len() == 3 && rows[2].starts_with("First "), "{rows:?}");
    assert!(!hist(&app).log.more());
    let s = screen(&app, 140, 30);
    assert!(!s.contains("older history"), "{s}");
    press(&mut app, KeyCode::Down);
    assert_eq!(hist(&app).log.selected, 2);
    // A rescan: the pages stay, the uncommitted changes come first, First stays
    // selected.
    let file = p.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        text.replacen("once the driver presses", "when the driver presses", 1),
    )
    .unwrap();
    app.reload().unwrap();
    app.load();
    let rows = log_rows(&app);
    assert_eq!(rows[..3], ["uncommitted 1", "Third 1", "Second 1"]);
    assert_eq!(rows.len(), 4);
    assert_eq!(hist(&app).log.selected, 3);
    // The uncommitted changes undone: their row goes, and a mark on it with it.
    app.hist.as_mut().unwrap().log.mark = Some(0);
    assert!(git(
        &p,
        &["checkout", "-q", "--", "requirements/system/brake.md"]
    ));
    app.reload().unwrap();
    app.load();
    assert_eq!(log_rows(&app).len(), 3);
    assert_eq!((hist(&app).log.selected, hist(&app).log.mark), (2, None));
    // A new commit: the first page again; the marked commit, no longer read, stays
    // the version compared with.
    let second = hist(&app).log.rev(1).unwrap();
    app.hist.as_mut().unwrap().log.mark = Some(1);
    std::fs::write(
        &file,
        text.replacen("once the driver presses", "when the driver presses", 1),
    )
    .unwrap();
    assert!(git(&p, &["commit", "-qam", "Fourth"]));
    app.reload().unwrap();
    app.load();
    assert_eq!(log_rows(&app), ["Fourth 1"]);
    assert!(hist(&app).log.more());
    assert_eq!(hist(&app).log.mark, None);
    assert_eq!(hist(&app).log.base.as_deref(), Some(second.as_str()));
}

/// <tyr-item id="e4be3c11-ca66-49b5-9ace-75576d55e635" type="unittest">
/// The diff in the Log perspective: refused for an external item; the focused item's
/// uncommitted changes side by side, inline when narrow or chosen; stepping to older
/// and newer versions from any pane; the last commit for an item with no uncommitted
/// change, with a note; hiding parts, ignoring whitespace, jumping between changes and
/// scrolling in the diff pane; help and back.
/// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
/// </tyr-item>
#[test]
fn diff_in_log() {
    use super::app::Perspective;
    use super::diff::Versions;
    let Some((_d, mut app)) = with_history() else {
        return;
    };

    // Uncommitted changes of the focused item, side by side on a wide screen.
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(diff_of(&app).versions, Versions::WorkingTree);
    assert_eq!(hist(&app).log.selected, 0);
    let s = screen(&app, 180, 40);
    assert!(
        s.contains("Diff: uncommitted changes") && s.contains("side by side (s)"),
        "{s}"
    );
    assert!(
        s.contains("modified  SYS-BRK-1") && s.contains("working tree"),
        "{s}"
    );
    let row = s
        .lines()
        .find(|l| l.contains("- The brake controller"))
        .unwrap_or_else(|| panic!("{s}"));
    let (left, right) = row.split_once(" │ ").unwrap();
    assert!(left.contains("as soon as"), "{row}");
    assert!(
        right.contains("+ The brake controller") && right.contains("once the"),
        "{row}"
    );
    assert!(!s.contains("Fields"), "no field changed: {s}");
    // The changed words stand out on both sides.
    let v = diff_of(&app);
    let drawn = super::diff::lines(v, 150);
    use ratatui::style::Modifier;
    let marked: Vec<String> = drawn
        .lines
        .iter()
        .flat_map(|l| l.spans.iter())
        .filter(|sp| sp.style.add_modifier.contains(Modifier::REVERSED))
        .map(|sp| sp.content.trim().to_string())
        .collect();
    assert_eq!(marked, ["as soon as", "once"]);

    // Inline when narrow, or when chosen.
    let s = screen(&app, 110, 40);
    assert!(s.contains("inline (s)"), "{s}");
    assert!(
        s.contains("- The brake controller") && s.contains("+ The brake controller"),
        "{s}"
    );
    screen(&app, 180, 40);
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(diff_of(&app).side_by_side, Some(false));
    assert!(screen(&app, 180, 40).contains("inline (s)"));
    press(&mut app, KeyCode::Char('s'));
    assert!(screen(&app, 180, 40).contains("side by side (s)"));

    // Older versions: the second commit also changed a field; the first added it.
    press(&mut app, KeyCode::Char('<'));
    assert!(matches!(diff_of(&app).versions, Versions::Commit(_)));
    assert_eq!(hist(&app).log.selected, 1);
    let s = screen(&app, 180, 40);
    assert!(s.contains("Diff: commit ") && s.contains("Second"), "{s}");
    assert!(
        s.contains("Fields") && s.contains("~ status: approved → review"),
        "{s}"
    );
    // z x hides the text from any pane; t hides the log, never the text.
    assert_eq!(hist(&app).pane, super::log::Pane::Log);
    view(&mut app, 'x');
    let s = screen(&app, 180, 40);
    assert!(s.contains("hidden: text") && !s.contains("Text"), "{s}");
    view(&mut app, 'x');
    press(&mut app, KeyCode::Char('t'));
    assert!(!app.tree.visible && diff_of(&app).show.text);
    press(&mut app, KeyCode::Char('t'));
    assert!(app.tree.visible);
    // z f z l z x hide parts in the diff pane too.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(hist(&app).pane, super::log::Pane::Diff);
    view(&mut app, 'f');
    let s = screen(&app, 180, 40);
    assert!(
        !s.contains("~ status") && s.contains("hidden: fields"),
        "{s}"
    );
    view(&mut app, 'f');
    press(&mut app, KeyCode::Char('<'));
    let s = screen(&app, 180, 40);
    assert!(
        s.contains("added  SYS-BRK-1") && s.contains("+ satisfies → CUS-BRK-1"),
        "{s}"
    );
    assert!(s.contains("[tyr/brake-customer-reqs]"), "{s}");
    press(&mut app, KeyCode::Char('<'));
    assert!(app.status.contains("oldest"), "{}", app.status);
    press(&mut app, KeyCode::Char('>'));
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(diff_of(&app).versions, Versions::WorkingTree);
    press(&mut app, KeyCode::Char('>'));
    assert!(app.status.contains("newest"), "{}", app.status);

    // Jump between changes and scroll, within what is drawn.
    screen(&app, 180, 12);
    assert!(diff_of(&app).seen.get().1 > 0);
    press(&mut app, KeyCode::Char('n'));
    let at = diff_of(&app).scroll;
    assert!(at > 0);
    press(&mut app, KeyCode::Char('n'));
    assert!(
        app.status.contains("no change further down"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::End);
    assert_eq!(diff_of(&app).scroll, diff_of(&app).seen.get().1);
    press(&mut app, KeyCode::Char('N'));
    assert!(diff_of(&app).scroll <= at);
    press(&mut app, KeyCode::Home);
    assert_eq!(diff_of(&app).scroll, 0);

    // Whitespace is ignored on request; help opens over the perspective.
    view(&mut app, 'w');
    assert!(diff_of(&app).ignore_whitespace);
    assert!(screen(&app, 180, 40).contains("whitespace ignored"));
    press(&mut app, KeyCode::Char('?'));
    assert!(matches!(app.mode, Mode::Help));
    press(&mut app, KeyCode::Char('q'));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.perspective, Perspective::Log);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);

    // No uncommitted change: the last commit that changed the item.
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('d'));
    let v = diff_of(&app);
    assert!(matches!(v.versions, Versions::Commit(_)));
    assert!(v.note.contains("no uncommitted changes"), "{}", v.note);
    let s = screen(&app, 180, 40);
    assert!(s.contains("added  SW-BRK-1") && s.contains("First"), "{s}");
    // The diff pane's choices stay for the next diff.
    assert!(diff_of(&app).ignore_whitespace);
    // Esc goes back one level; q quits from any perspective.
    assert_eq!(app.handle_key(key(KeyCode::Esc)), Action::None);
    assert_eq!(app.perspective, Perspective::Browse);
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(app.handle_key(key(KeyCode::Char('q'))), Action::Quit);
    press(&mut app, KeyCode::Esc);

    // An item of another project is compared there.
    app.focus_key_for_test("CUS-BRK-1");
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.perspective, Perspective::Browse);
    assert!(
        app.status.contains("tyr/brake-customer-reqs"),
        "{}",
        app.status
    );
}

/// <tyr-item id="a58d007c-12b8-497a-a8bc-3319c1f789df" type="unittest">
/// The text in the Log's diff compared as rendered: by default, no Markdown syntax
/// shown, the changed words marked, the title saying so; v switching to the plain
/// text and back from any pane, the same setting as the item pane's; inline, and n to
/// the change; a change only to the Markdown said to be one, and shown in plain.
/// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
/// </tyr-item>
#[test]
fn diff_rendered_in_log() {
    use ratatui::style::Modifier;
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let marked = |app: &App| -> Vec<String> {
        super::diff::lines(diff_of(app), 150)
            .lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .filter(|sp| sp.style.add_modifier.contains(Modifier::REVERSED))
            .map(|sp| sp.content.trim().to_string())
            .collect()
    };

    // Rendered by default: the heading and the alert as the item pane shows them.
    press(&mut app, KeyCode::Char('d'));
    assert!(diff_of(&app).rendered);
    let s = screen(&app, 180, 40);
    assert!(s.contains("rendered (v)"), "{s}");
    assert!(s.contains("Brake on pedal press"), "{s}");
    assert!(!s.contains("### Brake") && !s.contains("[!note]"), "{s}");
    let row = s
        .lines()
        .find(|l| l.contains("- The brake controller"))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(row.contains(" │ + The brake controller"), "{row}");
    assert_eq!(marked(&app), ["as soon as", "once"]);

    // v: the text as written, here and in the item pane; and back, from the log pane.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(hist(&app).pane, super::log::Pane::Diff);
    press(&mut app, KeyCode::Char('v'));
    assert!(!app.rendered && !diff_of(&app).rendered);
    assert_eq!(app.status, "text: plain");
    let s = screen(&app, 180, 40);
    assert!(
        s.contains("plain (v)") && s.contains("### Brake on pedal press"),
        "{s}"
    );
    assert_eq!(marked(&app), ["as soon as", "once"]);
    press(&mut app, KeyCode::Tab);
    assert_eq!(hist(&app).pane, super::log::Pane::Log);
    press(&mut app, KeyCode::Char('v'));
    assert!(app.rendered && diff_of(&app).rendered);
    assert!(screen(&app, 180, 40).contains("rendered (v)"));

    // Inline, and n to the change.
    let s = screen(&app, 90, 40);
    assert!(s.contains("inline (s)"), "{s}");
    let old = s.lines().position(|l| l.contains("- The brake controller"));
    let new = s.lines().position(|l| l.contains("+ The brake controller"));
    assert!(old.is_some() && old < new, "{s}");
    screen(&app, 90, 10);
    assert_eq!(diff_of(&app).scroll, 0);
    press(&mut app, KeyCode::Char('n'));
    assert!(diff_of(&app).scroll > 0);
    let s = screen(&app, 90, 10);
    assert!(s.contains("- The brake controller"), "{s}");
    press(&mut app, KeyCode::Esc);

    // Only the Markdown changed: nothing to show rendered, but in plain.
    let file = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("**shall**", "__shall__", 1)).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char('d'));
    let s = screen(&app, 180, 40);
    assert!(s.contains("modified  SYS-BRK-2"), "{s}");
    assert!(
        s.contains("only the Markdown changed, not what it shows: press v for the plain text"),
        "{s}"
    );
    // Narrow, the note wraps and still names the key.
    let s = screen(&app, 70, 40);
    assert!(s.contains("press v for the plain text"), "{s}");
    assert!(!s.contains("+ The brake controller"), "{s}");
    press(&mut app, KeyCode::Char('v'));
    let s = screen(&app, 180, 40);
    assert!(s.contains("+ The brake controller __shall__"), "{s}");
}

/// <tyr-item id="293f715b-19b6-4526-926a-db11901faef1" type="unittest">
/// The Log's diff compared by words: z W from any pane, the title saying so; side by
/// side the removed words marked left and the added right; inline one running text
/// with the removed words struck through; n to the change; a paragraph only re-wrapped
/// is no change, said with the key to compare by lines; the choice kept for the next
/// diff.
/// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
/// </tyr-item>
#[test]
fn diff_words_in_log() {
    use ratatui::style::Modifier;
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let styled = |app: &App, m: Modifier| -> Vec<String> {
        super::diff::lines(diff_of(app), 150)
            .lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .filter(|sp| sp.style.add_modifier.contains(m))
            .map(|sp| sp.content.trim().to_string())
            .collect()
    };

    // By lines to start with; z W in the log pane compares by words.
    press(&mut app, KeyCode::Char('d'));
    assert!(screen(&app, 180, 40).contains("lines (z W)"));
    assert_eq!(hist(&app).pane, super::log::Pane::Log);
    view(&mut app, 'W');
    assert!(diff_of(&app).words);
    assert!(app.status.contains("compared by words"), "{}", app.status);
    let s = screen(&app, 180, 40);
    assert!(s.contains("side by side (s)  words (z W)"), "{s}");
    assert_eq!(styled(&app, Modifier::REVERSED), ["as soon as", "once"]);

    // Inline: one running text, the removed words struck through.
    press(&mut app, KeyCode::Char('s'));
    let s = screen(&app, 180, 40);
    assert!(s.contains("inline (s)  words (z W)"), "{s}");
    assert!(
        s.contains("~ The brake controller shall apply the brakes as soon as once the"),
        "{s}"
    );
    assert_eq!(styled(&app, Modifier::CROSSED_OUT), ["as soon as"]);
    screen(&app, 90, 10);
    press(&mut app, KeyCode::Char('n'));
    assert!(diff_of(&app).scroll > 0);
    assert!(screen(&app, 90, 10).contains("~ The brake controller"));

    // Back to lines, and to words again.
    view(&mut app, 'W');
    assert!(screen(&app, 180, 40).contains("lines (z W)"));
    assert_eq!(app.status, "compared by lines");
    view(&mut app, 'W');
    press(&mut app, KeyCode::Esc);

    // A paragraph only re-wrapped: no word changed, plain or rendered.
    let file = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        text.replacen("switch on the brake light", "switch on\nthe brake light", 1),
    )
    .unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char('d'));
    // The choice is kept for the next diff.
    assert!(diff_of(&app).words);
    let s = screen(&app, 180, 40);
    assert!(
        s.contains("only the Markdown or line breaks changed: press v for the plain text, z W"),
        "{s}"
    );
    // Narrow, the title keeps the choices and drops the versions.
    let s = screen(&app, 100, 30);
    assert!(s.contains("words (z W)  rendered (v)"), "{s}");
    press(&mut app, KeyCode::Char('v'));
    let s = screen(&app, 180, 40);
    assert!(
        s.contains("modified  SYS-BRK-2") && s.contains("plain (v)"),
        "{s}"
    );
    assert!(
        s.contains("only line breaks or spacing changed: press z W to compare by lines"),
        "{s}"
    );
    view(&mut app, 'W');
    let s = screen(&app, 180, 40);
    assert!(
        s.contains("- The brake controller **shall** switch on the brake"),
        "{s}"
    );
}

/// <tyr-item id="832fe3dc-597e-467f-bb55-8b7b186710a0" type="unittest">
/// Choosing the versions in the log: the selected commit's change; a marked version
/// compared with the selected one, the older as base, as either moves; the mark moved
/// with J and K and shift+arrows; the mark removed with m and esc; marking in the
/// log of all items; a version that is not in the log (Impact's base, `tyr diff
/// --base`) kept as the old version; Impact's d opening the Log.
/// <tyr-link type="verifies" target="495db402-f27f-4187-9e2b-09ca68984f35"></tyr-link>
/// </tyr-item>
#[test]
fn log_marks_versions() {
    use super::app::Perspective;
    use super::diff::{DiffView, Versions};
    use super::log::Subject;
    let shift = |c| KeyEvent::new(c, KeyModifiers::SHIFT);
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    press(&mut app, KeyCode::Char('7'));
    let log = &hist(&app).log;
    assert_eq!(log.rows.len(), 3);
    let second = log.rev(1).unwrap();
    let first = log.rev(2).unwrap();
    let versions = |app: &App| diff_of(app).versions.clone();

    // The selected commit's change.
    press(&mut app, KeyCode::Down);
    assert_eq!(versions(&app), Versions::Commit(second.clone()));
    assert!(screen(&app, 160, 40).contains("~ status: approved → review"));

    // A mark: the marked and the selected versions, the older as base.
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(hist(&app).log.mark, Some(1));
    assert!(app.status.contains("marked"), "{}", app.status);
    assert!(screen(&app, 160, 30).contains("● "));
    press(&mut app, KeyCode::Down);
    assert_eq!(
        versions(&app),
        Versions::Range {
            base: first.clone(),
            head: Some(second.clone()),
        }
    );
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("Two versions") && s.contains("1 commit after the old version"),
        "{s}"
    );
    assert!(s.contains("~ status: approved → review"), "{s}");
    press(&mut app, KeyCode::Home);
    assert_eq!(
        versions(&app),
        Versions::Range {
            base: second.clone(),
            head: None,
        }
    );
    // The mark moves too.
    press_key(&mut app, shift(KeyCode::Down));
    assert_eq!(hist(&app).log.mark, Some(2));
    assert_eq!(
        versions(&app),
        Versions::Range {
            base: first.clone(),
            head: None,
        }
    );
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("working tree") && s.contains("once the driver"),
        "{s}"
    );
    press(&mut app, KeyCode::Char('K'));
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(hist(&app).log.mark, Some(0));
    assert_eq!(
        versions(&app),
        Versions::WorkingTree,
        "the mark on the selected row"
    );
    press(&mut app, KeyCode::Char('J'));
    press(&mut app, KeyCode::Char('<'));
    assert_eq!(versions(&app), Versions::Commit(second.clone()));

    // Esc removes the mark first; m on the marked row too.
    assert!(footer(&app, 160, 30).contains("remove mark"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(hist(&app).log.mark, None);
    assert_eq!(app.perspective, Perspective::Log);
    press(&mut app, KeyCode::Char('m'));
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(hist(&app).log.mark, None);
    assert!(app.status.contains("mark removed"), "{}", app.status);
    // J without a mark marks the next older row.
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(hist(&app).log.mark, Some(2));

    // All items: marking works there too, and switching removes the mark.
    view(&mut app, 'a');
    assert_eq!(hist(&app).log.subject, Subject::Project);
    assert_eq!(hist(&app).log.mark, None);
    press(&mut app, KeyCode::Char('m'));
    press(&mut app, KeyCode::End);
    assert_eq!(
        versions(&app),
        Versions::Range {
            base: first.clone(),
            head: None,
        }
    );
    assert!(screen(&app, 160, 40).contains("modified  SYS-BRK-1"));

    // A version that is not in the log is kept as the old one, as the head moves.
    let id = app.focused_id().unwrap();
    let v = DiffView::new(
        Some(id.clone()),
        Versions::Range {
            base: "HEAD~1".into(),
            head: None,
        },
    );
    press_open(&mut app, |app| {
        app.open_history(Subject::Item(id.clone()), Some(id.clone()), v, true, false)
    });
    assert_eq!(hist(&app).log.base.as_deref(), Some("HEAD~1"));
    assert_eq!(hist(&app).log.selected, 0);
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("the old version, HEAD~1, is not in this log"),
        "{s}"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(
        versions(&app),
        Versions::Range {
            base: "HEAD~1".into(),
            head: Some(second.clone()),
        }
    );
    // A version given when the Log opened: esc leaves at once.
    assert!(footer(&app, 160, 30).contains("esc back"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);

    // Impact's d: what changed in the item, in the Log.
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.perspective, Perspective::Impact);
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(versions(&app), Versions::WorkingTree);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Impact);

    // Started with versions (`tyr diff ITEM --tui --commit`), they are selected.
    app.perspective = Perspective::Browse;
    let v = DiffView::new(Some(id.clone()), Versions::Commit(first[..8].to_string()));
    assert_eq!(
        begin(
            &mut app,
            Start::Log {
                diff: Box::new(v),
                match_rows: true,
                explain: false,
            }
        ),
        Some(Perspective::Log)
    );
    app.load();
    assert_eq!(hist(&app).log.selected, 2);
    assert_eq!(hist(&app).log.subject, Subject::Item(id.clone()));
    // Without an item, all items with versions (`tyr diff --tui --base`).
    let v = DiffView::new(
        None,
        Versions::Range {
            base: first.clone(),
            head: None,
        },
    );
    assert_eq!(
        begin(
            &mut app,
            Start::Log {
                diff: Box::new(v),
                match_rows: true,
                explain: true,
            }
        ),
        Some(Perspective::Log)
    );
    app.load();
    assert_eq!(hist(&app).log.subject, Subject::Project);
    assert_eq!(hist(&app).log.mark, Some(2));
    assert!(hist(&app).error.is_none());
}

/// Run `open`, and read what the view then waits for.
fn press_open(app: &mut App, open: impl FnOnce(&mut App) -> Action) {
    if open(app) == Action::Load {
        app.load();
    }
}

/// <tyr-item id="2b7c9e4c-f189-4ca0-834f-6a8443671851" type="unittest">
/// Started on an item, the TUI has it focused, with its neighbours listed and
/// selected in the tree, by key or id prefix; it stays focused when paths limit the
/// tree, with a note when it is outside them; an item of an external project can be
/// started on; a reference to nothing fails; started on no item, the focus follows
/// the tree.
/// <tyr-link type="verifies" target="ae6375b9-1cab-4457-adfe-bed416432fce"></tyr-link>
/// </tyr-item>
#[test]
fn start_on_item() {
    let (d, _) = example();
    let open = || Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let in_tree = |app: &App| app.tree.selected().and_then(|r| r.item()).map(|r| r.item);
    let software = [d
        .path()
        .join("requirements/software")
        .to_string_lossy()
        .into_owned()];
    let system = [d
        .path()
        .join("requirements/system")
        .to_string_lossy()
        .into_owned()];

    for reference in ["SW-BRK-2", "53f01fb8"] {
        let mut app = App::new(open(), Some(reference)).unwrap();
        assert_eq!(focused_key(&app), "SW-BRK-2");
        let focus = app.focus.unwrap();
        assert_eq!(in_tree(&app), Some(focus.item), "{reference}");
        let ups: Vec<String> = app
            .up
            .iter()
            .map(|e| focused_key_of(&app, e.item))
            .collect();
        assert_eq!(ups, ["SYS-BRK-2"]);
        let s = screen(&app, 140, 30);
        assert!(
            s.contains("Brake light output") && s.contains("drive the brake light"),
            "{s}"
        );

        // Paths that hold the item: still focused and selected.
        app.set_scope(&software).unwrap();
        assert_eq!(focused_key(&app), "SW-BRK-2");
        assert_eq!(in_tree(&app), Some(focus.item));
        assert!(app.status.is_empty(), "{}", app.status);
        // Paths that do not: still focused, with a note.
        app.set_scope(&system).unwrap();
        assert_eq!(focused_key(&app), "SW-BRK-2");
        assert!(
            app.status.contains("SW-BRK-2 is outside the paths"),
            "{}",
            app.status
        );
    }

    // An item of an external project.
    let mut app = App::new(open(), Some("CUS-BRK-1")).unwrap();
    assert!(!app.focus.unwrap().is_local());
    assert_eq!(focused_key(&app), "CUS-BRK-1");
    assert!(screen(&app, 140, 30).contains("read-only here"));
    app.set_scope(&software).unwrap();
    assert_eq!(focused_key(&app), "CUS-BRK-1");

    assert!(App::new(open(), Some("NOPE-1")).is_err());

    // Started on no item: the focus goes where the limited tree is.
    let mut app = App::new(open(), None).unwrap();
    app.set_scope(&software).unwrap();
    let it = app.ws.item_ref(app.focus.unwrap());
    assert!(it.file.starts_with("requirements/software/"), "{}", it.file);
}

/// The bottom line of a screen drawn at `w`×`h`.
fn footer(app: &App, w: u16, h: u16) -> String {
    screen(app, w, h)
        .lines()
        .last()
        .unwrap_or_default()
        .to_string()
}

/// <tyr-item id="b78bb80f-99a5-4a71-9fcf-f6827e3a9cbe" type="unittest">
/// A message longer than the width takes up to three rows, wrapped at blanks, which the
/// panes give: nothing of them is covered, and its end (a note on a title's level, the
/// file) can be read at 70 and 100 columns; a longer one ends in `…` there, a low terminal
/// keeps its panes, and without a message the keys have one row again.
/// <tyr-link type="verifies" target="2679cf3d-2f60-48ac-a023-964983bb1a24"></tyr-link>
/// </tyr-item>
#[test]
fn a_long_message_is_shown_whole() {
    let (_d, mut app) = example();
    // The rows below the panes, whose last one is a border.
    let below = |app: &App, w: u16, h: u16| -> Vec<String> {
        let s = screen(app, w, h);
        let rows: Vec<&str> = s.lines().collect();
        assert_eq!(rows.len(), h as usize);
        let end = rows.iter().rposition(|r| r.contains('╰')).unwrap();
        rows[end + 1..].iter().map(|r| r.to_string()).collect()
    };
    assert_eq!(below(&app, 70, 30).len(), 1);
    app.status = "moved SW-BRK-2 under Limits, after its text · its title is level 2; SW-BRK-1 beside it is level 3 · requirements/software/brake-sw.md:36".into();
    for (w, rows) in [(70, 2), (100, 2), (160, 1)] {
        let said = below(&app, w, 30);
        assert_eq!(said.len(), rows, "{w}: {said:?}");
        assert!(said.iter().all(|r| r.starts_with(' ')), "{said:?}");
        let whole: Vec<&str> = said.iter().map(|r| r.trim()).collect();
        assert_eq!(whole.join(" "), app.status, "{w}");
    }
    // Too long for three rows, over several lines, and on a low terminal.
    app.status = format!("first\n{}", "word ".repeat(60).trim_end());
    let said = below(&app, 70, 30);
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[0].starts_with(" first word"), "{said:?}");
    assert!(said[2].ends_with("word…"), "{said:?}");
    let low = below(&app, 70, 5);
    assert!(low.len() == 1 && low[0].ends_with('…'), "{low:?}");
    app.status.clear();
    assert!(below(&app, 70, 30)[0].ends_with("? help"));
}

/// <tyr-item id="2abd6bda-f7a9-422c-8905-c29219e70762" type="unittest">
/// Rows, panes and keys at 80, 110 and 140 columns: keys never cut, titles cut with an
/// ellipsis, list rows reading from the focused item (link type and arrow first, padded,
/// up and down, outgoing or not) with the status at the right edge giving way in
/// narrow panes, the
/// item pane without the key twice or the long id, the file and short id heading the
/// text with its scroll position, the footer ending in the help key at every width and
/// hinting history only with version control, q and Esc going back before q quits,
/// the layout chosen by width once, and the help opening on the current view.
/// <tyr-link type="verifies" target="2679cf3d-2f60-48ac-a023-964983bb1a24"></tyr-link>
/// <tyr-link type="verifies" target="47ef61f4-655a-4953-9a68-5259639568ca"></tyr-link>
/// </tyr-item>
#[test]
fn readable_at_every_width() {
    for (w, h) in [(80, 24), (110, 30), (140, 36)] {
        // As the TUI starts: the layout chosen for the width.
        let (_d, mut app) = example();
        app.fit(w);
        let s = screen(&app, w, h);
        let foot = footer(&app, w, h);
        assert!(foot.trim_end().ends_with("? help"), "{w}: {foot}");
        assert!(
            !foot.contains(" L ") && !foot.contains(" d diff"),
            "no vcs: {foot}"
        );
        // The header names the project by its id.
        assert!(
            s.lines().next().unwrap().contains("tyr/brake-example"),
            "{s}"
        );
        // Keys are whole; the item pane has key, type and status on one line.
        assert!(s.contains("SW-BRK-1 "), "{w}: {s}");
        assert!(s.contains("SYS-BRK-1 · sys_req ·"), "{w}: {s}");
        assert!(s.contains("approved"), "{w}: {s}");
        assert!(!s.contains("key: SYS-BRK-1"), "{s}");
        assert!(!s.contains("7712bd70-d5e9"), "the long id: {s}");
        assert!(
            s.contains("requirements/system/brake.md:11  7712bd70"),
            "{w}: {s}"
        );
        assert!(s.contains("Asil: D"), "{s}");
    }
    let (_d, mut app) = example();
    // Wide: a list row reads from the focused item, the link type and arrow first,
    // padded so that the names line up, and the status at the right edge.
    let s = screen(&app, 200, 30);
    let refines = s
        .lines()
        .find(|l| l.contains("refines  ← SW-BRK-1"))
        .unwrap();
    assert!(refines.contains("approved"), "{s}");
    let verifies = s.lines().find(|l| l.contains("verifies ← ")).unwrap();
    let col = |l: &str, p: &str| l[..l.find(p).unwrap()].chars().count();
    assert_eq!(col(refines, "← SW-BRK-1"), col(verifies, "← "), "{s}");
    assert!(
        !s.contains("← refines") && !s.contains("→ satisfies"),
        "{s}"
    );
    // Narrow: the status gives way, the link type and the key stay.
    app.tree.visible = false;
    let s = screen(&app, 120, 24);
    let refines = s
        .lines()
        .find(|l| l.contains("refines  ← SW-BRK-1"))
        .unwrap();
    let row = &refines[refines.find("refines").unwrap()..];
    assert!(row.contains('…') && !row.contains("approved"), "{s}");
    app.tree.visible = true;
    // An outgoing link on the downstream side: a link type with direction down,
    // written in the focused note.
    app.focus_key_for_test("224333b9");
    assert!(app.up.is_empty());
    assert!(screen(&app, 200, 30).contains("relates → SW-BRK-1"));
    app.focus_key_for_test("SYS-BRK-1");
    // A pane too narrow for the title shows its start with an ellipsis.
    let s = screen(&app, 100, 24);
    assert!(s.contains('…'), "{s}");

    // A long text says which lines are shown, and pgdn stops at its end.
    app.focus_key_for_test("SW-BRK-1");
    let s = screen(&app, 140, 14);
    assert!(s.contains(" of ") && s.contains("pgup/pgdn"), "{s}");
    for _ in 0..20 {
        app.handle_key(key(KeyCode::PageDown));
    }
    assert_eq!(app.scroll, app.text_max.get());

    // The layout for the width is chosen once.
    let (_d, mut app) = example();
    app.fit(90);
    assert!(!app.tree.visible && app.split == Split::Horizontal);
    app.fit(200);
    assert!(!app.tree.visible, "chosen once");
    let (_d, mut app) = example();
    app.fit(70);
    assert_eq!(app.split, Split::Vertical);
    let (_d, mut app) = example();
    app.fit(140);
    assert!(app.tree.visible);

    // The help opens on the view it was opened from.
    for (view, title) in [
        (super::app::Perspective::Check, "Check (4)"),
        (super::app::Perspective::Impact, "Impact (needs vcs"),
    ] {
        let was = std::mem::replace(&mut app.perspective, view);
        app.handle_key(key(KeyCode::Char('?')));
        let s = screen(&app, 140, 60);
        let first = s.lines().find(|l| l.contains('(') && !l.contains("Help ─"));
        assert!(first.is_some_and(|l| l.contains(title)), "{s}");
        app.handle_key(key(KeyCode::Esc));
        app.perspective = was;
    }
    assert!(ui::help_text("Browse").starts_with("Browse\n"));
    assert!(ui::help_text("Log").starts_with("Log (needs vcs"));
    app.pane = Pane::Tree;
    app.handle_key(key(KeyCode::Char('?')));
    assert!(screen(&app, 140, 60).contains("Help ─"));
    let s = screen(&app, 140, 60);
    let tree = s.find("Tree (left pane)").unwrap();
    let browse = s.find("│Browse").unwrap();
    assert!(tree < browse, "{s}");
    // j and g scroll it, other keys do nothing, Esc closes it.
    app.handle_key(key(KeyCode::Char('j')));
    assert_eq!(app.help_scroll, 1);
    app.handle_key(key(KeyCode::Char('x')));
    app.handle_key(key(KeyCode::Char('g')));
    assert!(matches!(app.mode, Mode::Help) && app.help_scroll == 0);
    // G goes to the end as drawn, and k moves up from there at once.
    let max = app.help_max.get();
    assert!(max > 0 && max < 400, "{max}");
    app.handle_key(key(KeyCode::Char('G')));
    app.handle_key(key(KeyCode::Char('k')));
    assert_eq!(app.help_scroll, max - 1);
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));

    // q quits.
    assert_eq!(app.handle_key(key(KeyCode::Char('q'))), Action::Quit);
}

/// <tyr-item id="26bf7a78-ad3c-4efe-9c00-ac632ad35083" type="unittest">
/// With version control the footer hints the log and the diff; Esc leaves the log,
/// and q quits from it.
/// <tyr-link type="verifies" target="2679cf3d-2f60-48ac-a023-964983bb1a24"></tyr-link>
/// </tyr-item>
#[test]
fn history_hints_with_vcs() {
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    app.pane = Pane::Lists;
    let foot = footer(&app, 140, 36);
    assert!(foot.contains("7 log") && foot.contains("d diff"), "{foot}");
    app.handle_key(key(KeyCode::Char('7')));
    app.load();
    assert_eq!(app.perspective, super::app::Perspective::Log);
    assert_eq!(app.handle_key(key(KeyCode::Char('q'))), Action::Quit);
    assert_eq!(app.handle_key(key(KeyCode::Esc)), Action::None);
    assert_eq!(app.perspective, super::app::Perspective::Browse);
}

/// <tyr-item id="4fff2f22-a758-4b9b-b793-305a9421082e" type="unittest">
/// One key map: Esc goes back through the perspectives left, q quits from any; the
/// view menu marks its settings and changes them; g G, Ctrl+D Ctrl+U in the lists,
/// PgDn and Ctrl+E scrolling the text from the tree; y Y copy without the menu, Ctrl+E
/// is not e; Ctrl+O goes back; the pickers move with Ctrl+N Ctrl+P and lose a word
/// with Ctrl+W; the help scrolls with j.
/// <tyr-link type="verifies" target="fad5c3e2-5b7c-483a-afe3-fbc73886fbd7"></tyr-link>
/// </tyr-item>
#[test]
fn one_key_map() {
    use super::app::Perspective;
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let (_d, mut app) = example();

    // Esc: back through the perspectives left, newest first; q quits from any.
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.perspective, Perspective::Document);
    assert!(footer(&app, 200, 30).contains("q quit"));
    assert_eq!(app.handle_key(key(KeyCode::Char('q'))), Action::Quit);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Check);
    assert_eq!(app.handle_key(key(KeyCode::Char('q'))), Action::Quit);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);
    assert!(app.status.contains("q quits"), "{}", app.status);
    // Each perspective is gone back to once: the way back ends.
    for c in ['4', '1', '4', '1'] {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Check);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);
    press(&mut app, KeyCode::Esc);
    assert!(app.status.contains("q quits"), "{}", app.status);

    // The view menu: each setting with its key and whether it is on.
    app.pane = Pane::Tree;
    press(&mut app, KeyCode::Char('z'));
    let s = screen(&app, 140, 30);
    assert!(s.contains(" View "), "{s}");
    assert!(s.contains("o  [ ] show obsolete items"), "{s}");
    assert!(s.contains("t  [x] show the tree"), "{s}");
    assert!(
        s.contains("m  tree by trace, by files, current (now trace)"),
        "{s}"
    );
    press(&mut app, KeyCode::Char('o'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.tree.show_obsolete);
    press(&mut app, KeyCode::Char('z'));
    assert!(screen(&app, 140, 30).contains("o  [x] show obsolete items"));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(
        app.perspective,
        Perspective::Browse,
        "Esc closed the menu only"
    );
    // In Check it offers the coverage, in Document items only.
    press(&mut app, KeyCode::Char('4'));
    view(&mut app, 'c');
    assert!(app.check.options.coverage);
    press(&mut app, KeyCode::Char('2'));
    view(&mut app, 'i');
    assert!(app.doc.as_ref().unwrap().items_only);
    press(&mut app, KeyCode::Char('1'));

    // g G and Ctrl+D Ctrl+U in the link lists.
    app.pane = Pane::Lists;
    app.active = super::app::Side::Down;
    assert!(app.down.len() > 1);
    press(&mut app, KeyCode::Char('G'));
    assert_eq!(app.sel_down, app.down.len() - 1);
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(app.sel_down, 0);
    press_key(&mut app, ctrl('d'));
    assert_eq!(app.sel_down, app.down.len() - 1);
    press_key(&mut app, ctrl('u'));
    assert_eq!(app.sel_down, 0);

    // PgDn and Ctrl+E scroll the text from the tree too; Ctrl+Y back.
    app.focus_key_for_test("SW-BRK-1");
    let _ = screen(&app, 140, 14);
    app.pane = Pane::Tree;
    let row = app.tree.sel;
    press(&mut app, KeyCode::PageDown);
    assert!(app.scroll > 0);
    assert_eq!(app.tree.sel, row, "the tree's selection stays");
    let paged = app.scroll;
    press_key(&mut app, ctrl('y'));
    assert_eq!(app.scroll, paged - 1);
    press_key(&mut app, ctrl('e'));
    assert_eq!(app.scroll, paged);

    // y Y copy the key and the id without the menu; Ctrl+E is not e.
    let id = app.focused_id().unwrap();
    assert_eq!(
        app.handle_key(key(KeyCode::Char('y'))),
        Action::Copy("SW-BRK-1".into())
    );
    assert_eq!(app.handle_key(key(KeyCode::Char('Y'))), Action::Copy(id));
    assert_eq!(app.handle_key(ctrl('e')), Action::None);

    // Ctrl+O goes back to the item before.
    app.pane = Pane::Lists;
    app.focus_key_for_test("SYS-BRK-1");
    app.active = super::app::Side::Down;
    press(&mut app, KeyCode::Right);
    assert_ne!(focused_key(&app), "SYS-BRK-1");
    press_key(&mut app, ctrl('o'));
    assert_eq!(focused_key(&app), "SYS-BRK-1");

    // Pickers: Ctrl+N Ctrl+P move, typed letters filter, Ctrl+W removes a word.
    press(&mut app, KeyCode::Char('/'));
    press_key(&mut app, ctrl('n'));
    press_key(&mut app, ctrl('n'));
    press_key(&mut app, ctrl('p'));
    match &app.mode {
        Mode::Search(p) => assert_eq!((p.selected, p.input.as_str()), (1, "")),
        _ => panic!("no search"),
    }
    typed(&mut app, "brake light");
    press_key(&mut app, ctrl('w'));
    match &app.mode {
        Mode::Search(p) => assert_eq!(p.input, "brake "),
        _ => panic!("no search"),
    }
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
}

/// <tyr-item id="b4dc79c2-dfc1-448b-a2c1-5b669d499d91" type="unittest">
/// In the Log space opens the actions for the focused item, m marks a version, Ctrl+O
/// does nothing as Backspace, and an item found by search is shown in Browse; Esc
/// returns to the Log the Browse was reached from, as it was left; opened first, the
/// Log offers no Esc back.
/// <tyr-link type="verifies" target="fad5c3e2-5b7c-483a-afe3-fbc73886fbd7"></tyr-link>
/// </tyr-item>
#[test]
fn one_key_map_in_the_log() {
    use super::app::Perspective;
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(app.perspective, Perspective::Log);
    press(&mut app, KeyCode::Char(' '));
    assert!(
        menu(&app).title.contains("SYS-BRK-1"),
        "{}",
        menu(&app).title
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.perspective,
        Perspective::Log,
        "Esc closed the menu only"
    );
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(hist(&app).log.mark, Some(1));
    let focus = app.focus;
    press_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
    );
    assert_eq!(app.focus, focus);
    // Search: the item found, in Browse; Esc back to the Log as it was.
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-2");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Browse);
    assert_eq!(focused_key(&app), "SW-BRK-2");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(hist(&app).log.mark, Some(1));
    // Nothing to go back to: the footer offers no Esc.
    app.back.clear();
    press(&mut app, KeyCode::Char('m'));
    assert!(
        !footer(&app, 200, 30).contains("esc"),
        "{}",
        footer(&app, 200, 30)
    );
}

/// The actions menu, or why it is not open.
fn menu(app: &App) -> &super::app::ActionsMenu {
    match &app.mode {
        Mode::Actions(m) => m,
        _ => panic!("no actions menu: {}", app.status),
    }
}

/// Answer a dialog's question: type `text` (into a picker's filter or an input) and
/// press enter.
fn answer(app: &mut App, text: &str) {
    if let Mode::Wizard(w) = &mut app.mode
        && let super::app::Prompt::Input(i) = &mut w.prompt
    {
        i.value.clear();
    }
    typed(app, text);
    app.handle_key(key(KeyCode::Enter));
}

/// The picker open in a dialog.
fn picker(app: &App) -> &super::app::Picker {
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Pick(p) => p,
            _ => panic!("no picker"),
        },
        _ => panic!("no wizard: {}", app.status),
    }
}

/// The rows of the open picker as listed, `▶` before the one chosen, `(here now)` after the
/// item's own place.
fn rows(app: &App) -> Vec<String> {
    let p = picker(app);
    (p.filtered.iter().enumerate())
        .map(|(k, &i)| {
            let chosen = if k == p.selected && !p.unchosen {
                "▶ "
            } else {
                ""
            };
            let here = p.place(i).is_some_and(|r| r.here);
            let here = if here { " (here now)" } else { "" };
            format!("{chosen}{}{here}", p.options[i].label)
        })
        .collect()
}

/// <tyr-item id="cfd4aee8-a59d-4879-b00f-b85d8500c8f9" type="unittest">
/// Moved above a C function that a macro stands right above, which may be a part of it, the
/// status line names that macro, as `tyr move` does.
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_names_the_macro_above() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(p.join("tyr-model.yaml"), "items:\n  - name: test\n").unwrap();
    let item = "/// <tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"test\">\n/// Horn\n/// </tyr-item>\n";
    let code = format!("{item}void test_a(void) {{}}\n\nEXPORT_IT(b)\nvoid test_b(void) {{}}\n");
    std::fs::write(p.join("a.c"), code).unwrap();
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "aaaaaaaa");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    typed(&mut app, "above void test_b");
    press(&mut app, KeyCode::Enter);
    let said = "`EXPORT_IT(b)` on line 3 may be a part of `void test_b`";
    assert!(app.status.contains(said), "{}", app.status);
}

/// <tyr-item id="5205ef4c-4d75-4cfc-b064-b2b449654bdb" type="unittest">
/// The actions menu's `m` opens on the place the focused item has in its document, marked:
/// Enter there writes nothing and says so, ↓ and Enter move the item one place down, and the
/// status line says where it is now. In a source file the places are after each item, above
/// each test function without one, and at its end: an item alone above its function is
/// there, not after the item of the function before, which is a place of its own.
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn move_from_the_actions_menu() {
    let (d, mut app) = example();
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    app.focus_key_for_test("SW-BRK-2");
    let start = |app: &mut App| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('m'));
    };
    start(&mut app);
    let s = screen(&app, 120, 40);
    assert!(
        s.contains("Move SW-BRK-2 to: requirements/software/brake-sw.md"),
        "{s}"
    );
    assert!(
        s.contains("▶ ") && s.contains("after SW-BRK-1  ") && s.contains("  (here now)"),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "SW-BRK-2 is already after SW-BRK-1; nothing written"
    );
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
    start(&mut app);
    answer(&mut app, "before SW-BRK-1");
    assert!(
        app.status
            .starts_with("moved SW-BRK-2 before SW-BRK-1, requirements/software/brake-sw.md:"),
        "{}",
        app.status
    );
    let t = std::fs::read_to_string(&sw).unwrap();
    assert!(t.find("SW-BRK-2").unwrap() < t.find("SW-BRK-1").unwrap());
    assert_eq!(focused_key(&app), "SW-BRK-2");
    // One place down again: the file is as it was.
    start(&mut app);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("moved SW-BRK-2 "), "{}", app.status);
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);

    // In a source file: above its own function, and at the end.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "a40ea637");
    app.handle_key(key(KeyCode::Enter));
    start(&mut app);
    let file = picker(&app).title.split(": ").nth(1).unwrap().to_string();
    assert_eq!(file, "src/lib.rs");
    assert_eq!(
        rows(&app),
        [
            "▶ above fn light_on_while_braking (here now)",
            "at the end of lib.rs",
            "another document…"
        ]
    );
    let src = d.path().join(&file);
    let mut text = std::fs::read_to_string(&src).unwrap();
    text.push_str(concat!(
        "\n/// <tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"test\">\n",
        "/// Horn\n/// </tyr-item>\nfn a() {}\n",
        "\n/// <tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"test\">\n",
        "/// Lamp\n/// </tyr-item>\nfn b() {}\n",
        "\n#[test]\nfn plain() {}\n",
    ));
    press(&mut app, KeyCode::Esc);
    std::fs::write(&src, &text).unwrap();
    app.rescan().unwrap();
    let go = |app: &mut App, id: &str| {
        press(app, KeyCode::Char('/'));
        typed(app, id);
        press(app, KeyCode::Enter);
    };
    go(&mut app, "bbbbbbbb");
    start(&mut app);
    let said = "the comment moves, the code below it stays";
    assert_eq!(picker(&app).headers, [(0, said.to_string())]);
    let first = app.ws.project().items.iter().find(|i| i.file == file);
    let first = first.unwrap().short_id().to_string();
    assert_eq!(
        rows(&app),
        [
            &format!("after {first}"),
            "after aaaaaaaa",
            "▶ above fn b (here now)",
            "above fn plain",
            "at the end of lib.rs",
            "another document…"
        ]
    );
    assert!(screen(&app, 120, 40).contains("after aaaaaaaa  Horn"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "bbbbbbbb is already above fn b; nothing written"
    );
    assert_eq!(std::fs::read_to_string(&src).unwrap(), text);
    // Into the comment of the function before; then it stands there.
    start(&mut app);
    answer(&mut app, "after aaaaaaaa");
    assert!(
        (app.status).starts_with("moved bbbbbbbb after aaaaaaaa, above fn a, src/lib.rs:"),
        "{}",
        app.status
    );
    start(&mut app);
    assert!(
        rows(&app).contains(&"▶ after aaaaaaaa (here now)".to_string()),
        "{:?}",
        rows(&app)
    );
    // Lines written above meanwhile: the function is found again by its name.
    typed(&mut app, "above fn plain");
    let now = std::fs::read_to_string(&src).unwrap();
    std::fs::write(&src, format!("// One.\n// Two.\n{now}")).unwrap();
    app.rescan().unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(
        (app.status).starts_with("moved bbbbbbbb above fn plain, src/lib.rs:"),
        "{}",
        app.status
    );
    // Above its own function again, by `tyr move`'s line: every byte as it was.
    let now = std::fs::read_to_string(&src).unwrap();
    let line = now.lines().position(|l| l == "fn b() {}").unwrap() + 1;
    let args = tyr_core::api::moving::MoveArgs {
        items: vec!["bbbbbbbb".into()],
        line: Some(line),
        ..Default::default()
    };
    tyr_core::api::moving::run(&mut app.ws, &args).unwrap();
    let now = std::fs::read_to_string(&src).unwrap();
    assert_eq!(now, format!("// One.\n// Two.\n{text}"));
}

/// <tyr-item id="b118bd64-1b6b-4b90-b49d-ede8b172ab63" type="unittest">
/// A key set in the actions menu is written in the references that show it; the status
/// line says how many, where the old key stays, and which list lost the item.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_key_from_the_actions_menu() {
    let (d, mut app) = example();
    let overview = d.path().join("requirements/overview.md");
    let was = std::fs::read_to_string(&overview).unwrap();
    std::fs::write(&overview, format!("{was}\nAs SW-BRK-1 says.\n")).unwrap();
    let list = "<tyr-list>\n<tyr-query q='key == \"SW-BRK-1\"'/>\n</tyr-list>\n";
    std::fs::write(d.path().join("requirements/some.md"), list).unwrap();
    press(&mut app, KeyCode::Char('r'));
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    answer(&mut app, "key");
    answer(&mut app, "SW-BRK-77");
    let at = was.lines().count() + 2;
    let said = "SW-BRK-77 key: SW-BRK-1 → SW-BRK-77; 1 reference rewritten; the old key stays \
                at requirements/some.md:2 (a query, whose list lost the item), \
                requirements/overview.md:";
    assert!(
        app.status.starts_with(&format!("{said}{at}")),
        "{}",
        app.status
    );
    assert!(!app.status.contains("stale"), "{}", app.status);
    let now = std::fs::read_to_string(&overview).unwrap();
    assert!(now.contains("[SW-BRK-77: "), "{now}");
}

/// <tyr-item id="a25a41ee-1f9e-4430-8645-4b1d2bb28389" type="unittest">
/// The actions menu: opened with space, from the tree too; each action by its key or
/// by the arrows; setting a field from its allowed values, from an input, and removing
/// it; removing one of the item's own links, or pointing it at another item; marking it obsolete and back; copying its
/// key and id; actions that cannot be used dimmed with the reason, for an external
/// item and in a read-only session, which also refuses the direct keys. Each write's
/// status line adds the first line of what it changed in the check, and how many more.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn actions_menu() {
    let (d, mut app) = example();
    let sw = d.path().join("requirements/software/brake-sw.md");
    app.focus_key_for_test("SW-BRK-1");
    app.handle_key(key(KeyCode::Char(' ')));
    let m = menu(&app);
    assert_eq!(m.title, "Actions for SW-BRK-1");
    let keys: String = m.items.iter().map(|i| i.key).collect();
    assert_eq!(keys, "sTaxicnNSoDbmflwtrWpueyY");
    // All can be used but reviewing links (they are reviewed), and turning it back into
    // text and deleting it (items link to it); u goes to the reference from overview.md.
    assert!(
        m.items
            .iter()
            .all(|i| i.blocked.is_none() == !matches!(i.key, 'r' | 'b' | 'D')),
        "{:?}",
        m.items
    );
    let s = screen(&app, 120, 40);
    assert!(
        s.contains("Actions for SW-BRK-1") && s.contains("s  set a field"),
        "{s}"
    );
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));

    // Set a field from its allowed values; the dialog shows the current value.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    let s = screen(&app, 120, 40);
    assert!(
        s.contains("Set a field of SW-BRK-1") && s.contains("approved"),
        "{s}"
    );
    answer(&mut app, "status");
    let s = screen(&app, 120, 40);
    assert!(s.contains("Status of SW-BRK-1: approved → ?"), "{s}");
    answer(&mut app, "review");
    // With what the write changed in the check: the overview's query lists it no more.
    assert_eq!(
        app.status,
        "SW-BRK-1 status: approved → review · warning[stale-query]: 1 list is \
         out of date (`tyr check --fix`)"
    );
    assert!(
        std::fs::read_to_string(&sw)
            .unwrap()
            .contains(r#"status="review" latency_ms="10""#)
    );
    // A number from an input holding the current value; then removed.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    answer(&mut app, "latency");
    answer(&mut app, "12");
    assert_eq!(
        app.status,
        "SW-BRK-1 latency_ms: 10 → 12 · warning[suspect-link]: the link from 1cb97a70 to \
         SW-BRK-1 is suspect now (`tyr review 1cb97a70 --to SW-BRK-1` once it is checked)"
    );
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    answer(&mut app, "latency");
    answer(&mut app, "");
    assert_eq!(app.status, "SW-BRK-1 latency_ms: 12 → (removed)");
    // A value the model refuses is reported at its question, which keeps it, and nothing is
    // written.
    let before = std::fs::read_to_string(&sw).unwrap();
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    answer(&mut app, "latency");
    answer(&mut app, "-3");
    let (_, value, error) = question(&app);
    assert_eq!(value, "-3");
    assert!(error.is_some_and(|e| e.contains("-3")));
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
    app.handle_key(key(KeyCode::Esc));

    // Remove one of its own links, chosen with the arrows and enter.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Enter));
    let s = screen(&app, 120, 40);
    assert!(
        s.contains("Remove which link of SW-BRK-1?") && s.contains("refines → SYS-BRK-1"),
        "{s}"
    );
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(
        app.status,
        "removed refines SYS-BRK-1 · error[missing-outgoing-link]: needs at least one \
         outgoing 'refines' link to sys_req (`tyr link SW-BRK-1 refines TARGET`)"
    );
    assert!(
        app.up
            .iter()
            .all(|e| focused_key_of(&app, e.item) != "SYS-BRK-1")
    );
    app.handle_key(key(KeyCode::Char(' ')));
    let x = menu(&app).items.iter().find(|i| i.key == 'x').unwrap();
    assert_eq!(x.blocked.as_deref(), Some("it has no links of its own"));
    app.handle_key(key(KeyCode::Char('x')));
    assert!(
        matches!(app.mode, Mode::Actions(_)),
        "a blocked action keeps the menu"
    );
    assert_eq!(app.status, "it has no links of its own");
    app.handle_key(key(KeyCode::Esc));

    // Obsolete and back, each confirmed.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('o')));
    assert!(screen(&app, 120, 40).contains("Mark SW-BRK-1 obsolete?"));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(
        app.status,
        "SW-BRK-1 is obsolete; 2 active items still link to it · \
         warning[link-to-obsolete]: 'relates' link to SW-BRK-1, which is obsolete: \
         point it at the item that replaced it (`tyr link 224333b9 relates NEW --instead-of \
         SW-BRK-1`); without a replacement, removing it (`tyr unlink 224333b9 relates SW-BRK-1`) \
         ends this trace \
         (+2 more: 4 Check)"
    );
    assert!(app.ws.item_ref(app.focus.unwrap()).obsolete);
    app.handle_key(key(KeyCode::Char(' ')));
    assert!(
        menu(&app)
            .items
            .iter()
            .any(|i| i.label.starts_with("bring back"))
    );
    app.handle_key(key(KeyCode::Char('o')));
    app.handle_key(key(KeyCode::Enter));
    // Active again, it needs the link removed above.
    assert_eq!(
        app.status,
        "SW-BRK-1 is active again · error[missing-outgoing-link]: needs at least one \
         outgoing 'refines' link to sys_req (`tyr link SW-BRK-1 refines TARGET`) \
         (+2 more: 4 Check)"
    );

    // Copy the key, the id; open in the editor.
    app.handle_key(key(KeyCode::Char(' ')));
    assert_eq!(
        app.handle_key(key(KeyCode::Char('y'))),
        Action::Copy("SW-BRK-1".into())
    );
    app.handle_key(key(KeyCode::Char(' ')));
    let id = app.focused_id().unwrap();
    assert_eq!(app.handle_key(key(KeyCode::Char('Y'))), Action::Copy(id));
    app.handle_key(key(KeyCode::Char(' ')));
    assert!(matches!(
        app.handle_key(key(KeyCode::Char('e'))),
        Action::Edit(..)
    ));
    assert_eq!(super::base64(b"SW-BRK-1"), "U1ctQlJLLTE=");
    assert_eq!(super::base64(b"ab"), "YWI=");

    // From the tree, space opens the menu too; enter still folds.
    app.pane = Pane::Tree;
    app.handle_key(key(KeyCode::Char(' ')));
    assert!(matches!(app.mode, Mode::Actions(_)));
    app.handle_key(key(KeyCode::Esc));

    // An item of another project: only what does not change it.
    app.focus_key_for_test("CUS-BRK-1");
    app.handle_key(key(KeyCode::Char(' ')));
    let m = menu(&app);
    for i in &m.items {
        // u changes nothing: overview.md refers to CUS-BRK-1; p pins it, in the
        // user's pins, not in its project; W reads when its links were reviewed.
        let free = matches!(i.key, 'e' | 'y' | 'Y' | 'u' | 'p' | 'W');
        assert_eq!(i.blocked.is_none(), free, "{i:?}");
    }
    assert!(
        m.items[0]
            .blocked
            .as_deref()
            .unwrap()
            .contains("tyr/brake-customer-reqs")
    );
    app.handle_key(key(KeyCode::Esc));

    // A read-only session: marked, and nothing can be changed.
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, Some("SW-BRK-1")).unwrap();
    assert!(
        screen(&app, 120, 30)
            .lines()
            .next()
            .unwrap()
            .contains("read-only")
    );
    app.handle_key(key(KeyCode::Char(' ')));
    let m = menu(&app);
    let blocked: String = m
        .items
        .iter()
        .filter(|i| i.blocked.is_some())
        .map(|i| i.key)
        .collect();
    // u still goes to the reference from overview.md.
    assert_eq!(blocked, "sTaxicnNSoDbmflwtrWe");
    assert!(m.items[0].blocked.as_deref().unwrap().contains("read-only"));
    app.handle_key(key(KeyCode::Esc));
    app.handle_key(key(KeyCode::Char('a')));
    assert!(app.status.contains("read-only"), "{}", app.status);
    assert!(matches!(app.mode, Mode::Browse));
}

/// <tyr-item id="3a30a123-667f-473c-9bef-817a09b41666" type="unittest">
/// With reviewed links: a link whose target changed is marked (suspect) in the lists,
/// the actions menu offers to review it with the counts and opens Review on the item's
/// link, marking nothing itself, also in a read-only session, the quick filter keeps the
/// items with links to review, and a model without `review: true` shows none of it.
/// <tyr-link type="verifies" target="1178dbd6-7103-4b9f-b4cb-70efbe54703e"></tyr-link>
/// </tyr-item>
#[test]
fn review_links() {
    let (d, _) = example();
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap().replace(
        "apply the brakes when the driver presses",
        "apply the brakes within 100 ms when the driver presses",
    );
    std::fs::write(&sys, text).unwrap();
    let open = |access| {
        let ws = Workspace::open(d.path(), access).unwrap();
        App::new(ws, Some("SW-BRK-1")).unwrap()
    };
    let mut app = open(tyr_core::api::Access::ReadWrite);
    // The row reads from the focused item; the review word stands at the right edge,
    // after the status.
    let s = screen(&app, 260, 30);
    let line = s
        .lines()
        .find(|l| l.contains("refines → SYS-BRK-1"))
        .unwrap();
    let up = &line[line.find("refines → SYS-BRK-1").unwrap()..];
    let up = &up[..up.find('│').unwrap()];
    let (status, suspect) = (up.find("approved").unwrap(), up.find("(suspect)").unwrap());
    assert!(status < suspect, "{s}");
    // A narrow pane drops the right edge before it would cut the key.
    app.tree.visible = false;
    for w in [90, 100, 110] {
        let s = screen(&app, w, 30);
        let line = s.lines().find(|l| l.contains("refines → ")).unwrap();
        assert!(line.contains("refines → SYS-BRK-1"), "{w}: {s}");
    }
    app.tree.visible = true;

    // The quick filter: SW-BRK-1 and the latency test.
    app.handle_key(key(KeyCode::Char('f')));
    let Mode::QuickFilter(p) = &app.mode else {
        panic!()
    };
    assert!(
        p.options.iter().any(|o| o.label == "Links to review (2)"),
        "{:?}",
        p.options.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    typed(&mut app, "links to review");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tree.match_count(), Some(2));
    assert!(screen(&app, 160, 30).contains("filter links to review"));
    app.focus_key_for_test("SW-BRK-1");

    // The action, with the counts: Review opens on its link, nothing is marked unseen.
    app.handle_key(key(KeyCode::Char(' ')));
    let item = menu(&app)
        .items
        .iter()
        .find(|i| i.key == 'r')
        .cloned()
        .unwrap();
    assert_eq!(item.label, "review links (1 suspect)");
    assert!(item.blocked.is_none());
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.perspective, super::app::Perspective::Review);
    let l = rev(&app).current().unwrap();
    assert_eq!(
        (l.item.name(), l.target.name()),
        ("SW-BRK-1".into(), "SYS-BRK-1".into())
    );
    assert!(screen(&app, 160, 40).contains("within 100 ms"));
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.status,
        "reviewed SW-BRK-1 refines → SYS-BRK-1; 1 left; U takes it back"
    );
    press(&mut app, KeyCode::Char('1'));
    app.focus_key_for_test("SW-BRK-1");
    let s = screen(&app, 200, 30);
    let up = s.lines().find(|l| l.contains("SYS-BRK-1")).unwrap();
    assert!(!up.contains("(suspect)"), "{s}");
    app.handle_key(key(KeyCode::Char(' ')));
    let item = menu(&app)
        .items
        .iter()
        .find(|i| i.key == 'r')
        .cloned()
        .unwrap();
    assert_eq!(item.label, "review links");
    assert_eq!(
        item.blocked.as_deref(),
        Some("none of its links asks for a review")
    );
    app.handle_key(key(KeyCode::Esc));
    // The item that changed: its own links are current, one to it still waits.
    app.focus_key_for_test("SYS-BRK-1");
    app.handle_key(key(KeyCode::Char(' ')));
    let item = (menu(&app).items.iter()).find(|i| i.key == 'r').unwrap();
    assert_eq!(
        item.blocked.as_deref(),
        Some("none of its own links asks for a review; 1 link to it is suspect: 5 Review")
    );
    app.handle_key(key(KeyCode::Esc));

    // Read-only: Review opens all the same, and R says why it cannot mark.
    let mut app = open(tyr_core::api::Access::ReadOnly);
    app.focus_key_for_test("1cb97a70");
    app.handle_key(key(KeyCode::Char(' ')));
    let item = menu(&app)
        .items
        .iter()
        .find(|i| i.key == 'r')
        .cloned()
        .unwrap();
    assert_eq!(item.label, "review links (1 suspect)");
    assert!(item.blocked.is_none());
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.perspective, super::app::Perspective::Review);
    press(&mut app, KeyCode::Char('R'));
    assert!(app.status.contains("read-only"), "{}", app.status);

    // Without review: true, no mark, no action, no filter.
    let model = d.path().join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    let m: String = m
        .lines()
        .filter(|l| !l.trim_start().starts_with("review: true"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&model, m).unwrap();
    let mut app = open(tyr_core::api::Access::ReadWrite);
    app.focus_key_for_test("1cb97a70");
    assert!(!screen(&app, 200, 30).contains("(suspect)"));
    app.handle_key(key(KeyCode::Char(' ')));
    assert!(!menu(&app).items.iter().any(|i| i.key == 'r'));
    app.handle_key(key(KeyCode::Esc));
    app.handle_key(key(KeyCode::Char('f')));
    let Mode::QuickFilter(p) = &app.mode else {
        panic!()
    };
    assert!(
        !p.options
            .iter()
            .any(|o| o.label.starts_with("Links to review"))
    );
}

/// <tyr-item id="b8b22200-5e02-4597-a047-14a6ef2ae896" type="unittest">
/// Started as `tyr check --unscanned --tui`, the Check lists a tag in a file the scan skips
/// as an `unscanned-tag` problem, searched again on `r`; started without it, it does not.
/// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
/// </tyr-item>
#[test]
fn check_unscanned_in_tui() {
    use super::check::Options;
    let (d, _) = example();
    let extra = d.path().join("tests/extra.inc");
    std::fs::write(&extra, "// <tyr-item type=\"test\">\n").unwrap();
    let start = |unscanned: bool| {
        let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
        let mut app = App::new(ws, None).unwrap();
        let options = Options {
            unscanned,
            ..Options::default()
        };
        begin(&mut app, Start::Check(options));
        app
    };
    let found = |app: &App| {
        (app.check.problems.iter()).any(|p| p.diagnostic.code.as_str() == "unscanned-tag")
    };
    assert!(!found(&start(false)));
    let mut app = start(true);
    assert!(found(&app));
    std::fs::remove_file(&extra).unwrap();
    app.rescan().unwrap();
    assert!(!found(&app));
}

/// <tyr-item id="c326bf83-8d4e-4813-b3b2-4882b9ad1a1f" type="unittest">
/// Coverage in the Check: started as `tyr coverage --tui`, each rule with
/// linked/total (no ✓: it is no approval), the item without its link below, selected and focused, the
/// footer naming z c; z c switches to the problems and back, the status then the last line
/// of `tyr coverage`; the paths the tree is limited to limit problems and coverage; the
/// left pane stays under 120 columns; an unknown rule is an error.
/// <tyr-link type="verifies" target="15b6aa03-1506-4e65-9a83-e549bce65a3e"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_in_check() {
    use super::app::Perspective;
    use super::check::{Options, Row};
    use tyr_core::api::coverage;
    let (_d, mut app) = broken();
    let started = begin(
        &mut app,
        Start::Check(Options {
            coverage: true,
            ..Options::default()
        }),
    );
    assert_eq!(started, Some(Perspective::Check));
    assert_eq!(app.start_error(Perspective::Check), None);
    // The same numbers as `tyr coverage`.
    let cli = coverage::run(&app.ws, &coverage::CoverageArgs::default()).unwrap();
    let numbers = |r: &[coverage::RuleCoverage]| -> Vec<(String, usize, usize)> {
        r.iter()
            .map(|r| (r.rule.clone(), r.covered, r.total))
            .collect()
    };
    assert_eq!(numbers(&app.check.coverage), numbers(&cli.rules));
    let rows = app.check.rows();
    assert!(matches!(rows[0], Row::Rule(0)), "{rows:?}");
    assert_eq!(
        rows.iter().filter(|r| matches!(r, Row::Rule(_))).count(),
        cli.rules.len()
    );
    assert!(matches!(rows[app.check_sel], Row::Uncovered(_)), "{rows:?}");
    assert_eq!(focused_key(&app), "SW-BRK-2");
    // The footer at the start, z c among its keys.
    assert_eq!(app.status, "");
    app.fit(100);
    assert!(app.tree.visible, "the Check stays under 120 columns");
    assert!(screen(&app, 160, 30).contains("Coverage: what tyr coverage finds"));
    let s = screen(&app, 100, 30);
    assert!(
        s.contains(" 2/2│") && s.contains("3/4") && !s.contains("2/2 ✓"),
        "{s}"
    );
    assert!(s.contains("SW-BRK-2"), "{s}");
    assert!(s.contains("z c problems"), "{s}");

    // z c: the problems, and back.
    view(&mut app, 'c');
    assert!(!app.check.options.coverage);
    assert!(matches!(app.check.rows()[0], Row::Group { .. }));
    let s = screen(&app, 160, 30);
    assert!(s.contains("Check: what tyr check finds"), "{s}");
    assert!(s.contains("z c coverage"), "{s}");
    view(&mut app, 'c');
    assert!(app.check.options.coverage);
    assert_eq!(app.status, "gaps: 3 rules, 2 met; 1 missing link");

    // The tree's paths limit both: SW-BRK-2 lies outside the system requirements.
    app.set_scope(&["requirements/system".to_string()]).unwrap();
    assert!(
        app.check
            .problems
            .iter()
            .all(|p| p.diagnostic.file != "requirements/software/brake-sw.md")
    );
    assert!(
        !app.check
            .problems
            .iter()
            .any(|p| p.diagnostic.message.contains("verifies")),
        "{:?}",
        app.check.problems
    );
    assert_eq!(app.check.problems.len(), 1);
    assert!(app.check.coverage.iter().all(|r| r.covered == r.total));
    app.set_scope(&[]).unwrap();
    assert_eq!(app.check.problems.len(), 2);

    // An unknown rule: an error before the terminal UI starts.
    let (_d, mut app) = example();
    let started = begin(
        &mut app,
        Start::Check(Options {
            coverage: true,
            rules: vec!["nope".into()],
            ..Options::default()
        }),
    );
    let e = app.start_error(started.unwrap()).unwrap();
    assert!(e.contains("unknown link type 'nope'"), "{e}");
}

/// <tyr-item id="9e1f4c27-6b83-4d5a-a0c8-35d7f2b94e16" type="unittest">
/// Coverage in Check says last how many of the links counted are suspect or have no review
/// recorded, readable in the narrow list too, and nothing without `review: true`.
/// <tyr-link type="verifies" target="fb116587-e9f0-4c8b-823b-8aad24ed4cad"></tyr-link>
/// </tyr-item>
#[test]
fn links_to_review_in_coverage() {
    let of = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/events-link-unreviewed");
    let d = tempfile::tempdir().unwrap();
    let dir = tyr_core::store::canonical(d.path()).unwrap();
    std::fs::copy(of.join("r.md"), dir.join("r.md")).unwrap();
    let model = std::fs::read_to_string(of.join("tyr-model.yaml")).unwrap();
    let shown = |model: &str, width: u16| {
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let ws = Workspace::open(&dir, tyr_core::api::Access::ReadOnly).unwrap();
        let mut app = App::new(ws, None).unwrap();
        let options = super::check::Options {
            coverage: true,
            ..Default::default()
        };
        begin(&mut app, Start::Check(options));
        screen(&app, width, 30)
    };
    let s = shown(&model, 160);
    assert!(s.contains("to review: 2 of the links counted (5"), "{s}");
    let s = shown(&model, 100);
    assert!(s.contains("to review: 2 of the link"), "{s}");
    let s = shown(&model.replace(", review: true", ""), 160);
    assert!(!s.contains("to review"), "{s}");
}

/// <tyr-item id="2dcdcb74-a301-4b1b-9684-9d6b04e34ea8" type="unittest">
/// Without the customer project, the Check's coverage shows its rule as `not checked`,
/// with no ✓, and the status line ends with what was not checked, as `tyr coverage` does.
/// <tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_not_checked_in_check() {
    use super::check::Options;
    let (d, _) = example();
    std::fs::remove_dir_all(d.path().join("../brake-customer-reqs")).unwrap();
    let s = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(s, Some("SYS-BRK-1")).unwrap();
    begin(
        &mut app,
        Start::Check(Options {
            coverage: true,
            ..Options::default()
        }),
    );
    let s = screen(&app, 160, 30);
    let line = s
        .lines()
        .find(|l| l.contains("Every tyr/brake-customer-reqs"))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(line.contains("not checked") && !line.contains('✓'), "{s}");
    assert!(!s.contains("0/0"), "{s}");
    view(&mut app, 'c');
    view(&mut app, 'c');
    assert_eq!(
        app.status,
        "covered: 2 rules, every item has its links; not checked: 1 rule, links into \
         tyr/brake-customer-reqs (not available)"
    );
}

/// <tyr-item id="51a99929-f2d2-4eed-804c-423bd99c2e61" type="unittest">
/// In a product whose requirements other projects satisfy, the Check's coverage and the
/// Model name the projects whose links cover its items; with one of them not available, the
/// item without a link is missing it in both, which say that the link may be there.
/// <tyr-link type="verifies" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"></tyr-link>
/// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_from_users_in_check_and_model() {
    use super::check::Options;
    let cases = tyr_core::store::canonical(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
        .unwrap()
        .join("../../validation/cases/coverage-from-users-unavailable");
    let ws = Workspace::open(&cases, tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, None).unwrap();
    begin(
        &mut app,
        Start::Check(Options {
            coverage: true,
            ..Options::default()
        }),
    );
    let s = screen(&app, 160, 30);
    let line = s.lines().find(|l| l.contains("Every prd_req")).unwrap();
    assert!(line.contains("1/2"), "{s}");
    let says = |s: &str| {
        assert!(s.contains("missing links may be in away (not avai"), "{s}");
        assert!(s.contains("covered by links in part (1 item)"), "{s}");
        assert!(s.contains("PRD-2") || s.contains("1 not linked"), "{s}");
    };
    says(&s);
    app.handle_key(key(KeyCode::Char('8')));
    says(&screen(&app, 160, 60));
}

/// <tyr-item id="c85ec9d3-d8dd-414d-a470-fb7baacbd84f" type="unittest">
/// A change in a linked project is read on the next look while another one is missing, also
/// after the linked projects changed places in the model, and after one of them went; one
/// that is back is read when another file changes, and its own changes from then on.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn linked_projects_are_followed_while_one_is_missing() {
    let d = tempfile::tempdir().unwrap();
    let top = tyr_core::store::canonical(d.path()).unwrap();
    let write = |file: &str, text: &str| {
        let path = file.split('/').fold(top.clone(), |p, c| p.join(c));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    // `p` uses `a` and `c`; `a` uses `gone`, `c` uses `e`: the order of the first two says
    // which number the others have.
    let model = |id: &str, uses: &[&str]| {
        let uses: String = (uses.iter())
            .map(|u| format!("  - {{id: x/{u}, path: ../{u}}}\n"))
            .collect();
        let text =
            format!("id: x/{id}\nitems:\n  - {{name: req, files: [markdown]}}\nexternals:\n{uses}");
        write(
            &format!("{id}/tyr-model.yaml"),
            text.trim_end_matches("externals:\n"),
        );
    };
    let item = |id: &str, title: &str| {
        let n = id.as_bytes()[0];
        let text = format!(
            "<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"req\">\n\n## {title}\n\n\
             </tyr-item>\n"
        );
        write(&format!("{id}/a.md"), &text);
    };
    for (id, uses) in [
        ("p", &["a", "c"][..]),
        ("a", &["gone"]),
        ("c", &["e"]),
        ("e", &[]),
    ] {
        model(id, uses);
        item(id, "First");
    }
    let ws = Workspace::open(&top.join("p"), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws.watched(), None).unwrap();
    let title = |app: &App, id: &str| {
        let snap = app.ws.snapshot().clone();
        let e = snap
            .external(id)
            .and_then(|e| Some(e.loaded()?.project.clone()))?;
        Some(e.items[0].title.clone())
    };
    let shows = |app: &App, title: Option<String>, is: &str, when: &str| {
        assert_eq!(title.as_deref(), Some(is), "{when}: {}", app.status);
    };
    model("p", &["c", "a"]);
    assert!(app.files_changed());
    item("e", "After the order changed");
    assert!(app.files_changed());
    shows(&app, title(&app, "x/e"), "After the order changed", "order");

    std::fs::rename(top.join("c"), top.join("c-away")).unwrap();
    std::fs::rename(top.join("a"), top.join("a-away")).unwrap();
    std::fs::rename(top.join("c-away"), top.join("c")).unwrap();
    assert!(app.files_changed());
    assert!(title(&app, "x/a").is_none());
    item("e", "After one went");
    assert!(app.files_changed());
    shows(&app, title(&app, "x/e"), "After one went", "gone");

    std::fs::rename(top.join("a-away"), top.join("a")).unwrap();
    item("p", "Another file");
    assert!(app.files_changed());
    shows(&app, title(&app, "x/a"), "First", "back");
    item("a", "Changed after it was back");
    assert!(app.files_changed());
    shows(
        &app,
        title(&app, "x/a"),
        "Changed after it was back",
        "back and changed",
    );
}

/// <tyr-item id="54cffd51-0e2e-4271-a234-936742582357" type="unittest">
/// The views commands open with --tui: `list`'s flags as one query that finds what
/// `tyr list` finds; the tree with obsolete items and a list selected (`trace --up`);
/// Review; Impact with a base, and the error without version control or with an
/// unknown revision.
/// <tyr-link type="verifies" target="b7492f43-1ad8-46f5-b5c5-60bacd2ca573"></tyr-link>
/// </tyr-item>
#[test]
fn starts_from_commands() {
    use super::app::Perspective;
    use tyr_core::api::list::{ListArgs, as_query, list};
    let (_d, mut app) = example();
    let ids = |app: &App, args: &ListArgs| -> Vec<String> {
        let mut v: Vec<String> = list(&app.ws, args)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.summary.id)
            .collect();
        v.sort();
        v
    };
    let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let cases = [
        ListArgs {
            types: strings(&["sw_req"]),
            ..Default::default()
        },
        ListArgs {
            types: strings(&["sw_req", "test"]),
            field: strings(&["asil=D"]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["status="]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["status"]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["status= "]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["latency_ms=1e1"]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["latency_ms=10.0"]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["latency_ms=10"]),
            ..Default::default()
        },
        ListArgs {
            field: strings(&["standard"]),
            ..Default::default()
        },
        ListArgs {
            linked_to: Some("SYS-BRK-1".into()),
            ..Default::default()
        },
        ListArgs {
            query: Some("title.contains(\"brake\")".into()),
            field: strings(&["asil=B"]),
            ..Default::default()
        },
    ];
    for args in &cases {
        let q = as_query(&app.ws, args).unwrap().unwrap();
        let by_query = ListArgs {
            query: Some(q.clone()),
            ..Default::default()
        };
        assert_eq!(ids(&app, args), ids(&app, &by_query), "{q}");
    }
    assert!(as_query(&app.ws, &ListArgs::default()).unwrap().is_none());
    let e = as_query(
        &app.ws,
        &ListArgs {
            field: strings(&["standard=https://example.com/x"]),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(e.message.contains("url field 'standard'"), "{e}");
    // The query filters the tree as `tyr tui -q` does.
    let q = as_query(&app.ws, &cases[0]).unwrap().unwrap();
    app.apply_filter(&q).unwrap();
    assert_eq!(app.tree.match_count(), Some(ids(&app, &cases[0]).len()));
    assert_eq!(app.filter_label().as_deref(), Some(q.as_str()));

    // `trace --up --obsolete`: obsolete items shown, the upstream list selected.
    let (_d, mut app) = example();
    let started = begin(
        &mut app,
        Start::Tree {
            obsolete: true,
            side: Some(Side::Up),
        },
    );
    assert_eq!(started, None);
    assert!(app.tree.show_obsolete);
    assert_eq!((app.active, app.pane), (Side::Up, Pane::Lists));

    // Review.
    let started = begin(&mut app, Start::Review);
    app.load();
    assert_eq!(app.start_error(started.unwrap()), None);
    assert_eq!(app.perspective, Perspective::Review);

    // Impact: not without version control.
    let started = begin(&mut app, Start::Impact { base: None });
    let e = app.start_error(started.unwrap()).unwrap();
    assert!(e.contains("version control"), "{e}");
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    let started = begin(
        &mut app,
        Start::Impact {
            base: Some("HEAD~1".into()),
        },
    );
    assert_eq!(app.start_error(started.unwrap()), None);
    assert_eq!(app.perspective, Perspective::Impact);
    assert_eq!(app.impact.as_ref().unwrap().base.as_deref(), Some("HEAD~1"));
    app.fit(100);
    assert!(app.tree.visible, "the Impact stays under 120 columns");
    // As at the start: from Browse.
    app.set_perspective(Perspective::Browse);
    let started = begin(
        &mut app,
        Start::Impact {
            base: Some("nope".into()),
        },
    );
    let e = app.start_error(started.unwrap()).unwrap();
    assert!(e.contains("nope"), "{e}");
}

/// The example with an error (an invalid status in SYS-BRK-2) and a gap (no test
/// verifies SW-BRK-2).
fn broken() -> (Example, App) {
    let (d, _) = example();
    let p = d.path();
    let edit = |file: &str, from: &str, to: &str| {
        let path = p.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file}: no '{from}'");
        std::fs::write(path, text.replacen(from, to, 1)).unwrap();
    };
    edit(
        "requirements/system/brake.md",
        r#"asil="B" status="review""#,
        r#"asil="B" status="maybe""#,
    );
    let test = std::fs::read_to_string(p.join("tests/test_light.py")).unwrap();
    let line = test
        .lines()
        .find(|l| l.contains("tyr-link type=\"verifies\""))
        .unwrap();
    edit("tests/test_light.py", &format!("{line}\n"), "");
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, Some("SYS-BRK-1")).unwrap();
    (d, app)
}

/// <tyr-item id="398fc58a-12c0-4a66-9a9d-f259017df558" type="unittest">
/// Started in the directory of a `tyr-index.yaml`, the terminal UI opens the project
/// it names, on the item asked for, and reads it again from there.
/// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
/// </tyr-item>
#[test]
fn starts_in_the_project_an_index_names() {
    let (d, _) = example();
    let top = d.path().parent().unwrap();
    std::fs::write(top.join("tyr-index.yaml"), "projects: [brake]\n").unwrap();
    let ws = Workspace::open(top, tyr_core::api::Access::ReadWrite).unwrap();
    assert_eq!(ws.project().model.root, d.path());
    let mut app = App::new(ws, Some("SYS-BRK-1")).unwrap();
    assert!(screen(&app, 160, 40).contains("SYS-BRK-1"));
    app.ws.refresh().unwrap();
    app.load();
    assert!(screen(&app, 160, 40).contains("SYS-BRK-1"));
}

/// <tyr-item id="78e1fddd-bc87-4a28-a952-b9060f4517f7" type="unittest">
/// With suspect links, opening Check says in the status line what `tyr check` adds:
/// the command that lists the items further down.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn check_names_where_to_look_after_suspect_links() {
    let (d, _) = example();
    let f = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&f).unwrap().replace(
        "when the driver presses the brake pedal",
        "as soon as the driver presses the brake pedal",
    );
    std::fs::write(&f, text).unwrap();
    let s = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(s, Some("SYS-BRK-1")).unwrap();
    app.handle_key(key(KeyCode::Char('4')));
    assert!(
        app.status
            .contains("(`tyr trace KEY --down` for 1cb97a70, SW-BRK-1)"),
        "{}",
        app.status
    );
}

/// <tyr-item id="0f7b3c58-d1a6-4e92-b4c7-6a5e8d2f9b19" type="unittest">
/// Links that lead nowhere are a group of Check after the gaps, before the other warnings, named
/// as in the browser. Enter goes from one, in prose or in an item, to its line in its document.
/// <tyr-link type="verifies" target="6ff5e026-7d12-4328-9048-2c4f23fbe234"></tyr-link>
/// </tyr-item>
#[test]
fn check_lists_broken_links() {
    use super::app::Perspective;
    use super::check::Row;
    let (d, _) = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(
        &model,
        format!("broken_links: warn\nplain_keys: warn\n{text}"),
    )
    .unwrap();
    let sys = d.path().join("requirements/system/brake.md");
    let mut text = std::fs::read_to_string(&sys).unwrap();
    for k in 0..60 {
        text.push_str(&format!("\nLine {k}.\n"));
    }
    text.push_str("\n## Last\n\nSee [it](gone.md).\n\nAs SYS-BRK-2 says.\n");
    std::fs::write(&sys, text).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.handle_key(key(KeyCode::Char('4')));
    let rows = app.check.rows();
    let at = rows
        .iter()
        .position(|r| matches!(r, Row::Group { label, count: 1 } if label == "Broken links"));
    let at = at.expect("the group");
    let later = |r: &Row| matches!(r, Row::Group { label, .. } if label.starts_with("Warnings"));
    assert!(
        rows[at..].iter().any(later) && !rows[..at].iter().any(later),
        "{rows:?}"
    );
    app.check_sel = at + 1;
    let s = screen(&app, 160, 40);
    assert!(s.contains("brake.md:168  the link"), "{s}");
    // In full beside the list: it is in no item.
    assert!(s.contains("Broken link ─"), "{s}");
    let path = tyr_core::shell::command_here("'(PATH)'");
    assert!(s.contains(&format!("{path}`")), "{s}");
    assert!(s.contains("enter to its line"), "{s}");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.perspective, Perspective::Document);
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/system/brake.md"
    );
    let s = screen(&app, 160, 30);
    assert!(s.contains("See it."), "{s}");
}

/// <tyr-item id="02702274-4fef-44dc-8d9f-03593caeff89" type="unittest">
/// Check lists the items without a rule's outgoing link under one heading, the rule; a link that
/// does not count is said beside the item that has it.
/// <tyr-link type="verifies" target="6ff5e026-7d12-4328-9048-2c4f23fbe234"></tyr-link>
/// </tyr-item>
#[test]
fn check_lists_missing_outgoing_links_by_rule() {
    use super::check::Row;
    let d = tempfile::tempdir().unwrap();
    let model = concat!(
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: sys\n  - name: req\nlinks:\n",
        "  - {name: refines, from: req, to: sys, require_outgoing: true}\n",
    );
    std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
    let id = |n: usize| format!("{n:08}-0000-4000-8000-000000000000");
    let link = format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(9));
    let text: String = [
        ("sys", 9, " obsolete=\"true\"", ""),
        ("req", 1, "", ""),
        ("req", 2, "", &link),
        ("req", 3, "", ""),
    ]
    .iter()
    .map(|(ty, n, more, link)| {
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\"{more}>\nText {n}\n{link}</tyr-item>\n\n",
            id(*n)
        )
    })
    .collect();
    std::fs::write(d.path().join("r.md"), text).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.handle_key(key(KeyCode::Char('4')));
    let rows = app.check.rows();
    let of_rule = "Gaps: needs at least one outgoing 'refines' link to sys";
    assert!(
        matches!(&rows[..], [Row::Group { label, count: 3 }, ..] if label == of_rule),
        "{rows:?}"
    );
    let s = screen(&app, 160, 30);
    let said = "Text 2  the link to 00000009 does not";
    assert!(s.contains(said), "{s}");
}

/// <tyr-item id="96e09844-92fe-44e5-92a1-b08bd4748b64" type="unittest">
/// Perspectives and Check: the header tabs and counts; 4 shows what check finds in
/// groups with counts, the selection passing over headings and focusing each problem's
/// item, enter going on to its links, 1 back to the tree; ✗ and ! beside items in the
/// tree and the lists; the focused item's problems and the missing link in the pane of
/// its side; 4 selects the focused item's problem, also from Check's own lists, else
/// keeps the row selected last and focuses its item; after a fix and a rescan the
/// problem is gone; a clean project says so.
/// <tyr-link type="verifies" target="4f43a673-49b9-42bd-ae9c-c48a445f5465"></tyr-link>
/// <tyr-link type="verifies" target="6ff5e026-7d12-4328-9048-2c4f23fbe234"></tyr-link>
/// </tyr-item>
#[test]
fn check_perspective() {
    use super::app::Perspective;
    use super::check::{Kind, Row};
    let (d, mut app) = broken();
    let head = screen(&app, 160, 30).lines().next().unwrap().to_string();
    assert!(
        head.contains("1 Browse") && head.contains("4 Check (2)"),
        "{head}"
    );
    assert!(head.contains("1 error") && head.contains("1 gap"), "{head}");
    assert_eq!(
        (app.check.count(Kind::Error), app.check.count(Kind::Gap)),
        (1, 1)
    );

    // The tree marks both items.
    app.fit(160);
    let s = screen(&app, 160, 30);
    let line = |s: &str, key: &str| s.lines().find(|l| l.contains(key)).unwrap().to_string();
    assert!(line(&s, "SYS-BRK-2 Brake light").contains('✗'), "{s}");
    assert!(!line(&s, "SYS-BRK-1 Brake on").contains('✗'), "{s}");

    // Check: headings with counts; the selection starts on the first problem.
    app.handle_key(key(KeyCode::Char('4')));
    assert_eq!(app.perspective, Perspective::Check);
    assert_eq!(app.pane, Pane::Tree);
    let rows = app.check.rows();
    assert!(matches!(&rows[0], Row::Group { label, count: 1 } if label == "Errors"));
    assert!(
        matches!(&rows[2], Row::Group { label, count: 1 } if label.starts_with("Gaps: needs at least one incoming 'verifies'"))
    );
    assert_eq!(app.check_sel, 1);
    assert_eq!(focused_key(&app), "SYS-BRK-2");
    let s = screen(&app, 160, 30);
    assert!(s.contains("Check: what tyr check finds"), "{s}");
    assert!(s.contains("field 'status'"), "{s}");
    assert!(
        s.contains("✗ field 'status': 'maybe'"),
        "the item's problems: {s}"
    );
    // Down passes over the heading to the gap; its missing link shows downstream.
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.check_sel, 3);
    assert_eq!(focused_key(&app), "SW-BRK-2");
    let s = screen(&app, 160, 30);
    assert!(s.contains("✗ missing: verifies from test"), "{s}");
    assert!(line(&s, "Downstream (0)").contains("Downstream"), "{s}");
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.check_sel, 3, "the last problem");
    app.handle_key(key(KeyCode::Home));
    assert_eq!(app.check_sel, 1);
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.pane, Pane::Lists);
    // The lists mark the item with the error.
    app.focus_key_for_test("SW-BRK-2");
    assert!(line(&screen(&app, 200, 30), "SYS-BRK-2 Brake light").contains('✗'));

    // 3 selects the focused item's problem.
    app.handle_key(key(KeyCode::Char('1')));
    app.focus_key_for_test("SW-BRK-2");
    app.handle_key(key(KeyCode::Char('4')));
    assert_eq!(app.check_sel, 3);
    assert_eq!(focused_key(&app), "SW-BRK-2");
    // An item without a problem: the row selected last, its item focused.
    app.handle_key(key(KeyCode::Char('1')));
    app.focus_key_for_test("SYS-BRK-1");
    app.handle_key(key(KeyCode::Char('4')));
    assert_eq!(app.check_sel, 3);
    assert_eq!(focused_key(&app), "SW-BRK-2");
    // From Check's own lists, on to another item with a problem: 3 selects its row.
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.pane, Pane::Lists);
    app.focus_key_for_test("SYS-BRK-2");
    app.handle_key(key(KeyCode::Char('4')));
    assert_eq!(app.check_sel, 1);
    assert_eq!(focused_key(&app), "SYS-BRK-2");

    // Fixed and rescanned: the problem is gone.
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys)
        .unwrap()
        .replace("status=\"maybe\"", "status=\"review\"");
    std::fs::write(&sys, text).unwrap();
    app.handle_key(key(KeyCode::Char('r')));
    assert_eq!(app.check.count(Kind::Error), 0);
    assert!(
        screen(&app, 160, 30)
            .lines()
            .next()
            .unwrap()
            .contains("4 Check (1)")
    );
    app.handle_key(key(KeyCode::Char('1')));
    assert_eq!(app.perspective, Perspective::Browse);
    assert!(screen(&app, 160, 30).contains("Tree by trace"));

    // A clean project.
    let (_d, mut app) = example();
    assert!(
        screen(&app, 160, 30)
            .lines()
            .next()
            .unwrap()
            .contains("✓ no problems")
    );
    app.handle_key(key(KeyCode::Char('4')));
    assert!(app.status.contains("no problems"), "{}", app.status);
    assert!(screen(&app, 160, 30).contains("No problems."));
}

/// The Review perspective's state, or why it is not shown.
fn rev(app: &App) -> &super::review::ReviewView {
    app.review()
        .unwrap_or_else(|| panic!("not in the Review perspective: {}", app.status))
}

/// The Review perspective's rows: `# label count` for a heading, else `item type target`.
fn review_rows(app: &App) -> Vec<String> {
    use super::review::{Row, name};
    let r = rev(app);
    r.rows
        .iter()
        .map(|row| match row {
            Row::Section(heading) => format!("== {heading}"),
            Row::Small(k) => {
                let open = if r.is_open(*k) { "v" } else { ">" };
                format!("{open} {} {}", r.groups[*k].words, r.members[*k].len())
            }
            Row::Group { label, count } => format!("# {label} {count}"),
            Row::Link(i) => {
                let l = &r.links[*i];
                format!("{} {} {}", name(&l.item), l.link_type, name(&l.target))
            }
        })
        .collect()
}

/// <tyr-item id="8e6bc122-8064-4902-ae58-ea8537e88c61" type="unittest">
/// The Review perspective reads its list without the reviewed versions and looks up the
/// selected link's alone: the other links have none until selected, the target pane says
/// `finding the version reviewed…` meanwhile, a link looked up is not looked up again,
/// and the list read again looks up only the selected link's. The versions of all come with
/// the groups of equal changes.
/// <tyr-link type="verifies" target="802800b7-a812-49c8-9cf5-519643955393"></tyr-link>
/// </tyr-item>
#[test]
fn review_looks_up_the_selected_links_version() {
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    let found = std::mem::take(&mut app.group_wait);
    press(&mut app, KeyCode::Char('5'));
    let r = rev(&app);
    assert_eq!(r.sel, 1);
    assert_eq!(
        (r.current().unwrap().reviewed_version.as_ref()).map(|c| c.summary.as_str()),
        Some("First")
    );
    let unread = |app: &App| {
        (rev(app).links.iter())
            .filter(|l| l.reviewed_version.is_none())
            .count()
    };
    assert_eq!((unread(&app), rev(&app).looked.len()), (1, 1));
    // The next link: looked up once no key waits, its pane saying so until then.
    assert_eq!(app.handle_key(key(KeyCode::Down)), Action::Load);
    assert!(app.pending() && rev(&app).version_pending);
    let s = screen(&app, 160, 40);
    assert!(s.contains("finding the version reviewed…"), "{s}");
    app.load();
    assert!(!rev(&app).version_pending);
    assert_eq!((unread(&app), rev(&app).looked.len()), (0, 2));
    assert!(screen(&app, 160, 40).contains("the reviewed version"));
    // Back: known already.
    press(&mut app, KeyCode::Up);
    assert!(!rev(&app).version_pending);
    // Read again: the selected link's version only.
    press(&mut app, KeyCode::Char('r'));
    assert!(app.pending());
    app.load();
    assert_eq!((unread(&app), rev(&app).looked.len()), (1, 1));
    app.group_wait = found;
    app.load();
    assert!(!app.pending());
    assert_eq!((unread(&app), rev(&app).looked.len()), (0, 2));
}

/// <tyr-item id="948dd674-1b69-478f-a8da-8eabd91dd48f" type="unittest">
/// The Review perspective: no tab without `review: true`, and 5 says how to turn it
/// on; with it the tab counts the links to review, the list groups the suspect links by
/// target and the unreviewed ones last, the selection focuses the item a link is written
/// in, shown top right (5 selects the focused item's link, else one to it, and keeps the
/// row back from the Log), and the diff shows what changed in the target since the
/// reviewed commit; R marks one link reviewed, writes the fingerprint, says how many are
/// left and moves to the next link of the group, and is refused read-only; Enter goes
/// to the item in Browse, d opens the target's log with the reviewed version marked,
/// Esc goes back, space in the diff opens the actions only; without version control,
/// and for a link never reviewed, the target is shown as it is with a note saying why.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn review_perspective() {
    use super::app::Perspective;
    use super::diff::Versions;
    use super::review::Pane as RevPane;
    use tyr_core::api::review::{NEVER, NO_VCS};

    // Without a reviewed link type: no tab, and the key says how to turn it on.
    let (d, mut app) = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("review: true", "review: false")).unwrap();
    app.reload().unwrap();
    assert!(!screen(&app, 160, 30).contains("Review"));
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.perspective, Perspective::Browse);
    assert!(app.status.contains("review: true"), "{}", app.status);
    std::fs::write(&model, text).unwrap();
    app.reload().unwrap();

    // Without version control: nothing to review, then a changed target shown as it
    // is, with why.
    let s = screen(&app, 160, 30);
    assert!(s.contains(" 5 Review ") && !s.contains("5 Review ("), "{s}");
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.perspective, Perspective::Review);
    assert!(review_rows(&app).is_empty());
    assert!(screen(&app, 160, 30).contains("Nothing to review."));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Browse);
    let sys = d.path().join("requirements/system/brake.md");
    let edit = |file: &Path, from: &str, to: &str| {
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(file, text.replacen(from, to, 1)).unwrap();
    };
    edit(&sys, "when the driver presses", "once the driver presses");
    app.reload().unwrap();
    assert!(screen(&app, 160, 30).contains("5 Review (2)"));
    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 160, 40);
    assert!(
        s.contains(NO_VCS) && s.contains("╭ SYS-BRK-1  rendered"),
        "{s}"
    );
    assert!(s.contains("once the driver presses"), "{s}");
    press(&mut app, KeyCode::Char('s'));
    assert!(
        app.status.contains("no change to compare"),
        "{}",
        app.status
    );

    // A link never reviewed: in a group of its own, its target shown with why.
    let sw = d.path().join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    let attr = r#" reviewed="v2:sha256:4f43cdaae277598c""#;
    assert!(text.contains(attr));
    std::fs::write(&sw, text.replacen(attr, "", 1)).unwrap();
    press(&mut app, KeyCode::Char('r'));
    // The event loop reads what is pending once no key waits.
    assert!(app.pending());
    app.load();
    let rows = review_rows(&app);
    assert_eq!(
        rows,
        [
            "# SYS-BRK-1 changed (suspect) 2",
            "SW-BRK-1 refines SYS-BRK-1",
            "1cb97a70 verifies SYS-BRK-1",
            "# Unreviewed 1",
            "SW-BRK-2 refines SYS-BRK-2",
        ],
        "{rows:?}"
    );
    press(&mut app, KeyCode::End);
    assert_eq!(rev(&app).sel, 4);
    assert!(screen(&app, 160, 40).contains(NEVER));
    drop(app);

    // With version control: SYS-BRK-1 changed after its links were reviewed in First.
    let Some((d, mut app)) = with_history() else {
        return;
    };
    assert!(screen(&app, 160, 30).contains("5 Review (2)"));
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.perspective, Perspective::Review);
    assert_eq!(
        review_rows(&app),
        [
            "# SYS-BRK-1 changed (suspect): text 2",
            "SW-BRK-1 refines SYS-BRK-1",
            "1cb97a70 verifies SYS-BRK-1"
        ]
    );
    // SYS-BRK-1 was focused, a target: the first link of its group is selected (the
    // heading is passed over), and the item it is written in focused.
    assert_eq!(rev(&app).sel, 1);
    let focused = app.focused_id().unwrap();
    assert_eq!(
        app.ws
            .summary(app.ws.graph().by_id[&focused])
            .key
            .as_deref(),
        Some("SW-BRK-1")
    );
    let l = rev(&app).current().unwrap();
    let first = l.reviewed_version.clone().expect("the reviewed commit");
    assert_eq!(first.summary, "First");
    let diff = rev(&app).diff.as_ref().unwrap();
    assert_eq!(
        diff.versions,
        Versions::Range {
            base: first.id.clone(),
            head: None
        }
    );
    let s = screen(&app, 160, 40);
    assert!(s.contains("SW-BRK-1  refines → SYS-BRK-1"), "{s}");
    assert!(s.contains("Pedal to actuator latency"), "{s}");
    assert!(
        s.contains(&format!(
            "╭ SYS-BRK-1 since {}, the reviewed version",
            &first.id[..8]
        )),
        "{s}"
    );
    assert!(s.contains("brakes once"), "{s}");
    // The diff's settings work as in the Log.
    view(&mut app, 'W');
    assert!(rev(&app).diff.as_ref().unwrap().words);
    // Tab goes through the panes; t hides the list.
    press(&mut app, KeyCode::Tab);
    assert_eq!(rev(&app).pane, RevPane::Item);
    press(&mut app, KeyCode::Tab);
    assert_eq!(rev(&app).pane, RevPane::Diff);
    // Space in the diff opens the actions only, as everywhere.
    let scrolled = rev(&app).diff.as_ref().unwrap().scroll;
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Actions(_)));
    assert_eq!(rev(&app).diff.as_ref().unwrap().scroll, scrolled);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Review);
    press(&mut app, KeyCode::Char('t'));
    assert!(!screen(&app, 160, 30).contains("2 links to review"));
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(rev(&app).pane, RevPane::List);

    // d: the target's log, the reviewed version marked; Esc comes back.
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(
        diff_of(&app).versions,
        Versions::Range {
            base: first.id.clone(),
            head: None
        }
    );
    assert!(hist(&app).log.mark.is_some());
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Review);

    // Enter: the item in Browse; 4 comes back to the same link.
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Browse);
    assert_eq!(app.focused_id(), Some(focused.clone()));
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(rev(&app).sel, 1);
    // From an item with a link to review, 4 opens at its link; back from the Log the
    // row stays.
    press(&mut app, KeyCode::Char('1'));
    app.focus_key_for_test("1cb97a70");
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(rev(&app).sel, 2);
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(rev(&app).sel, 2);
    press(&mut app, KeyCode::Up);
    assert_eq!(rev(&app).sel, 1);

    // Read-only: R is refused and nothing is written. Started on 1cb97a70, the list
    // read on entering opens at its link.
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut ro = App::new(ws, Some("1cb97a70")).unwrap();
    press(&mut ro, KeyCode::Char('5'));
    assert_eq!(rev(&ro).sel, 2);
    press(&mut ro, KeyCode::Char('R'));
    assert!(ro.status.contains("read-only"), "{}", ro.status);
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);

    // R on the group's last link: reviewed, and the link of the same group left
    // above it selected.
    press(&mut app, KeyCode::Down);
    assert_eq!(rev(&app).sel, 2);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.status, "reviewed 1cb97a70 verifies → SYS-BRK-1; 1 left; U takes it back",
        "{}",
        app.status
    );
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
    assert_eq!(
        review_rows(&app),
        [
            "# SYS-BRK-1 changed (suspect): text 1",
            "SW-BRK-1 refines SYS-BRK-1"
        ]
    );
    assert_eq!(rev(&app).sel, 1);
    assert!(screen(&app, 160, 30).contains("5 Review (1)"));
    // R again: the fingerprint is written, nothing is left.
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.status,
        "reviewed SW-BRK-1 refines → SYS-BRK-1; nothing left to review; \
         U takes it back",
        "{}",
        app.status
    );
    assert!(
        !std::fs::read_to_string(&sw)
            .unwrap()
            .contains("v2:sha256:ddcaac33df16733a")
    );
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(app.status, "nothing to review");
    let s = screen(&app, 160, 30);
    assert!(
        s.contains(" 5 Review ") && s.contains("Nothing to review."),
        "{s}"
    );
    // The help opens at the Review keys.
    press(&mut app, KeyCode::Char('?'));
    let s = screen(&app, 160, 40);
    assert!(s.contains("mark the selected link reviewed"), "{s}");
}

/// <tyr-item id="1f0eb191-864d-4553-85c8-8bd4fb29fc0a" type="unittest">
/// `R` in Review marks a link only for the text shown: when the target changes on disk after it
/// was drawn, `R` writes nothing, says so, stays on the link and shows the new text, with
/// version control its new diff, and the next `R` marks it; also for a target of another
/// project. A target put back meanwhile as it was reviewed is said to wait no more, and a link
/// moved to with nothing read yet is not marked.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn review_marks_only_what_was_shown() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let sys = "requirements/system/brake.md";
    let sw = d.path().join("requirements/software/brake-sw.md");
    let written = || std::fs::read_to_string(&sw).unwrap();
    let before = written();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('5'));
    assert!(screen(&app, 160, 40).contains("brakes once"));
    edit_later(
        &d,
        sys,
        "once the driver presses",
        "a minute after the driver presses",
    );
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status
            .starts_with("SYS-BRK-1 changed while you read it: look again, then R"),
        "{}",
        app.status
    );
    assert_eq!(written(), before);
    assert_eq!(rev(&app).current().unwrap().item.name(), "SW-BRK-1");
    let s = screen(&app, 160, 40);
    assert!(s.contains("minute after"), "{s}");
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status
            .starts_with("reviewed SW-BRK-1 refines → SYS-BRK-1; 1 left; U takes it back"),
        "{}",
        app.status
    );
    assert_ne!(written(), before);

    // Moved to, nothing read yet: R waits for it.
    let l = rev(&app).current().unwrap().clone();
    app.rev.as_mut().unwrap().follow();
    assert_eq!(app.handle_key(key(KeyCode::Char('R'))), Action::Load);
    assert_eq!(app.status, tyr_core::api::review::STILL_READING);
    app.load();
    assert_eq!(rev(&app).current().unwrap().item.id, l.item.id);
    // Put back as it was reviewed.
    edit_later(
        &d,
        sys,
        "a minute after the driver presses",
        "when the driver presses",
    );
    edit_later(
        &d,
        sys,
        r#"asil="D" status="review""#,
        r#"asil="D" status="approved""#,
    );
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status
            .starts_with("1cb97a70 verifies → SYS-BRK-1 no longer waits for review"),
        "{}",
        app.status
    );

    // Another project's target.
    let (d, mut app) = example();
    let cus = "../brake-customer-reqs/requirements/customer.md";
    edit_later(&d, cus, "150 ms", "120 ms");
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('5'));
    assert!(screen(&app, 160, 40).contains("120 ms"));
    let before = std::fs::read_to_string(d.path().join(sys)).unwrap();
    edit_later(&d, cus, "120 ms", "9 s");
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status
            .starts_with("CUS-BRK-2 changed while you read it"),
        "{}",
        app.status
    );
    assert_eq!(std::fs::read_to_string(d.path().join(sys)).unwrap(), before);
    assert!(screen(&app, 160, 40).contains("9 s"));
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status.starts_with("reviewed SYS-BRK-1"),
        "{}",
        app.status
    );
}

/// <tyr-item id="7280b5b1-8bd6-44cd-bc40-487238f07ed5" type="unittest">
/// A link pointed at that was reviewed meanwhile opens the item in Browse with that link
/// selected and says that it no longer waits, whether Review was read before or not: no other
/// link is selected in Review, ready for `R`. A link taken out of the item is said to be no
/// longer there, and one that still waits opens in Review.
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_pointed_link_that_waits_no_more_opens_in_browse() {
    use super::app::{Pane, Perspective};
    let to = "7712bd70-d5e9-4d9f-92a2-e1c40e5490e6";
    let point = |app: &mut App, ty: &str| {
        let link = Place::Link {
            item: "SW-BRK-1".into(),
            link_type: ty.into(),
            target: to.into(),
        };
        app.requests.clear();
        app.incoming(Incoming::Point(request("t1", 100, vec![link])));
        press(app, KeyCode::Char('!'));
        press(app, KeyCode::Enter);
        if app.pending() {
            app.load();
        }
    };
    for read_before in [false, true] {
        let (d, mut app) = example();
        let sys = "requirements/system/brake.md";
        edit_later(
            &d,
            sys,
            "when the driver presses",
            "once the driver presses",
        );
        app.reload().unwrap();
        if read_before {
            press(&mut app, KeyCode::Char('5'));
            press(&mut app, KeyCode::Char('1'));
        }
        point(&mut app, "refines");
        assert_eq!(app.perspective, Perspective::Review, "{}", app.status);
        assert_eq!(rev(&app).current().unwrap().item.name(), "SW-BRK-1");
        // Reviewed; the latency test's link still waits.
        press(&mut app, KeyCode::Char('R'));
        assert_eq!(rev(&app).current().unwrap().item.name(), "1cb97a70");
        press(&mut app, KeyCode::Char('1'));
        if !read_before {
            app.rev = None;
        }
        point(&mut app, "refines");
        assert_eq!(app.perspective, Perspective::Browse, "{}", app.status);
        assert!(
            (app.status).contains("SW-BRK-1 refines → SYS-BRK-1 no longer waits for review"),
            "{}",
            app.status
        );
        assert_eq!(
            app.focused_id(),
            Some(
                app.ws
                    .item_ref(app.ws.resolve_any("SW-BRK-1").unwrap())
                    .id
                    .clone()
            )
        );
        assert_eq!(app.pane, Pane::Lists);
        let selected = &app.up[app.sel_up];
        assert_eq!(selected.item, app.ws.resolve_any(to).unwrap());
        // A link the item does not have.
        point(&mut app, "satisfies");
        assert_eq!(app.perspective, Perspective::Browse);
        assert!(
            (app.status).contains("SW-BRK-1 satisfies → SYS-BRK-1 is no longer there"),
            "{}",
            app.status
        );
    }
}

/// <tyr-item id="5f9c0e2d-c21f-4eaa-ad60-4bd419618158" type="unittest">
/// Review comes to rest on a link whose target cannot be read or compared: with an id two items
/// share nothing is read again and again, and `R` gives the reason, marking nothing; where the
/// comparison fails, the target is shown as it is now under the reason, and `R` marks that.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn review_rests_where_a_target_cannot_be_read() {
    let (d, mut app) = example();
    let sys = "requirements/system/brake.md";
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    edit_later(
        &d,
        sys,
        "when the driver presses",
        "once the driver presses",
    );
    let copy = format!("<tyr-item id=\"{SYS_1}\" type=\"sys_req\">\nA copy.\n</tyr-item>\n");
    std::fs::write(d.path().join("requirements/system/copy.md"), copy).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(rev(&app).current().unwrap().target.id, SYS_1);
    assert!(!app.pending(), "{}", app.status);
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status.contains("is the id of 2 items"),
        "{}",
        app.status
    );
    assert!(!app.pending());
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);

    let Some((d, mut app)) = with_history() else {
        return;
    };
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    app.focus_key_for_test("SW-BRK-1");
    app.handle_key(key(KeyCode::Char('5')));
    app.load();
    let r = app.rev.as_mut().unwrap();
    r.follow();
    let v = super::diff::Versions::Range {
        base: "no-such-version".into(),
        head: None,
    };
    r.diff = Some(super::diff::DiffView::new(Some(SYS_1.into()), v));
    app.load();
    assert!(!app.pending());
    let s = screen(&app, 160, 40);
    assert!(s.contains("cannot show what changed:"), "{s}");
    assert!(s.contains("once the driver presses"), "{s}");
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status.starts_with("reviewed SW-BRK-1"),
        "{}",
        app.status
    );
    assert_ne!(std::fs::read_to_string(&sw).unwrap(), before);
}

/// <tyr-item id="cb3d9779-22e8-4251-a336-8524053abdd4" type="unittest">
/// A file without tags that another program rewrites in place to hold `SW-BRK-3`, with
/// no walk due, is read before a write: a key `SW-BRK-#` given in the TUI becomes
/// `SW-BRK-4`, not the key already taken. So also when the rewrite keeps the file's
/// length and time, as on a clock counting in 2 s, right after the TUI read it.
/// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_sees_a_file_tagged_in_place() {
    let tagged = "# Notes\n\n```xml tyr\n\
                  <tyr-item id=\"6f1d2c3b-4a5e-4f60-9b7c-8d9e0a1b2c3d\" type=\"sw_req\" \
                  asil=\"B\" status=\"draft\">\n```\n\n### Noted elsewhere\n\n\
                  The brake software shall note.\n\n\
                  ```xml tyr\n<tyr-field name=\"key\">SW-BRK-3</tyr-field>\n</tyr-item>\n```\n";
    for same_stamp in [false, true] {
        let (d, mut app) = example();
        let notes = d.path().join("requirements/software/notes.md");
        let untagged = format!("{:<1$}\n", "# Notes\n\nNo items yet.", tagged.len() - 1);
        assert_eq!(untagged.len(), tagged.len());
        std::fs::write(&notes, untagged).unwrap();
        assert!(app.files_changed(), "a new file");
        app.load();
        app.walk_every = std::time::Duration::from_secs(3600);
        // In place: the directory's time stays, only a walk sees it.
        let was = std::fs::metadata(&notes).unwrap().modified().unwrap();
        std::fs::write(&notes, tagged).unwrap();
        let time = if same_stamp {
            was
        } else {
            std::time::SystemTime::now() + std::time::Duration::from_secs(5)
        };
        (std::fs::File::options().write(true).open(&notes).unwrap())
            .set_modified(time)
            .unwrap();
        assert!(!app.files_changed(), "a look does not see it");
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "SW-BRK-2");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('n'));
        typed(&mut app, "Light self test");
        press(&mut app, KeyCode::Enter); // title
        press_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
        );
        typed(&mut app, "SW-BRK-#");
        press(&mut app, KeyCode::Enter); // key
        typed(&mut app, "B");
        press(&mut app, KeyCode::Enter); // asil (picker)
        take_first(&mut app); // the link
        assert!(
            app.status.starts_with("created SW-BRK-4 after SW-BRK-2, "),
            "same stamp: {same_stamp}: {}",
            app.status
        );
        let taken = (app.ws.project().items.iter())
            .filter(|it| it.fields.get("key").and_then(|k| k.as_str()) == Some("SW-BRK-3"));
        assert_eq!(taken.count(), 1);
    }
}

/// <tyr-item id="c17427cc-8180-499c-87e5-0a7de19e07c9" type="unittest">
/// A write in the TUI reads again only the file it wrote, once the files are settled,
/// and takes it as read without another walk: the next walk finds nothing changed.
/// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_reads_only_what_it_wrote() {
    let (d, mut app) = example();
    fn age(dir: &Path) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
            if e.file_type().unwrap().is_dir() {
                age(&e.path());
            } else {
                let f = std::fs::File::options().write(true).open(e.path());
                f.unwrap().set_modified(t).unwrap();
            }
        }
    }
    // The external project beside it too: nothing is racy, nothing read but the write.
    age(d.path().parent().unwrap());
    app.reload().unwrap();
    app.walk_every = std::time::Duration::from_secs(3600);
    assert!(!app.files_changed_by(true));
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-2");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    typed(&mut app, "status");
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "approved");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("draft → approved"), "{}", app.status);
    let sw = d.path().join("requirements/software/brake-sw.md");
    let p = app.ws.project();
    let written = std::fs::metadata(&sw).unwrap().len();
    assert_eq!(p.bytes_scanned, written, "{}", app.status);
    assert!(!app.files_changed_by(true), "the write was read again");
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c08" type="unittest">
/// A tag of another project moved, and no file changed: Check says at the next look that the
/// copy is no longer the version the model names.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn a_moved_version_is_checked_again() {
    let (d, mut app) = example();
    let lib = d.path().parent().unwrap().join("brake-customer-reqs");
    if !git(&lib, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let commit = || assert!(git(&lib, &["add", "-A"]) && git(&lib, &["commit", "-qm", "c"]));
    let customer = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&customer).unwrap();
    std::fs::write(&customer, text.replacen("150 ms", "120 ms", 1)).unwrap();
    commit();
    assert!(git(&lib, &["tag", "old"]));
    std::fs::write(&customer, &text).unwrap();
    commit();
    assert!(git(&lib, &["tag", "v1"]));
    let model = d.path().join("tyr-model.yaml");
    let named = std::fs::read_to_string(&model).unwrap().replacen(
        "path: ../brake-customer-reqs",
        "path: ../brake-customer-reqs\n    version: v1",
        1,
    );
    std::fs::write(&model, named + "\nvcs: git\n").unwrap();
    app.reload().unwrap();
    let differs = |app: &App| {
        let all = tyr_core::check::check(&app.ws.snapshot().world());
        all.iter()
            .any(|d| d.code.as_str() == "external-version-differs")
    };
    assert!(!differs(&app));
    app.files_changed_by(false);
    assert!(!app.files_changed_by(false));
    assert!(git(&lib, &["tag", "-f", "v1", "old"]));
    assert!(app.files_changed_by(false));
    assert!(differs(&app), "{}", app.status);
    let said = "A change in Brake system, customer requirements: check finds 1 more warning";
    assert_eq!(app.status, said);
    assert!(!app.files_changed_by(false), "told twice");
}

/// <tyr-item id="b5f43dd5-dd1d-49c7-af0a-50316655aae7" type="unittest">
/// Files changed on disk anywhere a scan looks: a new file in a new directory, a file
/// with tags changed and a change in an external project are each noticed and rescanned
/// once, reading again only the files with tags and those changed; a file without tags
/// that gains one in place only at the walk (`walk_every`, 15 s unless set) or on `r`;
/// a change under a `.tyrignore`d directory not at all.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn files_changed_anywhere() {
    let (d, mut app) = example();
    let p = d.path().to_path_buf();
    // Later each time, so that the time stamp moves on coarse file systems too.
    let tick = std::cell::Cell::new(5);
    let write = |path: &Path, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        tick.set(tick.get() + 5);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(tick.get());
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(later)
            .unwrap();
    };
    let item = |id: &str, key: &str| {
        format!(
            "```xml tyr\n<tyr-item id=\"{id}\" type=\"sys_req\" asil=\"B\" status=\"draft\">\n```\n\n\
             ### Added\n\nThe controller shall do more.\n\n\
             ```xml tyr\n<tyr-field name=\"key\">{key}</tyr-field>\n</tyr-item>\n```\n"
        )
    };
    let items = |app: &App| app.ws.project().items.len();
    let n = items(&app);
    assert!(!app.files_changed(), "nothing changed");

    // A new file in a directory that held no items.
    write(
        &p.join("notes/new/extra.md"),
        &item("0b6d7a43-55c4-4e8a-9a3e-0f2f3c7d0a11", "SYS-BRK-90"),
    );
    assert!(app.files_changed());
    assert_eq!(items(&app), n + 1);
    assert!(!app.files_changed(), "once");

    // A file without items, then with one.
    let plan = p.join("drafts/plan.md");
    write(&plan, "# Plan\n\nNo items yet.\n");
    assert!(app.files_changed());
    assert_eq!(items(&app), n + 1);
    write(
        &plan,
        &format!(
            "# Plan\n\n{}",
            item("5f0e2b91-7c3d-4a8e-b1f6-2d9c8e4a7b22", "SYS-BRK-91")
        ),
    );
    assert!(!app.files_changed(), "a look stats no file without tags");
    assert_eq!(app.walk_every, std::time::Duration::from_secs(15));
    app.walk_every = std::time::Duration::ZERO;
    assert!(app.files_changed(), "a tag added to a file that had none");
    assert_eq!(items(&app), n + 2);
    app.walk_every = std::time::Duration::from_secs(3600);
    // Known now: its next edit shows at the next look.
    write(
        &plan,
        &format!(
            "# Plan

{}",
            item("5f0e2b91-7c3d-4a8e-b1f6-2d9c8e4a7b22", "SYS-BRK-92")
        ),
    );
    assert!(app.files_changed(), "a file with tags");
    // Read again: the files with tags, not the others.
    write(
        &p.join("drafts/prose.md"),
        &"Prose without tags. ".repeat(500),
    );
    assert!(app.files_changed(), "a new file");
    write(
        &plan,
        &std::fs::read_to_string(&plan)
            .unwrap()
            .replace("Plan", "Plan B"),
    );
    assert!(app.files_changed());
    let full = tyr_core::api::Snapshot::load(&p).unwrap();
    assert!(app.ws.project().bytes_scanned < full.project.bytes_scanned - 9000);
    assert_eq!(app.ws.project().items.len(), full.project.items.len());
    // Another one gaining its first tag in place: found at once on `r`.
    let later = p.join("drafts/later.md");
    write(
        &later, "# Later
",
    );
    assert!(app.files_changed(), "a new file");
    write(
        &later,
        &format!(
            "# Later

{}",
            item("6a1f3c02-8d4e-4b9f-a2c7-3e0d9f5b8c33", "SYS-BRK-93")
        ),
    );
    assert!(!app.files_changed());
    app.handle_key(key(KeyCode::Char('r')));
    assert_eq!(items(&app), n + 3);

    // An external project's item changes.
    let customer = d
        .path()
        .parent()
        .unwrap()
        .join("brake-customer-reqs/requirements/customer.md");
    let text = std::fs::read_to_string(&customer).unwrap();
    write(
        &customer,
        &text.replacen("### Braking on demand", "### Braking when asked", 1),
    );
    assert!(app.files_changed(), "a change in an external project");
    let r = app.by_id("b87445d4-eba1-4e39-88c0-7eb57441c04c").unwrap();
    assert_eq!(app.ws.item_ref(r).title, "Braking when asked");
    assert!(!app.files_changed(), "once");

    // What the scan leaves out is not looked at either.
    std::fs::create_dir(p.join("scratch")).unwrap();
    write(&p.join(".tyrignore"), "scratch/\n");
    assert!(
        app.files_changed(),
        "the ignore file and the directory are new"
    );
    write(&p.join("scratch/x.md"), "# Scratch\n");
    assert!(!app.files_changed(), "an ignored directory");
}

/// <tyr-item id="e57c656d-9b42-465f-a7e6-7f60de51afb5" type="unittest">
/// Impact, only with version control: without it there is no tab and 5 says why;
/// with it the tab counts the changed items, the pane lists them and the items affected
/// downstream, the selection focuses each item, 5 selects the focused item's row (also
/// through a Log opened elsewhere; else the row selected last), d shows its diff since
/// the base and Esc comes back to the same row, b picks another base from the log, the tags
/// and the branches (the current one marked, filtered as typed) or lets one be typed, changed items are
/// marked ~; with no commit yet it says so.
/// <tyr-link type="verifies" target="dc67c49e-2d0c-435c-a4af-e4bf91b135c5"></tyr-link>
/// </tyr-item>
#[test]
fn impact_perspective() {
    use super::app::Perspective;
    use super::diff::Versions;
    // Without version control.
    let (_d, mut app) = example();
    assert!(app.impact.is_none());
    let s = screen(&app, 160, 30);
    assert!(!s.lines().next().unwrap().contains("Impact"), "{s}");
    assert!(!footer(&app, 200, 30).contains("5 impact"));
    app.handle_key(key(KeyCode::Char('6')));
    assert_eq!(app.perspective, Perspective::Browse);
    assert!(
        app.status.contains("needs version control"),
        "{}",
        app.status
    );

    // With version control: SYS-BRK-1 changed in "Second", and again uncommitted.
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let head = screen(&app, 160, 30).lines().next().unwrap().to_string();
    assert!(head.contains("6 Impact (1)"), "{head}");
    assert!(footer(&app, 200, 30).contains("6 impact"));
    app.handle_key(key(KeyCode::Char('6')));
    assert_eq!(app.perspective, Perspective::Impact);
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    let s = screen(&app, 160, 30);
    assert!(
        s.contains("Impact: changes since the last commit (b)"),
        "{s}"
    );
    assert!(
        s.contains("Modified") && s.contains("Affected downstream"),
        "{s}"
    );
    assert!(s.contains("via SYS-BRK-1 (suspect)"), "{s}");
    app.handle_key(key(KeyCode::Down));
    assert_eq!(focused_key(&app), "SW-BRK-1");
    // The changed item is marked ~ in the lists.
    let s = screen(&app, 200, 30);
    let up = s.lines().find(|l| l.contains("SYS-BRK-1 Brake")).unwrap();
    assert!(up.trim_end().ends_with("~│") || up.contains(" ~"), "{s}");
    // d: what changed in the item since the base.
    app.handle_key(key(KeyCode::Home));
    assert_eq!(app.handle_key(key(KeyCode::Char('d'))), Action::Load);
    app.load();
    assert_eq!(diff_of(&app).versions, Versions::WorkingTree);
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(app.perspective, Perspective::Impact, "back where it was");
    assert_eq!(focused_key(&app), "SYS-BRK-1", "on the same row");

    // 5 selects the focused item's row; for an item it does not list, the row selected
    // last stays and its item is focused.
    app.handle_key(key(KeyCode::Char('1')));
    app.focus_key_for_test("1cb97a70");
    app.handle_key(key(KeyCode::Char('6')));
    let at = app.impact.as_ref().unwrap().selected;
    assert!(at > 1, "not the first item: {at}");
    assert_eq!(app.focused_id().unwrap()[..8].to_string(), "1cb97a70");
    app.handle_key(key(KeyCode::Char('1')));
    app.focus_key_for_test("SYS-BRK-2");
    app.handle_key(key(KeyCode::Char('6')));
    assert_eq!(app.impact.as_ref().unwrap().selected, at);
    assert_eq!(app.focused_id().unwrap()[..8].to_string(), "1cb97a70");
    // Through a Log opened elsewhere: the focused item's row all the same.
    press(&mut app, KeyCode::Char('1'));
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(app.perspective, Perspective::Log);
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.perspective, Perspective::Impact);
    assert_ne!(app.impact.as_ref().unwrap().selected, at);
    assert_eq!(focused_key(&app), "SW-BRK-1");
    app.handle_key(key(KeyCode::Home));

    // b: the versions from the log, the current one marked and selected.
    let base_picker = |app: &mut App| {
        assert_eq!(app.handle_key(key(KeyCode::Char('b'))), Action::Load);
        app.load();
        match &app.mode {
            Mode::BasePicker(p) => p.clone(),
            _ => panic!("no base picker: {}", app.status),
        }
    };
    let p = base_picker(&mut app);
    let labels: Vec<&str> = p.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels.len(), 5, "{labels:?}");
    assert_eq!(labels[0], "● the last commit  (now)");
    assert!(labels[1].contains("  Second  tyr  1 item"), "{labels:?}");
    assert!(labels[2].contains("  First  tyr  "), "{labels:?}");
    assert!(labels[3].contains("  branch  "), "{labels:?}");
    assert!(
        labels[4].contains("Type a branch, tag or commit"),
        "{labels:?}"
    );
    assert_eq!(p.current().unwrap().value, "");
    let first = p.options[2].value.clone();
    assert_eq!(first.len(), 8);
    let s = screen(&app, 160, 30);
    assert!(s.contains("Impact: changes since (4/4)"), "{s}");
    // Since the first commit, both commits' changes count.
    typed(&mut app, "First");
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.status, format!("1 item changed since {first}"));
    assert!(screen(&app, 160, 30).contains(&format!("changes since {first}")));
    // The chosen version is marked the next time.
    let p = base_picker(&mut app);
    assert!(p.current().unwrap().label.starts_with("● ") && p.current().unwrap().value == first);
    app.handle_key(key(KeyCode::Esc));
    app.handle_key(key(KeyCode::Char('d')));
    app.load();
    assert_eq!(
        diff_of(&app).versions,
        Versions::Range {
            base: first.clone(),
            head: None
        }
    );
    app.handle_key(key(KeyCode::Esc));
    // A version typed in: a revision the log does not list, or an unknown one.
    base_picker(&mut app);
    app.handle_key(key(KeyCode::End));
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Wizard(_)));
    answer(&mut app, "HEAD~1");
    assert!(
        app.status.contains("1 item changed since HEAD~1"),
        "{}",
        app.status
    );
    base_picker(&mut app);
    app.handle_key(key(KeyCode::End));
    app.handle_key(key(KeyCode::Enter));
    answer(&mut app, "nope");
    let (_, value, error) = question(&app);
    assert_eq!(value, "nope");
    assert!(error.is_some_and(|e| e.contains("unknown revision")));
    app.handle_key(key(KeyCode::Esc));
    assert!(
        screen(&app, 160, 30).contains("changes since HEAD~1"),
        "kept"
    );
    // Back to the last commit.
    base_picker(&mut app);
    typed(&mut app, "last commit");
    app.handle_key(key(KeyCode::Enter));
    assert!(screen(&app, 160, 30).contains("changes since the last commit"));

    // A repository without a commit yet.
    let _ = d;
    let (e, _) = example();
    let p = e.path();
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    assert!(git(p, &["init", "-q"]));
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.handle_key(key(KeyCode::Char('6')));
    assert!(screen(&app, 160, 30).contains("no commits yet"));
}

/// <tyr-item id="b0c080c6-fa0f-4126-a8f1-07031f7d9ece" type="unittest">
/// The versions Impact compares with name tags and branches: `v0.9` and Enter takes the tag,
/// not the commit whose subject holds it nor the longer names, which follow; a branch of the
/// tag's name is a row of its own, its kind beside it, and is compared with; `HEAD~1` works
/// at once by the last row, which names what is typed; an unknown one is refused with the
/// list still open. The base taken is named in the status line and marked the next time.
/// Of more than 200 tags the older ones are listed once typed. A tag that cannot be read
/// leaves the commits to choose from.
/// <tyr-link type="verifies" target="dc67c49e-2d0c-435c-a4af-e4bf91b135c5"></tyr-link>
/// </tyr-item>
#[test]
fn impact_compares_with_a_tag_or_branch() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let p = d.path();
    let out = |args: &[&str]| {
        let o = tyr_core::vcs::command_outside_repository("git")
            .arg("-C")
            .arg(p)
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    };
    let (first, second) = (out(&["rev-parse", "HEAD~1"]), out(&["rev-parse", "HEAD"]));
    assert!(git(p, &["tag", "-a", "-m", "Release", "v0.9", "HEAD~1"]));
    assert!(git(p, &["tag", "v0.9.1", "HEAD~1"]));
    assert!(git(p, &["branch", "v0.9", "HEAD"]));
    // A commit that names the tag and changes an item.
    edit_later(
        &d,
        "requirements/system/brake.md",
        "once the driver",
        "when a driver",
    );
    assert!(git(p, &["commit", "-qam", "Prepare v0.9 notes"]));
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('6'));
    let open = |app: &mut App| {
        press(app, KeyCode::Char('b'));
        app.load();
        assert!(matches!(app.mode, Mode::BasePicker(_)), "{}", app.status);
    };
    let rows = |app: &App| -> Vec<String> {
        let Mode::BasePicker(p) = &app.mode else {
            panic!("no list: {}", app.status)
        };
        p.filtered
            .iter()
            .map(|&i| p.options[i].label.trim().to_string())
            .collect()
    };
    open(&mut app);
    for w in [160, 100, 70] {
        let s = screen(&app, w, 40);
        for h in ["── Commits", "── Tags", "── Branches"] {
            assert!(s.contains(h), "{w} {h}: {s}");
        }
    }
    typed(&mut app, "v0.9");
    let r = rows(&app);
    assert!(r[0].starts_with("tag     v0.9  "), "{r:?}");
    assert!(r[1].starts_with("branch  v0.9  "), "{r:?}");
    assert!(r[2].starts_with("tag     v0.9.1  "), "{r:?}");
    assert!(r[3].contains("Prepare v0.9 notes"), "{r:?}");
    assert_eq!(r[4], "Compare with `v0.9`");
    assert_eq!(r.len(), 5, "{r:?}");
    let s = screen(&app, 70, 40);
    assert!(
        s.contains("tag     v0.9 ") && s.contains("branch  v0.9 "),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    let said = format!("1 item changed since v0.9 (tag, {})", &first[..8]);
    assert_eq!(app.status, said);
    // It is marked, and the branch beside it is another version.
    open(&mut app);
    let r = rows(&app);
    let marked: Vec<_> = r.iter().filter(|r| r.starts_with('●')).collect();
    assert!(
        marked.len() == 1 && marked[0].contains("tag     v0.9 "),
        "{r:?}"
    );
    typed(&mut app, "v0.9");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let said = format!("1 item changed since v0.9 (branch, {})", &second[..8]);
    assert_eq!(app.status, said);

    open(&mut app);
    typed(&mut app, "HEAD~1");
    assert_eq!(rows(&app), ["Compare with `HEAD~1`"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "1 item changed since HEAD~1");
    open(&mut app);
    typed(&mut app, "nope");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains("unknown revision 'nope'"),
        "{}",
        app.status
    );
    assert_eq!(rows(&app), ["Compare with `nope`"]);
    assert!(screen(&app, 160, 40).contains("changes since HEAD~1"));
    press(&mut app, KeyCode::Esc);

    // Typed by its name it is the tag, as git reads it; a branch named like the start of a
    // commit's id marks that branch only.
    let short = &second[..2];
    assert!(git(p, &["branch", short, "HEAD"]));
    for (base, row) in [
        ("v0.9", "tag     v0.9 "),
        (short, &format!("branch  {short} ")),
    ] {
        app.set_base_for_test(base);
        open(&mut app);
        let r = rows(&app);
        let marked: Vec<_> = r.iter().filter(|r| r.starts_with('●')).collect();
        assert!(marked.len() == 1 && marked[0].contains(row), "{base} {r:?}");
        press(&mut app, KeyCode::Esc);
    }
    // Too many to list: the older ones are found by typing.
    let tags: String = (0..205)
        .map(|n| format!("create refs/tags/t{n:03} {first}\n"))
        .collect();
    let list = p.join(".git/tags-to-make");
    std::fs::write(&list, tags).unwrap();
    let made = tyr_core::vcs::command_outside_repository("git")
        .arg("-C")
        .arg(p)
        .args(["update-ref", "--stdin"])
        .stdin(std::fs::File::open(&list).unwrap())
        .status()
        .unwrap();
    assert!(made.success());
    open(&mut app);
    let listed = rows(&app).iter().filter(|r| r.starts_with("tag  ")).count();
    assert_eq!(listed, 200);
    press(&mut app, KeyCode::Home);
    for _ in 0..5 {
        press(&mut app, KeyCode::Down);
    }
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("Tags: the newest 200 of 207, type to find any"),
        "{s}"
    );
    for n in 0..205 {
        let name = format!("t{n:03}");
        press_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
        );
        typed(&mut app, &name);
        assert!(rows(&app)[0].contains(&format!("  {name}  ")), "{name}");
    }
    press(&mut app, KeyCode::Esc);

    // One that cannot be read: the commits are listed still, and why no tags are.
    std::fs::write(
        p.join(".git/refs/tags/lost"),
        format!("{}\n", "1".repeat(40)),
    )
    .unwrap();
    open(&mut app);
    let r = rows(&app);
    assert!(r.iter().any(|r| r.contains("Prepare v0.9 notes")), "{r:?}");
    assert!(!r.iter().any(|r| r.starts_with("tag  ")), "{r:?}");
    assert!(screen(&app, 160, 40).contains("no tags and branches: "));
}

/// <tyr-item id="34e62ab4-168e-4491-bcb8-fe8317caa20c" type="unittest">
/// Impact lists an item whose link was only reviewed in a Reviewed group after the
/// changed ones, and does not mark it changed in the lists, nor count it as changed in its
/// tab and in what is said of a base.
/// <tyr-link type="verifies" target="dc67c49e-2d0c-435c-a4af-e4bf91b135c5"></tyr-link>
/// </tyr-item>
#[test]
fn impact_groups_reviews() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let args = tyr_core::api::review::ReviewArgs {
        items: vec!["SW-BRK-1".into()],
        to: Some("SYS-BRK-1".into()),
        ..Default::default()
    };
    tyr_core::api::review::run(&mut ws, &args).unwrap();
    app.reload().unwrap();
    app.handle_key(key(KeyCode::Char('6')));
    let s = screen(&app, 160, 30);
    let modified = s.find("Modified").expect("a Modified group");
    let reviewed = s.find("Reviewed").unwrap_or_else(|| panic!("{s}"));
    assert!(modified < reviewed, "{s}");
    assert!(s[reviewed..].contains("SW-BRK-1"), "{s}");
    let r = app.impact.as_ref().unwrap();
    let sw = app
        .ws
        .project()
        .items
        .iter()
        .find(|it| it.title.starts_with("Pedal"));
    assert!(!r.changed.contains(&sw.unwrap().id), "{s}");
    assert!(s.contains("6 Impact (1)"), "{s}");
    let said = app.set_impact_base(None).unwrap();
    assert_eq!(said, "1 item changed since");
}

/// <tyr-item id="322a1f19-5cf6-45cb-adca-8b4478866da1" type="unittest">
/// Impact marks each affected item with what its link needs: (reviewed since) or (suspect),
/// at 160 columns and at 70, where the list has the whole width, ✓ or ! in a pane too narrow
/// for the words, at 100; a changed item downstream of another is counted below
/// them, on a line the selection passes over, and marked on its own row. An item only
/// reviewed has a row in each group: entering selects the first, and moving stops at both.
/// <tyr-link type="verifies" target="dc67c49e-2d0c-435c-a4af-e4bf91b135c5"></tyr-link>
/// </tyr-item>
#[test]
fn impact_marks_what_needs_work() {
    use super::impact::Row;
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let args = tyr_core::api::review::ReviewArgs {
        items: vec!["SW-BRK-1".into()],
        to: Some("SYS-BRK-1".into()),
        ..Default::default()
    };
    tyr_core::api::review::run(&mut ws, &args).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('6'));
    for width in [160, 100, 70] {
        let s = screen(&app, width, 40);
        let rows = |key: &str| -> Vec<String> {
            let pane = s.lines().filter_map(|l| l.split('│').nth(1));
            pane.filter(|l| l.contains(key))
                .map(str::to_string)
                .collect()
        };
        let sw = rows(" SW-BRK-1");
        assert_eq!(sw.len(), 2, "{s}");
        let (done, waits) = match width {
            100 => ("✓", "(suspect)"),
            _ => ("(reviewed since)", "(suspect)"),
        };
        assert!(sw[1].trim_end().ends_with(done), "{width}: {s}");
        let last = rows("Measures the ");
        assert!(last[0].trim_end().ends_with(waits), "{width}: {s}");
    }
    // In its Reviewed row, then in its affected one.
    let on = |app: &App| {
        let r = app.impact.as_ref().unwrap();
        let mark = match &r.rows[r.selected] {
            Row::Item { mark, .. } => mark.clone(),
            _ => panic!("on a heading"),
        };
        (r.selected, mark)
    };
    let (first, mark) = on(&app);
    assert_eq!((focused_key(&app).as_str(), mark), ("SW-BRK-1", None));
    for _ in 0..20 {
        press(&mut app, KeyCode::Down);
        if focused_key(&app) == "SW-BRK-1" && on(&app).0 > first {
            break;
        }
    }
    assert_eq!(on(&app).1.as_deref(), Some("reviewed since"));

    // Changed itself, not reviewed: counted, and marked where it stands.
    let test = d.path().join("tests/test_latency.cpp");
    let text = std::fs::read_to_string(&test).unwrap();
    std::fs::write(&test, text.replacen("below 10 ms", "below 9 ms", 1)).unwrap();
    app.reload().unwrap();
    app.open_impact(None);
    let r = app.impact.as_ref().unwrap();
    let said = r
        .rows
        .iter()
        .position(|r| matches!(r, Row::Said(_)))
        .unwrap();
    assert!(
        matches!(&r.rows[said], Row::Said(t) if t == "1 more changed itself: listed above"),
        "{:?}",
        r.rows
    );
    assert!(
        r.rows
            .iter()
            .any(|r| matches!(r, Row::Item { item, mark, .. }
            if item.short_id == "1cb97a70" && mark.as_deref() == Some("suspect"))),
        "{:?}",
        r.rows
    );
    press(&mut app, KeyCode::End);
    assert_ne!(on(&app).0, said);
}

/// <tyr-item id="57b69826-230f-46af-bfa0-f0a47e79e88d" type="unittest">
/// Below the affected items Impact lists what refers to a modified item: an item as a row to
/// go to, a line of a document's text as a line the selection passes over.
/// <tyr-link type="verifies" target="b211c339-e551-4fe6-ae7d-703894c432cf"></tyr-link>
/// </tyr-item>
#[test]
fn impact_lists_what_refers_to_a_change() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let file = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let at = text.find("SYS-BRK-2</tyr-field>").expect("SYS-BRK-2");
    let block = text[..at].rfind("```xml tyr").unwrap();
    let r = "<tyr-ref target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\">SYS-BRK-1</tyr-ref>";
    let new = format!("{}As {r} says.\n\n{}", &text[..block], &text[block..]);
    std::fs::write(&file, new).unwrap();
    assert!(git(d.path(), &["commit", "-qam", "Refer"]));
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        text.replacen("once the driver", "when the driver", 1),
    )
    .unwrap();
    app.reload().unwrap();
    app.open_impact(None);
    let s = screen(&app, 160, 40);
    assert!(s.contains("Refer to a change"), "{s}");
    assert!(s.contains("requirements/overview.md:6"), "{s}");
    press(&mut app, KeyCode::End);
    assert_eq!(focused_key(&app), "SYS-BRK-2", "{s}");
    let line = s.lines().find(|l| l.contains("SYS-BRK-2 ")).unwrap();
    assert!(line.contains("ref → SYS-BRK-1"), "{s}");
}

/// <tyr-item id="ac266cbc-8f88-42db-9165-77648c910125" type="unittest">
/// Impact says below its rows what the comparison leaves out and why: an external
/// project in another repository with a base chosen, one not available without, also when
/// no item changed and in a narrow terminal, where the rows keep half of the pane. With no
/// item changed it names the command that shows what a change would reach.
/// <tyr-link type="verifies" target="dc67c49e-2d0c-435c-a4af-e4bf91b135c5"></tyr-link>
/// </tyr-item>
#[test]
fn impact_shows_what_is_left_out() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let ext = d.path().parent().unwrap().join("brake-customer-reqs");
    assert!(git(&ext, &["init", "-q"]) && git(&ext, &["add", "-A"]));
    assert!(git(&ext, &["commit", "-qm", "Own"]));
    // Each version is in the history of the project here only.
    app.open_impact(Some("HEAD~1".into()));
    let flat = |s: &str| -> String {
        let pane: Vec<&str> = (s.lines())
            .filter_map(|l| l.split('│').nth(1))
            .map(str::trim)
            .collect();
        pane.join(" ")
    };
    let s = flat(&screen(&app, 160, 40));
    assert!(s.contains("Modified"), "{s}");
    let left_out = "project 'tyr/brake-customer-reqs': its changes are not counted: it is in";
    assert!(s.contains(left_out), "{s}");
    let s = flat(&screen(&app, 70, 24));
    assert!(s.contains("SYS-BRK-1") && s.contains("project"), "{s}");

    // Not available, and nothing changed.
    std::fs::rename(&ext, ext.with_file_name("gone")).unwrap();
    assert!(git(d.path(), &["commit", "-qam", "Third"]));
    app.reload().unwrap();
    app.open_impact(None);
    let s = flat(&screen(&app, 160, 40));
    assert!(s.contains("No item changed since the last commit"), "{s}");
    let before = "`tyr trace ITEM --down` shows what a change of an item would reach";
    assert!(s.contains(before), "{s}");
    assert!(s.contains("it is not available ("), "{s}");
}

/// <tyr-item id="116fff01-9d7d-4395-845b-950a837e876f" type="unittest">
/// Impact lists the items of a project that uses this one which a change reaches, by
/// `PROJECT:KEY` (the last part of the project's id, as in Current), sums them up per
/// project below the rows, and moving to one focuses it.
/// <tyr-link type="verifies" target="dc67c49e-2d0c-435c-a4af-e4bf91b135c5"></tyr-link>
/// </tyr-item>
#[test]
fn impact_lists_items_of_other_projects() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let ext = d.path().parent().unwrap().join("brake-customer-reqs");
    let add = |file: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(ext.join(file)).unwrap();
        std::fs::write(ext.join(file), text.replacen(from, to, 1)).unwrap();
    };
    let more = concat!(
        "externals:\n  - id: tyr/brake-example\n    path: ../brake\n",
        "links:\n  - name: relies_on\n    from: customer_req\n",
        "    to: tyr/brake-example:sys_req\n    direction: up\n\nitems:\n",
    );
    add("tyr-model.yaml", "items:\n", more);
    let link = concat!(
        "<tyr-link type=\"relies_on\" project=\"tyr/brake-example\" ",
        "target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n</tyr-item>",
    );
    add("requirements/customer.md", "</tyr-item>", link);
    app.reload().unwrap();
    app.open_impact(None);
    let s = screen(&app, 180, 50);
    assert!(
        s.contains("Reaches tyr/brake-customer-reqs (1 item)"),
        "{s}"
    );
    let on_it = |app: &App| {
        let (item, _) = app.impact.as_ref().unwrap().current().unwrap();
        item.project.is_some()
    };
    for _ in 0..40 {
        if on_it(&app) {
            break;
        }
        press(&mut app, KeyCode::Down);
    }
    assert!(on_it(&app));
    let f = app.focus.unwrap();
    assert!(!f.is_local());
    let (item, at) = app.impact.as_ref().unwrap().current().unwrap();
    assert_eq!((at, &item.id), (Some(f), &app.ws.item_ref(f).id));
    let s = screen(&app, 180, 50);
    assert!(s.contains(" brake-customer-reqs:CUS-BRK"), "{s}");
}

/// <tyr-item id="16635ef9-53e4-4f1b-beb7-2cbb8abbb933" type="unittest">
/// Going to an item's changes an agent points at selects that item's row in Impact, not
/// the first; for an item Impact does not list, the first row is selected and the status
/// line says so; a base that cannot be read is named there.
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn an_agents_change_selects_its_row() {
    use super::app::Perspective;
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    let mut go = |item: &str, base: Option<&str>| {
        press(&mut app, KeyCode::Char('1'));
        let id = format!("{item} {base:?}");
        let place = Place::Change {
            item: item.into(),
            base: base.map(Into::into),
        };
        app.incoming(Incoming::Point(request(&id, 100, vec![place])));
        press(&mut app, KeyCode::Char('!'));
        press(&mut app, KeyCode::Enter);
        app.requests.clear();
        let on = app.focus.map(|f| app.ws.item_ref(f).id.clone());
        let row = (app.impact.as_ref().unwrap().current()).map(|(i, _)| i.name());
        (app.perspective, on, row, app.status.clone())
    };
    let (p, on, row, status) = go("SW-BRK-1", None);
    assert_eq!(p, Perspective::Impact);
    assert_eq!(row.as_deref(), Some("SW-BRK-1"));
    assert!(on.unwrap().starts_with("8b8e724f"));
    assert!(!status.contains("not among"), "{status}");
    let (_, _, row, status) = go("SYS-BRK-2", Some("HEAD~1"));
    assert_eq!(row.as_deref(), Some("SYS-BRK-1"));
    assert!(
        status.contains("SYS-BRK-2 is not among the changes since HEAD~1: the first one is shown"),
        "{status}"
    );
    let (p, _, _, status) = go("SYS-BRK-2", Some("nope"));
    assert_eq!(p, Perspective::Browse);
    assert!(status.contains("unknown revision"), "{status}");
    // With Impact open already, its list stays and is not called the unread base's.
    press(&mut app, KeyCode::Char('6'));
    let place = Place::Change {
        item: "SYS-BRK-2".into(),
        base: Some("nope".into()),
    };
    app.incoming(Incoming::Point(request("open", 100, vec![place])));
    press(&mut app, KeyCode::Char('!'));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("unknown revision"), "{}", app.status);
    assert!(!app.status.contains("not among"), "{}", app.status);
}

/// <tyr-item id="18e80b7f-a5fc-4f62-b6f3-c31be122ec78" type="unittest">
/// Quick filters: f offers a query, types and statuses with counts, items with a
/// problem and items changed; each filters the tree, which says by what; the filter is
/// removed from the same list. Files changed on disk are rescanned, the status line
/// naming the item changed, and nothing happens while a dialog is open or nothing
/// changed; once the files are settled, a rescan reads only the file that changed.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn quick_filters_and_rescan() {
    let (d, mut app) = broken();
    let pick = |app: &mut App, text: &str| {
        app.handle_key(key(KeyCode::Char('f')));
        assert!(matches!(app.mode, Mode::QuickFilter(_)));
        typed(app, text);
        app.handle_key(key(KeyCode::Enter));
    };
    app.handle_key(key(KeyCode::Char('f')));
    let Mode::QuickFilter(p) = &app.mode else {
        panic!()
    };
    let labels: Vec<&str> = p.options.iter().map(|o| o.label.as_str()).collect();
    assert!(labels[0].starts_with("Write a query"), "{labels:?}");
    assert!(labels.contains(&"Items with a problem (2)"), "{labels:?}");
    assert!(labels.contains(&"Type: sw_req (2)"), "{labels:?}");
    assert!(labels.contains(&"Status: draft (1)"), "{labels:?}");
    assert!(
        !labels.iter().any(|l| l.starts_with("Changed")),
        "no vcs: {labels:?}"
    );
    assert!(!labels.contains(&"Remove the filter"));
    app.handle_key(key(KeyCode::Esc));

    pick(&mut app, "problem");
    assert_eq!(app.tree.match_count(), Some(2));
    assert!(screen(&app, 160, 30).contains("filter items with a problem"));
    pick(&mut app, "Type: sw");
    assert_eq!(app.filter.as_deref(), Some("type == \"sw_req\""));
    assert!(app.quick.is_none());
    assert_eq!(app.tree.match_count(), Some(2));
    pick(&mut app, "Status: draft");
    assert_eq!(app.tree.match_count(), Some(1));
    pick(&mut app, "Remove");
    assert!(app.filter.is_none() && app.tree.match_count().is_none());
    pick(&mut app, "Write");
    assert!(matches!(app.mode, Mode::Filter(_)));
    app.handle_key(key(KeyCode::Esc));

    // Files changed on disk: rescanned when no dialog is open.
    assert!(!app.files_changed(), "nothing changed");
    std::thread::sleep(std::time::Duration::from_millis(20));
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys)
        .unwrap()
        .replace("status=\"maybe\"", "status=\"review\"");
    std::fs::write(&sys, text).unwrap();
    // Make sure the time stamp moves, also on coarse file systems.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&sys)
        .unwrap()
        .set_modified(later)
        .unwrap();
    app.handle_key(key(KeyCode::Char('?')));
    assert!(!app.files_changed(), "not while a dialog is open");
    app.handle_key(key(KeyCode::Esc));
    assert!(app.files_changed());
    assert_eq!(
        app.status,
        "A change on disk: changed SYS-BRK-2 — A activity"
    );
    assert_eq!(app.check.count(super::check::Kind::Error), 0);
    assert!(!app.files_changed(), "once");
    // The parses are kept: once the files are settled (their time 2 s before the read),
    // a rescan reads only the file that changed.
    fn age(dir: &Path, secs: u64) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                age(&e.path(), secs);
            } else {
                let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
                let f = std::fs::File::options().write(true).open(e.path());
                f.unwrap().set_modified(t).unwrap();
            }
        }
    }
    age(d.path(), 60);
    assert!(app.files_changed());
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(&sys, text.replace("status=\"review\"", "status=\"draft\"")).unwrap();
    age(sys.parent().unwrap(), 30);
    assert!(app.files_changed());
    let p = app.ws.project();
    assert_eq!(p.bytes_scanned, std::fs::metadata(&sys).unwrap().len());

    // With version control, items changed can be picked.
    let Some((_e, mut app)) = with_history() else {
        return;
    };
    pick(&mut app, "Changed since");
    assert_eq!(app.tree.match_count(), Some(1));
    assert!(screen(&app, 160, 30).contains("filter changed since the last commit"));
}

/// <tyr-item id="c4bc9e7d-4dda-438f-a453-b89d0faf558f" type="unittest">
/// Links and the mouse: the link's title is underlined and its address hidden, a link
/// without a title shows its address; u opens it, or offers a pick of two;
/// a click on it opens it; a click on a list row selects it and a second walks; a
/// click on a tab switches the perspective; the wheel scrolls the text; M turns the
/// mouse off (shown in the header, clicks ignored) and on.
/// <tyr-link type="verifies" target="480bbc5b-23ee-4337-b1c5-e227cfdec7ed"></tyr-link>
/// <tyr-link type="verifies" target="e7316939-68fb-43d0-a114-6c54b86d6ad5"></tyr-link>
/// <tyr-link type="verifies" target="48ab8b2b-e670-4125-9514-16649e8186d6"></tyr-link>
/// </tyr-item>
#[test]
fn links_and_mouse() {
    use super::app::Perspective;
    use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mouse = |kind, column, row| MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    let click = |x, y| mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    let url = "https://en.wikipedia.org/wiki/ISO_26262";
    let (d, mut app) = example();
    assert_eq!(focused_key(&app), "SYS-BRK-1");

    // Underlined, with the address after it.
    let backend = ratatui::backend::TestBackend::new(160, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| ui::draw(f, &app)).unwrap();
    let buf = term.backend().buffer().clone();
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    let at = text.find("ISO 26262 functional").expect("the link");
    let cell = &buf.content()[text[..at].chars().count()];
    assert!(cell.modifier.contains(ratatui::style::Modifier::UNDERLINED));
    // The address is not shown: the link has a title.
    assert!(!screen(&app, 220, 30).contains(url));

    // u offers it with the reference to the item (overview.md names SYS-BRK-1), as the
    // actions menu does.
    app.handle_key(key(KeyCode::Char('u')));
    let s = screen(&app, 160, 30);
    assert!(
        s.contains("Open a link or go to a reference (3/3)")
            && s.contains("ref ← requirements/overview.md")
            && s.contains("query ← requirements/overview.md"),
        "{s}"
    );
    assert_eq!(
        app.handle_key(key(KeyCode::Enter)),
        Action::Open(url.into())
    );
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('u')));
    assert_eq!(
        app.handle_key(key(KeyCode::Enter)),
        Action::Open(url.into())
    );
    assert!(footer(&app, 200, 30).contains("u links/refs"));

    // A click on it opens it.
    let hits = app.hits.borrow().clone();
    let (r, u) = hits.links.first().expect("a link drawn").clone();
    assert_eq!(u, url);
    assert_eq!(
        app.handle_mouse(click(r.x + 2, r.y)),
        Action::Open(url.into())
    );

    // A list row: selected by a click, walked to by a second.
    let (down, offset) = hits.down.unwrap();
    assert_eq!(offset, 0);
    app.handle_mouse(click(down.x + 3, down.y + 1));
    assert_eq!(
        (app.pane, app.active, app.sel_down),
        (Pane::Lists, Side::Down, 1)
    );
    app.handle_mouse(click(down.x + 3, down.y + 1));
    assert_ne!(focused_key(&app), "SYS-BRK-1");
    // A tab.
    screen(&app, 160, 30);
    let tab = app.hits.borrow().tabs[3];
    assert_eq!(tab.1, Perspective::Check);
    app.handle_mouse(click(tab.0.x + 1, tab.0.y));
    assert_eq!(app.perspective, Perspective::Check);
    app.handle_key(key(KeyCode::Char('1')));
    // The wheel over the text.
    app.focus_key_for_test("SW-BRK-1");
    screen(&app, 160, 14);
    let text_area = app.hits.borrow().text.unwrap();
    app.handle_mouse(mouse(
        MouseEventKind::ScrollDown,
        text_area.x + 1,
        text_area.y,
    ));
    assert!(app.scroll > 0);

    // M: off, shown, clicks ignored; on again.
    assert_eq!(
        app.handle_key(key(KeyCode::Char('M'))),
        Action::Mouse(false)
    );
    assert!(app.status.contains("drag to select text"), "{}", app.status);
    assert!(
        screen(&app, 160, 30)
            .lines()
            .next()
            .unwrap()
            .contains("mouse off")
    );
    let tab = app.hits.borrow().tabs[1];
    assert_eq!(app.handle_mouse(click(tab.0.x + 1, tab.0.y)), Action::None);
    assert_eq!(app.perspective, Perspective::Browse);
    assert_eq!(app.handle_key(key(KeyCode::Char('M'))), Action::Mouse(true));
    assert!(
        !screen(&app, 160, 30)
            .lines()
            .next()
            .unwrap()
            .contains("mouse off")
    );

    // Two links: u offers a pick.
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "      - {name: standard, type: url, show: true}\n",
        "      - {name: standard, type: url, show: true}\n      - {name: spec, type: url}\n",
    );
    std::fs::write(&model, text).unwrap();
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap().replacen(
        r#"asil="D" status="approved""#,
        r#"asil="D" status="approved" spec="[Brake spec](https://example.com/brake)""#,
        1,
    );
    std::fs::write(&sys, text).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-1");
    assert_eq!(app.handle_key(key(KeyCode::Char('u'))), Action::None);
    let Mode::LinkPicker(p) = &app.mode else {
        panic!("no link picker")
    };
    // The two web links, the reference from overview.md and its table's query.
    assert_eq!(p.options.len(), 4);
    typed(&mut app, "brake");
    assert_eq!(
        app.handle_key(key(KeyCode::Enter)),
        Action::Open("https://example.com/brake".into())
    );
    // A link without a title shows its address, underlined.
    let text = std::fs::read_to_string(&sys).unwrap().replacen(
        r#"spec="[Brake spec](https://example.com/brake)""#,
        r#"spec="https://example.com/brake""#,
        1,
    );
    std::fs::write(&sys, text).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-1");
    assert!(screen(&app, 220, 30).contains("Spec: https://example.com/brake"));
    // No web link, one reference standing in a document's text: the footer says u goes
    // to it, and u opens the document there with the item still in focus.
    app.focus_key_for_test("SW-BRK-1");
    app.pane = Pane::Lists;
    let f = footer(&app, 200, 30);
    assert!(f.contains("u go to ref"), "{f}");
    assert_eq!(app.handle_key(key(KeyCode::Char('u'))), Action::None);
    assert_eq!(app.perspective, Perspective::Document);
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/overview.md"
    );
    assert_eq!(focused_key(&app), "SW-BRK-1");
    // A reference in an item goes to that item.
    app.focus_key_for_test("SYS-BRK-2");
    let s = screen(&app, 220, 40);
    assert!(s.contains("ref ← SW-BRK-2: Brake light output"), "{s}");
    assert_eq!(
        app.follow(Action::Open("tyr:SW-BRK-2".into())),
        Action::None
    );
    assert_eq!(focused_key(&app), "SW-BRK-2");
    // No links: u says so.
    app.set_perspective(Perspective::Browse);
    app.focus_key_for_test("CUS-BRK-3");
    assert_eq!(app.handle_key(key(KeyCode::Char('u'))), Action::None);
    assert_eq!(
        app.status,
        "this item has no web links, autolinks or references"
    );
}

/// <tyr-item id="8051e321-13df-4a4b-9fd6-263b8270a349" type="unittest">
/// Every requirement of the Markdown example renders without leftover markup at 80
/// columns: no emphasis or strike markers, no backticks around inline code, no table
/// separator row, no link syntax; footnotes numbered; what has no terminal form (raw
/// HTML) is shown as written; the table's right-aligned column ends in the same column.
/// <tyr-link type="verifies" target="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8"></tyr-link>
/// </tyr-item>
#[test]
fn markdown_example_renders() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/markdown");
    let ws = Workspace::open(&root, tyr_core::api::Access::ReadOnly).unwrap();
    let text = |key: &str| -> Vec<String> {
        let i = ws.resolve(key).unwrap();
        super::markdown::render(&ws.item(i).data, 80)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    };
    for it in &ws.project().items {
        let key = it.fields["key"].as_str().unwrap().to_string();
        // Code blocks are shown as written: leave them out of the checks.
        let lines: Vec<String> = text(&key)
            .into_iter()
            .filter(|l| !l.starts_with('▏'))
            .collect();
        let all = lines.join("\n");
        assert!(
            lines.iter().all(|l| l.chars().count() <= 80),
            "{key}: {all}"
        );
        for marker in ["**", "~~", "](", "|---", "|:--", "- [x]"] {
            assert!(!all.contains(marker), "{key}: {marker:?} left in {all}");
        }
        if key != "MD-12" {
            assert!(!all.contains('`'), "{key}: a backtick left in {all}");
        }
    }
    let html = text("MD-11").join("\n");
    assert!(
        html.contains("<kbd>Ctrl</kbd>") && html.contains("[[_TOC_]]"),
        "{html}"
    );
    let notes = text("MD-14").join("\n");
    assert!(
        notes.contains("requirement[1]")
            && notes.contains("[^missing]")
            && notes.contains("\n1. A requirement reads best"),
        "{notes}"
    );
    let images = text("MD-9").join("\n");
    assert!(
        images.contains("[image: Block diagram of the brake controller]")
            && images.contains("[image: Timing of a brake request]"),
        "{images}"
    );
    assert!(
        text("MD-10")
            .iter()
            .any(|l| l == "keeps its line break, so that an address or a short verse")
    );
    // The right-aligned budget column ends in the same column on every row.
    let table: Vec<String> = text("MD-7")
        .into_iter()
        .filter(|l| l.contains('│'))
        .collect();
    assert_eq!(table.len(), 4, "{table:?}");
    let ends: Vec<usize> = table.iter().map(|l| l.chars().count()).collect();
    assert!(ends.windows(2).all(|w| w[0] == w[1]), "{table:?}");
    assert!(
        table[1].trim_end().ends_with(" 2") && table[3].ends_with("100"),
        "{table:?}"
    );
}

fn focused_key(app: &App) -> String {
    let s = app.ws.summary_ref(app.focus.unwrap());
    s.key.unwrap_or(s.title)
}

/// <tyr-item id="bebe1968-9769-47c4-90d4-7b3db81dd2ab" type="unittest">
/// Go to (`/`) with a key typed in full offers its item first, above a key it starts
/// (SW-BRK-1 above SW-BRK-10), one it is a scattered match of (SW-BRK-10 above
/// SW-BRK-1 with a stray `0` in its text) and one before it whose title starts with that
/// key, so Enter goes there. Other lists put the value typed in full first, and keep their
/// order for a part of one.
/// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
/// </tyr-item>
#[test]
fn go_to_puts_a_whole_key_first() {
    let (d, mut app) = example();
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    tyr_core::api::ops::find("create")
        .unwrap()
        .run(
            &mut ws,
            serde_json::json!({"type": "sw_req", "after": "SW-BRK-2", "title": "Hold 0 ms",
                "fields": {"key": "SW-BRK-10", "asil": "B"}}),
        )
        .unwrap();
    tyr_core::api::ops::find("create")
        .unwrap()
        .run(
            &mut ws,
            serde_json::json!({"type": "sw_req", "before": "SW-BRK-1",
                "title": "SW-BRK-1 is late", "fields": {"key": "SW-AAA-7", "asil": "B"}}),
        )
        .unwrap();
    app.reload().unwrap();
    for (typed_key, first) in [("SW-BRK-1", "SW-BRK-1"), ("SW-BRK-10", "SW-BRK-10")] {
        app.handle_key(key(KeyCode::Char('/')));
        typed(&mut app, typed_key);
        match &app.mode {
            Mode::Search(p) => {
                let label = &p.current().unwrap().label;
                assert!(label.starts_with(&format!("{first} ")), "{label}");
            }
            _ => panic!("not searching"),
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(focused_key(&app), first);
    }
    use super::app::{Opt, Picker};
    let values = ["not agreed", "agreed in part", "agreed"];
    let mut p = Picker::new("", values.iter().map(|v| Opt::new(*v, *v)).collect());
    for (input, order) in [("Agreed", [2, 0, 1]), ("agre", [0, 1, 2])] {
        p.input = input.into();
        p.refilter();
        assert_eq!(p.filtered, order, "{input}");
    }
}

/// <tyr-item id="cc8ced13-6e55-4dd6-999d-e4c4995aec7e" type="unittest">
/// Walk to a downstream item and back; back and forward through the items walked,
/// with a new walk ending the way forward; an empty list hands up and down to the
/// other; Home and End in a list.
/// <tyr-link type="verifies" target="9d6c778d-ad2c-447c-84e1-6ee65f1aa507"></tyr-link>
/// </tyr-item>
#[test]
fn walk_down_and_back() {
    let alt = |c| KeyEvent::new(c, KeyModifiers::ALT);
    let (_d, mut app) = example();
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    assert_eq!(app.up.len(), 2); // the customer requirements it satisfies
    assert_eq!(app.down.len(), 2); // SW-BRK-1 refines, test verifies
    assert_eq!(app.active, Side::Down);
    app.handle_key(key(KeyCode::Right));
    assert_eq!(focused_key(&app), "SW-BRK-1");
    // Walking back up selects where we came from.
    app.handle_key(key(KeyCode::Left));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(focused_key(&app), "SW-BRK-1");
    // Back again, then forward twice; at the end there is nothing more.
    app.handle_key(alt(KeyCode::Left));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    app.handle_key(alt(KeyCode::Right));
    assert_eq!(focused_key(&app), "SW-BRK-1");
    app.handle_key(alt(KeyCode::Right));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    app.handle_key(alt(KeyCode::Right));
    assert_eq!(app.status, "nothing to go forward to");
    // A new walk ends the way forward.
    app.handle_key(key(KeyCode::Backspace));
    app.handle_key(key(KeyCode::Left));
    assert!(app.forward.is_empty());

    // Home and End in a list.
    app.focus_key_for_test("SYS-BRK-1");
    app.active = Side::Down;
    app.handle_key(key(KeyCode::End));
    assert_eq!(app.sel_down, 1);
    app.handle_key(key(KeyCode::Home));
    assert_eq!(app.sel_down, 0);

    // An empty active list hands up and down to the other list.
    app.focus_key_for_test("SW-BRK-2");
    app.active = Side::Down;
    app.down.clear();
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.active, Side::Up);
    app.up.clear();
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.status, "no linked items");
}

/// <tyr-item id="4c2a3094-2382-4f12-91f3-c1fd664261d4" type="unittest">
/// Where left and right go is visible: arrows in the list titles in both layouts, the
/// inactive list's selection marked, the targets named in the footer. A walk from the
/// Check pane moves the keys to the lists, Tab returns with its selection kept, and
/// Enter in the tree goes to the item's links; in the diff, left and right step
/// versions.
/// <tyr-link type="verifies" target="9d6c778d-ad2c-447c-84e1-6ee65f1aa507"></tyr-link>
/// </tyr-item>
#[test]
fn navigation_targets_visible() {
    use super::app::Perspective;
    let (_d, mut app) = example();
    for split in [Split::Horizontal, Split::Vertical] {
        app.split = split;
        let s = screen(&app, 140, 36);
        assert!(
            s.contains("← Upstream (2)") && s.contains("Downstream (2) →"),
            "{s}"
        );
        // Active: downstream (▶); the upstream selection is still marked.
        assert!(s.contains("› satisfies → ↗ CUS-BRK-1"), "{s}");
        assert!(s.contains("▶ refines  ← SW-BRK-1"), "{s}");
    }
    app.split = Split::Horizontal;
    let foot = footer(&app, 160, 36);
    assert!(foot.starts_with(" ← CUS-BRK-1  → SW-BRK-1  "), "{foot}");
    assert!(
        foot.contains("⌫ back") && foot.trim_end().ends_with("? help"),
        "{foot}"
    );
    app.handle_key(key(KeyCode::Down));
    let foot = footer(&app, 160, 36);
    assert!(
        foot.starts_with(" ← CUS-BRK-1  → Measures the time from a…"),
        "{foot}"
    );
    // Too narrow for the targets: the keys only.
    assert!(!footer(&app, 60, 20).contains("→ "));

    // Enter in the tree goes to the links; a walk from Check moves the keys there.
    app.pane = Pane::Tree;
    app.tree.visible = true;
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.pane, Pane::Lists);
    let (_e, mut app) = broken();
    app.handle_key(key(KeyCode::Char('4')));
    let sel = app.check_sel;
    assert_eq!(focused_key(&app), "SYS-BRK-2");
    app.handle_key(key(KeyCode::Right));
    assert_eq!(focused_key(&app), "SW-BRK-2");
    assert_eq!((app.pane, app.active), (Pane::Lists, Side::Down));
    app.handle_key(key(KeyCode::BackTab));
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(app.pane, Pane::Tree);
    assert_eq!(app.perspective, Perspective::Check);
    assert_eq!(app.check_sel, sel, "the problem stays selected");
}

/// <tyr-item id="c0bae874-cb77-45a7-96e6-c290cd1baf06" type="unittest">
/// An external the model marks `readonly: true`: its items say so with the command in
/// its own directory, and opened with `--project` the TUI is read-only, refusing with the
/// reason.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_readonly_external_in_the_tui() {
    let (d, _) = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "    path: ../brake-customer-reqs\n",
        "    path: ../brake-customer-reqs\n    readonly: true\n",
    );
    std::fs::write(&model, text).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let ext = (ws
        .snapshot()
        .external("tyr/brake-customer-reqs")
        .unwrap()
        .location)
        .clone()
        .unwrap()
        .path;
    let mut app = App::new(ws, Some("SYS-BRK-1")).unwrap();
    app.handle_key(key(KeyCode::Left));
    assert_eq!(focused_key(&app), "CUS-BRK-1");
    app.handle_key(key(KeyCode::Char('a')));
    assert_eq!(
        app.status,
        format!(
            "CUS-BRK-1 belongs to project tyr/brake-customer-reqs, read-only from this \
             one: change it in its own directory (`{}`)",
            tyr_core::api::projects::in_own_directory(&ext, &"tui".into()).or_why()
        )
    );

    // `tyr --project tyr/brake-customer-reqs tui`: read-only, saying why.
    let home = tyr_core::api::Home {
        dir: d.path().to_path_buf(),
        vcs: None,
        id: "tyr/brake-customer-reqs".into(),
        read_only: Some("tui".into()),
    };
    let ws =
        (Workspace::open(&ext, tyr_core::api::Access::ReadWrite).unwrap()).with_home(Some(home));
    let why = ws.read_only_why().unwrap().to_string();
    assert!(
        why.ends_with(&format!(
            "(`{}`)",
            tyr_core::api::projects::in_own_directory(&ext, &"tui".into()).or_why()
        )),
        "{why}"
    );
    let mut app = App::new(ws, Some("CUS-BRK-1")).unwrap();
    assert!(
        screen(&app, 120, 30)
            .lines()
            .next()
            .unwrap()
            .contains("read-only")
    );
    app.handle_key(key(KeyCode::Char('a')));
    assert_eq!(app.status, why);
    assert!(matches!(app.mode, Mode::Browse));
}

/// <tyr-item id="e161c5ba-7ffa-4bc0-8f03-9e511454f025" type="unittest">
/// Items of an external project: listed upstream with their project id, walked to and
/// back, found by the search, offered as link targets where the rules allow, shown as
/// read-only, and not changed from the TUI; `P` shows the external projects.
/// <tyr-link type="verifies" target="62617420-e9b0-4808-8770-831024989675"></tyr-link>
/// </tyr-item>
#[test]
fn external_items() {
    let (d, mut app) = example();
    let ext = "tyr/brake-customer-reqs";
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    let ups: Vec<String> = app
        .up
        .iter()
        .map(|e| focused_key_of(&app, e.item))
        .collect();
    assert_eq!(ups, ["CUS-BRK-1", "CUS-BRK-2"]);
    assert!(app.up.iter().all(|e| !e.item.is_local() && e.outgoing));
    let shown = screen(&app, 240, 40);
    assert!(
        shown.contains("satisfies → ↗ CUS-BRK-1 Braking on demand  [tyr/brake-"),
        "{shown}"
    );
    // A narrow pane still shows the mark and the key.
    assert!(screen(&app, 120, 40).contains("↗ CUS-BRK-1"));

    // Walk up into the other project and back down.
    app.handle_key(key(KeyCode::Left));
    assert_eq!(focused_key(&app), "CUS-BRK-1");
    assert!(!app.focus.unwrap().is_local());
    assert!(app.up.is_empty());
    assert_eq!(app.down.len(), 1);
    assert_eq!(focused_key_of(&app, app.down[0].item), "SYS-BRK-1");
    let shown = screen(&app, 240, 40);
    assert!(
        shown.contains("in project tyr/brake-customer-reqs (read-only here)"),
        "{shown}"
    );
    assert!(shown.contains("The vehicle shall brake"), "{shown}");
    // It is not changed from here.
    let before = std::fs::read_to_string(
        d.path()
            .join("../brake-customer-reqs/requirements/customer.md"),
    )
    .unwrap();
    for c in ['a', 'c', 'n'] {
        app.handle_key(key(KeyCode::Char(c)));
        assert!(matches!(app.mode, Mode::Browse), "{c}");
        assert_eq!(
            app.status,
            "CUS-BRK-1 belongs to project tyr/brake-customer-reqs: change it there \
             (`tyr --project tyr/brake-customer-reqs tui`)",
            "{c}"
        );
    }
    // The editor opens its file in the other project.
    match app.handle_key(key(KeyCode::Char('e'))) {
        Action::Edit(path, line, _) => {
            assert!(path.ends_with("brake-customer-reqs/requirements/customer.md"));
            assert_eq!(line, 6);
        }
        other => panic!("{other:?}"),
    }
    app.handle_key(key(KeyCode::Right));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(focused_key(&app), "CUS-BRK-1");
    // A rescan keeps the focus on it.
    app.handle_key(key(KeyCode::Char('r')));
    assert_eq!(focused_key(&app), "CUS-BRK-1");

    // The search finds items of the other project.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "Visible braking");
    match &app.mode {
        Mode::Search(p) => {
            let label = &p.current().unwrap().label;
            assert!(
                label.contains("CUS-BRK-3") && label.contains(ext),
                "{label}"
            );
        }
        _ => panic!("not searching"),
    }
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(focused_key(&app), "CUS-BRK-3");

    // Link from a system requirement: customer requirements are offered, and the one
    // link type that fits is used without asking.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SYS-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(key(KeyCode::Char('a')));
    typed(&mut app, "CUS-BRK-1");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.status.starts_with("linked satisfies"), "{}", app.status);
    let text = std::fs::read_to_string(d.path().join("requirements/system/brake.md")).unwrap();
    assert_eq!(
        text.matches("project=\"tyr/brake-customer-reqs\"").count(),
        4,
        "{text}"
    );
    assert_eq!(app.up.len(), 2);
    // A software requirement may not link there: none is offered.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SW-BRK-1");
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(key(KeyCode::Char('a')));
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Pick(p) => {
                assert!(p.options.iter().all(|o| !o.label.contains(ext)))
            }
            _ => panic!("expected a picker"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
    app.handle_key(key(KeyCode::Esc));

    app.handle_key(key(KeyCode::Char('P')));
    assert_eq!(
        app.status,
        "external projects: tyr/brake-customer-reqs (3 items)"
    );
    assert_eq!(
        std::fs::read_to_string(
            d.path()
                .join("../brake-customer-reqs/requirements/customer.md")
        )
        .unwrap(),
        before
    );
}

/// <tyr-item id="3ba75e81-be21-4d55-b9a7-a4c69529ffa5" type="unittest">
/// Fuzzy search jumps to an item; the split toggles.
/// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
/// </tyr-item>
#[test]
fn search_and_split() {
    let (_d, mut app) = example();
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "light output");
    match &app.mode {
        Mode::Search(p) => assert!(p.current().unwrap().label.contains("SW-BRK-2")),
        _ => panic!("not searching"),
    }
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(focused_key(&app), "SW-BRK-2");
    app.handle_key(key(KeyCode::Char('s')));
    assert_eq!(app.split, Split::Vertical);
}

/// <tyr-item id="a670d58a-2049-46b8-ae87-3ae4bc5f8af2" type="unittest">
/// With two `refines` rules (one for coverage), the TUI's new-child picker offers
/// "sw_req refines" once; a new child's key is numbered like the last item of its type
/// in the file chosen (SW-LIGHT-2 there, not SW-BRK-3 as most sw_req items are).
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn new_child_choices_once_and_keyed_by_neighbours() {
    let (d, mut app) = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let rule = "  - name: verifies\n";
    assert!(text.contains(rule));
    let twice = "  - name: refines\n    from: sw_req\n    to: sys_req\n    direction: up\n    require_incoming: true\n    review: true\n";
    std::fs::write(&model, text.replacen(rule, &format!("{twice}{rule}"), 1)).unwrap();
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    tyr_core::api::ops::find("create")
        .unwrap()
        .run(
            &mut ws,
            serde_json::json!({"type": "sw_req", "file": "requirements/software/light.md",
                "title": "Light dims", "link": ["refines=SYS-BRK-1"],
                "fields": {"key": "SW-LIGHT-1", "asil": "B"}}),
        )
        .unwrap();
    app.reload().unwrap();
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SYS-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(key(KeyCode::Char('c')));
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Pick(p) => {
                let labels: Vec<&str> = p.options.iter().map(|o| o.label.as_str()).collect();
                let refines = labels.iter().filter(|l| l.contains("refines")).count();
                assert_eq!(refines, 1, "{labels:?}");
            }
            _ => panic!("expected a picker"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
    typed(&mut app, "sw_req refines");
    app.handle_key(key(KeyCode::Enter)); // type + link
    typed(&mut app, "light.md");
    app.handle_key(key(KeyCode::Enter)); // file
    typed(&mut app, "Light test");
    app.handle_key(key(KeyCode::Enter)); // title
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Input(i) => assert_eq!(i.value, "SW-LIGHT-2"),
            _ => panic!("expected key input"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
}

/// <tyr-item id="1cbd176b-73b1-450c-b23b-6aa012512a9f" type="unittest">
/// Add a link and create a child item from the TUI; the key prompt suggests the next
/// free key for a child and for a sibling.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn add_link_and_create_child() {
    let (_d, mut app) = example();
    // From SW-BRK-2, link to SYS-BRK-1: refines is the only specific type, but
    // `relates` is also allowed, so a type is asked for.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SW-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(key(KeyCode::Char('a')));
    typed(&mut app, "SYS-BRK-1");
    app.handle_key(key(KeyCode::Enter));
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Pick(p) => assert_eq!(p.current().unwrap().value, "refines"),
            _ => panic!("expected a link type picker"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
    app.handle_key(key(KeyCode::Enter));
    assert!(app.status.starts_with("linked refines"), "{}", app.status);
    assert!(
        app.up
            .iter()
            .any(|e| focused_key_of(&app, e.item) == "SYS-BRK-1")
    );

    // New child of SYS-BRK-2: a sw_req refining it, in the software file.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SYS-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(key(KeyCode::Char('c')));
    typed(&mut app, "sw_req refines");
    app.handle_key(key(KeyCode::Enter)); // type + link
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Pick(p) => {
                assert_eq!(
                    p.current().unwrap().value,
                    "requirements/software/brake-sw.md"
                )
            }
            _ => panic!("expected file picker"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
    app.handle_key(key(KeyCode::Enter)); // file
    typed(&mut app, "Light test mode");
    app.handle_key(key(KeyCode::Enter)); // title
    // The key is suggested: the next free one with the prefix sw_req items use.
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Input(i) => assert_eq!(i.value, "SW-BRK-3"),
            _ => panic!("expected key input"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
    app.handle_key(key(KeyCode::Enter)); // key
    typed(&mut app, "B");
    app.handle_key(key(KeyCode::Enter)); // asil (picker)
    assert!(
        app.status.starts_with("created SW-BRK-3 after SW-BRK-2, "),
        "{}",
        app.status
    );
    assert_eq!(focused_key(&app), "SW-BRK-3");

    // A sibling of it gets the next key after its own prefix.
    app.handle_key(key(KeyCode::Char('n')));
    typed(&mut app, "Light self test");
    app.handle_key(key(KeyCode::Enter)); // title
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Input(i) => assert_eq!(i.value, "SW-BRK-4"),
            _ => panic!("expected key input"),
        },
        _ => panic!("expected wizard, status {}", app.status),
    }
    app.handle_key(key(KeyCode::Esc));
    assert!(
        app.up
            .iter()
            .any(|e| focused_key_of(&app, e.item) == "SYS-BRK-2")
    );
    // The new item lacks a test, and its text is still the template's, so its link waits.
    let diags = tyr_core::check::check(&app.ws.snapshot().world());
    assert!(
        diags.iter().all(|d| [
            tyr_core::diagnostic::Code::MissingIncomingLink,
            tyr_core::diagnostic::Code::UnreviewedLink,
            tyr_core::diagnostic::Code::Placeholder
        ]
        .contains(&d.code)),
        "{diags:?}"
    );
}

fn focused_key_of(app: &App, r: impl Into<tyr_core::graph::ItemRef>) -> String {
    app.ws.summary_ref(r.into()).key.unwrap_or_default()
}

/// <tyr-item id="2bfa7be6-cb70-4c74-a205-c3f4c60ebdbf" type="unittest">
/// The screen renders the focused item with upstream and downstream panels; the help
/// opens over it, scrolls and closes. In every help section each line under the title
/// is indented by two, fits in 80 columns, and a key line has its description at
/// column 16.
/// <tyr-link type="verifies" target="9d6c778d-ad2c-447c-84e1-6ee65f1aa507"></tyr-link>
/// <tyr-link type="verifies" target="47ef61f4-655a-4953-9a68-5259639568ca"></tyr-link>
/// </tyr-item>
#[test]
fn renders() {
    for (section, body) in ui::HELP {
        for line in body.lines().filter(|l| !l.is_empty()) {
            assert!(line.starts_with("  "), "{section}: not indented: {line:?}");
            assert!(line.chars().count() <= 80, "{section}: too long: {line:?}");
            // A key line: the key from column 2, the description at column 16.
            let chars: Vec<char> = line.chars().collect();
            let continued = line.starts_with("                ");
            if !continued && chars.len() > 16 && chars[14..16] == [' ', ' '] {
                assert!(chars[2] != ' ' && chars[16] != ' ', "{section}: {line:?}");
            }
        }
        // In the help as shown, the section starts with its title.
        assert!(ui::help_text(section).starts_with(&format!("{section}\n  ")));
    }
    let (_d, mut app) = example();
    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| ui::draw(f, &app)).unwrap();
    let text: String = term
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    for want in [
        "Upstream",
        "Downstream (2)",
        "SYS-BRK-1",
        "Brake on pedal press",
        // A narrow pane keeps the key and cuts the title.
        "SW-BRK-1 P",
    ] {
        assert!(text.contains(want), "missing {want}");
    }
    app.handle_key(key(KeyCode::Char('?')));
    term.draw(|f| ui::draw(f, &app)).unwrap();
    let text: String = term
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("select in the active pane"));
    // The help scrolls with the arrows and closes on any other key.
    assert!(!text.contains("scroll this help"));
    for _ in 0..500 {
        app.handle_key(key(KeyCode::Down));
    }
    assert!(matches!(app.mode, Mode::Help));
    term.draw(|f| ui::draw(f, &app)).unwrap();
    let text: String = term
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("scroll this help") && !text.contains("select in the active pane"));
    app.handle_key(key(KeyCode::Char('?')));
    assert!(matches!(app.mode, Mode::Browse));
}

/// <tyr-item id="d9c1ea44-c532-41ca-86d1-4d67f77670b9" type="unittest">
/// The help names each perspective by the number on its tab: in the list of perspectives,
/// in the heading of its own section and at the key that opens it there.
/// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
/// </tyr-item>
#[test]
fn help_names_each_perspectives_key() {
    let Some((_d, app)) = with_history() else {
        return;
    };
    let tabs = screen(&app, 200, 40);
    let (_, list) = (ui::HELP.iter())
        .find(|(h, _)| *h == "Perspectives")
        .expect("a section on the perspectives");
    // The lines with a digit alone in the key column: the digit and the description.
    let digits = |body: &'static str| {
        body.lines().filter_map(|l| {
            let (key, rest) = l.strip_prefix("  ")?.split_at_checked(1)?;
            let n: usize = key.parse().ok()?;
            rest.starts_with("   ").then(|| (n, rest.trim()))
        })
    };
    let named: Vec<(usize, &str)> = digits(list)
        .map(|(n, d)| (n, d.split([' ', ':']).next().unwrap()))
        .collect();
    assert_eq!(named.len(), 8, "{named:?}");
    let mut opened = 0;
    for (n, name) in named {
        assert!(
            tabs.contains(&format!("{n} {name}")),
            "{n} {name}: no such tab"
        );
        for (heading, body) in ui::HELP {
            if heading.split(' ').next() != Some(name) {
                continue;
            }
            if let Some(d) = heading
                .split(['(', ')'])
                .nth(1)
                .and_then(|d| d.parse::<usize>().ok())
            {
                assert_eq!(n, d, "{heading}");
            }
            for (key, _) in digits(body) {
                assert_eq!(n, key, "{heading}: the key that opens it");
                opened += 1;
            }
        }
    }
    assert!(opened >= 3, "Review, Log and Model name their key");
}

/// <tyr-item id="36ce50b1-dd39-4741-9316-bf2daaac7ea5" type="unittest">
/// The keys table of the user guide's `docs/guide/terminal-ui.md` names every key of the
/// help's key column (`z o` one key), and every key in the table's first cells is in that column or, if longer than
/// one character, in a description, apart from listed exceptions with their reason.
/// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
/// </tyr-item>
#[test]
fn guide_tui_keys() {
    // (key, why the guide or the help leaves it out)
    const EXCEPTIONS: &[(&str, &str)] = &[];
    const NAMED: &[&str] = &[
        "enter",
        "esc",
        "tab",
        "space",
        "backspace",
        "delete",
        "home",
        "end",
        "pgup",
        "pgdn",
    ];
    // `1 … 7` stands for each of 1 to 7, in either text.
    let ranges = |text: &str| {
        let mut text = text.to_string();
        for a in 0..9 {
            for b in a + 1..=9 {
                let all: Vec<String> = (a..=b).map(|n| n.to_string()).collect();
                text = text
                    .replace(&format!("`{a}` … `{b}`"), &format!("`{}`", all.join(" ")))
                    .replace(&format!("{a} … {b}"), &all.join(" "));
            }
        }
        text
    };
    // A word as a key: a trailing `,` or `;` trimmed, lower case unless one character
    // (`Ctrl+D` is `ctrl+d`, `A` is not `a`).
    let token = |t: &str| {
        let t = t
            .strip_suffix([',', ';'])
            .filter(|s| !s.is_empty())
            .unwrap_or(t);
        if t.chars().count() == 1 {
            t.to_string()
        } else {
            t.to_lowercase()
        }
    };
    let is_key = |t: &str| {
        t.chars().count() == 1 || t.contains('+') || t.starts_with("z ") || NAMED.contains(&t)
    };
    // Words as keys: `z` and the key after it are one key (`z o`), as the help writes them.
    let keys = |words: &mut dyn Iterator<Item = &str>| -> Vec<String> {
        let mut out = Vec::new();
        let mut words = words.peekable();
        while let Some(w) = words.next() {
            let w = token(w);
            match words.next_if(|_| w == "z") {
                Some(next) => out.push(format!("z {}", token(next))),
                None => out.push(w),
            }
        }
        out.into_iter().filter(|t| is_key(t)).collect()
    };
    let excepted = |k: &str| EXCEPTIONS.iter().any(|(e, _)| *e == k);
    // The help's key column: a key line has its key from column 2 and its description at
    // column 16, after two spaces, or after one when the keys fill the column
    // (`ctrl+d ctrl+u`).
    let mut help_keys = std::collections::BTreeSet::new();
    // Keys of more than one character the help names in its descriptions (`ctrl+o`).
    let mut help_named = std::collections::HashSet::new();
    for (_, body) in ui::HELP {
        let body = ranges(body);
        for line in body.lines() {
            let chars: Vec<char> = line.chars().collect();
            if !line.starts_with("                ")
                && chars.len() > 16
                && chars[2] != ' '
                && chars[16] != ' '
                && chars[15] == ' '
            {
                let column: String = chars[2..15].iter().collect();
                let words: Vec<&str> = column.split_whitespace().collect();
                // A full column is a key line only when each word is a key.
                if chars[14] == ' ' || words.iter().all(|w| is_key(&token(w))) {
                    help_keys.extend(keys(&mut words.into_iter()));
                }
            }
            for w in line.split_whitespace() {
                let trimmed = w.trim_matches([',', ';', ':', '(', ')']);
                let t = token(if trimmed.is_empty() { w } else { trimmed });
                if t.chars().count() > 1 && is_key(&t) {
                    help_named.insert(t);
                }
            }
        }
    }
    // The guide's table: every backticked span of every cell.
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/guide/terminal-ui.md"
    ))
    .unwrap();
    let start = guide
        .find("\n| Key | Action |\n")
        .expect("docs/guide/terminal-ui.md: the keys table");
    let table = &guide[start + 1..];
    let table = ranges(&table[..table.find("\n\n").unwrap_or(table.len())]);
    let spans = |text: &str| -> Vec<String> {
        (text.split('`').skip(1).step_by(2))
            .flat_map(|s| keys(&mut s.split_whitespace()))
            .collect()
    };
    let guide_tokens = spans(&table);
    // The rules still find the keys: a layout change would leave nothing to compare.
    assert!(help_keys.len() > 40, "{help_keys:?}");
    for k in ["1", "7", "ctrl+d", "ctrl+u", "z o", "z W", "?"] {
        assert!(
            help_keys.contains(k),
            "{k} not found in ui::HELP: {help_keys:?}"
        );
    }
    let mut misses = Vec::new();
    for k in &help_keys {
        if !guide_tokens.contains(k) && !excepted(k) {
            misses.push(format!(
                "the help (ui::HELP) has `{k}`, the keys table of docs/guide/terminal-ui.md \
                 does not: add it to its row there, or to EXCEPTIONS in guide_tui_keys with why"
            ));
        }
    }
    for row in table.lines().skip(2) {
        let first = row
            .trim_start_matches('|')
            .split(" | ")
            .next()
            .unwrap_or_default()
            .trim();
        for k in spans(first) {
            if !help_keys.contains(&k) && !help_named.contains(&k) && !excepted(&k) {
                misses.push(format!(
                    "docs/guide/terminal-ui.md's keys table has `{k}` in the row {first:?}, the \
                     help (ui::HELP) does not: add it to the help, or to EXCEPTIONS in \
                     guide_tui_keys with why"
                ));
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// <tyr-item id="5e50b6ad-fb3c-4215-ad60-6af35c4bc0e7" type="unittest">
/// Autolinks show in the link style in the rendered text pane, in a `markdown` field and
/// in a `text` field that names rules, in the reader and in Document; plain text shows
/// them as written; `u` offers them, each address once, before references, and opens
/// the one chosen.
/// <tyr-link type="verifies" target="2c32202a-4f0c-4cc0-b896-36ed45f9e9b0"></tyr-link>
/// </tyr-item>
#[test]
fn autolinks_in_the_terminal() {
    let (d, _) = example();
    let model = d.path().join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    let m = m
        .replace(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            concat!(
                "      - {name: latency_ms, type: {type: float, min: 0}}\n",
                "      - {name: rationale, type: markdown}\n",
                "      - {name: log, type: text, autolinks: [tracker]}\n",
            ),
        )
        .replace("after: [asil, latency_ms]", "after: [asil, rationale, log]")
        .replace(
            "\nlinks:\n",
            "\nautolinks:\n  - {name: tracker, match: 'BUG-(\\d+)', url: 'https://issues.example.com/BUG-$1'}\nlinks:\n",
        );
    std::fs::write(&model, m).unwrap();
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    tyr_core::api::set::run_one(
        &mut ws,
        &tyr_core::api::set::SetOne {
            item: "SW-BRK-1".into(),
            replace: Some("within 10 ms".into()),
            with: Some("within 10 ms (BUG-42)".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let mut app = App::new(ws, Some("SW-BRK-1")).unwrap();
    // u offers it before the reference to the item, and opens it.
    app.handle_key(key(KeyCode::Char('u')));
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("autolink → BUG-42  https://issues.example.com/BUG-42"),
        "{s}"
    );
    assert_eq!(
        app.handle_key(key(KeyCode::Enter)),
        Action::Open("https://issues.example.com/BUG-42".into())
    );
    let draw = |app: &App| {
        let backend = ratatui::backend::TestBackend::new(160, 50);
        let mut term = ratatui::Terminal::new(backend).unwrap();
        term.draw(|f| ui::draw(f, app)).unwrap();
        term.backend().buffer().clone()
    };
    // Whether `word` is drawn, and somewhere in the link style.
    let linked = |buf: &ratatui::buffer::Buffer, word: &str| -> Option<bool> {
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        let mut found = text.match_indices(word).map(|(at, _)| {
            super::markdown::is_link(buf.content()[text[..at].chars().count()].style())
        });
        let first = found.next()?;
        Some(first || found.any(|l| l))
    };
    assert!(app.rendered);
    assert_eq!(linked(&draw(&app), "BUG-42"), Some(true));
    app.handle_key(key(KeyCode::Char('v')));
    assert_eq!(linked(&draw(&app), "BUG-42"), Some(false), "plain text");
    app.handle_key(key(KeyCode::Char('v')));

    tyr_core::api::set::run_one(
        &mut app.ws,
        &tyr_core::api::set::SetOne {
            item: "SW-BRK-1".into(),
            fields: vec![
                "rationale=Because of **BUG-43**.".into(),
                "log=Seen in BUG-44.".into(),
            ],
            ..Default::default()
        },
    )
    .unwrap();
    app.load();
    app.focus_key_for_test("SW-BRK-1");
    // The reader: both fields' autolinks are links.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('v')));
    assert!(matches!(app.mode, Mode::Reader(_)));
    let buf = draw(&app);
    assert_eq!(linked(&buf, "BUG-43"), Some(true));
    assert_eq!(linked(&buf, "BUG-44"), Some(true));
    app.handle_key(key(KeyCode::Esc));
    // u offers all three and the url field.
    app.handle_key(key(KeyCode::Char('u')));
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("autolink → BUG-42  https://issues.example.com/BUG-42")
            && s.contains("autolink → BUG-44  https://issues.example.com/BUG-44"),
        "{s}"
    );
    app.handle_key(key(KeyCode::Esc));
    // Document draws the fields the layout places after the text, linked.
    app.set_perspective(app::Perspective::Document);
    let buf = draw(&app);
    assert_eq!(linked(&buf, "BUG-42"), Some(true));
    assert_eq!(linked(&buf, "BUG-43"), Some(true));
    assert_eq!(linked(&buf, "BUG-44"), Some(true));
}

fn screen(app: &App, w: u16, h: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| ui::draw(f, app)).unwrap();
    let buf = term.backend().buffer();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// <tyr-item id="d9ac1fae-42f6-4544-8055-c0080d69d2c1" type="unittest">
/// The item pane shows a derived value as `name = value` and a value of several lines
/// by its first 4 lines and how many more; space v reads them whole; the set-field
/// picker marks a derived field and refuses it, and hands a field of several lines to
/// your editor with the item's hash, writing what comes back; Document draws one the
/// layout places after the text as a block.
/// <tyr-link type="verifies" target="d06dae5f-4f77-4eb9-ae8a-f84a76a2dbe9"></tyr-link>
/// </tyr-item>
#[test]
fn derived_and_long_fields_in_the_terminal() {
    let (d, _) = example();
    let model = d.path().join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    let m = m
        .replace(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            concat!(
                "      - {name: latency_ms, type: {type: float, min: 0}}\n",
                "      - {name: budget_ms, type: float, derive: '{latency_ms * 2}'}\n",
                "      - {name: rationale, type: markdown}\n",
            ),
        )
        .replace("after: [asil, latency_ms]", "after: [asil, rationale]");
    std::fs::write(&model, m).unwrap();
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let value = "Why **this**:\n\n- one\n- two\n- three\n- four\n- five";
    tyr_core::api::set::run_one(
        &mut ws,
        &tyr_core::api::set::SetOne {
            item: "SW-BRK-1".into(),
            fields: vec![format!("rationale={value}")],
            ..Default::default()
        },
    )
    .unwrap();
    let mut app = App::new(ws, Some("SW-BRK-1")).unwrap();
    let s = screen(&app, 160, 40);
    assert!(s.contains("Budget ms = 20.0"), "{s}");
    assert!(s.contains("Rationale:"), "{s}");
    assert!(s.contains("  Why **this**:"), "{s}");
    assert!(s.contains("… 3 more lines (space v reads)"), "{s}");
    assert!(!s.contains("- five"), "{s}");

    // Read whole.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('v')));
    assert!(matches!(app.mode, Mode::Reader(_)));
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("fields of several lines") && s.contains("five"),
        "{s}"
    );
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));

    // A derived field is not set.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    let s = screen(&app, 160, 40);
    assert!(s.contains("Budget ms      (derived)  budget_ms"), "{s}");
    assert!(s.contains("(in your editor)"), "{s}");
    typed(&mut app, "budget");
    app.handle_key(key(KeyCode::Enter));
    let error = question(&app).2.unwrap_or_default();
    assert!(error.contains("is derived"), "{error}");
    app.handle_key(key(KeyCode::Esc));

    // One of several lines goes to your editor, and what comes back is written.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    typed(&mut app, "rationale");
    let e = match app.handle_key(key(KeyCode::Enter)) {
        Action::EditField(e) => e,
        other => panic!("{other:?}"),
    };
    assert_eq!((e.field.as_str(), e.markdown), ("rationale", true));
    assert_eq!(e.value, value);
    let said = app.write_field(&e, "Shorter.\n\nNow two paragraphs.", None);
    assert!(
        said.contains("rationale: Why **this**: … (7 lines) → Shorter. … (3 lines)"),
        "{said}"
    );
    // The same edit again is refused: the item changed since it started.
    let again = app.write_field(&e, "Other.", None);
    assert!(again.contains("changed"), "{again}");

    // Document: a block under its name, after the text.
    app.set_perspective(app::Perspective::Document);
    let s = screen(&app, 160, 60);
    assert!(s.contains("▌ Rationale"), "{s}");
    assert!(s.contains("▌   Now two paragraphs."), "{s}");
}

/// <tyr-item id="6a01be12-b671-4039-b314-290d880b9054" type="unittest">
/// A line of a field too long for the item pane continues under its indent at 70
/// columns, an indent wider than half the width is cut to half, and every row keeps
/// the line's style.
/// <tyr-link type="verifies" target="d06dae5f-4f77-4eb9-ae8a-f84a76a2dbe9"></tyr-link>
/// </tyr-item>
#[test]
fn wrapped_lines_keep_their_indent() {
    let (d, _) = example();
    let model = d.path().join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap().replace(
        "      - {name: latency_ms, type: {type: float, min: 0}}\n",
        concat!(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            "      - {name: rationale, type: markdown}\n",
        ),
    );
    std::fs::write(&model, m).unwrap();
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let words: Vec<String> = (1..=40).map(|n| format!("w{n:02}")).collect();
    tyr_core::api::set::run_one(
        &mut ws,
        &tyr_core::api::set::SetOne {
            item: "SW-BRK-1".into(),
            fields: vec![format!("rationale=First.\n{}", words.join(" "))],
            ..Default::default()
        },
    )
    .unwrap();
    let app = App::new(ws, Some("SW-BRK-1")).unwrap();
    let s = screen(&app, 70, 100);
    // Every row of the wrapped line starts where its first row does: under the indent.
    let column = |row: &str, w: &str| row.find(w).map(|b| row[..b].chars().count());
    let first = s.lines().find_map(|r| column(r, "w01")).expect(&s);
    // Not the header (its "1 warning").
    let rows: Vec<&str> = s.lines().skip(1).filter(|r| r.contains(" w")).collect();
    assert!(rows.len() > 1, "{s}");
    for row in rows {
        let at = row.find(" w").unwrap() + 1;
        assert_eq!(column(row, &row[at..at + 3]), Some(first), "{s}");
    }
    assert!(s.contains("w40"), "{s}");

    // A narrow pane still shows text: the indent is at most half the width.
    let rows = ui::wrap_line(ratatui::text::Line::raw("    abcdefgh"), 6);
    let rows: Vec<String> = rows.iter().map(|l| l.to_string()).collect();
    assert_eq!(rows, ["    ab", "   cde", "   fgh"]);

    // Every row keeps the line's own style.
    let red = ratatui::style::Style::new().fg(ratatui::style::Color::Red);
    let rows = ui::wrap_line(ratatui::text::Line::styled("✗ one two three", red), 8);
    assert!(rows.len() > 1 && rows.iter().all(|l| l.style == red));
}

fn tree_labels(app: &App) -> Vec<String> {
    app.tree
        .rows
        .iter()
        .map(|r| {
            let name = match &r.kind {
                super::tree::RowKind::Item { item, .. } => focused_key_of(app, *item),
                super::tree::RowKind::Dir(d) => d.clone(),
                super::tree::RowKind::File { path, .. } => path.clone(),
                super::tree::RowKind::Project { name, .. } => format!("[{name}]"),
                super::tree::RowKind::More { n, .. } => format!("{n} more"),
                super::tree::RowKind::Note(t) => t.clone(),
            };
            format!("{}{}", "  ".repeat(r.depth), name)
        })
        .collect()
}

/// <tyr-item id="7ae6264e-1fdf-4727-81eb-ecf9fa2eb484" type="unittest">
/// The tree pane shows, hides and takes the keys; it folds and unfolds by trace, the
/// other panes follow its selection, and it reveals items focused elsewhere.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_pane_trace() {
    let (_d, mut app) = example();
    assert!(app.tree.visible);
    assert_eq!(app.pane, super::app::Pane::Lists);
    // Revealed on start: SYS-BRK-1 is a root, selected.
    assert_eq!(
        focused_key_of(&app, app.tree.selected().unwrap().item().unwrap()),
        "SYS-BRK-1"
    );
    // The projects are the top rows; this one is unfolded, with its roots below it.
    let labels = tree_labels(&app);
    let projects: Vec<_> = labels.iter().filter(|l| !l.starts_with(' ')).collect();
    assert_eq!(
        projects,
        ["[tyr/brake-example]", "[tyr/brake-customer-reqs]"],
        "{labels:?}"
    );
    let roots: Vec<_> = labels
        .iter()
        .filter_map(|l| l.strip_prefix("  ").filter(|r| !r.starts_with(' ')))
        .collect();
    assert_eq!(roots[..2], ["SYS-BRK-1", "SYS-BRK-2"], "{roots:?}");

    // t hides, t shows and moves the keys to the tree.
    app.handle_key(key(KeyCode::Char('t')));
    assert!(!app.tree.visible);
    assert_eq!(app.pane, super::app::Pane::Lists);
    app.handle_key(key(KeyCode::Char('t')));
    assert!(app.tree.visible);
    assert_eq!(app.pane, super::app::Pane::Tree);

    // Unfold SYS-BRK-1 and step into it: the focus follows.
    let before = app.tree.rows.len();
    app.handle_key(key(KeyCode::Right));
    assert!(app.tree.rows.len() > before);
    app.handle_key(key(KeyCode::Right));
    assert_eq!(app.tree.selected().unwrap().depth, 2);
    let child = focused_key(&app);
    assert!(
        app.up
            .iter()
            .any(|e| focused_key_of(&app, e.item) == "SYS-BRK-1"),
        "{child}"
    );
    // ← on a leaf or folded row goes to the parent, then folds it.
    app.handle_key(key(KeyCode::Left));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    app.handle_key(key(KeyCode::Left));
    assert_eq!(app.tree.rows.len(), before);

    // Tab cycles tree → upstream → downstream → tree.
    app.handle_key(key(KeyCode::Tab));
    assert_eq!((app.pane, app.active), (super::app::Pane::Lists, Side::Up));
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.active, Side::Down);
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.pane, super::app::Pane::Tree);
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(
        (app.pane, app.active),
        (super::app::Pane::Lists, Side::Down)
    );

    // Focus changed elsewhere (search) is revealed in the tree, unfolding its parents.
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SW-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    let sel = app.tree.selected().unwrap();
    assert_eq!(focused_key_of(&app, sel.item().unwrap()), "SW-BRK-2");
    assert!(sel.depth >= 1);
    // Walking with → in the lists moves the tree selection too.
    app.handle_key(key(KeyCode::Left));
    assert_eq!(app.tree.selected().unwrap().item(), app.focus);
}

/// <tyr-item id="5c0e2a7d-41b8-4f6e-9d3a-7e2b18c4f905" type="unittest">
/// "Fold all" (z M) folds the tree but the path to the focused item, with "N more" for
/// the rows left out, which Enter shows; a focus moved to a row so hidden shows its
/// group; "Unfold all" (z R) unfolds every row.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_folds_around_the_focus() {
    let (_d, mut app) = example();
    let find = |app: &mut App, k: &str| {
        app.handle_key(key(KeyCode::Char('/')));
        typed(app, k);
        app.handle_key(key(KeyCode::Enter));
    };
    find(&mut app, "SW-BRK-2");
    view(&mut app, 'M');
    let labels = tree_labels(&app);
    assert_eq!(
        labels,
        [
            "[tyr/brake-example]",
            "  SYS-BRK-2",
            "    SW-BRK-2",
            "    1 more",
            "  2 more",
            "1 more"
        ]
    );
    assert_eq!(
        focused_key_of(&app, app.tree.selected().unwrap().item().unwrap()),
        "SW-BRK-2"
    );
    // The focus moved to a root left out: the top level shows whole again.
    find(&mut app, "SYS-BRK-1");
    let labels = tree_labels(&app);
    assert!(labels.contains(&"  SYS-BRK-1".to_string()), "{labels:?}");
    assert!(!labels.contains(&"  2 more".to_string()), "{labels:?}");
    // Enter on "N more" shows the rows it stands for.
    let more = app.tree.rows.iter().position(|r| r.key == "more:").unwrap();
    app.pane = super::app::Pane::Tree;
    app.tree.sel = more;
    app.handle_key(key(KeyCode::Enter));
    let labels = tree_labels(&app);
    // The first row shown again is selected.
    assert_eq!(
        labels[app.tree.sel], "[tyr/brake-customer-reqs]",
        "{labels:?}"
    );
    assert!(
        !labels
            .iter()
            .any(|l| l.ends_with(" more") && !l.starts_with(' ')),
        "{labels:?}"
    );
    // Unfold all: every row unfolded, the other project's too.
    let before = app.tree.rows.len();
    view(&mut app, 'R');
    let labels = tree_labels(&app);
    assert!(labels.len() > before, "{labels:?}");
    assert!(!labels.iter().any(|l| l.ends_with(" more")), "{labels:?}");
    assert!(
        app.tree.rows.iter().all(|r| !r.expandable || r.expanded),
        "{labels:?}"
    );
    // A filter after Fold all unfolds its matches.
    view(&mut app, 'M');
    app.apply_filter("type == \"sw_req\"").unwrap();
    let labels = tree_labels(&app);
    for k in ["SW-BRK-1", "SW-BRK-2"] {
        assert!(labels.iter().any(|l| l.trim() == k), "{labels:?}");
    }
    assert!(!labels.iter().any(|l| l.ends_with(" more")), "{labels:?}");
}

/// <tyr-item id="04ee0b44-af5b-4916-8373-41cb7c5a634a" type="unittest">
/// What only the focus unfolded in the tree folds again when the focus moves elsewhere;
/// a row the user unfolded (→) stays unfolded.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_folds_again_what_the_focus_unfolded() {
    let (_d, mut app) = example();
    let find = |app: &mut App, k: &str| {
        app.handle_key(key(KeyCode::Char('/')));
        typed(app, k);
        app.handle_key(key(KeyCode::Enter));
    };
    let open = |app: &App, k: &str| {
        let at = tree_labels(app).iter().position(|l| l.trim() == k);
        at.map(|i| app.tree.rows[i].expanded)
    };
    find(&mut app, "SW-BRK-2");
    assert_eq!(open(&app, "SYS-BRK-2"), Some(true));
    // Elsewhere: SYS-BRK-2 folds again.
    find(&mut app, "SYS-BRK-1");
    assert_eq!(
        open(&app, "SYS-BRK-2"),
        Some(false),
        "{:?}",
        tree_labels(&app)
    );
    // Unfolded by the user, it stays.
    app.pane = super::app::Pane::Tree;
    app.tree.sel = tree_labels(&app)
        .iter()
        .position(|l| l.trim() == "SYS-BRK-2")
        .unwrap();
    app.handle_key(key(KeyCode::Right));
    assert_eq!(open(&app, "SYS-BRK-2"), Some(true));
    find(&mut app, "SYS-BRK-1");
    assert_eq!(
        open(&app, "SYS-BRK-2"),
        Some(true),
        "{:?}",
        tree_labels(&app)
    );
}

/// <tyr-item id="94334b8a-821d-4446-94f4-263f1617f5aa" type="unittest">
/// "Fold all" by files puts no project, directory or file behind "N more", the top
/// levels staying whole; only the focused item's file shows just its row and "N more".
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_by_files_folds_all_keeping_every_file() {
    let (_d, mut app) = example();
    view(&mut app, 'm');
    assert_eq!(app.tree.mode, super::tree::TreeMode::Files);
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SW-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    let top = |app: &App| -> Vec<String> {
        let labels = tree_labels(app);
        (app.tree.rows.iter().zip(labels))
            .filter(|(r, _)| r.depth <= 1)
            .map(|(_, l)| l)
            .collect()
    };
    let before = top(&app);
    view(&mut app, 'M');
    let labels = tree_labels(&app);
    // The top levels whole: nothing of them behind "N more".
    assert_eq!(top(&app), before, "{labels:?}");
    let more: Vec<&String> = labels.iter().filter(|l| l.ends_with(" more")).collect();
    assert_eq!(more.len(), 1, "{labels:?}");
    let at = labels.iter().position(|l| l.trim() == "SW-BRK-2").unwrap();
    assert_eq!(&labels[at + 1], more[0], "{labels:?}");
    assert_eq!(
        focused_key_of(&app, app.tree.selected().unwrap().item().unwrap()),
        "SW-BRK-2"
    );
}

/// <tyr-item id="27ff968a-7480-4792-8e75-bef34d2ad14b" type="unittest">
/// In a tree pane under 40 columns the layout current leaves the link words out, so
/// that each row keeps its key and title (the item pane names the link); wider, they
/// are shown.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn narrow_current_leaves_link_words_out() {
    let (_d, mut app) = example();
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SW-BRK-1");
    app.handle_key(key(KeyCode::Enter));
    view(&mut app, 'm');
    view(&mut app, 'm');
    let wide = screen(&app, 160, 40);
    assert!(wide.contains("satisfies SYS-BRK-1"), "{wide}");
    let narrow = screen(&app, 80, 24);
    assert!(narrow.contains("Current: SW-BRK-1"), "{narrow}");
    // The tree pane: the screen's left 24 columns.
    let pane: String = (narrow.lines())
        .map(|l| l.chars().take(24).collect::<String>() + "\n")
        .collect();
    assert!(
        !pane.contains("satisfies") && !pane.contains("verifies"),
        "{pane}"
    );
    assert!(pane.contains("└── SYS-BRK-1 Brake"), "{pane}");
}

/// <tyr-item id="cee2c138-0766-4e14-865d-fcbe47e94e26" type="unittest">
/// The tree's layout current (`z m` after by files, or `.`) shows the focused item's
/// trace as the web UI's Current does: its upstream items with the roots at the top,
/// each row naming the link to the row it hangs under, another project's item as
/// PROJECT:KEY, then the item, then its downstream items. Selecting a row in it
/// focuses that item and leaves the trace as it is; a focus moved from elsewhere (a
/// search) traces from that item, `.` from the focused one; `z m` goes on to by trace.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_current_traces_the_focus() {
    use super::tree::{CUR_ROOT, TreeMode};
    let (_d, mut app) = example();
    let search = |app: &mut App, k: &str| {
        app.handle_key(key(KeyCode::Char('/')));
        typed(app, k);
        app.handle_key(key(KeyCode::Enter));
    };
    search(&mut app, "SW-BRK-1");
    view(&mut app, 'm');
    view(&mut app, 'm');
    assert_eq!(app.tree.mode, TreeMode::Current);
    let labels = tree_labels(&app);
    let at = |labels: &[String], k: &str| labels.iter().position(|l| l.trim() == k);
    let root = at(&labels, "SW-BRK-1").unwrap_or_else(|| panic!("{labels:?}"));
    assert_eq!(app.tree.rows[root].key, CUR_ROOT);
    assert_eq!(app.tree.sel, root);
    let sys = at(&labels, "SYS-BRK-1").unwrap_or_else(|| panic!("{labels:?}"));
    assert!(sys < root, "upstream above the item: {labels:?}");
    // The roots at the top: SYS-BRK-1 hangs under its customer requirement.
    assert!(app.tree.rows[sys].depth > 0, "{labels:?}");
    let s = screen(&app, 160, 40);
    assert!(s.contains("Current: SW-BRK-1 (z m)"), "{s}");
    assert!(s.contains("satisfies SYS-BRK-1"), "{s}");
    assert!(
        s.contains("satisfies SYS-BRK-1") && s.contains(" brake-customer-reqs:CUS-BRK-"),
        "{s}"
    );
    assert!(s.contains("◉ SW-BRK-1"), "{s}");
    // A row selected inside: its item focused, the trace kept.
    app.pane = super::app::Pane::Tree;
    while app.tree.sel != sys {
        app.handle_key(key(KeyCode::Up));
    }
    assert_eq!(focused_key_of(&app, app.focus.unwrap()), "SYS-BRK-1");
    assert_eq!(tree_labels(&app), labels);
    // `.` traces from it.
    app.handle_key(key(KeyCode::Char('.')));
    let now = tree_labels(&app);
    assert_eq!(app.tree.rows[app.tree.sel].key, CUR_ROOT, "{now:?}");
    assert_eq!(now[app.tree.sel].trim(), "SYS-BRK-1");
    // A search elsewhere: traced from what it found.
    search(&mut app, "SW-BRK-2");
    let sel = app.tree.selected().unwrap();
    assert_eq!(sel.key, CUR_ROOT);
    assert_eq!(focused_key_of(&app, sel.item().unwrap()), "SW-BRK-2");
    view(&mut app, 'm');
    assert_eq!(app.tree.mode, TreeMode::Trace);
}

/// <tyr-item id="3ed38030-5918-4a3a-a0c5-57a231d76201" type="unittest">
/// The tree by files lists directories, files and their items, and draws next to the
/// other panes with guides and fold markers.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_pane_files_and_render() {
    let (_d, mut app) = example();
    app.handle_key(key(KeyCode::Char('t')));
    app.handle_key(key(KeyCode::Char('t')));
    view(&mut app, 'm');
    assert_eq!(app.tree.mode, super::tree::TreeMode::Files);
    let labels = tree_labels(&app);
    assert!(
        labels.iter().any(|l| l.trim() == "requirements/"),
        "{labels:?}"
    );
    // The focused item's file is unfolded and the item selected.
    assert_eq!(
        focused_key_of(&app, app.tree.selected().unwrap().item().unwrap()),
        "SYS-BRK-1"
    );
    let s = screen(&app, 140, 30);
    eprintln!("{s}");
    assert!(s.contains("Tree by files"), "{s}");
    assert!(s.contains("▾ requirements/"), "{s}");
    assert!(s.contains("└─") || s.contains("├─"), "{s}");
    assert!(s.contains("Downstream (2)"), "{s}");
    // Past current, back to by trace.
    view(&mut app, 'm');
    view(&mut app, 'm');
    app.handle_key(key(KeyCode::Right));
    let s = screen(&app, 140, 30);
    eprintln!("{s}");
    assert!(s.contains("Tree by trace"), "{s}");
    assert!(s.contains("▾ SYS-BRK-1"), "{s}");
    assert!(s.contains("←→ fold"), "{s}");
}

/// <tyr-item id="e6612f6f-2c18-43f3-8c56-3090c091e136" type="unittest">
/// The tree by files lists a document without items; on its row the item pane shows
/// the document with its fields and the ones left unset (the link lists stand
/// empty), Space s sets one, 2 reads it in Document (its fields in the title; a
/// rescan keeps it open), only Browse shows it, a filter leaves it out, and an
/// item's pane names its document with its fields.
/// <tyr-link type="verifies" target="b7dd6690-6cb0-4d85-a9fc-a7c239a776a4"></tyr-link>
/// </tyr-item>
#[test]
fn document_in_the_tree() {
    // The example's model gives documents an owner and a status.
    let (d, _) = example();
    let notes = d.path().join("requirements/notes.md");
    std::fs::write(
        &notes,
        "# Notes\n\n```xml tyr\n<tyr-doc owner=\"ana\"/>\n```\n\nNo items yet.\n",
    )
    .unwrap();
    let s = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(s, Some("SYS-BRK-1")).unwrap();
    app.handle_key(key(KeyCode::Char('t')));
    app.handle_key(key(KeyCode::Char('t')));
    view(&mut app, 'm');
    assert_eq!(app.tree.mode, super::tree::TreeMode::Files);
    let labels = tree_labels(&app);
    assert!(
        labels.iter().any(|l| l.trim() == "requirements/notes.md"),
        "{labels:?}"
    );
    // An item's pane names its document.
    let s = screen(&app, 180, 30);
    assert!(s.contains("document: requirements/system/brake.md"), "{s}");
    // On the document's row, the item pane shows the document.
    app.pane = super::app::Pane::Tree;
    while app.tree.selected().and_then(|r| r.document()).map(|d| d.1)
        != Some("requirements/notes.md")
    {
        let at = app.tree.sel;
        app.handle_key(key(KeyCode::Down));
        assert_ne!(at, app.tree.sel, "{labels:?}");
    }
    let s = screen(&app, 140, 30);
    eprintln!("{s}");
    assert!(s.contains(" Document "), "{s}");
    assert!(s.contains("Owner: ana"), "{s}");
    assert!(s.contains("not set: Status"), "{s}");
    assert!(s.contains("(documents have no links)"), "{s}");
    assert!(s.contains("2 reads the document"), "{s}");
    // Space s sets one of its fields.
    app.handle_key(key(KeyCode::Char(' ')));
    let s = screen(&app, 140, 30);
    assert!(
        s.contains("Actions for requirements/notes.md") && s.contains("set a field"),
        "{s}"
    );
    app.handle_key(key(KeyCode::Char('s')));
    let s = screen(&app, 140, 30);
    assert!(s.contains("Set a field of requirements/notes.md"), "{s}");
    answer(&mut app, "status");
    answer(&mut app, "draft");
    assert_eq!(
        app.status,
        "requirements/notes.md status: (not set) → draft"
    );
    let t = std::fs::read_to_string(&notes).unwrap();
    assert!(
        t.contains(r#"<tyr-doc owner="ana" status="draft"/>"#),
        "{t}"
    );
    let s = screen(&app, 140, 30);
    assert!(s.contains("Status: draft"), "{s}");
    // 2 reads it in Document, where it stays open though it has no items.
    app.handle_key(key(KeyCode::Char('2')));
    assert_eq!(app.perspective, super::app::Perspective::Document);
    assert_eq!(app.doc.as_ref().unwrap().doc.file, "requirements/notes.md");
    let s = screen(&app, 140, 30);
    assert!(s.contains("owner=ana  status=draft"), "{s}");
    app.handle_key(key(KeyCode::Down));
    assert_eq!(app.doc.as_ref().unwrap().doc.file, "requirements/notes.md");
    // A rescan keeps it open.
    app.reload().unwrap();
    app.sync_doc();
    assert_eq!(app.doc.as_ref().unwrap().doc.file, "requirements/notes.md");
    app.handle_key(key(KeyCode::Char('1')));
    // Only Browse shows the document of a file row.
    app.pane = super::app::Pane::Tree;
    app.tree.sel = (app.tree.rows.iter())
        .position(|r| r.document().map(|d| d.1) == Some("requirements/notes.md"))
        .unwrap();
    assert!(app.tree_doc().is_some());
    app.handle_key(key(KeyCode::Char('4')));
    app.pane = super::app::Pane::Tree;
    assert!(app.tree_doc().is_none());
    app.handle_key(key(KeyCode::Char('1')));
    // A filter limits the tree to its matches' files.
    app.apply_filter("type == \"sw_req\"").unwrap();
    let labels = tree_labels(&app);
    assert!(
        !labels.iter().any(|l| l.trim() == "requirements/notes.md"),
        "{labels:?}"
    );
}

/// <tyr-item id="10165b51-e7c5-4c8e-8fd6-c331794cb745" type="unittest">
/// The text pane shows the item rendered as Markdown and toggles to plain text with v.
/// <tyr-link type="verifies" target="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8"></tyr-link>
/// </tyr-item>
#[test]
fn text_rendered_and_plain() {
    let (_d, mut app) = example();
    assert!(app.rendered);
    let s = screen(&app, 140, 30);
    eprintln!("{s}");
    assert!(s.contains("rendered markdown (v)"), "{s}");
    assert!(
        s.contains("│Brake on pedal press"),
        "heading without #: {s}"
    );
    assert!(!s.contains("### Brake on pedal press"), "{s}");
    app.handle_key(key(KeyCode::Char('v')));
    assert!(!app.rendered);
    assert_eq!(app.status, "text: plain");
    let s = screen(&app, 140, 30);
    assert!(s.contains("plain text (v)"), "{s}");
    assert!(s.contains("### Brake on pedal press"), "{s}");
    app.handle_key(key(KeyCode::Char('v')));
    assert!(app.rendered);
    // Every item can be rendered.
    let views = super::view::visualizations();
    assert!(!views.is_empty());
    for it in &app.ws.project().items {
        let v = super::view::for_item(it).expect("a visualization");
        assert!(!v.render(&it.data, 30).is_empty() || it.data.is_empty());
    }
}

/// <tyr-item id="14daee0e-3b46-45d9-b793-a87b38d251dd" type="unittest">
/// `f` filters the tree by a CEL query: matches with their upstream context (dimmed),
/// unfolded; the title shows the query and count; a bad query keeps the prompt with the
/// error; ↑ recalls earlier queries; `F` clears the filter.
/// <tyr-link type="verifies" target="46d39a04-0afa-4b29-892f-1c798b9dee6c"></tyr-link>
/// </tyr-item>
#[test]
fn tree_filter() {
    let (_d, mut app) = example();
    let all = tree_labels(&app).len();
    app.handle_key(key(KeyCode::Char('f')));
    // The first quick filter: write a query.
    app.handle_key(key(KeyCode::Enter));
    typed(&mut app, "type == \"sw_req\" && key == \"SW-BRK-2\"");
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.tree.match_count(), Some(1));
    assert_eq!(app.pane, super::app::Pane::Tree);
    // The match is shown below its system requirement, which is dimmed context.
    let labels = tree_labels(&app);
    assert!(labels.len() < all, "{labels:?}");
    // Under this project's row; the customer project matches nothing and is left out.
    assert_eq!(
        labels,
        ["[tyr/brake-example]", "  SYS-BRK-2", "    SW-BRK-2"],
        "{labels:?}"
    );
    let ctx: Vec<bool> = app.tree.rows[1..].iter().map(|r| r.context).collect();
    assert_eq!(ctx, [true, false], "{labels:?}");
    assert_eq!(focused_key(&app), "SW-BRK-2");
    let s = screen(&app, 120, 30);
    assert!(s.contains("filter type == \"sw_req\""), "{s}");
    assert!(s.contains("1 match"), "{s}");

    // Files mode shows only the match, in its file.
    view(&mut app, 'm');
    let files = tree_labels(&app);
    assert_eq!(files.last().unwrap().trim(), "SW-BRK-2", "{files:?}");
    assert!(files.iter().all(|l| !l.contains("system")), "{files:?}");
    // Past current, back to by trace.
    view(&mut app, 'm');
    view(&mut app, 'm');

    // A broken query keeps the prompt open with the error; Esc leaves the filter as is.
    app.handle_key(key(KeyCode::Char('f')));
    // The first quick filter: write a query.
    app.handle_key(key(KeyCode::Enter));
    typed(&mut app, " &&");
    app.handle_key(key(KeyCode::Enter));
    match &app.mode {
        Mode::Filter(fp) => assert!(
            fp.error.as_deref().unwrap().contains("invalid query"),
            "{fp:?}"
        ),
        m => panic!("{m:?}"),
    }
    let s = screen(&app, 120, 30);
    assert!(s.contains("invalid query"), "{s}");
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(app.tree.match_count(), Some(1));

    // A query with no matches says so.
    app.handle_key(key(KeyCode::Char('f')));
    // The first quick filter: write a query.
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    typed(&mut app, "key == \"nope\"");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.tree.rows.is_empty());
    assert!(screen(&app, 120, 30).contains("No items match"));

    // ↑ recalls earlier queries, newest first.
    app.handle_key(key(KeyCode::Char('f')));
    // The first quick filter: write a query.
    app.handle_key(key(KeyCode::Enter));
    app.handle_key(key(KeyCode::Up));
    app.handle_key(key(KeyCode::Up));
    match &app.mode {
        Mode::Filter(fp) => assert!(fp.value.contains("SW-BRK-2"), "{fp:?}"),
        m => panic!("{m:?}"),
    }
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.tree.match_count(), Some(1));

    // A rescan keeps the filter; F clears it.
    app.reload().unwrap();
    assert_eq!(app.tree.match_count(), Some(1));
    app.handle_key(key(KeyCode::Char('F')));
    assert_eq!(app.tree.match_count(), None);
    assert_eq!(app.filter, None);
}

/// <tyr-item id="083ad7c3-d770-4aa3-96e3-d0cae570c9ed" type="unittest">
/// `tyr tui PATH` limits the tree to those files, shown above the rows; a filter
/// combines with the scope, and removing the filter keeps the scope.
/// <tyr-link type="verifies" target="e0b748a7-d4e0-430e-982a-3eda14725ac9"></tyr-link>
/// </tyr-item>
#[test]
fn tree_scope() {
    let (d, mut app) = example();
    app.set_scope(&[d
        .path()
        .join("requirements/software")
        .to_string_lossy()
        .into_owned()])
        .unwrap();
    assert_eq!(app.tree.match_count(), Some(3));
    view(&mut app, 'm');
    let files = tree_labels(&app);
    assert!(
        files
            .iter()
            .all(|l| !l.contains("system") && !l.contains("tests")),
        "{files:?}"
    );
    assert!(screen(&app, 120, 30).contains("in requirements/software/"));
    app.apply_filter("status == \"draft\"").unwrap();
    assert_eq!(app.tree.match_count(), Some(1));
    app.handle_key(key(KeyCode::Char('F')));
    assert_eq!(app.tree.match_count(), Some(3));
    assert!(app.set_scope(&["nope".into()]).is_err());
}

/// <tyr-item id="11f7ff36-0cb8-42e3-9211-ea81bd5d9399" type="unittest">
/// Obsolete items are left out of the tree, the link lists and search until `z o`
/// shows them, dimmed and labelled; `z o` again hides them.
/// <tyr-link type="verifies" target="2e31cd7e-ae7d-4611-a839-17b1d2e86df4"></tyr-link>
/// </tyr-item>
#[test]
fn obsolete_toggle() {
    let (d, mut app) = example();
    let id = "53f01fb8-6050-41b0-82f1-4868135b4f67"; // SW-BRK-2
    tyr_core::edit::set_obsolete(
        &app.ws.project().model,
        &d.path().join("requirements/software/brake-sw.md"),
        id,
        true,
    )
    .unwrap();
    app.reload().unwrap();
    let shown = |app: &App| tree_labels(app).iter().any(|l| l.trim() == "SW-BRK-2");
    // Unfold everything so that every visible item has a row.
    for _ in 0..3 {
        for r in 0..app.tree.rows.len() {
            app.tree.sel = r;
            app.tree.right(&app.ws);
        }
    }
    assert!(!shown(&app), "{:?}", tree_labels(&app));
    app.handle_key(key(KeyCode::Char('/')));
    typed(&mut app, "SYS-BRK-2");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.down.iter().all(|e| app.ws.item_ref(e.item).id != id));
    let picker = app.item_picker("Search", None, &[], &|_| String::new());
    assert!(picker.options.iter().all(|o| o.value != id));

    view(&mut app, 'o');
    assert!(
        app.status.starts_with("showing obsolete items"),
        "{}",
        app.status
    );
    assert!(app.down.iter().any(|e| app.ws.item_ref(e.item).id == id));
    assert!(
        app.item_picker("Search", None, &[], &|_| String::new())
            .options
            .iter()
            .any(|o| o.value == id)
    );
    for _ in 0..3 {
        for r in 0..app.tree.rows.len() {
            app.tree.sel = r;
            app.tree.right(&app.ws);
        }
    }
    assert!(shown(&app), "{:?}", tree_labels(&app));
    let backend = ratatui::backend::TestBackend::new(240, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| ui::draw(f, &app)).unwrap();
    let screen: String = term
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(screen.contains("(obsolete)"), "{screen}");
    assert!(screen.contains("with obsolete (z o)"), "{screen}");

    view(&mut app, 'o');
    assert!(!shown(&app));
    assert!(app.down.iter().all(|e| app.ws.item_ref(e.item).id != id));
}

/// The key of the focused item.
fn focus_key(app: &App) -> String {
    app.focus
        .map(|r| focused_key_of(app, r))
        .unwrap_or_default()
}

/// Where `needle` starts on the screen: (row, column).
fn pos(screen: &str, needle: &str) -> Option<(usize, usize)> {
    screen
        .lines()
        .enumerate()
        .find_map(|(y, l)| l.find(needle).map(|x| (y, l[..x].chars().count())))
}

/// <tyr-item id="b0839896-4bc6-4f31-a827-1370c8f735ee" type="unittest">
/// The Document perspective shares the focus: `2` opens the file of the item focused in
/// Browse and scrolls it into view, selected, with its layout's fields in the margins
/// and no tag; the item selected in the document is the focus in Browse (selected in
/// the tree) and in Check, and back in Document.
/// <tyr-link type="verifies" target="4d106c83-307a-4953-b54e-bcde1ed145cc"></tyr-link>
/// </tyr-item>
#[test]
fn document_shares_the_focus() {
    use super::app::Perspective;
    let (d, mut app) = example();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.perspective, Perspective::Document);
    assert_eq!(app.pane, Pane::Doc);
    let s = screen(&app, 130, 16);
    assert!(s.contains("requirements/system/brake.md"), "{s}");
    assert!(s.contains("sys-spec (paths)"), "{s}");
    // Scrolled to it on a short screen: its key in the margin, the asil before it.
    assert!(s.contains("SYS-BRK-2 ▌"), "{s}");
    assert!(s.contains("▌ Asil B"), "{s}");
    assert!(!s.contains("tyr-item") && !s.contains("```"), "{s}");
    assert_eq!(focus_key(&app), "SYS-BRK-2");

    // Select the item above, then go to Browse: it is the focus there.
    press(&mut app, KeyCode::Up);
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.perspective, Perspective::Browse);
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    assert_eq!(app.tree.selected().and_then(|r| r.item()), app.focus);
    // Through Check and back.
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(focus_key(&app), "SYS-BRK-2");

    // An item in another file opens that file.
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char('2'));
    let s = screen(&app, 130, 30);
    assert!(s.contains("requirements/software/brake-sw.md"), "{s}");
    assert!(s.contains("SW-BRK-2 ▌"), "{s}");

    // A layout that puts the id above the item: the margin does not show it too.
    let model = d.path().join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    assert!(m.contains("        left: [key]               # in the left margin"));
    let m = m.replace(
        "        left: [key]               # in the left margin",
        "        before: [id, key]",
    );
    std::fs::write(&model, m).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SW-BRK-2")).unwrap();
    press(&mut app, KeyCode::Char('2'));
    let s = screen(&app, 130, 30);
    let it = app.ws.item_ref(app.focus.unwrap());
    assert!(s.contains(&format!("▌ ID {} · Key SW-BRK-2", it.id)), "{s}");
    assert!(!s.contains(&format!("{} ▌", it.short_id())), "{s}");
}

/// <tyr-item id="18d994ad-6d88-4db4-98c7-67993c19e370" type="unittest">
/// In Document, `/` to the item in focus already selects it in the outline and scrolls it into
/// view, after a heading was selected there or chosen with `V`, so that `space` acts on the
/// item; also from a document without items opened meanwhile.
/// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
/// </tyr-item>
#[test]
fn go_to_the_item_in_focus_shows_it() {
    use super::document::OutlineRow;
    let (d, mut app) = example();
    std::fs::write(d.path().join("requirements/plain.md"), "# Plain\n\nText.\n").unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 20);
    let go = |app: &mut App| {
        press(app, KeyCode::Char('/'));
        typed(app, "SW-BRK-2");
        press(app, KeyCode::Enter);
        press(app, KeyCode::Char(' '));
        assert_eq!(menu(app).title, "Actions for SW-BRK-2");
        press(app, KeyCode::Esc);
        assert_eq!(
            app.doc.as_ref().unwrap().doc.file,
            "requirements/software/brake-sw.md"
        );
        let row = app.outline()[app.doc.as_ref().unwrap().outline_sel].clone();
        assert_eq!(row, OutlineRow::Item(app.focus.unwrap()));
        screen(app, 160, 20);
        assert_eq!(app.selected_away(), None, "in view");
    };
    // A heading selected in the outline.
    app.pane = super::app::Pane::Tree;
    let heading = |r: &OutlineRow| matches!(r, OutlineRow::Heading { .. });
    let row = app.outline().iter().position(heading).unwrap();
    app.doc.as_mut().unwrap().outline_sel = row;
    press(&mut app, KeyCode::Char(' '));
    assert!(menu(&app).title.starts_with("Actions for the heading"));
    press(&mut app, KeyCode::Esc);
    go(&mut app);
    app.choose_heading(1);
    press(&mut app, KeyCode::Char(' '));
    assert!(menu(&app).title.starts_with("Actions for the heading"));
    press(&mut app, KeyCode::Esc);
    go(&mut app);
    // Another document, opened while the focus stays.
    app.show_document(0, "requirements/plain.md");
    assert_eq!(app.doc.as_ref().unwrap().doc.file, "requirements/plain.md");
    go(&mut app);
}

/// <tyr-item id="21cc4558-0033-4b48-8ef4-a467b50d09d5" type="unittest">
/// In Document, `L` scrolls the selected item back into view without moving the
/// selection, also from the outline, and the footer names it with ↑ or ↓ while it is
/// out of view.
/// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
/// </tyr-item>
#[test]
fn l_shows_the_selected_item() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    // Drawn in a short window first: the item may be below what shows.
    let _ = screen(&app, 130, 12);
    press(&mut app, KeyCode::Char('L'));
    let s = screen(&app, 130, 12);
    assert_eq!(app.selected_away(), None);
    assert!(!s.contains("back to"), "{s}");
    // Scrolled away: the footer offers the way back.
    for _ in 0..20 {
        if app.selected_away().is_some() {
            break;
        }
        press(&mut app, KeyCode::PageDown);
        let _ = screen(&app, 130, 12);
    }
    assert_eq!(app.selected_away(), Some(true));
    let s = screen(&app, 130, 12);
    assert!(s.contains("L back to SYS-BRK-1 ↑"), "{s}");
    press(&mut app, KeyCode::Char('L'));
    let s = screen(&app, 130, 12);
    assert_eq!(app.selected_away(), None);
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    assert!(!s.contains("back to"), "{s}");
    // From the outline too.
    for _ in 0..20 {
        if app.selected_away().is_some() {
            break;
        }
        press(&mut app, KeyCode::PageDown);
        let _ = screen(&app, 130, 12);
    }
    assert_eq!(app.selected_away(), Some(true));
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.pane, Pane::Tree);
    press(&mut app, KeyCode::Char('L'));
    let _ = screen(&app, 130, 12);
    assert_eq!(app.selected_away(), None);
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    // The help names it.
    assert!(
        super::ui::help_text("Document").contains("L             the selected item back into view")
    );
}

/// <tyr-item id="2038f0ab-47d2-4e4f-9916-2de983e042e9" type="unittest">
/// Moving in a document: ↑↓ by item with a message past the last, PgDn and Ctrl+↓ by
/// page and line, Home; ← → walking into other documents and Backspace back; the
/// outline selecting a heading's item and opening a file; a click selecting an item
/// and a second one going to its links; Tab through the panes; the footer and the help.
/// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
/// <tyr-link type="verifies" target="48ab8b2b-e670-4125-9514-16649e8186d6"></tyr-link>
/// </tyr-item>
#[test]
fn document_navigation() {
    use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    let _ = screen(&app, 130, 30);
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SYS-BRK-2");
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SYS-BRK-2");
    assert!(app.status.contains("last item"), "{}", app.status);
    press(&mut app, KeyCode::Home);
    assert_eq!(focus_key(&app), "SYS-BRK-1");

    // Scrolling by page and by line moves the text, not the selection.
    let scroll = |app: &App| app.doc.as_ref().unwrap().scroll;
    let _ = screen(&app, 130, 16);
    let top = scroll(&app);
    press(&mut app, KeyCode::PageDown);
    assert!(scroll(&app) > top);
    let paged = scroll(&app);
    app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL));
    assert_eq!(scroll(&app), paged - 1);
    assert_eq!(focus_key(&app), "SYS-BRK-1");

    // Walk downstream into another document, and come back.
    press(&mut app, KeyCode::Right);
    assert_eq!(focus_key(&app), "SW-BRK-1");
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/software/brake-sw.md"
    );
    assert_eq!(app.pane, Pane::Doc);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/system/brake.md"
    );
    // Upstream into the customer project's document.
    press(&mut app, KeyCode::Left);
    assert_eq!(focus_key(&app), "CUS-BRK-1");
    let s = screen(&app, 130, 30);
    assert!(s.contains("CUS-BRK-1"), "{s}");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(focus_key(&app), "SYS-BRK-1");

    // The outline: the item rows select, a file row opens its document.
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.pane, Pane::Tree);
    let rows = app.outline();
    let sel = app.doc.as_ref().unwrap().outline_sel;
    assert!(
        matches!(rows[sel], super::document::OutlineRow::Item(_)),
        "{rows:?}"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SYS-BRK-2");
    // A document of references only is a file row too, with how many it holds; it
    // opens on the first item it lists, shown as a listed row, and keeps that item.
    press(&mut app, KeyCode::Home);
    assert!(
        matches!(&app.outline()[0], super::document::OutlineRow::File { path, refs: Some(6), .. }
            if path == "requirements/overview.md"),
        "{:?}",
        app.outline()
    );
    assert!(screen(&app, 160, 30).contains("╎ 6 references"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/overview.md"
    );
    assert_eq!(focus_key(&app), "SW-BRK-1");
    let rows = app.outline();
    assert!(
        rows.iter()
            .any(|r| matches!(r, super::document::OutlineRow::Listed(_)))
    );
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("╎ SW-BRK-1") && s.contains("from requirements/software/brake-sw.md:4"),
        "{s}"
    );
    // Another file row opens that file.
    let at = rows
        .iter()
        .position(|r| {
            matches!(r, super::document::OutlineRow::File { path, .. }
            if path == "requirements/software/brake-sw.md")
        })
        .unwrap();
    press(&mut app, KeyCode::Home);
    for _ in 0..at {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/software/brake-sw.md"
    );
    // Tab: outline, document, upstream, downstream.
    let mut panes = Vec::new();
    for _ in 0..4 {
        press(&mut app, KeyCode::Tab);
        panes.push(app.pane);
    }
    assert_eq!(panes, [Pane::Doc, Pane::Lists, Pane::Lists, Pane::Tree]);

    // A click on an item selects it; a second click goes to its links.
    press(&mut app, KeyCode::Tab);
    let s = screen(&app, 130, 60);
    let (y, x) = pos(&s, "SW-BRK-2 ▌").expect(&s);
    let (y, x) = (y as u16, x as u16 + 2);
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse(click);
    assert_eq!(focus_key(&app), "SW-BRK-2");
    assert_eq!(app.pane, Pane::Doc);
    let _ = screen(&app, 130, 60);
    app.handle_mouse(click);
    assert_eq!(app.pane, Pane::Lists);

    // The footer and the help.
    while app.pane != Pane::Doc {
        press(&mut app, KeyCode::Tab);
    }
    // The selected item, scrolled to in a taller window, back in view at this size.
    let _ = screen(&app, 160, 30);
    press(&mut app, KeyCode::Char('L'));
    let f = footer(&app, 160, 30);
    for k in ["↑↓ item", "pgup pgdn scroll", "z view", "v plain", "? help"] {
        assert!(f.contains(k), "{k}: {f}");
    }
    press(&mut app, KeyCode::Char('?'));
    let s = screen(&app, 130, 40);
    assert!(s.contains("Document") && s.contains("items only"), "{s}");
}

/// <tyr-item id="195b8fa0-bc74-404c-ab78-48f581ce9df8" type="unittest">
/// Ctrl+F finds in the document as shown: in the text between items, in items and in
/// their titles; not in what `z i` hides; "k of n" and "no matches" in the bar, enter
/// and ↑ step around, the current match marked; Esc closes it and the text is offered
/// again. In Browse it finds in the item's text; in Check it says where it works.
/// <tyr-link type="verifies" target="57c208d8-73cb-4d2d-9c67-94cb5a944e88"></tyr-link>
/// </tyr-item>
#[test]
fn find_in_a_document_and_an_item() {
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let (_d, mut app) = example();
    // Check: not here.
    press(&mut app, KeyCode::Char('4'));
    press_key(&mut app, ctrl('f'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.status.contains("Document"), "{}", app.status);
    press(&mut app, KeyCode::Char('2'));
    press_key(&mut app, ctrl('f'));
    assert!(matches!(app.mode, Mode::Find(_)), "{}", app.status);
    typed(&mut app, "controller");
    let count = |app: &App| match &app.mode {
        Mode::Find(f) => app.find_hits(&f.query).0.len(),
        _ => 0,
    };
    let all = count(&app);
    // The introduction, SYS-BRK-1 and SYS-BRK-2's text.
    assert!(all >= 3, "{all}");
    let s = screen(&app, 160, 40);
    assert!(
        s.contains(&format!("1 of {all}")) && s.contains("Find in requirements/system/brake.md"),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app, 160, 40).contains(&format!("2 of {all}")));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    assert!(screen(&app, 160, 40).contains(&format!("{all} of {all}")));
    // A title.
    for _ in 0.."controller".len() {
        press(&mut app, KeyCode::Backspace);
    }
    typed(&mut app, "brake light");
    assert!(count(&app) >= 2, "title and text");
    typed(&mut app, "zzz");
    assert!(screen(&app, 160, 40).contains("no matches"));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.find_last, "brake lightzzz");
    // Items only: the introduction is not searched.
    view(&mut app, 'i');
    press_key(&mut app, ctrl('f'));
    press_key(&mut app, ctrl('u'));
    typed(&mut app, "controller");
    assert_eq!(count(&app), all - 1);
    press(&mut app, KeyCode::Esc);
    // Browse: the item's text.
    press(&mut app, KeyCode::Char('1'));
    press_key(&mut app, ctrl('f'));
    press_key(&mut app, ctrl('u'));
    typed(&mut app, "pedal");
    assert_eq!(count(&app), 3, "the title and text of SYS-BRK-1");
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("Find in SYS-BRK-1") && s.contains("1 of 3"),
        "{s}"
    );
}

/// <tyr-item id="ee7344ee-bafc-489e-bb31-c18b8271c5b6" type="unittest">
/// `z i` hides the text outside items and `v` shows the items as written, without tags;
/// the Item pane shows every field and both link lists; under 100 columns beside the
/// outline it goes below the document, and `s` puts it beside; a narrow screen draws.
/// <tyr-link type="verifies" target="a4f6201f-9509-47e6-8c39-f57cf253d2c9"></tyr-link>
/// </tyr-item>
#[test]
fn document_items_only_and_item_pane() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('2'));
    let s = screen(&app, 200, 40);
    assert!(s.contains("This document holds"), "{s}");
    // Beside on a wide screen: fields and links.
    for t in [
        "Asil: D",
        "Standard: ISO 26262",
        "Upstream (2)",
        "Downstream (2)",
        "SW-BRK-1",
    ] {
        assert!(s.contains(t), "{t}: {s}");
    }
    let beside = |s: &str| {
        let (doc, item) = (
            pos(s, "SYS-BRK-1 ▌").unwrap(),
            pos(s, "SYS-BRK-1 · sys_req").unwrap(),
        );
        assert!(item.0 > doc.0 || item.1 > doc.1 + 40, "{s}");
        item.1 > doc.1 + 40
    };
    assert!(beside(&s));
    view(&mut app, 'i');
    let s = screen(&app, 200, 40);
    assert!(
        !s.contains("This document holds") && s.contains("items only (z i)"),
        "{s}"
    );
    press(&mut app, KeyCode::Char('v'));
    let s = screen(&app, 200, 40);
    assert!(
        s.contains("### Brake light") && s.contains("plain (v)"),
        "{s}"
    );
    assert!(!s.contains("tyr-item") && !s.contains("tyr-field"), "{s}");

    // Below at 130 columns; `s` puts it beside.
    let s = screen(&app, 130, 40);
    assert!(!beside(&s));
    press(&mut app, KeyCode::Char('s'));
    assert!(beside(&screen(&app, 130, 40)));
    let s = screen(&app, 60, 20);
    assert!(s.contains("Document"), "{s}");
}

/// <tyr-item id="6cc67f2e-8243-46df-a385-52fbd04cbf81" type="unittest">
/// Starting in the Document perspective (`tyr doc --tui`): the start item's document is
/// open with that item focused and on screen, also further down a short screen.
/// <tyr-link type="verifies" target="b3c6a763-2f37-44e9-bd63-4ae73231c97f"></tyr-link>
/// </tyr-item>
#[test]
fn start_in_document() {
    use super::app::Perspective;
    let (d, _) = example();
    for (key, file) in [
        ("SYS-BRK-2", "requirements/system/brake.md"),
        ("224333b9", "requirements/software/brake-sw.md"),
    ] {
        let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
        let mut app = App::new(ws, Some(key)).unwrap();
        assert!(begin(&mut app, Start::Document { file: None }).is_none());
        assert_eq!(app.perspective, Perspective::Document);
        assert_eq!(app.doc.as_ref().unwrap().doc.file, file);
        let s = screen(&app, 130, 16);
        assert!(s.contains(&format!("{key} ▌")), "{s}");
    }
}

/// <tyr-item id="a155e040-1a57-487f-be1d-bb90a8615821" type="unittest">
/// A document of references only (`tyr doc requirements/overview.md --tui`): open on
/// the first item it lists, its references rendered as their targets' labels, the
/// listed items as dashed cards and outline rows that the arrow keys go between
/// without leaving the document; the Item pane shows where the item is referred to;
/// `u` goes from a listed item to the document holding it, and back to the list.
/// <tyr-link type="verifies" target="48ab8b2b-e670-4125-9514-16649e8186d6"></tyr-link>
/// </tyr-item>
#[test]
fn document_of_references() {
    use super::app::Perspective;
    let (d, _) = example();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SW-BRK-1")).unwrap();
    let file = Some("requirements/overview.md".to_string());
    assert!(begin(&mut app, Start::Document { file }).is_none());
    assert_eq!(app.perspective, Perspective::Document);
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/overview.md"
    );
    let s = screen(&app, 160, 50);
    for t in [
        "▾ requirements/overview.md     ╎ 6 references",
        "╎ SW-BRK-1 Pedal to actuator latency",
        "as SYS-BRK-2: Brake light",
        "SW-BRK-1  ╎ Pedal to actuator latency",
        "╎ from requirements/software/brake-sw.md:4",
        "ref ← requirements/overview.md:15",
    ] {
        assert!(s.contains(t), "{t}: {s}");
    }
    assert!(!s.contains("target=") && !s.contains("brake.md#"), "{s}");
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SW-BRK-2");
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/overview.md"
    );
    assert!(screen(&app, 160, 50).contains("SW-BRK-2  ╎"));

    // u on a listed item: where it is held, and what else refers to it. Going home
    // opens its own document on it; u there comes back to the list, the item in focus.
    press(&mut app, KeyCode::Up);
    assert_eq!(focus_key(&app), "SW-BRK-1");
    // One place to go (overview.md, open already, is not offered): u goes there.
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/software/brake-sw.md"
    );
    assert_eq!(focus_key(&app), "SW-BRK-1");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(
        app.doc.as_ref().unwrap().doc.file,
        "requirements/overview.md"
    );
    assert_eq!(focus_key(&app), "SW-BRK-1");

    // An item listed twice is one stop; a reference to no item says so.
    std::fs::write(
        d.path().join("requirements/notes.md"),
        "# Notes\n\n<tyr-list>\n\n- <tyr-ref target=\"SW-BRK-1\"/>\n- <tyr-ref target=\"SW-BRK-1\"/>\n- <tyr-ref target=\"NOPE-1\"/>\n\n</tyr-list>\n",
    )
    .unwrap();
    app.reload().unwrap();
    assert!(app.open_doc(0, "requirements/notes.md"));
    app.focus_key_for_test("SW-BRK-1");
    let s = screen(&app, 160, 150);
    assert!(s.contains("NOPE-1 (missing)"), "{s}");
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SW-BRK-1");
    assert_eq!(app.status, "the last item");
}

/// <tyr-item id="b7b90bb0-d6ba-443c-999e-f4c2079dad03" type="unittest">
/// The items a document's query finds stand where the query is, as dashed cards that
/// the arrow keys reach, in the outline too; the Item pane names the list whose query
/// finds the focused item, and `u` goes there; a query that lists nothing says why.
/// <tyr-link type="verifies" target="72bd15ff-9d80-4b71-ac77-3e9688d99285"></tyr-link>
/// </tyr-item>
#[test]
fn query_rows_in_documents() {
    let (d, _) = example();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SYS-BRK-2")).unwrap();
    let file = Some("requirements/overview.md".to_string());
    assert!(begin(&mut app, Start::Document { file }).is_none());
    app.focus_key_for_test("SYS-BRK-2");
    let s = screen(&app, 160, 150);
    for t in [
        "  Not yet approved",
        "╎ SYS-BRK-2 Brake light",
        "SYS-BRK-2 ╎ Brake light",
        "╎ from requirements/system/brake.md:30",
        "query ← requirements/overview.md:27",
    ] {
        assert!(s.contains(t), "{t}: {s}");
    }
    // The query's items are stops: SW-BRK-2 (also in the first list) comes before.
    press(&mut app, KeyCode::Up);
    assert_eq!(focus_key(&app), "SW-BRK-2");
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SYS-BRK-2");

    // From its own document, u offers the list whose query finds it.
    assert!(app.open_doc(0, "requirements/system/brake.md"));
    app.focus_key_for_test("SYS-BRK-2");
    assert!(
        app.references()
            .iter()
            .any(|(l, u)| l == "query ← requirements/overview.md:27"
                && u == "tyr-file:requirements/overview.md"),
        "{:?}",
        app.references()
    );

    // A query that finds nothing, and one that fails, say so where they stand.
    std::fs::write(
        d.path().join("requirements/notes.md"),
        "# Notes\n\n<tyr-list>\n\n<tyr-query q='type == \"nope\"'/>\n\n<tyr-query q='frob(1)'/>\n\n</tyr-list>\n",
    )
    .unwrap();
    app.reload().unwrap();
    assert!(app.open_doc(0, "requirements/notes.md"));
    let s = screen(&app, 160, 50);
    assert!(s.contains("╎ no item matches the query"), "{s}");
    assert!(s.contains("╎ the query fails:"), "{s}");
}

/// <tyr-item id="5e1d9c47-3a2b-4c8d-9e6f-0a1b2c3d4e5f" type="unittest">
/// A document's table is drawn as a table, heading, rule and a row per item, whose
/// rows the arrow keys reach like items, the focused one highlighted; a row too wide
/// is cut with `…`; a query of it that fails says why below it, wrapped, or in its place
/// when it has no rows. Above it stands what its queries ask and find, cut between words
/// where it is narrow, and after its rows how many obsolete ones are hidden.
/// <tyr-link type="verifies" target="a9821e23-943c-4fd0-ab15-6e4960161bff"></tyr-link>
/// <tyr-link type="verifies" target="4a51276f-6e2a-405c-a5e0-409b21322b83"></tyr-link>
/// </tyr-item>
#[test]
fn tables_in_documents() {
    let (d, _) = example();
    std::fs::write(
        d.path().join("requirements/table.md"),
        "# Table\n\n<tyr-table columns=\"key, title, asil\">\n<tyr-query q='type == \"sys_req\"' sort=\"key\"/>\n<tyr-query q='type =='/>\n</tyr-table>\n",
    )
    .unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SYS-BRK-1")).unwrap();
    let file = Some("requirements/table.md".to_string());
    assert!(begin(&mut app, Start::Document { file }).is_none());
    app.focus_key_for_test("SYS-BRK-1");
    let s = screen(&app, 160, 40);
    for t in [
        "╎ Key        Title                 Asil",
        "╎ ─────────  ────────────────────  ────",
        "╎ SYS-BRK-1  Brake on pedal press  D",
        "╎ SYS-BRK-2  Brake light           B",
        "╎ the query fails:",
        "╎ 2 items, the rest not known · where type == · and 1 more query",
    ] {
        assert!(s.contains(t), "{t}: {s}");
    }
    press(&mut app, KeyCode::Down);
    assert_eq!(focus_key(&app), "SYS-BRK-2");
    press(&mut app, KeyCode::Up);
    assert_eq!(focus_key(&app), "SYS-BRK-1");
    let s = screen(&app, 30, 40);
    assert!(s.contains("…"), "{s}");

    std::fs::write(
        d.path().join("requirements/table.md"),
        "# Table\n\n<tyr-table columns=\"key\">\n<tyr-query q='type =='/>\n</tyr-table>\n",
    )
    .unwrap();
    app.reload().unwrap();
    assert!(app.open_doc(0, "requirements/table.md"));
    let s = screen(&app, 160, 40);
    assert!(s.contains("╎ the query fails:"), "{s}");
    assert!(!s.contains("no item matches the table"), "{s}");
    // To its end, over several rows.
    assert!(s.contains("IDENTIFIER}"), "{s}");
    assert!(s.contains("╎ not known · where type =="), "{s}");

    // What it finds nothing for, and the rows hidden as obsolete.
    std::fs::write(
        d.path().join("requirements/table.md"),
        concat!(
            "# Table\n\n<tyr-table columns=\"key\">\n",
            "<tyr-query q='key == \"SYS-BRK-1\" && title == \"none\"'/>\n</tyr-table>\n\n",
            "<tyr-table columns=\"key\">\n",
            "<tyr-query q='key in [\"SYS-BRK-1\", \"SYS-BRK-2\"] && (obsolete || !obsolete)'/>\n",
            "</tyr-table>\n",
        ),
    )
    .unwrap();
    let brake = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&brake).unwrap();
    let at = text.find("SYS-BRK-2").unwrap();
    let tag = text[..at].rfind("<tyr-item ").unwrap() + "<tyr-item ".len();
    std::fs::write(
        &brake,
        format!("{}obsolete=\"true\" {}", &text[..tag], &text[tag..]),
    )
    .unwrap();
    app.reload().unwrap();
    assert!(app.open_doc(0, "requirements/table.md"));
    let s = screen(&app, 160, 40);
    assert!(s.contains("╎ nothing found · where key == "), "{s}");
    assert!(!s.contains("no item matches"), "{s}");
    assert!(s.contains("╎ 2 items · where key in ["), "{s}");
    assert!(s.contains("╎ 1 obsolete item hidden (z o)"), "{s}");
    // Narrow: cut between words, what follows whole.
    let s = screen(&app, 60, 40);
    assert!(s.contains(" … "), "{s}");
}

/// <tyr-item id="fc4ef89e-4518-4549-be67-9f25209e50c7" type="unittest">
/// In Document, `space` `d` on an item a list or table of the open document names takes
/// only that entry out; on one a list's or table's query finds, it asks, naming the
/// written references that go with it, then removes that list or table whole; each
/// through the `ref` operation; an item the document holds is not offered it.
/// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
/// </tyr-item>
#[test]
fn removing_lists_from_document() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/overview.md");
    press(&mut app, KeyCode::Char('2'));
    app.show_document(0, "requirements/overview.md");
    let menu = |app: &mut super::app::App| {
        press(app, KeyCode::Char(' '));
        screen(app, 140, 40)
    };

    app.focus_key_for_test("SW-BRK-1");
    let s = menu(&mut app);
    assert!(s.contains("d  take it out of this list (line 13)"), "{s}");
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(
        app.status,
        "removed 1 reference from requirements/overview.md"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("8b8e724f"), "{text}");
    assert!(text.contains("53f01fb8"), "{text}");

    // A row a table names: only that row goes.
    tyr_core::api::reference::run(
        &mut app.ws,
        &tyr_core::api::reference::RefArgs {
            from: "requirements/overview.md".into(),
            to: vec!["SW-BRK-1".into()],
            table: true,
            ..Default::default()
        },
    )
    .unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    let s = menu(&mut app);
    assert!(s.contains("d  take its row out of this table (line"), "{s}");
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(
        app.status,
        "removed 1 reference from requirements/overview.md"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("8b8e724f"), "{text}");
    assert!(text.contains("<tyr-table "), "{text}");

    // A list its query fills: removed whole, after asking.
    app.focus_key_for_test("SYS-BRK-2");
    let s = menu(&mut app);
    assert!(
        s.contains("d  remove the list whose query finds it (line"),
        "{s}"
    );
    press(&mut app, KeyCode::Char('d'));
    assert!(screen(&app, 140, 40).contains("Remove the list on line"));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("<tyr-query q='has(fields.status)")
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "removed a list from requirements/overview.md");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("<tyr-query q='has(fields.status)"), "{text}");

    // The table with a row a reference names: the prompt says it goes too.
    tyr_core::api::reference::run(
        &mut app.ws,
        &tyr_core::api::reference::RefArgs {
            from: "requirements/overview.md".into(),
            to: vec!["SW-BRK-2".into()],
            table: true,
            ..Default::default()
        },
    )
    .unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-1");
    assert!(menu(&mut app).contains("d  remove the table whose query finds it (line"));
    press(&mut app, KeyCode::Char('d'));
    let s = screen(&app, 140, 40);
    assert!(
        s.contains("yes, remove the table and its 1 written reference"),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "removed a table from requirements/overview.md");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("<tyr-table "), "{text}");

    // An item the document holds: not offered.
    app.focus_key_for_test("SW-BRK-2");
    app.show_document(0, "requirements/software/brake-sw.md");
    let s = menu(&mut app);
    assert!(
        !s.contains("take it out") && !s.contains("remove the"),
        "{s}"
    );
}

/// <tyr-item id="7d2c4b1a-9e8f-4a3b-8c5d-6e7f8a9b0c1d" type="unittest">
/// The actions menu lists the items a query finds and adds a table of them (columns
/// filled in with `key, title`), through the `ref` operation, saying how many items the
/// query finds and where; nothing is then stale. The query's example names the model's
/// first item type.
/// <tyr-link type="verifies" target="8253e961-a1c9-41a1-b6ce-8d28bc137833"></tyr-link>
/// </tyr-item>
#[test]
fn queries_and_tables_from_the_actions_menu() {
    let (d, mut app) = example();
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('w'));
    // Items of this project.
    press(&mut app, KeyCode::Enter);
    // The example names the model's first item type.
    let Mode::Wizard(w) = &app.mode else {
        panic!("no wizard: {}", app.status)
    };
    let super::app::Prompt::Input(i) = &w.prompt else {
        panic!("not an input")
    };
    assert!(i.hint.ends_with("type == \"sys_req\""), "{}", i.hint);
    typed(&mut app, "type == \"sys_req\"");
    press(&mut app, KeyCode::Enter);
    // In file order, all of them.
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with(
            "listed the 2 items the query finds at requirements/software/brake-sw.md:"
        ),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('t'));
    // Items of this project, then its columns.
    press(&mut app, KeyCode::Enter);
    let Mode::Wizard(w) = &app.mode else {
        panic!("no wizard: {}", app.status)
    };
    let super::app::Prompt::Input(i) = &w.prompt else {
        panic!("not an input")
    };
    assert_eq!(i.value, "key, title");
    assert!(
        (i.hint).starts_with("separated by commas: fields (asil, status, standard, …), or key"),
        "{}",
        i.hint
    );
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "asil == \"D\"");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with(
            "wrote a table of the 2 items the query finds at requirements/software/brake-sw.md:"
        ),
        "{}",
        app.status
    );
    let sw = std::fs::read_to_string(d.path().join("requirements/software/brake-sw.md")).unwrap();
    assert!(sw.contains("<tyr-query q='type == \"sys_req\"'>"), "{sw}");
    assert!(
        sw.contains("<tyr-table columns=\"key, title\">\n<tyr-query q='asil == \"D\"'/>\n\n| Key"),
        "{sw}"
    );
    // Written as `check --fix` writes them: nothing stale (the item changed, so a
    // reviewed link to it is suspect).
    let r = tyr_core::api::check::run(&mut app.ws, &Default::default()).unwrap();
    let ds = r.diagnostics.unwrap_or_default();
    assert_eq!(r.errors, 0, "{ds:?}");
    assert!(
        !ds.iter().any(|d| d.code.as_str().starts_with("stale")),
        "{ds:?}"
    );
}

/// <tyr-item id="fe817c7b-c5c5-4609-8ae3-5665b6137bff" type="unittest">
/// The actions menu refers to an item the text mentions (offering only those) and lists
/// an item in the text, through the `ref` operation, saying what it wrote and where; an
/// item that mentions no other item's key has the first action greyed with why.
/// <tyr-link type="verifies" target="c225937b-987d-46ea-8328-9ccef0362f76"></tyr-link>
/// </tyr-item>
#[test]
fn references_from_the_actions_menu() {
    let (d, mut app) = example();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('f'));
    let Mode::Wizard(w) = &app.mode else {
        panic!("no picker: {}", app.status)
    };
    let super::app::Prompt::Pick(p) = &w.prompt else {
        panic!("not a picker")
    };
    assert_eq!(p.options.len(), 1);
    assert!(
        p.options[0].label.contains("CUS-BRK-2"),
        "{:?}",
        p.options[0]
    );
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "referred to CUS-BRK-2 at requirements/software/brake-sw.md:25 · \
         warning[suspect-link]: the link from 1cb97a70 to SW-BRK-1 is suspect now \
         (`tyr review 1cb97a70 --to SW-BRK-1` once it is checked) · \
         SW-BRK-1 stays approved, now with another text"
    );
    let sw = std::fs::read_to_string(d.path().join("requirements/software/brake-sw.md")).unwrap();
    assert!(
        sw.contains("project=\"tyr/brake-customer-reqs\">[CUS-BRK-2]("),
        "{sw}"
    );

    // Listing: any item; the list is added after the text.
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('l'));
    typed(&mut app, "SYS-BRK-1");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .starts_with("listed SYS-BRK-1 in a list at requirements/software/brake-sw.md:"),
        "{}",
        app.status
    );
    let sw = std::fs::read_to_string(d.path().join("requirements/software/brake-sw.md")).unwrap();
    assert!(
        sw.contains("<tyr-list>\n\n- <tyr-ref target=\"7712bd70"),
        "{sw}"
    );
    assert!(
        tyr_core::api::check::run(&mut app.ws, &Default::default())
            .unwrap()
            .errors
            == 0
    );

    // Sensor filtering mentions no key.
    app.focus_key_for_test("224333b9");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.status, "its text mentions no item by key");
}

/// <tyr-item id="51d3d35f-b620-41b4-b175-314beeb71bff" type="unittest">
/// Setting a multiple enum field opens a checklist of its values with those set ticked;
/// space ticks and unticks, typing filters, enter writes the ticked values in one set,
/// and esc leaves the item as it was. A multiple string field opens an input holding
/// the values separated by commas.
/// <tyr-link type="verifies" target="399335c9-c1a1-47aa-8e05-4c498f2b6ef1"></tyr-link>
/// </tyr-item>
#[test]
fn checklist_for_multiple_fields() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: market, type: {type: enum, values: [eu, uk, us]}, multiple: true}\n      - {name: tags, type: string, multiple: true}\n",
    )
    .unwrap();
    let file = p.join("r.md");
    std::fs::write(
        &file,
        "```xml tyr\n<tyr-item id=\"94ae5d10-a4d0-4f20-8a3b-0592d6f1b413\" type=\"req\" key=\"R-1\" market=\"uk\" tags=\"b, a\">\n```\n\n### One\n\n```xml tyr\n</tyr-item>\n```\n",
    )
    .unwrap();
    let s = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(s, Some("R-1")).unwrap();
    let open = |app: &mut App| {
        app.handle_key(key(KeyCode::Char(' ')));
        app.handle_key(key(KeyCode::Char('s')));
        answer(app, "market");
    };
    open(&mut app);
    let s = screen(&app, 100, 30);
    assert!(
        s.contains("Market of R-1: uk  (space ticks, enter sets)"),
        "{s}"
    );
    assert!(
        s.contains("[ ] eu") && s.contains("[x] uk") && s.contains("[ ] us"),
        "{s}"
    );
    // Tick eu (the first), filter to us and tick it, untick uk.
    app.handle_key(key(KeyCode::Char(' ')));
    typed(&mut app, "us");
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Backspace));
    app.handle_key(key(KeyCode::Backspace));
    app.handle_key(key(KeyCode::Down));
    app.handle_key(key(KeyCode::Char(' ')));
    let s = screen(&app, 100, 30);
    assert!(
        s.contains("[x] eu") && s.contains("[ ] uk") && s.contains("[x] us"),
        "{s}"
    );
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.status, "R-1 market: uk → eu, us");
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains(r#"market="eu, us""#)
    );

    // Esc writes nothing.
    open(&mut app);
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Esc));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains(r#"market="eu, us""#)
    );

    // A multiple string: an input holding the values.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    answer(&mut app, "tags");
    let s = screen(&app, 100, 30);
    assert!(
        s.contains("b, a") && s.contains("several separated by commas"),
        "{s}"
    );
    answer(&mut app, "b, c");
    assert_eq!(app.status, "R-1 tags: b, a → b, c");
}

/// <tyr-item id="39ec169b-aed5-4f01-8e9c-a08185b64f96" type="unittest">
/// With external projects the tree's top rows are the projects, this one unfolded; the
/// tree follows the focus into another project and back, in trace and files mode, and the
/// header names the focused item's project; `P` selects the focused item's project row; a
/// filter runs in every project, with a note where it cannot; an unavailable project says
/// why and does not unfold; the outline of an external document lists that project's
/// files; a project without externals has no project rows.
/// <tyr-link type="verifies" target="62617420-e9b0-4808-8770-831024989675"></tyr-link>
/// </tyr-item>
#[test]
fn projects_in_the_tree() {
    use super::tree::RowKind;
    let (d, mut app) = example();
    let ext = "tyr/brake-customer-reqs";
    let selected = |app: &App| {
        app.tree
            .selected()
            .and_then(|r| r.item())
            .map(|r| focused_key_of(app, r))
            .unwrap_or_default()
    };
    // Both projects, this one unfolded and the other folded with its count.
    assert_eq!(selected(&app), "SYS-BRK-1");
    let s = screen(&app, 240, 40);
    assert!(s.contains("▾ tyr/brake-example"), "{s}");
    assert!(s.contains("▸ ↗ tyr/brake-customer-reqs  3 items"), "{s}");

    // Walking up into the customer project: the tree follows, under its project row.
    app.handle_key(key(KeyCode::Left));
    assert_eq!(focused_key(&app), "CUS-BRK-1");
    assert_eq!(selected(&app), "CUS-BRK-1");
    let s = screen(&app, 160, 40);
    assert!(s.contains(&format!("▾ ↗ {ext}")), "{s}");
    let header = s.lines().next().unwrap();
    assert!(
        header.contains(&format!("↗ {ext}")),
        "the header names the project: {s}"
    );
    // In files mode too.
    app.handle_key(key(KeyCode::Char('t')));
    app.handle_key(key(KeyCode::Char('t')));
    view(&mut app, 'm');
    assert_eq!(selected(&app), "CUS-BRK-1");
    assert!(
        tree_labels(&app)
            .iter()
            .any(|l| l.ends_with("requirements/customer.md"))
    );
    // Past current, back to by trace.
    view(&mut app, 'm');
    view(&mut app, 'm');
    // And back: the tree selects SYS-BRK-1 again.
    app.pane = super::app::Pane::Lists;
    app.handle_key(key(KeyCode::Right));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    assert_eq!(selected(&app), "SYS-BRK-1");
    let header = screen(&app, 160, 40).lines().next().unwrap().to_string();
    assert!(!header.contains(ext), "{header}");

    // The tree also follows when it comes back: after t, after F, and back in Browse.
    app.handle_key(key(KeyCode::Char('t')));
    app.pane = super::app::Pane::Lists;
    app.handle_key(key(KeyCode::Left));
    assert_eq!(focused_key(&app), "CUS-BRK-1");
    app.handle_key(key(KeyCode::Char('t')));
    assert_eq!(selected(&app), "CUS-BRK-1");
    app.apply_filter(r#"key == "SYS-BRK-2""#).unwrap();
    let r = app.ws.resolve_any("CUS-BRK-1").unwrap();
    app.set_focus_ref(r, true);
    app.handle_key(key(KeyCode::Char('F')));
    assert_eq!(selected(&app), "CUS-BRK-1");
    app.handle_key(key(KeyCode::Char('2')));
    app.handle_key(key(KeyCode::Char('1')));
    assert_eq!(selected(&app), "CUS-BRK-1");
    app.pane = super::app::Pane::Lists;
    app.handle_key(key(KeyCode::Right));
    assert_eq!(focused_key(&app), "SYS-BRK-1");

    // P: the tree, with the focused item's project selected.
    app.handle_key(key(KeyCode::Char('t')));
    app.handle_key(key(KeyCode::Char('P')));
    assert!(app.tree.visible);
    assert_eq!(app.pane, super::app::Pane::Tree);
    assert_eq!(app.tree.selected().and_then(|r| r.project()), Some(0));
    assert!(app.status.contains(ext), "{}", app.status);
    // An external item chosen in the tree is focused, read-only.
    app.handle_key(key(KeyCode::Char('G')));
    app.handle_key(key(KeyCode::Right));
    app.handle_key(key(KeyCode::Right));
    assert!(
        focused_key(&app).starts_with("CUS-BRK-"),
        "{}",
        focused_key(&app)
    );
    app.handle_key(key(KeyCode::Char('a')));
    assert!(
        app.status.contains(": change it there (`tyr --project"),
        "{}",
        app.status
    );

    // A filter runs in every project; where a field is unknown, the row says so.
    app.apply_filter(r#"key == "CUS-BRK-1" || key == "SYS-BRK-1""#)
        .unwrap();
    assert_eq!(app.tree.match_count(), Some(2));
    let labels = tree_labels(&app);
    assert!(labels.iter().any(|l| l.trim() == "CUS-BRK-1"), "{labels:?}");
    assert!(labels.iter().any(|l| l.trim() == "SYS-BRK-1"), "{labels:?}");
    app.apply_filter(r#"asil == "D""#).unwrap();
    let note = app.tree.rows.iter().find_map(|r| match &r.kind {
        RowKind::Project {
            project: 1, note, ..
        } => note.clone(),
        _ => None,
    });
    assert!(note.is_some_and(|n| n.contains("the filter does not apply")));
    app.handle_key(key(KeyCode::Char('F')));

    // The outline of an external document: that project's files, named in its title.
    let r = app.ws.resolve_any("CUS-BRK-2").unwrap();
    app.set_focus_ref(r, true);
    app.handle_key(key(KeyCode::Char('2')));
    let s = screen(&app, 160, 40);
    assert!(s.contains(&format!("Outline of ↗ {ext}")), "{s}");
    assert!(s.contains("requirements/customer.md"), "{s}");
    assert!(!s.contains("requirements/system/brake.md"), "{s}");
    app.handle_key(key(KeyCode::Char('1')));

    // Paths limit this project only: the other one stays whole, counted in items, and
    // an item of it started on is in the tree.
    let sw = d
        .path()
        .join("requirements/software")
        .to_string_lossy()
        .into_owned();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut scoped = App::new(ws, Some("CUS-BRK-2")).unwrap();
    scoped.set_scope(&[sw]).unwrap();
    assert_eq!(selected(&scoped), "CUS-BRK-2");
    assert!(!scoped.status.contains("outside"), "{}", scoped.status);
    scoped.handle_key(key(KeyCode::Char('P')));
    scoped.handle_key(key(KeyCode::Left));
    let s = screen(&scoped, 240, 40);
    assert!(s.contains(&format!("▸ ↗ {ext}  3 items")), "{s}");

    // An unavailable project says why, and does not unfold.
    let other = d.path().join("../brake-customer-reqs");
    std::fs::rename(&other, d.path().join("../moved")).unwrap();
    let r = app.ws.resolve_any("SYS-BRK-1").unwrap();
    app.set_focus_ref(r, true);
    app.reload().unwrap();
    let row = app
        .tree
        .rows
        .iter()
        .position(|r| r.project() == Some(1))
        .unwrap();
    assert!(!app.tree.rows[row].expandable);
    assert!(screen(&app, 160, 40).contains("not available"));
    app.pane = super::app::Pane::Tree;
    app.tree.sel = row - 1;
    app.handle_key(key(KeyCode::Down));
    assert!(app.status.contains("not available"), "{}", app.status);

    // Without external projects only this one's row, its items beside it.
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    std::fs::write(
        t.path().join("r.md"),
        "```xml tyr\n<tyr-item id=\"94ae5d10-a4d0-4f20-8a3b-0592d6f1b413\" type=\"req\">\n```\n\n### One\n\n```xml tyr\n</tyr-item>\n```\n",
    )
    .unwrap();
    let ws = Workspace::open(t.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    let projects = app.tree.rows.iter().filter(|r| r.project().is_some());
    assert_eq!(projects.count(), 1);
    assert_eq!((app.tree.rows[0].depth, app.tree.rows[1].depth), (0, 0));
    // P selects it, and says that there are no others.
    app.handle_key(key(KeyCode::Char('4')));
    app.handle_key(key(KeyCode::Char('P')));
    assert_eq!(app.perspective, super::app::Perspective::Browse);
    assert_eq!(app.tree_project(), Some(0));
    assert!(
        app.status.contains("no external projects"),
        "{}",
        app.status
    );
}

/// <tyr-item id="720cd543-cc7d-44a8-b419-cfe83ee3dec1" type="unittest">
/// The search finds documents by their path, "doc" where an item has its type, and
/// Enter opens the one chosen in the Document perspective, its first item focused.
/// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
/// </tyr-item>
#[test]
fn search_opens_documents() {
    let (_ex, mut app) = example();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "system brake md");
    match &app.mode {
        Mode::Search(p) => {
            let label = &p.current().unwrap().label;
            assert_eq!(label, "doc  requirements/system/brake.md");
        }
        _ => panic!("not searching"),
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, super::app::Perspective::Document);
    assert_eq!(
        app.doc.as_ref().map(|d| d.doc.file.as_str()),
        Some("requirements/system/brake.md")
    );
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    // One entry per document, not one per item in it.
    press(&mut app, KeyCode::Char('/'));
    match &app.mode {
        Mode::Search(p) => {
            let docs = p
                .options
                .iter()
                .filter(|o| o.label == "doc  requirements/system/brake.md");
            assert_eq!(docs.count(), 1);
        }
        _ => panic!("not searching"),
    }
}

/// <tyr-item id="9b21dc1d-03b7-4131-a2d9-063e847fc78f" type="unittest">
/// The items read in Search are laid out again when the file changes, the focus
/// moves or the width changes, never shown from an older layout.
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn search_reads_items_as_they_are_now() {
    let (d, mut app) = example();
    press(&mut app, KeyCode::Char('3'));
    typed(&mut app, "brake light output");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('*'));
    assert!(screen(&app, 160, 40).contains("actuator command is active"));
    let sw = d.path().join("requirements/software/brake-sw.md");
    let t = std::fs::read_to_string(&sw).unwrap();
    std::fs::write(
        &sw,
        t.replace("actuator command is active", "actuator signal is active"),
    )
    .unwrap();
    app.reload().unwrap();
    let s = screen(&app, 160, 40);
    assert!(s.contains("actuator signal is active"), "{s}");
    assert!(screen(&app, 120, 40).contains("actuator signal is active"));
}

/// <tyr-item id="988d9cb6-50e9-4a07-afd0-d16594125067" type="unittest">
/// Items a narrower search let go come back chosen when its words are deleted again,
/// and Esc in the matches lets every chosen item go (again, it goes back).
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn search_brings_back_what_it_let_go() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('3'));
    typed(&mut app, "brake");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('*'));
    let all = app.search.chosen.len();
    assert!(all > 2, "{all}");
    press(&mut app, KeyCode::Char('f'));
    typed(&mut app, " light");
    press(&mut app, KeyCode::Enter);
    let narrow = app.search.chosen.len();
    assert!(narrow < all, "{narrow} of {all}");
    press(&mut app, KeyCode::Char('f'));
    for _ in 0..6 {
        press(&mut app, KeyCode::Backspace);
    }
    assert_eq!(app.search.text, "brake");
    assert_eq!(
        app.search.chosen.len(),
        all,
        "the words deleted bring them back"
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert!(app.search.chosen.is_empty());
    assert_eq!(app.status, "selection cleared");
    assert!(app.search.let_go.is_empty());
}

/// <tyr-item id="62cbccd0-eb16-40ff-8abd-bf3ca6d6fcff" type="unittest">
/// Search (3) hides the tree; words match as typed, a query runs on Enter; rows are
/// chosen with m and read below by their document's layout; a new query keeps chosen
/// only the items it still finds; Document then shows the focused item, and Browse
/// shows the tree again.
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// <tyr-link type="verifies" target="4f43a673-49b9-42bd-ae9c-c48a445f5465"></tyr-link>
/// </tyr-item>
#[test]
fn search_perspective() {
    use super::app::Perspective;
    use super::search::Part;
    let (_d, mut app) = example();
    app.tree.visible = true;
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(app.perspective, Perspective::Search);
    assert!(!app.tree.visible);
    assert_eq!(app.search.part, Part::Input);
    typed(&mut app, "brake light");
    // Words match as typed.
    let found: Vec<String> = app
        .search
        .matches
        .iter()
        .map(|r| focused_key_of(&app, *r))
        .collect();
    assert!(found.contains(&"SYS-BRK-2".to_string()), "{found:?}");
    assert!(!found.contains(&"SYS-BRK-1".to_string()), "{found:?}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.search.part, Part::Grid);
    // Choose SYS-BRK-2 and the first row.
    app.search.cursor = (app.search.matches.iter())
        .position(|r| focused_key_of(&app, *r) == "SYS-BRK-2")
        .unwrap();
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(focused_key(&app), "SYS-BRK-2");
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.search.chosen.len(), 2);
    let s = screen(&app, 160, 40);
    assert!(s.contains("2 chosen"), "{s}");
    assert!(s.contains("SYS-BRK-2 ▌ Brake light"), "{s}");
    // A query: checked as typed, run on Enter, keeping chosen what it still finds.
    press(&mut app, KeyCode::Char('f'));
    press_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
    );
    typed(&mut app, "type == \"sys_req\"");
    assert!(app.search.pending());
    assert!(screen(&app, 160, 40).contains("Enter runs the query"));
    assert_eq!(app.search.chosen.len(), 2, "typing keeps the chosen items");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.search.matches.len(), 2);
    let chosen: Vec<String> = (app.search.reading().iter())
        .map(|r| focused_key_of(&app, *r))
        .collect();
    assert_eq!(chosen, ["SYS-BRK-2"]);
    // A query that does not compile says why and keeps the matches.
    press(&mut app, KeyCode::Char('f'));
    typed(&mut app, " &&");
    assert!(app.search.error.is_some());
    // Ctrl+T reads the box as words, and again as a query.
    let ctrl_t = KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL);
    press_key(&mut app, ctrl_t);
    assert_eq!(app.search.mode(), tyr_core::query::QueryMode::Text);
    press_key(&mut app, ctrl_t);
    assert_eq!(app.search.mode(), tyr_core::query::QueryMode::Cel);
    for _ in 0..3 {
        press(&mut app, KeyCode::Backspace);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.search.matches.len(), 2);
    assert_eq!(app.search.chosen.len(), 1);
    // Another perspective shows the focused item; Browse the tree again.
    app.search.cursor = 0;
    app.search.part = Part::Read;
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(focused_key(&app), "SYS-BRK-2");
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.perspective, Perspective::Document);
    assert_eq!(focused_key(&app), "SYS-BRK-2");
    press(&mut app, KeyCode::Char('1'));
    assert!(app.tree.visible);
    // The keys are named in the footer, whole at 70 columns, and the tabs' numbers too.
    press(&mut app, KeyCode::Char('3'));
    let s = screen(&app, 70, 24);
    let head = s.lines().next().unwrap();
    assert!(
        head.contains("3 Search") && head.contains(" 5 ") && head.contains(" 8 "),
        "{head}"
    );
    assert!(s.lines().last().unwrap().ends_with("? help"), "{s}");
}

/// <tyr-item id="2107e77c-37f1-4910-8665-67ddf57aa812" type="unittest">
/// The builder builds `type is sys_req and (asil is D or not (has a link of type
/// verifies))` by keys alone (g a group, + a condition, n not, Tab the group's
/// quantifier), applies it with the matches `tyr list` finds, and draws the same tree
/// when opened on it again; < and > move a row out of its group and back in, v into
/// the group below as its first row (on the last row it says there is none, and that
/// a group too high would go too deep), J and K
/// within it, w wraps it, keeping the query whole; the field picker shows its
/// sections as headers that cannot be chosen, and every line fits 70 columns.
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn builder_groups_by_keys() {
    use super::app::Mode;
    use super::builder::BuilderPopup;
    let (_d, mut app) = example();
    let cel_of = |app: &App| match &app.mode {
        Mode::Builder(b) => b.cel(),
        _ => panic!("no builder"),
    };
    let popup = |app: &App| -> BuilderPopup {
        match &app.mode {
            Mode::Builder(b) => (**b).clone(),
            _ => panic!("no builder"),
        }
    };
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('b'));
    // type is sys_req.
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "sys_req");
    press(&mut app, KeyCode::Enter);
    // Asked again, the comparison and the value open on what the line has.
    for (back, has) in [(KeyCode::Right, "sys_req"), (KeyCode::Left, "is")] {
        press(&mut app, back);
        press(&mut app, KeyCode::Enter);
        match &app.mode {
            Mode::Builder(b) => match &b.sub {
                Some(super::builder::Sub::Pick(p, _)) => {
                    assert_eq!(p.current().map(|o| o.value.as_str()), Some(has))
                }
                _ => panic!("no picker"),
            },
            _ => panic!("no builder"),
        }
        press(&mut app, KeyCode::Esc);
    }
    // A group, its first condition: asil is D.
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Enter);
    // The field picker: its sections are headers, not options.
    match &app.mode {
        Mode::Builder(b) => match &b.sub {
            Some(super::builder::Sub::Pick(p, _)) => {
                let heads: Vec<&str> = p.headers.iter().map(|(_, h)| h.as_str()).collect();
                assert_eq!(
                    heads,
                    ["This item", "Counts", "Its document", "Other items (links)"]
                );
                assert!(p.options.iter().all(|o| !o.value.is_empty()));
            }
            _ => panic!("no field picker"),
        },
        _ => panic!("no builder"),
    }
    let s = screen(&app, 160, 50);
    assert!(s.contains("── Counts"), "{s}");
    typed(&mut app, "asil");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "D");
    press(&mut app, KeyCode::Enter);
    // Then: not has a link of type verifies; the group any of its rows.
    press(&mut app, KeyCode::Char('+'));
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "has a link of type");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "verifies");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab);
    let want = r#"type == "sys_req" && (asil == "D" || !(links_to("verifies")))"#;
    assert_eq!(cel_of(&app), want);
    let s = screen(&app, 160, 50);
    assert!(s.contains("[Any of] the following"), "{s}");
    assert!(
        s.contains("finds: type is sys_req and (asil is D or not (has a link of type verifies))"),
        "{s}"
    );
    for w in [100, 70] {
        let s = screen(&app, w, 40);
        assert!(s.contains("Any of"), "{w}: {s}");
        for l in s.lines() {
            assert!(l.chars().count() <= w as usize, "{w}: {l}");
        }
    }
    let built = popup(&app).b;
    // Moves: out of the group and back, up within it, wrapped.
    press(&mut app, KeyCode::Char('<'));
    assert_eq!(
        cel_of(&app),
        r#"type == "sys_req" && (asil == "D") && !(links_to("verifies"))"#
    );
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(cel_of(&app), want);
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(
        cel_of(&app),
        r#"type == "sys_req" && (!(links_to("verifies")) || asil == "D")"#
    );
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(cel_of(&app), want);
    press(&mut app, KeyCode::Char('w'));
    assert_eq!(
        cel_of(&app),
        r#"type == "sys_req" && (asil == "D" || (!(links_to("verifies"))))"#
    );
    press(&mut app, KeyCode::Char('<'));
    assert_eq!(cel_of(&app), want);
    // v: the last row has no group below it; the first row goes into the group
    // below as its first row, and < and K take it back.
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(
        popup(&app).note.as_deref(),
        Some("No group just below this row")
    );
    assert_eq!(cel_of(&app), want);
    for _ in 0..4 {
        press(&mut app, KeyCode::Up);
    }
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(
        cel_of(&app),
        r#"(type == "sys_req" || asil == "D" || !(links_to("verifies")))"#
    );
    for w in [160, 70] {
        let s = screen(&app, w, 40);
        assert!(s.contains("v into the group"), "{w}: {s}");
        for l in s.lines() {
            assert!(l.chars().count() <= w as usize, "{w}: {l}");
        }
    }
    press(&mut app, KeyCode::Char('<'));
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(cel_of(&app), want);
    // v on a group three levels high, above a group: too deep, said so.
    let mut deep = popup(&app);
    let q = r#"(asil == "A" || (asil == "B" && (asil == "C" || asil == "D"))) && (type == "sys_req" || type == "sw_req")"#;
    deep.b = tyr_core::query_builder::from_cel(&deep.catalog, q).unwrap();
    deep.row = 1;
    let _ = deep.key(
        KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE),
        super::app::picker_key,
    );
    assert_eq!(
        deep.note.as_deref(),
        Some("Groups go 4 levels deep at most")
    );
    assert_eq!(deep.cel(), q);
    // A group with rows is removed only by d twice.
    let mut b = popup(&app);
    b.row = 2;
    let k = |c| KeyEvent::new(c, KeyModifiers::NONE);
    let _ = b.key(k(KeyCode::Char('d')), super::app::picker_key);
    assert!(
        b.note.as_deref().unwrap_or_default().contains("d again"),
        "{:?}",
        b.note
    );
    let _ = b.key(k(KeyCode::Char('d')), super::app::picker_key);
    assert_eq!(b.cel(), r#"type == "sys_req""#);
    // Apply: the matches are those `tyr list` finds; opened again, the same tree.
    for _ in 0..10 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.search.text, want);
    let listed = tyr_core::api::list::list(
        &app.ws,
        &tyr_core::api::list::ListArgs {
            query: Some(want.into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(app.search.matches.len(), listed.items.len());
    press(&mut app, KeyCode::Char('b'));
    let again = popup(&app);
    assert!(!again.by_hand && again.rewrite.is_none());
    assert_eq!(again.b, built);
}

/// <tyr-item id="98f42a35-3c2e-4edf-8ce8-1aa4f2f3435e" type="unittest">
/// The builder (b) offers the model's fields and values and writes the query into the
/// search box, which then runs; opened on words it starts with a group for each, any
/// of the title, key and text holding it; a click chooses a row (with Ctrl, one more), and the
/// line between the matches and the items read moves with + and a drag. A query typed
/// but not run is run neither by adding a column nor by a rescan.
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn search_builder_and_mouse() {
    use super::app::Mode;
    use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('b'));
    assert!(matches!(app.mode, Mode::Builder(_)));
    // Field type, comparison is, value: chosen from the model's types.
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "sys_req");
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 160, 40);
    assert!(s.contains("query: type == \"sys_req\""), "{s}");
    // Apply.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.search.text, "type == \"sys_req\"");
    assert_eq!(app.search.matches.len(), 2);
    // The builder opens on the query it wrote.
    press(&mut app, KeyCode::Char('b'));
    match &app.mode {
        Mode::Builder(b) => {
            assert!(!b.by_hand);
            assert_eq!(b.condition(&[0]).unwrap().values, ["sys_req"]);
        }
        _ => panic!("no builder"),
    }
    press(&mut app, KeyCode::Esc);
    // On words, a condition on the title for each.
    let query = std::mem::replace(&mut app.search.text, "brake pedal".into());
    let forced = app.search.forced.take();
    press(&mut app, KeyCode::Char('b'));
    match &app.mode {
        Mode::Builder(b) => {
            assert!(!b.by_hand);
            // A group for each word: any of title, key and text holding it.
            assert_eq!(b.b.root.rows.len(), 2);
            assert_eq!(b.condition(&[0, 0]).unwrap().field, "title");
            assert_eq!(b.condition(&[0, 2]).unwrap().field, "text");
            assert_eq!(b.condition(&[1, 0]).unwrap().values, ["pedal"]);
        }
        _ => panic!("no builder"),
    }
    press(&mut app, KeyCode::Esc);
    app.search.text = query;
    app.search.forced = forced;
    // Clicks on the rows.
    let s = screen(&app, 160, 40);
    let row = |k: &str| {
        s.lines()
            .position(|l| l.starts_with("[ ] ") && l.contains(k))
            .unwrap() as u16
    };
    let ev = |kind, y, modifiers| MouseEvent {
        kind,
        column: 6,
        row: y,
        modifiers,
    };
    let down = MouseEventKind::Down(MouseButton::Left);
    let (y1, y2) = (row("SYS-BRK-1"), row("SYS-BRK-2"));
    app.handle_mouse(ev(down, y1, KeyModifiers::NONE));
    assert_eq!(app.search.chosen.len(), 1);
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    app.handle_mouse(ev(down, y2, KeyModifiers::CONTROL));
    assert_eq!(app.search.chosen.len(), 2);
    // + moves the line down; dragging it too.
    let before = app.search.share;
    press(&mut app, KeyCode::Char('+'));
    assert_eq!(app.search.share, before + 5);
    let s = screen(&app, 160, 40);
    let line = s.lines().position(|l| l.contains("+ − resize")).unwrap() as u16;
    app.handle_mouse(ev(down, line, KeyModifiers::NONE));
    app.handle_mouse(ev(
        MouseEventKind::Drag(MouseButton::Left),
        line + 8,
        KeyModifiers::NONE,
    ));
    app.handle_mouse(ev(
        MouseEventKind::Up(MouseButton::Left),
        line + 8,
        KeyModifiers::NONE,
    ));
    assert!(app.search.share > before + 5, "{}", app.search.share);
    // A query typed but not run: neither a column added nor a rescan runs it, and the
    // matches stay those of the search run last.
    press(&mut app, KeyCode::Char('f'));
    typed(&mut app, " &&");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.search.columns.len(), 1);
    screen(&app, 160, 40);
    let runs = app.search.history.len();
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.search.history.len(), runs);
    assert_eq!(app.search.matches.len(), 2);
    assert_eq!(app.search.chosen.len(), 2);
    screen(&app, 160, 40);
}

// Activity (SW-TUI-40): the changes since the TUI started, and the items marked ●.

/// Write `text` to `path` with a time stamp later than any before, so that the change
/// is seen also on coarse file systems.
fn write_later(path: &Path, text: &str) {
    static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    let tick = TICK.fetch_add(5, std::sync::atomic::Ordering::Relaxed);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(tick);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(later)
        .unwrap();
}

/// Replace `from` by `to` in the example's file `file`, later than before.
fn edit_later(d: &Example, file: &str, from: &str, to: &str) {
    let path = d.path().join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{from}");
    write_later(&path, &text.replacen(from, to, 1));
}

const SYS_1: &str = "7712bd70-d5e9-4d9f-92a2-e1c40e5490e6";
const SYS_2: &str = "90d90628-8b5a-426d-8caf-9f707e50f4ff";
const SYS_90: &str = "0b6d7a43-55c4-4e8a-9a3e-0f2f3c7d0a11";

fn sys_90() -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"{SYS_90}\" type=\"sys_req\" asil=\"B\" status=\"draft\">\n```\n\n\
         ### Added\n\nThe controller shall do more.\n\n\
         ```xml tyr\n<tyr-field name=\"key\">SYS-BRK-90</tyr-field>\n</tyr-item>\n```\n"
    )
}

/// <tyr-item id="6e4b822e-c252-4e02-9ca6-bb25048bbb6a" type="unittest">
/// A change on disk is said in the status line by key with `A`, marks its added and
/// changed items ● in the tree and the link lists and counts them in the header; the
/// focused item keeps its mark through a rescan until a key moves the focus to it
/// again; a change made here (the editor's, a write through the actions menu) is the
/// user's own and marks nothing; a removed item loses its mark.
/// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn activity_marks_changes_on_disk() {
    let (d, mut app) = example();
    assert!(!screen(&app, 160, 40).contains('●'));
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake on pedal press",
        "### Brake when the pedal is pressed",
    );
    write_later(&d.path().join("notes/extra.md"), &sys_90());
    assert!(app.files_changed());
    assert_eq!(
        app.status,
        "A change on disk: added SYS-BRK-90; changed SYS-BRK-1 — A activity"
    );
    assert!(app.activity.is_fresh(SYS_1) && app.activity.is_fresh(SYS_90));
    let s = screen(&app, 160, 40);
    assert!(s.lines().next().unwrap().contains("● 2"), "{s}");
    // SYS-BRK-1 in the tree and from its downstream item's upstream list.
    assert!(
        s.lines()
            .any(|l| l.contains("SYS-BRK-1") && l.contains('●')),
        "{s}"
    );
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    // A rescan keeps the focus: no look, the mark stays.
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake when the pedal is pressed",
        "### Brake when the pedal is pushed",
    );
    assert!(app.files_changed());
    assert!(app.activity.is_fresh(SYS_1));
    // Walking down and back looks at it.
    app.handle_key(key(KeyCode::Right));
    assert_ne!(focused_key(&app), "SYS-BRK-1");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(focused_key(&app), "SYS-BRK-1");
    assert!(!app.activity.is_fresh(SYS_1) && app.activity.is_fresh(SYS_90));
    assert!(
        screen(&app, 160, 40)
            .lines()
            .next()
            .unwrap()
            .contains("● 1")
    );
    // A change made here (your editor, then a rescan): yours, marking nothing.
    let rows = app.activity.feed.rows.len();
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake light",
        "### Brake lamp",
    );
    app.reload().unwrap();
    assert_eq!(app.activity.feed.rows.len(), rows + 1);
    let mine = &app.activity.feed.rows[0];
    assert_eq!(
        (mine.by, mine.seen, mine.changed.clone()),
        (
            tyr_core::api::activity::By::You,
            true,
            vec!["SYS-BRK-2".to_string()]
        )
    );
    assert!(!app.activity.is_fresh(SYS_2));
    // A write through the actions menu (space s): yours, marking nothing.
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    typed(&mut app, "status");
    app.handle_key(key(KeyCode::Enter));
    typed(&mut app, "draft");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.status.contains("→ draft"), "{}", app.status);
    let mine = &app.activity.feed.rows[0];
    assert_eq!(
        (mine.by, mine.seen, mine.changed.clone()),
        (
            tyr_core::api::activity::By::You,
            true,
            vec!["SYS-BRK-1".to_string()]
        )
    );
    assert!(!app.activity.is_fresh(SYS_1));
    // A removed item loses its mark; the model, changed with it, is told first.
    std::fs::remove_file(d.path().join("notes/extra.md")).unwrap();
    edit_later(
        &d,
        "tyr-model.yaml",
        "values: [draft,",
        "values: [idea, draft,",
    );
    assert!(app.files_changed());
    assert_eq!(
        app.status,
        "A change on disk: changed tyr-model.yaml; removed SYS-BRK-90 — A activity"
    );
    assert_eq!(app.activity.marked(), 0);
    assert!(!screen(&app, 160, 40).lines().next().unwrap().contains('●'));
}

/// <tyr-item id="38b42486-fda1-4e55-b459-2eb4ec3bdaa1" type="unittest">
/// With `--mcp`, the items the server says an agent wrote are the agent's at the next
/// rescan and the rest are on disk: two changes, each said and listed; a change the
/// server reports without saying what (a reconnection) is on disk; the agent's write
/// read by the rescan after the user's own stays the agent's, and one told after it
/// was read already does not make a later change on disk the agent's.
/// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
/// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
/// </tyr-item>
#[test]
fn activity_names_the_agent_with_mcp() {
    use tyr_core::api::activity::By;
    let (d, mut app) = example();
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake on pedal press",
        "### Brake when the pedal is pressed",
    );
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake light",
        "### Brake lamp",
    );
    app.incoming(Incoming::Changed(Some(activity::Change {
        source: tyr_core::api::wire::Source::Mcp,
        actor: "the agent (MCP)".into(),
        ids: vec![SYS_2.into()],
        files: vec!["requirements/system/brake.md".into()],
    })));
    assert_eq!(
        app.status,
        "An agent (MCP): changed SYS-BRK-2 · A change on disk: changed SYS-BRK-1 — A activity"
    );
    let rows: Vec<(By, Vec<String>, bool)> = (app.activity.feed.rows.iter())
        .map(|a| (a.by, a.changed.clone(), a.seen))
        .collect();
    assert_eq!(
        rows,
        [
            (By::Disk, vec!["SYS-BRK-1".to_string()], false),
            (By::Agent, vec!["SYS-BRK-2".to_string()], false),
        ]
    );
    assert_eq!(app.activity.feed.rows[1].actor, "the agent (MCP)");
    assert_eq!(app.activity.new_count(), 2);
    // Told after a reconnection: on disk.
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake lamp",
        "### Brake light",
    );
    app.incoming(Incoming::Changed(None));
    assert_eq!(app.activity.feed.rows[0].by, By::Disk);
    assert!(
        app.status
            .starts_with("A change on disk: changed SYS-BRK-2")
    );
    let agent = |app: &mut App| {
        app.activity.expect(&activity::Change {
            source: tyr_core::api::wire::Source::Mcp,
            actor: "the agent (MCP)".into(),
            ids: vec![SYS_2.into()],
            files: Vec::new(),
        })
    };
    // The agent's write read by the rescan after your own: still the agent's.
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake light",
        "### Brake lamp",
    );
    agent(&mut app);
    app.reload().unwrap();
    assert_eq!(app.activity.feed.rows[0].by, By::Agent);
    // Told after its write was read already: a later change on disk is not the agent's.
    agent(&mut app);
    assert!(!app.files_changed());
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake lamp",
        "### Brake light",
    );
    assert!(app.files_changed());
    assert_eq!(app.activity.feed.rows[0].by, By::Disk);
}

/// <tyr-item id="b7d9b56b-9e93-49b1-8e39-a814863b952a" type="unittest">
/// A change in a project used here that made the check worse is not put down to a project that
/// only the other one lists and that changed at the same time.
/// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_is_not_put_down_to_an_unlisted_project() {
    let (d, mut app) = example();
    let customer = "../brake-customer-reqs/requirements/customer.md";
    let far = d.path().parent().unwrap().join("far");
    std::fs::create_dir_all(&far).unwrap();
    std::fs::write(
        far.join("tyr-model.yaml"),
        "id: x/far\nitems:\n  - name: r\n",
    )
    .unwrap();
    std::fs::write(far.join("a.md"), "A.\n").unwrap();
    let model = "../brake-customer-reqs/tyr-model.yaml";
    let text = std::fs::read_to_string(d.path().join(model)).unwrap()
        + "\nexternals:\n  - {id: x/far, path: ../far}\n";
    std::fs::write(d.path().join(model), text).unwrap();
    app.reload().unwrap();
    assert!(
        app.ws
            .snapshot()
            .external("x/far")
            .unwrap()
            .loaded()
            .is_some()
    );
    edit_later(
        &d,
        "../far/a.md",
        "A.",
        "<tyr-item id=\"\" type=\"r\">\nB\n</tyr-item>",
    );
    edit_later(&d, customer, "150 ms", "120 ms");
    assert!(app.files_changed());
    let said = "A change in Brake system, customer requirements: check finds 1 more warning";
    assert_eq!(app.status, said);
}

/// <tyr-item id="849bf326-9220-41f1-a384-7c10f09eeaf8" type="unittest">
/// A change in a project this one uses makes no row in the activity and marks nothing; that it
/// made the check worse is said in the status line with the project's name, and a change
/// there that the check does not mind only as a rescan. A change of its own prose or model
/// that makes the check worse is not put down to another project.
/// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_in_a_project_used_here_is_no_activity() {
    let (d, mut app) = example();
    let customer = "../brake-customer-reqs/requirements/customer.md";
    edit_later(&d, customer, "150 ms", "120 ms");
    assert!(app.files_changed());
    assert!(
        app.status.starts_with("A change in ")
            && app.status.contains(": check finds 1 more warning"),
        "{}",
        app.status
    );
    assert!(app.activity.feed.rows.is_empty() && app.activity.marked() == 0);
    // Back as it was: better, not worse.
    edit_later(&d, customer, "120 ms", "150 ms");
    assert!(app.files_changed());
    assert_eq!(app.status, "files changed on disk: rescanned");
    assert!(app.activity.feed.rows.is_empty());
    // A reference to nothing in its own prose, also with a change there.
    let before = app.check.found();
    let file = d.path().join("requirements/overview.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let broken = "\n<tyr-ref target=\"0a1b2c3d-0000-4000-8000-000000000001\">X</tyr-ref>\n";
    write_later(&file, &format!("{text}{broken}"));
    assert!(app.files_changed());
    assert!(app.check.found().more_than(&before).is_some());
    assert_eq!(app.status, "files changed on disk: rescanned");
    edit_later(&d, customer, "150 ms", "120 ms");
    write_later(&file, &format!("{text}{broken}{broken}"));
    assert!(app.files_changed());
    assert_eq!(app.status, "files changed on disk: rescanned");
}

/// A field edit of SW-BRK-2's status, made as the editor's would be.
fn status_edit(app: &App) -> app::FieldEdit {
    let i = app.ws.resolve("SW-BRK-2").unwrap();
    app::FieldEdit {
        item: "SW-BRK-2".into(),
        name: "SW-BRK-2".into(),
        hash: app.ws.item(i).hash(),
        field: "status".into(),
        markdown: false,
        value: String::new(),
    }
}

/// Run `write` while another writer waits for the write lock to change `from` to `to`
/// in `file`: it asks for the lock as the write reads back what it wrote, and changes
/// the file as soon as it has the lock. Who its change is then said to be by.
fn other_writer(
    d: &Example,
    app: &mut App,
    file: &str,
    (from, to): (&str, &str),
    write: impl FnOnce(&mut App),
) -> tyr_core::api::activity::By {
    let root = d.path().to_path_buf();
    let path = root.join(file);
    let change = {
        let (path, from, to) = (path.clone(), from.to_string(), to.to_string());
        move || {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(&from), "{from}");
            write_later(&path, &text.replacen(&from, &to, 1));
        }
    };
    let waits = std::rc::Rc::new(std::cell::Cell::new(false));
    let (w, now) = (waits.clone(), change.clone());
    app::BEFORE_READ_BACK.set(Some(Box::new(move || {
        let limit = std::time::Duration::from_millis(50);
        match tyr_core::lock::WriteLock::wait(&root, limit, &|_| {}) {
            // The lock is free: the other writes before the write is read back.
            Ok(_lock) => now(),
            Err(_) => w.set(true),
        }
    })));
    write(app);
    app::BEFORE_READ_BACK.set(None);
    assert!(
        waits.get(),
        "the lock was let go before the write was read back"
    );
    change();
    assert!(app.files_changed(), "the other's change was read as yours");
    app.activity.feed.rows[0].by
}

/// <tyr-item id="52fe2aa9-9674-45bd-a257-3cc566066820" type="unittest">
/// A write of the terminal UI reads back what it wrote before it lets the write lock
/// go: another writer gets the lock only after, and its change to the file written is
/// on disk, not yours, for a field edited in the editor, a field set from the actions
/// menu and a link reviewed with R.
/// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_reads_back_before_letting_the_lock_go() {
    use tyr_core::api::activity::By;
    let (d, mut app) = example();
    // SYS-BRK-1 changed: SW-BRK-1's link and the latency test's to review.
    edit_later(
        &d,
        "requirements/system/brake.md",
        "when the driver presses",
        "once the driver presses",
    );
    app.reload().unwrap();
    let sw = "requirements/software/brake-sw.md";
    let e = status_edit(&app);
    let by = other_writer(
        &d,
        &mut app,
        sw,
        (
            "### Pedal to actuator latency",
            "### Pedal to actuator delay",
        ),
        |app| assert!(app.write_field(&e, "review", None).contains("→ review")),
    );
    assert_eq!(by, By::Disk);
    let rows = &app.activity.feed.rows;
    assert_eq!(rows[0].changed, ["SW-BRK-1"]);
    assert_eq!(
        (rows[1].by, rows[1].changed.clone()),
        (By::You, vec!["SW-BRK-2".into()])
    );
    // A field set from the actions menu (the wizard).
    app.focus_key_for_test("SW-BRK-2");
    let by = other_writer(
        &d,
        &mut app,
        sw,
        ("### Pedal to actuator delay", "### Pedal to actuator lag"),
        |app| {
            app.handle_key(key(KeyCode::Char(' ')));
            app.handle_key(key(KeyCode::Char('s')));
            typed(app, "status");
            app.handle_key(key(KeyCode::Enter));
            typed(app, "draft");
            app.handle_key(key(KeyCode::Enter));
            assert!(app.status.contains("→ draft"), "{}", app.status);
        },
    );
    assert_eq!(by, By::Disk);
    assert_eq!(app.activity.feed.rows[1].by, By::You);
    // R in Review: SW-BRK-1's link, written in the same file.
    press(&mut app, KeyCode::Char('5'));
    let by = other_writer(
        &d,
        &mut app,
        sw,
        ("### Brake light output", "### Brake lamp output"),
        |app| {
            press(app, KeyCode::Char('R'));
            assert!(app.status.starts_with("reviewed "), "{}", app.status);
        },
    );
    assert_eq!(by, By::Disk);
    assert_eq!(app.activity.feed.rows[1].by, By::You);
}

/// <tyr-item id="43aa2eb4-fd06-45c8-b1df-f744175fd2a9" type="unittest">
/// The changes made outside that a write finds as it takes the write lock stay in the
/// status line after the write's own message: for a field edited in the editor, a
/// field set from the actions menu, and a link R did not mark, as its target is what
/// changed; a refused editor's write says where its text is kept before the notice.
/// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_keeps_the_outside_changes_in_the_status_line() {
    let (d, mut app) = example();
    let outside = |from: &str, to: &str| {
        edit_later(&d, "requirements/system/brake.md", from, to);
    };
    let notice = " · A change on disk: changed SYS-BRK-1 — A activity";
    // The editor's.
    outside("when the driver presses", "once the driver presses");
    let said = app.write_field(&status_edit(&app), "review", None);
    assert!(
        said.starts_with("SW-BRK-2 status: draft → review"),
        "{said}"
    );
    assert!(said.ends_with(notice), "{said}");
    // The actions menu's.
    outside("once the driver presses", "as the driver presses");
    app.focus_key_for_test("SW-BRK-2");
    app.handle_key(key(KeyCode::Char(' ')));
    app.handle_key(key(KeyCode::Char('s')));
    typed(&mut app, "status");
    app.handle_key(key(KeyCode::Enter));
    typed(&mut app, "draft");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.status.contains("→ draft"), "{}", app.status);
    assert!(app.status.ends_with(notice), "{}", app.status);
    // R in Review.
    press(&mut app, KeyCode::Char('5'));
    outside("as the driver presses", "when the driver presses at once");
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.status,
        format!("SYS-BRK-1 changed while you read it: look again, then R{notice}")
    );
    press(&mut app, KeyCode::Esc);
    // The editor's, refused: where the text is kept comes before the notice.
    outside(
        "when the driver presses at once",
        "when the pedal is pressed",
    );
    let stale = app::FieldEdit {
        hash: "sha256:0".into(),
        ..status_edit(&app)
    };
    let said = app.write_field(&stale, "approved", Some(Path::new("kept.txt")));
    assert!(said.starts_with("error: "), "{said}");
    assert!(
        said.ends_with(&format!("; your text is kept in kept.txt{notice}")),
        "{said}"
    );
}

/// <tyr-item id="1728dc34-660b-4071-b78e-035e14b50f38" type="unittest">
/// `A` lists the changes newest first from every perspective, titled with how many are
/// new, a new one bold with ●, its age and who; the footer offers `A` while one is new;
/// a change coming while the list is open is listed at once; Enter opens a change,
/// focusing its first item, and it is no longer new; `s` marks all seen; Delete empties
/// the list and says how many items stay marked; Esc closes. At 70 columns the keys
/// stay whole and a long summary ends in `…`.
/// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
/// </tyr-item>
#[test]
fn activity_lists_the_changes_under_a() {
    use super::app::Perspective as P;
    let (d, mut app) = example();
    app.handle_key(key(KeyCode::Char('A')));
    assert!(matches!(app.mode, Mode::Activity(_)));
    let s = screen(&app, 160, 40);
    assert!(s.contains(" Activity "), "{s}");
    assert!(s.contains("Nothing yet"), "{s}");
    assert!(s.contains("tyr tui --mcp"), "{s}");
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(!footer(&app, 160, 40).contains("activity"));

    write_later(&d.path().join("notes/extra.md"), &sys_90());
    assert!(app.files_changed());
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake on pedal press",
        "### Brake when the pedal is pressed",
    );
    app.status.clear();
    assert!(footer(&app, 160, 40).contains("A activity"));
    for p in [P::Browse, P::Document, P::Check, P::Review] {
        app.set_perspective(p);
        app.handle_key(key(KeyCode::Char('A')));
        assert!(matches!(app.mode, Mode::Activity(_)), "{p:?}");
        app.handle_key(key(KeyCode::Char('A')));
        assert!(matches!(app.mode, Mode::Browse), "{p:?}");
    }
    app.set_perspective(P::Browse);
    app.handle_key(key(KeyCode::Char('A')));
    // A change while the list is open: listed at once.
    assert!(app.files_changed());
    assert!(matches!(app.mode, Mode::Activity(_)));
    let s = screen(&app, 160, 40);
    assert!(s.contains(" Activity · 2 new "), "{s}");
    let rows: Vec<&str> = s.lines().filter(|l| l.contains(" disk ")).collect();
    assert_eq!(rows.len(), 2, "{s}");
    assert!(
        rows[0].contains("● ") && rows[0].contains("changed SYS-BRK-1"),
        "{s}"
    );
    assert!(rows[1].contains("added SYS-BRK-90"), "{s}");
    assert!(rows[0].contains("now"), "{s}");
    assert!(
        s.contains("the last 100 changes since tyr tui started"),
        "{s}"
    );
    // Of more than three, how many.
    app.activity.feed.rows[0].changed = (1..30).map(|n| format!("SW-BRK-{n}")).collect();
    assert!(screen(&app, 70, 30).contains("changed 29 items"));
    // 70 columns: the keys whole, the summary cut.
    app.activity.feed.rows[0].changed = (1..4).map(|n| format!("SW-BRK-{n}{n:030}")).collect();
    let s = screen(&app, 70, 30);
    assert!(s.contains("enter open · s seen · del clear · esc"), "{s}");
    assert!(
        s.lines()
            .any(|l| l.contains("changed SW-BRK-1") && l.contains('…')),
        "{s}"
    );
    // The second row opened: its item focused, and no longer new.
    app.handle_key(key(KeyCode::Char('j')));
    app.handle_key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(focused_key(&app), "SYS-BRK-90");
    assert_eq!(app.activity.new_count(), 1);
    assert!(!app.activity.is_fresh(SYS_90));
    app.handle_key(key(KeyCode::Char('A')));
    assert!(screen(&app, 160, 40).contains(" Activity · 1 new "));
    app.handle_key(key(KeyCode::Char('s')));
    assert_eq!(app.activity.new_count(), 0);
    assert_eq!(app.activity.marked(), 0);
    assert!(screen(&app, 160, 40).contains(" Activity ─"));
    // Delete: empty, the marks kept.
    edit_later(
        &d,
        "requirements/system/brake.md",
        "### Brake light",
        "### Brake lamp",
    );
    assert!(app.files_changed());
    app.handle_key(key(KeyCode::Delete));
    assert_eq!(app.status, "Cleared. 1 item is still marked ●");
    assert!(app.activity.feed.rows.is_empty() && app.activity.is_fresh(SYS_2));
    assert!(screen(&app, 160, 40).contains("New changes show here."));
    app.handle_key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Browse));
}

/// <tyr-item id="1c9d2881-4cbc-4f29-9a89-e721f9718aa8" type="unittest">
/// `8` opens the Model: the trace of the types upstream first with the links into each,
/// the coverage rules as `tyr coverage`'s sentences with their counts, each type with
/// its items, links and fields in columns and whether they stand at test functions, then the link types; the outline lists the
/// sections and Enter there shows one; `v` shows tyr-model.yaml as written and back.
/// <tyr-link type="verifies" target="94f43e06-09e3-4bf1-9748-c09884dd5e09"></tyr-link>
/// </tyr-item>
#[test]
fn model_perspective_lists_trace_rules_and_types() {
    let (d, mut app) = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let marked = text.replacen(
        "  - name: test\n",
        "  - name: test\n    test_function: true\n",
        1,
    );
    assert_ne!(marked, text);
    std::fs::write(&model, marked).unwrap();
    app.reload().unwrap();
    app.handle_key(key(KeyCode::Char('8')));
    assert_eq!(app.perspective, app::Perspective::Model);
    let s = screen(&app, 160, 60);
    let said = "test_function: in source code each stands at a test function";
    assert_eq!(s.matches(said).count(), 1, "{s}");
    assert!(s.contains(" 8 Model "), "{s}");
    for want in [
        "Trace (upstream first)",
        "│   tyr/brake-customer-reqs:customer_req ",
        "└ satisfies ← sys_req   required · reviewed",
        "└ verifies ← test   required · reviewed",
        "note   not traced",
        "Every sw_req needs a refines link to sys_req",
        "required  2/2 ██████████",
        "sw_req  2 items  markdown · under requirements/software/**",
        "links refines → sys_req (required, reviewed) · verifies ← test (required, reviewed)",
        "Status    draft · review · approved   not in review fingerprints",
        "Latency ms latency_ms  float 0..",
        "Link types",
        "relates    any → any",
        "Reviewed: satisfies, refines, verifies.",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }
    // The same sentences and counts as `tyr coverage`.
    let cli = tyr_core::api::coverage::run(&app.ws, &Default::default()).unwrap();
    for r in &cli.rules {
        assert!(s.contains(&r.sentence), "{}\n{s}", r.sentence);
    }
    // The outline: its sections; Enter on one shows it, the keys back on the text.
    assert!(s.contains("│ Coverage rules"), "{s}");
    app.handle_key(key(KeyCode::Tab));
    assert!(app.model.in_outline);
    for _ in 0..7 {
        app.handle_key(key(KeyCode::Char('j')));
    }
    app.handle_key(key(KeyCode::Enter));
    assert!(!app.model.in_outline);
    let s = screen(&app, 160, 20);
    assert!(s.lines().nth(2).unwrap().contains("Link types"), "{s}");
    // The file as written, at that section, and back.
    app.handle_key(key(KeyCode::Char('v')));
    let s = screen(&app, 160, 30);
    assert!(s.contains("tyr-model.yaml as written · read-only"), "{s}");
    assert!(s.contains("  60   - name: satisfies"), "{s}");
    app.handle_key(key(KeyCode::Char('v')));
    assert!(screen(&app, 160, 30).contains("Model · tyr-model.yaml"));
    // Help names the Model first.
    app.handle_key(key(KeyCode::Char('?')));
    assert!(screen(&app, 160, 60).contains("Model (8)"));
}

/// <tyr-item id="4999c0a7-d46e-46dd-a64a-4a18d5773d03" type="unittest">
/// `v` in the Model opens tyr-model.yaml at the line of the rule or type under the cursor,
/// each of two rules of one name at its own, marked and still so when lines come above it; before
/// anything was chosen at its first line.
/// <tyr-link type="verifies" target="94f43e06-09e3-4bf1-9748-c09884dd5e09"></tyr-link>
/// <tyr-link type="verifies" target="c76a0155-1b82-404f-afb6-ec2ebfb01eea"></tyr-link>
/// </tyr-item>
#[test]
fn model_source_opens_at_the_entry() {
    let (d, mut app) = example();
    let file = d.path().join("tyr-model.yaml");
    let second = "  - {name: verifies, from: note, to: note, direction: up, require_incoming: warn, review: true}\n";
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.replacen(
        "  - name: relates\n",
        &format!("{second}  - name: relates\n"),
        1,
    );
    std::fs::write(&file, &text).unwrap();
    app.reload().unwrap();
    app.handle_key(key(KeyCode::Char('8')));
    app.handle_key(key(KeyCode::Char('v')));
    let s = screen(&app, 160, 12);
    assert!(s.contains("   1 # Example tyr model"), "{s}");
    assert!(app.model.place.is_none());
    app.handle_key(key(KeyCode::Char('v')));

    let data = app.model_data();
    let mut ours = 0;
    for stop in data.stops.iter().skip(1) {
        app.handle_key(key(KeyCode::Char('j')));
        app.handle_key(key(KeyCode::Char('v')));
        let line = data.line_of(app.model.place.as_ref().unwrap()).unwrap();
        let written = text.lines().nth(line - 1).unwrap();
        match stop {
            model::Stop::Type(t, _) => assert_eq!(written, format!("  - name: {t}")),
            model::Stop::Rule { sentence, .. } if sentence.starts_with("Every note ") => {
                assert_eq!(format!("{written}\n"), second);
                ours += 1;
            }
            model::Stop::Rule { sentence, .. } => {
                let name = written.strip_prefix("  - name: ").unwrap();
                assert!(sentence.contains(&format!(" {name} link")), "{sentence}");
            }
        }
        let s = screen(&app, 160, 12);
        assert!(s.contains(&format!("{line:>4} {written}")), "{s}");
        assert!(
            app.status.contains(&format!("line {line} ")),
            "{}",
            app.status
        );
        app.handle_key(key(KeyCode::Char('v')));
        assert!(app.model.place.is_none() && !app.model.source);
    }
    assert_eq!(ours, 1);

    // From a type, over to the coverage rules in the outline: the first rule, `satisfies`.
    app.handle_key(key(KeyCode::Tab));
    let rules = data
        .sections
        .iter()
        .position(|s| s.label == "Coverage rules");
    while Some(app.model.outline_sel) != rules {
        app.handle_key(key(KeyCode::Char('k')));
    }
    app.handle_key(key(KeyCode::Char('v')));
    let line = data.line_of(app.model.place.as_ref().unwrap()).unwrap();
    assert_eq!(text.lines().nth(line - 1), Some("  - name: satisfies"));
    app.handle_key(key(KeyCode::Char('v')));

    // The mark follows its entry.
    app.handle_key(key(KeyCode::Char('v')));
    let line = |app: &App| app.model_data().line_of(app.model.place.as_ref().unwrap());
    let before = line(&app).unwrap();
    std::fs::write(&file, format!("# One.\n# Two.\n{text}")).unwrap();
    app.reload().unwrap();
    assert_eq!(line(&app), Some(before + 2));
}

/// <tyr-item id="b4ee884e-b41b-4c79-ae3a-1575e1780868" type="unittest">
/// In the Model, ↑ ↓ move from rule to type; Enter on a rule with items not linked opens
/// Search with the query for them, and Esc comes back; on a rule every item meets, it
/// says so; on a type it opens Search with the type's items.
/// <tyr-link type="verifies" target="94f43e06-09e3-4bf1-9748-c09884dd5e09"></tyr-link>
/// </tyr-item>
#[test]
fn model_rule_opens_search_with_uncovered() {
    let (_d, mut app) = broken();
    app.handle_key(key(KeyCode::Char('8')));
    let s = screen(&app, 160, 40);
    assert!(s.contains("3/4 ███████░░░ 1 not linked"), "{s}");
    // The first rule: every item has its link.
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.perspective, app::Perspective::Model);
    assert!(
        app.status.contains("every item has its link"),
        "{}",
        app.status
    );
    app.handle_key(key(KeyCode::Char('j')));
    app.handle_key(key(KeyCode::Char('j')));
    let s = screen(&app, 160, 40);
    assert!(
        s.lines()
            .any(|l| l.contains("›  Every sw_req and every sys_req needs a verifies link")),
        "{s}"
    );
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.perspective, app::Perspective::Search);
    assert_eq!(
        app.search.text,
        "(type == \"sw_req\" || type == \"sys_req\") && !linked_from(\"verifies\")"
    );
    assert_eq!(focused_key(&app), "SW-BRK-2");
    assert!(
        app.status.starts_with("1 item without the link"),
        "{}",
        app.status
    );
    app.handle_key(key(KeyCode::Esc));
    assert_eq!(app.perspective, app::Perspective::Model);
    // A type: its items.
    app.handle_key(key(KeyCode::Char('j')));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.perspective, app::Perspective::Search);
    assert_eq!(app.search.text, "type == \"sys_req\"");
    assert_eq!(app.search.matches.len(), 2);
}

/// <tyr-item id="c1faa356-8bc5-4450-82c7-89e2dfc05c62" type="unittest">
/// Enter on a rule that nothing could be missing from says the words of its row, not that every
/// item has its link: `none written yet` of one without items, `no item needs it` of one that
/// excepts all it has, `none in scope` where the paths given hold none.
/// <tyr-link type="verifies" target="94f43e06-09e3-4bf1-9748-c09884dd5e09"></tyr-link>
/// </tyr-item>
#[test]
fn a_rule_without_items_says_so() {
    let d = tempfile::tempdir().unwrap();
    let rule = |name: &str, to: &str, needs: &str| {
        format!("  - {{name: {name}, from: test, to: {to}, require_incoming: {needs}}}\n")
    };
    let model = [
        "items:\n  - name: req\n  - name: old\n  - name: test\nlinks:\n",
        &rule("verifies", "req", "true"),
        &rule(
            "checks",
            "old",
            "{except: [{items: 'true', reason: Kept as it was.}]}",
        ),
    ];
    std::fs::write(d.path().join("tyr-model.yaml"), model.concat()).unwrap();
    let old = "<tyr-item id=\"99999999-9999-4999-8999-999999999999\" type=\"old\">\n\n# Old\n\n</tyr-item>\n";
    std::fs::write(d.path().join("a.md"), old).unwrap();
    std::fs::create_dir(d.path().join("empty")).unwrap();
    let said = |app: &mut App| -> Vec<String> {
        press(app, KeyCode::Char('8'));
        let mut out = Vec::new();
        for _ in 0..2 {
            let row = screen(app, 160, 30);
            press(app, KeyCode::Enter);
            let words = app.status.strip_suffix(": nothing to search").unwrap();
            assert!(row.contains(words), "{words}\n{row}");
            out.push(words.to_string());
            press(app, KeyCode::Char('j'));
        }
        out
    };
    let ws = || Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws(), None).unwrap();
    assert_eq!(said(&mut app), ["none written yet", "no item needs it"]);
    let mut app = App::new(ws(), None).unwrap();
    app.scope_paths = vec!["empty".into()];
    assert_eq!(said(&mut app)[0], "none in scope");
}

/// <tyr-item id="cafc04d9-8fe5-4325-be23-a987823c0252" type="unittest">
/// At 70 columns the Model hides its outline, keeps every tab's number, wraps a sentence
/// with its count under it and a field's marks under its value, and its footer ends in
/// `? help`; `t` shows the outline.
/// <tyr-link type="verifies" target="94f43e06-09e3-4bf1-9748-c09884dd5e09"></tyr-link>
/// </tyr-item>
#[test]
fn model_at_70_columns() {
    let (_d, mut app) = example();
    app.handle_key(key(KeyCode::Char('8')));
    let s = screen(&app, 70, 50);
    let head = s.lines().next().unwrap();
    assert!(head.contains(" 8 Model "), "{s}");
    assert!(!s.contains("Outline"), "{s}");
    assert!(s.lines().last().unwrap().ends_with("? help"), "{s}");
    assert!(s.contains("      required  3/3 █████ "), "{s}");
    assert!(
        s.contains("    Standard  url (title <https://…>, [title](https://…) or"),
        "{s}"
    );
    assert!(s.lines().all(|l| l.chars().count() <= 70), "{s}");
    app.handle_key(key(KeyCode::Char('t')));
    assert!(screen(&app, 70, 50).contains("Outline"));
}

/// <tyr-item id="6d1f4b8a-2e9c-4a73-b0d5-9c3e7a1f5b26" type="unittest">
/// The Model's external projects say what the model takes from each, as `tyr model`
/// does: a field type, an event source with the field type it uses, an event type.
/// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
/// </tyr-item>
#[test]
fn model_says_what_is_taken() {
    let tmp = tempfile::tempdir().unwrap();
    let (p, a) = (tmp.path().join("p"), tmp.path().join("a"));
    for d in [&p, &a] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "id: t/p
",
            "field_types:
",
            "  - {name: verdict, type: enum, values: [passed, failed]}
",
            "  - {name: feature, type: enum, values: [rain]}
",
            "items:
",
            "  - name: test
",
            "event_sources:
",
            "  - {name: rig, fields: [{name: features, type: feature, multiple: true}]}
",
            "events:
",
            "  - {name: run, targets: [test], fields: [{name: status, type: verdict}]}
",
        ),
    )
    .unwrap();
    std::fs::write(
        a.join("tyr-model.yaml"),
        concat!(
            "id: t/a
",
            "externals:
",
            "  - id: t/p
",
            "    path: ../p
",
            "    uses: {field_types: [verdict], event_sources: [rig], events: [run]}
",
            "items:
",
            "  - name: req
",
        ),
    )
    .unwrap();
    let ws = Workspace::open(&a, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.handle_key(key(KeyCode::Char('8')));
    let s = screen(&app, 200, 60);
    let want = app.ws.project().model.takes_words("t/p");
    assert_eq!(
        want,
        "field types feature, verdict; event sources rig; event types run"
    );
    assert!(s.contains(&format!("takes {want}")), "{s}");
}

/// <tyr-item id="60dffe62-9895-4226-8e2a-546a2f6593b7" type="unittest">
/// The Model shows the model's event types and sources in sections of their own, also in the
/// outline, each in the lines of `tyr model`, with the types a result counts for; the trace
/// says of a type which events judge it, and of nothing whether it passed; another project's
/// judged type stands in its event type's line; without events there is none of it.
/// <tyr-link type="verifies" target="1e87b40a-60f2-4a1a-9483-8471748af07c"></tyr-link>
/// </tyr-item>
#[test]
fn model_shows_events() {
    let (_d, mut app) = example();
    app.handle_key(key(KeyCode::Char('8')));
    let s = screen(&app, 160, 110);
    for want in [
        "  └ judged by Test results",
        "testrun (Test results): targets test  from ci-run",
        "outcome by status: pass passed; fail failed, error; through verifies",
        "counts for sw_req",
        "ci-run  default event testrun  commit in commit",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }
    // In the outline, at the screen's left edge.
    for section in ["│ Event types ", "│ Event sources "] {
        assert!(s.lines().any(|l| l.starts_with(section)), "{section}\n{s}");
    }
    let said = app.ws.project().model.describe();
    for line in ["testrun (Test results): targets", "outcome by status: pass"] {
        assert!(said.contains(line), "{line}\n{said}");
    }
    let at = |s: &str, w: &str| s.find(w).unwrap_or_else(|| panic!("{w}\n{s}"));
    assert!(at(&s, "relates    any → any") < at(&s, "testrun (Test results)"));

    // Another project's type, judged with that project's event type.
    let tmp = tempfile::tempdir().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["wiper-vehicle", "wiper-platform"] {
        copy_dir(&examples.join(name), &tmp.path().join(name));
    }
    let open = |dir: &Path| {
        let ws = Workspace::open(dir, tyr_core::api::Access::ReadWrite).unwrap();
        let mut app = App::new(ws, None).unwrap();
        app.handle_key(key(KeyCode::Char('8')));
        screen(&app, 200, 110)
    };
    let s = open(&tmp.path().join("wiper-vehicle"));
    for want in [
        "testrun (Test results): targets tyr/wiper-platform:test",
        "counts through tyr/wiper-platform:verifies",
        "  └ judged by Test results",
        "taken from tyr/wiper-platform",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }

    let none = tmp.path().join("none");
    std::fs::create_dir_all(&none).unwrap();
    std::fs::write(none.join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let s = open(&none);
    assert!(s.contains("Item types"), "{s}");
    assert!(!s.contains("Event") && !s.contains("judged"), "{s}");
}

/// <tyr-item id="97f55374-b3e4-4612-bc6d-8d385751b7fe" type="unittest">
/// The Model perspective says which project an item type and a link rule are taken from,
/// marks the field added here and the key whose type is given here, says which values mean
/// that an item is decided, and names what was left out of a taken link type.
/// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
/// <tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"></tyr-link>
/// </tyr-item>
#[test]
fn model_shows_taken_types() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path().canonicalize().unwrap();
    let write = |dir: &str, text: &str| {
        std::fs::create_dir_all(top.join(dir)).unwrap();
        std::fs::write(top.join(dir).join("tyr-model.yaml"), text).unwrap();
    };
    write(
        "p",
        concat!(
            "id: t/p\nitems:\n  - name: req\n",
            "    fields: [{name: key, type: string, unique: true}]\n",
            "  - name: test\n  - name: rig\n",
            "links:\n  - {name: verifies, from: [test, rig], to: req}\n",
        ),
    );
    write(
        "a",
        concat!(
            "id: t/a\nexternals:\n",
            "  - {id: t/p, path: ../p, uses: {items: [test], links: [verifies]}}\n",
            "items:\n  - name: req\n    from: t/p\n    fields:\n",
            "      - {name: key, type: {type: pattern, regex: 'A-[0-9]+'}}\n",
            "      - {name: bus, type: string}\n",
            "      - {name: state, type: {type: enum, values: [new, ok], done: [ok]}}\n",
        ),
    );
    let ws = Workspace::open(&top.join("a"), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.handle_key(key(KeyCode::Char('8')));
    let s = screen(&app, 200, 60);
    for want in [
        "taken from t/p",
        "type set here",
        "added here",
        "done ok",
        "takes item types req, test; link types verifies",
        "left out of verifies: rig → req (it is not taken)",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }
}

/// <tyr-item id="b4e8d2a6-7c1f-4a3e-9d5b-2f8c6a1e4b97" type="unittest">
/// With text rendered, the item pane, the Document's lines after an item, Search's
/// headings and cells, the tree's status and the Model's field list show names and fixed
/// values as the model's `display:` gives them; with the text as written (`v`) the item
/// pane, the Document and Search show them as written.
/// <tyr-link type="verifies" target="9d5a24b8-bf05-4fac-8227-4e0fe647b39f"></tyr-link>
/// </tyr-item>
#[test]
fn names_and_values_in_plain_words() {
    let (d, mut app) = example();
    let p = d.path();
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let model = model
        .replacen(
            "field_types:\n",
            "display: {values: sentence, words: [ASIL]}\nfield_types:\n",
            1,
        )
        .replacen(
            "    values: [draft, review, approved]\n",
            "    values: [draft, review, approved]\n    labels: {review: In review}\n",
            1,
        )
        .replacen(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            "      - {name: latency_ms, type: {type: float, min: 0}}\n      - {name: safetyGoal, type: string}\n",
            1,
        );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let f = p.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(
        &f,
        text.replacen(
            "status=\"approved\"",
            "status=\"review\" safetyGoal=\"stop_in_time\"",
            1,
        ),
    )
    .unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    app.load();
    assert!(app.rendered);
    let s = screen(&app, 160, 40);
    for want in [
        "SW-BRK-1 · sw_req · In review",
        "ASIL: D",
        "Latency ms: 10.0",
        "Safety goal: stop_in_time",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }
    assert!(s.contains("Brake on pedal press  Approved"), "{s}");
    press(&mut app, KeyCode::Char('v'));
    let s = screen(&app, 160, 40);
    for want in [
        "SW-BRK-1 · sw_req · review",
        "asil: D",
        "latency_ms: 10.0",
        "safetyGoal: stop_in_time",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }
    press(&mut app, KeyCode::Char('2'));
    app.load();
    let s = screen(&app, 160, 40);
    assert!(s.contains("asil D · latency_ms 10.0"), "{s}");
    press(&mut app, KeyCode::Char('v'));
    let s = screen(&app, 160, 40);
    assert!(s.contains("ASIL D · Latency ms 10.0"), "{s}");
    assert!(s.contains("In review"), "{s}");
    // Search: the columns added read as the model shows them, rendered.
    press(&mut app, KeyCode::Char('3'));
    app.search.columns = vec!["status".into(), "safetyGoal".into()];
    typed(&mut app, "SW-BRK-1");
    app.load();
    let s = screen(&app, 160, 40);
    assert!(s.contains("Status") && s.contains("Safety goal"), "{s}");
    assert!(s.contains("In review"), "{s}");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('v'));
    let s = screen(&app, 160, 40);
    assert!(s.contains("safetyGoal") && !s.contains("In review"), "{s}");
    // The Model: the name shown, the written name beside it where they differ.
    press(&mut app, KeyCode::Char('8'));
    app.load();
    let lines = super::model::lay(&app.model.data(&app.ws, &[]), 120);
    let all: String = lines
        .iter()
        .flat_map(|l| {
            l.line
                .spans
                .iter()
                .map(|s| s.content.to_string())
                .chain(["\n".to_string()])
        })
        .collect();
    assert!(all.contains("Safety goal safetyGoal"), "{all}");
    assert!(all.contains("review (In review)"), "{all}");
    assert!(
        all.contains("names sentence, values sentence, words ASIL"),
        "{all}"
    );
}

/// <tyr-item id="b8aa92fb-1166-4dac-bde8-d4858101fcea" type="unittest">
/// With text rendered, Space s, a checklist, the quick filter, Search's columns and the
/// builder's pickers show names and values in plain words with the written text faint
/// beside them where it fits, typing finds either, and what is written to the file and
/// every query applied keep the written value; with the text as written (`v`) the
/// pickers show only the written text.
/// <tyr-link type="verifies" target="b8b5d5c3-de6b-4d07-9cad-c3ec46f38880"></tyr-link>
/// </tyr-item>
#[test]
fn pickers_in_plain_words() {
    use super::app::Mode;
    let (d, mut app) = example();
    let p = d.path();
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let model = model
        .replacen(
            "field_types:\n",
            "display: {values: sentence, words: [ASIL, EU]}\nfield_types:\n",
            1,
        )
        .replacen(
            "    values: [draft, review, approved]\n",
            "    values: [draft, review, approved]\n    labels: {review: Under review}\n",
            1,
        )
        .replacen(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            concat!(
                "      - {name: latency_ms, type: {type: float, min: 0}}\n",
                "      - {name: markets, type: {type: enum, values: [eu_only, worldwide]}, multiple: true}\n",
            ),
            1,
        );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let file = p.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.replacen(
        "latency_ms=\"10\"",
        "latency_ms=\"10\" markets=\"eu_only\"",
        1,
    );
    std::fs::write(&file, text).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    app.load();
    assert!(app.rendered);
    let picker = |app: &App| -> super::app::Picker {
        match &app.mode {
            Mode::Wizard(w) => match &w.prompt {
                super::app::Prompt::Pick(p) => p.clone(),
                _ => panic!("no picker"),
            },
            Mode::QuickFilter(p) | Mode::Columns(p) => p.clone(),
            Mode::Builder(b) => match &b.sub {
                Some(super::builder::Sub::Pick(p, _)) => p.clone(),
                _ => panic!("no picker in the builder"),
            },
            _ => panic!("no picker"),
        }
    };
    let set_field = |app: &mut App, field: &str| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('s'));
        let s = screen(app, 160, 40);
        // The field list: names shown, the written name beside one that reads otherwise.
        typed(app, field);
        press(app, KeyCode::Enter);
        s
    };
    let s = set_field(&mut app, "latency_ms");
    assert!(s.contains("Latency ms     10  latency_ms"), "{s}");
    assert!(s.contains("Status         Approved"), "{s}");
    assert!(!s.contains("status  "), "{s}");
    press(&mut app, KeyCode::Esc);
    set_field(&mut app, "status");
    let s = screen(&app, 160, 40);
    assert!(s.contains("Status of SW-BRK-1: Approved → ?"), "{s}");
    assert!(s.contains("Under review  review"), "{s}");
    assert!(s.contains("Approved  (now)"), "{s}");
    // Typing finds the option by either text; it answers the written value.
    for typed_text in ["under", "revi"] {
        typed(&mut app, typed_text);
        assert_eq!(
            picker(&app).current().map(|o| o.value.as_str()),
            Some("review"),
            "{typed_text}"
        );
        for _ in typed_text.chars() {
            press(&mut app, KeyCode::Backspace);
        }
    }
    // At 70 columns an aside that does not fit whole is left out, the label kept whole.
    {
        let mut narrow = picker(&app);
        narrow.options[0].label = "x".repeat(46);
        narrow.options[0].aside = "y".repeat(10);
        if let Mode::Wizard(w) = &mut app.mode {
            w.prompt = super::app::Prompt::Pick(narrow);
        }
        let s = screen(&app, 70, 30);
        assert!(s.contains(&"x".repeat(46)) && !s.contains("yyy"), "{s}");
        let s = screen(&app, 160, 30);
        assert!(
            s.contains(&format!("{}  {}", "x".repeat(46), "y".repeat(10))),
            "{s}"
        );
    }
    press(&mut app, KeyCode::Esc);
    set_field(&mut app, "status");
    typed(&mut app, "under");
    press(&mut app, KeyCode::Enter);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(
        written.contains("status=\"review\" latency_ms=\"10\""),
        "{written}"
    );
    assert!(app.status.contains("approved → review"), "{}", app.status);

    // A multiple enum: ticked by the written values, shown in plain words.
    set_field(&mut app, "markets");
    let s = screen(&app, 160, 40);
    assert!(s.contains("Markets of SW-BRK-1: EU only"), "{s}");
    assert!(s.contains("[x] EU only  eu_only"), "{s}");
    assert!(s.contains("[ ] Worldwide"), "{s}");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Enter);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(
        written.contains("markets=\"eu_only, worldwide\""),
        "{written}"
    );

    // The quick filter: in plain words, the query it applies as written.
    press(&mut app, KeyCode::Char('f'));
    let labels: Vec<String> = picker(&app)
        .options
        .iter()
        .map(|o| o.label.clone())
        .collect();
    assert!(
        labels.contains(&"Status: Under review (2)".to_string()),
        "{labels:?}"
    );
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("Status: Under review (2)  status: review"),
        "{s}"
    );
    typed(&mut app, "status: review");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.filter.as_deref(), Some("status == \"review\""));

    // Search's columns.
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Char('c'));
    let s = screen(&app, 160, 40);
    assert!(s.contains("Latency ms  latency_ms"), "{s}");
    typed(&mut app, "latency_ms");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Enter);
    assert!(app.search.columns.contains(&"latency_ms".to_string()));

    // The builder, from a query: its rows and words in plain words, the query as written.
    app.search.text = "status == \"review\"".into();
    press(&mut app, KeyCode::Char('b'));
    let s = screen(&app, 160, 50);
    assert!(s.contains("Status") && s.contains("Under review"), "{s}");
    assert!(s.contains("finds: status is Under review"), "{s}");
    assert!(s.contains("query: status == \"review\""), "{s}");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 160, 50);
    assert!(s.contains("Under review  review"), "{s}");
    typed(&mut app, "draft");
    press(&mut app, KeyCode::Enter);
    match &app.mode {
        Mode::Builder(b) => assert_eq!(b.cel(), "status == \"draft\""),
        _ => panic!("no builder"),
    }

    // Text as written: the pickers show the written text only.
    app.mode = Mode::Browse;
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Char('v'));
    assert!(!app.rendered);
    set_field(&mut app, "status");
    let s = screen(&app, 160, 40);
    assert!(s.contains("status of SW-BRK-1: review → ?"), "{s}");
    assert!(
        s.contains("review  (now)") && !s.contains("Under review"),
        "{s}"
    );
}

/// <tyr-item id="48595483-ce7a-4319-ad56-6e69865ab357" type="unittest">
/// In a Markdown document without items, `V` chooses its first block in view, `j` the
/// next alone and Shift+↓ the range (`/` lists the file, "no items yet"), the footer saying what is chosen; `c` asks the type,
/// the split (one per section first, with its count), the key once (`SW-BRK-#`), the
/// required choice (`asil`) with nothing chosen and Enter refused until one is, the
/// required link (`refines`), then the items with their keys; it makes them in one write,
/// the first focused. `space b` turns each back into text, and the file is as it was.
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn items_of_a_documents_text() {
    let (d, mut app) = example();
    let file = "requirements/software/legacy.md";
    let original = concat!(
        "# Legacy brake software\n",
        "\n",
        "Written before the project used tyr.\n",
        "\n",
        "## Pedal\n",
        "\n",
        "The software shall read the pedal sensor every 5 ms.\n",
        "\n",
        "Note: the period is the sensor's.\n",
        "\n",
        "## Lamp\n",
        "\n",
        "The software shall light the brake lamp within 50 ms.\n",
    );
    std::fs::write(d.path().join(file), original).unwrap();
    app.reload().unwrap();
    // `/` lists it among the documents, as without items yet.
    press(&mut app, KeyCode::Char('/'));
    let Mode::Search(p) = &app.mode else {
        panic!("no Go to")
    };
    let o = (p.options.iter())
        .find(|o| o.label == format!("doc  {file}"))
        .expect("the file without items in Go to");
    assert_eq!(o.aside, "no items yet");
    press(&mut app, KeyCode::Esc);
    let start = Start::Document {
        file: Some(file.to_string()),
    };
    assert!(begin(&mut app, start).is_none());
    screen(&app, 120, 50);
    press(&mut app, KeyCode::Char('V'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    for _ in 0..4 {
        press_key(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT));
    }
    let s = screen(&app, 120, 50);
    assert!(
        s.contains("2 headings, 3 paragraphs chosen · c make items"),
        "{s}"
    );
    // Past the last block: the choice stays.
    press_key(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT));
    assert!(
        app.status.contains("the choice stops at an item"),
        "{}",
        app.status
    );

    let prompt = |app: &App| match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            super::app::Prompt::Pick(p) => (
                p.title.clone(),
                p.unchosen,
                p.options
                    .iter()
                    .map(|o| o.label.clone())
                    .collect::<Vec<_>>(),
            ),
            super::app::Prompt::Input(i) => (i.title.clone(), false, vec![i.value.clone()]),
            super::app::Prompt::Look(_) => panic!("what would change is shown"),
        },
        _ => panic!("no wizard: {}", app.status),
    };
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(prompt(&app).0, "Make items of type");
    assert_eq!(prompt(&app).2[0], "sw_req");
    press(&mut app, KeyCode::Enter);
    let (title, _, opts) = prompt(&app);
    assert_eq!(title, "Make");
    assert_eq!(
        opts,
        ["One per section  (2 items)", "One per paragraph  (3 items)",]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        prompt(&app),
        (
            "Key (sw_req, all 2: # counts up)".into(),
            false,
            vec!["SW-BRK-#".into()]
        )
    );
    press(&mut app, KeyCode::Enter);
    // A required choice: nothing chosen, Enter refused until one is.
    let (title, unchosen, _) = prompt(&app);
    assert!(
        title.starts_with("Asil (sw_req, all 2)") && unchosen,
        "{title}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Wizard(_)), "{}", app.status);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    press(&mut app, KeyCode::Down);
    assert!(!prompt(&app).1);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    // No sw_req has the link in this document: nothing is chosen for it either.
    assert!(prompt(&app).0.starts_with("refines"), "{:?}", prompt(&app));
    assert!(prompt(&app).1);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let (title, _, opts) = prompt(&app);
    assert_eq!(title, "Make 2 items?");
    assert!(opts[1].starts_with("  SW-BRK-3  Pedal"), "{opts:?}");
    assert!(
        opts[2].starts_with("      joined: The software"),
        "{opts:?}"
    );
    assert!(opts[4].starts_with("  SW-BRK-4  Lamp"), "{opts:?}");
    press(&mut app, KeyCode::Enter);
    // One link chosen for both: nobody read each pair.
    let said = format!(
        "made SW-BRK-3, SW-BRK-4 of the text of {file} · warning[unreviewed-link]: 'refines' link"
    );
    assert!(app.status.starts_with(&said), "{}", app.status);
    assert_eq!(focus_key(&app), "SW-BRK-3");
    let written = std::fs::read_to_string(d.path().join(file)).unwrap();
    assert!(written.contains("asil=\"A\""), "{written}");
    assert!(app.choice().is_none());

    // Back into text, one by one: the file is as it was.
    for k in ["SW-BRK-3", "SW-BRK-4"] {
        app.focus_key_for_test(k);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('b'));
        assert!(
            app.status
                .starts_with(&format!("turned {k} back into text: {file}:")),
            "{}",
            app.status
        );
    }
    assert_eq!(
        std::fs::read_to_string(d.path().join(file)).unwrap(),
        original
    );
    // A click chooses a block, Shift+click the range up to another.
    use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = |app: &mut App, text: &str, modifiers| {
        let s = screen(app, 120, 50);
        let (y, x) = pos(&s, text).expect(&s);
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x as u16,
            row: y as u16,
            modifiers,
        });
    };
    app.choice = None;
    click(&mut app, "Written before", KeyModifiers::NONE);
    click(&mut app, "The software shall read", KeyModifiers::SHIFT);
    let s = screen(&app, 120, 50);
    assert!(s.contains("2 paragraphs, 1 heading chosen"), "{s}");
    press(&mut app, KeyCode::Esc);
    assert!(app.choice().is_none());
    // An item others link to stays.
    app.focus_key_for_test("SYS-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('b'));
    assert!(app.status.ends_with("link to it"), "{}", app.status);
}

/// <tyr-item id="6b9d3e21-4f7a-4c85-a2e6-0d8f1c5b9a74" type="unittest">
/// In Document, `u` lists the links of the prose under "In the text" (the focused item's
/// only when the document holds it), one leading nowhere dimmed with why; following a relative link to another Markdown file opens it
/// at the heading its anchor names, and Esc goes back to the document left; a click on
/// such a link follows it too; a change to the open file, which no walk watches, shows
/// within a look.
/// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
/// <tyr-link type="verifies" target="4d106c83-307a-4953-b54e-bcde1ed145cc"></tyr-link>
/// </tyr-item>
#[test]
fn links_between_documents() {
    use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (d, mut app) = example();
    let notes = ".notes/notes.md";
    std::fs::create_dir_all(d.path().join(".notes")).unwrap();
    std::fs::write(
        d.path().join(notes),
        "# Notes\n\nRead [the other page](other.md#second-part), [out](../../out.md) and [the web](https://example.com/x).\n\nAlso [none]() and [files](ftp://x.org/f).\n",
    )
    .unwrap();
    let mut other = String::from("# Other\n\n");
    for k in 0..60 {
        other.push_str(&format!("Line {k}.\n\n"));
    }
    other.push_str("## Second part\n\nThe end.\n");
    std::fs::write(d.path().join(".notes/other.md"), &other).unwrap();
    let start = Start::Document {
        file: Some(notes.to_string()),
    };
    assert!(begin(&mut app, start).is_none());
    screen(&app, 120, 30);
    press(&mut app, KeyCode::Char('u'));
    let Mode::LinkPicker(p) = &app.mode else {
        panic!("no links: {}", app.status)
    };
    let at = p
        .headers
        .iter()
        .find(|(_, h)| h == "In the text")
        .expect("the text's links")
        .0;
    let text: Vec<(&str, &str, &str)> = p.options[at..]
        .iter()
        .map(|o| (o.label.as_str(), o.value.as_str(), o.aside.as_str()))
        .collect();
    assert_eq!(
        text,
        [
            (
                "the other page  other.md#second-part",
                "tyr-doc:second-part#.notes/other.md",
                ""
            ),
            (
                "out  ../../out.md",
                "tyr-none:../../out.md leads out of the project",
                "leads out of the project"
            ),
            (
                "the web  https://example.com/x",
                "https://example.com/x",
                ""
            ),
            (
                "none",
                "tyr-none:the link has no address",
                "the link has no address"
            ),
            (
                "files  ftp://x.org/f",
                "tyr-none:ftp://x.org/f is not a web address or a file: tyr opens http, https and mailto",
                "is not a web address or a file: tyr opens http, https and mailto"
            ),
        ]
    );
    // The focused item is in another file: not offered here.
    assert_eq!(at, 0, "{:?}", p.headers);
    // Chosen: the other file, at its second part.
    for c in "other page".chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
    let a = app.handle_key(key(KeyCode::Enter));
    assert_eq!(a, Action::None, "{}", app.status);
    assert_eq!(app.doc.as_ref().unwrap().doc.file, ".notes/other.md");
    let s = screen(&app, 120, 30);
    assert!(s.contains("Second part") && !s.contains("Line 3."), "{s}");
    // Esc: back to the notes.
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.doc.as_ref().unwrap().doc.file, notes);
    assert_eq!(app.perspective, super::app::Perspective::Document);
    // An anchor that the text writes itself is found too.
    std::fs::write(
        d.path().join(".notes/other.md"),
        other.replace(
            "## Second part",
            "<a id=\"second-part\"></a>\n\n## Part two",
        ),
    )
    .unwrap();
    app.follow_doc_link(".notes/other.md", Some("second-part"));
    let s = screen(&app, 120, 30);
    assert!(s.contains("Part two") && !s.contains("Line 3."), "{s}");
    press(&mut app, KeyCode::Esc);
    std::fs::write(d.path().join(".notes/other.md"), &other).unwrap();
    // A click on the link follows it.
    let s = screen(&app, 120, 30);
    let (y, line) = (s.lines().enumerate())
        .find(|(_, l)| l.contains("the other page"))
        .expect("the link drawn");
    let x = line[..line.find("the other page").unwrap()].chars().count() as u16 + 2;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.doc.as_ref().unwrap().doc.file, ".notes/other.md");
    press(&mut app, KeyCode::Esc);
    // Rewritten outside: read again at the next look.
    std::fs::write(
        d.path().join(notes),
        "# Notes\n\nRewritten, and longer than before.\n",
    )
    .unwrap();
    assert!(app.files_changed());
    let s = screen(&app, 120, 30);
    assert!(s.contains("Rewritten"), "{s}");
}

/// <tyr-item id="3e8d1f62-5b07-4ac9-9d14-6f2b0c7e8a53" type="unittest">
/// In Search `z S` sorts the matches by a field through `list`'s `sort`, the heading
/// marked ↑, again descending (↓), and "the list's order" ends it, the status line saying
/// so; `z c` lists the columns shown first and keeps the order of ticking.
/// <tyr-link type="verifies" target="47923dcd-7f82-45e5-b68b-d35cce2d14ac"></tyr-link>
/// </tyr-item>
#[test]
fn search_sorts_and_keeps_column_order() {
    use super::app::Mode;
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('3'));
    typed(&mut app, "type == \"sw_req\" || type == \"sys_req\"");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Tab);
    let keys = |app: &App| -> Vec<String> {
        let p = app.ws.project();
        (app.search.matches.iter())
            .map(|r| tyr_core::graph::key_or_short(p, &p.items[r.item]))
            .collect()
    };
    let in_order = keys(&app);
    assert_eq!(in_order.len(), 4, "{in_order:?}");
    // Columns in the order ticked.
    let tick = |app: &mut App, names: &[&str]| {
        view(app, 'c');
        for n in names {
            typed(app, n);
            press(app, KeyCode::Char(' '));
            for _ in n.chars() {
                press(app, KeyCode::Backspace);
            }
        }
        press(app, KeyCode::Enter);
    };
    tick(&mut app, &["status", "asil"]);
    assert_eq!(app.search.columns, ["status", "asil"]);
    view(&mut app, 'c');
    match &app.mode {
        Mode::Columns(p) => assert_eq!(
            (p.options.iter().take(2))
                .map(|o| o.value.as_str())
                .collect::<Vec<_>>(),
            ["status", "asil"]
        ),
        _ => panic!("no columns picker"),
    }
    press(&mut app, KeyCode::Esc);
    tick(&mut app, &["status", "status"]);
    assert_eq!(app.search.columns, ["asil", "status"]);
    // Sorted by asil: B before D, the model's order; ties in the list's order.
    let sort_by = |app: &mut App, name: &str| {
        view(app, 'S');
        assert!(matches!(app.mode, Mode::Sort(_)), "{}", app.status);
        typed(app, name);
        press(app, KeyCode::Enter);
    };
    sort_by(&mut app, "asil");
    assert_eq!(
        keys(&app),
        ["SW-BRK-2", "SYS-BRK-2", "SW-BRK-1", "SYS-BRK-1"]
    );
    assert!(app.status.ends_with(", ascending"), "{}", app.status);
    let s = screen(&app, 160, 40);
    assert!(s.contains("ASIL ↑") || s.contains("Asil ↑"), "{s}");
    // Again: descending, the picker marking the sorted one.
    view(&mut app, 'S');
    let s = screen(&app, 160, 40);
    assert!(s.contains("(again: descending)"), "{s}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        keys(&app),
        ["SW-BRK-1", "SYS-BRK-1", "SW-BRK-2", "SYS-BRK-2"]
    );
    assert!(app.status.ends_with(", descending"), "{}", app.status);
    assert!(screen(&app, 160, 40).contains(" ↓"));
    sort_by(&mut app, "list's order");
    assert_eq!(keys(&app), in_order);
    assert_eq!(app.status, "the matches in the list's order");
    let s = screen(&app, 70, 24);
    assert!(!s.contains('↑') && !s.contains('↓'), "{s}");
}

/// <tyr-item id="4d9896cf-edc3-4cb8-82a3-ad201cf5a4c3" type="unittest">
/// An item made of a document's text: the Log's diff says "made from the text, wording
/// unchanged" under it and shows no line of its text as added, at 100 columns; the commit
/// pane's row and Impact's say "(made from the text)" after the title, where they have room.
/// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
/// </tyr-item>
#[test]
fn made_from_the_text_in_diff_and_log() {
    use super::app::Perspective;
    let (d, _) = example();
    let p = d.path().to_path_buf();
    if !git(&p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let file = p.join("requirements/system/brake.md");
    let para = "The brake controller shall hold the vehicle at standstill on a slope.";
    let intro = "see the repository README.\n";
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        text.replacen(intro, &format!("{intro}\n{para}\n"), 1),
    )
    .unwrap();
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    assert!(git(&p, &["init", "-q"]));
    assert!(git(&p, &["add", "-A"]));
    assert!(git(&p, &["commit", "-qm", "First"]));
    let item = format!(
        "```xml tyr\n<tyr-item id=\"6abcd5d6-4a0d-46dc-8523-d94733c76b9f\" type=\"sys_req\" asil=\"B\">\n```\n\n{para}\n\n```xml tyr\n<tyr-field name=\"key\">SYS-BRK-3</tyr-field>\n</tyr-item>\n```\n"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen(&format!("{para}\n"), &item, 1)).unwrap();
    let ws = Workspace::open(&p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SYS-BRK-3")).unwrap();
    press(&mut app, KeyCode::Char('d'));
    let s = screen(&app, 100, 40);
    assert!(
        s.contains("made from the text, wording unchanged") && !s.contains(&format!("+ {para}")),
        "{s}"
    );
    view(&mut app, 'a');
    let s = screen(&app, 200, 40);
    assert!(
        s.lines().any(|l| l.contains("added")
            && l.contains("SYS-BRK-3")
            && l.contains("(made from the text)")),
        "{s}"
    );
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.perspective, Perspective::Impact);
    // A narrow list cuts the note first: the diff says it.
    let s = screen(&app, 180, 40);
    assert!(
        s.lines()
            .any(|l| l.contains("SYS-BRK-3") && l.contains("(made from the text)")),
        "{s}"
    );
}

/// <tyr-item id="dda835b4-0a04-44f2-9cfd-a049dc4ccdfc" type="unittest">
/// Check's coverage and the Model perspective show what a rule's exceptions excuse at 160,
/// 100 and 70 columns, the keys going past those lines to the items; the Model lists the
/// exceptions of a link that is not required.
/// <tyr-link type="verifies" target="15b6aa03-1506-4e65-9a83-e549bce65a3e"></tyr-link>
/// <tyr-link type="verifies" target="94f43e06-09e3-4bf1-9748-c09884dd5e09"></tyr-link>
/// </tyr-item>
#[test]
fn exceptions_in_check_and_model() {
    use super::check::Options;
    let d = tempfile::tempdir().unwrap();
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/events-except");
    for f in ["tyr-model.yaml", "r.md"] {
        std::fs::copy(from.join(f), d.path().join(f)).unwrap();
    }
    let press = |app: &mut App, c: KeyCode| app.handle_key(key(c));
    let open = || Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(open(), None).unwrap();
    begin(
        &mut app,
        Start::Check(Options {
            coverage: true,
            ..Options::default()
        }),
    );
    for width in [160, 100, 70] {
        let s = screen(&app, width, 30);
        assert!(s.contains("not needed by 3 it"), "{s}");
        assert!(s.contains("(a) 3 items `ver"), "{s}");
    }
    // The keys go to the items only, not to the lines about the exceptions.
    press(&mut app, KeyCode::Up);
    assert_eq!(focus_key(&app), "R-6");
    press(&mut app, KeyCode::Char('8'));
    for width in [160, 100, 70] {
        let s = screen(&app, width, 60);
        assert!(s.contains("with 1 exception"), "{s}");
        assert!(s.contains("(a) 3 items `verified_by"), "{s}");
    }
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("severity: warn", "severity: off")).unwrap();
    let mut app = App::new(open(), None).unwrap();
    press(&mut app, KeyCode::Char('8'));
    let s = screen(&app, 160, 60);
    assert!(
        s.contains("req: verifies link from test: not required (off)"),
        "{s}"
    );
    assert!(s.contains("(a) not needed by `verified_by"), "{s}");
}

/// <tyr-item id="26590d06-a96f-472b-947f-ca787d9d1fcb" type="unittest">
/// Search refuses a query that can never match when it is run, not while it is typed: the
/// box and the empty grid say why, never "No items match"; the words of a words search are
/// not looked at. The tree's filter keeps its prompt open with the same message.
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// <tyr-link type="verifies" target="4f43a673-49b9-42bd-ae9c-c48a445f5465"></tyr-link>
/// </tyr-item>
#[test]
fn impossible_queries_in_search() {
    let (_d, mut app) = example();
    let q = "status == \"aproved\"";
    let why = "'aproved' is no value of status";
    press(&mut app, KeyCode::Char('3'));
    typed(&mut app, q);
    assert_eq!(app.search.error, None);
    press(&mut app, KeyCode::Enter);
    let error = app.search.error.clone().unwrap();
    assert!(
        error.contains(why) && error.contains("did you mean 'approved'?"),
        "{error}"
    );
    let screen = screen(&app, 200, 40);
    assert!(screen.matches(why).count() >= 2, "{screen}");
    assert!(!screen.contains("No items match"), "{screen}");
    let e = app.apply_filter(q).unwrap_err();
    assert!(e.contains(why), "{e}");
    assert!(app.apply_filter("status == \"approved\"").is_ok());
}

/// <tyr-item id="6e54388b-a269-4c36-b765-87c13edaa440" type="unittest">
/// The Log marks a commit that changed a definition the model takes from another project
/// with `model`, and the commit pane and the diff show what it changed: in this
/// repository, and in the other project's own, whose commit is compared there though that
/// project's model names no version control.
/// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
/// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
/// </tyr-item>
#[test]
fn log_shows_taken_definitions() {
    for shared in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let write = |p: &str, text: &str| {
            std::fs::create_dir_all(top.join(p)).unwrap();
            std::fs::write(top.join(p).join("tyr-model.yaml"), text).unwrap();
        };
        let platform = |values: &str| {
            format!(
                "id: t/p\nitems:\n  - name: req\nfield_types:\n  - {{name: verdict, type: enum, values: [{values}]}}\n"
            )
        };
        write("p", &platform("passed"));
        write(
            "a",
            "id: t/a\nvcs: git\nexternals:\n  - {id: t/p, path: ../p, uses: {field_types: [verdict]}}\nitems:\n  - name: req\n",
        );
        let repositories = if shared { vec![""] } else { vec!["a", "p"] };
        for r in repositories {
            if !git(&top.join(r), &["init", "-q"]) {
                eprintln!("git is not installed: skipped");
                return;
            }
            assert!(git(&top.join(r), &["add", "-A"]));
            assert!(git(&top.join(r), &["commit", "-qm", "First"]));
        }
        write("p", &platform("passed, failed"));
        assert!(git(&top.join("p"), &["commit", "-qam", "Allow failed"]));
        let ws = Workspace::open(&top.join("a"), tyr_core::api::Access::ReadWrite).unwrap();
        let mut app = App::new(ws, None).unwrap();
        press(&mut app, KeyCode::Char('7'));
        let at = (hist(&app).log.rows.iter())
            .position(|r| (r.commit.as_ref()).is_some_and(|c| c.summary == "Allow failed"))
            .unwrap();
        while hist(&app).log.selected < at {
            press(&mut app, KeyCode::Down);
        }
        let row = &hist(&app).log.rows[at];
        assert_eq!(row.project.as_deref(), (!shared).then_some("t/p"));
        let s = screen(&app, 160, 30);
        let line = s.lines().find(|l| l.contains("Allow failed")).unwrap();
        assert!(line.contains(" model"), "{s}");
        let whose = if shared { " (from t/p)" } else { "" };
        let change = format!("model  field_types[verdict]{whose}.values");
        assert_eq!(s.matches(&change).count(), 2, "{s}");
    }
}

/// <tyr-item id="641c1f4b-87f3-4a62-b108-48e716c26220" type="unittest">
/// `/` opens a Markdown file without items in Document while an item of another file has
/// the focus, from Browse and from Document; it stays open when drawn and after a rescan,
/// until an item is focused. A pinned document without items opens the same way.
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn go_to_opens_a_file_without_items() {
    let (d, mut app) = example();
    let file = "requirements/software/legacy.md";
    std::fs::write(d.path().join(file), "# Legacy\n\nNo items yet.\n").unwrap();
    app.reload().unwrap();
    let open = |app: &App| app.doc.as_ref().map(|d| d.doc.file.clone());
    for from in ['1', '2'] {
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "SYS-BRK-1");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char(from));
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "legacy.md");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.perspective, app::Perspective::Document);
        assert_eq!(open(&app).as_deref(), Some(file), "from {from}");
        let s = screen(&app, 120, 40);
        assert!(s.contains("No items yet."), "{s}");
        press(&mut app, KeyCode::Char('r'));
        screen(&app, 120, 40);
        assert_eq!(open(&app).as_deref(), Some(file), "rescanned");
        assert_eq!(focused_key(&app), "SYS-BRK-1");
    }
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-1");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        open(&app).as_deref(),
        Some("requirements/software/brake-sw.md")
    );
    app.open_document(file);
    screen(&app, 120, 40);
    assert_eq!(open(&app).as_deref(), Some(file), "as a pin opens it");
}

/// Select the first row of Document's outline that `is` accepts, the outline active.
fn outline_row(app: &mut App, is: impl Fn(&super::document::OutlineRow) -> bool) {
    app.pane = Pane::Tree;
    press(app, KeyCode::Home);
    let k = app.outline().iter().position(is).expect("the row");
    for _ in 0..k {
        press(app, KeyCode::Down);
    }
    assert_eq!(app.doc.as_ref().unwrap().outline_sel, k);
}

/// <tyr-item id="7b18a099-c05c-4f00-bf19-0a52445e0668" type="unittest">
/// No key changes an item that is not the row selected: on a heading `a` and `c` start
/// nothing and the status says what to do instead, on a project or folder of Browse's tree
/// `n` and `space` too, and with text chosen by `V` `n` does not. With an item selected `n`
/// asks for the title and says after which item, whole at 70 columns.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn n_writes_nothing_away_from_the_selected_row() {
    use super::document::OutlineRow;
    let (d, mut app) = example();
    let sw = "requirements/software/brake-sw.md";
    let text = std::fs::read_to_string(d.path().join(sw)).unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    let refused = |app: &mut App, c: char, why: &str| {
        press(app, KeyCode::Char(c));
        assert!(matches!(app.mode, Mode::Browse), "{c}: {why}");
        assert!(app.status.starts_with(why), "{c}: {}", app.status);
    };
    outline_row(&mut app, |r| matches!(r, OutlineRow::Heading { .. }));
    refused(
        &mut app,
        'c',
        "a heading is selected: n makes an item under it; c needs an item",
    );
    refused(
        &mut app,
        'a',
        "a heading is selected: choose an item to add a link",
    );

    // On an item: after it, said in a line of its own, whole at 70 columns.
    outline_row(&mut app, |r| matches!(r, OutlineRow::Item(_)));
    press(&mut app, KeyCode::Char('n'));
    let s = screen(&app, 70, 30);
    assert!(s.contains("New sw_req: title"), "{s}");
    assert!(s.contains("│after SW-BRK-1 "), "{s}");
    assert!(s.contains("enter: ok  esc: cancel"), "{s}");
    typed(&mut app, "Light dims");
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 70, 30);
    assert!(
        s.contains("│after SW-BRK-1 ") && s.contains("esc: cancel"),
        "{s}"
    );
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('1'));
    view(&mut app, 'm');
    app.pane = Pane::Tree;
    press(&mut app, KeyCode::Home);
    refused(
        &mut app,
        'n',
        "a project is selected: choose a document, a heading or an item first",
    );
    refused(&mut app, ' ', "a project is selected: choose an item first");
    assert_eq!(std::fs::read_to_string(d.path().join(sw)).unwrap(), text);

    // Text other than one heading chosen.
    let (_d, mut app) = chapters();
    app.open_document("reqs/plain.md");
    screen(&app, 160, 40);
    press(&mut app, KeyCode::Char('V'));
    refused(&mut app, 'n', "text is chosen: c makes items of it");
}

/// An invented project: `reqs/pedal.md` with a chapter with text and an item, an empty one,
/// one with only text, two equal headings and a long one; `reqs/system.md` with `###` items
/// under its `#` title; `reqs/plain.md` without headings; SW-PED-1 focused.
fn chapters() -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    let write = |f: &str, t: &str| {
        let p = d.path().join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    write(
        "tyr-model.yaml",
        concat!(
            "items:\n",
            "  - name: sys_req\n    paths: ['reqs/system*.md']\n    fields:\n",
            "      - {name: key, type: string, unique: true, required: true}\n",
            "  - name: sw_req\n    paths: ['reqs/*.md']\n    fields:\n",
            "      - {name: key, type: string, unique: true, required: true}\n",
            "      - {name: asil, type: {type: enum, values: [QM, A, B]}, required: true}\n",
            "links:\n",
            "  - {name: refines, from: [sw_req], to: [sys_req], require_outgoing: warn}\n",
        ),
    );
    let item = |n: u32, ty: &str, key: &str, rest: &str| {
        format!(
            "<tyr-item id=\"{n}aaaaaaa-0000-4000-8000-000000000000\" type=\"{ty}\" key=\"{key}\"{rest}\n\n### Item {n}\n\nIt holds.\n\n</tyr-item>\n\n"
        )
    };
    let up = |n: u32| {
        format!(
            " asil=\"B\">\n<tyr-link type=\"refines\" target=\"{n}aaaaaaa-0000-4000-8000-000000000000\"/>"
        )
    };
    write(
        "reqs/system.md",
        &format!(
            "# System\n\n{}{}",
            item(1, "sys_req", "SYS-1", ">"),
            item(2, "sys_req", "SYS-2", ">")
        ),
    );
    write(
        "reqs/pedal.md",
        &format!(
            concat!(
                "# Pedal\n\n## Limits\n\nHow far it moves.\n\n{}### Tests\n\n",
                "## Empty chapter\n\n## Prose chapter\n\nOnly words.\n\n",
                "## Diagnostics\n\n{}### Tests\n\n",
                "## What the pedal does while the cart rolls backwards in the rain\n"
            ),
            item(3, "sw_req", "SW-PED-1", &up(1)),
            item(4, "sw_req", "SW-PED-2", &up(2)),
        ),
    );
    write("reqs/plain.md", "The lamp glows.\n\nThe lamp dims.\n");
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some("SW-PED-1")).unwrap();
    app.fit(160);
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    (d, app)
}

/// Select the `nth` heading reading `text` in the outline.
fn select_heading(app: &mut App, want: &str, nth: usize) {
    use super::document::OutlineRow;
    let line = (app.outline().iter())
        .filter_map(|r| match r {
            OutlineRow::Heading { text, line, .. } if text == want => Some(*line),
            _ => None,
        })
        .nth(nth)
        .expect("the heading");
    outline_row(
        app,
        |r| matches!(r, OutlineRow::Heading { line: l, .. } if *l == line),
    );
}

/// The last line of the screen, the footer or the status.
fn last_line(app: &App, w: u16) -> String {
    let s = screen(app, w, 40);
    s.lines().last().unwrap_or_default().to_string()
}

/// <tyr-item id="64be6961-ccdf-4587-babc-81b17e464d8e" type="unittest">
/// `n` on a heading of the outline makes an item under it: the footer says so at 160, 100
/// and 70 columns, each question names the place on a line of its own, and Ctrl+T there,
/// also in a list, changes to right below the heading and back, only where the two
/// differ. A required choice has nothing chosen; the link starts on the target of the
/// nearest item of the type. The item is written there with a title one level below the
/// heading, focused, and the status says where it stands, with the title's level where
/// the item beside it has another.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn n_makes_an_item_under_a_heading() {
    let (d, mut app) = chapters();
    let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
    select_heading(&mut app, "Limits", 0);
    for w in [160, 100, 70] {
        let foot = last_line(&app, w);
        assert!(foot.starts_with(" n new item under it  enter "), "{foot}");
        assert!(foot.trim_end().ends_with("? help"), "{foot}");
    }
    let ctrl_t = |app: &mut App| {
        app.handle_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
        screen(app, 70, 30)
    };
    press(&mut app, KeyCode::Char('n'));
    typed(&mut app, "Travel");
    let last = ["│under Limits, after SW-PED-1 ", "ctrl+t: first  esc"];
    let first = ["│first under Limits, above its text ", "ctrl+t: last  esc"];
    let says = |s: &str, want: [&str; 2]| assert!(want.iter().all(|w| s.contains(w)), "{s}");
    says(&screen(&app, 70, 30), last);
    says(&ctrl_t(&mut app), first);
    says(&ctrl_t(&mut app), last);
    press(&mut app, KeyCode::Enter);
    let key = "New sw_req: Key".to_string();
    assert_eq!(question(&app), (key, "SW-PED-3".into(), None));
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).1, "", "nothing chosen");
    says(&ctrl_t(&mut app), first);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    typed(&mut app, "QM");
    press(&mut app, KeyCode::Enter);
    let (title, value, _) = question(&app);
    assert_eq!(title, "New sw_req: refines link");
    assert_eq!(value, "", "nothing chosen");
    let s = screen(&app, 100, 30);
    assert!(s.contains("as SW-PED-1") && !s.contains("▶"), "{s}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    press(&mut app, KeyCode::Down);
    assert!(question(&app).1.starts_with("1aaaaaaa"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "created SW-PED-3 first under Limits, above its text, reqs/pedal.md:6 · e writes its text"
    );
    assert_eq!(focused_key(&app), "SW-PED-3");
    let text = read("reqs/pedal.md");
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
    assert!(at("## Limits") < at("### Travel") && at("### Travel") < at("How far it moves"));
    assert_eq!(text.matches("target=\"1aaaaaaa").count(), 2, "{text}");

    // Nothing under it: one place, and no key for another; the second of two equal ones.
    let make = |app: &mut App, title: &str| {
        press(app, KeyCode::Char('n'));
        if question(app).0 == "New item of type" {
            press(app, KeyCode::Enter);
        }
        answer(app, title);
        press(app, KeyCode::Enter);
        if matches!(app.mode, Mode::Wizard(_)) {
            answer(app, "QM");
            take_first(app);
        }
        app.status.clone()
    };
    select_heading(&mut app, "Tests", 1);
    press(&mut app, KeyCode::Char('n'));
    let s = ctrl_t(&mut app);
    assert!(s.contains("│under Tests (in Diagnostics) "), "{s}");
    assert!(!s.contains("ctrl+t"), "{s}");
    press(&mut app, KeyCode::Esc);
    let said = make(&mut app, "Light test");
    assert!(
        said.starts_with("created SW-PED-4 under Tests (in Diagnostics), reqs/pedal.md:"),
        "{said}"
    );
    let text = read("reqs/pedal.md");
    let at = |s: &str| text.find(s).unwrap();
    assert!(at("#### Light test") > at("SW-PED-2") && at("#### Light test") < at("## What"));

    // A `###` item under a `#` title: the new one is `##`, and it says so.
    app.open_document("reqs/system.md");
    screen(&app, 160, 40);
    select_heading(&mut app, "System", 0);
    let said = make(&mut app, "Turn the cart");
    assert!(
        said.contains("under System, after SYS-2")
            && said.contains("its title is level 2; SYS-2 beside it is level 3"),
        "{said}"
    );
}

/// <tyr-item id="8278f340-e444-498e-8835-4ce54be0c88e" type="unittest">
/// A long heading is cut in its middle in the place line at 70 columns, the words around
/// it kept; at 160 it is whole.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn a_long_heading_is_cut_in_its_middle() {
    let (_d, mut app) = chapters();
    let long = "What the pedal does while the cart rolls backwards in the rain";
    select_heading(&mut app, long, 0);
    press(&mut app, KeyCode::Char('n'));
    let s = screen(&app, 160, 30);
    assert!(s.contains(&format!("│under {long} ")), "{s}");
    let s = screen(&app, 70, 30);
    let line = s.lines().find(|l| l.contains("│under What the")).unwrap();
    assert!(line.contains("…") && line.contains(" in the rain│"), "{s}");
}

/// <tyr-item id="ff3c051d-561b-4937-a4b0-636a6ab8dde2" type="unittest">
/// `n` puts an item at the end of a document: on its row in the outline and in Browse's
/// tree by files, and in an open document without items or headings, the footer saying so.
/// There the required link has nothing chosen, no item of the type being near, and may be
/// left for later. A document no item type may be in, one of another project and a
/// read-only session refuse with the reason, and the footer then offers no `n`.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn n_makes_an_item_at_a_documents_end() {
    use super::document::OutlineRow;
    let (d, mut app) = chapters();
    outline_row(&mut app, |r| matches!(r, OutlineRow::File { .. }));
    let foot = last_line(&app, 70);
    assert!(
        foot.starts_with(" n new item at its end  enter open"),
        "{foot}"
    );
    press(&mut app, KeyCode::Char('n'));
    let s = screen(&app, 160, 30);
    assert!(
        s.contains("│at the end of pedal.md, under What the pedal does"),
        "{s}"
    );
    press(&mut app, KeyCode::Esc);

    app.open_document("reqs/plain.md");
    app.pane = Pane::Doc;
    app.status.clear();
    let foot = last_line(&app, 70);
    assert!(foot.contains("n new item at its end"), "{foot}");
    press(&mut app, KeyCode::Char('n'));
    assert!(screen(&app, 70, 30).contains("│at the end of plain.md "));
    answer(&mut app, "Lamp glow");
    answer(&mut app, "SW-LMP-1");
    answer(&mut app, "A");
    assert_eq!(question(&app).1, "", "no link chosen unseen");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Wizard(_)), "{}", app.status);
    answer(&mut app, "no link yet");
    assert!(
        (app.status).starts_with("created SW-LMP-1 at the end of plain.md, reqs/plain.md:6"),
        "{}",
        app.status
    );
    let text = std::fs::read_to_string(d.path().join("reqs/plain.md")).unwrap();
    assert!(text.starts_with("The lamp glows.\n\nThe lamp dims.\n\n"));
    assert!(!text.contains("<tyr-link"), "{text}");

    press(&mut app, KeyCode::Char('1'));
    view(&mut app, 'm');
    app.pane = Pane::Tree;
    press(&mut app, KeyCode::Home);
    while app.tree_doc().is_none() {
        press(&mut app, KeyCode::Down);
    }
    assert!(last_line(&app, 70).starts_with(" n new item at its end"));
    press(&mut app, KeyCode::Char('n'));
    assert!(screen(&app, 160, 30).contains("│at the end of pedal.md, under"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    assert!(
        menu(&app)
            .items
            .iter()
            .any(|i| i.key == 'n' && i.blocked.is_none())
    );
    press(&mut app, KeyCode::Esc);

    std::fs::write(d.path().join("NOTES.md"), "# Notes\n").unwrap();
    app.open_document("NOTES.md");
    screen(&app, 160, 30);
    press(&mut app, KeyCode::Char('n'));
    assert!(
        app.status.starts_with("no item type may be in NOTES.md"),
        "{}",
        app.status
    );
    app.status.clear();
    assert!(!last_line(&app, 160).contains("new item"));

    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, Some("SW-PED-1")).unwrap();
    app.fit(160);
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    select_heading(&mut app, "Limits", 0);
    assert!(!last_line(&app, 160).contains("new item"));
    press(&mut app, KeyCode::Char('n'));
    assert!(app.status.starts_with("read-only"), "{}", app.status);

    let (_e, mut app) = example();
    app.show_document(1, "requirements/customer.md");
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    assert_eq!(app.doc.as_ref().map(|d| d.project), Some(1));
    outline_row(&mut app, |r| matches!(r, OutlineRow::Heading { .. }));
    press(&mut app, KeyCode::Char('n'));
    assert!(app.status.contains("belongs to project"), "{}", app.status);
}

/// <tyr-item id="b236fdd9-c0aa-431f-aa4e-f9b574f5c4ae" type="unittest">
/// One heading chosen with `V` takes an item under it with `n`, which the footer says, and
/// `c` refuses it, naming `n`. On a heading `space` offers the new item and your editor,
/// and `e` opens the heading's line there.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn a_heading_chosen_takes_an_item() {
    let (d, mut app) = chapters();
    app.pane = Pane::Doc;
    press(&mut app, KeyCode::Char('V'));
    press(&mut app, KeyCode::Char('g'));
    while !matches!(app.chosen_heading(), Some(app::NonItem::Heading { ref text, .. }) if text == "Empty chapter")
    {
        press(&mut app, KeyCode::Down);
    }
    for w in [160, 100, 70] {
        let foot = last_line(&app, w);
        assert!(
            foot.starts_with(" 1 heading chosen · n new item under it  ↑↓ block"),
            "{foot}"
        );
    }
    press(&mut app, KeyCode::Char('c'));
    assert!(
        (app.status).starts_with("a heading alone is no item: n makes a new item under it"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Char('n'));
    assert!(screen(&app, 70, 30).contains("│under Empty chapter "));
    answer(&mut app, "Travel");
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "A");
    take_first(&mut app);
    assert!(
        app.status
            .starts_with("created SW-PED-3 under Empty chapter, "),
        "{}",
        app.status
    );
    assert!(app.choice.is_none());

    select_heading(&mut app, "Prose chapter", 0);
    press(&mut app, KeyCode::Char(' '));
    let m = menu(&app);
    assert_eq!(m.title, "Actions for the heading Prose chapter");
    let keys: String = m.items.iter().map(|i| i.key).collect();
    assert_eq!(keys, "nmhTie");
    let text = std::fs::read_to_string(d.path().join("reqs/pedal.md")).unwrap();
    let line = 1 + text.lines().position(|l| l == "## Prose chapter").unwrap();
    let path = d.path().join("reqs/pedal.md");
    let edit = app::Action::Edit(path, line, 1);
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), edit);
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), edit);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('n'));
    assert!(screen(&app, 70, 30).contains("│under Prose chapter, after its text "));
}

/// <tyr-item id="2ae23d42-a7c8-4a3a-bcf8-0422248e7925" type="unittest">
/// The heading is found again when the document changed on disk while the questions were
/// open: moved to another line, the item still goes under it, also under the second of two
/// equal ones; gone, the last question stays open with the reason and nothing is written.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn a_heading_is_found_again_after_a_change() {
    let (d, mut app) = chapters();
    let file = d.path().join("reqs/pedal.md");
    let read = || std::fs::read_to_string(&file).unwrap();
    let ask = |app: &mut App, nth: usize| {
        select_heading(app, "Tests", nth);
        press(app, KeyCode::Char('n'));
        answer(app, "Moved");
        press(app, KeyCode::Enter);
        answer(app, "A");
        press(app, KeyCode::Down);
    };
    ask(&mut app, 1);
    std::fs::write(&file, read().replacen("How far it moves.\n\n", "", 1)).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .starts_with("created SW-PED-3 under Tests (in Diagnostics), "),
        "{}",
        app.status
    );

    ask(&mut app, 0);
    let without = read().replacen("### Tests\n\n## Empty", "## Empty", 1);
    std::fs::write(&file, without.replace("### Tests", "### Trials")).unwrap();
    let before = read();
    press(&mut app, KeyCode::Enter);
    let (title, _, error) = question(&app);
    assert_eq!(title, "New sw_req: refines link");
    assert!(
        error
            .as_ref()
            .is_some_and(|e| e.contains("Tests (in Limits) is no longer in")),
        "{error:?}"
    );
    assert_eq!(read(), before);
}

/// <tyr-item id="81a84ff2-07d4-4cc2-9c43-2a33d378e653" type="unittest">
/// One of two equal headings that is gone from disk refuses the item, new or moved: it
/// never goes under the other one, and nothing is written. The other, still there, takes it.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn an_equal_heading_never_stands_in_for_one_gone() {
    let gone = "the heading Tests (in Diagnostics) is no longer in reqs/pedal.md";
    for moving in [false, true] {
        let (d, mut app) = chapters();
        let file = d.path().join("reqs/pedal.md");
        if moving {
            press(&mut app, KeyCode::Char(' '));
            press(&mut app, KeyCode::Char('m'));
            typed(&mut app, "diag tests");
        } else {
            select_heading(&mut app, "Tests", 1);
            press(&mut app, KeyCode::Char('n'));
            answer(&mut app, "Travel");
            press(&mut app, KeyCode::Enter);
            answer(&mut app, "A");
            press(&mut app, KeyCode::Down);
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let cut = text.replace("### Tests\n\n## What", "## What");
        assert_eq!(cut.matches("### Tests").count(), 1);
        std::fs::write(&file, &cut).unwrap();
        press(&mut app, KeyCode::Enter);
        let said = question(&app).2.unwrap_or_default();
        assert!(said.contains(gone), "{said}");
        if moving {
            // Nor does the next Enter take another place.
            assert!(picker(&app).unchosen);
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.status, "choose one first: ↑ ↓ or type");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), cut);
    }

    let (d, mut app) = chapters();
    let file = d.path().join("reqs/pedal.md");
    select_heading(&mut app, "Tests", 1);
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Travel");
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "A");
    press(&mut app, KeyCode::Down);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("### Tests\n\n## Empty", "## Empty")).unwrap();
    press(&mut app, KeyCode::Enter);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.find("Travel").unwrap() > text.find("SW-PED-2").unwrap());
}

/// <tyr-item id="9648d7e1-d6af-40e5-a674-18987f973f08" type="unittest">
/// Move's last row, there whatever is typed, leads to the other files the item's type may be
/// in: documents by path, also one without items, then source files, each with its number of
/// items. The places of the one chosen are listed under its path with nothing chosen: a
/// second Enter, also after a space, asks to choose, and the row (End) leads to the other files
/// again, the item's own among them. The item is then
/// shown in its new document. The path keeps both its ends at 70 columns. A heading in an
/// HTML comment is no row of the outline.
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn move_to_another_document() {
    let (d, mut app) = chapters();
    let model = d.path().join("tyr-model.yaml");
    let open = std::fs::read_to_string(&model).unwrap();
    let open = open.replace("paths: ['reqs/*.md']", "paths: ['reqs/*.md', 'src/*.rs']");
    std::fs::write(&model, open).unwrap();
    std::fs::create_dir_all(d.path().join("src")).unwrap();
    let code = "/// <tyr-item id=\"9aaaaaaa-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-HORN-1\" asil=\"A\">\n/// Horn\n/// </tyr-item>\nfn horn() {}\n";
    std::fs::write(d.path().join("src/horn.rs"), code).unwrap();
    let long = "reqs/lamp-and-horn-software-requirements-of-the-cart.md";
    let text = "# Diagnostics and faults\n\nWhat is told.\n\n<!--\n# Hidden\n-->\n";
    std::fs::write(d.path().join(long), text).unwrap();
    app.rescan().unwrap();
    app.open_document(long);
    screen(&app, 160, 40);
    let headings: Vec<String> = (app.outline().iter())
        .filter_map(|r| match r {
            super::document::OutlineRow::Heading { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(headings, ["Diagnostics and faults"]);
    app.focus_key_for_test("SW-PED-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    typed(&mut app, "no such words");
    assert_eq!(rows(&app), ["▶ another document…"]);
    assert_eq!(picker(&app).counts(), (0, 11));
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).0, "Move SW-PED-1: which document");
    assert_eq!(
        rows(&app),
        [
            &format!("▶ {long}"),
            "reqs/plain.md",
            "reqs/system.md",
            "src/horn.rs",
            "a new file…"
        ]
    );
    let s = screen(&app, 100, 40);
    assert!(s.contains("reqs/plain.md  no items"), "{s}");
    assert!(s.contains("reqs/system.md  2 items"), "{s}");
    assert!(s.contains("src/horn.rs  1 item "), "{s}");

    answer(&mut app, "system");
    assert_eq!(question(&app).0, "Move SW-PED-1 to: reqs/system.md");
    assert_eq!(
        rows(&app),
        [
            "before SYS-1",
            "after SYS-1",
            "under System, after SYS-2",
            "another document…"
        ]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    // Typed and deleted again: still nothing chosen.
    typed(&mut app, "s");
    press(&mut app, KeyCode::Backspace);
    assert!(picker(&app).unchosen);
    // A space is nothing typed.
    typed(&mut app, " ");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    let s = screen(&app, 70, 40);
    assert!(s.contains(" end: another document "), "{s}");

    // The last row by its key; the item's own document is offered again, this one not.
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    let files = rows(&app);
    assert!(files.contains(&"reqs/pedal.md".to_string()), "{files:?}");
    assert!(!files.iter().any(|f| f.contains("system")), "{files:?}");
    answer(&mut app, "lamp");
    let s = screen(&app, 70, 40);
    let title = s.lines().find(|l| l.contains("Move SW-PED-1")).unwrap();
    assert!(
        title.contains("…") && title.contains("the-cart.md (2/2) "),
        "{s}"
    );
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(
        (app.status).starts_with(&format!(
            "moved SW-PED-1 under Diagnostics and faults, after its text, {long}:"
        )),
        "{}",
        app.status
    );
    assert_eq!(focused_key(&app), "SW-PED-1");
    assert_eq!(app.doc.as_ref().unwrap().doc.file, long);
}

/// A project of one file, in no repository.
fn small(model: &str, file: &str, text: &str) -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
    std::fs::write(d.path().join(file), text).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    (d, app)
}

/// <tyr-item id="a509d3b6-e75a-4813-b6cd-35dab25ce6b5" type="unittest">
/// Items that link in a circle are in the tree by trace, with obsolete items shown and
/// hidden, as in the web UI: the first of the circle is a root, and an item that only hangs
/// below it is none, though it is written before it. An item is unfolded to also where its
/// first link upstream leads round in the circle and only the next to a root.
/// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
/// </tyr-item>
#[test]
fn circles_are_in_the_tree() {
    let model = concat!(
        "items:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "links:\n  - {name: refines, from: req, to: req}\n",
    );
    let item = |n: usize, up: &[usize], more: &str| {
        let id = |n: usize| format!("{n}{n}{n}{n}{n}{n}{n}{n}-1a1b-4c1d-8e1f-000000000001");
        let links: String = (up.iter())
            .map(|u| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(*u)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\"{more}>\nText.\n\n{links}</tyr-item>\n\n",
            id(n)
        )
    };
    let text = [
        item(1, &[3], ""),
        item(2, &[3], ""),
        item(3, &[2, 4], ""),
        item(4, &[], " obsolete=\"true\""),
    ]
    .concat();
    let (_d, mut app) = small(model, "a.md", &text);
    let tree = |app: &App| -> Vec<(usize, String)> {
        let items = &app.ws.project().items;
        (app.tree.rows.iter())
            .filter_map(|r| {
                let key = items[r.item()?.item].fields["key"].as_str()?;
                Some((r.depth, key.to_string()))
            })
            .collect()
    };
    let row = |depth: usize, key: &str| (depth, key.to_string());
    app.tree.unfold_all(&app.ws);
    assert_eq!(
        tree(&app),
        [row(0, "R-2"), row(1, "R-3"), row(2, "R-1"), row(2, "R-2")]
    );
    app.tree.show_obsolete = true;
    app.tree.unfold_all(&app.ws);
    assert_eq!(
        tree(&app),
        [
            row(0, "R-4"),
            row(1, "R-3"),
            row(2, "R-1"),
            row(2, "R-2"),
            row(3, "R-3")
        ]
    );
    // R-1 ↔ R-2 ↔ R-3, R-4 below R-2, whose first link leads to R-3 and no further.
    let text = [
        item(1, &[2], ""),
        item(2, &[3, 1], ""),
        item(3, &[2], ""),
        item(4, &[2], ""),
    ]
    .concat();
    let (_d, mut app) = small(model, "a.md", &text);
    assert_eq!(tree(&app)[0], row(0, "R-1"));
    app.focus_key_for_test("R-4");
    app.load();
    let selected = app.tree.selected().and_then(|r| r.item()).unwrap();
    assert_eq!(app.ws.project().items[selected.item].fields["key"], "R-4");
}

const PEDALS: &str = concat!(
    "field_types:\n  - {name: state, type: enum, values: [draft, approved]}\n",
    "items:\n  - name: need\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: status, type: state, required: true}\n",
    "      - {name: safe, type: bool}\n",
    "  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
    "links:\n  - {name: refines, from: req, to: need}\n",
);

/// The items of `PEDALS`: the letters and digits of `N-7` lie scattered in N-6's short id.
const PEDAL_ITEMS: &str = concat!(
    "<tyr-item id=\"b34b79f2-1a1b-4c1d-8e1f-000000000006\" type=\"need\" key=\"N-6\" status=\"approved\">\nReach the pedal.\n</tyr-item>\n\n",
    "<tyr-item id=\"c1c1c1c1-1a1b-4c1d-8e1f-000000000007\" type=\"need\" key=\"N-7\" status=\"draft\" obsolete=\"true\">\nSee it.\n</tyr-item>\n\n",
    "<tyr-item id=\"d2d2d2d2-1a1b-4c1d-8e1f-000000000010\" type=\"need\" key=\"N-10\" status=\"draft\">\nFeel it.\n</tyr-item>\n\n",
    "<tyr-item id=\"e3e3e3e3-1a1b-4c1d-8e1f-000000000001\" type=\"req\" key=\"R-1\">\nWidth.\n</tyr-item>\n\n",
    "<tyr-item id=\"f4f4f4f4-1a1b-4c1d-8e1f-000000000002\" type=\"req\" key=\"R-2\">\nForce.\n</tyr-item>\n",
);

/// <tyr-item id="2f6d0c3e-8a4b-4f17-b5d9-71c3e60a92d4" type="unittest">
/// A key typed for an item that is not offered never chooses another: the link picker
/// says that it is obsolete, of a type the link may not go to or the item itself, Go to
/// that it is obsolete, and a key no item has chooses nothing until the user does.
/// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
/// </tyr-item>
#[test]
fn a_key_not_offered_chooses_nothing() {
    let (d, mut app) = small(PEDALS, "a.md", PEDAL_ITEMS);
    app.focus_key_for_test("R-1");
    app.load();
    press(&mut app, KeyCode::Char('a'));
    let clear = |app: &mut App, n: usize| (0..n).for_each(|_| press(app, KeyCode::Backspace));
    for (typed_key, why) in [
        ("N-7", "N-7 is obsolete (z o shows obsolete items)"),
        ("c1c1c1c1", "N-7 is obsolete (z o shows obsolete items)"),
        ("r-2", "R-2 is a req: no such link from a req may go there"),
        ("R-1", "R-1 is the item itself"),
    ] {
        typed(&mut app, typed_key);
        assert_eq!(picker(&app).typed.why_none.as_deref(), Some(why));
        assert!(rows(&app).is_empty() && picker(&app).current().is_none());
        for (w, h) in [(160, 40), (100, 30), (70, 24)] {
            let s = screen(&app, w, h);
            assert!(s.contains(&why[..30.min(why.len())]), "{s}");
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.status, why);
        clear(&mut app, typed_key.len());
        assert_eq!(rows(&app).len(), 2);
    }
    // No item's key: N-10 is listed, and not chosen.
    typed(&mut app, "N-1");
    assert_eq!(rows(&app).len(), 1);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    typed(&mut app, "0");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("linked refines"), "{}", app.status);
    let text = std::fs::read_to_string(d.path().join("a.md")).unwrap();
    assert!(text.contains("target=\"d2d2d2d2"), "{text}");

    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "N-7");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "N-7 is obsolete (z o shows obsolete items)");
    assert_eq!(focused_key(&app), "R-1");
}

/// <tyr-item id="8b1e5a72-3c9f-4d60-a7e4-05f2d96b1c38" type="unittest">
/// The question for a new item's required choice opens with nothing chosen, also after
/// typing and deleting, and setting a field opens on its value, so that Enter alone
/// changes nothing; a field without one has nothing chosen.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn a_choice_opens_on_no_value_nobody_gave() {
    let (d, mut app) = small(PEDALS, "a.md", PEDAL_ITEMS);
    let text = || std::fs::read_to_string(d.path().join("a.md")).unwrap();
    app.focus_key_for_test("N-6");
    app.load();
    let set = |app: &mut App, field: &str| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('s'));
        answer(app, field);
    };
    set(&mut app, "status");
    assert_eq!(picker(&app).current().unwrap().value, "approved");
    typed(&mut app, "d");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(picker(&app).current().unwrap().value, "approved");
    press(&mut app, KeyCode::Enter);
    assert_eq!(text(), PEDAL_ITEMS);
    set(&mut app, "safe");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    press(&mut app, KeyCode::Esc);
    assert_eq!(text(), PEDAL_ITEMS);

    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Hear the pedal");
    answer(&mut app, "N-11");
    for _ in 0..2 {
        assert!(picker(&app).unchosen, "{:?}", question(&app));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.status, "choose one first: ↑ ↓ or type");
        typed(&mut app, "d");
        press(&mut app, KeyCode::Backspace);
    }
    answer(&mut app, "appr");
    assert!(app.status.starts_with("created N-11"), "{}", app.status);
    assert!(text().contains("status=\"approved\""));
}

/// <tyr-item id="96ccb9aa-ee8b-46bf-88d5-a87b81108170" type="unittest">
/// A project without items says how to make the first: `/` opens a Markdown document an
/// item may be in and `n` makes the item there, which an empty file says in its place;
/// without such a document, `c`.
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn the_first_item_of_a_project() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let open = || {
        let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
        App::new(ws, None).unwrap()
    };
    assert_eq!(open().status, "no items yet: press c to create one");
    std::fs::write(d.path().join("blank.md"), "").unwrap();
    std::fs::write(d.path().join("horn.md"), "# Horn\n").unwrap();
    let mut app = open();
    assert_eq!(
        app.status,
        "no items yet: / opens a document, n makes an item in it"
    );
    app.open_document("blank.md");
    assert!(screen(&app, 70, 30).contains("Nothing here yet: n makes an item"));
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "horn");
    press(&mut app, KeyCode::Enter);
    screen(&app, 120, 30);
    press(&mut app, KeyCode::Char('n'));
    assert!(screen(&app, 70, 30).contains("│at the end of horn.md, under Horn "));
    answer(&mut app, "Sound");
    assert!(
        (app.status).starts_with("created ") && app.status.contains("at the end of horn.md"),
        "{}",
        app.status
    );
    assert!(app.focus.is_some());
}

/// <tyr-item id="9e096f9a-7309-4f22-ba79-b36682c561b3" type="unittest">
/// Move lists the places of the item's own document only, in their order and the core's
/// words, under its headings stepped in by level, opened on the one the item has, marked,
/// also between two texts. What is typed finds a place by its heading, the last under it
/// first and two equal headings by the chapter around them, and by the item beside it, its
/// key or title; words the document does not have find none. Cleared again, the item's own
/// place is chosen. A place under a heading that moved to another line meanwhile is found,
/// and the status says where the item stands. At 70 columns titles are cut, then the
/// heading's middle, never the mark. An obsolete item not shown gives no row, and the place
/// above the first item shown stays.
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn move_under_a_heading() {
    let (d, mut app) = chapters();
    let start = |app: &mut App| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('m'));
    };
    start(&mut app);
    assert_eq!(picker(&app).title, "Move SW-PED-1 to: reqs/pedal.md");
    let long = "What the pedal does while the cart rolls backwards in the rain";
    assert_eq!(
        rows(&app),
        [
            "under Pedal",
            "first under Limits, above its text",
            "▶ under Limits, after its text (here now)",
            "under Tests (in Limits)",
            "under Empty chapter",
            "first under Prose chapter, above its text",
            "under Prose chapter, after its text",
            "before SW-PED-2",
            "under Diagnostics, after SW-PED-2",
            "under Tests (in Diagnostics)",
            &format!("under {long}"),
            "another document…",
        ]
    );
    let heads: Vec<(usize, &str)> = (picker(&app).headers.iter())
        .map(|(i, h)| (*i, h.as_str()))
        .collect();
    assert_eq!(
        heads,
        [
            (0, "Pedal"),
            (1, "  Limits"),
            (3, "    Tests (in Limits)"),
            (4, "  Empty chapter"),
            (5, "  Prose chapter"),
            (7, "  Diagnostics"),
            (9, "    Tests (in Diagnostics)"),
            (10, &format!("  {long}")),
        ]
    );
    let s = screen(&app, 70, 40);
    let row = s.lines().find(|l| l.contains("  under What the")).unwrap();
    assert!(row.contains("…") && row.contains("in the rain│"), "{s}");
    let find = |app: &mut App, text: &str| {
        app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        typed(app, text);
        rows(app)[0].clone()
    };
    for (text, first) in [
        ("prose", "▶ under Prose chapter, after its text"),
        ("first pro", "▶ first under Prose chapter, above its text"),
        ("diag tests", "▶ under Tests (in Diagnostics)"),
        ("SW-PED-2", "▶ under Diagnostics, after SW-PED-2"),
        ("before sw-ped-2", "▶ before SW-PED-2"),
        ("first diag", "▶ before SW-PED-2"),
        ("item 4", "▶ under Diagnostics, after SW-PED-2"),
        // Its letters stand in the prose chapter's row, in that order, but no such word.
        ("case", "▶ another document…"),
        ("sys", "▶ another document…"),
    ] {
        assert_eq!(find(&mut app, text), first, "{text}");
    }
    find(&mut app, "");
    assert_eq!(rows(&app)[2], "▶ under Limits, after its text (here now)");
    find(&mut app, "diag tests");
    let file = d.path().join("reqs/pedal.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("Only words.\n\n", "", 1)).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(
        (app.status).starts_with("moved SW-PED-1 under Tests (in Diagnostics), reqs/pedal.md:"),
        "{}",
        app.status
    );
    assert_eq!(focused_key(&app), "SW-PED-1");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.find("SW-PED-1").unwrap() > text.find("SW-PED-2").unwrap());
    start(&mut app);
    answer(&mut app, "before SW-PED-2");
    assert!(
        (app.status).starts_with("moved SW-PED-1 before SW-PED-2, reqs/pedal.md:"),
        "{}",
        app.status
    );

    // Between two texts; a long title; an obsolete item beside.
    let item = |n: u32, title: &str, more: &str| {
        format!(
            "<tyr-item id=\"{n}aaaaaaa-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-PED-{}\" asil=\"B\"{more}>\n\n### {title}\n\nIt holds.\n\n</tyr-item>\n\n",
            n - 2
        )
    };
    let title = "The pedal springs back within half a second in frost";
    let text = format!(
        "## Limits\n\nHow far.\n\n{}How fast.\n\n{}{}{}",
        item(3, "Travel", ""),
        item(4, title, ""),
        item(5, "Old", " obsolete=\"true\""),
        item(6, "Force", ""),
    );
    std::fs::write(&file, &text).unwrap();
    app.rescan().unwrap();
    app.focus_key_for_test("SW-PED-1");
    start(&mut app);
    assert_eq!(
        rows(&app),
        [
            "first under Limits, above its text",
            "▶ under Limits, after its text (here now)",
            "before SW-PED-2",
            "after SW-PED-2",
            "under Limits, after SW-PED-4",
            "another document…",
        ]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "SW-PED-1 is already under Limits, after its text; nothing written"
    );
    app.focus_key_for_test("SW-PED-4");
    start(&mut app);
    // Above the first item shown, where an obsolete one opens the chapter.
    let opens = format!(
        "## Limits\n\n{}{}{}",
        item(5, "Old", " obsolete=\"true\""),
        item(4, title, ""),
        item(6, "Force", ""),
    );
    press(&mut app, KeyCode::Esc);
    std::fs::write(&file, &opens).unwrap();
    app.rescan().unwrap();
    app.focus_key_for_test("SW-PED-4");
    start(&mut app);
    assert_eq!(rows(&app)[0], "before SW-PED-2", "{:?}", rows(&app));
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    let now = std::fs::read_to_string(&file).unwrap();
    let at = |k: &str| now.find(k).unwrap();
    assert!(at("SW-PED-3") < at("SW-PED-4") && at("SW-PED-4") < at("SW-PED-2"));
    std::fs::write(&file, &text).unwrap();
    app.rescan().unwrap();
    app.focus_key_for_test("SW-PED-4");
    start(&mut app);
    // Its own place is named by the obsolete item it stands after.
    let own = "▶ under Limits, after SW-PED-3 (here now)";
    assert_eq!(rows(&app)[5], own, "{:?}", rows(&app));
    press(&mut app, KeyCode::Esc);
    let swapped = text.replace(&item(5, "Old", " obsolete=\"true\""), "");
    std::fs::write(&file, swapped).unwrap();
    app.rescan().unwrap();
    app.focus_key_for_test("SW-PED-4");
    start(&mut app);
    let s = screen(&app, 70, 40);
    let row = s.lines().find(|l| l.contains("(here now)")).unwrap();
    assert!(
        row.contains("after SW-PED-2  The pedal") && row.contains("…  (here now)"),
        "{s}"
    );
    assert_eq!(
        std::fs::read_to_string(&file)
            .unwrap()
            .matches("<tyr-item")
            .count(),
        3
    );
}

/// Choose the first of a list with nothing chosen, such as a link's targets.
fn take_first(app: &mut App) {
    assert!(picker(app).unchosen);
    press(app, KeyCode::Down);
    press(app, KeyCode::Enter);
}

/// The open question of a wizard: its title, what is typed or chosen, and its error.
fn question(app: &App) -> (String, String, Option<String>) {
    let Mode::Wizard(w) = &app.mode else {
        panic!("no wizard: {}", app.status)
    };
    let (title, value) = match &w.prompt {
        app::Prompt::Pick(p) => (
            p.title.clone(),
            p.current().map(|o| o.value.clone()).unwrap_or_default(),
        ),
        app::Prompt::Input(i) => (i.title.clone(), i.value.clone()),
        app::Prompt::Look(_) => panic!("what would change is shown"),
    };
    (title, value, w.error.clone())
}

/// <tyr-item id="8efe9cd3-7235-4eed-b329-7973b99c6dc9" type="unittest">
/// An error keeps the answers for a new item: a key that is taken, or not of the model's
/// form, is refused at its own question, which stays open with the next free key, or what
/// was typed, and the reason, whole at 70 columns, until something is typed; a write that fails (the lock
/// held by another) reopens the last question with the reason, and Enter there writes the
/// item with its title. Esc cancels everything and says that nothing was written.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn an_error_keeps_the_answers_for_a_new_item() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&file).unwrap();
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-1");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "My long typed title");
    for (key, why) in [
        (
            "SW-BRK-2",
            "field 'key' must be unique, but 'SW-BRK-2' is already used by",
        ),
        ("brake 3", "field 'key': "),
    ] {
        answer(&mut app, key);
        let (title, value, error) = question(&app);
        // A taken key gives way to the next free one.
        let now = if key == "SW-BRK-2" { "SW-BRK-3" } else { key };
        assert_eq!((title.as_str(), value.as_str()), ("New sw_req: Key", now));
        assert!(
            error.as_ref().is_some_and(|e| e.starts_with(why)),
            "{error:?}"
        );
        let s = screen(&app, 70, 30);
        assert!(
            s.contains("field 'key'") && s.contains("esc: cancel"),
            "{s}"
        );
        press(&mut app, KeyCode::Backspace);
        assert_eq!(question(&app).2, None);
    }
    answer(&mut app, "SW-BRK-7");
    let asil = "New sw_req: Asil";
    assert!(question(&app).0.starts_with(asil), "{:?}", question(&app));
    answer(&mut app, "C");
    let link = "New sw_req: refines link";
    assert_eq!(question(&app).0, link);
    typed(&mut app, "SYS-BRK-2");
    app.lock_wait = std::time::Duration::from_millis(100);
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert!(
        title == link && value.starts_with("90d90628"),
        "{title} {value}"
    );
    assert!(error.is_some_and(|e| e.contains("write lock")));
    let s = screen(&app, 70, 30);
    assert!(
        s.contains("│lock for the ") && s.contains("│after SW-BRK-1 "),
        "{s}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    drop(held);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("created SW-BRK-7 after SW-BRK-1, "),
        "{}",
        app.status
    );
    let now = std::fs::read_to_string(&file).unwrap();
    assert!(now.contains("My long typed title"), "{now}");

    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Another");
    answer(&mut app, "SW-BRK-7");
    assert!(question(&app).2.is_some());
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), now);
}

/// A project whose items may go without a key, in a field named `ref` beside a derived
/// unique field; keys with two prefixes, and a document without items.
fn optional_keys() -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
    write(
        "tyr-model.yaml",
        concat!(
            "items:\n",
            "  - name: req\n    files: [markdown]\n    fields:\n",
            "      - {name: full, type: string, unique: true, derive: '{ref}/{part}'}\n",
            "      - {name: ref, type: {type: pattern, regex: '[A-Z]+-\\d+'}, unique: true, show: true}\n",
            "      - {name: part, type: string}\n",
            "links:\n  - {name: refines, from: [req], to: [req]}\n",
        ),
    );
    let item = |n: u32, key: &str| {
        format!(
            "<tyr-item id=\"{n}aaaaaaa-0000-4000-8000-000000000000\" type=\"req\">\n\n### Item {n}\n\n<tyr-field name=\"ref\">{key}</tyr-field>\n</tyr-item>\n\n"
        )
    };
    write(
        "pedal.md",
        &format!("# Pedal\n\n{}{}", item(1, "PED-1"), item(2, "PED-2")),
    );
    write("lamp.md", &format!("# Lamp\n\n{}", item(3, "LMP-7")));
    write(
        "horn.md",
        "# Horn\n\nThe horn shall sound.\n\nThe horn shall stop.\n",
    );
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, Some("PED-1")).unwrap();
    (d, app)
}

/// <tyr-item id="8ec24ef2-7167-482d-885c-0d41b9484f55" type="unittest">
/// A key that is optional is asked for all the same, by `n` and `c`, though it has
/// another name and stands after a derived unique field: filled in with the next free one
/// after the neighbour's prefix (that of the file chosen for `c`), the question saying,
/// at 160 and 70 columns, that empty means no key. Enter writes it; emptied, none is
/// written.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn an_optional_key_is_asked_for() {
    let (d, mut app) = optional_keys();
    let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Pedal travel");
    let asked = |value: &str| ("New req: Ref".to_string(), value.to_string(), None);
    assert_eq!(question(&app), asked("PED-3"));
    for w in [160, 70] {
        let s = screen(&app, w, 30);
        assert!(s.contains("empty: no key"), "{s}");
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created PED-3"), "{}", app.status);
    assert!(read("pedal.md").contains("<tyr-field name=\"ref\">PED-3</tyr-field>"));

    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Pedal feel");
    assert_eq!(question(&app), asked("PED-4"));
    answer(&mut app, "");
    assert!(app.status.starts_with("created "), "{}", app.status);
    let it = app.ws.item_ref(app.focus.unwrap());
    assert_eq!(it.title, "Pedal feel");
    assert!(it.raw_fields.iter().all(|f| f.name != "ref"), "{it:?}");
    let without = it.short_id().to_string();

    // Beside an item without a key: numbered like the one above it.
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Pedal light");
    assert_eq!(question(&app), asked("PED-4"), "after {without}");
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('c'));
    answer(&mut app, "req refines");
    answer(&mut app, "lamp.md");
    answer(&mut app, "Lamp glow");
    assert_eq!(question(&app), asked("LMP-8"));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created LMP-8"), "{}", app.status);
}

/// <tyr-item id="efceaf19-a94d-4e12-937f-2d2792f3e25b" type="unittest">
/// Making items of a document's text asks for an optional key too: the next free one for
/// one item, `#` counting up for several, and emptied, the items get none.
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn an_optional_key_for_a_documents_text() {
    let (d, mut app) = optional_keys();
    let choose = |app: &mut App, both: bool| {
        app.open_document("horn.md");
        screen(app, 120, 40);
        press(app, KeyCode::Char('V'));
        press(app, KeyCode::Char('j'));
        if both {
            press(app, KeyCode::Char('J'));
        }
        press(app, KeyCode::Char('c'));
        while !question(app).0.starts_with("Ref") {
            if question(app).0 == "Make" {
                typed(app, "per paragraph");
            }
            press(app, KeyCode::Enter);
        }
    };
    // No req in the file: the prefix most of them have.
    choose(&mut app, false);
    assert_eq!(question(&app).1, "PED-3");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    choose(&mut app, true);
    assert_eq!(question(&app).1, "PED-#");
    let s = screen(&app, 70, 30);
    assert!(s.contains("empty: no key"), "{s}");
    answer(&mut app, "");
    assert_eq!(question(&app).0, "Make 2 items?");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("made "), "{}", app.status);
    let text = std::fs::read_to_string(d.path().join("horn.md")).unwrap();
    assert_eq!(text.matches("<tyr-item ").count(), 2, "{text}");
    assert!(!text.contains("ref"), "{text}");
}

/// <tyr-item id="653cf642-2b30-4483-8f14-f854a78d7714" type="unittest">
/// A key taken by another writer after it was suggested is refused at its own question,
/// not the last, with the next free one filled in and the reason; Enter there writes the
/// item with the title before it and the choice after it, neither asked again. A write
/// that then fails for another reason reopens the last question, with that choice still
/// made. A required key left empty is refused at its question too.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn a_key_taken_meanwhile_is_asked_again() {
    let (d, mut app) = example();
    let sw = "requirements/software/brake-sw.md";
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-1");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Hold on a slope");
    answer(&mut app, "");
    let (title, _, error) = question(&app);
    assert_eq!(title, "New sw_req: Key");
    assert_eq!(
        error.as_deref(),
        Some("field 'key' is required: give it a value")
    );
    answer(&mut app, "SW-BRK-3");
    answer(&mut app, "C");
    press(&mut app, KeyCode::Down);
    let args = tyr_core::api::create::CreateArgs {
        item_type: "sw_req".into(),
        file: Some(sw.into()),
        title: Some("Theirs".into()),
        fields: vec!["key=SW-BRK-3".into(), "asil=B".into()],
        ..Default::default()
    };
    let other = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    tyr_core::api::create::run(&other, &args).unwrap();
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert_eq!(
        (title.as_str(), value.as_str()),
        ("New sw_req: Key", "SW-BRK-4")
    );
    let error = error.unwrap();
    assert!(
        error.contains("'SW-BRK-3' is already used by")
            && error.ends_with("the next free is SW-BRK-4"),
        "{error}"
    );
    app.lock_wait = std::time::Duration::from_millis(100);
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert!(error.is_some_and(|e| e.contains("write lock")));
    assert_eq!(title, "New sw_req: refines link");
    let first = value;
    drop(held);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created SW-BRK-4"), "{}", app.status);
    let it = app.ws.item_ref(app.focus.unwrap());
    assert_eq!(it.title, "Hold on a slope");
    assert_eq!(it.fields["asil"], "C");
    assert_eq!(it.links[0].target, first);
}

/// <tyr-item id="30cf8dc1-cd90-4388-b579-a5e64abe4c5d" type="unittest">
/// Making items of a document's text, a key that is taken, or one key for two items, is
/// refused at the key's question, which stays open with the reason.
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn a_taken_key_for_a_documents_text_is_asked_again() {
    let (d, mut app) = example();
    let file = "requirements/software/legacy.md";
    let text = "# Legacy\n\nThe lamp shall light.\n\nThe horn shall sound.\n";
    std::fs::write(d.path().join(file), text).unwrap();
    app.reload().unwrap();
    app.open_document(file);
    let choose = |app: &mut App, both: bool| {
        screen(app, 120, 40);
        press(app, KeyCode::Char('V'));
        press(app, KeyCode::Char('j'));
        if both {
            press(app, KeyCode::Char('J'));
        }
        press(app, KeyCode::Char('c'));
        while !question(app).0.starts_with("Key") {
            if question(app).0 == "Make" {
                typed(app, "per paragraph");
            }
            press(app, KeyCode::Enter);
        }
    };
    choose(&mut app, false);
    answer(&mut app, "SW-BRK-1");
    let (title, value, error) = question(&app);
    assert_eq!(
        (title.as_str(), value.as_str()),
        ("Key (sw_req)", "SW-BRK-3")
    );
    assert!(error.is_some_and(|e| e.contains("must be unique")));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    press(&mut app, KeyCode::Esc);
    choose(&mut app, true);
    answer(&mut app, "SW-BRK-8");
    let (_, _, error) = question(&app);
    assert_eq!(
        error.as_deref(),
        Some("each of the 2 items needs its own key: end it with #, which counts up")
    );
    answer(&mut app, "SW-BRK-#");
    assert!(question(&app).0.starts_with("Asil"));
}

/// <tyr-item id="80beded3-f00b-458f-a55c-1c42556b309c" type="unittest">
/// A new child's file outside the project, or where its type may not be, is refused at the
/// question for the file, and the questions name the item it is made for. A long title of
/// wide characters shows whole at 70 columns, and on a low terminal the reason shows before
/// the place. A link refused after the item is written is an error that keeps the new item.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_childs_file_is_checked_at_its_question() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(question(&app).0, "New item downstream of SYS-BRK-1");
    answer(&mut app, "sw_req refines");
    assert_eq!(question(&app).0, "New sw_req: file");
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    for (file, why) in [
        ("../../zz.md", "outside the project"),
        (
            "requirements/system/brake.md",
            "sw_req items may not be in requirements/system/brake.md (allowed: requirements/software/",
        ),
        ("", "no file given"),
    ] {
        answer(&mut app, file);
        let (title, value, error) = question(&app);
        assert_eq!(
            (title.as_str(), value.as_str()),
            ("New sw_req: another file", file)
        );
        assert!(error.as_ref().is_some_and(|e| e.contains(why)), "{error:?}");
    }
    answer(&mut app, "requirements/software/new.md");
    let wide = "漢".repeat(35);
    typed(&mut app, &wide);
    let s = screen(&app, 70, 30);
    assert_eq!(s.matches('漢').count(), 35, "{s}");
    let said = "in requirements/software/new.md,";
    assert!(s.contains(said) && s.contains('█'), "{s}");
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "SW-BRK-1");
    let s = screen(&app, 70, 8);
    assert!(
        s.contains("SW-BRK-3█") && s.contains("must be unique"),
        "{s}"
    );
    answer(&mut app, "SW-BRK-9");
    typed(&mut app, "B");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .starts_with("created SW-BRK-9 at the end of new.md, "),
        "{}",
        app.status
    );

    press(&mut app, KeyCode::Char('c'));
    let Mode::Wizard(w) = app.mode.clone() else {
        panic!("no wizard")
    };
    press(&mut app, KeyCode::Esc);
    let args = tyr_core::api::create::CreateArgs {
        item_type: "sw_req".into(),
        file: Some("requirements/software/brake-sw.md".into()),
        title: Some("Written".into()),
        fields: vec!["key=SW-BRK-10".into(), "asil=B".into()],
        ..Default::default()
    };
    let made = tyr_core::api::create::run(&app.ws, &args).unwrap();
    assert!(app.after_create(&w, &made, Some("nolink".into())).is_err());
    assert_eq!(focused_key(&app), "SW-BRK-10");
}

/// <tyr-item id="100fe20a-4fda-41ba-87cd-eefc01c5703b" type="unittest">
/// `/` lists and opens a document that holds only references and lists; there `n` on an item
/// it lists says after which item, and in which file, the new one goes.
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn go_to_opens_a_document_of_references() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "overview.md");
    press(&mut app, KeyCode::Enter);
    let open = app.doc.as_ref().map(|d| d.doc.file.clone());
    assert_eq!(open.as_deref(), Some("requirements/overview.md"));
    let listed = app.focus.expect("an item it lists");
    let it = app.ws.item_ref(listed);
    let place = format!("after {} in {}", app.ws.summary_ref(listed).name(), it.file);
    press(&mut app, KeyCode::Char('n'));
    let s = screen(&app, 160, 40);
    assert!(s.contains(&place), "{place}: {s}");
}

/// <tyr-item id="4d26c4c0-90fb-44a1-8939-bd3416a5d07d" type="unittest">
/// A write in the terminal UI whose lock cannot be taken writes nothing and keeps what was
/// typed: the question stays open with the answer and the reason, also at 70 columns;
/// Enter writes it once the lock can be taken.
/// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_without_its_lock_keeps_the_answers() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&file).unwrap();
    // A directory in the lock file's place: it cannot be opened.
    let lock = tyr_core::lock::runtime_dir().unwrap().join(format!(
        "{}.lock",
        tyr_core::lock::root_key(&app.ws.project().model.root)
    ));
    std::fs::create_dir(&lock).unwrap();
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-1");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "My long typed title");
    answer(&mut app, "SW-BRK-7");
    answer(&mut app, "C");
    typed(&mut app, "SYS-BRK-2");
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert!(
        title == "New sw_req: refines link" && value.starts_with("90d90628"),
        "{title} {value}"
    );
    let error = error.unwrap();
    assert!(
        error.starts_with("nothing written, no write lock: cannot open ")
            && error.contains("set `TYR_RUNTIME_DIR` to a private directory"),
        "{error}"
    );
    let s = screen(&app, 70, 40);
    assert!(
        s.contains("nothing written") && s.contains("› SYS-BRK-2█"),
        "{s}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    std::fs::remove_dir(&lock).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created SW-BRK-7"), "{}", app.status);
    let now = std::fs::read_to_string(&file).unwrap();
    assert!(now.contains("My long typed title"), "{now}");
}

/// <tyr-item id="5dd55969-9ed8-45a6-9943-9ce899afae70" type="unittest" runs_on="linux, macos">
/// SIGTERM sets the terminal UI's flag to quit instead of ending the process, and the wait for
/// a key ends with it, long before the time it may take.
/// <tyr-link type="verifies" target="cec5fdc0-7dff-47ef-9dac-4df4329645c0"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn sigterm_asks_the_ui_to_quit() {
    use std::sync::atomic::Ordering;
    let stop = stop_on_sigterm();
    assert!(!stop.load(Ordering::Relaxed));
    signal_hook::low_level::raise(signal_hook::consts::SIGTERM).unwrap();
    assert!(stop.load(Ordering::Relaxed));
    let mut looks = 0;
    let none = |_| {
        looks += 1;
        Ok(false)
    };
    let hour = std::time::Duration::from_secs(3600);
    assert!(!event_within(hour, &stop, none).unwrap());
    assert_eq!(looks, 1);
}

/// <tyr-item id="c7ffff8d-a043-4bad-81fa-cb7ee3ffbe69" type="unittest">
/// What a write cut off left is in the status line when the terminal UI starts and, beside
/// what it did, after the next write, in full at 100 columns, and then no more.
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_cut_off_is_said_in_the_status_line() {
    let (d, mut app) = example();
    let note = tyr_core::lock::cut_off::note_of(d.path()).unwrap();
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    let text = concat!(
        "{\"write\":1,\"pid\":1,\"what\":\"tyr move A-1 --to b.md\"}\n",
        "{\"path\":\"requirements/new.md\",\"was\":null,\"now\":\"00\"}\n",
        "{\"path\":\"src/gone.rs\",\"was\":\"00\",\"now\":null}\n",
    );
    std::fs::write(&note, text).unwrap();
    let left = "warning: the last write (tyr move A-1 --to b.md) was cut off: src/gone.rs is \
                written, requirements/new.md is not; ";
    app.look_at_cut_off();
    assert!(app.status.starts_with(left), "{}", app.status);
    app.status.clear();
    for says in [true, false] {
        app.focus = app
            .ws
            .resolve("SW-BRK-1")
            .ok()
            .map(tyr_core::graph::ItemRef::local);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::Enter);
        assert!(app.status.contains("SW-BRK-1 is "), "{}", app.status);
        assert_eq!(app.status.starts_with(left), says, "{}", app.status);
        // Drawn too, whatever else the write says: what to do is at its end.
        let s = screen(&app, 100, 30);
        assert_eq!(s.contains("finish the change or undo"), says, "{s}");
    }
    assert!(!note.exists());
    app.status.clear();
    app.look_at_cut_off();
    assert_eq!(app.status, "");
}

/// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a08" type="unittest">
/// Impact against a tag follows the tag when it is moved, also one in a folder; and a commit made
/// while Impact is computed, at the start, after a file changed or after the history did,
/// is noticed at the next look. Git is asked once where the repository is, and nothing is
/// watched without version control.
/// <tyr-link type="verifies" target="54fe6f2f-6a55-4bef-a6f7-04de25662adb"></tyr-link>
/// </tyr-item>
#[test]
fn impact_follows_the_history() {
    let (_d, mut app) = example();
    assert!(!app.files_changed() && !app.history_changed());

    let Some((d, mut app)) = with_history() else {
        return;
    };
    let p = d.path().to_path_buf();
    let tick = || std::thread::sleep(std::time::Duration::from_millis(20));
    let changes = |app: &App| app.impact.as_ref().unwrap().changes();
    assert!(git(&p, &["commit", "-qam", "Third"]));
    assert!(git(&p, &["tag", "release/v1"]));
    app.reload().unwrap();
    app.set_impact_base(Some("release/v1".into())).unwrap();
    assert_eq!(changes(&app), 0);
    assert!(!app.files_changed());
    tick();
    assert!(git(&p, &["tag", "-f", "release/v1", "HEAD~1"]));
    assert!(app.files_changed(), "a moved tag");
    assert_eq!(changes(&app), 1);
    app.set_impact_base(None).unwrap();
    assert!(!app.files_changed());

    // The uncommitted change is committed as soon as Impact was read.
    let commits = |n: usize| {
        let p = p.clone();
        super::impact::AFTER_COMPUTE.set(Some(Box::new(move || {
            tick();
            let message = format!("Meanwhile {n}");
            assert!(git(&p, &["commit", "-q", "--allow-empty", "-am", &message]));
        })));
    };
    let noticed = |app: &mut App, when: &str| {
        assert!(app.files_changed(), "a commit {when}");
        assert!(app.status.contains("history changed"), "{}", app.status);
        assert_eq!(changes(app), 0, "{when}");
    };
    let edit = |n: usize| {
        tick();
        let f = p.join("requirements/software/brake-sw.md");
        let text = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, text.replacen("shall", &format!("shall ({n})"), 1)).unwrap();
    };
    edit(1);
    commits(1);
    let s = Workspace::open(&p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(s, None).unwrap();
    assert_eq!(changes(&app), 1);
    noticed(&mut app, "at the start");
    edit(2);
    commits(2);
    assert!(app.files_changed());
    assert!(!app.status.contains("history"), "{}", app.status);
    noticed(&mut app, "after a file changed");
    edit(3);
    assert!(app.files_changed());
    tick();
    assert!(git(&p, &["commit", "-q", "--allow-empty", "-m", "Fourth"]));
    commits(3);
    assert!(app.files_changed());
    noticed(&mut app, "after the history changed");
    assert!(!app.files_changed(), "once");
    assert_eq!(app.watched.asked(), 1);
}

/// <tyr-item id="ca49ec1e-4152-4b91-b406-a11fef415de6" type="unittest">
/// The Model perspective marks the link rule whose links leave the selection on purpose, and
/// no other.
/// <tyr-link type="verifies" target="3add3c17-a60a-458a-97cf-1b7c86f2fbef"></tyr-link>
/// </tyr-item>
#[test]
fn model_marks_links_that_leave_the_selection() {
    let model = concat!(
        "id: p/own\nexternals: [{id: p/x, path: ../x}]\nitems: [{name: order}]\nlinks:\n",
        "  - {name: replaces, from: order, to: 'p/x:req', outside_selection: true}\n",
        "  - {name: needs, from: order, to: 'p/x:req'}\n",
    );
    let (_d, mut app) = small(model, "a.md", "");
    press(&mut app, KeyCode::Char('8'));
    let s = screen(&app, 160, 40);
    let marked: Vec<&str> = (s.lines())
        .filter(|l| l.contains("outside selection"))
        .collect();
    assert!(
        matches!(marked[..], [l] if l.contains("replaces") && !l.contains("needs")),
        "{s}"
    );
}
