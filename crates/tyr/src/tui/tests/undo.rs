//! Tests of Review's `U`, which takes the last review made here back, and of what `R` selects.

use super::groups::{SMALL, edit, open_in, plant, read, test_id, waiting};
use super::*;
use tyr_core::api::Access;
use tyr_core::api::review::{self as core, ReviewArgs, undo};

const TESTS: &str = "tests/a.md";
const CHECKS: &str = "tests/pump/b.md";

fn files(d: &Path) -> [String; 2] {
    [read(d, TESTS), read(d, CHECKS)]
}

/// The test or check whose link is selected, by its number.
fn selected(app: &App) -> usize {
    let l = rev(app).current().expect("a link");
    usize::from_str_radix(&l.item.id[..8], 16).unwrap()
}

fn select(app: &mut App, n: usize) {
    let r = app.rev.as_mut().unwrap();
    let ids: Vec<_> = (r.links.iter())
        .filter(|l| l.item.id == test_id(n))
        .map(|l| (l.link_type.clone(), l.target.id.clone()))
        .collect();
    assert!(r.select_link(&test_id(n), &ids[0].0, &ids[0].1));
    app.load();
}

/// Somebody else reviews, or takes back with `undo`, the links of item `n`.
fn elsewhere(d: &Path, n: usize, undo: bool) {
    let mut ws = Workspace::open(d, Access::ReadWrite).unwrap();
    let items = vec![test_id(n)];
    let args = ReviewArgs {
        items,
        undo,
        ..Default::default()
    };
    core::run(&mut ws, &args).unwrap();
}

/// <tyr-item id="a1a62da6-7d27-4f50-9017-41af0917166b" type="unittest">
/// After `R` the next link below is selected, also where one to the same target was passed over
/// above it, where the marked one was the last of its group or target and where somebody else
/// marked others meanwhile; none is passed over when the marked one's heading or its group goes
/// with it. After the last one the first row is selected.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn the_next_link_below_is_selected() {
    let Some(d) = plant() else { return };
    let d = d.path();
    let mut app = open_in(d, Access::ReadWrite);
    // The value's group by its targets: 16 and 32 to R-0, 17 and 33 to R-1, and so on.
    press(&mut app, KeyCode::Right);
    select(&mut app, 32);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(selected(&app), 17, "not 16, which was passed over");
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(selected(&app), 33);
    // Of a closed group its row.
    select(&mut app, 35);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(rev(&app).small(), Some(1), "{:?}", review_rows(&app));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), 20);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(selected(&app), 21);
    assert!(rev(&app).links.iter().all(|l| l.item.id != test_id(20)));
    // Its last link: the group's row goes too.
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(selected(&app), 22);
    assert_eq!(rev(&app).groups.len(), 1, "{:?}", review_rows(&app));
    press(&mut app, KeyCode::Char('R'));
    assert_eq!((rev(&app).sel, rev(&app).small()), (1, Some(0)));

    // Without the groups, and while others are marked elsewhere.
    edit(d, "tyr-model.yaml", "vcs: git\n", "");
    let mut app = open_in(d, Access::ReadWrite);
    assert!(rev(&app).groups.is_empty());
    select(&mut app, 34);
    for n in [16, 18] {
        elsewhere(d, n, false);
    }
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(selected(&app), 19, "{:?}", review_rows(&app));
    assert_eq!(waiting(d), 2);
}

/// <tyr-item id="5b97b707-90ca-4740-bcff-703a2ace0148" type="unittest">
/// `U` takes the last review made here back, then the one before it, a group marked at once in
/// one step: the files are byte for byte as before each, the links are selected, the status names
/// what was taken back and the count of marked ones goes down. It does so with an empty list, in
/// a narrowed one that does not show the link, which it says, and after the project was read
/// again. With none left it says so. The footer names the key while there is one.
/// <tyr-link type="verifies" target="e84c12c0-8775-453a-b0e5-d5e5a953dae2"></tyr-link>
/// </tyr-item>
#[test]
fn the_last_review_is_taken_back() {
    let Some(d) = plant() else { return };
    let d = d.path();
    let mut app = open_in(d, Access::ReadWrite);
    assert!(!screen(&app, 250, 30).contains("U take back"));
    press(&mut app, KeyCode::Char('U'));
    assert_eq!(app.status, undo::NONE_LEFT);

    let first = files(d);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('R'));
    let second = files(d);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('R'));
    press(&mut app, KeyCode::Enter);
    let third = files(d);
    assert_eq!((app.marked, waiting(d)), (8, 3));
    while !rev(&app).links.is_empty() {
        match rev(&app).small() {
            Some(_) => {
                press(&mut app, KeyCode::Right);
                press(&mut app, KeyCode::Down);
            }
            None => press(&mut app, KeyCode::Char('R')),
        }
    }
    assert!(
        app.status
            .ends_with("nothing left to review; U takes it back")
    );
    app.status.clear();
    assert!(screen(&app, 250, 30).contains("U take back"));

    press(&mut app, KeyCode::Char('U'));
    assert_eq!(
        app.status,
        "took back 00000016 verifies → R-6: it waits again (suspect)"
    );
    assert_eq!(selected(&app), 22);
    press(&mut app, KeyCode::Char('U'));
    press(&mut app, KeyCode::Char('U'));
    assert_eq!((files(d), app.marked), (third, 8));
    // The group whole, its row selected, closed.
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('U'));
    assert_eq!(app.status, "took back 7 reviews: the links wait again");
    assert_eq!((files(d), app.marked), (second, 1));
    assert_eq!(rev(&app).small(), Some(0), "{:?}", review_rows(&app));
    assert_eq!(
        review_rows(&app)[..2],
        [SMALL, "> priority: high → essential 7"]
    );

    // Narrowed to where it is not.
    press(&mut app, KeyCode::Char('f'));
    while !matches!(app.mode, Mode::Browse) {
        typed(&mut app, "pump");
        press(&mut app, KeyCode::Enter);
    }
    assert!(rev(&app).narrow.is_some(), "{}", app.status);
    press(&mut app, KeyCode::Char('U'));
    assert_eq!(
        app.status,
        "took back 00000010 verifies → R-0: it waits again (suspect), not among the links shown"
    );
    assert_eq!(app.perspective, super::super::app::Perspective::Review);
    assert_eq!((files(d), app.marked, waiting(d)), (first, 0, 11));
    press(&mut app, KeyCode::Char('U'));
    assert_eq!(app.status, undo::NONE_LEFT);
}

/// <tyr-item id="befb4cb8-be87-4aec-96ff-d7ced952de35" type="unittest">
/// `U` changes only the mark made here: with another mark in the file, made by somebody else
/// since, nothing is written, the status gives the command, and the next `U` is about the review
/// before that, as is said. So it is with one taken back elsewhere. While the target's file
/// holds a merge conflict the mark is kept: `U` takes it back once that is resolved. An `R` that
/// only asked to look again marked nothing, so `U` leaves the links alone; in a read-only
/// session nothing is written.
/// <tyr-link type="verifies" target="e84c12c0-8775-453a-b0e5-d5e5a953dae2"></tyr-link>
/// </tyr-item>
#[test]
fn only_the_mark_made_here_is_taken_back() {
    let Some(d) = plant() else { return };
    let d = d.path();
    let mut app = open_in(d, Access::ReadWrite);
    press(&mut app, KeyCode::Right);
    for n in [16, 17, 18, 19] {
        select(&mut app, n);
        press(&mut app, KeyCode::Char('R'));
        assert!(app.status.starts_with("reviewed"), "{}", app.status);
    }
    // R-3 changed, and somebody reviewed 19 for it.
    edit(d, "reqs.md", "Close valve 3", "Close the valve 3");
    elsewhere(d, 19, false);
    let now = files(d);
    press(&mut app, KeyCode::Char('U'));
    assert!(
        app.status.contains(
            "00000013 verifies → R-3 has another mark than the one made here: \
             `tyr review 00000013 --to R-3 --link verifies --undo` takes that back; \
             U again takes back the review before it"
        ),
        "{}",
        app.status
    );
    assert_eq!(files(d), now);
    // The one before it: taken back elsewhere.
    elsewhere(d, 18, true);
    let now = files(d);
    press(&mut app, KeyCode::Char('U'));
    assert!(app.status.contains("R-2 waits already"), "{}", app.status);
    assert_eq!(files(d), now);

    // Kept over a conflict.
    let reqs = read(d, "reqs.md");
    let conflict = "<<<<<<< ours\n### Close valve 1\n=======\n### Close it\n>>>>>>> theirs";
    edit(d, "reqs.md", "### Close valve 1", conflict);
    for _ in 0..2 {
        press(&mut app, KeyCode::Char('U'));
        assert!(
            app.status.contains("unresolved merge conflict"),
            "{}",
            app.status
        );
        assert_eq!(files(d), now);
    }
    std::fs::write(d.join("reqs.md"), &reqs).unwrap();
    press(&mut app, KeyCode::Char('U'));
    assert!(
        app.status.contains("took back 00000011 verifies → R-1"),
        "{}",
        app.status
    );
    assert_eq!(selected(&app), 17);

    // Its target changed while it is shown: the first R marks nothing.
    edit(d, "reqs.md", "Close valve 1", "Close the valve 1");
    assert!(app.files_changed());
    app.load();
    let now = files(d);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(app.status, core::changed_shown("R-1"));
    assert_eq!(files(d), now);
    press(&mut app, KeyCode::Char('U'));
    assert!(
        app.status.contains("took back 00000010 verifies → R-0"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Char('U'));
    assert_eq!(app.status, undo::NONE_LEFT);

    let mut app = open_in(d, Access::ReadOnly);
    let now = files(d);
    press(&mut app, KeyCode::Char('U'));
    assert!(app.status.contains("read-only"), "{}", app.status);
    assert_eq!(files(d), now);
}
