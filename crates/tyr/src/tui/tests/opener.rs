//! Opened as another project's external (`tyr --project ID tui`): what that project's model says of
//! this one while the terminal UI runs.

use super::*;
use tyr_core::api::{Access, Home};

const EXT: &str = "tyr/brake-customer-reqs";
const FILE: &str = "../brake-customer-reqs/requirements/customer.md";

struct Opened {
    d: Example,
    plain: String,
}

impl Opened {
    fn new() -> Opened {
        let (d, _) = example();
        let plain = std::fs::read_to_string(d.path().join("tyr-model.yaml")).unwrap();
        Opened { d, plain }
    }

    fn app(&self, access: Access) -> App {
        let there = self.d.path().parent().unwrap().join("brake-customer-reqs");
        let home = Home {
            dir: self.d.path().to_path_buf(),
            vcs: None,
            id: EXT.into(),
            read_only: None,
        };
        let ws = Workspace::open(&there, access).unwrap();
        App::new(ws.with_home(Some(home)), Some("CUS-BRK-1")).unwrap()
    }

    /// The opening project's model with `with` in place of the entry's path.
    fn save(&self, with: &str) {
        let path = "    path: ../brake-customer-reqs\n";
        assert!(self.plain.contains(path));
        let text = self.plain.replace(path, with);
        std::fs::write(self.d.path().join("tyr-model.yaml"), text).unwrap();
    }

    fn mark(&self) {
        self.save("    path: ../brake-customer-reqs\n    readonly: true\n");
    }

    fn unmark(&self) {
        self.save("    path: ../brake-customer-reqs\n");
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.d.path().join(FILE)).unwrap()
    }
}

fn read_only(app: &App) -> bool {
    screen(app, 120, 30)
        .lines()
        .next()
        .unwrap()
        .contains("read-only")
}

/// The question for a new title of the item in focus, `more` typed at its end.
fn retitle(app: &mut App, more: &str) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char('T'));
    typed(app, more);
}

/// <tyr-item id="6f4aa44e-ceda-4838-9610-535aed67b9d4" type="unittest">
/// Opened with `--project`, the terminal UI follows the mark of the project that opened it: at a
/// look the header says read-only and the status line why, a key that would write says it too, and
/// taken away the next key writes, with no look between. A write whose question was open when the
/// mark was saved is refused under the write lock, changes nothing and keeps the text typed; so
/// where the entry is gone, names another folder, or the model can't be read. With `--readonly`
/// nothing of that lets it write.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// <tyr-link type="verifies" target="62617420-e9b0-4808-8770-831024989675"></tyr-link>
/// </tyr-item>
#[test]
fn the_mark_of_the_opening_project_is_followed() {
    let o = Opened::new();
    let mut app = o.app(Access::ReadWrite);
    assert!(!app.look_at_opener() && !read_only(&app));
    retitle(&mut app, " one");
    press(&mut app, KeyCode::Enter);
    assert!(o.text().contains(" one\n"), "{}", app.status);

    // Seen at a look; then the key alone finds it gone.
    o.mark();
    assert!(app.look_at_opener() && read_only(&app));
    assert!(app.status.contains("`readonly: true`"), "{}", app.status);
    assert!(!app.look_at_opener());
    press(&mut app, KeyCode::Char('a'));
    assert!(matches!(app.mode, Mode::Browse) && app.status.contains("`readonly: true`"));
    o.unmark();
    retitle(&mut app, " two");
    press(&mut app, KeyCode::Enter);
    assert!(
        !read_only(&app) && o.text().contains(" two\n"),
        "{}",
        app.status
    );

    // Saved while the question is open: refused, what is typed stays.
    let was = o.text();
    let refusals = [
        (
            "    path: ../brake-customer-reqs\n    readonly: true\n",
            "`readonly: true`",
        ),
        ("    path: ../elsewhere\n", "start tyr again"),
        (
            "    path: ../brake-customer-reqs\n    readonly: maybe\n",
            "can't be read",
        ),
    ];
    for (entry, why) in refusals {
        retitle(&mut app, " three");
        o.save(entry);
        press(&mut app, KeyCode::Enter);
        assert_eq!(o.text(), was, "{entry}");
        let shown = screen(&app, 400, 40);
        assert!(shown.contains(why) && shown.contains(" three"), "{shown}");
        assert!(!matches!(app.mode, Mode::Browse));
        // Allowed again, the same text is written.
        o.unmark();
        if why == "can't be read" {
            press(&mut app, KeyCode::Enter);
            assert!(o.text().contains(" three\n"), "{}", app.status);
        } else {
            press(&mut app, KeyCode::Esc);
        }
    }

    let mut app = o.app(Access::ReadOnly);
    o.mark();
    app.look_at_opener();
    o.unmark();
    app.look_at_opener();
    assert!(
        read_only(&app) && app.status.contains("--readonly"),
        "{}",
        app.status
    );
}
