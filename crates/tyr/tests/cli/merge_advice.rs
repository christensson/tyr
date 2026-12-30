//! What `tyr check` advises at a merge conflict, followed to the letter after a real merge:
//! the files load again and hold what both branches wrote.

use super::merges::{commit, found, git_ok, item, items_of, number, ok, repository, unmarked};
use super::*;
use std::path::Path;

const GAPS: &str = "tyr-known-gaps.yaml";

/// Commit `ours` on main and `theirs` on a branch of the last commit, each a text for `file`,
/// and merge them in `style`: whether git stopped on a conflict.
fn merged(p: &Path, style: &str, file: &str, ours: &str, theirs: &str) -> bool {
    git_ok(p, &["config", "merge.conflictStyle", style]);
    git_ok(p, &["switch", "-q", "-C", "side"]);
    std::fs::write(p.join(file), theirs).unwrap();
    commit(p, "Theirs");
    git_ok(p, &["switch", "-q", "main"]);
    std::fs::write(p.join(file), ours).unwrap();
    commit(p, "Ours");
    !git(p, &["merge", "-q", "side"])
}

/// The text with the first conflict's sides: before, first, second, after.
fn sides(text: &str) -> [String; 4] {
    let mut out: [String; 4] = Default::default();
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        match (at, l.get(..7)) {
            (0, Some("<<<<<<<")) => at = 1,
            (1, Some("|||||||")) => at = 9,
            (1 | 9, Some("=======")) => at = 2,
            (2, Some(">>>>>>>")) => at = 3,
            (9, _) => {}
            _ => out[at].push_str(l),
        }
    }
    out
}

/// The attributes at the start of `side`, as written, and what follows the `>` that ends the
/// tag; `None` for that when the side has none.
fn attributes(side: &str) -> (Vec<(String, String)>, Option<String>) {
    let mut out = Vec::new();
    let mut rest = side;
    while let Some((name, more)) = rest.split_once("=\"") {
        if name.contains('>') {
            break;
        }
        let (value, more) = more.split_once('"').unwrap();
        out.push((name.trim().to_string(), value.to_string()));
        rest = more;
    }
    let after = rest.trim_start().strip_prefix('>');
    (
        out,
        after.map(|t| t.trim_start_matches(['\r', '\n']).into()),
    )
}

/// Do what the message on a conflict inside a tag says.
fn follow_in_tag(text: &str, says: &str) -> String {
    assert!(says.contains("keep the attributes of both, each once"));
    let [above, ours, theirs, below] = sides(text);
    let (mut all, first) = attributes(&ours);
    let (more, second) = attributes(&theirs);
    for (name, value) in more {
        match all.iter_mut().find(|(n, _)| *n == name) {
            None => all.push((name, value)),
            Some((_, one)) if *one != value => {
                assert!(says.contains(&format!("`{name}` ")), "{name}: {says}");
                if says.contains(&format!("`{name}` is on both sides: keep the values")) {
                    assert!(says.contains("in it, each once, with commas between"));
                    let mut both: Vec<&str> = one.split(", ").collect();
                    both.extend(value.split(", ").filter(|v| !one.contains(v)));
                    *one = both.join(", ");
                } else {
                    assert!(says.contains(": keep one value"), "{says}");
                }
            }
            Some(_) => {}
        }
    }
    let mut out = above;
    let lines: Vec<String> = (all.iter())
        .map(|(n, v)| format!("  {n}=\"{v}\""))
        .collect();
    out += &lines.join("\n");
    if says.contains("with one `>` after the last") {
        out.push('>');
    }
    out.push('\n');
    let rest = [first, second].map(Option::unwrap_or_default);
    assert_eq!(
        rest.concat().trim().is_empty(),
        !says.contains("keep what each side changed there, and what both have once"),
        "{says}"
    );
    let more: String = (rest[1].split_inclusive('\n'))
        .filter(|l| l.trim().is_empty() || !rest[0].contains(l))
        .collect();
    out + &rest[0] + &more + &below
}

/// <tyr-item id="7b1e4c90-6a2d-4f83-9c15-e0d72b8a6f31" type="integrationtest">
/// Two branches that each changed the tag of one item, written over several lines: git
/// parts the tag in the middle, and both sides end it. The message names the tag and, followed
/// to the letter, gives an item with the values of both, one of a value that both changed and
/// both of a field that takes several, in git's three conflict styles, in code fences and
/// without, and with the text below the tag changed too. Joined as the sides stand,
/// `text-in-tag-block` says what is not read and where it belongs.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_a_tag_keeps_every_value() {
    let model = concat!(
        "vcs: git\nfiles:\n  - {name: markdown, tags: TAGS}\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true, required: true}\n",
        "      - {name: owner, type: string}\n      - {name: since, type: string}\n",
        "      - {name: tags, type: string, multiple: true}\n",
    );
    let id = "9aa15014-0a1b-4c2d-8e3f-000000000001";
    let of = |attrs: &str, text: &str, fenced: bool| {
        let (open, close) = match fenced {
            true => ("```xml tyr\n", "```\n"),
            false => ("", ""),
        };
        format!(
            "# Z\n\n{open}<tyr-item id=\"{id}\" type=\"req\"\n  key=\"R-1\"{attrs}>\n{close}{text}\n\n\
             {open}</tyr-item>\n{close}"
        )
    };
    // The attributes and the text each branch wrote, and what must stand there after.
    let cases = [
        (
            ("\n  since=\"1.1\"", "Text."),
            ("\n  owner=\"Ann\"", "Text."),
            "since=1.1 owner=Ann",
        ),
        (
            ("\n  owner=\"Bo\"\n  since=\"2\"", "Text."),
            ("\n  owner=\"Ann\"", "Text."),
            "owner=Bo since=2",
        ),
        (
            ("\n  tags=\"a, b\"", "Text."),
            ("\n  owner=\"Ann\"\n  tags=\"a, c\"", "Text."),
            "tags=a,b,c owner=Ann",
        ),
        (
            ("\n  since=\"1.1\"", "Ours."),
            ("\n  owner=\"Ann\"", "Theirs."),
            "since=1.1 owner=Ann",
        ),
    ];
    let mut in_tag = 0;
    for style in ["merge", "diff3", "zdiff3"] {
        for fenced in [true, false] {
            for (ours, theirs, wanted) in cases {
                let case = format!("{style} {fenced} {wanted}");
                let Some((_d, p)) = repository() else { return };
                let model = model.replace("TAGS", if fenced { "fenced" } else { "hidden" });
                std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
                std::fs::write(p.join("z.md"), of("", "Text.", fenced)).unwrap();
                commit(&p, "One item");
                let (a, b) = (of(ours.0, ours.1, fenced), of(theirs.0, theirs.1, fenced));
                assert!(merged(&p, style, "z.md", &a, &b), "{case}: no conflict");
                let all = found(&p, "conflict-marker");
                let text = std::fs::read_to_string(p.join("z.md")).unwrap();
                let (_, _, says) = &all[0];
                assert!(
                    says.contains("both sides are inside the tag of 9aa15014 (line "),
                    "{case}: {says}\n{text}"
                );
                in_tag += 1;
                // git's `diff3` has the lines that both sides share in both.
                let shared = style == "diff3";
                if !shared && fenced && wanted.starts_with("since") && ours.1 == "Text." {
                    // As the sides stand.
                    let lines: Vec<String> = text.split_inclusive('\n').map(Into::into).collect();
                    std::fs::write(p.join("z.md"), unmarked(&lines)).unwrap();
                    let stray = found(&p, "text-in-tag-block");
                    assert!(
                        stray[0].2.starts_with(
                            "`owner=\"Ann\"` stands after the `>` that ends the tag, so it is not \
                             read: put it before; only tyr tags"
                        ),
                        "{stray:?}"
                    );
                }
                let mut now = follow_in_tag(&text, says);
                // The text of both, in a conflict of its own below a code fence.
                if now.contains("<<<<<<<") {
                    let lines: Vec<String> = now.split_inclusive('\n').map(Into::into).collect();
                    now = unmarked(&lines);
                }
                std::fs::write(p.join("z.md"), &now).unwrap();
                ok(&p, &["check", "--strict"]);
                let item = items_of(&p)[id].to_string().replace(' ', "");
                for v in wanted.split(' ') {
                    let (name, value) = v.split_once('=').unwrap();
                    let value = match value.split(',').collect::<Vec<_>>().as_slice() {
                        [one] => format!("\"{name}\":\"{one}\""),
                        many => format!("\"{name}\":[\"{}\"]", many.join("\",\"")),
                    };
                    assert!(item.contains(&value), "{case}: {value}\n{item}\n{now}");
                }
                assert!(
                    item.contains(ours.1) && item.contains(theirs.1),
                    "{case}: {item}"
                );
            }
        }
    }
    assert_eq!(in_tag, 24);
}

/// <tyr-item id="2f9d6b13-84c7-4e5a-b0f8-51a3c7e29d64" type="integrationtest">
/// Two branches that each wrote the same field and a link of an item: the message names what
/// both sides hold, and both joined with that once is an item with everything else of both,
/// where both joined as they stand give the field twice.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_of_both_sides_is_kept_once() {
    let Some((_d, p)) = repository() else { return };
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let more = "required: true}\n      - {name: owner, type: string}\n";
    std::fs::write(
        p.join("tyr-model.yaml"),
        model.replace("required: true}\n", more),
    )
    .unwrap();
    commit(&p, "A field");
    let text = std::fs::read_to_string(p.join("z.md")).unwrap();
    let link = |n: usize| {
        format!("<tyr-link type=\"refines\" target=\"9aa15014-0a1b-4c2d-8e3f-00000000000{n}\"/>\n")
    };
    let of = |owner: &str, links: &str| {
        let key = "<tyr-field name=\"key\">R-3</tyr-field>\n";
        let field = format!("<tyr-field name=\"owner\">{owner}</tyr-field>\n");
        text.replace(key, &format!("{key}{field}{links}"))
    };
    let ours = of("Bo", &(link(1) + &link(2)));
    let theirs = of("Ann", &(link(2) + &link(4)));
    assert!(merged(&p, "merge", "z.md", &ours, &theirs));
    let (_, _, says) = found(&p, "conflict-marker").remove(0);
    let [above, a, b, below] = sides(&std::fs::read_to_string(p.join("z.md")).unwrap());
    std::fs::write(p.join("z.md"), format!("{above}{a}{b}{below}")).unwrap();
    assert_eq!(found(&p, "duplicate-field").len(), 1);
    assert!(
        says.contains(
            "keep one side, or both joined, with the field `owner` and the 'refines' link to \
             9aa15014 only once, and delete the marker lines. Both sides are read as of"
        ),
        "{says}"
    );
    let b: String = (b.split_inclusive('\n'))
        .filter(|l| !l.contains("owner") && *l != link(2))
        .collect();
    std::fs::write(p.join("z.md"), format!("{above}{a}{b}{below}")).unwrap();
    ok(&p, &["check", "--strict"]);
    let item = items_of(&p)["9aa15014-0a1b-4c2d-8e3f-000000000003"].to_string();
    for v in ["\"owner\":\"Bo\"", "0001\"", "0002\"", "0004\""] {
        assert!(item.contains(v), "{v}: {item}");
    }
}

/// The gaps the list of `p` accepts: what lacks, of which item, and why.
fn accepted(p: &Path) -> std::collections::BTreeSet<(String, String, String)> {
    let v: Value = serde_json::from_str(&ok(p, &["known-gaps", "--format", "json"])).unwrap();
    let s = |v: &Value| v.as_str().unwrap().to_string();
    (v["known_gaps"].as_array().unwrap().iter())
        .flat_map(|g| {
            (g["items"].as_array().unwrap().iter())
                .map(move |i| (s(&g["missing"]), s(&i["id"]), s(&g["reason"])))
        })
        .collect()
}

/// Do what the messages on the conflicts of the list say, one after the other.
fn follow_in_list(p: &Path) -> Vec<String> {
    let mut said = Vec::new();
    for _ in 0..5 {
        let all = found(p, "invalid-known-gaps");
        let Some((_, _, says)) = all.last() else {
            return said;
        };
        let text = std::fs::read_to_string(p.join(GAPS)).unwrap();
        let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
        let resolved = if says.contains("keep the lines of both sides and delete") {
            unmarked(&lines)
        } else if says.contains("of both: copy ") {
            let (from, to) = match says.contains(", and lines ") {
                true => {
                    let from = number(says, ", and lines ");
                    (from, number(says, &format!("lines {from} to ")))
                }
                false => {
                    let from = number(says, ", and line ");
                    assert!(says.contains(lines[from - 1].trim()), "{says}");
                    (from, from)
                }
            };
            let copy = lines[from - 1..to].to_vec();
            let at = number(says, "below the `=======` (line ");
            lines.splice(at..at, copy);
            unmarked(&lines)
        } else {
            assert!(
                says.contains("keep one side and delete the marker lines"),
                "{says}"
            );
            let [above, ours, _, below] = sides(&text);
            above + &ours + &below
        };
        // Every conflict is told by the same words here.
        for (_, _, other) in &all {
            assert_eq!(other.contains("copy"), says.contains("copy"));
        }
        std::fs::write(p.join(GAPS), resolved).unwrap();
        said.push(says.clone());
    }
    panic!("no end: {said:?}");
}

/// <tyr-item id="c4a80e57-1d36-49fb-8e72-93b5d60f1ca8" type="integrationtest">
/// The list of known gaps after a merge that stopped, in the shapes git makes of it: two
/// entries for one rule with a reason each, whose `missing:` git writes once; items added to
/// one entry; an entry added beside items of the one above, which joined would accept a gap
/// for another reason; two entries for two rules; the same gap for two reasons; neighbouring
/// lines taken out. What the message says, followed to the letter in each of git's conflict
/// styles, gives a list that loads and accepts what both branches accept, each for its reason.
/// The line that asks for a look before the commit waits until then.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_the_known_gaps_keeps_every_gap() {
    const RULE: &str = "outgoing refines to req";
    const OTHER: &str = "field owner";
    const OLD: &str = ", with the old text between `|||||||` and `=======`";
    let entry = |missing: &str, reason: &str, items: &[usize]| {
        let items: String = (items.iter())
            .map(|n| format!("      - 9aa15014-0a1b-4c2d-8e3f-00000000000{n}  # R-{n}\n"))
            .collect();
        format!("  - missing: {missing}\n    reason: {reason}\n    items:\n{items}")
    };
    let list = |entries: &[String]| format!("gaps:\n{}", entries.concat());
    let joined = "keep the lines of both sides and delete the marker lines";
    let copy = "both sides are an entry of their own, and line";
    let add = "keep one side and delete the marker lines, then add the gaps that only the other \
               accepts again (`tyr known-gaps --add ITEM --rule RULE --reason WHY`";
    let one = entry(RULE, "Later.", &[1]);
    let cases = [
        // Both new, for one rule, two reasons.
        (
            list(&[]),
            list(&[entry(RULE, "The bench comes.", &[1])]),
            list(&[entry(RULE, "Bought in.", &[2])]),
            copy,
        ),
        (
            list(std::slice::from_ref(&one)),
            list(&[one.clone(), entry(RULE, "The bench comes.", &[2])]),
            list(&[one.clone(), entry(RULE, "Bought in.", &[3, 4])]),
            copy,
        ),
        // Items of one entry.
        (
            list(std::slice::from_ref(&one)),
            list(&[entry(RULE, "Later.", &[1, 2])]),
            list(&[entry(RULE, "Later.", &[1, 3])]),
            joined,
        ),
        // An entry here, an item of the one above there: joined, 4 would be of the new one.
        (
            list(std::slice::from_ref(&one)),
            list(&[one.clone(), entry(OTHER, "Asked.", &[3])]),
            list(&[entry(RULE, "Later.", &[1, 4])]),
            add,
        ),
        // Two rules.
        (
            list(std::slice::from_ref(&one)),
            list(&[one.clone(), entry(OTHER, "Asked.", &[3])]),
            list(&[one.clone(), entry(RULE, "Bought in.", &[4])]),
            joined,
        ),
        // One gap, two reasons.
        (
            list(std::slice::from_ref(&one)),
            list(&[entry(RULE, "In May.", &[1])]),
            list(&[entry(RULE, "In June.", &[1])]),
            "keep one side and delete the marker lines: both accept the same gaps, for other \
             reasons",
        ),
        // Lines taken out.
        (
            list(&[entry(RULE, "Later.", &[1, 2, 3])]),
            list(&[entry(RULE, "Later.", &[2, 3])]),
            list(&[entry(RULE, "Later.", &[1, 3])]),
            joined,
        ),
    ];
    for style in ["merge", "diff3", "zdiff3"] {
        for (n, (base, ours, theirs, wanted)) in cases.iter().enumerate() {
            let case = format!("{style} {n}");
            let Some((_d, p)) = repository() else { return };
            let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
            let model = model
                .replace(
                    "required: true}\n",
                    "required: true}\n      - {name: owner, type: string, required: true}\n",
                )
                .replace("to: req}", "to: req, require_outgoing: error}");
            std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
            let items = [1, 2, 3, 4].map(|n| item(n, &format!("Lamp {n}"), ""));
            std::fs::write(p.join("z.md"), items.join("\n")).unwrap();
            let base = base.replace(
                "gaps:\n",
                if n == 0 {
                    "gaps:\n"
                } else {
                    "# Ours.\ngaps:\n"
                },
            );
            std::fs::write(p.join(GAPS), &base).unwrap();
            commit(&p, "Gaps");
            let mut both = std::collections::BTreeSet::new();
            for text in [ours, theirs] {
                std::fs::write(p.join(GAPS), text).unwrap();
                both.extend(accepted(&p));
            }
            let head = |t: &String| match n {
                0 => t.clone(),
                _ => t.replace("gaps:\n", "# Ours.\ngaps:\n"),
            };
            assert!(
                merged(&p, style, GAPS, &head(ours), &head(theirs)),
                "{case}: no conflict"
            );
            let before = std::fs::read_to_string(p.join(GAPS)).unwrap();
            assert!(!tyr(&p, &["check"]).stderr.contains("before you commit"));
            let said = follow_in_list(&p);
            // With the old text shown, git writes no line of both above.
            let wanted = match (*wanted == copy, style) {
                (true, "diff3") => &joined,
                _ => wanted,
            };
            let one = said[0].replace(OLD, "");
            assert!(one.contains(wanted), "{case}: {said:?}\n{before}");
            assert!(tyr(&p, &["check"]).stderr.contains("before you commit"));
            let now = accepted(&p);
            if *wanted == joined || *wanted == copy {
                assert_eq!(now, both, "{case}");
                continue;
            }
            // What only the other side accepts is added by the command.
            let lost: Vec<_> = (both.iter())
                .filter(|(m, i, _)| !now.iter().any(|(x, y, _)| (x, y) == (m, i)))
                .collect();
            assert_eq!(lost.is_empty(), *wanted != add, "{case}: {lost:?}");
            for (missing, id, reason) in lost {
                assert_eq!(missing, RULE);
                ok(
                    &p,
                    &[
                        "known-gaps",
                        "--add",
                        id,
                        "--rule",
                        "refines",
                        "--reason",
                        reason,
                    ],
                );
            }
            let bare = |s: &std::collections::BTreeSet<(String, String, String)>| {
                (s.iter().map(|(m, i, _)| (m.clone(), i.clone())))
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(bare(&accepted(&p)), bare(&both), "{case}");
        }
    }
}

/// <tyr-item id="e61b7d2a-05f9-4c38-a7d4-8f20c95e3b76" type="integrationtest">
/// A merge that stopped in the model: every command says so with the file and the lines of the
/// conflict, not what YAML makes of it; what both sides added kept, `tyr check` goes on to the
/// conflict in a document. The same in the index that names the project, and in the model of a
/// project that definitions are taken from, named by its path.
/// <tyr-link type="verifies" target="99424988-9c5a-4c92-9ffb-b88473168c9b"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_the_model_is_told_as_one() {
    let Some((_d, p)) = repository() else { return };
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let with = |f: &str| {
        let key = "required: true}\n";
        model.replace(key, &format!("{key}      - {{name: {f}, type: string}}\n"))
    };
    for style in ["merge", "diff3"] {
        assert!(merged(
            &p,
            style,
            "tyr-model.yaml",
            &with("owner"),
            &with("since")
        ));
        let text = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
        let line = |m: &str| 1 + text.lines().position(|l| l.starts_with(m)).unwrap();
        let old = match style {
            "diff3" => ", with the old text between `|||||||` and `=======`",
            _ => "",
        };
        let says = format!(
            "tyr-model.yaml:{}: a merge conflict is not resolved (to line {}): keep one side, or \
             what both changed, and delete the marker lines{old}; then run `tyr check` again, \
             which names conflicts in other files",
            line("<<<<<<<"),
            line(">>>>>>>")
        );
        for args in [&["check"][..], &["list"], &["check", "--fix"], &["info"]] {
            let r = tyr(&p, args);
            assert!(
                r.code != 0 && r.stderr.contains(&says),
                "{args:?}: {}",
                r.stderr
            );
            assert!(!r.stderr.contains("simple key"), "{}", r.stderr);
        }
        let lines: Vec<String> = text.split_inclusive('\n').map(Into::into).collect();
        std::fs::write(p.join("tyr-model.yaml"), unmarked(&lines)).unwrap();
        ok(&p, &["set", "R-1", "-f", "owner=Ann", "-f", "since=2"]);
        ok(&p, &["check"]);
        git_ok(&p, &["reset", "-q", "--hard", "HEAD~1"]);
    }

    // In a document too: the model first, then the document.
    git_ok(&p, &["switch", "-q", "-C", "side"]);
    std::fs::write(p.join("tyr-model.yaml"), with("owner")).unwrap();
    let doc = std::fs::read_to_string(p.join("z.md")).unwrap();
    std::fs::write(p.join("z.md"), doc.replace("of Two.", "of 2.")).unwrap();
    commit(&p, "Theirs");
    git_ok(&p, &["switch", "-q", "main"]);
    std::fs::write(p.join("tyr-model.yaml"), with("since")).unwrap();
    std::fs::write(p.join("z.md"), doc.replace("of Two.", "of II.")).unwrap();
    commit(&p, "Ours");
    assert!(!git(&p, &["merge", "-q", "side"]));
    assert!(tyr(&p, &["check"]).stderr.contains("tyr-model.yaml:"));
    std::fs::write(p.join("tyr-model.yaml"), with("owner")).unwrap();
    assert_eq!(found(&p, "conflict-marker").len(), 1);
}

/// <tyr-item id="90d3f6ab-7e14-4b2c-8d65-1fa9c0b84e27" type="integrationtest">
/// A merge conflict in the model of a project that definitions are taken from, and in the
/// index that names the project, is told as one, at the file it is in by its path and line;
/// resolved, the project opens. Indented marker lines in a block of text are none, and the
/// error of such a model stays the one it was.
/// <tyr-link type="verifies" target="99424988-9c5a-4c92-9ffb-b88473168c9b"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_another_model_or_the_index() {
    let d = tempfile::tempdir().unwrap();
    let p = common::real_path(d.path());
    let conflict = |a: &str, b: &str| format!("<<<<<<< HEAD\n{a}=======\n{b}>>>>>>> side\n");
    let own = concat!(
        "id: t/a\nexternals:\n  - {id: t/p, path: ../p, uses: {field_types: [verdict]}}\n",
        "items:\n  - name: req\n    fields:\n      - {name: v, type: verdict}\n",
    );
    write_file(&p, "a/tyr-model.yaml", own);
    let head = "id: t/p\nitems:\n  - name: req\nfield_types:\n";
    let (one, two) = (
        "  - {name: verdict, type: enum, values: [passed]}\n",
        "  - {name: colour, type: enum, values: [red]}\n",
    );
    write_file(
        &p,
        "p/tyr-model.yaml",
        &format!("{head}{}", conflict(one, two)),
    );
    let at = p.join("p").join("tyr-model.yaml");
    let r = tyr(&p.join("a"), &["check"]);
    let says = format!(
        "tyr can't read: {}:5: a merge conflict is not resolved (to line 9): keep one side, or \
         what both changed, and delete the marker lines\n",
        at.display()
    );
    assert!(
        r.code != 0 && r.stderr.contains(&says),
        "{says}\n{}",
        r.stderr
    );
    write_file(&p, "p/tyr-model.yaml", &format!("{head}{one}{two}"));
    ok(&p.join("a"), &["check"]);

    // The index.
    let index = |rest: &str| write_file(&p, "tyr-index.yaml", &format!("projects:\n{rest}"));
    index(&conflict("  - a\n", "  - p\n"));
    let r = tyr(&p, &["check"]);
    let says = format!(
        "{}:2: a merge conflict is not resolved (to line 6): keep one side",
        p.join("tyr-index.yaml").display()
    );
    assert!(
        r.code != 0 && r.stderr.contains(&says),
        "{says}\n{}",
        r.stderr
    );
    index("  - a\n");
    ok(&p, &["check"]);
    // What is left of one resolved in part.
    index("=======\n  - a\n");
    let r = tyr(&p, &["check"]);
    let says = "tyr-index.yaml:2: a marker line of a merge conflict is left: delete it, and see";
    assert!(r.stderr.contains(says), "{}", r.stderr);
    index("  - a\n");

    // Text about a conflict, in a model that is right and in one that is not.
    let about = "description: |\n  <<<<<<< HEAD\n  =======\n  >>>>>>> side\n";
    write_file(&p, "a/tyr-model.yaml", &format!("{about}{own}"));
    ok(&p.join("a"), &["check"]);
    write_file(
        &p,
        "a/tyr-model.yaml",
        &format!("{about}{own}      - {{name: w, type: hue}}\n"),
    );
    let r = tyr(&p.join("a"), &["check"]);
    assert!(
        r.stderr.contains("invalid model ") && !r.stderr.contains("conflict"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="d2c8175e-3b60-4a9f-95e1-6c47b0fa8d93" type="integrationtest">
/// A key that stands twice only since a merge has both sides of an item in the file:
/// `duplicate-unique-value` names the file to resolve and no command, which would be refused;
/// with the conflict gone the next free key and its command are given.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn no_other_key_while_a_conflict_is_open() {
    let Some((_d, p)) = repository() else { return };
    let text = std::fs::read_to_string(p.join("z.md")).unwrap();
    // R-2 became another item on one side, by its id and its text, with its key.
    let two = "9aa15014-0a1b-4c2d-8e3f-000000000002";
    let ours = text.replace("The text of Two.", "Ours.");
    let theirs = text
        .replace("The text of Two.", "Theirs.")
        .replace("### Two", "### New");
    assert!(merged(&p, "merge", "z.md", &ours, &theirs));
    let open = std::fs::read_to_string(p.join("z.md")).unwrap();
    // As after a second conflict around its tag: the item twice, the later with an id of its own.
    let again = item(2, "Two", "").replace(two, "9aa15014-0a1b-4c2d-8e3f-000000000009");
    std::fs::write(p.join("y.md"), &again).unwrap();
    let all = found(&p, "duplicate-unique-value");
    assert_eq!(all.len(), 1, "{all:?}");
    let (file, _, says) = &all[0];
    assert_eq!(file, "z.md");
    assert!(
        says.ends_with(
            "; z.md holds an unresolved merge conflict. Resolve that first, then see whether \
             two are left"
        ) && !says.contains('`'),
        "{says}"
    );
    let lines: Vec<String> = open.split_inclusive('\n').map(Into::into).collect();
    std::fs::write(p.join("z.md"), unmarked(&lines)).unwrap();
    let all = found(&p, "duplicate-unique-value");
    assert!(
        all[0].2.contains("the next free is R-5 (`tyr set "),
        "{all:?}"
    );
    std::fs::remove_file(p.join("y.md")).unwrap();
    assert!(found(&p, "duplicate-unique-value").is_empty());
}

/// <tyr-item id="b70e2c4d-91a8-4f35-86bc-0d5e37f9a21c" type="integrationtest">
/// One branch splits an item, its second part in another file, and the other corrects that
/// part: git stops in the old item and says nothing of the new one, whose text is the one
/// before the correction. The guide's recipe followed step by step: the comparison shows the
/// new item with the part, and the end holds the corrected part once, in the new item, with
/// the link that was about it.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_beside_a_correction() {
    for (split_here, base) in [(false, "HEAD"), (true, "MERGE_HEAD")] {
        let Some((_d, p)) = repository() else { return };
        let part = "The lamp shall go out at 7 am.";
        let text = std::fs::read_to_string(p.join("z.md")).unwrap();
        let whole = text.replace("The text of One.", &format!("The text of One.\n\n{part}"));
        std::fs::write(p.join("z.md"), &whole).unwrap();
        commit(&p, "Two sentences");
        let split = |p: &Path| {
            let args = ["--title", "Out", "--text", part, "-f", "key=R-7"];
            ok(p, &[&["create", "req", "y.md"], &args[..]].concat());
            ok(p, &["set", "R-1", "--text", "The text of One."]);
            commit(p, "Split");
        };
        let correct = |p: &Path| {
            std::fs::write(p.join("z.md"), whole.replace("7 am", "8 am")).unwrap();
            commit(p, "Correct");
        };
        git_ok(&p, &["switch", "-q", "-c", "side"]);
        if split_here {
            correct(&p)
        } else {
            split(&p)
        }
        git_ok(&p, &["switch", "-q", "main"]);
        if split_here {
            split(&p)
        } else {
            correct(&p)
        }
        assert!(!git(&p, &["merge", "-q", "side"]));
        // 1. Where the part went.
        let diff = ok(&p, &["diff", "--base", base]);
        assert!(
            diff.contains("added     R-7 ") && diff.contains(&format!("+{part}")),
            "{base}: {diff}"
        );
        assert!(diff.contains("modified  R-1 "), "{diff}");
        // 2. The short side.
        let [above, ours, theirs, below] = sides(&std::fs::read_to_string(p.join("z.md")).unwrap());
        let short = if split_here { ours } else { theirs };
        assert!(!short.contains("lamp"), "{short}");
        std::fs::write(p.join("z.md"), above + &short + &below).unwrap();
        // 3. and 4.
        ok(
            &p,
            &["set", "R-7", "--text", "The lamp shall go out at 8 am."],
        );
        assert!(ok(&p, &["show", "R-1"]).contains("R-4"));
        ok(&p, &["link", "R-4", "R-7", "--instead-of", "R-1"]);
        ok(&p, &["check", "--strict"]);
        let all = items_of(&p);
        let of = |v: &str| (all.values()).filter(|i| i.to_string().contains(v)).count();
        assert_eq!(
            (of("at 8 am."), of("at 7 am."), of("The text of One.")),
            (1, 0, 1)
        );
        assert!(ok(&p, &["show", "R-7"]).contains("R-4"));
    }
}

/// <tyr-item id="71305d9e-6ed1-45c3-bbdc-d2f9c0e00819" type="integrationtest">
/// Two branches that each wrote another field, or another link, over several lines at one
/// place: git writes the closing tag that both have once. The message says which lines to
/// copy to the end of the first side, and followed so the item has both; joined without
/// them one is text of the other. In git's three conflict styles.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn a_closing_tag_of_both_sides_is_copied() {
    let link = |n: usize| {
        format!(
            "<tyr-link type=\"refines\" target=\"9aa15014-0a1b-4c2d-8e3f-00000000000{n}\">\nR\n</tyr-link>\n"
        )
    };
    let field = |name: &str, value: &str| {
        format!("<tyr-field name=\"{name}\">\n{value}\n\nAlike.\n</tyr-field>\n")
    };
    let cases = [
        (
            field("why", "Ours"),
            field("owner", "Bo"),
            ["\"owner\":\"Bo", "\"why\":\"Ours"],
        ),
        (link(1), link(2), ["0001\"", "0002\""]),
    ];
    let mut copied = 0;
    for style in ["merge", "diff3", "zdiff3"] {
        for (ours, theirs, wanted) in &cases {
            let Some((_d, p)) = repository() else { return };
            let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
            let more = concat!(
                "required: true}\n      - {name: owner, type: string}\n",
                "      - {name: why, type: string}\n"
            );
            let model = model.replace("required: true}\n", more);
            std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
            commit(&p, "Fields");
            let text = std::fs::read_to_string(p.join("z.md")).unwrap();
            let key = "<tyr-field name=\"key\">R-3</tyr-field>\n";
            let of = |more: &str| text.replace(key, &format!("{key}{more}"));
            assert!(merged(&p, style, "z.md", &of(ours), &of(theirs)));
            let (_, _, says) = found(&p, "conflict-marker").remove(0);
            let text = std::fs::read_to_string(p.join("z.md")).unwrap();
            let mut lines: Vec<String> = text.split_inclusive('\n').map(Into::into).collect();
            if says.contains(" the last tag of both sides, also at the end of the first side") {
                copied += 1;
                let (from, to) = match says.contains("with lines ") {
                    true => (
                        number(&says, "with lines "),
                        number(
                            &says,
                            &format!("lines {} to ", number(&says, "with lines ")),
                        ),
                    ),
                    false => (number(&says, "with line "), number(&says, "with line ")),
                };
                let copy = lines[from - 1..to].to_vec();
                let at = number(&says, "(above line ") - 1;
                lines.splice(at..at, copy);
            }
            std::fs::write(p.join("z.md"), unmarked(&lines)).unwrap();
            ok(&p, &["check", "--strict"]);
            let item = items_of(&p)["9aa15014-0a1b-4c2d-8e3f-000000000003"].to_string();
            for v in wanted {
                assert!(item.contains(v), "{style} {v}: {item}\n{says}\n{text}");
            }
            assert!(!item.contains("<tyr-"), "{style}: {item}");
        }
    }
    assert_eq!(copied, 4);
}

/// <tyr-item id="8ba03337-f8d7-435e-8b61-cf58ebb63a78" type="integrationtest">
/// Of two branches that changed the tag and the text of one item, one also wrote a new item
/// below it, in one conflict: the message says to keep the text of both above the closing tag
/// of the first, by its line, and the new item whole after it, and followed so nothing is
/// lost. A value over several lines, of which each side changed one in the middle, is named.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_below_a_tag_in_conflict_is_named() {
    let Some((_d, p)) = repository() else { return };
    let model = concat!(
        "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n",
        "      - {name: owner, type: string}\n      - {name: since, type: string}\n",
        "      - {name: why, type: string}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let id = |n: usize| format!("9aa15014-0a1b-4c2d-8e3f-00000000000{n}");
    let of = |attrs: &str, text: &str, more: &str| {
        format!(
            "# Z\n\n<tyr-item id=\"{}\" type=\"req\"\n{attrs}>\n{text}\n{more}</tyr-item>\n",
            id(1)
        )
    };
    std::fs::write(p.join("z.md"), of("  owner=\"A\"", "Text.", "")).unwrap();
    commit(&p, "One item");
    let new = format!(
        "</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\">\nNew.\n",
        id(5)
    );
    let ours = of("  owner=\"A\" since=\"1\"", "Ours.", &new);
    let theirs = of("  owner=\"B\"", "Theirs.", "");
    assert!(merged(&p, "merge", "z.md", &ours, &theirs));
    let (_, _, says) = found(&p, "conflict-marker").remove(0);
    let text = std::fs::read_to_string(p.join("z.md")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let end = number(&says, "above its `</tyr-item>` at line ");
    assert_eq!(lines[end - 1], "</tyr-item>", "{says}\n{text}");
    let new = number(
        &says,
        "after its end keep 9aa15014-0a1b-4c2d-8e3f-000000000005 (line ",
    );
    assert!(lines[new - 1].contains(&id(5)), "{says}\n{text}");
    assert!(
        says.contains("`owner` is on both sides: keep one value"),
        "{says}"
    );
    let [above, a, b, below] = sides(&text);
    let (mine, rest) = a.split_once(">\n").unwrap();
    let (old, new) = rest.split_once("</tyr-item>\n").unwrap();
    let more = b.split_once(">\n").unwrap().1;
    let now = format!("{above}{mine}>\n{old}{more}</tyr-item>\n{new}{below}");
    std::fs::write(p.join("z.md"), &now).unwrap();
    ok(&p, &["check"]);
    let items = items_of(&p);
    let one = items[&id(1)].to_string();
    assert!(one.contains("Ours.") && one.contains("Theirs."), "{now}");
    assert!(items[&id(5)].to_string().contains("New."), "{now}");
    assert!(!items[&id(5)].to_string().contains("Theirs."), "{now}");

    let long = |two: &str| of(&format!("  why=\"one\n  {two}\n  three\""), "Text.", "");
    git_ok(&p, &["merge", "--abort"]);
    std::fs::write(p.join("z.md"), long("two")).unwrap();
    commit(&p, "A long value");
    assert!(merged(&p, "merge", "z.md", &long("deux"), &long("zwei")));
    let (_, _, says) = found(&p, "conflict-marker").remove(0);
    assert!(
        says.contains("`why` is on both sides: keep one value"),
        "{says}"
    );
}
