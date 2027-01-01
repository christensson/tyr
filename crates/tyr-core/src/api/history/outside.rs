//! The files with items or events that changed in what no item holds: what `impact`, `diff` and
//! the reports count beside the items (ADR 0041). A file with neither in both versions, such as
//! code, is not tyr's to tell of (`outside/holds.rs`).
//!
//! The dangerous error is silence about a file that does hold some. So one counts unless what
//! changed in it is known to be said by the items' rows, or to be blank lines and line ends
//! alone, and one that cannot be read counts. Which changes matter is not known, and not said.

use std::collections::{HashMap, HashSet};

use super::{At, FileVersions, Scanned, Versions};
use crate::Result;
use crate::api::scope::Scope;
use crate::api::version::Changes;
use crate::model::{MODEL_NAMES, Model};
use crate::vcs::{FileChange, FileStatus, Mode, Reads, Vcs};

mod holds;

/// How many files a line names.
pub const NAMED: usize = 3;

/// The files with items or events in the project's folder that changed outside of its items.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Outside {
    /// How many: those where text or code beside the items changed.
    pub count: usize,
    /// The first of them: those changed or removed, then the new ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// How many of them are in the folder of another project in this one's; they are not named.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub in_other_projects: usize,
}

impl Outside {
    /// `3 files with items or events changed`: what was looked at is said, since a change in
    /// any other file is not.
    pub fn counted(&self) -> String {
        let s = if self.count == 1 { "" } else { "s" };
        format!("{} file{s} with items or events changed", self.count)
    }

    /// `3 files with items or events changed: a.md, b.md, t.c`, with what is not named as a
    /// number.
    pub fn words(&self) -> String {
        self.words_as(str::to_string)
    }

    /// The same with each name as `name` writes it.
    pub fn words_as(&self, name: impl Fn(&str) -> String) -> String {
        let names: Vec<String> = (self.files.iter().take(NAMED))
            .map(|f| name(&shown_name(f)))
            .collect();
        let mut out = self.counted();
        let others = self.in_other_projects;
        let more = self.count.saturating_sub(names.len() + others);
        if !names.is_empty() {
            out.push_str(&format!(": {}", names.join(", ")));
        }
        if more > 0 {
            out.push_str(&format!(" and {more} more"));
        }
        let of = if others == 1 {
            "the folder of another project"
        } else {
            "folders of other projects"
        };
        match others {
            0 => {}
            n if n == self.count => out.push_str(&format!(", in {of}")),
            n => out.push_str(&format!(", and {n} in {of}")),
        }
        out
    }

    /// With the first `names` of the files named.
    pub(in crate::api) fn cut(&self, names: usize) -> Outside {
        Outside {
            files: self.files.iter().take(names).cloned().collect(),
            ..*self
        }
    }

    /// The line of every front end: `Outside of items, 1 file with items or events changed:
    /// t.c`; `None` where none did.
    pub fn line(&self) -> Option<String> {
        (self.count > 0).then(|| format!("Outside of items, {}", self.words()))
    }
}

/// What is asked about: the two versions, and what the same answer says already.
pub(in crate::api) struct Asked<'a> {
    pub(in crate::api) changes: &'a Changes,
    pub(in crate::api) versions: &'a Versions,
    /// Where the older version is read, and the newer one.
    pub(in crate::api) base: At<'a>,
    pub(in crate::api) head: At<'a>,
    pub(in crate::api) scope: &'a Scope,
    /// The files of which it says what changed: the list of known gaps, say.
    pub(in crate::api) told: Vec<String>,
    /// The documents it says moved, from and to.
    pub(in crate::api) moved: Vec<(&'a str, &'a str)>,
}

/// The files of `asked` that changed outside of items, at most `names` of them by name.
pub(in crate::api) fn of(
    model: &Model,
    vcs: &dyn Vcs,
    asked: &Asked,
    names: usize,
) -> Result<Outside> {
    let Asked {
        changes,
        versions: v,
        scope,
        ..
    } = asked;
    let moved = moved_whole(asked);
    // It holds no item, whatever its comments show.
    let own = model.rel_path(&model.model_path);
    // Whether it is new, and its path.
    let mut files: Vec<(bool, &str)> = (changes.all.iter())
        .filter(|c| c.status != FileStatus::LeftOut && scope.contains(&c.path))
        .filter(|c| c.path != own && !asked.told.contains(&c.path))
        .filter(|c| !moved.contains(c.path.as_str()))
        .filter(|c| {
            crate::stop::here();
            #[cfg(test)]
            crate::growth::step();
            counts(model, c, v) && holds::either(model, vcs, asked, c)
        })
        .map(|c| (c.status == FileStatus::Added, c.path.as_str()))
        .collect();
    let modes = changes.modes.iter().map(String::as_str);
    files.extend(
        (modes.filter(|p| *p != own && scope.contains(p)))
            .filter(|p| holds::now(model, vcs, asked.head, p))
            .map(|p| (false, p)),
    );
    if files.is_empty() {
        return Ok(Outside::default());
    }
    files.sort_unstable();
    let others = Others::of(model, vcs, changes, asked.head)?;
    let mut out = Outside {
        count: files.len(),
        ..Outside::default()
    };
    let mut known = HashMap::new();
    for (_, path) in files {
        if others.hold(path, &mut known) {
            out.in_other_projects += 1;
        } else if out.files.len() < names {
            out.files.push(path.to_string());
        }
    }
    Ok(out)
}

/// Whether the change of `c` is of something that no item holds, if it holds any.
fn counts(model: &Model, c: &FileChange, v: &Versions) -> bool {
    if c.mode != Mode::Same {
        return true;
    }
    // Not read by the project: nothing else tells of it.
    let Some(FileVersions { old, new, .. }) = v.files.get(&c.path) else {
        return true;
    };
    match (c.status, old, new) {
        (FileStatus::Added, _, Some(v)) | (FileStatus::Deleted, Some(v), _) => {
            v.items.is_empty() || !lines(v).is_empty()
        }
        (FileStatus::Modified, Some(a), Some(b)) => {
            // Bytes that are no text read alike.
            a.text == b.text || beside_items(a, b) && !told_as_prose(model, a, b, v)
        }
        // One that could not be read, or that one version alone reads.
        _ => true,
    }
}

/// Whether the lines outside of the items differ between two versions of a file, but for lines
/// that went into an item or came out of one, which that item's row tells.
fn beside_items(a: &Scanned, b: &Scanned) -> bool {
    let (was, is) = (lines(a), lines(b));
    if was == is {
        return false;
    }
    let crossed = crossed(a, b, &was, &is);
    crossed.is_none_or(|crossed| {
        let rest = |l: &[&str]| -> Vec<String> {
            let kept = l.iter().filter(|l| !crossed.contains(l.trim()));
            kept.map(|l| l.to_string()).collect()
        };
        rest(&was) != rest(&is)
    })
}

/// The lines that stand outside of the items more often in one version, where the items of the
/// other hold each of them that much more often; `None` where one did not go that way.
fn crossed(a: &Scanned, b: &Scanned, was: &[&str], is: &[&str]) -> Option<HashSet<String>> {
    fn counted<'t>(lines: impl Iterator<Item = &'t str>, by: i64, all: &mut HashMap<&'t str, i64>) {
        for l in lines.map(str::trim).filter(|l| !l.is_empty()) {
            *all.entry(l).or_default() += by;
        }
    }
    let (mut outside, mut inside) = (HashMap::new(), HashMap::new());
    counted(was.iter().copied(), -1, &mut outside);
    counted(is.iter().copied(), 1, &mut outside);
    outside.retain(|_, n| *n != 0);
    for (v, by) in [(a, -1), (b, 1)] {
        for it in &v.items {
            counted(super::item_lines(v, it), by, &mut inside);
        }
    }
    (outside.iter())
        .all(|(l, n)| {
            inside
                .get(l)
                .is_some_and(|m| m.signum() == -n.signum() && m.abs() >= n.abs())
        })
        .then(|| outside.keys().map(|l| l.to_string()).collect())
}

/// Whether all that changed beside the items is the prose that items were made of, or
/// were turned into, which their rows say.
fn told_as_prose(model: &Model, a: &Scanned, b: &Scanned, v: &Versions) -> bool {
    let words = |l: &str| l.split_whitespace().collect::<Vec<_>>().join(" ");
    // The prose of the items that one version alone has.
    let prose = |made: bool| -> HashSet<String> {
        let (here, there) = if made { (b, &v.before) } else { (a, &v.now) };
        (here.items.iter())
            .filter(|it| !there.contains_key(&it.id))
            .filter_map(|it| v.prose(model, it, made))
            .flat_map(|f| f.text.lines())
            .map(words)
            .collect()
    };
    let (gone, come) = (prose(true), prose(false));
    if gone.is_empty() && come.is_empty() {
        return false;
    }
    let rest = |v: &Scanned, told: &HashSet<String>| -> Vec<String> {
        let all = lines(v).into_iter().map(|l| (l.to_string(), words(l)));
        (all.filter(|(_, w)| !told.contains(w)))
            .map(|(l, _)| l)
            .collect()
    };
    rest(a, &gone) == rest(b, &come)
}

/// The lines of `v` outside of its items and its `<tyr-doc>` tag, without blank ones and line
/// ends, and without the comment or the fence that holds an item or a tag alone: it comes and
/// goes with it. What stands beside a tag in its own line is one too.
fn lines(v: &Scanned) -> Vec<&str> {
    let all: Vec<&str> = v.text.lines().map(str::trim_end).collect();
    let line_of = |at: usize| v.lines.partition_point(|&s| s <= at).max(1) - 1;
    let tag = v.doc.as_ref().and_then(|d| d.tag.as_ref());
    let mut held: Vec<std::ops::Range<usize>> = (v.items.iter())
        .map(|it| it.line - 1..it.end_line)
        .chain(tag.map(|t| line_of(t.span.start)..line_of(t.span.end.saturating_sub(1)) + 1))
        .map(|r| r.start.min(all.len())..r.end.min(all.len()))
        .collect();
    held.sort_by_key(|r| (r.start, r.end));
    // Those with nothing between them share a comment or a fence.
    let mut blocks: Vec<std::ops::Range<usize>> = Vec::new();
    for r in held {
        match blocks.last_mut() {
            Some(b) if (b.end..r.start).all(|k| empty(all[k])) => b.end = b.end.max(r.end),
            _ => blocks.push(r),
        }
    }
    let mut out = Vec::new();
    let mut from = 0;
    for b in blocks {
        let (mut start, mut end) = (b.start, b.end);
        while start > from && empty(all[start - 1]) {
            start -= 1;
        }
        while all.get(end).is_some_and(|l| empty(l)) {
            end += 1;
        }
        if start > from && all.get(end).is_some_and(|l| a_pair(all[start - 1], l)) {
            start -= 1;
            end += 1;
        }
        out.extend(&all[from..start]);
        out.extend((all.get(b.start)).and_then(|l| before_the_tag(l)));
        out.extend((all[b.start..b.end].last()).and_then(|l| after_the_tag(l)));
        from = end;
    }
    out.extend(&all[from..]);
    out.retain(|l| !l.is_empty());
    out
}

/// Whether a line is blank, or holds nothing but the mark that starts each line of a comment.
fn empty(line: &str) -> bool {
    let line = line.trim();
    line == "*" || line == "--" || matches!(line, "//!" | "#!") || {
        let same = |c: char| line.chars().all(|x| x == c);
        same('#') || same('%') || same(';') || line != "/" && same('/')
    }
}

/// Whether the two lines do nothing but open and close one comment, string or fence. An opening
/// line after an item, or one that closes before it, holds something else, such as a test
/// that was commented out.
fn a_pair(open: &str, close: &str) -> bool {
    let (open, close) = (open.trim(), close.trim());
    let stars = |s: &str| s.chars().all(|c| matches!(c, '*' | '!'));
    let fence = |c: char| {
        let n = open.chars().take_while(|&x| x == c).count();
        n >= 3 && matches!(open[n..].trim(), "" | "xml tyr") && close.chars().all(|x| x == c)
    };
    open.strip_prefix("/*").is_some_and(stars) && close.strip_suffix("*/").is_some_and(stars)
        || open == "<!--" && close == "-->"
        || matches!(open, "\"\"\"" | "'''") && close == open
        || !close.is_empty() && (fence('`') || fence('~'))
}

/// What stands before the tag in the line where a block of items or a tag begins, without the
/// marks of a comment or a list.
fn before_the_tag(line: &str) -> Option<&str> {
    let at = line.find("<tyr-")?;
    let text =
        line[..at].trim_end_matches(|c: char| c.is_whitespace() || "/*#-+!%;<\"'`".contains(c));
    // `1.` of a numbered list.
    let number = text.trim().trim_end_matches(['.', ')']);
    (!number.chars().all(|c| c.is_ascii_digit())).then_some(text)
}

/// What stands after the tag in the line where such a block ends, without what closes the
/// comment.
fn after_the_tag(line: &str) -> Option<&str> {
    let at = match line.rfind("</tyr-") {
        Some(at) => at + line[at..].find('>')? + 1,
        None => line.find("/>")? + 2,
    };
    let rest = line[at..].trim();
    let closing = ["*/", "-->", "\"\"\"", "'''", "```"];
    let text = closing
        .iter()
        .find_map(|c| rest.strip_prefix(c))
        .unwrap_or(rest)
        .trim();
    (!text.is_empty()).then_some(text)
}

/// A file's name in a line: a control character, a line break say, as its escape.
pub fn shown_name(file: &str) -> String {
    (file.chars())
        .map(|c| match c.is_control() {
            true => c.escape_default().to_string(),
            false => c.to_string(),
        })
        .collect()
}

/// The files that went and came whole, with what is beside their items as it was: the rows of
/// their items, or of the document, say that they moved.
fn moved_whole<'a>(asked: &'a Asked) -> HashSet<&'a str> {
    let v = asked.versions;
    let mut pairs: HashSet<(&str, &str)> = asked.moved.iter().copied().collect();
    for (id, (it, _)) in &v.now {
        if let Some((was, _)) = v.before.get(id).filter(|(was, _)| was.file != it.file) {
            pairs.insert((&was.file, &it.file));
        }
    }
    let side = |path: &str| v.files.get(path).map(|f| (f.old.as_ref(), f.new.as_ref()));
    (pairs.into_iter())
        .filter(|(_, to)| asked.scope.contains(to))
        .filter(|(from, to)| match (side(from), side(to)) {
            (Some((Some(a), None)), Some((None, Some(b)))) => lines(a) == lines(b),
            _ => false,
        })
        .flat_map(|(from, to)| [from, to])
        .collect()
}

/// The folders of this one that are projects of their own, in one of the two versions.
struct Others<'a> {
    model: &'a Model,
    /// The paths of their models.
    models: HashSet<String>,
    /// Whether the newer version is a revision: of what is here now only a repository counts.
    at_rev: bool,
}

impl<'a> Others<'a> {
    fn of(model: &'a Model, vcs: &dyn Vcs, changes: &Changes, head: At) -> Result<Others<'a>> {
        let reads = Reads::new(model, &[]);
        let is_model =
            |p: &&str| MODEL_NAMES.contains(&p.rsplit('/').next().unwrap_or(p)) && reads.rule(p);
        let changed = changes.all.iter().map(|c| c.path.as_str());
        let mut models: HashSet<String> = changed.filter(is_model).map(str::to_string).collect();
        // The folder may hold no such project now.
        if let At::Rev(rev) | At::Made(rev) = head {
            let held = vcs.files_at(rev)?.unwrap_or_default();
            let held = held.iter().map(String::as_str).filter(is_model);
            models.extend(held.map(str::to_string));
        }
        Ok(Others {
            model,
            models,
            at_rev: matches!(head, At::Rev(_)),
        })
    }

    /// Whether `path` is in one of them, or is one (a repository nested in this one). Each
    /// folder is looked at once.
    fn hold(&self, path: &str, known: &mut HashMap<String, bool>) -> bool {
        let root = &self.model.root;
        let mut is_one = |dir: &str| {
            if let Some(&is) = known.get(dir) {
                return is;
            }
            let is = MODEL_NAMES.iter().any(|n| {
                let file = format!("{dir}/{n}");
                let here = root.join(&file);
                let counts = || !self.at_rev || crate::store::exists(&root.join(dir).join(".git"));
                self.models.contains(&file)
                    || here != self.model.model_path && crate::store::is_file(&here) && counts()
            });
            known.insert(dir.to_string(), is);
            is
        };
        let mut rest = path.trim_end_matches('/');
        let folder = path.ends_with('/') || crate::store::is_dir(&root.join(rest));
        if folder && is_one(rest) {
            return true;
        }
        while let Some((dir, _)) = rest.rsplit_once('/') {
            if is_one(dir) {
                return true;
            }
            rest = dir;
        }
        false
    }
}

#[cfg(test)]
mod tests;
