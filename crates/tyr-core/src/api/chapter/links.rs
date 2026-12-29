//! The ordinary links (`[text](kettle.md#heating)`) that a change of a document's headings
//! breaks: a chapter moved, a heading renamed, added or taken out. They are named, never
//! rewritten; tyr's own references are left out, which `check --fix` puts right (ADR 0053).

use std::collections::BTreeMap;

use crate::api::Workspace;
use crate::markdown::{Anchors, link_target, without_own, written};

/// A link that led to a heading or file and does not any more.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct LostLink {
    /// The file it is written in, and its line there.
    pub file: String,
    pub line: usize,
    /// Its address as written.
    pub link: String,
    /// The heading it leads to instead; none: it leads nowhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// That heading's line after the change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now_line: Option<usize>,
}

impl LostLink {
    /// In words, before the change or, `done`, after it.
    pub fn line(&self, done: bool) -> String {
        let at = format!("{}:{}: the link {}", self.file, self.line, self.link);
        let other = match (&self.now, self.now_line) {
            (Some(h), Some(l)) => format!("{h} on line {l}"),
            (Some(h), None) => h.clone(),
            (None, _) if done => return format!("{at} leads nowhere now"),
            (None, _) => return format!("{at} would lead nowhere"),
        };
        match done {
            true => format!("{at} leads to another heading now, {other}"),
            false => format!("{at} would lead to another heading, {other}"),
        }
    }
}

/// A file before and after a change: `None` where there is none.
#[derive(Debug, Clone)]
pub(crate) struct Texts {
    pub file: String,
    pub was: Option<String>,
    pub now: Option<String>,
}

/// One change of one file or, for a chapter that goes to another, of two.
#[derive(Debug, Clone)]
pub(crate) struct Step {
    pub texts: Vec<Texts>,
    pub change: Change,
}

/// Which lines a change moved, 1-based.
#[derive(Debug, Clone)]
pub(crate) enum Change {
    /// The `count` lines from `was` on in the first file went to `now` in the last.
    Moved {
        was: usize,
        count: usize,
        now: usize,
    },
    /// Lines in the middle of one file are others now.
    Edited,
}

impl Step {
    /// Whether it can lose a link: it moves a chapter or changes a file's headings, or the
    /// anchors that the file writes itself.
    fn can_lose(&self) -> bool {
        let names = |t: &Option<String>| -> Vec<String> {
            let text = t.as_deref().unwrap_or_default();
            let heads = crate::markdown::headings(text).into_iter().map(|h| h.2);
            (heads.chain(Anchors::of(text, Default::default()).written())).collect()
        };
        matches!(self.change, Change::Moved { .. })
            || self.texts.iter().any(|t| names(&t.was) != names(&t.now))
    }
}

/// The links of `text` that a change can break, each with its line and as it is written: none of
/// tyr's own references, which `check --fix` puts right.
fn links(text: &str) -> Vec<(usize, String)> {
    (written(&without_own(text)).into_iter())
        .map(|w| (w.line, text[w.at].to_string()))
        .collect()
}

/// Something of the texts by its lines, such as their headings, each by its file and number in
/// order: what the ones before a step are after it.
struct Carried<'a> {
    step: &'a Step,
    /// Per file, the lines of the old and of the new ones.
    lines: Vec<(Vec<usize>, Vec<usize>)>,
}

impl<'a> Carried<'a> {
    fn new(step: &'a Step, of: impl Fn(&str) -> Vec<usize>) -> Carried<'a> {
        let all = |t: &Option<String>| t.as_deref().map(&of).unwrap_or_default();
        Carried {
            step,
            lines: (step.texts.iter().map(|t| (all(&t.was), all(&t.now)))).collect(),
        }
    }

    /// Where number `n` of `file` went; `None`: it is gone.
    fn to(&self, (file, n): (String, usize)) -> Option<(String, usize)> {
        let texts = &self.step.texts;
        let Some(f) = texts.iter().position(|t| t.file == file) else {
            return Some((file, n));
        };
        let (was, now) = &self.lines[f];
        match self.step.change {
            Change::Moved {
                was: from,
                count,
                now: line,
            } => {
                let last = self.lines.len() - 1;
                let before = |l: usize| self.lines[0].0.iter().filter(|w| **w < l).count();
                let (start, end) = (before(from), before(from + count));
                let own = self.lines[last].1.iter().filter(|w| **w < line).count();
                if f == 0 && (start..end).contains(&n) {
                    return Some((texts[last].file.clone(), own + n - start));
                }
                let left = if f == 0 && n >= end {
                    n - (end - start)
                } else {
                    n
                };
                let below = f == last && left >= own;
                Some((file, if below { left + end - start } else { left }))
            }
            Change::Edited => {
                let (old, new) = (texts[f].was.as_deref()?, texts[f].now.as_deref()?);
                let above = (old.lines().zip(new.lines()))
                    .take_while(|(a, b)| a == b)
                    .count();
                let (a, b) = (old.lines().count(), new.lines().count());
                let below = (old.lines().rev().zip(new.lines().rev()))
                    .take(a.min(b) - above)
                    .take_while(|(a, b)| a == b)
                    .count();
                let l = *was.get(n)?;
                if l <= above {
                    return Some((file, n));
                }
                if l > a - below {
                    return Some((file, (now.len() + n).checked_sub(was.len())?));
                }
                // In the lines changed: the same one where there are as many.
                (was.len() == now.len()).then_some((file, n))
            }
        }
    }
}

/// Those of `lost`, links a change of headings broke, that are not mended yet: still written
/// with that address, which leads nowhere or to the heading it did then. At the lines they
/// have now, by file and line.
pub fn still_lost(ws: &Workspace, lost: &[LostLink]) -> Vec<LostLink> {
    let root = &ws.project().model.root;
    let read = |f: &str| crate::store::read_string(&root.join(f)).ok();
    let mut by_file: BTreeMap<&str, Vec<&LostLink>> = BTreeMap::new();
    for l in lost {
        by_file.entry(&l.file).or_default().push(l);
    }
    if by_file.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    // The anchors and headings of each target, made once.
    let mut targets = BTreeMap::new();
    // Only the project's Markdown files, whatever file is named.
    for (file, _) in crate::scan::markdown_files(&ws.project().model) {
        let Some(mut lost) = by_file.remove(file.as_str()) else {
            continue;
        };
        for (line, url) in links(&read(&file).unwrap_or_default()) {
            let Some(k) = lost.iter().position(|l| l.link == url) else {
                continue;
            };
            let at = link_target(&file, &url).and_then(|(to, anchor)| {
                let Some(anchor) = anchor else {
                    return crate::store::exists(&root.join(&to)).then_some(None);
                };
                let (all, headings) = (targets.entry(to).or_insert_with_key(|to| {
                    let text = read(to)?;
                    let all = Anchors::of(&text, Default::default());
                    Some((all, crate::markdown::headings(&text)))
                }))
                .as_ref()?;
                let at = all.line(anchor)?;
                Some(headings.iter().find(|h| h.0 == at).cloned())
            });
            let now_line = match at {
                None => None,
                Some(Some(h)) if lost[k].now.as_ref() == Some(&h.2) => Some(h.0 + 1),
                Some(_) => {
                    lost.remove(k);
                    continue;
                }
            };
            let l = lost.remove(k);
            out.push(LostLink {
                line,
                now: l.now.clone().filter(|_| now_line.is_some()),
                now_line,
                ..l.clone()
            });
        }
    }
    out.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    out
}

/// The links that lead elsewhere or nowhere after the `steps`, taken in turn as one change:
/// those to the headings and files they change, and those written in what went to another
/// folder. Only links that led somewhere before, and that the steps left as written. In order
/// of file and line, at the line they have after it when `done`.
pub(crate) fn lost_links(ws: &Workspace, steps: &[Step], done: bool) -> Vec<LostLink> {
    if !steps.iter().any(Step::can_lose) {
        return Vec::new();
    }
    let model = &ws.project().model;
    let exists = |file: &str| crate::store::exists(&model.root.join(file));
    // The texts of the files changed, before the first step and after the last.
    let mut was: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    let mut now: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    for t in steps.iter().flat_map(|s| &s.texts) {
        was.entry(&t.file).or_insert(t.was.as_deref());
        now.insert(&t.file, t.now.as_deref());
    }
    let anchors = |t: &str| -> Vec<usize> {
        let places = Anchors::of(t, Default::default()).places();
        places.into_iter().map(|k| k + 1).collect()
    };
    let written = |t: &str| -> Vec<usize> { (links(t).into_iter()).map(|(l, _)| l).collect() };
    let heads: Vec<Carried> = steps.iter().map(|s| Carried::new(s, anchors)).collect();
    let places: Vec<Carried> = steps.iter().map(|s| Carried::new(s, written)).collect();
    let carry = |by: &[Carried], at: (String, usize)| by.iter().try_fold(at, |at, c| c.to(at));
    // The anchors of each changed file before and after, made once, and the lines they are on.
    let all = |texts: &BTreeMap<&str, Option<&str>>| -> BTreeMap<String, (Anchors, Vec<usize>)> {
        (texts.iter())
            .filter_map(|(f, t)| {
                let a = Anchors::of((*t)?, Default::default());
                let places = a.places();
                Some((f.to_string(), (a, places)))
            })
            .collect()
    };
    let (anchors_was, anchors_now) = (all(&was), all(&now));
    // The number of the place an anchor names in a file, with its line.
    let resolve = |all: &BTreeMap<String, (Anchors, Vec<usize>)>,
                   file: &str,
                   anchor: &str|
     -> Option<(usize, usize)> {
        let (anchors, places) = all.get(file)?;
        let line = anchors.line(anchor)?;
        Some((places.binary_search(&line).ok()?, line + 1))
    };
    let after: BTreeMap<&str, Vec<(usize, String)>> = (now.iter())
        .map(|(f, t)| (*f, links(t.unwrap_or_default())))
        .collect();
    let mut out = Vec::new();
    let mut check = |file: &str, line: usize, url: &str, number: Option<usize>| {
        // Where it is written after the change, which a relative address goes from.
        let (then, at) = match number {
            None => (file.to_string(), line),
            Some(n) => {
                let Some((f, n)) = carry(&places, (file.to_string(), n)) else {
                    return;
                };
                match after.get(f.as_str()).and_then(|l| l.get(n)) {
                    Some((l, as_was)) if as_was == url => (f, *l),
                    _ => return,
                }
            }
        };
        let Some((target, anchor)) = link_target(file, url) else {
            return;
        };
        let changed = was.get(target.as_str());
        if changed.is_none() && then == file {
            return;
        }
        // The heading it led to, where a changed file has it.
        let led = match (changed, anchor) {
            (Some(_), Some(a)) => match resolve(&anchors_was, &target, a) {
                Some((n, _)) => Some(n),
                None => return,
            },
            (Some(Some(_)), None) => None,
            (None, _) if exists(&target) => None,
            _ => return,
        };
        let lost = |now: Option<(String, usize)>| LostLink {
            file: if done { &then } else { file }.to_string(),
            line: if done { at } else { line },
            link: url.to_string(),
            now_line: now.as_ref().map(|(_, l)| *l),
            now: now.map(|(h, _)| h),
        };
        let there = link_target(&then, url);
        let there = there.as_ref().map(|(t, a)| (t.as_str(), *a));
        out.extend(match (led, there) {
            (_, None) => Some(lost(None)),
            // To a file: the same one, still there.
            (None, Some((t, _))) => {
                let left = now.get(t).map_or_else(|| exists(t), |t| t.is_some());
                (t != target || !left).then(|| lost(None))
            }
            (Some(n), Some((t, a))) => {
                let a = a.unwrap_or_default();
                match resolve(&anchors_now, t, a) {
                    None => Some(lost(None)),
                    Some((m, _))
                        if carry(&heads, (target.clone(), n)) == Some((t.to_string(), m)) =>
                    {
                        None
                    }
                    Some((_, line)) => {
                        let text = now.get(t).copied().flatten().unwrap_or_default();
                        let all = crate::markdown::headings(text);
                        let named = all.into_iter().find(|h| h.0 + 1 == line);
                        // An anchor of HTML goes by its own name.
                        let named = named.map_or_else(|| a.to_string(), |h| h.2);
                        Some(lost(Some((named, line))))
                    }
                }
            }
        });
    };
    for (file, text) in &was {
        let own = links(text.unwrap_or_default());
        for (n, (line, url)) in own.iter().enumerate() {
            check(file, *line, url, Some(n));
        }
    }
    let names: Vec<&str> = (was.keys())
        .map(|f| f.rsplit('/').next().unwrap_or(f))
        .collect();
    // A name that an address writes as it is must stand in the text.
    let plain = |n: &str| {
        n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    for (file, _) in crate::scan::markdown_files(model) {
        if was.contains_key(file.as_str()) {
            continue;
        }
        let Ok(text) = crate::store::read_string(&model.root.join(&file)) else {
            continue;
        };
        if names.iter().all(|n| plain(n) && !text.contains(n)) {
            continue;
        }
        for (line, url) in links(&text) {
            check(&file, line, &url, None);
        }
    }
    out.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    out
}
