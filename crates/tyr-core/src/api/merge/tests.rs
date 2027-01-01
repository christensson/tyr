//! Tests of what a merge did not keep: many merges made at random against a plain comparison,
//! the shapes of history, and how much git is asked.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use super::*;
use crate::api::Access;
use crate::vcs::testing::{git, git_input, has_git};

const MODEL: &str = concat!(
    "vcs: git\nitems:\n  - name: req\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: limit, type: int}\n",
    "      - {name: owner, type: string, suspect: false}\n",
    "      - {name: tags, type: string, multiple: true}\n",
    "      - {name: status, type: {type: enum, values: [draft, agreed], done: [agreed]}}\n",
    "links:\n  - {name: refines, from: req, to: req, review: true}\n",
);

fn id(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// An item as the plain comparison sees it: its parts by the words tyr has for them.
#[derive(Clone, Debug, PartialEq)]
struct Plain {
    n: usize,
    parts: BTreeMap<String, String>,
    file: usize,
    /// Written another way, which is no change.
    airy: bool,
}

type Project = Vec<Plain>;

fn new(n: usize) -> Plain {
    let of = [("key", format!("K-{n}")), ("text", format!("Text of {n}."))];
    Plain {
        n,
        parts: of.map(|(k, v)| (k.to_string(), v)).into(),
        file: n % 3,
        airy: false,
    }
}

fn written(it: &Plain) -> String {
    let mut s = format!("<tyr-item id=\"{}\" type=\"req\"", id(it.n));
    for f in ["key", "limit", "owner", "status"] {
        if let Some(v) = it.parts.get(f) {
            write!(s, " {f}=\"{v}\"").unwrap();
        }
    }
    let tags: Vec<&str> = (it.parts.keys())
        .filter_map(|k| k.strip_prefix("tags "))
        .collect();
    if !tags.is_empty() {
        write!(s, " tags=\"{}\"", tags.join(",")).unwrap();
    }
    if it.parts.contains_key("obsolete") {
        s.push_str(" obsolete=\"true\"");
    }
    let text = &it.parts["text"];
    let text = if it.airy {
        text.replace(' ', "\n")
    } else {
        text.clone()
    };
    write!(s, ">\n{text}\n").unwrap();
    for to in it
        .parts
        .keys()
        .filter_map(|k| k.strip_prefix("link refines "))
    {
        let reviewed = (it.parts.get(&format!("review of refines {to}")))
            .map_or(String::new(), |v| format!(" reviewed=\"{v}\""));
        writeln!(
            s,
            "<tyr-link type=\"refines\" target=\"{to}-0000-4000-8000-000000000000\"{reviewed}/>"
        )
        .unwrap();
    }
    s + "</tyr-item>\n\n"
}

fn files(p: &Project) -> Vec<(String, String)> {
    (0..4)
        .map(|f| {
            let of = p.iter().filter(|i| i.file == f).map(written);
            (format!("f{f}.md"), of.collect::<String>())
        })
        .filter(|(_, t)| !t.is_empty())
        .collect()
}

/// Commits for `git fast-import`, by mark.
#[derive(Default)]
struct Import {
    text: String,
    marks: usize,
}

impl Import {
    fn commit(&mut self, on: &[usize], files: &[(String, String)]) -> usize {
        self.marks += 1;
        let m = self.marks;
        let s = &mut self.text;
        write!(
            s,
            "commit refs/heads/c{m}\nmark :{m}\ncommitter t <t@example.com> {} +0000\ndata 1\nc\n",
            1_700_000_000 + m * 60
        )
        .unwrap();
        for (i, p) in on.iter().enumerate() {
            writeln!(s, "{} :{p}", if i == 0 { "from" } else { "merge" }).unwrap();
        }
        let model = ("tyr-model.yaml".to_string(), MODEL.to_string());
        s.push_str("deleteall\n");
        for (p, t) in files.iter().chain([&model]) {
            write!(s, "M 100644 inline {p}\ndata {}\n{t}\n", t.len()).unwrap();
        }
        s.push('\n');
        m
    }

    /// Into a new repository in `root`.
    fn write(&self, root: &Path) {
        git(root, &["init", "-q"]);
        git_input(root, &["fast-import", "--quiet"], &self.text);
    }
}

fn on(root: &Path, mark: usize) -> Workspace {
    git(root, &["checkout", "-q", "-f", &format!("c{mark}")]);
    Workspace::open(root, Access::ReadOnly).unwrap()
}

fn asked(ws: &Workspace, rev: &str) -> Option<NotKept> {
    let _once = crate::vcs::once();
    let vcs = ws.vcs().unwrap();
    not_kept(ws, vcs.as_ref(), Merge::Commit(rev), None).unwrap()
}

struct Dice(u64);

impl Dice {
    fn of(&mut self, n: usize) -> usize {
        // xorshift64*: the same on every system.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize) % n
    }
}

/// The kinds of a change; the last one moves an item to another place.
const KINDS: usize = 17;

/// One change of the first `kinds`.
fn change(p: &mut Project, d: &mut Dice, fresh: &mut usize, kinds: usize) {
    if p.is_empty() {
        return;
    }
    let k = d.of(p.len());
    let value = d.of(3).to_string();
    let set = |p: &mut Project, part: &str, v: Option<String>| {
        match v {
            Some(v) => p[k].parts.insert(part.to_string(), v),
            None => p[k].parts.remove(part),
        };
    };
    let to = format!("link refines {:08x}", d.of(4));
    match d.of(kinds) {
        0 | 1 => set(p, "text", Some(format!("Text {value} now."))),
        2 => set(p, "limit", Some(value)),
        3 => set(p, "limit", None),
        4 => set(p, "owner", Some(value)),
        5 => set(p, "key", Some(format!("N-{value}"))),
        6 => set(p, &format!("tags {value}"), Some(String::new())),
        7 => set(p, &format!("tags {value}"), None),
        8 => set(p, &to, Some(String::new())),
        9 => {
            set(p, &to, None);
            set(p, &to.replace("link", "review of"), None);
        }
        10 => {
            let links = p[k].parts.keys().filter(|k| k.starts_with("link "));
            let links: Vec<String> = links.cloned().collect();
            if !links.is_empty() {
                let review = links[d.of(links.len())].replace("link", "review of");
                let value = format!("v2:sha256:{:016x}", d.of(3));
                p[k].parts.insert(review, value);
            }
        }
        11 => match p[k].parts.remove("obsolete") {
            Some(_) => {}
            None => set(p, "obsolete", Some(String::new())),
        },
        12 => {
            p.remove(k);
        }
        13 => {
            p.push(new(*fresh));
            *fresh += 1;
        }
        14 | 15 => {
            let to = if d.of(3) == 0 { "draft" } else { "agreed" };
            set(p, "status", Some(to.into()));
        }
        _ => {
            // Elsewhere, and written another way.
            let mut it = p.remove(k);
            it.file = d.of(4);
            it.airy = !it.airy;
            p.insert(d.of(p.len() + 1), it);
        }
    }
}

/// What of an item a yes is about.
fn content(parts: &BTreeMap<String, String>) -> BTreeMap<&String, &String> {
    let no = ["status", "obsolete", "owner"];
    (parts.iter())
        .filter(|(k, _)| !no.contains(&k.as_str()))
        .filter(|(k, _)| !k.starts_with("link ") && !k.starts_with("review of "))
        .collect()
}

/// Each yes of `m`, an item in the merge, that no version before has with this content.
fn joined_plainly(
    base: &Option<BTreeMap<String, String>>,
    sides: &[Option<BTreeMap<String, String>>; 2],
    m: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    if m.contains_key("obsolete") {
        return out;
    }
    let all = || sides.iter().chain([base]).flatten();
    let together = |k: &str| all().any(|v| v.get(k) == m.get(k) && content(v) == content(m));
    let with = |k: &str| (0..2).find(|i| sides[*i].as_ref().is_some_and(|v| v.get(k) == m.get(k)));
    if m.get("status").is_some_and(|v| v == "agreed")
        && !together("status")
        && let Some(i) = with("status")
    {
        out.push(format!("by {i}: status agreed"));
    }
    for k in m.keys().filter(|k| k.starts_with("review of ")) {
        // Recorded on one branch since the start, the item changed on the other since then.
        let recorded = |i: usize| {
            let (one, two) = (sides[i].as_ref()?, sides[1 - i].as_ref()?);
            let new = one.get(k) == m.get(k)
                && match base {
                    Some(b) => b.get(k) != m.get(k) && content(two) != content(b),
                    None => two.get(k) != m.get(k) && content(two) != content(one),
                };
            new.then_some(i)
        };
        if !together(k)
            && let Some(i) = recorded(0).or_else(|| recorded(1))
        {
            out.push(format!("by {i}: {k}"));
        }
    }
    out
}

/// What is to be told, by the rule alone, of two branches with one start.
fn plainly(base: &Project, sides: [&Project; 2], merge: &Project) -> BTreeSet<String> {
    let find = |p: &Project, n: usize| p.iter().find(|i| i.n == n).map(|i| i.parts.clone());
    let all = [base, sides[0], sides[1], merge];
    let ids: BTreeSet<usize> = all.iter().flat_map(|p| p.iter().map(|i| i.n)).collect();
    let mut out = BTreeSet::new();
    for n in ids {
        let (b, m) = (find(base, n), find(merge, n));
        let s = sides.map(|p| find(p, n));
        let gone = |x: &Option<BTreeMap<String, String>>| {
            x.as_ref().is_none_or(|x| x.contains_key("obsolete"))
        };
        for i in 0..2 {
            let other = &s[1 - i];
            let counts = |k: &str| k != "owner" && k != "obsolete" && !k.starts_with("review");
            let differs = |of: &dyn Fn(&str) -> bool| {
                let empty = BTreeMap::new();
                let (x, y) = (
                    s[i].as_ref().unwrap_or(&empty),
                    b.as_ref().unwrap_or(&empty),
                );
                (x.keys().chain(y.keys())).any(|k| of(k) && x.get(k) != y.get(k))
            };
            let by_other = if m.is_none() {
                other.is_none()
            } else {
                gone(other)
            };
            if gone(&m) && by_other && !gone(&b) && !gone(&s[i]) && differs(&counts) {
                out.insert(format!("retired {n} by {i}"));
            }
            match (&b, &s[i], other, &m) {
                (None, Some(_), None, None) => drop(out.insert(format!("added {n} by {i}"))),
                (Some(b), None, Some(o), Some(_)) => {
                    let same = (o.keys().chain(b.keys()))
                        .all(|k| k.starts_with("review") || o.get(k) == b.get(k));
                    if same {
                        out.insert(format!("removed {n} by {i}"));
                    }
                }
                _ => {}
            }
        }
        if s.iter().all(Option::is_some) && m.is_none() {
            out.insert(format!("dropped {n}"));
        }
        let Some(m) = &m else { continue };
        out.extend(
            joined_plainly(&b, &s, m)
                .iter()
                .map(|j| format!("joined {n} {j}")),
        );
        let none = BTreeMap::new();
        let base = b.as_ref().unwrap_or(&none);
        let parts: BTreeSet<&String> = (s.iter().flatten().chain([m, base]))
            .flat_map(BTreeMap::keys)
            .collect();
        for k in parts {
            let link = k.replace("review of", "link");
            if *k != link && !m.contains_key(&link) {
                continue;
            }
            let mut told = false;
            for i in 0..2 {
                let Some(mine) = &s[i] else { continue };
                let theirs = s[1 - i].as_ref().unwrap_or(&none).get(k);
                let (x, was, now) = (mine.get(k), base.get(k), m.get(k));
                let chosen = theirs != was && theirs == now;
                if x != now && x != was && (now == was || now.is_none()) && !chosen {
                    let without = if x.is_none() { "without " } else { "" };
                    out.insert(format!("changed {n} by {i}: {without}{k}"));
                    told = true;
                }
            }
            let all_had = s
                .iter()
                .all(|s| s.as_ref().is_some_and(|s| s.contains_key(k)));
            if !told && all_had && !m.contains_key(k) {
                out.insert(format!("dropped {n}: {k}"));
            }
        }
    }
    out
}

/// The same words of what tyr tells; `sides` by their commits.
fn told_of(found: &Option<NotKept>, sides: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(found) = found else { return out };
    assert_eq!(found.unknown, None);
    assert!(!found.lines.is_empty() && !found.warnings().is_empty());
    let number = |i: &ItemSummary| usize::from_str_radix(&i.id[..8], 16).unwrap();
    let side = |c: &String| sides.iter().position(|s| s == c).unwrap();
    for s in &found.sides {
        for l in &s.items {
            let (n, i, what) = (number(&l.item), side(&s.commit), l.change.word());
            if l.parts.is_empty() {
                out.insert(format!("{what} {n} by {i}"));
            }
            for p in &l.parts {
                out.insert(format!("{what} {n} by {i}: {p}"));
            }
        }
    }
    for l in &found.dropped {
        let n = number(&l.item);
        if l.parts.is_empty() {
            out.insert(format!("dropped {n}"));
        }
        out.extend(l.parts.iter().map(|p| format!("dropped {n}: {p}")));
    }
    for j in &found.joined {
        let (n, i) = (number(&j.item), side(&j.by));
        assert!(!j.parts.is_empty());
        let what = match (&j.link, &j.field, &j.value) {
            (Some(link), ..) => format!("review of {link}"),
            (_, Some(field), Some(value)) => format!("{field} {value}"),
            _ => panic!("{j:?}"),
        };
        out.insert(format!("joined {n} by {i}: {what}"));
    }
    for r in &found.retired {
        for c in &r.changed_by {
            out.insert(format!("retired {} by {}", number(&r.item), side(c)));
        }
    }
    out
}

/// The merges of the random tests: the start, both branches and the merge of each.
fn at_random(seed: u64, kinds: usize) -> [Project; 4] {
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut base: Project = (0..5).map(new).collect();
    for (n, it) in base.iter_mut().enumerate() {
        let to = format!("refines {:08x}", (n + 1) % 4);
        it.parts.insert(format!("link {to}"), String::new());
        if n % 2 > 0 {
            continue;
        }
        it.parts.insert("status".into(), "agreed".into());
        let review = format!("v2:sha256:{n:016x}");
        it.parts.insert(format!("review of {to}"), review);
    }
    let mut fresh = 10;
    for _ in 0..4 {
        change(&mut base, &mut d, &mut fresh, kinds);
    }
    let (mut one, mut two) = (base.clone(), base.clone());
    if d.of(3) == 0 {
        // The same change on both.
        let (mut same, mut f) = (Dice(seed + 1), fresh);
        change(&mut one, &mut same, &mut f, kinds);
        change(&mut two, &mut Dice(seed + 1), &mut fresh, kinds);
    }
    for _ in 0..1 + d.of(4) {
        change(&mut one, &mut d, &mut fresh, kinds);
    }
    for _ in 0..1 + d.of(4) {
        change(&mut two, &mut d, &mut fresh, kinds);
    }
    // The merge: of each item one of the versions whole, or each part from one of them,
    // or as git joins them: from the branch that changed it.
    let find = |p: &Project, n: usize| p.iter().find(|i| i.n == n).cloned();
    let ids: BTreeSet<usize> = [&base, &one, &two]
        .iter()
        .flat_map(|p| p.iter().map(|i| i.n))
        .collect();
    let mut merge = Project::new();
    for n in ids {
        let of = [find(&base, n), find(&one, n), find(&two, n)];
        let mut taken = of[d.of(3)].clone();
        let how = d.of(6);
        if let Some(it) = &mut taken
            && how < 5
        {
            let there: Vec<&Plain> = of.iter().flatten().collect();
            let keys: BTreeSet<&String> = there.iter().flat_map(|i| i.parts.keys()).collect();
            it.parts.clear();
            for k in keys {
                let from = match &of {
                    [Some(b), Some(one), Some(two)] if how > 2 => {
                        match one.parts.get(k) == b.parts.get(k) {
                            true => two,
                            false => one,
                        }
                    }
                    _ => there[d.of(there.len())],
                };
                if let Some(v) = from.parts.get(k) {
                    it.parts.insert(k.clone(), v.clone());
                }
            }
            for part in ["text", "key"] {
                let of = &there[0].parts[part];
                it.parts.entry(part.into()).or_insert_with(|| of.clone());
            }
            // A review stands in its link.
            let has = it.parts.clone();
            (it.parts).retain(|k, _| has.contains_key(&k.replace("review of", "link")));
            it.file = d.of(4);
        }
        // Now and then the merge drops what every version has.
        merge.extend(taken.filter(|_| d.of(30) > 0));
    }
    [base, one, two, merge]
}

/// <tyr-item id="6c1f0a52-7d3e-4b98-a4c7-90e2d5b81f36" type="unittest">
/// Of 400 merges made at random (texts, fields, links, reviews, obsolete marks, items added,
/// removed and moved, the same change on both branches, any mix of the versions as the
/// result), tyr tells just what a plain comparison of the four versions finds: nothing that is
/// there, everything that is gone.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn random_merges_are_told_as_a_plain_comparison_finds() {
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut import = Import::default();
    let merges: Vec<([Project; 4], [usize; 4])> = (1..=400)
        .map(|seed| {
            let of = at_random(seed, KINDS);
            let b = import.commit(&[], &files(&of[0]));
            let (x, y) = (
                import.commit(&[b], &files(&of[1])),
                import.commit(&[b], &files(&of[2])),
            );
            (
                of.clone(),
                [b, x, y, import.commit(&[x, y], &files(&of[3]))],
            )
        })
        .collect();
    import.write(d.path());
    let ws = on(d.path(), merges[0].1[3]);
    let (mut loud, mut kinds) = (0, BTreeMap::new());
    for (seed, (of, marks)) in merges.iter().enumerate() {
        let rev = format!("c{}", marks[3]);
        let sides = git(
            d.path(),
            &["rev-parse", &format!("{rev}^1"), &format!("{rev}^2")],
        );
        let sides: Vec<String> = sides.lines().map(str::to_string).collect();
        let want = plainly(&of[0], [&of[1], &of[2]], &of[3]);
        // The item of a link's target may be of any version: named by its id or its key.
        let have = told_of(&asked(&ws, &rev), &sides);
        let have: BTreeSet<String> = have.iter().map(|s| by_id(s, &ws)).collect();
        assert_eq!(have, want, "seed {}: {of:#?}", seed + 1);
        loud += usize::from(!want.is_empty());
        for w in want {
            let kind = match w.starts_with("joined ") && w.contains("review of ") {
                true => "reviewed",
                false => w.split(' ').next().unwrap(),
            };
            *kinds.entry(kind.to_string()).or_insert(0) += 1;
        }
    }
    assert!((80..380).contains(&loud), "{loud} of 400");
    assert_eq!(kinds.len(), 7, "{kinds:?}");
    assert!(kinds.values().all(|n| *n >= 5), "{kinds:?}");
}

/// `told` with the target of a link by its short id, as the plain comparison has it.
fn by_id(told: &str, ws: &Workspace) -> String {
    let Some((before, name)) = told.rsplit_once("refines ") else {
        return told.to_string();
    };
    match ws.resolve_any(name) {
        Ok(r) => format!("{before}refines {}", &ws.summary_ref(r).id[..8]),
        Err(_) => told.to_string(),
    }
}

/// <tyr-item id="b7cb5afb-3fa5-4a8a-b4b8-a1e2a2f68025" type="unittest">
/// The reviews of an item that a merge joined with another text are found in work that grows
/// with its links, not with their square: an item with 400 links is no more than 64 times the
/// work of one with 25, and git is asked as often.
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn many_reviews_of_one_item_are_joined_in_one_go() {
    if !has_git() {
        return;
    }
    let work = |links: usize| {
        let d = tempfile::tempdir().unwrap();
        let mut base: Project = (0..=links).map(new).collect();
        for n in 1..=links {
            let link = format!("link refines {n:08x}");
            base[0].parts.insert(link, String::new());
        }
        let mut import = Import::default();
        let start = import.commit(&[], &files(&base));
        let (mut one, mut two) = (base.clone(), base);
        // What a review records of each target, as tyr calculates it.
        let text = files(&one).into_iter().map(|(_, t)| t).collect::<String>();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        std::fs::write(d.path().join("all.md"), text).unwrap();
        let all = crate::scan::Project::load(d.path()).unwrap();
        for it in all.items.iter().filter(|it| it.id != id(0)) {
            let print = crate::review::fingerprint(&all.model, it);
            (one[0].parts).insert(format!("review of refines {}", &it.id[..8]), print);
        }
        std::fs::remove_file(d.path().join("all.md")).unwrap();
        let mut merge = one.clone();
        for p in [&mut two, &mut merge] {
            p[0].parts.insert("text".into(), "Another text.".into());
        }
        let sides = [&one, &two].map(|p| import.commit(&[start], &files(p)));
        let m = import.commit(&sides, &files(&merge));
        import.write(d.path());
        let ws = on(d.path(), m);
        let _ = crate::vcs::take_runs();
        let _once = crate::vcs::once();
        let (found, made) = crate::alloc_count::allocations(|| of_the_last(&ws));
        assert_eq!(found.unwrap().joined.len(), links);
        (made, crate::vcs::take_runs().len())
    };
    let ((few, asked), (many, still)) = (work(25), work(400));
    assert_eq!(asked, still);
    let ratio = many as f64 / few as f64;
    assert!(ratio < crate::growth::LIMIT, "{few} and {many}: {ratio:.1}");
}

/// A start, and a merge of two branches from it: the second one's change dropped or kept.
/// Between, `commits` commits on both branches, of another file.
fn long(import: &mut Import, items: usize, commits: usize, kept: bool) -> usize {
    let base: Project = (0..items).map(new).collect();
    let with = |p: &Project, note: usize| {
        let mut f = files(p);
        f.push(("notes.txt".into(), format!("Note {note}.\n")));
        f
    };
    let start = import.commit(&[], &with(&base, 0));
    let mut two = base.clone();
    two[1].parts.insert("limit".into(), "7".into());
    let (mut a, mut b) = (start, import.commit(&[start], &with(&two, 0)));
    for n in 0..commits {
        a = import.commit(&[a], &with(&base, n + 1));
        b = import.commit(&[b], &with(&two, 0));
    }
    import.commit(&[a, b], &with(if kept { &two } else { &base }, commits))
}

/// <tyr-item id="c2f7d8e0-15a9-4b36-9d4e-6a03b7f51c28" type="unittest">
/// What `check` asks of git: one question at a commit that is no merge, and at a merge a
/// handful, as many after 200 commits on both branches as after two, and for a project of 300
/// items as for one of three; none without `vcs: git`.
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_check_asks_git_little() {
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut import = Import::default();
    let short = long(&mut import, 3, 1, false);
    let far = long(&mut import, 3, 100, false);
    let large = long(&mut import, 300, 1, false);
    let kept = long(&mut import, 3, 1, true);
    let plain = import.commit(&[short], &files(&(0..3).map(new).collect()));
    import.write(d.path());
    let runs = |mark: usize| {
        let ws = on(d.path(), mark);
        let _ = crate::vcs::take_runs();
        let _once = crate::vcs::once();
        let found = of_the_last(&ws);
        (
            found.map(|n| n.sides[0].items.len()),
            crate::vcs::take_runs(),
        )
    };
    let (none, asked) = runs(plain);
    assert!(none.is_none());
    assert_eq!(asked.len(), 1, "{asked:?}");
    let (lost, few) = runs(short);
    assert_eq!(lost, Some(1));
    assert!(few.len() <= 8, "{few:?}");
    for (mark, lost) in [(far, Some(1)), (large, Some(1)), (kept, None)] {
        let (found, asked) = runs(mark);
        assert_eq!(found, lost);
        assert!(asked.len() <= few.len(), "{asked:?}");
    }
    let mut ws = on(d.path(), short);
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        MODEL.replace("vcs: git\n", ""),
    )
    .unwrap();
    ws.refresh().unwrap();
    let _ = crate::vcs::take_runs();
    assert!(of_the_last(&ws).is_none());
    assert_eq!(crate::vcs::take_runs().len(), 0);
}

/// <tyr-item id="4e9b06d3-7c51-42fa-8b6e-d1f5a20c39e7" type="unittest">
/// The user interfaces ask once whether the last commit is a merge, for 21 projects of one
/// repository together, and again only when the history changed; a project whose items the
/// merge keeps is compared once, and one that lacks a change is told until its files have it
/// back.
/// <tyr-link type="verifies" target="6e498ef3-8136-4006-b290-28d1878a9c36"></tyr-link>
/// </tyr-item>
#[test]
fn many_projects_of_one_repository_ask_once() {
    if !has_git() {
        return;
    }
    const PROJECTS: usize = 21;
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    git(root, &["init", "-q", "-b", "main"]);
    let write = |n: usize, items: &Project| {
        let dir = root.join(format!("p{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        for (f, t) in files(items) {
            std::fs::write(dir.join(f), t).unwrap();
        }
    };
    let commit = |what: &str| {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "--allow-empty", "-m", what]);
    };
    let base: Project = (0..3).map(new).collect();
    (0..PROJECTS).for_each(|n| write(n, &base));
    commit("First");
    git(root, &["switch", "-q", "-c", "side"]);
    let mut changed = base.clone();
    changed[1].parts.insert("limit".into(), "25".into());
    write(4, &changed);
    commit("Side");
    git(root, &["switch", "-q", "main"]);
    commit("Main");

    let mut spaces: Vec<(Workspace, crate::vcs::Watched)> = (0..PROJECTS)
        .map(|n| {
            let ws = Workspace::open(&root.join(format!("p{n}")), Access::ReadOnly).unwrap();
            (ws, Default::default())
        })
        .collect();
    let mut watching = Watching::default();
    // What each project is told, and the git runs that took.
    let mut look = |spaces: &mut Vec<(Workspace, crate::vcs::Watched)>| {
        let states: Vec<State> = (spaces.iter_mut())
            .map(|(ws, w)| w.look([&ws.project().model], false))
            .collect();
        let _ = crate::vcs::take_runs();
        let told: Vec<usize> = (spaces.iter().zip(&states).enumerate())
            .filter(|(_, ((ws, _), state))| !watching.warnings(ws, state).is_empty())
            .map(|(n, _)| n)
            .collect();
        (told, crate::vcs::take_runs().len())
    };
    assert_eq!(look(&mut spaces), (vec![], 1));
    assert_eq!(look(&mut spaces), (vec![], 0));

    git(root, &["merge", "-q", "-s", "ours", "-m", "Merge", "side"]);
    let (told, _) = look(&mut spaces);
    assert_eq!(told, [4]);
    let (told, runs) = look(&mut spaces);
    assert_eq!(told, [4]);
    assert!(runs <= 16, "of one project alone: {runs}");
    write(4, &changed);
    spaces[4].0.refresh().unwrap();
    assert_eq!(look(&mut spaces).0, Vec::<usize>::new());
    commit("Back");
    assert_eq!(look(&mut spaces), (vec![], 1));
}

/// <tyr-item id="0d668890-5862-454e-9d08-86a3c341ecad" type="unittest">
/// A user interface names the conflict in code that the last merge committed as long as it is in
/// the file, and asks git nothing more about it at each look, whatever is edited.
/// <tyr-link type="verifies" target="48f7b1d0-a075-4faf-b5dd-9597f56a869d"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_code_is_watched_without_git() {
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let write = |code: &str| {
        let item = "<tyr-item id=\"00000000-0000-4000-8000-000000000001\" type=\"req\">\nText.\n</tyr-item>\n";
        let example = "```\n<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n```\n";
        std::fs::write(
            root.join("r.md"),
            format!("{item}\n{example}\n```\n{code}```\n"),
        )
        .unwrap();
    };
    let commit = |m: &str| {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", m]);
    };
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(
        root.join("tyr-model.yaml"),
        "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
    )
    .unwrap();
    write("1\n");
    commit("First");
    git(root, &["switch", "-q", "-c", "side"]);
    write("2\n");
    commit("Side");
    git(root, &["switch", "-q", "main"]);
    write("3\n");
    commit("Main");
    git(root, &["merge", "-q", "-s", "ours", "--no-commit", "side"]);
    let left = "<<<<<<< HEAD\n3\n=======\n2\n>>>>>>> side\n";
    write(left);
    commit("Merge");

    let mut ws = Workspace::open(root, Access::ReadOnly).unwrap();
    let mut watched = crate::vcs::Watched::default();
    let mut watching = Watching::default();
    let mut look = |ws: &Workspace| {
        let state = watched.look([&ws.project().model], false);
        let _ = crate::vcs::take_runs();
        let told = watching.warnings(ws, &state);
        (told, crate::vcs::take_runs().len())
    };
    let (told, _) = look(&ws);
    assert!(
        told.len() == 1 && told[0].contains("no branch had: r.md:14;"),
        "{told:?}"
    );
    assert_eq!(look(&ws), (told.clone(), 0));
    write("4\n");
    ws.refresh().unwrap();
    assert_eq!(look(&ws), (vec![], 0));
    write(&format!("5\n{left}"));
    ws.refresh().unwrap();
    let (again, runs) = look(&ws);
    assert!(
        again[0].contains("r.md:15;") && runs == 0,
        "{again:?} {runs}"
    );
}

/// <tyr-item id="f6a01185-c75e-4c95-8286-0a0d249210fa" type="unittest">
/// Of 60 merges made at random, an item's log names each merge that did not keep a change of
/// the item, with just the parts that the diff of that merge names, and no merge that kept
/// it as lossy; also for an item that is gone.
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn the_log_of_an_item_names_what_the_diff_of_a_merge_does() {
    use crate::api::history::{LogArgs, log};
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut import = Import::default();
    let merges: Vec<([Project; 4], usize)> = (1..=60)
        .map(|seed| {
            // Without moves: of an item that one branch moved and the other removed, the log
            // does not say that.
            let of = at_random(seed, KINDS - 1);
            let b = import.commit(&[], &files(&of[0]));
            let (x, y) = (
                import.commit(&[b], &files(&of[1])),
                import.commit(&[b], &files(&of[2])),
            );
            let m = import.commit(&[x, y], &files(&of[3]));
            (of, m)
        })
        .collect();
    import.write(d.path());
    let (mut lossy, mut gone) = (0, 0);
    for (of, mark) in &merges {
        let ws = on(d.path(), *mark);
        let merge = git(d.path(), &["rev-parse", "HEAD"]);
        let whole = asked(&ws, "HEAD");
        let ids: BTreeSet<usize> = of.iter().flat_map(|p| p.iter().map(|i| i.n)).collect();
        for n in ids {
            let want = (whole.clone()).and_then(|l| l.only(|i| i.id == id(n)));
            let found = log(
                &ws,
                &LogArgs {
                    item: Some(id(n)),
                    ..LogArgs::default()
                },
            );
            let found = found.unwrap_or_else(|e| panic!("c{mark} {n}: {e}"));
            gone += usize::from(found.gone.is_some());
            assert_eq!(found.gone.is_some(), of[3].iter().all(|i| i.n != n));
            let mut told = found.commits.iter().filter_map(|c| {
                let lost = c.not_kept.clone()?;
                assert_eq!(c.commit.id, merge.trim());
                assert!(!lost.lines.is_empty());
                Some(lost)
            });
            let parts = |l: NotKept| {
                (
                    format!("{:?}{:?}{:?}", l.sides, l.dropped, l.joined),
                    l.retired.len(),
                )
            };
            assert_eq!(
                told.next().map(parts),
                want.clone().map(parts),
                "c{mark} {n}"
            );
            lossy += usize::from(want.is_some());
        }
    }
    assert!(lossy > 40 && gone > 10, "{lossy} lost, {gone} gone");
}

/// <tyr-item id="40c89b2f-fd90-4760-a8da-c5a055f1d187" type="unittest">
/// The log of an item asks git at most twice more for each merge that brought the item a
/// change of one branch, and nothing more for a merge that both branches left it alone in.
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_log_asks_little_of_each_merge() {
    use crate::api::history::{LogArgs, log};
    if !has_git() {
        return;
    }
    // Merges, each of a side that changed the item, or another item of its file.
    let runs = |merges: usize, which: usize| {
        let d = tempfile::tempdir().unwrap();
        let mut import = Import::default();
        let mut now: Project = (0..6).map(new).collect();
        let mut last = import.commit(&[], &files(&now));
        for n in 0..merges {
            let main = import.commit(&[last], &{
                let mut f = files(&now);
                f.push(("notes.txt".into(), format!("Note {n}.\n")));
                f
            });
            now[which].parts.insert("limit".into(), n.to_string());
            let side = import.commit(&[last], &files(&now));
            last = import.commit(&[main, side], &files(&now));
        }
        import.write(d.path());
        let ws = on(d.path(), last);
        let _ = crate::vcs::take_runs();
        let _once = crate::vcs::once();
        let args = LogArgs {
            item: Some(id(1)),
            ..LogArgs::default()
        };
        let found = log(&ws, &args).unwrap();
        assert!(found.commits.iter().all(|c| c.not_kept.is_none()));
        (found.commits.len(), crate::vcs::take_runs().len())
    };
    let ((_, none), (listed, twelve)) = (runs(0, 1), runs(12, 1));
    assert_eq!(listed, 13);
    // And one that then reads the versions the branches began at.
    assert!(twelve <= none + 2 * 12 + 1, "{none} {twelve}");
    let (listed, other) = runs(12, 4);
    assert_eq!((listed, other), (1, none));
}
