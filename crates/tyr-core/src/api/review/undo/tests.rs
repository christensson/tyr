//! The tests of a review taken back.

use std::path::Path;

use super::*;
use crate::ErrorKind;
use crate::api::Access;
use crate::api::review::tests::{git, item};

const MODEL: &str = "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - name: refines\n    from: req\n    to: req\n    review: true\n  - name: satisfies\n    from: req\n    to: req\n    review: true\n";

/// A project with item 1, linked to item 2, in `a.md`, and items 2 and 3 in files of their own.
struct Project(tempfile::TempDir);

impl Project {
    fn new(vcs: bool, targets: &[usize]) -> Project {
        let p = Project(tempfile::tempdir().unwrap());
        let model = match vcs {
            true => MODEL.to_string(),
            false => MODEL.replace("vcs: git\n", ""),
        };
        p.write("tyr-model.yaml", &model);
        p.write("a.md", &item(1, "One.", targets));
        p.target(2, "Two.");
        p.target(3, "Three.");
        if vcs {
            git(p.dir(), &["init", "-q"]);
        }
        p
    }

    fn dir(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.dir().join(file), text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir().join(file)).unwrap()
    }

    fn target(&self, n: usize, text: &str) {
        self.write(&format!("t{n}.md"), &item(n, text, &[]));
    }

    fn commit(&self) {
        git(self.dir(), &["add", "-A"]);
        git(self.dir(), &["commit", "-qm", "c", "--allow-empty"]);
    }

    fn open(&self) -> Workspace {
        Workspace::open(self.dir(), Access::ReadWrite).unwrap()
    }

    fn run(&self, args: ReviewArgs) -> Result<ReviewResult> {
        super::super::run(&mut self.open(), &args)
    }

    /// Mark item 1's links reviewed, and what the files hold of them then.
    fn mark(&self) -> Vec<Made> {
        let r = self.run(ReviewArgs {
            items: vec!["R-1".into()],
            ..Default::default()
        });
        made(&r.unwrap().links)
    }

    /// Take item 1's reviews back: where each of its links stands then, which the list of what
    /// waits must say too.
    fn undo(&self) -> Vec<String> {
        let r = self.run(ReviewArgs {
            items: vec!["R-1".into()],
            undo: true,
            ..Default::default()
        });
        let links = r.unwrap().links;
        let waits = self.run(ReviewArgs {
            list: true,
            ..Default::default()
        });
        assert_eq!(waits.unwrap().links.len(), links.len(), "a link counts");
        links.into_iter().map(|l| l.state).collect()
    }

    /// The marks in item 1's file, in their order.
    fn marks(&self) -> Vec<String> {
        self.marks_in("a.md")
    }

    fn marks_in(&self, file: &str) -> Vec<String> {
        (self.read(file).split("reviewed=\"").skip(1))
            .map(|t| t.split('"').next().unwrap().to_string())
            .collect()
    }
}

/// <tyr-item id="1171e65f-b28f-4dd6-ac81-184380b9dad8" type="unittest">
/// A review taken back leaves the link waiting, with the mark it had before: of one not
/// committed yet the last commit's, of a committed one the mark before the commit that recorded
/// it, also where the same mark was recorded twice because the target changed and changed back,
/// and where the item or its file moved. Every other byte stays. In a history squashed to one commit, and
/// without version control, the link has no mark afterwards.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn the_mark_before_comes_back() {
    let p = Project::new(true, &[2]);
    let bare = p.read("a.md");
    // Never committed at all, then in no commit yet.
    p.mark();
    assert_eq!(p.undo(), ["unreviewed"]);
    assert_eq!(p.read("a.md"), bare);
    p.commit();
    p.mark();
    assert_eq!(p.undo(), ["unreviewed"]);
    assert_eq!(p.read("a.md"), bare);

    p.mark();
    let one = p.marks();
    let first = p.read("a.md");
    p.commit();
    p.target(2, "Two, otherwise.");
    p.mark();
    let two = p.marks();
    assert_ne!(one, two);
    // Not committed: the last commit's.
    assert_eq!(p.undo(), ["suspect"]);
    assert_eq!(p.read("a.md"), first);
    p.mark();
    p.commit();
    p.commit();
    // Committed: the one before, its item in another file since.
    std::fs::rename(p.dir().join("a.md"), p.dir().join("b.md")).unwrap();
    p.commit();
    assert_eq!(p.undo(), ["suspect"]);
    assert_eq!(p.marks_in("b.md"), one);
    std::fs::rename(p.dir().join("b.md"), p.dir().join("a.md")).unwrap();
    p.write("a.md", &first.replace(&one[0], &two[0]));
    p.commit();

    // The target as it was at first: the same mark recorded once more.
    p.target(2, "Two.");
    p.mark();
    assert_eq!(p.marks(), one);
    assert_eq!(p.undo(), ["suspect"]);
    assert_eq!(p.marks(), two, "of the last commit");
    p.mark();
    p.commit();
    assert_eq!(p.undo(), ["suspect"]);
    assert_eq!(p.marks(), two, "not the first time it was recorded");

    // One commit that brought the item with its mark.
    p.write("a.md", &first);
    git(p.dir(), &["checkout", "-q", "--orphan", "squashed"]);
    p.commit();
    assert_eq!(p.undo(), ["unreviewed"]);
    assert_eq!(p.read("a.md"), bare);

    let p = Project::new(false, &[2]);
    p.mark();
    p.target(2, "Two, otherwise.");
    p.mark();
    assert_eq!(p.undo(), ["unreviewed"]);
    assert_eq!(p.read("a.md"), bare);
}

/// <tyr-item id="e61e8b0e-5b1d-43af-b8f6-d12edd1e73b9" type="unittest">
/// No link counts as reviewed after its review was taken back: a mark of before that holds for
/// the target's text of now (one of an earlier form) is taken out instead, as is a value that is
/// no fingerprint; two links with one target, of two types, each get their own mark, and with two
/// of one type that had different marks neither is guessed. A link that waits already, also
/// since its target changed after the review, is said to and nothing is written.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn no_link_counts_afterwards() {
    let p = Project::new(true, &[2]);
    p.mark();
    let mark = p.marks().remove(0);
    let now = p.read("a.md");
    let ws = p.open();
    let two = ws.item(ws.resolve("R-2").unwrap());
    let old = crate::review::older_fingerprint(&ws.project().model, two);
    let waits = |mark: &str| waits_with(&ws.project().model, two, mark);
    for holds in [&*mark, &mark[..mark.len() - 2], &old, "no fingerprint"] {
        assert!(!waits(holds), "{holds}");
    }
    assert!(waits("v2:sha256:0123456789abcdef"));
    for before in ["no fingerprint", &mark[..mark.len() - 2], &old] {
        p.write("a.md", &now.replace(&mark, before));
        p.commit();
        p.write("a.md", &now);
        assert_eq!(p.undo(), ["unreviewed"], "{before}");
        assert_eq!(p.marks(), [""; 0]);
    }

    // Two links to one target: the second one marked against an older text.
    let p = Project::new(true, &[2, 2]);
    let text = p.read("a.md").replacen("refines", "satisfies", 1);
    p.write("a.md", &text);
    p.mark();
    p.commit();
    let first = p.marks();
    p.target(2, "Two, otherwise.");
    let only = |undo| ReviewArgs {
        items: vec!["R-1".into()],
        to: Some("R-2".into()),
        link_type: Some("refines".into()),
        undo,
        ..Default::default()
    };
    p.run(only(false)).unwrap();
    let marked = p.marks();
    assert!(marked[0] == first[0] && marked[1] != first[1]);
    let r = p.run(only(true)).unwrap();
    assert_eq!((r.links.len(), p.marks()), (1, first.clone()));
    // Both of one type, each with another mark before.
    p.mark();
    let marked = p.read("a.md").replace("satisfies", "refines");
    let now = &p.marks()[0];
    let before = marked.replacen(now, &first[0], 1);
    p.write("a.md", &before.replace(now, "v2:sha256:0123456789abcdef"));
    p.commit();
    p.write("a.md", &marked);
    assert_eq!(p.undo(), ["unreviewed", "unreviewed"]);

    // Waiting already.
    let p = Project::new(true, &[2]);
    p.mark();
    p.target(2, "Two, otherwise.");
    let was = p.read("a.md");
    let r = p.run(only(true)).unwrap();
    assert_eq!((&*r.links[0].state, &r.links[0].was), ("suspect", &None));
    assert!(r.undone && r.findings.is_empty());
    assert_eq!(p.read("a.md"), was);
}

/// <tyr-item id="373d9ac4-1fbb-4d18-a2a8-fc389929cfec" type="unittest">
/// The last look before a review is taken back: where the files about to be written hold a mark
/// that counts for one of the links, whatever put it there, that is an error and nothing is
/// written; where they hold none or an older one, each link waits.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn files_that_would_hold_a_valid_mark_are_refused() {
    let p = Project::new(true, &[2, 3]);
    let now: Vec<String> = p.mark().into_iter().map(|m| m.mark).collect();
    let ws = p.open();
    let it = ws.item(0);
    assert_eq!(it.links.len(), 2);
    let back = links_of(&ws, 0);
    let states = |changes: Vec<Change>| {
        let id = it.id.clone();
        let item = (it.path.clone(), ItemChanges { id, changes });
        let plan = plan_files(&ws.project().model, vec![item]);
        assert!(plan.refused.is_empty());
        waiting_after(&ws, &plan, &back)
    };
    let none = states(vec![Change::Unreviewed(vec![0, 1])]).unwrap();
    assert!(none == [LinkReview::Unreviewed, LinkReview::Unreviewed]);
    // The target's mark of now on the second: as if it had been taken for an older one.
    let wrong = states(vec![
        Change::Unreviewed(vec![0]),
        Change::Reviewed(vec![(1, now[1].clone())]),
    ]);
    let e = wrong.map(|_| ()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Internal);
    assert!(
        e.message.contains("R-1 would not wait for review"),
        "{}",
        e.message
    );
}

/// <tyr-item id="3f5664b5-4369-47ff-b313-65932e3f2fc9" type="unittest">
/// What a window marked is taken back by the mark it made, as the files hold it: not once
/// another made a mark since, took it back or removed the link, and the answer names the link and
/// the command; a group comes back whole, in one write, or not at all. Of two links alike nobody can say which was
/// marked, so neither is. A file changed since it was read is refused too.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn a_windows_mark_by_what_the_files_hold() {
    let p = Project::new(true, &[2, 3]);
    p.commit();
    let bare = p.read("a.md");
    let refused = |made: &[Made]| {
        let was = p.read("a.md");
        let e = p.run(args(made.to_vec())).unwrap_err();
        assert!(for_good(e.kind.name()), "{}: {}", e.kind.name(), e.message);
        assert_eq!(p.read("a.md"), was);
        e.message
    };
    let group = p.mark();
    assert_eq!(group.len(), 2);
    let marked = p.read("a.md");
    let r = p.run(args(group.clone())).unwrap();
    assert_eq!((r.links.len(), p.read("a.md")), (2, bare.clone()));
    assert_eq!(
        taken_back(&r.links),
        "took back 2 reviews: the links wait again"
    );
    assert_eq!(
        refused(&group[..1]),
        "R-1 refines → R-2 waits already: nothing to take back"
    );

    // Another mark on one of them: of a text that only another read.
    p.write("a.md", &marked);
    p.target(3, "Three, otherwise.");
    p.mark();
    assert_eq!(
        refused(&group),
        "R-1 refines → R-3 has another mark than the one made here: \
         `tyr review R-1 --to R-3 --link refines --undo` takes that back; none of the group was \
         taken back"
    );
    // One of the group waits since its target changed: the whole group comes back.
    p.write("a.md", &marked);
    p.run(args(group.clone())).unwrap();
    assert_eq!(p.read("a.md"), bare);

    p.write("a.md", &item(1, "One.", &[2]));
    assert!(refused(&group[1..]).contains("no such link any more"));
    p.write("a.md", &item(1, "One.", &[2, 2]));
    let twice = p.mark();
    assert!(refused(&twice[..1]).contains("is there 2 times"));

    // Read before the file changed.
    p.write("a.md", &marked);
    p.target(3, "Three.");
    for (file, text) in [
        ("a.md", marked.replace("One.", "One, otherwise.")),
        ("t2.md", item(2, "Two, otherwise.", &[])),
    ] {
        let mut ws = p.open();
        let was = p.read(file);
        p.write(file, &text);
        let e = super::super::run(&mut ws, &args(group.clone())).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Conflict, "{}", e.message);
        assert!(!for_good(e.kind.name()), "the next U tries it again");
        assert_eq!(p.read(file), text);
        p.write(file, &was);
    }

    let mut here = MadeHere::default();
    here.push(Vec::new());
    assert!(here.last().is_none(), "an R that marked nothing is none");
    here.push(group[..1].to_vec());
    here.push(group.clone());
    assert_eq!(here.last(), Some(&group));
    assert_eq!(
        here.given_up(&group, "gone"),
        "gone; U again takes back the review before it"
    );
    assert_eq!(here.last().map(Vec::len), Some(1));
    assert_eq!(here.given_up(&group[..1], "gone"), "gone");
}

/// <tyr-item id="5df3866d-79b5-48a2-88f3-ed13ac2d6748" type="unittest">
/// A mark made in a window is refused for good only where it cannot come back: while the project
/// of its target is away the answer says so and `U` may try again, and an id that two items have
/// is named before either is judged. A link whose target changed since still has the mark made
/// here: it is taken out, so that the link does not count once the target is changed back.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn a_refusal_that_passes_is_not_for_good() {
    let p = Project::new(false, &[2]);
    let bare = p.read("a.md");
    let made = p.mark();
    let marked = p.read("a.md");
    p.target(2, "Two, otherwise.");
    let links = p.run(args(made.clone())).unwrap().links;
    assert_eq!((links.len(), p.read("a.md")), (1, bare.clone()));
    p.target(2, "Two.");
    assert!(for_good(p.run(args(made.clone())).unwrap_err().kind.name()));

    // An unmarked copy, read first.
    p.write("a.md", &marked);
    p.write("0.md", &bare);
    let e = p.run(args(made)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Ambiguous, "{}", e.message);
    assert!(!for_good(e.kind.name()));

    let top = tempfile::tempdir().unwrap();
    let (own, parts) = (top.path().join("own"), top.path().join("parts"));
    for (dir, head) in [
        (&parts, "id: parts\n"),
        (
            &own,
            "id: own\nexternals:\n  - {id: parts, path: ../parts}\n",
        ),
    ] {
        std::fs::create_dir(dir).unwrap();
        let model = format!("{head}{}", MODEL.replace("vcs: git\n", ""));
        let to = if dir == &own {
            "to: parts:req"
        } else {
            "to: req"
        };
        let model = model.replace("to: req", to);
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    }
    std::fs::write(parts.join("t2.md"), item(2, "Two.", &[])).unwrap();
    let text = item(1, "One.", &[2]).replace(" target=", " project=\"parts\" target=");
    std::fs::write(own.join("a.md"), text).unwrap();
    let run = |a: &ReviewArgs| {
        super::super::run(&mut Workspace::open(&own, Access::ReadWrite).unwrap(), a)
    };
    let mark = ReviewArgs {
        items: vec!["R-1".into()],
        ..Default::default()
    };
    let made = super::made(&run(&mark).unwrap().links);
    assert_eq!(made.len(), 1);
    let away = top.path().join("away");
    std::fs::rename(&parts, &away).unwrap();
    let e = run(&args(made.clone())).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unavailable, "{}", e.message);
    assert!(!for_good(e.kind.name()));
    std::fs::rename(&away, &parts).unwrap();
    assert_eq!(run(&args(made)).unwrap().links.len(), 1);
}

/// <tyr-item id="fd9a2860-d46f-4004-8fad-22782c36c1e5" type="unittest">
/// What would not wait afterwards is not taken back: the link of an obsolete item and the one to
/// an obsolete target are left as they are, with why, and while the target's file holds a merge
/// conflict the undo is refused. So are a path, no item, a query, a list and a read-only project.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// </tyr-item>
#[test]
fn what_takes_no_part_is_left() {
    let p = Project::new(true, &[2]);
    p.mark();
    let marked = p.read("a.md");
    let undo = || ReviewArgs {
        items: vec!["R-1".into()],
        undo: true,
        ..Default::default()
    };
    for (file, why) in [
        ("a.md", "its item is obsolete"),
        ("t2.md", "its target is obsolete"),
    ] {
        let was = p.read(file);
        p.write(
            file,
            &was.replacen("type=\"req\"", "type=\"req\" obsolete=\"true\"", 1),
        );
        let now = p.read("a.md");
        let r = p.run(undo()).unwrap();
        assert!(r.links.is_empty() && p.read("a.md") == now, "{r:?}");
        assert_eq!(r.skipped[0].reason, why);
        p.write(file, &was);
    }
    let two = item(
        2,
        "<<<<<<< ours\nTwo.\n=======\nTwo more.\n>>>>>>> theirs",
        &[],
    );
    p.write("t2.md", &two);
    let e = p.run(undo()).unwrap_err();
    assert!(
        e.message
            .contains("t2.md:3 holds an unresolved merge conflict"),
        "{}",
        e.message
    );
    p.target(2, "Two.");

    for args in [
        ReviewArgs {
            items: vec!["a.md".into()],
            ..undo()
        },
        ReviewArgs {
            items: Vec::new(),
            ..undo()
        },
        ReviewArgs {
            query: Some("true".into()),
            ..undo()
        },
        ReviewArgs {
            list: true,
            ..undo()
        },
        ReviewArgs {
            group: Some("5b1e09c2a7d4f310".into()),
            ..undo()
        },
    ] {
        let e = p.run(args).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{}", e.message);
    }
    let mut ws = Workspace::open(p.dir(), Access::ReadOnly).unwrap();
    let e = super::super::run(&mut ws, &undo()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::ReadOnly);
    assert_eq!(p.read("a.md"), marked);
}
