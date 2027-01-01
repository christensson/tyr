//! What differs between the commit that a run names and the one it is compared with: nothing
//! but results read here, which is no other version (ADR 0055); or other files, such as code,
//! or items or the model, which the warning says (ADR 0058). One question to version control
//! for each such commit, whatever it holds.
//!
//! The dangerous errors: a file taken for a result that is something else, and "its items and
//! model are the same" said where that was not looked at. What is not known is left unsaid.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use super::outdated::{Other, Run};
use super::words::count_of as count_words;
use super::{Judged, Whose, slashed};
use crate::model::Model;
use crate::vcs::{Apart, Held, HeldAs, IGNORE_FILES, Vcs};

/// How many files a message names.
const NAMED: usize = 3;

/// The files that differ, results aside, by what they are to the project: their names, `None`
/// for a file in the folder of another project.
#[derive(Default)]
struct Differ {
    model: bool,
    items: Vec<Option<String>>,
    others: Vec<Option<String>>,
    /// Whether the items or the model differ is not known: what says which files are read
    /// differs, or a file that could not be read or is not known to be left out.
    unsure: bool,
}

impl Judged<'_> {
    /// Whether what `a` has in the new version is a result and nothing else: a plain file that
    /// none of `projects` (their index in the world) reads itself, as its items, its model or its
    /// settings, and that is read here and holds an event or its source; or that is new there with
    /// the text of such a file, line ends aside: the results of a release, judged from where they
    /// are kept now.
    fn is_result(&self, vcs: &dyn Vcs, a: &Apart, projects: &[usize]) -> bool {
        let Some(new) = a.new.as_ref().filter(|n| n.is == HeldAs::File) else {
            return false;
        };
        // The path need not be there any more.
        let Some(file) = real(&a.path) else {
            return false;
        };
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or(".");
        if name.starts_with('.')
            || crate::model::MODEL_NAMES.contains(&name)
            || name == crate::model::index::INDEX_NAME
        {
            return false;
        }
        let read = self.results.contains(&file);
        if !read && a.old.is_some() {
            return false;
        }
        let mut members = projects.iter().filter_map(|&k| self.world.member(k));
        let own = members.any(|m| {
            let model = &m.project.model;
            let root = crate::store::canonical(&model.root).unwrap_or(model.root.clone());
            (file.strip_prefix(root).ok())
                .is_some_and(|rel| crate::api::history::in_project(model, &slashed(rel)))
        });
        !own && (read
            || (vcs.read_content(&new.handle).ok().flatten())
                .is_some_and(|t| self.result_texts.contains(&text_id(&t))))
    }

    /// Take the commit compared with for the version tested where it and the run's commit differ
    /// in nothing but results read here, that one of the two adds to the other (ADR 0055): a
    /// commit cannot name itself, so results kept beside the project are always of the one
    /// before; and a version may be named where the results of a first machine are not yet, and
    /// the run of a second one was made on the commit that has them. Any other change makes it
    /// another version.
    pub(super) fn take_results_only(&mut self) {
        let mut same: Vec<usize> = Vec::new();
        // Those the run may be judged by: also one that only a listed project's links lead
        // into, such as a supplier of the product.
        let mut by = crate::users::rests_on_in(&self.world);
        by.extend(crate::users::looked_into(&self.world));
        let projects: Vec<usize> = (0..self.world.members.len())
            .filter(|&k| k == 0 || self.world.ids[k].is_some_and(|id| by.contains(id)))
            .collect();
        for n in 0..self.others.len() {
            crate::stop::here();
            let o = &self.others[n];
            let (Ok(commit), Ok(head)) = (&o.commit, &self.heads[&o.project]) else {
                continue;
            };
            let Ok(apart) = head.vcs.apart(commit, &head.commit) else {
                continue;
            };
            let result = |a: &Apart| self.is_result(&*head.vcs, a, &projects);
            let adds = |from: &str, to: &str, apart: &[Apart]| {
                !apart.is_empty()
                    && apart.iter().all(result)
                    && head.vcs.only_adds(from, to, &result).unwrap_or(false)
            };
            let since = adds(commit, &head.commit, &apart);
            let turned = || -> Vec<Apart> { apart.iter().cloned().map(Apart::turned).collect() };
            if !since && !adds(&head.commit, commit, &turned()) {
                self.others[n].apart = Some(apart);
                continue;
            }
            same.push(n);
            let short = |c: &str| c.get(..12).unwrap_or(c).to_string();
            let (run, with) = (short(commit), short(&head.commit));
            let which = match self.whose {
                Whose::Last => "the last ",
                Whose::Named | Whose::Report => "",
            };
            let taken = "taken as the version tested";
            let told = match (&head.version, since) {
                (Some(v), _) => {
                    let id = self.world.ids[o.project].unwrap_or_default();
                    format!(
                        "version {v} of {id} ({with}) and commit {run}, on which the results were made, differ only in results read here: {taken}"
                    )
                }
                (None, true) => format!(
                    "{which}commit {with} only adds results read here to commit {run}, on which they were made: {taken}"
                ),
                (None, false) => format!(
                    "commit {run}, on which the results were made, only adds results read here to {which}commit {with}: {taken}"
                ),
            };
            self.versions_told.push(told);
        }
        for n in same {
            self.others[n].only_results = true;
            let project = self.others[n].project;
            for s in self.sources.iter_mut().filter(|s| s.run == Run::Other(n)) {
                s.run = Run::Last(project);
                s.row.other_commit = false;
            }
        }
    }

    /// What differs between the commit `o` and the one compared with, to follow "made on
    /// another version": "; its items and model are the same, 1 other file differs (src/a.c)".
    /// The files of the opened project by name: of another one, whose file names may say who else
    /// uses it, how many.
    pub(super) fn what_differs(&self, o: &Other) -> String {
        let (Some(apart), Ok(head)) = (&o.apart, &self.heads[&o.project]) else {
            return String::new();
        };
        if apart.is_empty() {
            return "; no file differs between the two".into();
        }
        let Some(d) = self.sorted(o.project, &*head.vcs, apart) else {
            return String::new();
        };
        let names = |files: &[Option<String>]| {
            let known: Vec<&str> = files.iter().flatten().map(String::as_str).collect();
            let known = &known[..known.len().min(NAMED)];
            match (o.project, known.len()) {
                (1.., _) | (_, 0) => String::new(),
                (_, n) if n == files.len() => format!(" ({})", known.join(", ")),
                (_, n) => format!(" ({} and {} more)", known.join(", "), files.len() - n),
            }
        };
        let (items, others) = (d.items.len(), d.others.len());
        if d.unsure {
            let all: Vec<Option<String>> = (d.items.iter().chain(&d.others)).cloned().collect();
            return format!("; {}{}", differing(all.len(), ""), names(&all));
        }
        if !d.model && items == 0 {
            return match others {
                0 => "; only results read here differ between the two, but neither commit only adds them to the other".into(),
                n => format!(
                    "; its items and model are the same, {}{}",
                    differing(n, "other "),
                    names(&d.others)
                ),
            };
        }
        let what = match (d.model, items) {
            (true, 0) => "its model differs".to_string(),
            (true, n) => format!(
                "its model and {} with items differ{}",
                count_words(n, "file"),
                names(&d.items)
            ),
            (false, n) => format!(
                "{} with items {}{}",
                count_words(n, "file"),
                if n == 1 { "differs" } else { "differ" },
                names(&d.items)
            ),
        };
        match others {
            0 => format!("; {what}"),
            n => format!(
                "; {what}, and {}{}",
                count_words(n, "other file"),
                names(&d.others)
            ),
        }
    }

    /// The files of `apart` by what they are to project `k`, results read here aside; `None`
    /// where the project is not there.
    fn sorted(&self, k: usize, vcs: &dyn Vcs, apart: &[Apart]) -> Option<Differ> {
        let m = self.world.member(k)?;
        let model = &m.project.model;
        let root = crate::store::canonical(&model.root).ok()?;
        let model_file = model.rel_path(&model.model_path);
        let mut d = Differ {
            // What the model is, is then in another file.
            unsure: matches!(
                crate::store::stands(&model.model_path),
                Some(crate::store::Stands::Link)
            ),
            ..Differ::default()
        };
        // The folders with a model in one of the two versions, or here.
        let models: BTreeSet<PathBuf> = (apart.iter())
            .filter(|a| is_model(&a.path))
            .filter_map(|a| real(a.path.parent()?))
            .collect();
        let mut others: HashMap<PathBuf, bool> = HashMap::new();
        let mut anothers = |file: &Path| {
            let near = file.ancestors().skip(1).take_while(|dir| *dir != root);
            near.into_iter().any(|dir| {
                *others.entry(dir.to_path_buf()).or_insert_with(|| {
                    models.contains(dir)
                        || (crate::model::MODEL_NAMES.iter())
                            .any(|n| crate::store::is_file(&dir.join(n)))
                })
            })
        };
        for a in apart {
            crate::stop::here();
            let file = real(&a.path)?;
            let inside = file.strip_prefix(&root).ok().map(slashed);
            let read = (inside.as_ref()).is_some_and(|r| crate::api::history::in_project(model, r));
            // One with items too is more than a result.
            if self.results.contains(&file) && !read {
                continue;
            }
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let shown = (!anothers(&file)).then(|| {
                crate::resolver::relative_to(&file, &root).unwrap_or_else(|| slashed(&file))
            });
            if IGNORE_FILES.contains(&name) {
                d.unsure = true;
            }
            let Some(rel) = inside else {
                d.others.push(shown);
                continue;
            };
            if rel == model_file {
                match differ_in_text(vcs, a, |_| true) {
                    Text::Same => d.others.push(shown),
                    Text::Differs => d.model = true,
                    Text::Unknown => {
                        d.unsure = true;
                        d.others.push(shown);
                    }
                }
                continue;
            }
            // Another project's model in a folder of this one makes the folder that project's.
            d.unsure |= crate::model::MODEL_NAMES.contains(&name);
            let kind = |h: &Option<Held>| h.as_ref().is_none_or(|h| h.is == HeldAs::File);
            if !(kind(&a.old) && kind(&a.new)) {
                // A submodule or a link may bring items.
                d.unsure = true;
                d.others.push(shown);
                continue;
            }
            if !read {
                // Left out for a model in a folder above it, which the version need not have.
                d.unsure |= shown.is_none()
                    && model.file_type_for(&file).is_some()
                    && !matches!(differ_in_text(vcs, a, tagged), Text::Same);
                d.others.push(shown);
                continue;
            }
            match differ_in_text(vcs, a, tagged) {
                Text::Same => d.others.push(shown),
                Text::Differs => {
                    // With tags in the version compared with and not read: left out by a rule,
                    // or changed here since.
                    let read = m.project.known_files.binary_search(&rel).is_ok();
                    d.unsure |= a.new.is_some() && !read;
                    d.items.push(shown);
                }
                Text::Unknown => {
                    d.unsure = true;
                    d.others.push(shown);
                }
            }
        }
        Some(d)
    }

    /// How to judge the run at commit `commit` of the opened project, on which it was made;
    /// nothing where that would be refused, as the project has no model with event types there.
    pub(super) fn judge_there(&self, vcs: &dyn Vcs, commit: &str) -> String {
        let model = &self.ws.project().model;
        let model = (self.at.and_then(|a| a.model_now(0))).unwrap_or(model);
        let file = model.rel_path(&model.model_path);
        let there = (vcs.read_at(Some(commit), &file).ok().flatten()).and_then(|text| {
            Model::from_str_at(&text, &model.root, &model.model_path, vcs, commit).ok()
        });
        if self.paths.iter().all(|p| p.trim().is_empty())
            || there.is_none_or(|m| m.events.is_empty())
        {
            return String::new();
        }
        let short = commit.get(..12).unwrap_or(commit);
        crate::hint!("; to judge them at that version: `{}`", self.command(short))
    }
}

fn is_model(file: &Path) -> bool {
    let name = file.file_name().and_then(|n| n.to_str());
    name.is_some_and(|n| crate::model::MODEL_NAMES.contains(&n))
}

fn tagged(text: &str) -> bool {
    text.contains("<tyr-")
}

/// What the two texts of a file are to each other.
enum Text {
    /// The same line by line, or neither is one that counts.
    Same,
    Differs,
    Unknown,
}

/// The two versions of the file `a`, of which one at least must count for them to differ.
fn differ_in_text(vcs: &dyn Vcs, a: &Apart, counts: impl Fn(&str) -> bool) -> Text {
    let read = |h: &Option<Held>| match h {
        None => Some(None),
        Some(h) => (vcs.read_content(&h.handle).ok().flatten())
            .filter(|t| !crate::review::stands_for_a_file(t))
            .map(Some),
    };
    let (Some(old), Some(new)) = (read(&a.old), read(&a.new)) else {
        return Text::Unknown;
    };
    if ![&old, &new]
        .iter()
        .any(|t| t.as_deref().is_some_and(&counts))
    {
        return Text::Same;
    }
    let lines = |t: Option<String>| t.map(|t| t.replace("\r\n", "\n"));
    match lines(old) == lines(new) {
        true => Text::Same,
        false => Text::Differs,
    }
}

/// "1 other file differs", "3 files differ".
fn differing(n: usize, other: &str) -> String {
    match n {
        1 => format!("1 {other}file differs"),
        n => format!("{n} {other}files differ"),
    }
}

/// `file` as the file system names it, also one that is not there: by the folder above it that is.
fn real(file: &Path) -> Option<PathBuf> {
    let there = (file.ancestors()).find_map(|a| Some((a, crate::store::canonical(a).ok()?)));
    let (above, real) = there?;
    let rest = file.strip_prefix(above).ok()?;
    Some(match rest.as_os_str().is_empty() {
        true => real,
        false => real.join(rest),
    })
}

/// What tells one text from another, line ends aside.
pub(super) fn text_id(text: &str) -> String {
    crate::model::sha256_hex(text.replace("\r\n", "\n").as_bytes())
}
