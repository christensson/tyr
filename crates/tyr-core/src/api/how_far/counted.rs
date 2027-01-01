//! Which rows of a run's Results a number of the page counts, so that it opens at them. A
//! number says so only while as many rows stand there as it counts.

use crate::api::events::OpenRow;
use crate::api::events::open::{OTHER_TARGETS, TARGETS};
use crate::api::events::results::Results;

/// The rows a number counts: those of a group of Results, or those there of one word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    pub n: usize,
    /// The group, as its heading names it.
    group: String,
    title: String,
    /// The word of the rows counted; empty: all of the group.
    of: String,
}

impl Counted {
    /// As an address holds it: `2|not concluded||Test results`.
    pub fn line(&self) -> String {
        format!("{}|{}|{}|{}", self.n, self.group, self.of, self.title)
    }

    /// What [`Counted::line`] wrote; `None` for anything else.
    pub fn read(line: &str) -> Option<Counted> {
        let mut parts = line.splitn(4, '|');
        let mut next = || parts.next().map(str::to_string);
        Some(Counted {
            n: next()?.parse().ok()?,
            group: next()?,
            of: next()?,
            title: next()?,
        })
    }
}

/// A group of Results: how many rows of each word it has, and where the first one is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    word: String,
    title: String,
    first: usize,
    n: usize,
    words: Vec<(String, usize, usize)>,
}

/// The groups of a run's rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Groups(Vec<Group>);

/// The name of a group wherever it stands: its heading has `other` only below another one.
fn group_word(word: &str) -> &str {
    if word == OTHER_TARGETS { TARGETS } else { word }
}

impl Groups {
    pub(crate) fn of(rows: &[OpenRow]) -> Groups {
        let mut out: Vec<Group> = Vec::new();
        // The level of the rows its heading counts.
        let mut level = 0;
        for (k, r) in rows.iter().enumerate() {
            if r.level == 0 {
                level = rows.get(k + 1).map_or(0, |r| r.level);
                out.push(Group {
                    word: group_word(&r.word).to_string(),
                    title: r.title.clone(),
                    first: k + 1,
                    n: 0,
                    words: Vec::new(),
                });
                continue;
            }
            let Some(g) = out.last_mut().filter(|_| r.level == level) else {
                continue;
            };
            g.n += 1;
            // `error[event-no-target]` is an error.
            let word = r.word.split('[').next().unwrap_or_default();
            match g.words.iter_mut().find(|(w, _, _)| w == word) {
                Some((_, _, n)) => *n += 1,
                None => g.words.push((word.to_string(), k, 1)),
            }
        }
        Groups(out)
    }

    /// The first row of `of` in the group, and how many there are; `None` where none is, or
    /// where two groups have the name.
    fn find(&self, group: &str, of: &str, title: &str) -> Option<(usize, usize)> {
        let mut all = (self.0.iter()).filter(|g| g.word == group && g.title == title);
        let (g, None) = (all.next()?, all.next()) else {
            return None;
        };
        if of.is_empty() {
            return Some((g.first, g.n));
        }
        let (_, first, n) = g.words.iter().find(|(w, _, _)| w == of)?;
        Some((*first, *n))
    }

    /// What the number `n` counts, where as many rows stand there.
    pub(super) fn counted(
        &self,
        n: usize,
        group: &str,
        of: &str,
        title: String,
    ) -> Option<Counted> {
        (self.find(group, of, &title)?.1 == n).then(|| Counted {
            n,
            group: group.to_string(),
            title,
            of: of.to_string(),
        })
    }
}

impl Results {
    /// Where the rows stand that `c` counted, the first of them, and what to say where there are
    /// not as many now: the run was judged again, or it is another one.
    pub fn counted(&self, c: &Counted) -> (Option<usize>, Option<String>) {
        let groups = Groups::of(&self.rows);
        let found = groups.find(&c.group, &c.of, &c.title);
        let n = found.map_or(0, |(_, n)| n);
        let named = |g: &&Group| g.word == c.group && g.title == c.title;
        let said = match groups.0.iter().filter(named).count() {
            2.. => Some(format!(
                "the run shown has several groups that the {} counted may be in",
                c.n
            )),
            _ => (n != c.n)
                .then(|| format!("the run shown has {n} of these, not the {} counted", c.n)),
        };
        (found.map(|(k, _)| k), said)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::api::events::results::{Kept, ResultsArgs, Shown, TARGETS_PASS, results};
    use crate::api::how_far::{HowFar, Open, Run, lines};
    use crate::api::{Access, Workspace, cases, info};

    /// <tyr-item id="7e36fca7-5693-4765-b680-939f9a6d8483" type="unittest">
    /// In every case with a run, each number of Tested opens Results at the first of exactly as
    /// many rows as it says, of its own status or outcome and event type, also through the
    /// answer a browser gets; a number whose rows are not all listed opens Results alone, and
    /// those are the ones named here.
    /// <tyr-link type="verifies" target="cf4f121b-5a57-48ab-ba0a-a46ad6781227"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_number_opens_as_many_rows() {
        let (mut opened, mut alone, mut words) = (0, Vec::new(), BTreeSet::new());
        for name in cases::case_names() {
            let dir = cases::cases_dir().join(&name);
            let text = std::fs::read_to_string(dir.join("expected.json")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let args: Vec<String> = serde_json::from_value(v["args"].clone()).unwrap_or_default();
            let paths = cases::event_paths(&args);
            let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
                continue;
            };
            if paths.is_empty() {
                continue;
            }
            let args = ResultsArgs { paths, head: None };
            let shown = Shown {
                at: 1,
                results: results(&ws, &args, &Kept::default()),
                ..Shown::default()
            };
            let info = info::run(&ws, &Default::default()).unwrap();
            let page = Shown {
                results: shown.results.without_rows(),
                ..shown.clone()
            };
            let run = Run::Kept {
                shown: &page,
                now: 1,
            };
            let page = lines(&ws, &info, run);
            assert_eq!(HowFar::read(&page.to_json()), Some(page.clone()), "{name}");
            let rows = &shown.results.rows;
            for p in page
                .lines
                .iter()
                .flat_map(|l| &l.rows)
                .flat_map(|r| &r.parts)
            {
                let Some(Open::Results(c)) = &p.open else {
                    continue;
                };
                // `41 sw_req: 35 pass` counts the passes.
                let said = p.text.rsplit(": ").next().unwrap();
                let (n, word) = said.split_once(' ').unwrap_or((said, ""));
                let Some(c) = c else {
                    // `2 of 2 sources made on another commit` counts no rows.
                    if n.parse::<usize>().is_ok_and(|n| n > 0) && !word.starts_with("of ") {
                        alone.push(format!("{name}: {}", p.text));
                    }
                    continue;
                };
                opened += 1;
                assert_eq!(n.parse(), Ok(c.n), "{name}: {}", p.text);
                assert_eq!(Counted::read(&c.line()).as_ref(), Some(c));
                let (k, told) = shown.results.counted(c);
                assert_eq!(told, None, "{name}: {}", p.text);
                let k = k.unwrap();
                let head = (0..k).rev().find(|&h| rows[h].level == 0).unwrap();
                let group = rows[head + 1..].iter().take_while(|r| r.level > 0);
                let level = rows[head + 1].level;
                // The rows of that heading, or those of one word below it.
                assert_eq!(group_word(&rows[head].word), c.group, "{name}");
                assert_eq!(rows[head].title, c.title, "{name}");
                let of = |r: &&OpenRow| r.word.split('[').next() == Some(c.of.as_str());
                let below = group.filter(|r| r.level == level);
                let n = match c.of.as_str() {
                    "" => below.count(),
                    _ => below.filter(of).count(),
                };
                assert_eq!(n, c.n, "{name}: {}: {rows:#?}", p.text);
                words.insert((word.to_string(), c.group.clone(), c.of.clone()));
                assert_eq!(rows[k].level, level);
            }
        }
        assert!(opened > 80, "{opened}");
        // The type of the first run goes through no link, so Results lists no target without a
        // result; in the second the test stands at its item, which has another status.
        let want = [
            "events-group-by-targets: 1 not run",
            "events-outdated: 1 outdated pass below these items",
        ];
        assert_eq!(alone, want);
        // Each number stands at the rows of its own word.
        for (said, group, of) in words {
            let said = said.trim_end_matches(" in the events");
            let said = said.trim_end_matches(" outside these items");
            let own = match said {
                "not run" => "none",
                "errors" => "error",
                "warnings" => "warning",
                w => w,
            };
            let there = match of.as_str() {
                "" if group == TARGETS_PASS => "pass",
                "" => &group,
                of => of,
            };
            assert_eq!(own, there, "{said}: {group}");
        }
    }

    /// <tyr-item id="754f3c2a-cc7a-4ad9-a004-b0473dc6ee54" type="unittest">
    /// Where the run shown has another number of the rows than was counted, or none, it says both
    /// numbers, and is opened at those there are; two groups of one name open none, and it says
    /// that there are several.
    /// <tyr-link type="verifies" target="cf4f121b-5a57-48ab-ba0a-a46ad6781227"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_run_than_the_one_counted() {
        let row = |level, word: &str| OpenRow {
            level,
            word: word.into(),
            ..OpenRow::default()
        };
        let of = |rows: Vec<OpenRow>| {
            let mut r = Results::default();
            r.rows = rows;
            r
        };
        let counted = Counted::read("2|not concluded||").unwrap();
        let rows = vec![
            row(0, "fail"),
            row(1, ""),
            row(0, "not concluded"),
            row(1, ""),
            row(2, "not concluded"),
            row(1, ""),
        ];
        assert_eq!(of(rows.clone()).counted(&counted), (Some(3), None));
        let said = |n| Some(format!("the run shown has {n} of these, not the 2 counted"));
        assert_eq!(of(rows[..5].to_vec()).counted(&counted), (Some(3), said(1)));
        assert_eq!(of(rows[..2].to_vec()).counted(&counted), (None, said(0)));
        let twice = [&rows[..], &rows[2..]].concat();
        let several = "the run shown has several groups that the 2 counted may be in";
        assert_eq!(of(twice).counted(&counted), (None, Some(several.into())));
        for line in ["", "x|fail||", "2|fail"] {
            assert_eq!(Counted::read(line), None, "{line}");
        }
    }
}
