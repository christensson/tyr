//! The browser app's writes as a person makes them: `tyr webui` and a headless Chrome.
//!
//! **Writes only, and never more than about ten of these**: what goes wrong here loses
//! someone's text, and only all of it together (page, server, disk, a second window) shows
//! it. How a page looks or reads is tested in `crates/tyr-web`.
//!
//! They run in a lane of their own, `cargo xtask verify --web` and CI's job "web UI", and are
//! named as ignored in every other: they need Chrome and a tyr with the browser app built in,
//! and fail without either. By hand: `cargo xtask web --quick`, then
//! `cargo test -p tyr --test browser -- --ignored`.
//!
//! One Chrome serves all of them; each has its own project, server and browser context. A test
//! waits for a state of the page or of a file, never for a time, and is never tried twice.
#![cfg(all(target_os = "linux", feature = "webui"))]

mod chrome;
#[path = "../common/mod.rs"]
mod common;
mod program;

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Stdio};

use chrome::{Chrome, Window};

/// The item pane, the form of a new link and the notices.
const PANE: &str = ".inspector";
const LINK: &str = "[data-form^='link']";
const FIELDS: &str = "[data-form^='fields']";
const TEXT: &str = "[data-form='11111111-1111-4111-8111-111111111111']";
const NOTICES: &str = ".toast-list";

const MODEL: &str = r#"name: Pump
version: 1
id: tyr/pump
items:
  - name: req
    files: [markdown]
    fields:
      - {name: key, type: string, required: true, unique: true, show: true}
      - {name: owner, type: string}
      - {name: until, type: string}
links:
  - {name: refines, from: req, to: req, direction: up, review: true}
"#;

/// The list of the document, of what a query finds.
const SHOWN: &str = r#"<tyr-list>

<tyr-query q='fields.key == "P-1"'>

- [P-1: Start](#start)

</tyr-query>

</tyr-list>

"#;

const REQS: &str = r#"# Pump

<tyr-list>

<tyr-query q='fields.key == "P-1"'>

- [P-1: Start](#start)

</tyr-query>

</tyr-list>

```xml tyr
<tyr-item id="11111111-1111-4111-8111-111111111111" type="req" owner="Ada">
```

## Start

The pump shall start.

```xml tyr
<tyr-field name="key">P-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="22222222-2222-4222-8222-222222222222" type="req">
```

## Stop

The pump shall stop.

```xml tyr
<tyr-field name="key">P-2</tyr-field>
</tyr-item>
```
"#;

/// Starts the server ($1) in the folder it is run in, and ends it and removes the test's folder
/// $2 when its own input ends: when the test is over, or its process has ended.
const KEEPER: &str = r#"
trap : INT TERM HUP
"$1" webui --no-open --port 0 < /dev/null 2> /dev/null &
server=$!
exec > /dev/null
read -r _
kill -9 $server
wait $server
cd / && rm -rf "$2"
"#;

/// A project of its own with a server, both gone when dropped.
struct Served {
    dir: PathBuf,
    keeper: Child,
    login: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        drop(self.keeper.stdin.take());
        let _ = self.keeper.wait();
    }
}

impl Served {
    fn new() -> Served {
        let dir = tempfile::tempdir().unwrap().keep();
        let project = dir.join("pump");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join("tyr-model.yaml"), MODEL).unwrap();
        std::fs::write(project.join("reqs.md"), REQS).unwrap();
        let mut keeper = tyr_core::vcs::command_outside_repository("sh")
            .args(["-c", KEEPER, "sh", common::EXE])
            .arg(&dir)
            .current_dir(&project)
            .env("TYR_BROWSER", "/bin/true")
            .env("BROWSER", "/bin/true")
            .env("TYR_CONFIG", dir.join("no-config.yml"))
            .env("TYR_RUNTIME_DIR", dir.join("runtime"))
            .env("TYR_STATE_DIR", dir.join("state"))
            .env_remove("TYR_PROJECTS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = BufReader::new(keeper.stdout.take().unwrap());
        let mut served = Served {
            dir,
            keeper,
            login: String::new(),
        };
        // Read to its end: a write to a closed pipe would end the server.
        let (tell, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tell.send(line);
            }
        });
        let mut said = String::new();
        while !said.contains("/auth?code=") {
            match lines.recv_timeout(chrome::LIMIT) {
                Ok(line) => said += &format!("{line}\n"),
                Err(e) => panic!("no address from tyr webui ({e}); it said: {said}"),
            }
            assert!(
                !said.contains("has no browser app"),
                "the browser tests need a tyr with the browser app: run `cargo xtask web --quick`"
            );
        }
        // The address to log in at is the last one said.
        let at = said.rfind("http://").unwrap();
        served.login = said[at..].split_whitespace().next().unwrap().to_string();
        served
    }

    fn file(&self) -> PathBuf {
        self.dir.join("pump").join("reqs.md")
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }

    /// Another program changes `from` to `to` in the file, in one step.
    fn change(&self, from: &str, to: &str) {
        let text = self.text();
        assert_eq!(text.matches(from).count(), 1, "{from} in {text}");
        let new = self.dir.join("new");
        std::fs::write(&new, text.replace(from, to)).unwrap();
        std::fs::rename(new, self.file()).unwrap();
    }

    /// A window at `at`, below the project's address, logged in.
    fn window<'a>(&self, chrome: &'a Chrome, at: &str) -> Window<'a> {
        let w = chrome.window(&self.login);
        w.shows("body", "Pump");
        let origin = self.login.split("/auth").next().unwrap();
        w.open(&format!("{origin}/p/tyr/pump/{at}"));
        w
    }
}

/// <tyr-item id="7f38df8c-1051-4d3a-b9cb-12f7230c58ec" type="integrationtest" runs_on="linux">
/// Edit text saves over nothing it hasn't shown: a sentence that another program changed after
/// Save was pressed and before it was written stays, the page says so beside the text typed,
/// and after Keep mine, the refusal is gone and Save writes that.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn a_text_saved_while_the_file_changes() {
    let (s, c) = (Served::new(), Chrome::new());
    let w = s.window(&c, "browse?item=P-1");
    w.press(PANE, "Edit text");
    w.fill(TEXT, "textbox", "Text of P-1", "Mine: it starts at once.");
    let save = w.hold("set", || w.press(TEXT, "Save"));
    s.change("shall start.", "shall start slowly.");
    save.release();
    w.shows(TEXT, "changed outside this window");
    w.shows(TEXT, "Mine: it starts at once.");
    assert!(s.text().contains("shall start slowly.") && !s.text().contains("Mine"));
    w.shows(TEXT, "changed since it was read");
    w.press(TEXT, "Keep mine");
    w.drops(TEXT, "changed since it was read");
    w.press(TEXT, "Save");
    w.file(&s.file(), "the text kept", |t| {
        t.contains("Mine: it starts at once.") && !t.contains("slowly")
    });
}

/// <tyr-item id="df0ae4f2-248f-41b2-b275-93c345a44d95" type="integrationtest" runs_on="linux">
/// Two windows with one field open: the one that saves last is told the other's value and
/// writes nothing, until its reader says which one stands; the refusal goes with that choice.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn a_field_saved_in_two_windows() {
    let (s, c) = (Served::new(), Chrome::new());
    let (one, two) = (
        s.window(&c, "browse?item=P-1"),
        s.window(&c, "browse?item=P-1"),
    );
    // Both open before anything is typed: a form with a draft elsewhere opens as unsaved.
    one.press(PANE, "Edit");
    two.press(PANE, "Edit");
    one.fill(FIELDS, "textbox", "Owner", "Grace");
    two.fill(FIELDS, "textbox", "Owner", "Edsger");
    let save = two.hold("set", || two.press(FIELDS, "Save"));
    one.press(FIELDS, "Save");
    one.file(&s.file(), "the first window's owner", |t| {
        t.contains("owner=\"Grace\"")
    });
    save.release();
    two.shows(FIELDS, "Changed meanwhile to Grace.");
    assert!(s.text().contains("owner=\"Grace\""), "{}", s.text());
    two.shows(FIELDS, "look, then save again");
    two.press(FIELDS, "Keep mine");
    two.drops(FIELDS, "look, then save again");
    two.press(FIELDS, "Save");
    two.file(&s.file(), "the second window's owner", |t| {
        t.contains("owner=\"Edsger\"")
    });
}

/// <tyr-item id="62e667c3-a1c8-4556-9e7f-c035a326691a" type="integrationtest" runs_on="linux">
/// A link to an item that changed after it was chosen is written, and not as reviewed, though
/// the page shows the change by the time Link is pressed. The notice says why.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn a_link_added_after_its_target_changed() {
    let (s, c) = (Served::new(), Chrome::new());
    let w = s.window(&c, "browse?item=P-2");
    w.press(PANE, "Add link");
    w.press(LINK, "Target: Choose an item…");
    w.shows(LINK, "P-1 Start");
    w.enter();
    w.keyboard_on("Link");
    s.change(
        "## Start\n\nThe pump shall start.",
        "## Restart\n\nThe pump shall start twice.",
    );
    w.shows("nav, aside", "Restart");
    w.press(LINK, "Link");
    w.shows(NOTICES, "to be reviewed: it changed since you chose it");
    let text = s.text();
    let link = text.lines().find(|l| l.contains("<tyr-link")).unwrap();
    assert!(
        link.contains("type=\"refines\"") && !link.contains("reviewed"),
        "{link}"
    );
}

/// <tyr-item id="a57cc1af-d97a-47b4-a279-6214481a168c" type="integrationtest" runs_on="linux">
/// Turn back into text says which field goes with the tags and waits for an answer, with the
/// keyboard on Keep; a field set after that answer is not lost: nothing is written, and it is
/// asked about too.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn an_item_turned_back_into_text_after_a_field_was_set() {
    let (s, c) = (Served::new(), Chrome::new());
    let w = s.window(&c, "browse?item=P-1");
    w.press(PANE, "Turn back into text");
    w.shows(PANE, "Owner goes. Turn back into text?");
    w.keyboard_on("Keep");
    assert_eq!(s.text(), REQS);
    let turn = w.hold("delete", || w.press(PANE, "Turn back"));
    s.change("owner=\"Ada\"", "owner=\"Ada\" until=\"May\"");
    turn.release();
    w.shows(NOTICES, "P-1 changed since it was read");
    assert!(s.text().contains("until=\"May\""), "{}", s.text());
    w.press(PANE, "Turn back into text");
    w.shows(PANE, "Owner and Until go. Turn back into text?");
    w.press(PANE, "Turn back");
    w.file(&s.file(), "one item left", |t| {
        t.matches("<tyr-item").count() == 1
    });
    let text = s.text();
    assert!(text.contains("The pump shall start.") && !text.contains("P-1</tyr-field>"));
}

/// <tyr-item id="7cdbfa01-f0db-47fc-b1d4-4fff2a2d44b0" type="integrationtest" runs_on="linux">
/// Remove the list takes the list that was shown, also when another was put in above it, on
/// its line, after the button was pressed.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn a_list_removed_after_one_was_added_above() {
    let (s, c) = (Served::new(), Chrome::new());
    let w = s.window(&c, "doc/reqs.md");
    w.press(".doc", "Remove list…");
    let remove = w.hold("ref", || w.press(".doc", "Remove the list"));
    let above = SHOWN.replace("P-1", "P-2");
    s.change(SHOWN, &format!("{above}{SHOWN}"));
    remove.release();
    w.file(&s.file(), "one list less", |t| {
        t.matches("<tyr-list>").count() == 1
    });
    assert_eq!(s.text(), REQS.replace(SHOWN, &above));
}

/// <tyr-item id="2f8983cc-9017-49f2-b4bd-cc4a3aa94e0f" type="integrationtest" runs_on="linux">
/// `R` in Review marks no text that another put there a moment before: with the new text on the
/// page it writes nothing and says so, and the next `R` marks the link for that text. Pressed
/// at once after a change, whichever the page hears of first, it writes nothing either. After
/// a change made in the same window it marks the link at once.
/// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn a_link_is_not_marked_for_a_text_just_changed() {
    let (s, c) = (Served::new(), Chrome::new());
    s.change(
        "<tyr-field name=\"key\">P-2</tyr-field>\n",
        concat!(
            "<tyr-field name=\"key\">P-2</tyr-field>\n",
            "<tyr-link type=\"refines\" target=\"11111111-1111-4111-8111-111111111111\"/>\n"
        ),
    );
    let w = s.window(&c, "review?item=P-2");
    let (card, again) = (
        ".changed-card",
        "P-1 changed while you read it: look again, then R",
    );
    w.shows(card, "The pump shall start.");
    s.change("shall start.", "shall start twice.");
    w.shows(card, "shall start twice.");
    w.letter('R');
    w.shows(NOTICES, again);
    assert!(!s.text().contains("reviewed="), "{}", s.text());
    w.letter('R');
    w.file(&s.file(), "the link reviewed", |t| t.contains("reviewed="));

    // To be reviewed again, and changed as the key goes down.
    let w = s.window(&c, "review?item=P-2");
    s.change("shall start twice.", "shall start slowly.");
    w.shows(card, "slowly.");
    let w = s.window(&c, "review?item=P-2");
    w.shows(card, "slowly.");
    let before = s.text();
    s.change("shall start slowly.", "shall start at once.");
    w.letter('R');
    w.shows(NOTICES, again);
    assert_eq!(s.text(), before.replace("slowly", "at once"));

    // What this window writes itself asks nothing: the link's own item, in a field that counts.
    w.shows(card, "at once.");
    w.press(PANE, "Edit");
    w.fill(FIELDS, "textbox", "Owner", "Grace");
    w.press(FIELDS, "Save");
    w.shows(".item-card", "Grace");
    w.letter('R');
    w.file(&s.file(), "the link reviewed after an own change", |t| {
        let link = t.lines().find(|l| l.contains("<tyr-link")).unwrap();
        link.contains("reviewed=") && !before.contains(link)
    });
}

/// <tyr-item id="9fe55def-23dd-4bf5-9c9d-ab6f14705d59" type="integrationtest" runs_on="linux">
/// `U` in Review takes the last review made in the window back, and its button does, also with
/// nothing left to review: the file is as before, the link chosen again. Pressed while the
/// answer to `R` is on its way it writes nothing and says so. Where another program wrote
/// another mark since, nothing is written and the notice says how the link stands.
/// <tyr-link type="verifies" target="62b86bb6-866e-44f2-9f3b-74310b0a4e30"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
#[ignore = "lane browser: needs Chrome and the browser app (cargo xtask verify --web)"]
fn a_review_is_taken_back() {
    let (s, c) = (Served::new(), Chrome::new());
    let link = "<tyr-link type=\"refines\" target=\"11111111-1111-4111-8111-111111111111\"/>";
    let p2 = "<tyr-field name=\"key\">P-2</tyr-field>\n";
    s.change(
        &format!("{p2}</tyr-item>\n```\n"),
        &format!(
            "{p2}{link}\n</tyr-item>\n```\n\n```xml tyr\n\
             <tyr-item id=\"33333333-3333-4333-8333-333333333333\" type=\"req\">\n```\n\n\
             ## Rest\n\nThe pump shall rest.\n\n```xml tyr\n\
             <tyr-field name=\"key\">P-3</tyr-field>\n{link}\n</tyr-item>\n```\n"
        ),
    );
    let bare = s.text();
    let marks = |n: usize| move |t: &str| t.matches("reviewed=").count() == n;
    let (list, item) = ("#review-list", ".item-card");
    let w = s.window(&c, "review?item=P-2");
    w.shows(item, "The pump shall stop.");
    w.shows(".changed-card", "The pump shall start.");

    // By its button: `R` and `U` typed at once would be of a word.
    let sent = w.hold("review", || w.press(".changed-card", "Mark reviewed (R)"));
    w.letter('U');
    w.shows(NOTICES, "The last answer is still being written.");
    assert_eq!(s.text(), bare);
    sent.release();
    w.file(&s.file(), "one link reviewed", marks(1));
    w.shows(item, "The pump shall rest.");
    w.shows(NOTICES, "U takes it back");
    let one = s.text();
    w.shows(".changed-card", "The pump shall start.");
    w.letter('R');
    w.file(&s.file(), "both links reviewed", marks(2));
    w.shows(list, "No links to review");

    w.press(list, "Take back (U)");
    w.file(&s.file(), "the last one taken back", marks(1));
    assert_eq!(s.text(), one);
    w.shows(item, "The pump shall rest.");
    w.shows(
        NOTICES,
        "Took back P-3 refines → P-1: it waits again (unreviewed).",
    );

    let mark = one.split("reviewed=\"").nth(1).unwrap();
    let mark = &mark[..mark.find('"').unwrap()];
    s.change(mark, &format!("v2:sha256:{}", "0".repeat(64)));
    let now = s.text();
    w.letter('U');
    w.shows(NOTICES, "P-2 refines → P-1");
    w.shows(NOTICES, "waits already: nothing to take back");
    w.drops(list, "Take back (U)");
    assert_eq!(s.text(), now);
}
