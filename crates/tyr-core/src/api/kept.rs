//! The items of a project whose folder went while a front end showed it: held in memory until
//! they are back or the user lets them go, what the folder lacks of them once it is back, and
//! all of them as one Markdown file (ADR 0020). Nothing is written here.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use super::wire::{Kept, LetGo};
use crate::diagnostic::Code;
use crate::edit::{NewField, NewItem, NewLink, code_span, render_item};
use crate::model::{FileType, Model, TagStyle};
use crate::scan::{Item, Project, scan_text};
use crate::store::{created, exists};
use crate::{Gone, Result, bail, graph};

/// How long items removed on disk are remembered: a slow delete of the folder is seen halfway,
/// at each look (every 2 s) with fewer items.
pub const LEAVING: Duration = Duration::from_secs(30);

/// How long nothing must have come before a front end says what is not back: a clone or a
/// checkout writes its files one after another.
pub const QUIET: Duration = Duration::from_secs(4);

/// How many of the items that are not back are named.
const NAMED: usize = 5;

/// What a front end holds of one project. Only the project as last read, never its
/// [`super::Snapshot`], while the folder is gone, and only what is not there once it is back.
#[derive(Clone, Default)]
pub struct Held {
    /// The project as last read, while it is gone.
    gone: Option<Arc<Project>>,
    /// The versions of items held beside it, the newest first; once the project is back, those
    /// that are not in its folder.
    items: Vec<Item>,
    /// The items removed on disk a moment ago, each as it was last, and when the last one went.
    leaving: Vec<Item>,
    left: Option<Instant>,
    /// The places tyr could not read when it went: their file and line.
    unread: Vec<(String, usize)>,
    /// When the folder it was read in was made: another one stands there when that differs.
    folder: Option<SystemTime>,
    /// When it was found gone, in seconds since 1970.
    since: u64,
    /// When something last came back.
    came: Option<Instant>,
    /// Nothing has come for a while ([`QUIET`]): time to say what is not back.
    due: bool,
    shown: Option<Kept>,
}

/// The items of a project by id, and what they hold.
struct There<'a> {
    project: &'a Project,
    by_id: HashMap<&'a str, Vec<&'a Item>>,
    /// The hash of every item, for one without an id.
    hashes: OnceCell<HashSet<String>>,
}

impl<'a> There<'a> {
    fn of(project: &'a Project) -> There<'a> {
        let mut by_id: HashMap<&str, Vec<&Item>> = HashMap::new();
        for it in project.items.iter().filter(|it| !it.id.is_empty()) {
            by_id.entry(&it.id).or_default().push(it);
        }
        There {
            project,
            by_id,
            hashes: OnceCell::new(),
        }
    }

    /// Whether `it` is there as it is, in whichever file; one without an id may have got one.
    fn same(&self, it: &Item) -> bool {
        if it.id.is_empty() {
            let all = || self.project.items.iter().map(Item::hash).collect();
            return self.hashes.get_or_init(all).contains(&it.hash());
        }
        (self.by_id.get(it.id.as_str()))
            .is_some_and(|there| there.iter().any(|t| t.hash() == it.hash()))
    }

    /// Whether an item with its id is there; one without an id is only there as it is.
    fn id(&self, it: &Item) -> bool {
        self.by_id.contains_key(it.id.as_str())
    }
}

/// `items` without a second one of the same id and content.
fn each_once(items: &mut Vec<Item>) {
    let mut seen = HashSet::new();
    items.retain(|it| seen.insert((it.id.clone(), it.hash())));
}

impl Held {
    /// For a project just opened in `root`.
    pub fn new(root: &Path) -> Held {
        Held {
            folder: created(root),
            ..Default::default()
        }
    }

    /// The project was read again: `now`, after `was`; `outside`: what changed was changed by
    /// another program. At `at`, `secs` since 1970. Returns whether what [`Held::says`] differs.
    ///
    /// A folder that was made anew between two looks went too, though nobody saw it gone. One
    /// that stayed is edited, also by a checkout of another branch: nothing is held then.
    pub fn read(
        &mut self,
        was: &Arc<Project>,
        now: &Arc<Project>,
        outside: bool,
        (at, secs): (Instant, u64),
    ) -> bool {
        // A write refused while the project is gone read nothing.
        if Arc::ptr_eq(was, now) {
            return false;
        }
        if self.gone.is_some() {
            return self.back(now, at);
        }
        let folder = created(&now.model.root);
        if folder.is_some() && self.folder.is_some() && folder != self.folder {
            self.went(was, None, (at, secs));
            return self.back(now, at);
        }
        self.folder = folder.or(self.folder);
        self.forget_left(at);
        // Seen halfway, a file moved is a removal first.
        if !self.leaving.is_empty() {
            let there = There::of(now);
            self.leaving.retain(|it| !there.id(it));
        }
        // A write reads what others changed too: what it removed itself leaves its file.
        if outside || now.items.len() < was.items.len() {
            let there = There::of(now);
            let gone = (was.items.iter())
                .filter(|it| !there.id(it) && !there.same(it))
                .filter(|it| outside || !exists(&it.path));
            let had = self.leaving.len();
            self.leaving.extend(gone.cloned());
            if self.leaving.len() > had {
                self.left = Some(at);
            }
        }
        self.shrink(now, at)
    }

    /// The folder of the project as it is before a look, for [`Held::stands`].
    pub fn folder(root: &Path) -> Option<SystemTime> {
        created(root)
    }

    /// A look found every file as it was, in `folder`: another one there has the same items.
    pub fn stands(&mut self, folder: Option<SystemTime>) {
        if self.gone.is_none() {
            self.folder = folder.or(self.folder);
        }
    }

    /// The project can't be read, since it is gone: `last` is what was read last. A folder that
    /// lacks only the model is no loss as long as a file with items is there. Returns whether
    /// what [`Held::says`] differs.
    pub fn went(
        &mut self,
        last: &Arc<Project>,
        gone: Option<Gone>,
        (at, secs): (Instant, u64),
    ) -> bool {
        if self.gone.is_some() {
            return false;
        }
        let mut files: Vec<&Path> = last.items.iter().map(|it| it.path.as_path()).collect();
        files.dedup();
        if gone == Some(Gone::Model) && files.iter().any(|f| exists(f)) {
            return false;
        }
        self.forget_left(at);
        let there = There::of(last);
        let mut items = std::mem::take(&mut self.leaving);
        items.retain(|it| !there.id(it));
        items.append(&mut self.items);
        items.retain(|it| !there.same(it));
        each_once(&mut items);
        self.items = items;
        self.left = None;
        self.unread = (last.diagnostics.iter())
            .filter(|d| d.code == Code::MalformedTag || d.code.hides_items())
            .map(|d| (d.file.clone(), d.line))
            .collect();
        self.since = secs;
        self.gone = Some(last.clone());
        let n = last.items.len() + self.items.len();
        self.show((n > 0).then(|| Kept {
            items: n,
            since: secs,
            ..Default::default()
        }))
    }

    /// The project is there again and was read: `now`. What is not in it is held on, the rest
    /// let go. Returns whether what [`Held::says`] differs.
    pub fn back(&mut self, now: &Project, at: Instant) -> bool {
        let Some(last) = self.gone.take() else {
            return false;
        };
        self.folder = created(&now.model.root).or(self.folder);
        let there = There::of(now);
        let mut items: Vec<Item> = (last.items.iter())
            .filter(|it| !there.same(it))
            .cloned()
            .collect();
        items.append(&mut self.items);
        items.retain(|it| !there.same(it));
        each_once(&mut items);
        self.items = items;
        (self.came, self.due) = (Some(at), false);
        self.compare(now, &there)
    }

    /// Later on, only what comes back counts: an item that was there when the folder came back
    /// and differs now was edited.
    fn shrink(&mut self, now: &Project, at: Instant) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let there = There::of(now);
        self.items.retain(|it| !there.same(it));
        let news = self.compare(now, &there);
        if news && !self.due {
            self.came = Some(at);
        }
        news
    }

    /// Say what `now` lacks or has otherwise of the items held.
    fn compare(&mut self, now: &Project, there: &There) -> bool {
        let mut seen = HashSet::new();
        let mut ones: Vec<&Item> = (self.items.iter())
            .filter(|it| it.id.is_empty() || seen.insert(it.id.as_str()))
            .collect();
        // The missing ones are named first, as they are counted first.
        ones.sort_by_key(|it| there.id(it));
        let changed = ones.iter().filter(|it| there.id(it)).count();
        let name = |it: &&Item| {
            graph::key_in(&now.model, it).unwrap_or_else(|| match it.short_id() {
                "" => it.title.clone(),
                id => id.to_string(),
            })
        };
        let kept = (!ones.is_empty()).then(|| Kept {
            items: self.items.len(),
            since: self.since,
            lacks: lacks(
                ones.len() - changed,
                changed,
                &ones.iter().take(NAMED).map(name).collect::<Vec<_>>(),
            ),
        });
        self.show(kept)
    }

    fn show(&mut self, kept: Option<Kept>) -> bool {
        let news = self.shown != kept;
        self.shown = kept;
        news
    }

    fn forget_left(&mut self, at: Instant) {
        if self.left.is_some_and(|t| at.duration_since(t) > LEAVING) {
            (self.left, self.leaving) = (None, Vec::new());
        }
    }

    /// A look, whether or not it found anything: whether [`Held::says`] has something to say
    /// from now on.
    pub fn look(&mut self, at: Instant) -> bool {
        self.forget_left(at);
        let quiet = self.came.is_some_and(|t| at.duration_since(t) >= QUIET);
        let due = quiet && !self.due && self.gone.is_none() && self.shown.is_some();
        self.due |= due;
        due
    }

    /// What there is to save: while the project is gone all of it, else, once nothing more
    /// comes, what is not back.
    pub fn says(&self) -> Option<&Kept> {
        (self.shown.as_ref()).filter(|_| self.gone.is_some() || self.due)
    }

    /// What is not back so far, for a front end that says it once and holds nothing on.
    pub fn so_far(&self) -> Option<&Kept> {
        self.shown.as_ref().filter(|_| self.gone.is_none())
    }

    /// The user lets go of what is not back, `seen` as it was said. Refused where something else
    /// is held by now, and while the project is gone.
    pub fn let_go(&mut self, seen: &LetGo) -> Result<()> {
        if let Some(k) = &self.shown {
            let now = LetGo {
                since: k.since,
                items: k.items,
            };
            if self.gone.is_some() || now != *seen {
                bail!(Conflict, "tyr keeps other items by now: nothing was let go");
            }
        }
        self.forget();
        Ok(())
    }

    fn forget(&mut self) {
        self.items = Vec::new();
        (self.shown, self.came, self.due) = (None, None, false);
    }

    /// What is not back is forgotten once nothing has come for [`LEAVING`].
    pub fn let_go_later(&mut self, at: Instant) {
        self.forget_left(at);
        if self.gone.is_none() && self.came.is_some_and(|t| at.duration_since(t) > LEAVING) {
            self.forget();
        }
    }

    /// The items held as one Markdown file, for the project `project`, whose model is `model`;
    /// `None` where [`Held::says`] nothing.
    pub fn file(&self, model: &Model, project: &str) -> Option<String> {
        self.says()?;
        let last = self.gone.as_ref().map_or(&[][..], |p| &p.items);
        Some(write(
            last.iter().chain(&self.items),
            // Once it is back, of the files whose items are missing.
            &(self.unread.iter())
                .filter(|(f, _)| self.gone.is_some() || self.items.iter().any(|it| it.file == *f))
                .cloned()
                .collect::<Vec<_>>(),
            model,
            project,
        ))
    }

    /// How many items are held by themselves (a test counts them).
    pub fn held(&self) -> usize {
        self.items.len() + self.leaving.len()
    }
}

/// The name the file is read under: only its ending counts.
const FILE: &str = "tyr-kept.md";

/// `items` as one Markdown file, each whole under the file it stood in, as tyr reads it back:
/// each is read again, and one that would be read otherwise is written as text, as is a second
/// version of an item.
fn write<'a>(
    items: impl Iterator<Item = &'a Item>,
    unread: &[(String, usize)],
    model: &Model,
    project: &str,
) -> String {
    let mut ids = HashSet::new();
    let mut all: Vec<(&Item, bool)> = items
        .map(|it| (it, it.id.is_empty() || ids.insert(it.id.as_str())))
        .collect();
    all.sort_by(|(a, _), (b, _)| a.file.cmp(&b.file));
    let reads = model.file_type_for(Path::new(FILE)).is_some();
    let model = &*with_markdown(model);
    let how = match reads {
        true => {
            "Put this file into the project, and tyr reads them there again; `tyr check` names \
                 those that are there already."
        }
        false => {
            "The project's model has no file type for `.md`: give this file the ending of its \
                  Markdown files, or copy the items out of it."
        }
    };
    // A name is no tag, whatever it holds.
    let name = |s: &str| code_span(&s.replace(['<', '\n', '\r'], "_"));
    let mut out = format!(
        "Items only: the text between them, the fields of documents, the model, code and \
         pictures are not in here.\n\n\
         {} of {} as tyr last read them before the folder went, each under the file it stood \
         in. {how}\n",
        counted(all.len(), "item"),
        name(project),
    );
    let lost: Vec<String> = (unread.iter())
        .map(|(f, line)| name(&format!("{f}:{line}")))
        .collect();
    if !lost.is_empty() {
        out += &format!(
            "\nWhat tyr could not read is not in here either: {}.\n",
            lost.join(", ")
        );
    }
    let mut file = None;
    for (it, first) in all {
        if file != Some(it.file.as_str()) {
            file = Some(&it.file);
            out += &format!("\n## {}\n", name(&it.file));
        }
        out.push('\n');
        let called = graph::key_in(model, it).unwrap_or_else(|| it.short_id().to_string());
        match (first, as_read(model, it)) {
            (true, Ok(text)) => out += &text,
            (first, Ok(text) | Err(text)) => {
                let why = match first {
                    true => "can't be written here so that tyr reads it as it was: its text",
                    false => "stands here already: another version of it",
                };
                let fence = "`".repeat(3.max(longest(&text) + 1));
                out += &format!("{} {why}:\n\n{fence}text\n{text}{fence}\n", name(&called));
            }
        }
    }
    out
}

/// "1 item", "3 items".
fn counted(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

/// The longest run of backticks in `text`.
fn longest(text: &str) -> usize {
    (text.split(|c| c != '`').map(str::len).max()).unwrap_or(0)
}

/// `model`, with Markdown for `.md` files where it has nothing for them.
fn with_markdown(model: &Model) -> Cow<'_, Model> {
    if model.file_type_for(Path::new(FILE)).is_some() {
        return Cow::Borrowed(model);
    }
    let mut model = model.clone();
    if let Some(format) = crate::formats::Registry::builtin().get("markdown") {
        model.files.push(FileType {
            name: "markdown".into(),
            format,
            extensions: vec![".md".into()],
            tags: TagStyle::Fenced,
            comment: None,
            title: None,
            line_width: None,
            write_results: None,
            anchors: Default::default(),
        });
    }
    Cow::Owned(model)
}

/// The item `it` as text of a Markdown file from which tyr reads the same item again; else, as
/// an error, the text all the same.
fn as_read(model: &Model, it: &Item) -> Result<String, String> {
    let Some(ft) = model.file_type_for(Path::new(FILE)) else {
        unreachable!("`with_markdown` gives one");
    };
    let new = as_new(it);
    let mut plain = String::new();
    for tags in [ft.tags, TagStyle::Fenced, TagStyle::Hidden] {
        let ft = FileType { tags, ..ft.clone() };
        plain = render_item(&ft, &new);
        if reads_as(model, &plain, it) {
            return Ok(plain);
        }
    }
    Err(plain)
}

/// Whether `text` holds the item `it` and nothing else, as it is.
fn reads_as(model: &Model, text: &str, it: &Item) -> bool {
    let Some(read) = scan_text(model, Path::new(FILE), FILE, text) else {
        return false;
    };
    match read.items.as_slice() {
        [r] => r.terminated && raw_id(r) == raw_id(it) && r.hash() == it.hash(),
        _ => false,
    }
}

fn raw_id(it: &Item) -> &str {
    it.raw_id.as_deref().unwrap_or_default()
}

/// `it` as an item to write.
fn as_new(it: &Item) -> NewItem<'_> {
    let fields = |node: bool| it.raw_fields.iter().filter(move |f| f.node == node);
    let obsolete = it.obsolete.then(|| ("obsolete".into(), "true".into()));
    NewItem {
        id: raw_id(it).to_string(),
        item_type: &it.item_type,
        body: it.data.clone(),
        attr_fields: (obsolete.into_iter())
            .chain(fields(false).map(|f| (f.name.clone(), f.value.clone())))
            .collect(),
        node_fields: fields(true)
            .map(|f| NewField {
                name: f.name.clone(),
                value: f.value.clone(),
                unknown: f.unknown.clone(),
            })
            .collect(),
        links: (it.links.iter())
            .map(|l| NewLink {
                link_type: l.link_type.clone(),
                target: l.target.clone(),
                project: l.project.clone(),
                reviewed: l.reviewed.clone(),
                text: l.text.clone(),
                unknown: l.unknown.clone(),
            })
            .collect(),
    }
}

/// What a project that is back lacks, `missing` items and `changed` ones, the first of them by
/// name: "without 1 item and with 2 changed: S-9, S-22, S-23".
fn lacks(missing: usize, changed: usize, names: &[String]) -> String {
    let without = (missing > 0).then(|| format!("without {}", counted(missing, "item")));
    let with = (changed > 0).then(|| match missing {
        0 => format!("with {} changed", counted(changed, "item")),
        _ => format!("with {changed} changed"),
    });
    let parts: Vec<String> = without.into_iter().chain(with).collect();
    let more = match (missing + changed).saturating_sub(names.len()) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!("{}: {}{more}", parts.join(" and "), names.join(", "))
}

impl Kept {
    /// What follows it: that tyr has them as they were `before` a time.
    pub fn text(&self, before: &str) -> String {
        format!(
            "tyr still has them as they were before {before}, in memory only: the items, not the \
             text between them, code or pictures."
        )
    }

    /// The items there are to save, all while the project is gone, and what they are not.
    pub fn held(&self) -> String {
        format!(
            "tyr still has {}, in memory only: unless they are elsewhere too, save them before it \
             stops. The text between them, code and pictures are not among them.",
            match self.items {
                1 => "its 1 item".to_string(),
                n => format!("its {n} items"),
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Access, Workspace};

    const MODEL: &str = concat!(
        "name: Fans\nid: demo/fans\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n      - {name: note, type: text}\n",
        "links:\n  - {name: refines, from: [req], to: [req], review: true}\n",
    );

    fn id(n: u32) -> String {
        format!("{n:08x}-1111-4111-8111-111111111111")
    }

    fn item(n: u32, text: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\n### Fan {n}\n\n{text}\n\n</tyr-item>\n\n",
            id(n)
        )
    }

    fn write(root: &Path, files: &[(&str, String)]) {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join("tyr-model.yaml"), MODEL).unwrap();
        for (f, text) in files {
            std::fs::write(root.join(f), text).unwrap();
        }
    }

    fn read(root: &Path) -> Arc<Project> {
        let ws = Workspace::open(root, Access::ReadOnly).unwrap();
        ws.snapshot().project.clone()
    }

    fn scratch() -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap().join("fans");
        (d, root)
    }

    /// What is not back, in words, whether or not it is said yet.
    fn said_of(h: &Held) -> String {
        h.so_far().map_or(String::new(), |k| k.lacks.clone())
    }

    /// Of each item held to save: its id and what it holds.
    fn of<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<(String, String)> {
        let mut all: Vec<_> = (items.into_iter())
            .map(|it| (raw_id(it).to_string(), it.hash()))
            .collect();
        all.sort();
        all
    }

    /// <tyr-item id="1b4a0818-f4b3-41ae-b32f-c6ddc48ec0d0" type="unittest">
    /// Of many items that are not back the first are named and the others counted.
    /// <tyr-link type="verifies" target="c28edb65-aa9c-4dfa-bd23-976024bab083"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_items_are_counted() {
        let names = ["S-1", "S-2", "S-3", "S-4", "S-5"].map(String::from);
        assert_eq!(
            super::lacks(1, 7, &names),
            "without 1 item and with 7 changed: S-1, S-2, S-3, S-4, S-5 and 3 more"
        );
    }

    /// <tyr-item id="ecca3ef5-a369-42e6-ac55-5b8c3244cb19" type="unittest">
    /// The file of the items held reads back in a project of the same model as the same items, one
    /// by one: ids, fields, links with their review marks, attributes tyr does not know and texts;
    /// of every example, from Markdown and from source comments, and of a file with line ends of
    /// Windows, code fences, tables, other scripts, tags in code, and a field of several lines. An
    /// item that Markdown can't hold as it is, and a second version of an item, stand there as text.
    /// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_file_reads_back_as_the_items() {
        let now = (Instant::now(), 7);
        let back = |held: &Held, model: &Path, project: &Project| {
            let file = held.file(&project.model, "demo/x").unwrap();
            let (_d, root) = scratch();
            std::fs::create_dir(&root).unwrap();
            std::fs::copy(model, root.join("tyr-model.yaml")).unwrap();
            // What the model names beside it.
            let templates = model.parent().unwrap().join("templates");
            if templates.is_dir() {
                std::fs::create_dir(root.join("templates")).unwrap();
                for e in std::fs::read_dir(templates).unwrap() {
                    let e = e.unwrap();
                    std::fs::copy(e.path(), root.join("templates").join(e.file_name())).unwrap();
                }
            }
            std::fs::write(root.join("tyr-kept.md"), &file).unwrap();
            (read(&root), file)
        };
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut total = 0;
        for example in [
            "brake",
            "brake-customer-reqs",
            "markdown",
            "tractor",
            "wiper-platform",
        ] {
            let project = read(&top.join("examples").join(example));
            let mut held = Held::default();
            assert!(held.went(&project, Some(Gone::Folder), now));
            let (again, file) = back(&held, &project.model.model_path, &project);
            assert_eq!(of(&again.items), of(&project.items), "{example}: {file}");
            total += project.items.len();
        }
        assert!(total > 90, "{total}");

        let (_d, root) = scratch();
        let link = format!(
            "<tyr-link type=\"refines\" target=\"{}\" reviewed=\"v2:sha256:0123456789abcdef\" x-by=\"a&quot;b\"/>",
            id(1)
        );
        let hard = [
            item(1, "It turns.").replace('\n', "\r\n"),
            item(2, "```c\nint a; // <tyr-item id=\"x\">\n```\n\n````md\n```\nin\n```\n````"),
            item(3, "| a | b |\n|---|:-:|\n| `x\\|y` | zu groß, 風扇 |\n\n- one\n  - two\n\n      code"),
            item(4, "See <tyr-ref target=\"R-1\" show=\"key\">R-1</tyr-ref> & `a`.")
                .replace("</tyr-item>", &format!("<tyr-field name=\"note\" x-c=\"1\">One\nTwo ``` three\n</tyr-field>\n{link}\n</tyr-item>")),
            item(5, "Old.").replace("key=", "obsolete=\"true\" owner=\"A &amp; B\" key="),
            "<tyr-item type=\"req\">\n\nWithout an id.\n\n</tyr-item>\n".to_string(),
        ]
        .concat();
        let code = format!(
            "/// <tyr-item id=\"{}\" type=\"req\">\n/// A comment\n///   * indented\n///\n/// | a |\n/// |---|\n/// </tyr-item>\nfn a() {{}}\n\n\
             // <tyr-item id=\"{}\" type=\"req\">\n// Never closed:\n// ```\n// </tyr-item>\nfn b() {{}}\n",
            id(6),
            id(7)
        );
        write(
            &root,
            &[
                ("a.md", hard),
                ("lib.rs", code),
                ("z.md", item(1, "Another.")),
            ],
        );
        let project = read(&root);
        assert_eq!(project.items.len(), 9, "{:?}", project.diagnostics);
        let mut held = Held::default();
        held.went(&project, Some(Gone::Folder), now);
        let (again, file) = back(&held, &project.model.model_path, &project);
        // The comment that opens a fence, and the second R-1.
        let as_text = |it: &&Item| it.id != id(7) && it.file != "z.md";
        assert_eq!(
            of(&again.items),
            of(project.items.iter().filter(as_text)),
            "{file}"
        );
        assert!(
            file.contains("Never closed:") && file.contains("Another."),
            "{file}"
        );
        assert!(
            file.starts_with("Items only: the text between them, "),
            "{file}"
        );
        assert!(file.contains("9 items of `demo/x`"), "{file}");
        // What was not read is named, and a model without `.md` gets whole items all the same.
        std::fs::write(
            root.join("latin.md"),
            b"<tyr-item id=\"x\" type=\"req\">\xe9</tyr-item>",
        )
        .unwrap();
        std::fs::write(
            root.join("bad.md"),
            "<tyr-item type=\"req\">\n\nA.\n\n<tyr-link type=\"refines\"/>\n</tyr-item>\n",
        )
        .unwrap();
        let mut held = Held::default();
        held.went(&read(&root), Some(Gone::Folder), now);
        let unread = held.file(&project.model, "x").unwrap();
        assert!(
            unread.contains("not in here either: `bad.md:5`, `latin.md:1`, `lib.rs:10`."),
            "{unread}"
        );
        let own = MODEL.to_string() + "files:\n  - {name: markdown, extensions: [.markdown]}\n";
        std::fs::write(root.join("tyr-model.yaml"), own).unwrap();
        let other = read(&root);
        assert!(!other.items.is_empty());
        let mut held = Held::default();
        held.went(&other, Some(Gone::Folder), now);
        let whole = held.file(&other.model, "x").unwrap();
        assert!(
            whole.contains("no file type for `.md`") && whole.contains(&id(6)),
            "{whole}"
        );
        for f in ["a.md", "lib.rs", "z.md"] {
            assert!(file.contains(&format!("\n## `{f}`\n")), "{file}");
        }
    }

    /// <tyr-item id="65285155-63ef-4051-beb0-426e46a8cc7b" type="unittest">
    /// What is held is the richest state before the folder went: items a slow delete had taken
    /// already are in it, not those the user deleted in tyr or an hour before. A folder that goes
    /// again, half back, takes nothing from it. What comes back in parts is let go part by part.
    /// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_poorer_state_replaces_nothing() {
        let start = Instant::now();
        let at = |s: u64| (start + Duration::from_secs(s), s);
        let (_d, root) = scratch();
        let file = |n: u32| item(n, "It turns.");
        write(
            &root,
            &[
                ("a.md", file(1)),
                ("b.md", file(2)),
                ("c.md", file(3)),
                ("d.md", file(4)),
                ("e.md", file(5)),
            ],
        );
        let mut held = Held::new(&root);
        let mut last = read(&root);
        let step = |held: &mut Held, last: &mut Arc<Project>, outside, s| {
            let now = read(&root);
            held.read(last, &now, outside, at(s));
            *last = now;
        };
        let rm = |f: &str| std::fs::remove_file(root.join(f)).unwrap();
        // Long ago, and by the user.
        rm("e.md");
        step(&mut held, &mut last, true, 1);
        std::fs::write(root.join("d.md"), "").unwrap();
        step(&mut held, &mut last, false, 100);
        // Found by a write of the user's.
        rm("a.md");
        step(&mut held, &mut last, false, 110);
        rm("b.md");
        step(&mut held, &mut last, true, 130);
        assert!(held.says().is_none());
        std::fs::remove_dir_all(&root).unwrap();
        assert!(held.went(&last, Some(Gone::Folder), at(150)));
        assert!(!held.went(&last, Some(Gone::Folder), at(152)));
        assert_eq!(held.says().unwrap().items, 3);
        assert_eq!(held.says().unwrap().since, 150);
        let named = |held: &Held, last: &Project| {
            let file = held.file(&last.model, "fans").unwrap();
            [1, 2, 3, 4, 5].map(|n| file.contains(&id(n)))
        };
        assert_eq!(named(&held, &last), [true, true, true, false, false]);

        // Another version of the third, and nothing else, is all that comes before it goes again.
        write(&root, &[("c.md", item(3, "It stands."))]);
        step(&mut held, &mut last, true, 160);
        assert_eq!(
            said_of(&held),
            "without 2 items and with 1 changed: R-1, R-2, R-3"
        );
        assert!(!held.look(at(163).0) && held.says().is_none());
        std::fs::remove_dir_all(&root).unwrap();
        assert!(held.went(&last, Some(Gone::Folder), at(170)));
        assert_eq!(held.says().unwrap().items, 4);
        let text = held.file(&last.model, "fans").unwrap();
        assert!(
            text.contains("It stands.") && text.contains("another version of it"),
            "{text}"
        );
        assert_eq!(named(&held, &last), [true, true, true, false, false]);

        // A front end that holds nothing on for long does so while it is gone.
        held.let_go_later(at(400).0);
        assert_eq!(held.says().unwrap().items, 4);
        write(&root, &[("a.md", file(1))]);
        step(&mut held, &mut last, true, 180);
        assert_eq!(said_of(&held), "without 2 items: R-3, R-2");
        write(&root, &[("b.md", file(2))]);
        step(&mut held, &mut last, true, 183);
        assert_eq!(said_of(&held), "without 1 item: R-3");
        // Each time something comes, it is waited for more.
        assert!(!held.look(at(186).0));
        assert!(held.look(at(187).0) && !held.look(at(189).0));
        assert_eq!(held.says().unwrap().items, 2);
        // Edited since: no loss.
        write(&root, &[("a.md", item(1, "Edited."))]);
        step(&mut held, &mut last, true, 200);
        assert_eq!(said_of(&held), "without 1 item: R-3");
        write(&root, &[("c.md", file(3))]);
        step(&mut held, &mut last, true, 210);
        assert_eq!(said_of(&held), "with 1 item changed: R-3");
        write(&root, &[("c.md", item(3, "It stands."))]);
        step(&mut held, &mut last, true, 220);
        // Neither version can be told from the other: both were lost, one is there again.
        assert_eq!(held.held(), 0);
        assert!(held.says().is_none());
    }

    /// <tyr-item id="d719929e-4e06-4032-a374-4e94fe376926" type="unittest">
    /// An item in another file is there; one with another key, text, field, link or review mark is
    /// told as changed, not as missing; with everything back as it was nothing is told.
    /// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_differs_is_told_and_no_more() {
        let now = (Instant::now(), 7);
        let link = |mark: &str| {
            let link = format!(
                "<tyr-link type=\"refines\" target=\"{}\" reviewed=\"{mark}\"/>\n</tyr-item>",
                id(1)
            );
            item(2, "It turns.").replace("</tyr-item>", &link)
        };
        let (a, b) = (item(1, "It turns."), link("v2:sha256:0123456789abcdef"));
        for (files, said) in [
            (vec![("a.md", a.clone() + &b)], ""),
            (
                vec![("b.md", b.clone()), ("c.md", format!("# Moved\n\n{a}"))],
                "",
            ),
            (
                vec![("a.md", a.replace("R-1", "R-9") + &b)],
                "with 1 item changed: R-1",
            ),
            (
                vec![("a.md", a.replace("turns", "stands") + &b)],
                "with 1 item changed: R-1",
            ),
            (
                vec![("a.md", a.replace("key=", "note=\"n\" key=") + &b)],
                "with 1 item changed: R-1",
            ),
            (
                vec![("a.md", a.clone() + &link("v2:sha256:fedcba9876543210"))],
                "with 1 item changed: R-2",
            ),
            (
                vec![("a.md", a.clone() + &item(2, "It turns."))],
                "with 1 item changed: R-2",
            ),
            (
                vec![("a.md", a.clone() + &b.replace(&id(2), &id(8)))],
                "without 1 item: R-2",
            ),
            (vec![("a.md", a.clone())], "without 1 item: R-2"),
            (
                vec![("a.md", b.replace("It turns.", ""))],
                "without 1 item and with 1 changed: R-1, R-2",
            ),
            (vec![], "without 2 items: R-1, R-2"),
        ] {
            let (_d, root) = scratch();
            write(&root, &[("a.md", a.clone() + &b)]);
            let was = read(&root);
            let mut held = Held::new(&root);
            std::fs::remove_dir_all(&root).unwrap();
            held.went(&was, Some(Gone::Folder), now);
            write(&root, &files);
            let is = read(&root);
            held.read(&was, &is, true, now);
            assert_eq!(said_of(&held), said);
            assert_eq!(held.held() == 0, said.is_empty());
            // What goes or changes later on is edited: it adds nothing.
            let told = |held: &Held| held.so_far().map_or(0, |k| k.items);
            let before = told(&held);
            write(&root, &[("a.md", String::new()), ("c.md", String::new())]);
            held.read(&is, &read(&root), true, now);
            assert_eq!(told(&held), before, "{said}");
        }
    }

    /// <tyr-item id="9ce9c414-2df2-460c-92b4-4d71ed23fed0" type="unittest">
    /// In a folder that stays nothing is held, whatever another branch has there, nor while only the
    /// model file is missing; with every file of items missing too it is held. A folder made
    /// anew between two looks is told as one that went, where the file system says when it was made,
    /// but not one with the same files.
    /// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_folder_that_stays_is_edited() {
        let now = (Instant::now(), 7);
        let (_d, root) = scratch();
        write(
            &root,
            &[("a.md", item(1, "It turns.") + &item(2, "It turns."))],
        );
        let mut held = Held::new(&root);
        let was = read(&root);
        std::fs::remove_file(root.join("tyr-model.yaml")).unwrap();
        assert!(!held.went(&was, Some(Gone::Model), now));
        write(&root, &[("a.md", item(1, "It stands."))]);
        let is = read(&root);
        assert!(!held.read(&was, &is, true, now));
        assert!(held.so_far().is_none() && !held.look(now.0 + QUIET));
        assert_eq!(held.held(), 1, "for a moment");
        held.look(now.0 + LEAVING + QUIET);
        assert_eq!(held.held(), 0);

        std::fs::remove_file(root.join("tyr-model.yaml")).unwrap();
        std::fs::remove_file(root.join("a.md")).unwrap();
        assert!(held.went(&is, Some(Gone::Model), now));
        write(&root, &[]);
        let empty = read(&root);
        assert!(held.read(&is, &empty, true, now));
        assert_eq!(said_of(&held), "without 1 item: R-1");
        let seen = |items| LetGo { since: 7, items };
        assert!(held.let_go(&seen(2)).is_err());
        assert!(held.let_go(&seen(1)).is_ok() && held.let_go(&seen(1)).is_ok());
        assert!(held.so_far().is_none() && held.held() == 0);

        write(&root, &[("a.md", item(3, "It turns."))]);
        let was = read(&root);
        held.read(&empty, &was, true, now);
        let other = root.with_file_name("other");
        write(&other, &[("a.md", item(4, "It turns."))]);
        let told = created(&other) != created(&root);
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::rename(&other, &root).unwrap();
        held.read(&was, &read(&root), true, now);
        assert_eq!(
            said_of(&held),
            if told { "without 1 item: R-3" } else { "" }
        );

        // One with the same files, whose times are the same too: a look finds nothing to read.
        let is = read(&root);
        let mut held = Held::new(&root);
        let copy = root.with_file_name("copy");
        write(&copy, &[("a.md", item(4, "It turns."))]);
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::rename(&copy, &root).unwrap();
        held.stands(Held::folder(&root));
        write(&root, &[("a.md", item(4, "It stands."))]);
        held.read(&is, &read(&root), true, now);
        assert!(held.so_far().is_none());
    }

    /// <tyr-item id="2702c2d0-980a-454c-a4be-7afd851f1508" type="unittest">
    /// After ten times a folder went and came back, by turns as one of two branches, only the items
    /// that differ are held, once each, and no project of before.
    /// <tyr-link type="verifies" target="676f0548-8910-41a6-a576-40d8eddfee89"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ten_times_gone_holds_no_more_than_once() {
        let now = (Instant::now(), 7);
        let (_d, root) = scratch();
        let same: String = (10..60).map(|n| item(n, "It turns.")).collect();
        let branch = |k: usize| same.clone() + &item(1, ["It turns.", "It stands."][k % 2]);
        write(&root, &[("a.md", branch(0))]);
        let mut held = Held::new(&root);
        let mut last = read(&root);
        let mut before = Vec::new();
        for k in 1..=10 {
            std::fs::remove_dir_all(&root).unwrap();
            assert!(held.went(&last, Some(Gone::Folder), now));
            assert_eq!(held.held(), if k == 1 { 0 } else { 1 });
            write(&root, &[("a.md", branch(k))]);
            before.push(Arc::downgrade(&last));
            let is = read(&root);
            held.read(&last, &is, true, now);
            last = is;
            assert_eq!(held.held(), 1);
            assert!(before.iter().all(|p| p.upgrade().is_none()));
        }
        assert_eq!(said_of(&held), "with 1 item changed: R-1");
    }
}
