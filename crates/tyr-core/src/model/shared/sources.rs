//! Where the models of the projects that definitions are taken from are read: as they are on
//! disk now ([`Live`]) or at a revision ([`AtRevision`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::super::{ExternalDecl, MODEL_NAMES};
use crate::disk::Stamp;
use crate::resolver::{self, Locations, Source};
use crate::shell::Word;
use crate::vcs::across::{Across, Unknown};
use crate::{Error, err, hint, words};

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
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, Why>;

    /// What says where that project is, right or wrong; `None` when nothing does.
    fn found_through(&self, declaring_root: &Path, decl: &ExternalDecl) -> Option<Source>;

    /// Whether the model's template `path` is there.
    fn has_template(&self, path: &Path) -> bool {
        crate::store::is_file(path)
    }
}

/// The model files read in one load, by path, so that a project read for its definitions
/// and then loaded as an external is read once. Kept for that load only. With each the
/// file's time from before it was read.
#[derive(Clone, Default)]
pub struct Texts(std::rc::Rc<std::cell::RefCell<BTreeMap<PathBuf, (String, Stamp)>>>);

#[cfg(test)]
thread_local! {
    /// The model files read from disk on this thread, for a test to count.
    pub(in crate::model) static READ: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Texts {
    /// The text of the model file `file`, from disk the first time.
    pub fn read(&self, file: &Path) -> std::io::Result<String> {
        if let Some((t, _)) = self.0.borrow().get(file) {
            return Ok(t.clone());
        }
        #[cfg(test)]
        READ.with(|r| r.borrow_mut().push(file.to_path_buf()));
        let stamp = crate::store::stamp(file);
        let text = crate::store::read_string(file)?;
        (self.0.borrow_mut()).insert(file.to_path_buf(), (text.clone(), stamp));
        Ok(text)
    }

    /// The time and length `file` had before it was read here.
    pub(crate) fn stamp(&self, file: &Path) -> Stamp {
        self.0.borrow().get(file).and_then(|(_, s)| *s)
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
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, Why> {
        let located = resolver::locate(declaring_root, declaring_root, decl, &self.locations)
            .map_err(|e| Why::Places(e.message))?;
        let Some(at) = located else {
            return Err(Why::NotFound(looked(declaring_root, decl, &self.locations)));
        };
        let (file, text) = model_text(&at.path, &self.texts)
            .map_err(|why| Why::Wrong(format!("{why}{FOUND_THROUGH}{})", at.source.describe())))?;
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
    /// By the directories of a project and of a source it takes from, a revision and the
    /// version named there: what stands for the
    /// revision in the source's own repository.
    named: std::cell::RefCell<BTreeMap<Taken, Elsewhere>>,
}

/// The directories of a project and of a source it takes from, a revision, a version.
type Taken = ([PathBuf; 2], String, String);

/// How to read a source in another repository at the version named of it, or why it cannot
/// be.
type Elsewhere = Result<(SourceVcs, String), String>;

type SourceVcs = std::rc::Rc<dyn crate::vcs::Vcs>;

impl<'a> Repositories<'a> {
    pub fn new(vcs: &'a dyn crate::vcs::Vcs) -> Repositories<'a> {
        Repositories {
            vcs,
            live: Live::process(),
            own: std::cell::OnceCell::new(),
            opened: Default::default(),
            named: Default::default(),
        }
    }

    /// The source in `dir`, in a repository of its own, at what stands there for `rev` of the
    /// project in `root`, whose history is `vcs`: the version `version`, unless that
    /// repository records another (ADR 0058).
    fn elsewhere(
        vcs: &dyn crate::vcs::Vcs,
        (root, rev): (&Path, &str),
        dir: &Path,
        version: Option<&str>,
    ) -> Elsewhere {
        let Some(other) = crate::vcs::git_at(dir).map(SourceVcs::from) else {
            return Err("it is not in a git repository".into());
        };
        let across = Across::new(vcs, root);
        match across.at(rev, other.as_ref(), dir, version) {
            Ok(Ok(s)) => Ok((other, s.rev)),
            Ok(Err(Unknown::Unnamed)) => Err(NOT_HERE.into()),
            Ok(Err(Unknown::Named(why))) => Err(format!("it is in another repository, and {why}")),
            Err(e) => Err(e.message),
        }
    }

    /// The version control of the source in `dir`, when it is in this repository.
    pub(crate) fn same(&self, dir: &Path) -> Option<SourceVcs> {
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
/// project in that repository as the revision has it, one in another at the version the model
/// names of it there (ADR 0058), any other as it is now, saying so (ADR 0048).
pub struct AtRevision<'a> {
    pub repositories: &'a Repositories<'a>,
    pub rev: String,
    /// A directory the model was read from that stands for another (a version written out
    /// elsewhere, ADR 0041): its externals are found from the other.
    pub stands_for: Option<(PathBuf, PathBuf)>,
    /// The sources read in a repository of their own, by directory, with the revision there:
    /// what such a one takes from its own repository is read at that revision too.
    through: std::cell::RefCell<BTreeMap<PathBuf, (SourceVcs, String)>>,
}

/// Why a source is read as it is now, where no version of it is named.
const NOT_HERE: &str = "it is not in this project's repository";

impl<'a> AtRevision<'a> {
    pub fn new(repositories: &'a Repositories<'a>, rev: &str) -> AtRevision<'a> {
        AtRevision {
            repositories,
            rev: rev.to_string(),
            stands_for: None,
            through: Default::default(),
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

/// The source `now` as revision `rev` of its history `vcs` has it.
fn at(vcs: &dyn crate::vcs::Vcs, rev: &str, now: SourceText) -> Result<SourceText, Why> {
    match vcs.read_at(Some(rev), &now.file) {
        Ok(Some(text)) => Ok(SourceText { text, ..now }),
        Ok(None) => Err(Why::Wrong(format!(
            "{} has no {} at {rev}",
            now.dir.display(),
            now.file,
        ))),
        Err(e) => Err(Why::Wrong(e.message)),
    }
}

impl Sources for AtRevision<'_> {
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, Why> {
        let declaring_root = self.real(declaring_root);
        let now = self.repositories.live.read(declaring_root, decl)?;
        let version = decl.version.as_deref();
        let through = self.through.borrow().get(declaring_root).cloned();
        let there = match &through {
            // What takes from it was itself read at a version of its own repository.
            Some((vcs, rev)) => {
                Repositories::elsewhere(vcs.as_ref(), (declaring_root, rev), &now.dir, version)
            }
            None => match (self.repositories.same(&now.dir), version) {
                (Some(g), _) => {
                    return at(g.as_ref(), &self.rev, now);
                }
                (None, None) => Err(NOT_HERE.to_string()),
                (None, Some(v)) => {
                    let key = (
                        [declaring_root, &now.dir].map(Path::to_path_buf),
                        self.rev.clone(),
                        v.to_string(),
                    );
                    let known = self.repositories.named.borrow().get(&key).cloned();
                    known.unwrap_or_else(|| {
                        let of = (declaring_root, self.rev.as_str());
                        // From the project that takes from it, which may not be the opened one;
                        // one in no repository of ours was read as it is now, at no revision.
                        let e = match self.repositories.same(declaring_root) {
                            Some(own) => {
                                Repositories::elsewhere(own.as_ref(), of, &now.dir, version)
                            }
                            None => Err(NOT_HERE.to_string()),
                        };
                        (self.repositories.named.borrow_mut()).insert(key, e.clone());
                        e
                    })
                }
            },
        };
        match there {
            Ok((vcs, rev)) => {
                let read = at(vcs.as_ref(), &rev, now)?;
                (self.through.borrow_mut()).insert(read.dir.clone(), (vcs, rev));
                Ok(read)
            }
            Err(why) => Ok(SourceText {
                note: Some(format!(
                    "the definitions taken from {} are as it is now: {why}",
                    decl.id
                )),
                ..now
            }),
        }
    }

    fn found_through(&self, declaring_root: &Path, decl: &ExternalDecl) -> Option<Source> {
        (self.repositories.live).found_through(self.real(declaring_root), decl)
    }

    fn has_template(&self, path: &Path) -> bool {
        let vcs = self.repositories.vcs;
        // Of a project whose folder need not be there, its version says it.
        if vcs.held_in().is_none() || self.stands_for.is_some() {
            return crate::store::is_file(path);
        }
        (vcs.place(&resolver::lexical(path)))
            .is_some_and(|(_, p)| vcs.read_from_top(&self.rev, &p).is_ok_and(|t| t.is_some()))
    }
}

/// The name and text of the model file in `dir`.
fn model_text(dir: &Path, texts: &Texts) -> Result<(String, String), String> {
    let file = resolver::model_file_at(dir)?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    texts
        .read(&file)
        .map(|t| (name, t))
        .map_err(|e| format!("cannot read {}: {e}", file.display()))
}

/// Where tyr looked for `decl` and found nothing, in words.
fn looked(declaring_root: &Path, decl: &ExternalDecl, locations: &Locations) -> String {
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
    looked.join("; ")
}

/// Why a project that definitions are taken from was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Nothing says where it is; the places looked at, in words.
    NotFound(String),
    /// What the place given for it lacks.
    Wrong(String),
    /// It is there, and its model does not parse.
    Broken(String),
    /// A file that says where projects are cannot be read.
    Places(String),
}

impl Why {
    /// In words, for one line of a list.
    pub fn words(&self) -> &str {
        match self {
            Why::NotFound(_) => "not found",
            Why::Wrong(w) | Why::Broken(w) | Why::Places(w) => w,
        }
    }

    /// [`Why::words`] without what a parser shows below its first line.
    fn first_line(&self) -> &str {
        self.words().lines().next().unwrap_or_default()
    }

    /// Whether saying where the project is helps; else a file is to be repaired first.
    pub fn wants_place(&self) -> bool {
        matches!(self, Why::NotFound(_) | Why::Wrong(_))
    }
}

/// A project that a model takes definitions from and that was not read, with what its error
/// says ([`missing_error`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub id: String,
    pub why: Why,
    /// What says where it is, in words: the command, or the flag of the run.
    pub command: Word,
    /// Where to get it, when that model says so.
    pub url: Option<String>,
    /// The model that takes from it: the opened project's, or one it takes from in turn.
    pub by: PathBuf,
    /// What that model takes: `field types verdict; event types testrun`.
    pub takes: String,
}

impl Missing {
    /// The source `decl`, not read since `why`, which the project in `by_dir` declares and
    /// takes `takes` from. The command records it so that it is found before `found`, the
    /// location tyr has for it now.
    pub(super) fn new(
        decl: &ExternalDecl,
        why: Why,
        by_dir: &Path,
        takes: String,
        found: Option<Source>,
    ) -> Missing {
        let id = &decl.id;
        let command = match found {
            None => words!("tyr projects add {id} PATH"),
            Some(Source::User(_)) => words!("tyr projects add --force {id} PATH"),
            Some(Source::ModelPath) => add_local(by_dir, id, &Word::plain("PATH"), false),
            Some(Source::Local(_)) => add_local(by_dir, id, &Word::plain("PATH"), true),
            // Given for this run (or in `TYR_PROJECTS`), before any file.
            Some(Source::Override) => words!("--project-path {id}=PATH"),
        };
        Missing {
            id: id.clone(),
            why,
            command,
            url: decl.url.clone(),
            by: resolver::model_file_at(by_dir).unwrap_or_else(|_| by_dir.join(MODEL_NAMES[0])),
            takes,
        }
    }

    /// As the error of one missing project, before the others are known.
    pub(super) fn error(self) -> Error {
        missing_error(vec![self])
    }

    /// What is wrong with it, with the command where only that tells what to do: for the list
    /// of `tyr projects`.
    pub fn problem(&self) -> String {
        match &self.why {
            Why::NotFound(_) => crate::api::NOT_FOUND.to_string(),
            Why::Wrong(w) => {
                // The list has a column for what says where it is.
                let w = w.split(FOUND_THROUGH).next().unwrap_or(w);
                hint!("{w}; say where a copy of it is: `{}`", self.command)
            }
            why => why.first_line().to_string(),
        }
    }

    /// What is wrong and what to do, one line each, the first naming the project.
    fn lines(&self) -> Vec<String> {
        let (id, command) = (&self.id, &self.command);
        let for_the_run = (command.text()).is_some_and(|c| c.starts_with("--"));
        let first = match &self.why {
            Why::NotFound(_) => {
                format!("this project needs the project {id}, which tyr can't find on this machine")
            }
            why => format!(
                "this project needs the project {id}, which tyr can't read: {}",
                why.words()
            ),
        };
        let next = match &self.why {
            Why::NotFound(_) => {
                let from = (self.url.as_ref()).map_or(String::new(), |u| format!(" from {u}"));
                hint!("{GET}{from}, then say where it is: `{}`", command)
            }
            Why::Wrong(_) if for_the_run => hint!("{GIVE}: `{}` (or in TYR_PROJECTS)", command),
            Why::Wrong(_) => {
                let get =
                    (self.url.as_ref()).map_or(String::new(), |u| format!(" (get one from {u})"));
                hint!("{SAY}: `{}`{}", command, get)
            }
            Why::Broken(_) => {
                format!("{REPAIR} that model, or get a copy of the project that is right")
            }
            Why::Places(_) => format!("{REPAIR} that file"),
        };
        let run = match &self.why {
            // With a file of places that cannot be read, the other externals stop the run.
            Why::Broken(_) | Why::Places(_) => String::new(),
            _ if for_the_run => String::new(),
            _ => format!("{RUN}: `--project-path {id}=PATH`. "),
        };
        let mut out = vec![
            first,
            next,
            format!(
                "{run}{NEEDED} {} takes definitions from it: {}",
                self.by.display(),
                self.takes
            ),
        ];
        if let Why::NotFound(looked) = &self.why {
            out.push(format!("{LOOKED}: {looked}"));
        }
        out
    }
}

// How the lines on what to do start, which `without_hint` leaves out.
const GET: &str = "Get a copy of it";
const SAY: &str = "Say where a copy of it is";
const GIVE: &str = "Give the right place";
const REPAIR: &str = "Repair";
const RUN: &str = "For one run";
const NEEDED: &str = "Needed because";
const LOOKED: &str = "Looked for it";
const EACH: &str = "Say where each of";

/// Before what says where a wrong place was learnt.
const FOUND_THROUGH: &str = " (found through ";

/// How many missing projects the error names one by one.
const NAMED: usize = 5;

/// The error of a model whose only fault is that the projects `missing`, each once, were not
/// read: what is missing first, then what to do.
pub(in crate::model) fn missing_error(missing: Vec<Missing>) -> Error {
    let message = match missing.as_slice() {
        [one] => one.lines().join("\n"),
        many => {
            let mut lines = vec![format!(
                "this project needs {} projects that tyr can't find or read on this machine:",
                many.len()
            )];
            lines.extend((many.iter().take(NAMED)).map(|m| {
                let from = (m.url.as_ref()).map_or(String::new(), |u| format!("; get it from {u}"));
                // The file is the same for all: it is named once, below.
                let why = match &m.why {
                    Why::Places(_) => "the file that says where it is cannot be read",
                    why => why.first_line(),
                };
                format!("- {}: {why}{from}", m.id)
            }));
            if many.len() > NAMED {
                lines.push(format!("- and {} more", many.len() - NAMED));
            }
            // What to repair comes first: a command for a place helps nothing before.
            if let Some(m) = many.iter().find(|m| matches!(m.why, Why::Places(_))) {
                lines.push(format!("{REPAIR} that file: {}", m.why.first_line()));
            }
            if let Some(m) = many.iter().find(|m| matches!(m.why, Why::Broken(_))) {
                lines.push(format!(
                    "{REPAIR} each model that does not parse, or get a copy that is right, first of {}",
                    m.id
                ));
            }
            if let Some(m) = many.iter().find(|m| m.why.wants_place()) {
                let whose = match many.iter().all(|m| m.why.wants_place()) {
                    true => "them",
                    false => "the others",
                };
                let command = &m.command;
                lines.push(hint!("{EACH} {whose} is, the first with `{}`", command));
            }
            if let Some(last) = lines.last_mut() {
                last.push_str("; `tyr projects` lists them all, with what to run");
            }
            lines.join("\n")
        }
    };
    Error {
        missing,
        ..Error::new(crate::ErrorKind::Unavailable, message)
    }
}

/// The error of the model at `file` that has the faults `own` besides the projects it lacks,
/// `error`: those first, since nothing works without them, and every other fault after.
pub(in crate::model) fn beside_missing(mut error: Error, file: &Path, own: &[Error]) -> Error {
    let what = match own.len() {
        1 => "a problem of its own".to_string(),
        n => format!("{n} problems of its own"),
    };
    // The message of several sends to `tyr projects`, which trusts no model with a fault.
    let first = match error.missing.len() {
        1 => "",
        _ => ", to repair before `tyr projects` answers",
    };
    error.kind = crate::ErrorKind::Model;
    let file = file.display();
    (error.message).push_str(&format!("\nThe model {file} has {what}{first}:"));
    for e in own {
        error.message.push_str(&format!("\n- {}", e.message));
    }
    error
}

/// Why a project that lacks the projects `missing` cannot be opened from another one, in one
/// line: `it needs demo/lib, which tyr can't find on this machine: …`.
pub fn needs(missing: &[Missing]) -> String {
    match missing {
        [] => String::new(),
        [m] => match &m.why {
            Why::NotFound(_) => hint!(
                "it needs {}, which tyr can't find on this machine: `{}`",
                m.id,
                m.command
            ),
            why => format!("it needs {}, which tyr can't read: {}", m.id, why.words()),
        },
        many => {
            let ids: Vec<&str> = many.iter().map(|m| m.id.as_str()).collect();
            format!(
                "it needs {}, which tyr can't find or read on this machine",
                crate::users::some_of(&ids, "and")
            )
        }
    }
}

/// The command that records `path` for the project `id` in the project at `by_dir`, which
/// declares it. A file there comes before the model's `path:` and the user's registry, but
/// only one of the project that declares it: the command names its directory, wherever it is
/// run. `again`: a file of the project records it already.
fn add_local(by_dir: &Path, id: &str, path: &Word, again: bool) -> Word {
    let force = if again { "--force " } else { "" };
    let command = words!("projects add --local {}{} {}", force, id, path);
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
        "{}",
        hint!(
            "externals '{id}': found at {} and, from {by}, at {}: two checkouts of one project, \
             which must be the same one. {HINT}{}`",
            first.display(),
            other.display(),
            command
        )
    )
}

/// How the hint of [`two_checkouts`] starts, up to its command.
const HINT: &str = "Say where it is: `";

/// The same hint where there is no command (ADR 0075).
fn no_command() -> String {
    format!("{}{}", HINT.trim_end_matches('`'), crate::shell::NOT_SHOWN)
}

/// Whether an error of a model says that a project it needs is not where tyr looks, or at two
/// places: the model may be right, and where projects are is the user's to say.
pub fn needs_location(e: &Error) -> bool {
    !e.missing.is_empty() || e.message.contains(HINT) || e.message.contains(&no_command())
}

/// `message` without the hints of [`missing_error`] and [`two_checkouts`], for an old version:
/// they change where the project is found now, which may be right.
pub fn without_hint(message: &str) -> String {
    let hints = [GET, SAY, GIVE, REPAIR, RUN, NEEDED, LOOKED, EACH];
    let lines: Vec<&str> = (message.lines())
        .filter(|l| !hints.iter().any(|h| l.starts_with(h)))
        .collect();
    let message = lines.join("\n").replace(&format!(" {}", no_command()), "");
    let hint = format!(" {HINT}");
    let mut parts = message.split(&hint);
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        out.push_str(p.split_once('`').map_or("", |(_, after)| after));
    }
    out
}
