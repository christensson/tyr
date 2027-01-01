//! What a UI shows of a run (ADR 0060): `tyr events --strict` of the files a person named to
//! it, as one flat list with the lines around it, and when it has to be judged again. The
//! terminal UI and the web UI draw it line by line: neither decides a verdict, an order or a
//! word of its own, nor when an answer is out of date.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value, json};

use super::outdated::Versions;
use super::words::{
    beside_words, count_of, judged_line, linked_since_line, made_elsewhere, outdated_lines,
    pass_reasons, qualified, section_counts, target_reasons, untested_lines, verdict_words,
};
use super::{
    EventsArgs, EventsResult, OpenRow, Status, TypeSection, Verdict, glob_dir, letter, open, plain,
};
use crate::api::activity::ago;
use crate::api::coverage::may_be_in_line;
use crate::api::how_far::{Groups, Tested};
use crate::api::{Workspace, command_word};
use crate::diagnostic::{Code, Severity};
use crate::disk::{Stamp, racy};
use crate::shell::Word;
use crate::store::Stands;
use crate::words;

mod by_item;
mod naming;
pub use by_item::{ByItem, NOTHING_OF_IT};
pub(crate) use naming::posix_words;
pub use naming::{line, names};

/// The files a person named, and the version to judge them at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultsArgs {
    /// Files or globs, as `tyr events` takes them.
    pub paths: Vec<String>,
    /// As `tyr events --head`; the working tree without.
    pub head: Option<String>,
}

/// A run as a UI shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Results {
    /// Why nothing is judged: no file matches, the model has no event types. Every other field
    /// but `command` is empty then.
    pub refused: Option<String>,
    /// The last line of `tyr events --strict`; where that says `ok`, `nothing open`.
    pub verdict: String,
    /// `--strict` fails.
    pub failed: bool,
    /// What makes the verdict less sure than it looks, in one line.
    pub alert: Option<String>,
    /// The counts of each event type, a line each.
    pub counts: Vec<String>,
    /// What it was judged by: "against the project as it is now", or "at v0.9 (…): …".
    pub against: String,
    /// The command whose output is the evidence.
    pub command: Word,
    /// What is open ([`open`]) with what the model excuses, then the problems, notes and files
    /// read, then what is not open: so each item and target judged is in a row.
    pub rows: Vec<OpenRow>,
    /// How many of the rows, the first ones, are of what is open.
    pub open: usize,
    /// The counts of the whole run, for the line that says how far the project is
    /// (`how_far.rs`); not in [`Shown`]'s JSON.
    pub tested: Option<Tested>,
    /// The version it is judged at, as it was named; `None`: by the project as it is now.
    pub version: Option<String>,
    /// Of one item ([`ByItem::item`]), judged at a version where it reads otherwise than now: the
    /// line that says so.
    pub other_text: Option<String>,
    /// The one other commit the whole run was made on, where it can be judged there (`--head`).
    pub made_on: Option<String>,
    /// Where each file named in the rows is.
    files: Vec<(String, PathBuf)>,
}

/// The groups after what [`open`] gives.
pub(crate) const PROBLEMS: &str = "problems in the events";
const NOTES: &str = "notes";
const FILES: &str = "files read";
const NOT_JUDGED: &str = "listed only, since the model gives no outcome";
const AGAINST_NOW: &str = "against the project as it is now";
pub(crate) const TARGETS_PASS: &str = "other targets that pass";

/// Beside when it was judged; and beside the command.
pub const NOT_THE_EVIDENCE: &str = "this view is not the evidence";
pub const THE_EVIDENCE: &str = "the evidence is what this gives:";
/// Why an answer shown is out of date, until it is judged again.
pub const FILES_CHANGED: &str = "the result files changed";
pub const PROJECT_CHANGED: &str = "the project changed";
/// The project as it lies on disk does not load: nothing can be judged by it.
pub const PROJECT_UNREAD: &str = "the project cannot be read as it is now";
/// An answer shown again after another view, until the files were looked at.
pub const LOOKING: &str = "looking whether the result files changed";
/// Said once it is.
pub const JUDGED_AGAIN: &str = "result files changed: judged again";
/// Where nobody named files.
pub const NONE_NAMED: &str =
    "no result files named: z f in Check asks for them, as does `tyr events PATH… --tui`";
/// The same in the browser.
pub const NONE_NAMED_WEB: &str = "no result files named: tyr reads results only from the files you name, here or with `tyr webui --events PATH`";

/// In the browser with another project chosen than `named`, the one files are named for.
pub fn named_elsewhere(named: &str) -> String {
    format!("result files are named for {named}: choose it in the top bar to see its results")
}

/// Beside a run's counts where the rest shown is a part of the project.
pub const WHOLE_RUN: &str = "the whole run, also outside the paths given";

/// "judged 3 min ago": when an answer judged `at` was, both in seconds since 1970.
pub fn judged_ago(at: u64, now: u64) -> String {
    match ago(at, now) {
        now if now == "now" => format!("judged {now}"),
        t => format!("judged {t} ago"),
    }
}

/// How a line or a word is to stand out, in the colours of each UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Muted,
    Warn,
    /// The verdict of a run that leaves nothing open.
    Strong,
    /// What failed; as a line, the verdict of a run that leaves something open.
    Failed,
}

/// How an outcome, a status or a group's name stands out.
fn word_tone(word: &str) -> Tone {
    match word {
        w if w.starts_with("fail") || w.starts_with("error") => Tone::Failed,
        w if w.starts_with("pass") || w.is_empty() => Tone::Plain,
        _ => Tone::Warn,
    }
}

/// A part of a row's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Name,
    /// Its [`Results::tone`] says how it stands out.
    Word,
    Text,
    Title,
}

impl OpenRow {
    /// What a row says in one line, in its order. A heading's count stands apart, at the end.
    pub fn line(&self) -> Vec<(Part, &str)> {
        let (name, word) = ((Part::Name, &self.name), (Part::Word, &self.word));
        let (text, title) = ((Part::Text, &self.text), (Part::Title, &self.title));
        let all = match self.level {
            0 => vec![word, title],
            // Why it is open, before a title that may be long.
            _ => vec![name, word, text, title],
        };
        (all.into_iter())
            .filter(|(_, t)| !t.is_empty())
            .map(|(p, t)| (p, t.as_str()))
            .collect()
    }

    /// The file it names and the line in it.
    pub fn place(&self) -> Option<String> {
        (!self.file.is_empty()).then(|| format!("{}:{}", self.file, self.line))
    }

    /// All it says, for a place where it may take several lines.
    pub fn whole(&self) -> String {
        let place = self.place().unwrap_or_default();
        let parts = [&place, &self.name, &self.word, &self.text, &self.title];
        let said: Vec<&str> = (parts.into_iter().map(String::as_str))
            .filter(|p| !p.is_empty())
            .collect();
        said.join(" · ")
    }
}

/// That what stands there was judged at a version, for a place with no room for more:
/// "at v0.9". An id is cut.
pub fn at(version: &str) -> String {
    let id = version.len() > 12 && version.chars().all(|c| c.is_ascii_hexdigit());
    format!("at {}", if id { &version[..12] } else { version })
}

/// Refuses a version that `--head` cannot name, before anything is judged at it.
pub fn check_version(ws: &Workspace, args: &ResultsArgs) -> crate::Result<()> {
    if let Some(rev) = &args.head {
        ws.vcs()?.show(rev)?;
    }
    Ok(())
}

impl Results {
    /// Those of files that cannot be judged, and why.
    pub fn refusal(why: String, command: Word) -> Results {
        Results {
            refused: Some(why),
            command,
            ..Results::default()
        }
    }

    /// These without the rows, of which a run may have thousands: what the lines that say how
    /// far the project is are made of.
    pub fn without_rows(&self) -> Results {
        Results {
            refused: self.refused.clone(),
            against: self.against.clone(),
            tested: self.tested.clone(),
            version: self.version.clone(),
            ..Results::default()
        }
    }

    /// Where the file a row names is.
    pub fn path(&self, file: &str) -> Option<&Path> {
        let found = self.files.iter().find(|(name, _)| name == file);
        found.map(|(_, path)| path.as_path())
    }

    /// How the word of row `k` stands out: a heading's only when it is of what is open.
    pub fn tone(&self, k: usize) -> Tone {
        match self.rows.get(k) {
            Some(r) if r.level > 0 || k < self.open || r.word == PROBLEMS => word_tone(&r.word),
            _ => Tone::Plain,
        }
    }

    /// What stands above the rows, always, a line each: how sure it is, when it was judged (`at`,
    /// in seconds since 1970, 0 before) and that it is not the evidence, the verdict, the
    /// counts, and by what. `doubt`: why it may be out of date; `again`: it is being judged
    /// again, or for the first time; `part`: the UI shows only a part of the project.
    pub fn head(
        &self,
        at: u64,
        now: u64,
        doubt: Option<&str>,
        again: bool,
        part: bool,
    ) -> Vec<(Tone, String)> {
        let mut out = self.sure(at, now, doubt, again);
        if at == 0 || self.refused.is_some() {
            return out;
        }
        let tone = match self.failed {
            true => Tone::Failed,
            false => Tone::Strong,
        };
        out.push((tone, self.verdict.clone()));
        out.extend(self.alert.clone().map(|a| (Tone::Warn, a)));
        out.extend(self.counts.iter().map(|c| (Tone::Plain, c.clone())));
        out.push((Tone::Muted, self.against.clone()));
        if part {
            out.push((Tone::Warn, WHOLE_RUN.to_string()));
        }
        out.push((
            Tone::Muted,
            crate::hint!("{THE_EVIDENCE} `{}`", self.command),
        ));
        out
    }

    /// What stands above the rows of one item ([`ByItem::item`]), always: how sure they are, and
    /// at which version they were judged when that is not the project of now.
    pub fn brief(
        &self,
        at: u64,
        now: u64,
        doubt: Option<&str>,
        again: bool,
    ) -> Vec<(Tone, String)> {
        let mut out = self.sure(at, now, doubt, again);
        if at > 0 && self.refused.is_none() {
            out.extend(self.alert.clone().map(|a| (Tone::Warn, a)));
            let other = Some(&self.against).filter(|a| *a != AGAINST_NOW);
            out.extend(other.map(|a| (Tone::Warn, format!("judged {a}"))));
            out.extend(self.other_text.clone().map(|t| (Tone::Warn, t)));
        }
        out
    }

    /// Whether what is shown is out of date, when it was judged and that it is not the
    /// evidence, and why there is nothing.
    fn sure(&self, at: u64, now: u64, doubt: Option<&str>, again: bool) -> Vec<(Tone, String)> {
        let mut out = Vec::new();
        match (doubt, at) {
            (Some(why), 0) => out.push((Tone::Warn, why.to_string())),
            (None, 0) => out.push((Tone::Muted, "judging…".to_string())),
            (Some(why), _) => {
                let more = if again { "; judging again…" } else { "" };
                out.push((Tone::Warn, format!("may be out of date: {why}{more}")));
            }
            (None, _) => {}
        }
        if at == 0 {
            return out;
        }
        // Before what a small screen has no room for.
        let when = judged_ago(at, now);
        out.push((Tone::Muted, format!("{when}; {NOT_THE_EVIDENCE}")));
        out.extend(self.refused.clone().map(|why| (Tone::Warn, why)));
        out
    }

    /// Where the file `row` names is, with the line: in full, but for a file of the project.
    pub fn path_of(&self, row: &OpenRow) -> Option<String> {
        let at = row.place()?;
        let path = self.path(&row.file).map(|p| p.to_string_lossy());
        Some(path.map_or(at, |p| format!("{p}:{}", row.line)))
    }

    /// The row whose item row `k` is about: itself, or the test above a result.
    pub fn item_row(&self, k: usize) -> Option<&OpenRow> {
        let row = self.rows.get(k)?;
        match row.level {
            3 => self.rows[..k].iter().rev().find(|r| r.level < 3),
            _ => Some(row),
        }
        .filter(|r| !r.id.is_empty())
    }

    /// The row at `k`, or, where a heading is, the nearest one in the direction moved, else in
    /// the other.
    pub fn nearest(&self, k: usize, down: bool) -> Option<usize> {
        let k = k.min(self.rows.len().checked_sub(1)?);
        let is = |n: &usize| self.rows[*n].level > 0;
        let forward = (k..self.rows.len()).find(is);
        let back = (0..=k).rev().find(is);
        match down {
            true => forward.or(back),
            false => back.or(forward),
        }
    }

    /// The row that is what `was` was in an earlier answer, near place `k`: the same item,
    /// target or line of a file, below the same item and in the same group where it can be.
    pub fn row_again(&self, was: &[OpenRow], k: usize) -> Option<usize> {
        let row = was.get(k)?;
        let same = |r: &OpenRow| {
            (r.level, &r.id, &r.project, &r.name) == (row.level, &row.id, &row.project, &row.name)
                && r.file == row.file
                && (!row.id.is_empty() || (r.line, &r.text) == (row.line, &row.text))
        };
        let above = |rows: &[OpenRow], k: usize, level: u8| {
            let at = rows[..k].iter().rposition(|r| r.level < level)?;
            Some((rows[at].id.clone(), rows[at].word.clone()))
        };
        let under = above(was, k, row.level);
        let mut all = (0..self.rows.len()).filter(|&n| same(&self.rows[n]));
        let first = all.clone().next();
        all.find(|&n| above(&self.rows, n, row.level) == under)
            .or(first)
    }
}

/// What the server answers a browser that shows the results: them, and how sure they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    /// Why there is nothing to show: nobody named files, or not for this project.
    pub none: Option<String>,
    /// When they were judged, in seconds since 1970; 0: not yet.
    pub at: u64,
    /// Why they are out of date though the server judges no newer ones now.
    pub stale: Option<String>,
    pub results: Results,
}

/// The names below stand here alone, for the server that writes them and the browser that
/// reads them: by hand, since serde's reading of these types is 8 kB of the browser app.
impl Shown {
    pub fn to_json(&self) -> Value {
        let r = &self.results;
        let mut out = Map::new();
        let mut put = |name: &str, v: Value| {
            out.insert(name.to_string(), v);
        };
        put("none", json!(self.none));
        put("at", json!(self.at));
        put("stale", json!(self.stale));
        put("refused", json!(r.refused));
        put("verdict", json!(r.verdict));
        put("failed", json!(r.failed));
        put("alert", json!(r.alert));
        put("counts", json!(r.counts));
        put("against", json!(r.against));
        put("command", json!(r.command));
        put("version", json!(r.version));
        put("other_text", json!(r.other_text));
        put("made_on", json!(r.made_on));
        put("open", json!(r.open));
        put("rows", r.rows.iter().map(row_to_json).collect());
        let file = |(name, path): &(String, PathBuf)| json!([name, path.to_string_lossy()]);
        put("files", r.files.iter().map(file).collect());
        Value::Object(out)
    }

    /// What [`Shown::to_json`] wrote; `None` for anything else, so that no field an older or
    /// newer server leaves out passes for one that says nothing.
    pub fn read(v: &Value) -> Option<Shown> {
        let text = |v: &Value| v.as_str().map(str::to_string);
        // Absent is not the same as null.
        let may_be = |name: &str| match v.get(name)? {
            Value::Null => Some(None),
            t => Some(Some(text(t)?)),
        };
        let list = |name: &str| v[name].as_array();
        let file = |f: &Value| Some((text(&f[0])?, PathBuf::from(f[1].as_str()?)));
        Some(Shown {
            none: may_be("none")?,
            at: v["at"].as_u64()?,
            stale: may_be("stale")?,
            results: Results {
                refused: may_be("refused")?,
                verdict: text(&v["verdict"])?,
                failed: v["failed"].as_bool()?,
                alert: may_be("alert")?,
                counts: list("counts")?.iter().map(text).collect::<Option<_>>()?,
                against: text(&v["against"])?,
                command: serde_json::from_value(v.get("command")?.clone()).ok()?,
                version: may_be("version")?,
                other_text: may_be("other_text")?,
                made_on: may_be("made_on")?,
                open: v["open"].as_u64()? as usize,
                rows: list("rows")?
                    .iter()
                    .map(row_of_json)
                    .collect::<Option<_>>()?,
                files: list("files")?.iter().map(file).collect::<Option<_>>()?,
                ..Results::default()
            },
        })
    }
}

/// A row without what it says nothing in: a run has thousands.
fn row_to_json(r: &OpenRow) -> Value {
    let mut out = Map::new();
    out.insert("level".into(), json!(r.level));
    let project = r.project.as_deref().unwrap_or_default();
    let said = [
        ("word", r.word.as_str()),
        ("id", &r.id),
        ("project", project),
        ("name", &r.name),
        ("title", &r.title),
        ("text", &r.text),
        ("file", &r.file),
    ];
    for (name, t) in said.into_iter().filter(|(_, t)| !t.is_empty()) {
        out.insert(name.into(), json!(t));
    }
    if r.line > 0 {
        out.insert("line".into(), json!(r.line));
    }
    Value::Object(out)
}

fn row_of_json(v: &Value) -> Option<OpenRow> {
    let text = |name: &str| match v.get(name) {
        None => Some(String::new()),
        Some(t) => t.as_str().map(str::to_string),
    };
    Some(OpenRow {
        level: v["level"].as_u64()? as u8,
        word: text("word")?,
        id: text("id")?,
        project: Some(text("project")?).filter(|p| !p.is_empty()),
        name: text("name")?,
        title: text("title")?,
        text: text("text")?,
        file: text("file")?,
        line: v.get("line").map_or(Some(0), Value::as_u64)? as usize,
    })
}

/// The project's items as earlier commits held them, kept from one judgement to the next.
#[derive(Clone, Default)]
pub struct Kept(Arc<Mutex<Versions>>);

/// How many commits [`Kept`] holds at most when a judgement starts: each holds every item.
const COMMITS_KEPT: usize = 8;

/// Judge the files `args` names, as `tyr events --strict` does.
pub fn results(ws: &Workspace, args: &ResultsArgs, kept: &Kept) -> Results {
    judged(ws, args, kept).0
}

/// [`results`], with what they say of each item.
///
/// The state of the history that the answer is kept by is to be noted before this is called: it
/// asks version control once, at its start.
pub fn judged(ws: &Workspace, args: &ResultsArgs, kept: &Kept) -> (Results, ByItem) {
    let _once = crate::vcs::once();
    let command = command(ws, args);
    match judge(ws, args, kept) {
        Ok((r, by_item)) => (Results { command, ..r }, by_item),
        Err(e) => (Results::refusal(e.message, command), ByItem::default()),
    }
}

/// Where the files `args` names are or would be, each name whole: the same for the same files
/// named from another directory.
pub fn places(ws: &Workspace, args: &ResultsArgs) -> Vec<String> {
    let bases = ws.bases();
    let names = args.paths.iter().map(|p| p.trim());
    let mut out: Vec<String> = (names.filter(|p| !p.is_empty()))
        .map(|raw| {
            let raw = &plain(Path::new(raw));
            let at = glob_dir(&bases, raw).unwrap_or(raw);
            let base = (bases.iter()).find(|b| crate::store::exists(&b.join(at)));
            let whole = plain(&base.unwrap_or(&bases[0]).join(raw));
            one_spelling(&whole, cfg!(windows), |dir| {
                matches!(crate::store::stands(Path::new(dir)), Some(Stands::Folder))
            })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The whole path or pattern `path` as every other spelling of it gives it: one separator
/// between two parts, on Windows `\\` and a capital drive letter, no `.`, and no `..` where that
/// means the same. Windows takes `..` for the part before it by the text alone; elsewhere the
/// part before it must be a folder (`is_folder`), not a link, whose `..` is somewhere else. A
/// path that keeps its `\\?\` stays as it is: after it every part means itself. On text only, so
/// that it works the same on every platform. Upper and lower case count: whether they name the
/// same file is up to each folder.
fn one_spelling(path: &str, windows: bool, is_folder: impl Fn(&str) -> bool) -> String {
    if windows && path.starts_with(r"\\?\") {
        return path.to_string();
    }
    let separates = |c: char| c == '/' || (windows && c == '\\');
    let sep = if windows { "\\" } else { "/" };
    let mut rest = path;
    let mut root = String::new();
    // Parts that `..` never leaves: a network path's server and share.
    let mut fixed = 0;
    let drive = path.as_bytes();
    if windows && drive.len() > 1 && drive[0].is_ascii_alphabetic() && drive[1] == b':' {
        root = path[..2].to_ascii_uppercase();
        rest = &path[2..];
    } else if windows && path.starts_with(separates) && path[1..].starts_with(separates) {
        root.push_str(sep);
        fixed = 2;
    }
    let rooted = rest.starts_with(separates);
    if rooted {
        root.push_str(sep);
    }
    let whole = |parts: &[&str]| format!("{root}{}", parts.join(sep));
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split(separates).filter(|p| !p.is_empty()) {
        match part {
            _ if parts.len() < fixed => parts.push(part),
            "." => {}
            ".." if parts.len() == fixed && rooted => {}
            ".." if parts.len() > fixed
                && parts.last() != Some(&"..")
                && (windows || is_folder(&whole(&parts))) =>
            {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    whole(&parts)
}

fn judge(ws: &Workspace, args: &ResultsArgs, kept: &Kept) -> crate::Result<(Results, ByItem)> {
    let args = EventsArgs {
        paths: args.paths.clone(),
        head: args.head.clone(),
        strict: true,
        ..EventsArgs::default()
    };
    let at = super::at_version(ws, &args)?;
    let judged = at.as_ref().map_or(ws, |a| &a.ws);
    // Taken out while it is used: a judgement that is stopped leaves none half read.
    let lock = || kept.0.lock().unwrap_or_else(PoisonError::into_inner);
    let mut versions = std::mem::take(&mut *lock());
    if versions.len() > COMMITS_KEPT {
        versions.clear();
    }
    let r = super::judge_at(judged, at.as_ref(), &args, &mut versions)?;
    *lock() = versions;
    let found = super::files(judged, &args.paths)?;
    let names = super::labels(judged, &found).into_iter().map(|(n, _)| n);
    let files = names.zip(found.into_iter().map(|(p, _)| p)).collect();
    let (rows, open) = rows(judged, &r);
    let mut tested = Tested::of(judged, &r, Word::default());
    tested.groups = Groups::of(&rows);
    let shown = Results {
        refused: None,
        failed: !r.ok,
        verdict: match r.ok {
            true => format!("nothing open: {}", verdict_words(&r)),
            false => format!("{}: {}", r.overall().word(), verdict_words(&r)),
        },
        alert: alert(&r, notes(&r).len(), "below"),
        counts: (r.types.iter())
            .map(|t| match r.types.len() {
                1 => section_counts(t),
                _ => format!("{}: {}", t.label, section_counts(t)),
            })
            .collect(),
        against: match &r.head {
            Some(h) => judged_line(h).trim_start_matches("judged ").to_string(),
            None => AGAINST_NOW.to_string(),
        },
        command: Word::default(),
        tested: Some(tested),
        version: r.head.as_ref().map(|h| h.rev.clone()),
        other_text: None,
        made_on: r.made_on.clone(),
        rows,
        open,
        files,
    };
    let now = at.is_some().then_some(ws);
    Ok((shown, ByItem::new(judged, now, r)))
}

/// `tyr events PATH… --strict`, from the directory the UI was started in.
pub(crate) fn command(ws: &Workspace, args: &ResultsArgs) -> Word {
    let named: Vec<Word> = (args.paths.iter())
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(command_word)
        .collect();
    let project = ws.home_id().map(|id| format!("--project {id} "));
    let head = args.head.as_deref().map(command_word);
    words!(
        "tyr {}events {}{} --strict",
        project.unwrap_or_default(),
        Word::all(&named),
        head.map_or(Word::default(), |h| words!(" --head {}", h)),
    )
}

/// What a reader must know beside the verdict, whatever row is in sight; `at`: where the
/// problems and notes stand.
fn alert(r: &EventsResult, notes: usize, at: &str) -> Option<String> {
    let sources = || r.types.iter().flat_map(|t| &t.sources);
    let mut places = HashSet::new();
    let mut other = HashSet::new();
    for s in sources() {
        places.insert((&s.file, s.line));
        if s.other_commit {
            other.insert((&s.file, s.line));
        }
    }
    let mut said = Vec::new();
    said.extend(made_elsewhere(other.len(), places.len()));
    if (r.diagnostics.iter()).any(|d| d.code == Code::ExternalVersionUnnamed) {
        said.push("not every project is judged at its version then".to_string());
    }
    let mut below = Vec::new();
    if !r.diagnostics.is_empty() {
        below.push(count_of(r.diagnostics.len(), "problem"));
    }
    if notes > 0 {
        below.push(count_of(notes, "note"));
    }
    if !below.is_empty() {
        said.push(format!("{} {at}", below.join(" and ")));
    }
    (!said.is_empty()).then(|| said.join("; "))
}

/// The lines of `tyr events` that stand beside its lists: what to do about outdated passes,
/// what passes over a link younger than the run or without a test in some run, where a missing link may be, whose run it is, files that hold nothing, and what is not known.
fn notes(r: &EventsResult) -> Vec<String> {
    let of_type = |t: &TypeSection| {
        let may_be = t.through.iter().filter_map(|x| {
            let line = may_be_in_line(&x.may_be_in)?;
            Some(format!("through {}: {line}", x.link))
        });
        outdated_lines(t)
            .into_iter()
            .chain(linked_since_line(t))
            .chain(untested_lines(t))
            .chain(may_be)
            .collect::<Vec<_>>()
    };
    (r.types.iter().flat_map(of_type))
        .chain(r.whose_run.clone())
        .chain(r.without_events())
        .chain(r.notes.iter().cloned())
        .collect()
}

/// Every row, and how many are of what is open.
fn rows(ws: &Workspace, r: &EventsResult) -> (Vec<OpenRow>, usize) {
    let mut out = open(ws, r);
    let excused = (out.iter()).position(|r| r.level == 0 && r.word == super::EXCUSED);
    let n = excused.unwrap_or(out.len());
    let mut group = |word: &str, title: String, rows: Vec<OpenRow>, n: usize| {
        if !rows.is_empty() {
            out.push(OpenRow {
                word: word.to_string(),
                title,
                text: n.to_string(),
                ..OpenRow::default()
            });
            out.extend(rows);
        }
    };
    let problems: Vec<OpenRow> = (r.diagnostics.iter())
        .map(|d| OpenRow {
            level: 1,
            word: match d.severity {
                Severity::Error => format!("error[{}]", d.code),
                Severity::Warning => format!("warning[{}]", d.code),
            },
            text: match &d.item {
                Some(item) => format!("{item}: {}", d.message),
                None => d.message.clone(),
            },
            file: d.file.clone(),
            line: d.line,
            ..OpenRow::default()
        })
        .collect();
    let count = problems.len();
    group(PROBLEMS, String::new(), problems, count);
    let notes: Vec<OpenRow> = (notes(r).into_iter())
        .map(|text| OpenRow {
            level: 1,
            text,
            ..OpenRow::default()
        })
        .collect();
    let count = notes.len();
    group(NOTES, String::new(), notes, count);
    let files: Vec<OpenRow> = (r.files.iter())
        .map(|f| OpenRow {
            level: 1,
            text: format!(
                "{} in {}",
                count_of(f.events, "event"),
                count_of(f.sources, "source")
            ),
            file: f.file.clone(),
            line: 1,
            ..OpenRow::default()
        })
        .collect();
    let count = files.len();
    group(FILES, String::new(), files, count);
    // What is not open: the items of each status `--strict` accepts, each with its targets.
    let several = r.types.len() > 1;
    for status in Status::ALL.into_iter().filter(|s| s.accepted()) {
        for t in &r.types {
            for x in &t.through {
                let items = || x.items.iter().filter(|i| i.status == status);
                let mut held = Vec::new();
                for i in items() {
                    held.push(OpenRow {
                        level: 1,
                        id: i.item.id.clone(),
                        project: i.item.project.clone(),
                        name: qualified(&i.item),
                        title: i.item.title.clone(),
                        text: match i.excused_by() {
                            Some(k) => format!("rule {}", letter(k)),
                            None => beside_words(i).join("; "),
                        },
                        ..OpenRow::default()
                    });
                    held.extend(i.targets.iter().map(|l| {
                        let of = ws.summary_ref(l.at);
                        let (word, text) = match l.out_of_scope {
                            Some(k) => (Status::OutOfScope.word(), format!("rule {}", letter(k))),
                            None => (l.outcome.word(), pass_reasons(l).join("; ")),
                        };
                        OpenRow {
                            level: 2,
                            word: word.to_string(),
                            id: l.id.clone(),
                            project: of.project,
                            name: l.name.clone(),
                            title: of.title,
                            text,
                            ..OpenRow::default()
                        }
                    }));
                }
                let title = match (several, t.through.len() > 1) {
                    (_, true) => format!("{} through {}", t.label, x.link),
                    (true, false) => t.label.clone(),
                    _ => String::new(),
                };
                group(status.word(), title, held, items().count());
            }
        }
    }
    // The targets that no row names yet for their type: those that pass beside another that does
    // not, or link to nothing, and those the model does not judge.
    for t in &r.types {
        let through = format!("{} through ", t.label);
        let mut of_type = false;
        let named: HashSet<(Option<String>, String)> = (out.iter())
            .filter(|r| {
                if r.level == 0 {
                    of_type = !several || r.title == t.label || r.title.starts_with(&through);
                }
                of_type && r.level == 2
            })
            .map(|r| (r.project.clone(), r.id.clone()))
            .collect();
        let title = if several {
            t.label.clone()
        } else {
            String::new()
        };
        let judged = t.outcome.is_some();
        let left: Vec<OpenRow> = (t.targets.iter())
            .filter(|t| !judged || t.outcome == Some(Verdict::Pass))
            .filter(|t| !judged || !named.contains(&(t.item.project.clone(), t.item.id.clone())))
            .map(|t| OpenRow {
                level: 2,
                word: t.outcome.map_or("", Verdict::word).to_string(),
                id: t.item.id.clone(),
                project: t.item.project.clone(),
                name: qualified(&t.item),
                title: t.item.title.clone(),
                text: (target_reasons(t).into_iter())
                    .chain([count_of(t.events.len(), "event")])
                    .collect::<Vec<_>>()
                    .join("; "),
                ..OpenRow::default()
            })
            .collect();
        let count = left.len();
        let word = if judged { TARGETS_PASS } else { NOT_JUDGED };
        if !left.is_empty() {
            out.push(OpenRow {
                word: word.to_string(),
                title,
                text: count.to_string(),
                ..OpenRow::default()
            });
            out.extend(left);
        }
    }
    (out, n)
}

/// The files a person named as they are on disk, to see that they changed.
#[derive(Debug, Clone)]
pub struct Files {
    /// Each file found, or why there are none.
    found: Result<Vec<(PathBuf, Stamp)>, String>,
    /// The places where another one may appear: the directories of the globs and files, and
    /// each place a plain name may be at.
    around: Vec<(PathBuf, Stamp)>,
    /// The commit `--head` names: a tag or a branch may move.
    head: Option<String>,
    taken: SystemTime,
}

impl Files {
    /// Look the names up.
    pub fn find(ws: &Workspace, args: &ResultsArgs) -> Files {
        let paths = &args.paths;
        let taken = SystemTime::now();
        let mut around: Vec<PathBuf> = Vec::new();
        for raw in paths.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
            let raw = &plain(Path::new(raw));
            let at = glob_dir(&ws.bases(), raw).unwrap_or(raw);
            around.extend(ws.bases().iter().map(|b| b.join(at)));
        }
        let mut stamp = |p: PathBuf| {
            let s = crate::store::stamp_followed(&p);
            (p, s)
        };
        // Before the lookup, so that a file that comes meanwhile is seen at the next look.
        let mut before: Vec<_> = around.into_iter().map(&mut stamp).collect();
        let found = super::files(ws, paths).map_err(|e| e.message);
        let found = found.map(|f| f.into_iter().map(|(p, _)| stamp(p)).collect::<Vec<_>>());
        for (p, _) in found.iter().flatten() {
            let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
            if !before.iter().any(|(b, _)| *b == dir) {
                before.push(stamp(dir));
            }
        }
        Files {
            found,
            around: before,
            head: head_commit(ws, args),
            taken,
        }
    }

    /// Them again: looked up again when a file may have come, else each looked at.
    pub fn again(&self, ws: &Workspace, args: &ResultsArgs, walk: bool) -> Files {
        let moved = |(p, s): &(PathBuf, Stamp)| crate::store::stamp_followed(p) != *s;
        if walk || self.found.is_err() || self.around.iter().any(moved) {
            return Files::find(ws, args);
        }
        let taken = SystemTime::now();
        let mut now = self.clone();
        for (p, s) in now.found.iter_mut().flatten() {
            *s = crate::store::stamp_followed(p);
        }
        now.head = head_commit(ws, args);
        now.taken = taken;
        now
    }

    fn same(&self, other: &Files) -> bool {
        self.found == other.found && self.head == other.head
    }

    /// Written so shortly before they were looked at that they may be written still, or be
    /// written again without a stamp of another time.
    fn fresh(&self) -> bool {
        (self.found.iter().flatten()).any(|(_, s)| racy(s, self.taken))
    }
}

fn head_commit(ws: &Workspace, args: &ResultsArgs) -> Option<String> {
    let shown = ws.vcs().ok()?.show(args.head.as_deref()?).ok()?;
    Some(shown.commit.id)
}

/// What to do after a look at the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The answer stands.
    Stands,
    /// They changed, and may be written still: the answer is out of date.
    Wait,
    /// They are to be judged: `changed` when the answer is out of date by them.
    Judge { changed: bool },
}

/// How long files that go on changing are waited for before they are judged as they are.
pub const LONGEST_WAIT: Duration = Duration::from_secs(15);

/// When to judge again: once the files stay as they are for a while, at the latest after
/// [`LONGEST_WAIT`], and at once when there are none.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    judged: Option<Files>,
    /// Since when they are other files than those judged.
    since: Option<SystemTime>,
}

impl Watch {
    /// They were judged as `files`, looked up before they were read.
    pub fn judged(&mut self, files: Files) {
        self.judged = Some(files);
        self.since = None;
    }

    /// The files as last judged, to be looked at again.
    pub fn files(&self) -> Option<&Files> {
        self.judged.as_ref()
    }

    pub fn looked(&mut self, now: &Files) -> Next {
        let Some(judged) = &mut self.judged else {
            return Next::Judge { changed: false };
        };
        if now.same(judged) {
            self.since = None;
            // Written in the same tick after they were read: only another read can tell.
            if judged.fresh() && !now.fresh() {
                return Next::Judge { changed: false };
            }
            judged.around.clone_from(&now.around);
            return Next::Stands;
        }
        let since = *self.since.get_or_insert(now.taken);
        let waited = now.taken.duration_since(since).unwrap_or_default();
        match now.found.is_err() || !now.fresh() || waited >= LONGEST_WAIT {
            true => Next::Judge { changed: true },
            false => Next::Wait,
        }
    }
}

#[cfg(test)]
mod tests;
