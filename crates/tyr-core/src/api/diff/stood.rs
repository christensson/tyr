//! Where a new item's text stood before: a requirement split in two leaves a sentence struck out
//! in the old item and the same one in a new item, and nothing else joins the two. Said only of
//! whole sentences that stood in one item, stand there no longer, and stand in no item but the
//! new one: a copy, and words that several items share, tell nothing.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{ItemChange, ItemDiff};
use crate::api::ItemSummary;
use crate::api::history::{At, ScanCache, Versions, in_project, version};
use crate::check::Passage;
use crate::scan::{Item, Project};
use crate::vcs::{FileStatus, Reads, Vcs};

/// A sentence shorter than this (in characters) says nothing of where it is from.
const LONG: usize = 30;

/// So many sentences are looked for by their words before an item's text is read.
const FEW: usize = 16;

/// The items in which the text of an added item stood in the old version, and stands no longer.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct StoodIn {
    /// In the order of its text.
    pub items: Vec<ItemSummary>,
    /// All of its text stood there, headings apart; false for a part of it, and where it holds a
    /// block of code, which is not compared.
    pub whole: bool,
}

impl StoodIn {
    /// As every front end says it below the item `own`: `its text stood in R-2`, `part of its text
    /// stood in R-2 and R-5`.
    pub fn words(&self, own: &ItemSummary) -> String {
        let name = |i: &ItemSummary| match i.name() == own.name() {
            // Its key went to the new item.
            true => format!("{} ({})", i.full_name(), i.short_id),
            false => i.full_name(),
        };
        let names: Vec<String> = self.items.iter().map(name).collect();
        let names = match &names[..] {
            [all @ .., last] if !all.is_empty() => format!("{} and {last}", all.join(", ")),
            _ => names.concat(),
        };
        let what = if self.whole { "its" } else { "part of its" };
        format!("{what} text stood in {names}")
    }

    /// Without the items `keep` does not know; `None` when none is left.
    pub(super) fn only(mut self, keep: impl Fn(&ItemSummary) -> bool) -> Option<StoodIn> {
        let all = self.items.len();
        self.items.retain(keep);
        self.whole &= self.items.len() == all;
        (!self.items.is_empty()).then_some(self)
    }
}

/// The long sentences of an item's text, each once.
fn long(it: &Item) -> impl Iterator<Item = String> {
    #[cfg(test)]
    crate::growth::step_by(it.data.len());
    let mut seen = HashSet::new();
    (crate::check::passages(&it.data).into_iter()).filter_map(move |p| match p {
        Passage::Sentence(s) if s.chars().count() >= LONG && seen.insert(s.clone()) => Some(s),
        _ => None,
    })
}

/// The words of a text, without the marks around and between them: a sentence in bold, in a
/// table, in a block of code or broken over lines has the same.
fn words(text: &str) -> Vec<&str> {
    #[cfg(test)]
    crate::growth::step_by(text.len());
    (text.split(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect()
}

/// By so many of its first words a sentence is looked up.
const FIRST: usize = 8;

/// A sentence that an old item had and a new one has.
struct Moved<'a> {
    text: String,
    new: &'a str,
    stood: &'a str,
}

/// Take out of `moved` the sentences whose words stand in one of `texts`, each with its item's
/// id, but for the item that `own` gives.
fn without_those_in<'m, 't>(
    moved: &mut Vec<Moved<'m>>,
    texts: impl Iterator<Item = (&'t str, &'t str)>,
    own: impl Fn(&Moved<'m>) -> &'m str,
) {
    let mut there: HashSet<usize> = HashSet::new();
    {
        let said: Vec<Vec<&str>> = moved.iter().map(|m| words(&m.text)).collect();
        let mut by_first: HashMap<&[&str], Vec<usize>> = HashMap::new();
        for (k, s) in said.iter().enumerate() {
            by_first
                .entry(&s[..s.len().min(FIRST)])
                .or_default()
                .push(k);
        }
        let lengths: BTreeSet<usize> = by_first.keys().map(|f| f.len()).collect();
        for (id, text) in texts {
            // Few sentences: a text that lacks a word of each is not taken apart.
            if said.len() <= FEW {
                #[cfg(test)]
                crate::growth::step_by(text.len());
                if !said.iter().any(|s| s.iter().all(|w| text.contains(w))) {
                    continue;
                }
            }
            let text = words(text);
            for &n in &lengths {
                for (at, first) in text.windows(n).enumerate() {
                    for &k in by_first.get(first).into_iter().flatten() {
                        if own(&moved[k]) != id && text[at..].starts_with(&said[k]) {
                            there.insert(k);
                        }
                    }
                }
            }
        }
    }
    let mut k = 0;
    moved.retain(|_| {
        k += 1;
        !there.contains(&(k - 1))
    });
}

/// The items of the files that did not change between the two versions, by id with their texts,
/// as the newer one (`head`) has them: `None` where that cannot be read.
fn others<'p>(
    project: &'p Project,
    v: &Versions,
    head: (&dyn Vcs, At),
) -> Option<Vec<(Cow<'p, str>, Cow<'p, str>)>> {
    let known = |it: &Item| v.now.contains_key(&it.id) || v.before.contains_key(&it.id);
    let (vcs, at) = head;
    let rev = match at {
        At::WorkingTree => None,
        At::Rev(rev) | At::Made(rev) => Some(rev),
        At::Nowhere => return None,
    };
    let model = &project.model;
    // What changed since then is read as it was.
    let since = match rev {
        Some(rev) => (vcs.changed(rev, None, &Reads::new(model, &project.known_files))).ok()?,
        None => Vec::new(),
    };
    let later: HashSet<&str> = since.iter().map(|c| c.path.as_str()).collect();
    let mut out: Vec<(Cow<str>, Cow<str>)> = (project.items.iter())
        .filter(|it| !known(it) && !later.contains(it.file.as_str()))
        .map(|it| (it.id.as_str().into(), it.data.as_str().into()))
        .collect();
    let mut cache = ScanCache::default();
    for c in &since {
        if c.status == FileStatus::Added || v.has_file(&c.path) || !in_project(model, &c.path) {
            continue;
        }
        let at = rev.map_or(At::WorkingTree, At::Rev);
        let then = version(model, vcs, &mut cache, c.old.as_deref(), at, &c.path).ok()?;
        for it in then.iter().flat_map(|s| &s.items).filter(|it| !known(it)) {
            out.push((it.id.clone().into(), it.data.clone().into()));
        }
    }
    Some(out)
}

/// Say of each added item in `items`, of `project` (an external one: `pid`), where its text
/// stood; `head` is where the newer version is read. What the versions hold are the items of the
/// changed files; those of the others are looked at only where a sentence was found.
pub(super) fn mark(
    project: &Project,
    pid: Option<&str>,
    v: &Versions,
    head: (&dyn Vcs, At),
    items: &mut [ItemDiff],
) {
    // Made from the text of its document: that is said already.
    let is_new = |d: &ItemDiff| d.change == ItemChange::Added && d.prose.is_none();
    // Each long sentence with the new item that has it, and the old one it stood in.
    let mut found: HashMap<String, (&str, Option<&str>)> = HashMap::new();
    for d in items.iter().filter(|d| is_new(d)) {
        if let Some((id, (it, _))) = v.now.get_key_value(v.name(&d.item, false)) {
            for s in long(it) {
                found.entry(s).or_insert((id, None));
            }
        }
    }
    if found.is_empty() {
        return;
    }
    let changed = || {
        (v.before.iter())
            .filter(|(id, (old, _))| v.now.get(*id).is_none_or(|(now, _)| now.data != old.data))
    };
    for (id, (old, _)) in changed() {
        for s in long(old) {
            if let Some((_, stood @ None)) = found.get_mut(&s) {
                *stood = Some(id);
            }
        }
    }
    let mut moved: Vec<Moved> = (found.into_iter())
        .filter_map(|(text, (new, stood))| {
            let stood = stood?;
            Some(Moved { text, new, stood })
        })
        .collect();
    // It stood in no other item, and none but the new one has it now: not the one it stood in,
    // nor any other, however it is written there.
    if !moved.is_empty() {
        let old = changed().map(|(id, (it, _))| (id.as_str(), it.data.as_str()));
        without_those_in(&mut moved, old, |m| m.stood);
    }
    if !moved.is_empty() {
        let now = (v.now.iter()).map(|(id, (it, _))| (id.as_str(), it.data.as_str()));
        without_those_in(&mut moved, now, |m| m.new);
    }
    if !moved.is_empty() {
        let Some(others) = others(project, v, head) else {
            return;
        };
        let others = others.iter().map(|(id, text)| (id.as_ref(), text.as_ref()));
        without_those_in(&mut moved, others, |m| m.new);
    }
    let found: HashMap<&str, (&str, &str)> = (moved.iter())
        .map(|m| (m.text.as_str(), (m.new, m.stood)))
        .collect();

    for d in items.iter_mut().filter(|d| is_new(d)) {
        let Some((name, (it, _))) = v.now.get_key_value(v.name(&d.item, false)) else {
            continue;
        };
        let mut from: Vec<&str> = Vec::new();
        for s in long(it) {
            if let Some((new, stood)) = found.get(s.as_str())
                && new == name
                && !from.contains(stood)
            {
                from.push(stood);
            }
        }
        if from.is_empty() {
            continue;
        }
        let old: Vec<&Item> = from.iter().map(|id| &v.before[*id].0).collect();
        let there: BTreeSet<Passage> = (old.iter())
            .flat_map(|it| crate::check::passages(&it.data))
            .collect();
        let whole = (crate::check::passages(&it.data).iter())
            .all(|p| *p == Passage::Heading || *p != Passage::Code && there.contains(p));
        let summary = |(name, old): (&str, &Item)| ItemSummary {
            project: pid.map(str::to_string),
            ..ItemSummary::new(project, v.now.get(name).map_or(old, |(it, _)| it))
        };
        d.stood_in = Some(StoodIn {
            items: from.into_iter().zip(old).map(summary).collect(),
            whole,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::api::diff::{DiffArgs, DiffResult, Part, diff};
    use crate::api::{Access, Workspace};

    const MODEL: &str = "id: here\nvcs: git\nexternals:\n  - {id: farm, path: farm}\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: who, type: string}\n";
    const HOLD: &str = "The brake shall hold the vehicle on a slope of 8 degrees.";
    const LAMP: &str = "The lamp shall light within 20 ms of the pedal press.";
    const LOG: &str = "The unit shall write each fault to its log with the time.";

    fn git(dir: &Path, args: &[&str]) -> bool {
        (crate::vcs::command_outside_repository("git"))
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .is_ok_and(|o| o.status.success())
    }

    fn item(n: usize, text: &str) -> String {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-{n:012}\" type=\"req\" key=\"R-{n}\">\n{text}\n</tyr-item>\n\n"
        )
    }

    type Files<'a> = &'a [(&'a str, Vec<(usize, String)>)];

    /// The files as they are to be, and none beside them.
    fn write(root: &Path, files: Files) {
        for f in ["a.md", "b.md", "farm/c.md"] {
            let _ = std::fs::remove_file(root.join(f));
        }
        for (f, items) in files {
            let text: String = items.iter().map(|(n, t)| item(*n, t)).collect();
            std::fs::write(root.join(f), text).unwrap();
        }
    }

    /// A project with `base` committed and `head` in its files; `None` without git.
    fn project(base: Files, head: Files) -> Option<(tempfile::TempDir, Workspace)> {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("farm")).unwrap();
        std::fs::write(root.join("tyr-model.yaml"), MODEL).unwrap();
        let farm = MODEL.replace("id: here", "id: farm");
        let farm = farm.replace("externals:\n  - {id: farm, path: farm}\n", "");
        std::fs::write(root.join("farm/tyr-model.yaml"), farm).unwrap();
        write(&root, base);
        if !git(&root, &["init", "-q"]) {
            eprintln!("git is not installed: skipped");
            return None;
        }
        assert!(git(&root, &["add", "-A"]) && git(&root, &["commit", "-qm", "base"]));
        write(&root, head);
        let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
        Some((d, ws))
    }

    fn said_of(r: &DiffResult) -> Vec<String> {
        let one = |d: &ItemDiff| {
            let words = d.stood_in.as_ref()?.words(&d.item);
            Some(format!("{}: {words}", d.item.full_name()))
        };
        r.items.iter().filter_map(one).collect()
    }

    /// What `diff` says of the new items between the two.
    fn said(base: Files, head: Files) -> Option<Vec<String>> {
        let (_d, ws) = project(base, head)?;
        Some(said_of(&diff(&ws, &DiffArgs::default()).unwrap()))
    }

    fn both(a: &str, b: &str) -> String {
        format!("{a} {b}")
    }

    /// <tyr-item id="6d3b886f-d7f2-42d1-be7d-b4cd4c03c6a0" type="unittest">
    /// After a split a new item is said to hold text that stood in the old one: all of it, or a
    /// part where it says more or holds code; also with its lines broken elsewhere, in another
    /// file, from an item that is gone, from two items, in another project, and for one item
    /// asked for alone.
    /// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_says_where_the_text_stood() {
        let whole = both(HOLD, LAMP);
        let base = [(
            "a.md",
            vec![(2, whole.clone()), (5, both(LOG, "It holds."))],
        )];
        let split = |new: &str| {
            vec![
                (2, HOLD.to_string()),
                (9, new.to_string()),
                (5, both(LOG, "It holds.")),
            ]
        };
        let Some(of) = said(&base, &[("a.md", split(LAMP))]) else {
            return;
        };
        assert_eq!(of, ["R-9: its text stood in R-2"]);
        let one = |new: &str| said(&base, &[("a.md", split(new))]).unwrap();
        let part = ["R-9: part of its text stood in R-2"];
        assert_eq!(
            one(&format!(
                "## Lamp\n\n- {}",
                LAMP.replace("light within", "light\n  within")
            )),
            ["R-9: its text stood in R-2"]
        );
        assert_eq!(one(&both(LAMP, "It shall be red.")), part);
        assert_eq!(one(&format!("{LAMP}\n\n```c\nlamp();\n```")), part);
        // The old item is gone, and the new one in another file.
        let of = said(
            &base,
            &[
                ("a.md", vec![(5, both(LOG, "It holds."))]),
                ("b.md", vec![(9, LAMP.into())]),
            ],
        );
        assert_eq!(of.unwrap(), ["R-9: its text stood in R-2"]);
        let head = [(
            "a.md",
            vec![
                (2, HOLD.into()),
                (5, "It holds.".into()),
                (9, both(LAMP, LOG)),
            ],
        )];
        assert_eq!(
            said(&base, &head).unwrap(),
            ["R-9: its text stood in R-2 and R-5"]
        );
        let (_d, ws) = project(&base, &head).unwrap();
        let args = DiffArgs {
            item: Some("R-9".into()),
            ..Default::default()
        };
        assert_eq!(said_of(&diff(&ws, &args).unwrap()).len(), 1);
        let farm = |items| [("farm/c.md", items)];
        let of = said(
            &farm(vec![(2, whole)]),
            &farm(vec![(2, HOLD.into()), (9, LAMP.into())]),
        );
        assert_eq!(of.unwrap(), ["farm:R-9: its text stood in farm:R-2"]);
    }

    /// <tyr-item id="69d19566-4c39-46e9-8814-672e7c1fe0b5" type="unittest">
    /// Nothing is said of a new item whose sentence still stands in the old one (a copy) or in
    /// any other item, of a file that changed or not; that stood in two items; that two new
    /// items have; that is short, changed by a word, a heading, a table's row or code; nor of
    /// text moved within an item, taken over by an item that was there, or that stood in another
    /// project; nor where another item or the old one still has the words, however written.
    /// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_guess_is_not_said() {
        let r2 = |more: &str| (2, both(HOLD, more));
        let none = |what: &str, base: Files, head: Files| {
            if let Some(of) = said(base, head) {
                assert_eq!(of, Vec::<String>::new(), "{what}");
            }
        };
        let (hold, lamp) = (|| (2, HOLD.to_string()), || (9, LAMP.to_string()));
        none(
            "a copy",
            &[("a.md", vec![r2(LAMP)])],
            &[("a.md", vec![r2(LAMP), lamp()])],
        );
        none(
            "a copy of a changed item",
            &[("a.md", vec![r2(LAMP)])],
            &[("a.md", vec![(2, format!("- {LAMP}\n- It holds.")), lamp()])],
        );
        for file in ["a.md", "b.md"] {
            let more = |mut items: Vec<(usize, String)>| match file {
                "a.md" => {
                    items.push((3, both("It is red.", LAMP)));
                    vec![("a.md", items)]
                }
                _ => vec![
                    ("a.md", items),
                    ("b.md", vec![(3, both("It is red.", LAMP))]),
                ],
            };
            none(
                "in another item too",
                &more(vec![r2(LAMP)]),
                &more(vec![hold(), lamp()]),
            );
        }
        none(
            "it stood in two",
            &[("a.md", vec![r2(LAMP), (3, both(LOG, LAMP))])],
            &[("a.md", vec![hold(), (3, LOG.into()), lamp()])],
        );
        none(
            "two new ones",
            &[("a.md", vec![r2(LAMP)])],
            &[("a.md", vec![hold(), lamp(), (8, both(LAMP, "It is red."))])],
        );
        let written = [
            LAMP.replace("shall", "**shall**"),
            LAMP.trim_end_matches('.').to_string(),
            LAMP.replace('.', ", and stay on."),
            format!("## {LAMP}"),
            format!("| what |\n|---|\n| {LAMP} |"),
            format!("```c\n// {LAMP}\n```"),
            format!("<!-- {LAMP} -->"),
        ];
        for still in &written {
            let base = [("a.md", vec![r2(LAMP)]), ("b.md", vec![(3, still.clone())])];
            let there = [("a.md", vec![hold(), lamp()]), base[1].clone()];
            none(still, &base, &there);
            let old = (2, format!("{HOLD}\n\n{still}"));
            none(still, &base[..1], &[("a.md", vec![old, lamp()])]);
        }
        let gone = |text: &str, new: &str| {
            none(
                text,
                &[("a.md", vec![(2, format!("{HOLD}\n\n{text}"))])],
                &[("a.md", vec![hold(), (9, new.into())])],
            );
        };
        gone("It shall be red and loud.", "It shall be red and loud.");
        gone(LAMP, &LAMP.replace("20 ms", "30 ms"));
        gone(
            "## The lamp lights with the pedal press",
            "## The lamp lights with the pedal press\n\nIt is red.",
        );
        gone(
            "| the lamp lights | within 20 ms of the press |\n|---|---|",
            "| the lamp lights | within 20 ms of the press |\n|---|---|",
        );
        gone(
            "```c\nlamp_on_within(20, press, always);\n```",
            "```c\nlamp_on_within(20, press, always);\n```",
        );
        none(
            "within one",
            &[("a.md", vec![r2(LAMP)])],
            &[("a.md", vec![(2, both(LAMP, HOLD))])],
        );
        none(
            "one that was there",
            &[("a.md", vec![r2(LAMP), (3, "It is red.".into())])],
            &[("a.md", vec![hold(), (3, both("It is red.", LAMP))])],
        );
        none(
            "another project",
            &[("a.md", vec![]), ("farm/c.md", vec![r2(LAMP)])],
            &[("a.md", vec![lamp()]), ("farm/c.md", vec![hold()])],
        );
    }

    /// <tyr-item id="49c00465-33a3-4bf9-9d02-05bba055054c" type="unittest">
    /// Between two commits it goes by the items as the newer one had them, whatever was changed
    /// later: a sentence that another item had then is not said to have moved, and one that
    /// another got since is; for `--head`, `-c` and the log alike.
    /// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_older_version_is_read_as_it_was() {
        let split = |other: &str| {
            let other = ("b.md", vec![(3, other.to_string())]);
            let base = [("a.md", vec![(2, both(HOLD, LAMP))]), other.clone()];
            let head = [("a.md", vec![(2, HOLD.into()), (9, LAMP.into())]), other];
            (base, head)
        };
        let named = vec!["R-9: its text stood in R-2".to_string()];
        for (then, since, said) in [(LAMP, LOG, vec![]), (LOG, LAMP, named)] {
            let (base, head) = split(then);
            let Some((d, _)) = project(&base, &head) else {
                return;
            };
            let root = d.path().canonicalize().unwrap();
            assert!(git(&root, &["commit", "-qam", "split"]));
            let (_, later) = split(since);
            write(&root, &later);
            for committed in [false, true] {
                if committed {
                    assert!(git(&root, &["commit", "-qam", "later"]));
                }
                let (at, before) = match committed {
                    false => ("HEAD", "HEAD~1"),
                    true => ("HEAD~1", "HEAD~2"),
                };
                let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
                let between = DiffArgs {
                    base: Some(before.into()),
                    head: Some(at.into()),
                    ..Default::default()
                };
                let commit = DiffArgs {
                    commit: Some(at.into()),
                    ..Default::default()
                };
                for args in [between, commit] {
                    assert_eq!(said_of(&diff(&ws, &args).unwrap()), said, "{since}");
                }
                let args = crate::api::history::LogArgs {
                    patch: true,
                    ..Default::default()
                };
                let log = crate::api::history::log(&ws, &args).unwrap();
                let split = (log.commits.iter()).find(|c| c.commit.summary == "split");
                let words = (split.unwrap().diffs.iter()).filter_map(|d| {
                    Some(format!(
                        "{}: {}",
                        d.item.name(),
                        d.stood_in.as_ref()?.words(&d.item)
                    ))
                });
                assert_eq!(words.collect::<Vec<_>>(), said, "{since}");
            }
        }
    }

    /// <tyr-item id="8107433e-36e7-4082-afb4-8de55e32a20a" type="unittest">
    /// With a query only an item that the query finds is named as where the text stood; without
    /// the text asked for, none.
    /// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_the_query_does_not_find_is_not_named() {
        let base = [("a.md", vec![(2, both(HOLD, LAMP))])];
        let head = [("a.md", vec![(2, HOLD.into()), (9, LAMP.into())])];
        let Some((_d, ws)) = project(&base, &head) else {
            return;
        };
        let of = |query: Option<&str>, only: Vec<Part>| {
            let args = DiffArgs {
                query: query.map(str::to_string),
                only,
                ..Default::default()
            };
            let r = diff(&ws, &args).unwrap();
            assert!(r.items.iter().any(|d| d.item.name() == "R-9"));
            said_of(&r)
        };
        let named = ["R-9: its text stood in R-2"];
        assert_eq!(of(Some("type == \"req\""), Vec::new()), named);
        assert_eq!(of(Some("key == \"R-9\""), Vec::new()), Vec::<String>::new());
        assert_eq!(of(None, vec![Part::Fields]), Vec::<String>::new());
    }

    /// <tyr-item id="6ee0d56a-f630-4a6f-b878-59c06b44d8e3" type="unittest">
    /// Where no item is new, or none of its sentences stood elsewhere, no other text is read for
    /// it but that which changed, however many items the project has; where one is found, each
    /// other item is read once.
    /// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_changed_text_is_read() {
        let work = |n: usize, head: Vec<(usize, String)>| {
            let many = || -> Vec<(usize, String)> {
                (100..100 + n)
                    .map(|k| (k, format!("The part {k} shall hold its place in the row.")))
                    .collect()
            };
            let mut a = many();
            a.push((2, both(HOLD, LAMP)));
            let base = [
                ("a.md", a),
                (
                    "b.md",
                    (0..n)
                        .map(|k| {
                            (
                                5000 + k,
                                format!("The other part {k} shall hold its place."),
                            )
                        })
                        .collect(),
                ),
            ];
            let mut a = many();
            a.extend(head);
            let (_d, ws) = project(&base, &[("a.md", a), ("b.md", base[1].1.clone())])?;
            let (at, project) = (ws.vcs().unwrap(), ws.project());
            let changes = crate::api::version::changes(project, &*at, at.head(), None).unwrap();
            let v = crate::api::history::versions(
                &project.model,
                &*at,
                &mut Default::default(),
                (
                    crate::api::history::At::Rev(at.head()),
                    crate::api::history::At::WorkingTree,
                ),
                &changes.files,
            )
            .unwrap();
            let mut items: Vec<ItemDiff> =
                (diff(&ws, &DiffArgs::default()).unwrap().items.into_iter())
                    .map(|d| ItemDiff {
                        stood_in: None,
                        ..d
                    })
                    .collect();
            Some(
                crate::growth::steps(|| {
                    mark(
                        project,
                        None,
                        &v,
                        (&*at, crate::api::history::At::WorkingTree),
                        &mut items,
                    )
                })
                .1,
            )
        };
        let of = |head: Vec<(usize, String)>| Some((work(10, head.clone())?, work(160, head)?));
        let changed = |new: &str| vec![(2, HOLD.to_string()), (9, new.to_string())];
        let Some((small, large)) = of(vec![(2, HOLD.into())]) else {
            return;
        };
        assert_eq!((small, large), (0, 0));
        let (small, large) = of(changed("The horn shall sound while it is pressed.")).unwrap();
        assert_eq!(small, large);
        let (small, large) = of(changed(LAMP)).unwrap();
        assert!(large > small && large < 20 * small, "{small} {large}");
    }
}
