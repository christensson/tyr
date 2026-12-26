//! The ordinary links (`[text](kettle.md#heating)`) that a change of a document's headings
//! breaks: a chapter moved, a heading renamed, added or taken out. They are named, never
//! rewritten; tyr's own references are left out, which `check --fix` puts right (ADR 0053).

use std::collections::BTreeMap;

use crate::api::Workspace;
use crate::markdown::{heading_for_anchor, link_target, links};
use crate::refs::heading_anchors;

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
}

impl LostLink {
    /// In words, before the change or, `done`, after it.
    pub fn line(&self, done: bool) -> String {
        let at = format!("{}:{}: the link {}", self.file, self.line, self.link);
        match (&self.now, done) {
            (None, true) => format!("{at} leads nowhere now"),
            (None, false) => format!("{at} would lead nowhere"),
            (Some(h), true) => format!("{at} leads to another heading now, {h}"),
            (Some(h), false) => format!("{at} would lead to another heading, {h}"),
        }
    }
}

/// A file before and after a change: `None` where there is none.
pub(crate) struct Texts<'a> {
    pub file: String,
    pub was: Option<&'a str>,
    pub now: Option<&'a str>,
}

/// Which lines a change moved, 1-based.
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

/// Something of a text by its line, such as its headings, as numbers in order: what each of the
/// old ones is after the change, the file and the number there.
struct Carried<'a> {
    change: &'a Change,
    texts: &'a [Texts<'a>],
    /// Per file, the lines of the old and of the new ones.
    lines: Vec<(Vec<usize>, Vec<usize>)>,
}

impl<'a> Carried<'a> {
    fn new(
        change: &'a Change,
        texts: &'a [Texts<'a>],
        of: impl Fn(&str) -> Vec<usize>,
    ) -> Carried<'a> {
        let all = |t: Option<&str>| t.map(&of).unwrap_or_default();
        Carried {
            change,
            texts,
            lines: texts.iter().map(|t| (all(t.was), all(t.now))).collect(),
        }
    }

    /// Where number `n` of file `f` went.
    fn to(&self, f: usize, n: usize) -> Option<(usize, usize)> {
        let (was, now) = &self.lines[f];
        match *self.change {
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
                    return Some((last, own + n - start));
                }
                let left = if f == 0 && n >= end {
                    n - (end - start)
                } else {
                    n
                };
                let below = f == last && left >= own;
                Some((f, if below { left + end - start } else { left }))
            }
            Change::Edited => {
                let (old, new) = (self.texts[f].was?, self.texts[f].now?);
                let same = |a: std::str::Lines, b: std::str::Lines| {
                    a.zip(b).take_while(|(a, b)| a == b).count()
                };
                let above = same(old.lines(), new.lines());
                let (a, b) = (old.lines().count(), new.lines().count());
                let below = (old.lines().rev().zip(new.lines().rev()))
                    .take(a.min(b) - above)
                    .take_while(|(a, b)| a == b)
                    .count();
                if was[n] <= above {
                    return Some((f, n));
                }
                if was[n] > a - below {
                    return (now.len() + n).checked_sub(was.len()).map(|n| (f, n));
                }
                // In the lines changed: the same one where there are as many.
                (was.len() == now.len()).then_some((f, n))
            }
        }
    }
}

/// The text without tyr's own references, whose links tyr keeps itself; lines kept.
fn without_refs(text: &str) -> String {
    let mut out = text.to_string();
    for tag in ["ref", "list", "query", "table"] {
        let (open, close) = (format!("<tyr-{tag}"), format!("</tyr-{tag}>"));
        let mut from = 0;
        while let Some(at) = out[from..].find(&open).map(|p| p + from) {
            from = at + open.len();
            let Some(end) = out[from..].find(&close).map(|p| p + from) else {
                break;
            };
            if out[from..end].contains(&open) {
                continue;
            }
            let blank: String = (out[at..end].chars())
                .map(|c| if c == '\n' { '\n' } else { ' ' })
                .collect();
            out.replace_range(at..end, &blank);
            from = at + blank.len();
        }
    }
    out
}

/// The links to the headings and files of `texts` that lead elsewhere or nowhere after the
/// change, and those written in what moved to another folder: only links that led somewhere
/// before. In order of file and line, at the line they have after it when `done`.
pub(crate) fn lost_links(
    ws: &Workspace,
    texts: &[Texts],
    change: &Change,
    done: bool,
) -> Vec<LostLink> {
    let model = &ws.project().model;
    let exists = |file: &str| crate::store::exists(&model.root.join(file));
    let anchors = |t: &str| -> Vec<(usize, String)> {
        (heading_anchors(t, Default::default()).into_iter())
            .map(|(k, a)| (k + 1, a))
            .collect()
    };
    let lines_of = |t: &str| anchors(t).into_iter().map(|(l, _)| l).collect::<Vec<_>>();
    let heads = Carried::new(change, texts, lines_of);
    let cleared: Vec<(String, String)> = (texts.iter())
        .map(|t| {
            let clear = |t: Option<&str>| without_refs(t.unwrap_or_default());
            (clear(t.was), clear(t.now))
        })
        .collect();
    let of = |t: &str| {
        links(&without_refs(t))
            .into_iter()
            .map(|(l, _)| l)
            .collect()
    };
    let written = Carried::new(change, texts, of);
    let names: Vec<&str> = (texts.iter())
        .map(|t| t.file.rsplit('/').next().unwrap_or(&t.file))
        .collect();
    // Where a link in `file` leads: the changed file and the number of its heading, or none.
    let resolve = |file: usize, anchor: &str, now: bool| -> Option<usize> {
        let text = if now {
            texts[file].now
        } else {
            texts[file].was
        }?;
        let line = heading_for_anchor(text, anchor)? + 1;
        let (was, is) = &heads.lines[file];
        (if now { is } else { was }).iter().position(|l| *l == line)
    };
    let place = |target: &str| texts.iter().position(|t| t.file == target);
    let mut out = Vec::new();
    let mut check = |file: &str, line: usize, url: &str, own: Option<(usize, usize)>| {
        // Where it is written after the change, which a relative address goes from.
        let to = own.and_then(|(f, n)| written.to(f, n));
        let (after, at) = match (own, to) {
            (Some(_), None) => return,
            (Some(_), Some((f, n))) => match written.lines[f].1.get(n) {
                Some(l) => (texts[f].file.as_str(), *l),
                None => return,
            },
            (None, _) => (file, line),
        };
        let (Some((was, anchor)), now) = (link_target(file, url), link_target(after, url)) else {
            return;
        };
        let changed = place(&was);
        if changed.is_none() && after == file {
            return;
        }
        // Where it led, and where that is now.
        let led = match (changed, anchor) {
            (Some(f), Some(a)) => match resolve(f, a, false) {
                Some(n) => Some((f, n)),
                None => return,
            },
            (Some(f), None) if texts[f].was.is_some() => None,
            (None, _) if exists(&was) => None,
            _ => return,
        };
        let report = |heading| LostLink {
            file: if done { after } else { file }.to_string(),
            line: if done { at } else { line },
            link: url.to_string(),
            now: heading,
        };
        let there = now.as_ref().map(|(t, _)| (t.as_str(), place(t)));
        let lost = match (led, there) {
            (_, None) => Some(report(None)),
            // To a file: the same one, as it was.
            (None, Some((t, f))) => {
                let left = f.map_or_else(|| exists(t), |f| texts[f].now.is_some());
                (t != was || !left).then(|| report(None))
            }
            (Some(_), Some((_, None))) => Some(report(None)),
            (Some((f, n)), Some((_, Some(g)))) => {
                let to = heads.to(f, n);
                match resolve(g, anchor.unwrap_or_default(), true) {
                    None => Some(report(None)),
                    Some(m) if to == Some((g, m)) => None,
                    Some(m) => {
                        let line = heads.lines[g].1[m];
                        let text = crate::markdown::headings(texts[g].now.unwrap_or_default());
                        let text = text.into_iter().find(|h| h.0 + 1 == line).map(|h| h.2);
                        Some(report(text))
                    }
                }
            }
        };
        out.extend(lost);
    };
    for (f, (was, _)) in cleared.iter().enumerate() {
        for (n, (line, url)) in links(was).iter().enumerate() {
            check(&texts[f].file, *line, url, Some((f, n)));
        }
    }
    for (file, _) in crate::scan::markdown_files(model) {
        if place(&file).is_some() {
            continue;
        }
        let Ok(text) = crate::store::read_string(&model.root.join(&file)) else {
            continue;
        };
        // A name that an address writes as it is must stand in the text.
        let plain = |n: &&str| {
            n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        };
        if names.iter().all(|n| plain(n) && !text.contains(n)) {
            continue;
        }
        for (line, url) in links(&without_refs(&text)) {
            check(&file, line, &url, None);
        }
    }
    out.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    out
}

/// Of the links a batch of changes lost, those that are lost at its end, where they are now.
pub(crate) fn still_lost(ws: &Workspace, lost: Vec<LostLink>) -> Vec<LostLink> {
    let model = &ws.project().model;
    let mut texts: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut read = |file: &str| -> Option<String> {
        (texts.entry(file.to_string()))
            .or_insert_with(|| crate::store::read_string(&model.root.join(file)).ok())
            .clone()
    };
    let mut out: Vec<LostLink> = Vec::new();
    for l in lost {
        let Some(text) = read(&l.file) else { continue };
        let all = links(&without_refs(&text));
        let same = all.iter().filter(|(_, url)| *url == l.link);
        let Some((line, _)) = same.min_by_key(|(line, _)| line.abs_diff(l.line)) else {
            continue;
        };
        let now = link_target(&l.file, &l.link).and_then(|(file, anchor)| {
            let text = read(&file)?;
            let Some(anchor) = anchor else {
                return Some(None);
            };
            let k = heading_for_anchor(&text, anchor)?;
            let heads = crate::markdown::headings(&text);
            Some(heads.into_iter().find(|h| h.0 == k).map(|h| h.2))
        });
        let lost = match &now {
            None => true,
            Some(heading) => l.now.is_some() && l.now == *heading,
        };
        let l = LostLink {
            line: *line,
            now: now.flatten(),
            ..l
        };
        if lost && !out.contains(&l) {
            out.push(l);
        }
    }
    out
}
