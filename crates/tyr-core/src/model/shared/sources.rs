//! Where the models of the projects that definitions are taken from are read: as they are on
//! disk now ([`Live`]) or at a revision ([`AtRevision`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::super::{ExternalDecl, MODEL_NAMES};
use crate::resolver::{self, Locations, Source};
use crate::{Error, err};

/// A source project's model as read.
pub struct SourceText {
    /// The project's directory.
    pub dir: PathBuf,
    /// Its model file's name in `dir`.
    pub file: String,
    pub text: String,
    /// What a reader of an old version says about it ("as it is now"), if anything.
    pub note: Option<String>,
}

/// Where the models of the projects that definitions are taken from are read.
pub trait Sources {
    /// The model of the project `decl` names, as declared by the model in
    /// `declaring_root`; the error says what is wrong and where tyr looked.
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, String>;

    /// What says where that project is, right or wrong; `None` when nothing does.
    fn found_through(&self, declaring_root: &Path, decl: &ExternalDecl) -> Option<Source>;
}

/// The model files read in one load, by path, so that a project read for its definitions
/// and then loaded as an external is read once. Kept for that load only.
#[derive(Clone, Default)]
pub struct Texts(std::rc::Rc<std::cell::RefCell<BTreeMap<PathBuf, String>>>);

#[cfg(test)]
thread_local! {
    /// The model files read from disk on this thread, for a test to count.
    pub(in crate::model) static READ: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Texts {
    /// The text of the model file `file`, from disk the first time.
    pub fn read(&self, file: &Path) -> std::io::Result<String> {
        if let Some(t) = self.0.borrow().get(file) {
            return Ok(t.clone());
        }
        #[cfg(test)]
        READ.with(|r| r.borrow_mut().push(file.to_path_buf()));
        let text = crate::store::read_string(file)?;
        self.0.borrow_mut().insert(file.to_path_buf(), text.clone());
        Ok(text)
    }
}

/// The projects as they are on disk now, found as externals are ([`resolver::locate`]).
pub struct Live {
    pub locations: Locations,
    pub texts: Texts,
}

impl Live {
    /// With the locations of this process ([`resolver::default_locations`]).
    pub fn process() -> Live {
        Live {
            locations: resolver::default_locations(),
            texts: Texts::default(),
        }
    }
}

impl Sources for Live {
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, String> {
        let located = resolver::locate(declaring_root, declaring_root, decl, &self.locations)
            .map_err(|e| e.message)?;
        let Some(at) = located else {
            return Err(not_found(declaring_root, decl, &self.locations));
        };
        let (file, text) = model_text(&at.path, &self.texts)
            .map_err(|why| format!("{why} (found through {})", at.source.describe()))?;
        Ok(SourceText {
            dir: at.path,
            file,
            text,
            note: None,
        })
    }

    fn found_through(&self, declaring_root: &Path, decl: &ExternalDecl) -> Option<Source> {
        resolver::locate(declaring_root, declaring_root, decl, &self.locations)
            .ok()
            .flatten()
            .map(|at| at.source)
    }
}

/// A history and the source projects in the same repository, found and opened once however
/// many of its versions are read ([`AtRevision`]).
pub struct Repositories<'a> {
    pub vcs: &'a dyn crate::vcs::Vcs,
    live: Live,
    /// The repository of `vcs`, asked when a source is read first: it runs the version
    /// control.
    own: std::cell::OnceCell<Option<PathBuf>>,
    /// By a source's directory: how to read it at a revision, when it is in the repository
    /// of `vcs`.
    opened: std::cell::RefCell<BTreeMap<PathBuf, Option<SourceVcs>>>,
}

type SourceVcs = std::rc::Rc<dyn crate::vcs::Vcs>;

impl<'a> Repositories<'a> {
    pub fn new(vcs: &'a dyn crate::vcs::Vcs) -> Repositories<'a> {
        Repositories {
            vcs,
            live: Live::process(),
            own: std::cell::OnceCell::new(),
            opened: Default::default(),
        }
    }

    /// The version control of the source in `dir`, when it is in this repository.
    fn same(&self, dir: &Path) -> Option<SourceVcs> {
        if let Some(v) = self.opened.borrow().get(dir) {
            return v.clone();
        }
        let found = crate::vcs::git_at(dir)
            .filter(|g| {
                let own = self.own.get_or_init(|| self.vcs.repository());
                own.is_some() && g.repository() == *own
            })
            .map(SourceVcs::from);
        (self.opened.borrow_mut()).insert(dir.to_path_buf(), found.clone());
        found
    }
}

/// The projects at revision `rev` of the repository the project's history is in: a
/// project in that repository as the revision has it, any other as it is now, saying so
/// (ADR 0048).
pub struct AtRevision<'a> {
    pub repositories: &'a Repositories<'a>,
    pub rev: String,
    /// A directory the model was read from that stands for another (a version written out
    /// elsewhere, ADR 0041): its externals are found from the other.
    pub stands_for: Option<(PathBuf, PathBuf)>,
}

impl<'a> AtRevision<'a> {
    pub fn new(repositories: &'a Repositories<'a>, rev: &str) -> AtRevision<'a> {
        AtRevision {
            repositories,
            rev: rev.to_string(),
            stands_for: None,
        }
    }

    /// The directory `root` stands for, else `root`.
    fn real<'p>(&'p self, root: &'p Path) -> &'p Path {
        match &self.stands_for {
            Some((given, real)) if given == root => real,
            _ => root,
        }
    }
}

impl Sources for AtRevision<'_> {
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, String> {
        let declaring_root = self.real(declaring_root);
        let now = self.repositories.live.read(declaring_root, decl)?;
        match self.repositories.same(&now.dir) {
            Some(g) => match g.read_at(Some(&self.rev), &now.file) {
                Ok(Some(text)) => Ok(SourceText { text, ..now }),
                Ok(None) => Err(format!(
                    "{} has no {} at {}",
                    now.dir.display(),
                    now.file,
                    self.rev
                )),
                Err(e) => Err(e.message),
            },
            None => Ok(SourceText {
                note: Some(format!(
                    "the definitions taken from {} are as it is now: it is not in this project's repository",
                    decl.id
                )),
                ..now
            }),
        }
    }

    fn found_through(&self, declaring_root: &Path, decl: &ExternalDecl) -> Option<Source> {
        (self.repositories.live).found_through(self.real(declaring_root), decl)
    }
}

/// The name and text of the model file in `dir`.
fn model_text(dir: &Path, texts: &Texts) -> Result<(String, String), String> {
    if !crate::store::is_dir(dir) {
        return Err(format!("{} does not exist", dir.display()));
    }
    let Some(file) = MODEL_NAMES
        .iter()
        .map(|n| dir.join(n))
        .find(|p| crate::store::is_file(p))
    else {
        return Err(format!("no {} in {}", MODEL_NAMES[0], dir.display()));
    };
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    texts
        .read(&file)
        .map(|t| (name, t))
        .map_err(|e| format!("cannot read {}: {e}", file.display()))
}

/// Where tyr looked for `decl` and found nothing, in one sentence.
fn not_found(declaring_root: &Path, decl: &ExternalDecl, locations: &Locations) -> String {
    let mut looked = vec!["not given for this run (--project-path, TYR_PROJECTS)".to_string()];
    let files = resolver::local_files(declaring_root);
    if files.is_empty() {
        looked.push(format!(
            "no {} in {} or above",
            resolver::PROJECTS_FILE,
            declaring_root.display()
        ));
    } else {
        let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        looked.push(format!("not in {}", names.join(", ")));
    }
    if decl.path.is_none() {
        looked.push("the model gives no `path:`".into());
    }
    match &locations.user_registry {
        Some(u) => looked.push(format!("not in {}", u.display())),
        None => looked.push("no user registry on this system".into()),
    }
    format!("not found: {}", looked.join("; "))
}

/// The error of the source `decl` that cannot be read, which the project in `by_dir`
/// declares. The hint says how to record it so that it is found before `found`, the
/// location tyr has for it now.
pub(super) fn unavailable(
    decl: &ExternalDecl,
    why: &str,
    by_dir: &Path,
    found: Option<Source>,
) -> Error {
    let id = &decl.id;
    let command = match found {
        None => format!("tyr projects add {id} PATH"),
        Some(Source::User(_)) => format!("tyr projects add --force {id} PATH"),
        Some(Source::ModelPath) => add_local(by_dir, id, "PATH", false),
        Some(Source::Local(_)) => add_local(by_dir, id, "PATH", true),
        // Given for this run (or in `TYR_PROJECTS`), before any file.
        Some(Source::Override) => format!("--project-path {id}=PATH"),
    };
    err!(
        Model,
        "externals '{id}': this model takes definitions from it, and it cannot be read: {why}. \
         {HINT}{command}`"
    )
}

/// The command that records `path` for the project `id` in the project at `by_dir`, which
/// declares it. A file there comes before the model's `path:` and the user's registry, but
/// only one of the project that declares it: the command names its directory, wherever it is
/// run. `again`: a file of the project records it already.
fn add_local(by_dir: &Path, id: &str, path: &str, again: bool) -> String {
    let force = if again { "--force " } else { "" };
    let command = format!("projects add --local {force}{id} {path}");
    crate::api::projects::in_own_directory(&absolute(by_dir), &command)
}

/// `dir` as a command run elsewhere names it: a location of the run may be relative.
fn absolute(dir: &Path) -> PathBuf {
    crate::resolver::lexical(&std::path::absolute(dir).unwrap_or(dir.to_path_buf()))
}

/// The error of the project `decl`, already found at `first`, which the project `by` in
/// `by_dir` finds at `other` through `found`. The hint records the first one there.
pub(super) fn two_checkouts(
    decl: &ExternalDecl,
    first: &Path,
    (by, by_dir): (&str, &Path),
    other: &Path,
    found: Option<Source>,
) -> Error {
    let id = &decl.id;
    let path = crate::api::projects::dir_word(&absolute(first));
    let command = add_local(by_dir, id, &path, matches!(found, Some(Source::Local(_))));
    err!(
        Model,
        "externals '{id}': found at {} and, from {by}, at {}: two checkouts of one project, \
         which must be the same one. {HINT}{command}`",
        first.display(),
        other.display()
    )
}

/// How the hint of [`unavailable`] and [`two_checkouts`] starts, up to its command.
const HINT: &str = "Say where it is: `";

/// Whether an error of a model says that a project it needs is not where tyr looks: the
/// model may be right, and where projects are is the user's to say.
pub fn needs_location(message: &str) -> bool {
    message.contains(HINT)
}

/// `message` without the hints of [`unavailable`] and [`two_checkouts`], for an old version:
/// they change where the project is found now, which may be right.
pub fn without_hint(message: &str) -> String {
    let hint = format!(" {HINT}");
    let mut parts = message.split(&hint);
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        out.push_str(p.split_once('`').map_or("", |(_, after)| after));
    }
    out
}
