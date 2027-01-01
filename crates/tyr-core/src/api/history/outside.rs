//! The files that changed in what no item holds, such as code: what `impact`, `diff` and the
//! reports count beside the items (ADR 0041).
//!
//! The dangerous error is silence: "nothing changed" read where a line of code did. So a file
//! counts unless what changed in it is known to be said by the items' rows, or to be blank
//! lines and line ends alone. One the project does not read is not opened: version control says
//! that it differs. Which files are code, or matter, is not known, and not said.

use std::collections::{HashMap, HashSet};

use super::{At, FileVersions, Scanned, Versions};
use crate::Result;
use crate::api::scope::Scope;
use crate::api::version::Changes;
use crate::model::{MODEL_NAMES, Model};
use crate::vcs::{FileChange, FileStatus, Mode, Reads, Vcs};

/// How many files a line names.
pub const NAMED: usize = 3;

/// The files inside the project's folder that changed outside of its items.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Outside {
    /// How many: files without items, and those where text or code beside the items changed.
    pub count: usize,
    /// The first of them: those changed or removed, then the new ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// How many of them are in the folder of another project in this one's; they are not named.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub in_other_projects: usize,
}

impl Outside {
    /// `3 files changed: src/a.c, src/b.c, tools/run.sh`, with what is not named as a number.
    pub fn words(&self) -> String {
        self.words_as(str::to_string)
    }

    /// The same with each name as `name` writes it.
    pub fn words_as(&self, name: impl Fn(&str) -> String) -> String {
        let names: Vec<String> = (self.files.iter().take(NAMED)).map(|f| name(f)).collect();
        let s = if self.count == 1 { "" } else { "s" };
        let mut out = format!("{} file{s} changed", self.count);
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

    /// The line of every front end: `Outside of items, 1 file changed: src/a.c`; `None` where
    /// nothing did.
    pub fn line(&self) -> Option<String> {
        (self.count > 0).then(|| format!("Outside of items, {}", self.words()))
    }
}

/// What is asked about: the two versions, and what the same answer says already.
pub(in crate::api) struct Asked<'a> {
    pub(in crate::api) changes: &'a Changes,
    pub(in crate::api) versions: &'a Versions,
    /// Where the newer version is read.
    pub(in crate::api) head: At<'a>,
    pub(in crate::api) scope: &'a Scope,
    /// The files of which it says what changed: the model, say.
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
    // Whether it is new, and its path.
    let mut files: Vec<(bool, &str)> = (changes.all.iter())
        .filter(|c| c.status != FileStatus::LeftOut && scope.contains(&c.path))
        .filter(|c| !asked.told.contains(&c.path))
        .filter(|c| !moved.contains(c.path.as_str()))
        .filter(|c| {
            crate::stop::here();
            #[cfg(test)]
            crate::growth::step();
            counts(model, c, v)
        })
        .map(|c| (c.status == FileStatus::Added, c.path.as_str()))
        .collect();
    let modes = changes.modes.iter().map(String::as_str);
    files.extend(modes.filter(|p| scope.contains(p)).map(|p| (false, p)));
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

/// Whether the change of `c` is of something that no item holds.
fn counts(model: &Model, c: &FileChange, v: &Versions) -> bool {
    if c.mode != Mode::Same {
        return true;
    }
    // Not read by the project: nobody looks into it.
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
/// ends. Right beside an item or the tag also without the lines of comment marks and fences
/// alone: they come and go with it.
fn lines(v: &Scanned) -> Vec<&str> {
    let all: Vec<&str> = v.text.lines().map(str::trim_end).collect();
    let mut out = vec![false; all.len()];
    let line_of = |at: usize| v.lines.partition_point(|&s| s <= at).max(1) - 1;
    let tag = v.doc.as_ref().and_then(|d| d.tag.as_ref());
    let held = (v.items.iter().map(|it| it.line - 1..it.end_line))
        .chain(tag.map(|t| line_of(t.span.start)..line_of(t.span.end.saturating_sub(1)) + 1));
    for mut at in held {
        while at.start > 0 && (all.get(at.start - 1)).is_some_and(|l| only_marks(l)) {
            at.start -= 1;
        }
        while all.get(at.end).is_some_and(|l| only_marks(l)) {
            at.end += 1;
        }
        let end = at.end.min(all.len());
        out[at.start.min(end)..end].fill(true);
    }
    (all.into_iter().zip(out))
        .filter(|(l, out)| !out && !l.is_empty())
        .map(|(l, _)| l)
        .collect()
}

/// Whether a line is blank, or holds nothing but a comment's marks or the fence of a tag block.
fn only_marks(line: &str) -> bool {
    let line = line.trim();
    let marks = line.trim_end_matches("xml tyr").trim_end();
    marks.chars().all(|c| "/*#-!%`~\"'<>".contains(c))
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
        Ok(Others { model, models })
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
                self.models.contains(&file)
                    || here != self.model.model_path && crate::store::is_file(&here)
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
