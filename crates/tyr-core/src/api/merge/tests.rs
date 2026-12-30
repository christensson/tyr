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
    "links:\n  - {name: refines, from: req, to: req}\n",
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
    for f in ["key", "limit", "owner"] {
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
    not_kept(ws, vcs.as_ref(), Merge::Commit(rev)).unwrap()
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

fn change(p: &mut Project, d: &mut Dice, fresh: &mut usize) {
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
    match d.of(14) {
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
        10 if p[k].parts.contains_key(&to) => {
            let review = to.replace("link", "review of");
            (p[k].parts).insert(review, format!("v2:sha256:{:016x}", d.of(3)));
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
        _ => {
            // Elsewhere, and written another way.
            let mut it = p.remove(k);
            it.file = d.of(4);
            it.airy = !it.airy;
            p.insert(d.of(p.len() + 1), it);
        }
    }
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
    for r in &found.retired {
        for c in &r.changed_by {
            out.insert(format!("retired {} by {}", number(&r.item), side(c)));
        }
    }
    out
}

/// The merges of the random tests: the start, both branches and the merge of each.
fn at_random(seed: u64) -> [Project; 4] {
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut base: Project = (0..5).map(new).collect();
    let mut fresh = 10;
    for _ in 0..4 {
        change(&mut base, &mut d, &mut fresh);
    }
    let (mut one, mut two) = (base.clone(), base.clone());
    if d.of(3) == 0 {
        // The same change on both.
        let (mut same, mut f) = (Dice(seed + 1), fresh);
        change(&mut one, &mut same, &mut f);
        change(&mut two, &mut Dice(seed + 1), &mut fresh);
    }
    for _ in 0..1 + d.of(4) {
        change(&mut one, &mut d, &mut fresh);
    }
    for _ in 0..1 + d.of(4) {
        change(&mut two, &mut d, &mut fresh);
    }
    // The merge: of each item one of the versions whole, or each part from one of them.
    let find = |p: &Project, n: usize| p.iter().find(|i| i.n == n).cloned();
    let ids: BTreeSet<usize> = [&base, &one, &two]
        .iter()
        .flat_map(|p| p.iter().map(|i| i.n))
        .collect();
    let mut merge = Project::new();
    for n in ids {
        let of = [find(&base, n), find(&one, n), find(&two, n)];
        let mut taken = of[d.of(3)].clone();
        if let Some(it) = &mut taken
            && d.of(2) == 0
        {
            let there: Vec<&Plain> = of.iter().flatten().collect();
            let keys: BTreeSet<&String> = there.iter().flat_map(|i| i.parts.keys()).collect();
            it.parts.clear();
            for k in keys {
                let from = there[d.of(there.len())];
                let link = from.parts.get(k);
                if let Some(v) = link {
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
        merge.extend(taken);
    }
    [base, one, two, merge]
}

/// <tyr-item id="6c1f0a52-7d3e-4b98-a4c7-90e2d5b81f36" type="unittest">
/// Of 200 merges made at random (texts, fields, links, reviews, obsolete marks, items added,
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
    let merges: Vec<([Project; 4], [usize; 4])> = (1..=200)
        .map(|seed| {
            let of = at_random(seed);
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
            *kinds
                .entry(w.split(' ').next().unwrap().to_string())
                .or_insert(0) += 1;
        }
    }
    assert!((40..190).contains(&loud), "{loud} of 200");
    assert_eq!(kinds.len(), 5, "{kinds:?}");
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
