//! Links between documents whose file or heading is not there (ADR 0067), found with the scan
//! and only where the model asks (`broken_links:`): each document's links and anchors are read
//! with it, in the scan's threads ([`Prose`]), then where the links lead is looked at once
//! ([`find`]), so that the check itself reads nothing. What another machine may see otherwise is
//! not judged: what is ignored, left out of the work tree or outside the project. In doubt a link
//! is not called broken.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::{FileScan, Parsed};
use crate::disk::Stamp;
use crate::markdown::{Anchors, LinkKind, Written, is_place, link_target};
use crate::model::Model;
use crate::parse::RawItem;

/// What a Markdown file has for links between documents: its own that are judged, and the
/// anchors others may name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prose {
    pub links: Vec<Lead>,
    pub anchors: Anchors,
    /// Its text is one word, as a link to a file reads where links are not made (Windows).
    one_word: bool,
}

/// A link or picture into the project, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lead {
    pub line: usize,
    pub col: usize,
    /// The line its address stands on, which may be a later one.
    pub address_line: usize,
    /// The address as it is written.
    pub written: String,
    pub picture: bool,
    /// The file it names, from the project's directory.
    pub to: String,
    pub anchor: Option<String>,
    /// The text to replace to change the address, with what stands before and after it: found
    /// by an edit at this link and nowhere else. `None` where no text of one line is.
    pub edit: Option<Edit>,
    /// In an item's text: the item's id, empty where it has none.
    pub item: Option<String>,
}

/// The text around an address that an edit needs to find it, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub line: usize,
    pub before: String,
    pub after: String,
}

/// A link that leads nowhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    /// The document it is written in.
    pub file: String,
    pub lead: Lead,
    pub why: Why,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// No such file; the one document of that name elsewhere, with the address that leads to it.
    NoFile { elsewhere: Option<(String, String)> },
    /// The file's name is written with other capitals: its path, and the address with them.
    Capitals { path: String, address: String },
    /// The file has no such anchor; a near one.
    NoAnchor { near: Option<String> },
}

/// Where the files a link may name are looked for.
pub(super) enum Tree<'a> {
    /// Nowhere: no link is judged.
    Nowhere,
    /// The project's directory.
    Disk,
    /// A version written out into the project's directory, which stands for `root`: the ignore
    /// files above that one count. `nested`: the repositories nested in it.
    Written { nested: Vec<String>, root: PathBuf },
    /// Another version's files over the directory ([`super::Project::scan_overlaid`]).
    Version {
        known: &'a HashSet<String>,
        over: &'a HashMap<String, Option<String>>,
        extra: &'a [(String, String)],
        nested: Vec<String>,
    },
}

/// The links and anchors of the document `rel`, `items` its items as parsed. The links of a file
/// without items are left out: only documents that hold items are judged.
pub(super) fn read(model: &Model, rel: &str, text: &str, items: &[RawItem]) -> Prose {
    let style = (model.file_type_for(Path::new(rel))).map_or(Default::default(), |f| f.anchors);
    if items.is_empty() {
        return Prose {
            anchors: Anchors::of(text, style),
            one_word: one_word(text),
            links: Vec::new(),
        };
    }
    let (anchors, links) = Anchors::with_links(text, style);
    let links = (links.iter())
        .filter_map(|w| {
            let (to, anchor) = leads(rel, w)?;
            let item = item_at(items, w.start);
            Some(Lead {
                line: w.line,
                address_line: w.line + text[w.start..w.at.start].matches('\n').count(),
                col: w.col,
                written: text[w.at.clone()].to_string(),
                picture: w.picture,
                edit: edit(text, w, item.map(|i| &items[i]), items),
                to,
                anchor,
                item: item.map(|i| items[i].attr("id").unwrap_or_default().to_string()),
            })
        })
        .collect();
    Prose {
        links,
        anchors,
        one_word: false,
    }
}

/// The item of `items`, in the order of the file, whose text or tags hold byte `at`.
fn item_at(items: &[RawItem], at: usize) -> Option<usize> {
    let k = items
        .partition_point(|r| r.open.start <= at)
        .checked_sub(1)?;
    (at < end_of(&items[k])).then_some(k)
}

/// Where the item ends; one without a closing tag with its open one.
fn end_of(r: &RawItem) -> usize {
    r.close.as_ref().map_or(r.open.end, |c| c.end)
}

fn one_word(text: &str) -> bool {
    !text.is_empty() && !text.contains(char::is_whitespace)
}

/// The file and anchor that `w`, written in `from`, names, where it is judged at all: into the
/// project, by an address that no template completes and that is more than one bare word.
fn leads(from: &str, w: &Written) -> Option<(String, Option<String>)> {
    if w.kind == (LinkKind::Definition { used: false }) {
        return None;
    }
    let address = w.address.trim();
    let filled_in = |s: &str| s.contains(['{', '}', '<', '>', '|', '*', '$', '…', '\n']);
    if filled_in(address) {
        return None;
    }
    let (to, anchor) = link_target(from, address).filter(|(to, _)| !filled_in(to))?;
    let path = address.split(['#', '?']).next().unwrap_or_default();
    let anchor = anchor.filter(|a| !is_place(a)).map(str::to_string);
    if path.is_empty() {
        return anchor.map(|a| (to, Some(a)));
    }
    let words = path.contains(['/', '\\', '.']) && path.contains(char::is_alphanumeric);
    words.then_some((to, anchor))
}

/// The text by which an edit finds the address of `w`: as little as leads to this link alone.
/// `item`: the one it stands in, whose text `tyr set` changes; else `tyr doc` changes the prose.
fn edit(text: &str, w: &Written, item: Option<&RawItem>, items: &[RawItem]) -> Option<Edit> {
    if item.is_some_and(|r| r.in_quote(text)) {
        // Refused there.
        return None;
    }
    let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |p| p + 1);
    // Just what opens the address, then all of the link.
    let open = match w.kind {
        LinkKind::Inline => text[w.start..w.at.start].rfind('('),
        LinkKind::Definition { .. } => text[w.start..w.at.start].rfind(']'),
        LinkKind::Html => text[w.start..w.at.start]
            .rfind(char::is_whitespace)
            .map(|p| p + 1),
    }? + w.start;
    let after = (text[w.at.end..].chars().next()).filter(|c| !matches!(c, '\n' | '\r'));
    let end = w.at.end + after.map_or(0, char::len_utf8);
    for start in [open, w.start] {
        let old = &text[start..end];
        if old.contains(['\n', '\r', '`']) || old.contains("<tyr-") || old.contains("</tyr-") {
            continue;
        }
        let from = line_start(start);
        let found = match item {
            Some(r) => {
                let body = r.open.end..r.close.as_ref()?.start;
                let free = (r.tags()).all(|t| t.end <= start || end <= t.start);
                let field = (r.fields.iter()).any(|f| f.span.contains(&start));
                let mut hits = text[body.clone()].match_indices(old);
                let first = hits.next().map(|(p, _)| body.start + p);
                free && !field && first == Some(start) && hits.next().is_none()
            }
            None => {
                let line = from..(text[end..].find('\n')).map_or(text.len(), |p| end + p);
                // No item is on the line: a change there would be refused.
                let before = items.partition_point(|r| r.open.start < line.end);
                let free = (items[..before].last()).is_none_or(|r| end_of(r) <= line.start);
                free && text[from..].find(old) == Some(start - from)
            }
        };
        if found {
            return Some(Edit {
                line: w.line + text[w.start..start].matches('\n').count(),
                before: text[start..w.at.start].to_string(),
                after: text[w.at.end..end].to_string(),
            });
        }
    }
    None
}

/// What stands where a path of the project leads.
enum Look {
    There,
    /// The same path, but for capitals.
    Capitals(String),
    Not,
    /// It cannot be told, or is told otherwise elsewhere.
    Unsure,
}

/// The names in a folder.
struct Names {
    names: BTreeSet<String>,
    /// Each by itself in small letters.
    small: HashMap<String, String>,
    /// The folder is behind a link, which another system may not follow.
    link: bool,
}

impl Names {
    fn new(names: BTreeSet<String>, link: bool) -> Names {
        let small = (names.iter())
            .map(|n| (n.to_lowercase(), n.clone()))
            .collect();
        Names { names, small, link }
    }
}

/// What version control knows of the paths that are not here, each asked once and only when a
/// link is about to be told.
#[derive(Default)]
struct Repository {
    nested: Option<Vec<String>>,
    /// The files of the last commit.
    committed: Option<HashSet<String>>,
    /// Whether a sparse checkout leaves files out.
    sparse: Option<bool>,
}

/// The files read for their anchors alone, each with the time it was read at.
pub(super) type Targets = HashMap<String, Parsed>;

/// Where links lead, each question asked once.
struct Judge<'a> {
    model: &'a Model,
    tree: &'a Tree<'a>,
    in_memory: &'a HashMap<PathBuf, Vec<u8>>,
    /// The anchors of the documents scanned.
    scanned: BTreeMap<&'a str, &'a Arc<Prose>>,
    /// The paths of those by their file's name.
    named: HashMap<&'a str, Vec<&'a str>>,
    /// Those of other files, read for a scan before or by this one.
    before: Targets,
    read: BTreeMap<String, Option<ReadProse>>,
    folders: HashMap<String, Option<Rc<Names>>>,
    ignores: HashMap<PathBuf, Rc<Vec<ignore::gitignore::Gitignore>>>,
    repository: Repository,
}

/// A document's links and anchors as they were read, and the stamp of its file; none of one that
/// is not on disk.
pub(super) type ReadProse = (Arc<Prose>, Option<Stamp>);

/// The links of `results`, the files scanned, that lead nowhere in `tree`, in their order, and the
/// other files read for their anchors.
pub(super) fn find(
    model: &Model,
    tree: &Tree,
    results: &[(String, FileScan)],
    in_memory: &HashMap<PathBuf, Vec<u8>>,
    before: Targets,
) -> (Vec<Broken>, Vec<(String, ReadProse)>) {
    if matches!(tree, Tree::Nowhere) {
        return Default::default();
    }
    let scanned: BTreeMap<&str, &Arc<Prose>> = (results.iter())
        .filter_map(|(rel, fs)| Some((rel.as_str(), fs.prose.as_ref()?)))
        .collect();
    let mut named: HashMap<&str, Vec<&str>> = HashMap::new();
    for rel in scanned.keys() {
        (named
            .entry(rel.rsplit('/').next().unwrap_or(rel))
            .or_default())
        .push(rel);
    }
    let mut judge = Judge {
        model,
        tree,
        in_memory,
        scanned,
        named,
        before,
        read: BTreeMap::new(),
        folders: match tree {
            Tree::Version { known, .. } => folders_of(known),
            _ => HashMap::new(),
        },
        ignores: HashMap::new(),
        repository: Repository::default(),
    };
    // Links name the same places again and again.
    let mut told: HashMap<(&str, Option<&str>), Option<Why>> = HashMap::new();
    let mut out = Vec::new();
    for (rel, fs) in results {
        for lead in fs.prose.iter().flat_map(|p| &p.links) {
            crate::stop::here();
            #[cfg(test)]
            crate::growth::step();
            let why = (told.entry((&lead.to, lead.anchor.as_deref())))
                .or_insert_with(|| judge.why(&lead.to, lead.anchor.as_deref()));
            if let Some(why) = why {
                out.push(Broken {
                    file: rel.clone(),
                    why: judge.from(rel, lead, why),
                    lead: lead.clone(),
                });
            }
        }
    }
    let read = (judge.read.into_iter())
        .filter_map(|(rel, r)| Some((rel, r?)))
        .collect();
    (out, read)
}

/// Every folder of the files `known`, with the names in it.
fn folders_of(known: &HashSet<String>) -> HashMap<String, Option<Rc<Names>>> {
    let mut all: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for f in known {
        let mut path = f.as_str();
        while !path.is_empty() {
            let dir = parent(path);
            let name = path[dir.len()..].trim_start_matches('/').to_string();
            if !all.entry(dir).or_default().insert(name) {
                break;
            }
            path = dir;
        }
    }
    (all.into_iter())
        .map(|(dir, names)| (dir.to_string(), Some(Rc::new(Names::new(names, false)))))
        .collect()
}

/// The path of the folder that holds `path`; `""` for the project's own.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The ending of a file's name, in lower case: letters and digits after its last dot, a letter
/// among them (`v1.2` has none).
fn ending(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let (stem, end) = name.rsplit_once('.')?;
    let is = !stem.is_empty()
        && (1..=10).contains(&end.len())
        && end.chars().all(|c| c.is_ascii_alphanumeric())
        && end.contains(|c: char| c.is_ascii_alphabetic());
    is.then(|| end.to_ascii_lowercase())
}

impl Judge<'_> {
    fn path(&self, rel: &str) -> PathBuf {
        (rel.split('/').filter(|s| !s.is_empty())).fold(self.model.root.clone(), |p, c| p.join(c))
    }

    /// Why a link to `to`, at `anchor`, leads nowhere; `None` when it leads somewhere, or cannot
    /// be told to lead nowhere. What it is from is left open ([`Judge::from`]).
    fn why(&mut self, to: &str, anchor: Option<&str>) -> Option<Why> {
        let why = match self.look(to) {
            Look::Unsure => return None,
            Look::Capitals(path) => Why::Capitals {
                path,
                address: String::new(),
            },
            Look::Not if self.made(to) || to.split('/').any(|s| s.starts_with('.')) => return None,
            Look::Not => Why::NoFile { elsewhere: None },
            Look::There => {
                let anchor = anchor?;
                let prose = self.prose(to)?;
                if prose.one_word || prose.anchors.may_have(anchor) {
                    return None;
                }
                Why::NoAnchor {
                    near: prose.anchors.near(anchor).map(str::to_string),
                }
            }
        };
        let elsewhere =
            self.ignored(to) || self.other_checkout(to, matches!(why, Why::NoFile { .. }));
        (!elsewhere).then_some(why)
    }

    /// `why` as the link `lead` of the document `file` has it: with the address that would lead
    /// there.
    fn from(&self, file: &str, lead: &Lead, why: &Why) -> Why {
        let address = |to: &str| {
            let (to, base) = (self.path(to), self.path(parent(file)));
            let way = crate::resolver::relative_to(&to, &base).unwrap_or_default();
            let anchor = lead.written.trim_matches(['<', '>']).split_once('#');
            let anchor = anchor.map(|(_, a)| format!("#{a}")).unwrap_or_default();
            crate::refs::escape_url(&way) + &anchor
        };
        match why {
            Why::Capitals { path, .. } => Why::Capitals {
                path: path.clone(),
                address: address(path),
            },
            Why::NoFile { .. } => {
                let name = lead.to.rsplit('/').next().unwrap_or_default();
                // Of a name that many documents have (`README.md`) none is meant more than others.
                let all = self.named.get(name).filter(|all| all.len() <= 50);
                let mut there = (all.into_iter().flatten()).filter(|rel| {
                    #[cfg(test)]
                    crate::growth::step();
                    let has = |a| self.scanned[*rel].anchors.line(a).is_some();
                    lead.anchor.as_deref().is_none_or(has)
                });
                let one = there.next().filter(|_| there.next().is_none());
                Why::NoFile {
                    elsewhere: one.map(|rel| (rel.to_string(), address(rel))),
                }
            }
            why => why.clone(),
        }
    }

    /// The names in the folder `dir`; `None` where it is no folder or cannot be read.
    fn names(&mut self, dir: &str) -> Option<Rc<Names>> {
        if let Some(n) = self.folders.get(dir) {
            return n.clone();
        }
        let names = self.names_in(dir).map(Rc::new);
        self.folders.insert(dir.to_string(), names.clone());
        names
    }

    fn names_in(&self, dir: &str) -> Option<Names> {
        if matches!(self.tree, Tree::Version { .. }) {
            // All of them are known from the start.
            return None;
        }
        let path = self.path(dir);
        let mut names = BTreeSet::new();
        for e in crate::store::list_dir(&path).ok()? {
            names.insert(e.ok()?.file_name().to_string_lossy().into_owned());
        }
        let link = !dir.is_empty()
            && matches!(
                crate::store::stands(&path),
                Some(crate::store::Stands::Link)
            );
        Some(Names::new(names, link))
    }

    /// What stands at `to`, by the names its folders list: with the same capitals on every
    /// system, though Windows and macOS open a file by others.
    fn look(&mut self, to: &str) -> Look {
        let mut real = String::new();
        let (mut capitals, mut link) = (false, false);
        for name in to.split('/') {
            let Some(names) = self.names(&real) else {
                return Look::Unsure;
            };
            link |= names.link;
            // Nothing in it, or the mark of a repository of its own: a submodule, here or not,
            // where git is not asked.
            let unasked = !real.is_empty() && self.model.vcs.is_none();
            if unasked && (names.names.is_empty() || names.names.contains(".git")) {
                return Look::Unsure;
            }
            let found = match names.names.contains(name) {
                true => name,
                false => {
                    match names.small.get(&name.to_lowercase()) {
                        Some(n) => {
                            capitals = true;
                            n
                        }
                        // `é` is one character or two: the systems' files tell them apart
                        // each their own way.
                        None if link
                            || !name.is_ascii()
                                && names
                                    .names
                                    .iter()
                                    .any(|n| !n.is_ascii() && spelled_alike(n, name)) =>
                        {
                            return Look::Unsure;
                        }
                        None => return Look::Not,
                    }
                }
            };
            if !real.is_empty() {
                real.push('/');
            }
            real.push_str(found);
        }
        match capitals {
            true => Look::Capitals(real),
            false => Look::There,
        }
    }

    /// Whether a site or a tool makes the page `to` that is not there: one without an ending, or
    /// a page of HTML beside the text it is made from.
    fn made(&mut self, to: &str) -> bool {
        let Some(end) = ending(to) else {
            return true;
        };
        if !matches!(end.as_str(), "html" | "htm") {
            return false;
        }
        let name = to.rsplit('/').next().unwrap_or(to);
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let Some(names) = self.names(parent(to)) else {
            return true;
        };
        names.names.iter().any(|n| {
            let (s, e) = n.rsplit_once('.').unwrap_or((n, ""));
            let source = [
                "md", "markdown", "mdx", "rst", "adoc", "asciidoc", "txt", "ipynb", "",
            ];
            source.contains(&e.to_ascii_lowercase().as_str())
                && (s == stem || stem == "index" && s.eq_ignore_ascii_case("readme"))
        })
    }

    /// The anchors of the Markdown file `to`; `None` where they are not judged: another kind of
    /// file, one of a project of its own, one that cannot be read.
    fn prose(&mut self, to: &str) -> Option<Arc<Prose>> {
        if let Some(p) = self.scanned.get(to) {
            return Some((*p).clone());
        }
        if let Some(p) = self.read.get(to) {
            return p.as_ref().map(|(p, _)| p.clone());
        }
        let read = self.prose_read(to);
        let prose = read.as_ref().map(|(p, _)| p.clone());
        self.read.insert(to.to_string(), read);
        prose
    }

    fn prose_read(&mut self, to: &str) -> Option<ReadProse> {
        let ft = self.model.file_type_for(Path::new(to));
        if !ft.is_some_and(|f| f.is_markdown()) || self.nested_project(to) || self.ignored(to) {
            return None;
        }
        let path = self.path(to);
        let made = |text: &str| Arc::new(read(self.model, to, text, &[]));
        if let Tree::Version { over, extra, .. } = self.tree {
            let there = (extra.iter().find(|(f, _)| f == to)).map(|(_, t)| t.as_str());
            let text = match (over.get(to), there) {
                (Some(t), _) => t.as_deref()?.to_string(),
                (None, Some(t)) => t.to_string(),
                (None, None) => crate::store::read_utf8(&path).ok()??,
            };
            return Some((made(&text), None));
        }
        if let Some(bytes) = self.in_memory.get(&path) {
            return Some((made(std::str::from_utf8(bytes).ok()?), Some(None)));
        }
        if let Some(p) = self.before.remove(to) {
            return Some((p.scan.prose.clone()?, Some(p.stamp)));
        }
        let (text, stamp) = crate::store::read_stamped(&path).ok()?;
        Some((made(&text.ok()?), Some(stamp)))
    }

    /// Whether `to` is in a project of its own, below this one.
    fn nested_project(&mut self, to: &str) -> bool {
        let mut dir = parent(to);
        while !dir.is_empty() {
            let names = self.names(dir);
            let model = |n: &&str| names.as_ref().is_some_and(|all| all.names.contains(*n));
            if crate::model::MODEL_NAMES.iter().any(model) {
                return true;
            }
            dir = parent(dir);
        }
        false
    }

    /// Whether an ignore file leaves `to` out, or a folder it is in: what a build makes is here
    /// and not in another copy.
    fn ignored(&mut self, to: &str) -> bool {
        // The ignore files from the repository's folder down to the one that holds `to`, each
        // with where `to` stands for it.
        let here = &self.model.root;
        let root = match self.tree {
            Tree::Written { root, .. } => root,
            _ => here,
        };
        let top = crate::vcs::top(root);
        let mut dirs: Vec<(PathBuf, &Path)> = (root.ancestors().skip(1))
            .take_while(|d| top.as_ref().is_some_and(|t| d.starts_with(t)))
            .map(|d| (d.to_path_buf(), root.as_path()))
            .collect();
        dirs.reverse();
        let mut path = PathBuf::new();
        let mut names = to.split('/').peekable();
        while let Some(name) = names.next() {
            dirs.push((here.join(&path), here));
            path = path.join(name);
            // The rules of the nearest folder first.
            let all: Vec<_> = (dirs.iter().rev())
                .map(|(d, root)| (rules(&mut self.ignores, d), root.join(&path)))
                .collect();
            let said = |is_dir: bool| {
                (all.iter()
                    .flat_map(|(r, path)| r.iter().map(move |g| (g, path))))
                .map(|(g, path)| g.matched(path, is_dir))
                .find(|m| !m.is_none())
                .is_some_and(|m| m.is_ignore())
            };
            // Of what is not there nobody knows whether it is a folder.
            if said(true) || names.peek().is_none() && said(false) {
                return true;
            }
        }
        false
    }

    /// Whether `to` is in a repository of its own nested here (a submodule), which another
    /// checkout may lack; or, `gone`, left out of this one by a sparse checkout.
    fn other_checkout(&mut self, to: &str, gone: bool) -> bool {
        let model = self.model;
        let repository = || crate::vcs::open(model, &model.root).ok();
        let here = matches!(self.tree, Tree::Disk) && model.vcs.is_some();
        let nested = (self.repository.nested).get_or_insert_with(|| match self.tree {
            Tree::Version { nested, .. } | Tree::Written { nested, .. } => nested.clone(),
            _ if !here => Vec::new(),
            _ => (repository()
                .and_then(|v| v.nested("HEAD").ok())
                .into_iter()
                .flatten())
            .map(|(path, _)| path)
            .collect(),
        });
        let within = |dir: &String| {
            (to.strip_prefix(dir.as_str())).is_some_and(|t| t.is_empty() || t.starts_with('/'))
        };
        if nested.iter().any(within) {
            return true;
        }
        gone && here
            && (self.repository.committed)
                .get_or_insert_with(|| {
                    let files = repository().and_then(|v| v.files_at("HEAD").ok());
                    files.flatten().unwrap_or_default()
                })
                .contains(to)
            && *(self.repository.sparse).get_or_insert_with(|| {
                let reads = crate::vcs::Reads::new(model, &[]);
                (repository().and_then(|v| v.revision(&reads).ok())).is_some_and(|r| r.left_out > 0)
            })
    }
}

/// The rules of the ignore files in the folder `dir`, the ones that count first.
fn rules(
    all: &mut HashMap<PathBuf, Rc<Vec<ignore::gitignore::Gitignore>>>,
    dir: &Path,
) -> Rc<Vec<ignore::gitignore::Gitignore>> {
    if let Some(r) = all.get(dir) {
        return r.clone();
    }
    let read = |name: &str| {
        let text = crate::store::read_string(&dir.join(name)).ok()?;
        let mut b = ignore::gitignore::GitignoreBuilder::new(dir);
        for line in text.lines() {
            // A line that is no pattern is said by the scan.
            let _ = b.add_line(None, line);
        }
        b.build().ok()
    };
    let r: Vec<_> = [".tyrignore", ".gitignore"]
        .iter()
        .filter_map(|n| read(n))
        .collect();
    let r = Rc::new(r);
    all.insert(dir.to_path_buf(), r.clone());
    r
}

/// Whether two names may be one name written with other characters: `é`, and `e` with an accent
/// after it. Only what both have in ASCII is compared, up to a letter that has the accent.
fn spelled_alike(a: &str, b: &str) -> bool {
    let marked = |s: &str| s.contains(|c| ('\u{300}'..='\u{36f}').contains(&c));
    let count = |s: &str| {
        (s.chars())
            .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
            .count()
    };
    marked(a) != marked(b) && count(a) == count(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Access, Workspace};
    use crate::disk::DiskState;
    use std::time::{Duration, SystemTime};

    const MODEL: &str =
        "broken_links: warn\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n";

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn doc(n: usize, text: &str) -> String {
        format!(
            "# D{n}\n\n{text}\n\n<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" type=\"req\">\n\n### R\n\nT.\n\n</tyr-item>\n"
        )
    }

    fn told(ws: &Workspace) -> Vec<String> {
        (ws.project().broken_links.iter())
            .map(|b| format!("{}:{} {}", b.file, b.lead.line, b.lead.written))
            .collect()
    }

    /// <tyr-item id="e84b2f70-9c1d-4a65-b7e3-5f0a6d8c1b16" type="unittest">
    /// A running front end sees at its next look what makes a link lead nowhere or somewhere: a
    /// heading of a file without items that a document links to, that file or a picture gone and
    /// back. The files so read are known files and no others: without the key none is.
    /// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_running_front_end_sees_a_target_change() {
        let d = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(d.path()).unwrap();
        write(&root, "tyr-model.yaml", MODEL);
        write(
            &root,
            "docs/a.md",
            &doc(1, "[r](../README.md#use) ![p](p.png)"),
        );
        write(&root, "README.md", "# R\n\n## Use\n\n[x](gone.md)\n");
        write(&root, "other.md", "# O\n");
        write(&root, "docs/p.png", "");
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        assert_eq!(ws.project().known_files, ["README.md", "docs/a.md"]);
        assert_eq!(told(&ws), [""; 0]);
        let mut state = DiskState::walk(ws.snapshot());
        let mut later = 40;
        let mut look = |ws: &mut Workspace| {
            later -= 1;
            let now = state
                .look(&|_| false)
                .unwrap_or_else(|| DiskState::walk(ws.snapshot()));
            let changes = state.changes(&now);
            ws.refresh_files(&now, &changes).unwrap();
            state = DiskState::walk(ws.snapshot());
            crate::api::check::tests::assert_as_fresh(ws, "a look");
        };
        let old = SystemTime::now() - Duration::from_secs(100);
        let change = |rel: &str, text: Option<&str>, k: u64| match text {
            Some(t) => {
                write(&root, rel, t);
                let f = std::fs::File::options()
                    .write(true)
                    .open(root.join(rel))
                    .unwrap();
                f.set_modified(old + Duration::from_secs(k)).unwrap();
            }
            None => std::fs::remove_file(root.join(rel)).unwrap(),
        };
        change("README.md", Some("# R\n\n## Usage\n"), 1);
        look(&mut ws);
        assert_eq!(told(&ws), ["docs/a.md:3 ../README.md#use"]);
        change("README.md", Some("# R\n\n## Use\n"), 2);
        look(&mut ws);
        assert_eq!(told(&ws), [""; 0]);
        for (gone, text, link) in [
            ("docs/p.png", "", "docs/a.md:3 p.png"),
            (
                "README.md",
                "# R\n\n## Use\n",
                "docs/a.md:3 ../README.md#use",
            ),
        ] {
            change(gone, None, 3);
            look(&mut ws);
            assert_eq!(told(&ws), [link], "{gone}");
            change(gone, Some(text), 4);
            look(&mut ws);
            assert_eq!(told(&ws), [""; 0], "{gone}");
        }
        // Without the key: only files with tags, and nothing kept of links.
        change(
            "tyr-model.yaml",
            Some(&MODEL.replace("broken_links: warn\n", "")),
            5,
        );
        let ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        assert_eq!(ws.project().known_files, ["docs/a.md"]);
        assert!(ws.project().parses.values().all(|p| p.scan.prose.is_none()));
    }

    /// <tyr-item id="b19d5e3c-06fa-4872-a4c9-8d2e7f1b0c27" type="unittest">
    /// Looking where the links lead costs in proportion to their number and that of the
    /// documents, also when all lead nowhere and all name the same folder.
    /// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_are_judged_in_proportion() {
        let judged = |n: usize| {
            let root = Path::new("/nowhere");
            let model = Model::from_str(MODEL, root, &root.join("tyr-model.yaml")).unwrap();
            let found = crate::scan::Found::new(crate::scan::Keep::Nothing);
            for k in 0..n {
                let next = (k + 1) % n;
                let to = next + 1;
                let text = format!("[a](d{next}.md#d{to}) [b](d{next}.md#x{k}) [c](g{k}.md)");
                let rel = format!("d{k}.md");
                found.read_given(&model, &root.join(&rel), rel, &doc(k + 1, &text));
            }
            let results = found.results.into_inner().unwrap();
            let known: HashSet<String> = results.iter().map(|(f, _)| f.clone()).collect();
            move || {
                let over = HashMap::new();
                let tree = Tree::Version {
                    known: &known,
                    over: &over,
                    extra: &[],
                    nested: vec![],
                };
                let (broken, _) = find(&model, &tree, &results, &HashMap::new(), HashMap::new());
                assert_eq!(broken.len(), 2 * n);
            }
        };
        let g = crate::growth::growth(20, judged(20), judged(320));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
