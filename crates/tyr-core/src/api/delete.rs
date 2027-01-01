//! `tyr delete`: remove items that nothing refers to, such as samples or drafts that were
//! never released, and that of a test which goes. In a source file only the item's own comment
//! lines go, never code; the answer names the test that is left without an item, and for every
//! item how many others still link so to what it linked to.
//!
//! A released item is retired with `obsolete` instead, so that its key is not handed out
//! again and its history stays readable: one in a document that a tag holds ([`released`]) is
//! refused without `force`. `delete` refuses an item that any item of a loaded
//! project links to, unless that item is deleted in the same call, and says which, since
//! those links would then lead nowhere. It refuses as well an item that a reference, a
//! list or a table of the project names, saying where, unless `force`: those then dangle,
//! and the answer's findings say so. Several items are deleted all or nothing, in
//! whatever order: links and references between them do not count.
//!
//! One of several items with the same id (a copy, or a merge that kept an item in two
//! places) is named by its place, `FILE:LINE`; what links to the id then leads to the one
//! that stays, so nothing refuses it.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::edit::Which;
use crate::graph::ItemRef;
use crate::shell::Word;
use crate::{Result, bail};

mod released;

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteArgs {
    /// The items, one or a list; `FILE:LINE`: one of two with one id.
    #[serde(alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Their `hash`es as last read, in order.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
    /// Delete though released, or named by references, lists or tables (they then dangle);
    /// links still refuse.
    #[serde(default)]
    pub force: bool,
    /// Keep each item's text as prose; only its tags, fields and links go.
    #[serde(default)]
    pub keep_text: bool,
    /// The tag that the question of a UI showed to hold the item, empty: none. With `force`, one
    /// that another tag holds by now is refused. In no schema.
    #[serde(default)]
    #[schemars(skip)]
    pub shown: Option<String>,
}

/// With `keep_text`: where an item's text now stands as the document's prose.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct KeptText {
    /// The item it was: key, else short id.
    pub item: String,
    pub file: String,
    pub line: usize,
    pub end_line: usize,
    /// The heading the text starts with, which stays (also one `create` added).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
}

/// Where another item with the id of a deleted one stays.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Stays {
    /// The place the deleted one had, `file:line`.
    pub deleted: String,
    /// Where the other is now.
    pub file: String,
    pub line: usize,
}

/// A test in a source file that has no item any more.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CodeLeft {
    /// The deleted item that stood above it: key, else short id.
    pub item: String,
    /// The test as its line names it: `fn too_hot`.
    pub name: String,
    pub file: String,
    /// Its line now.
    pub line: usize,
}

/// A link that went with the item it was written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct LinkGone {
    /// The deleted item: key, else short id.
    pub item: String,
    #[serde(rename = "type")]
    pub link_type: String,
    /// What it linked to.
    pub target: String,
    /// How many other items, obsolete ones aside, have such a link to it.
    pub left: usize,
}

impl LinkGone {
    /// `no other item verifies SW-1`: what is left of such links to its target.
    pub fn others(&self) -> String {
        let (link, to) = (&self.link_type, &self.target);
        match self.left {
            0 => format!("no other item {link} {to}"),
            1 => format!("1 other item still {link} {to}"),
            n => format!("{n} other items still link so to {to}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DeleteResult {
    /// The items as they were.
    pub deleted: Vec<ItemSummary>,
    /// Which of them, by their place in `deleted`, went out of a comment of a source file.
    /// Not in the JSON.
    #[serde(skip)]
    pub from_comments: Vec<usize>,
    /// The tests in source files left without an item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code_left: Vec<CodeLeft>,
    /// The links that went with the items, but those between them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links_gone: Vec<LinkGone>,
    /// For one of several items with the same id: the one that stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stays: Vec<Stays>,
    /// Files that held nothing else and were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
    /// Source files that hold nothing now; they stay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_empty: Vec<String>,
    /// With `keep_text`: each item's text, where it stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptText>,
    /// Without `force`, where it is not known whether a release holds one of the items: why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What the write changed in the check about the items and documents around the
    /// deleted ones (linked to them, or naming them in a reference), one line each as
    /// `check` prints it without the place: a `dangling-ref` with `force`, a coverage gap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// What deleting an item would do, for the question a UI asks first ([`look`]).
#[derive(Debug, Clone, Serialize)]
pub struct DeleteLook {
    /// The item's hash: `expected` of the delete that is asked about.
    pub hash: String,
    /// In sentences: what goes, what stays, and what is then missing or dangles.
    pub says: Vec<Say>,
    /// Where references, lists and tables name it, `FILE:LINE (KEY)`.
    pub named: Vec<String>,
    /// The newest tag that holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released: Option<String>,
    /// Whether the delete needs `force`: it is named somewhere, or released.
    pub force: bool,
}

/// A sentence of a [`DeleteLook`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Say {
    pub text: String,
    /// It says what would be missing or dangle then.
    pub warns: bool,
}

/// What deleting `item` would do, the project staying as it is. Refused as [`run`] refuses it,
/// but for what names it, which the answer says.
pub fn look(ws: &Workspace, item: &str) -> Result<DeleteLook> {
    let args = DeleteArgs {
        shown: None,
        items: vec![item.to_string()],
        expected: Vec::new(),
        force: true,
        keep_text: false,
    };
    let asked = asked(ws, &args)?;
    let i = asked.set[0];
    let it = ws.item(i);
    let s = ws.summary(i);
    let model = &ws.project().model;
    let which = Which {
        id: &it.id,
        nth: ws.place_in_file(i),
    };
    let mut says = Vec::new();
    let mut say = |text: String, warns| says.push(Say { text, warns });
    let mut released = released::released(ws, &asked.documents);
    if let Some((_, tag)) = released.held.first() {
        let how = match it.obsolete {
            true => "leave it there as obsolete",
            false => "mark it obsolete instead",
        };
        say(format!("It is in {tag}: {how}{}.", so_that(ws, &[i])), true);
    }
    if let Some(why) = &released.unknown {
        say(format!("{}.", unknown(why)), true);
    }
    let released = released.held.pop().map(|(_, tag)| tag);
    if in_source(ws, it) {
        let lines = lines(s.line, s.end_line);
        say(format!("Its comment goes from {}:{lines}.", it.file), false);
        for (_, name, _) in crate::edit::places::tests_left(model, &it.path, &[which])? {
            say(format!("{name} stays, without a test item."), false);
        }
    } else {
        crate::edit::check_deletable(model, &[(&it.path, which)], false)?;
        let gone = format!("Its text, fields and links go from {}.", it.file);
        say(gone, false);
    }
    for l in links_gone(ws, &asked.set).iter().filter(|l| l.left == 0) {
        let others = l.others();
        say(format!("N{}.", &others[1..]), true);
    }
    let w = ws.snapshot().world();
    let at = |file: &str, line: usize, host: Option<usize>| match host {
        Some(h) => format!("{file}:{line} ({})", name(ws.summary(h))),
        None => format!("{file}:{line}"),
    };
    let mut named: Vec<String> = Vec::new();
    // Those to the id of a copy lead to the other then.
    if asked.kept_ids.is_empty() {
        for r in crate::refs::referrers(&w, ItemRef::local(i)) {
            let p = at(&r.file, r.line, r.item);
            if r.item != Some(i) && !named.contains(&p) {
                named.push(p);
            }
        }
    }
    if !named.is_empty() {
        let then = match named.len() {
            1 => "that reference would",
            _ => "those references would",
        };
        let at = named.join(", ");
        say(format!("Named at {at}; {then} then dangle."), true);
    }
    let listed: Vec<String> = (crate::refs::listing_queries(&w, ItemRef::local(i)).iter())
        .filter(|q| q.item != Some(i))
        .map(|q| at(&q.file, q.line, q.item))
        .collect();
    if !listed.is_empty() {
        let (y, s) = match listed.len() {
            1 => ("y", "s"),
            _ => ("ies", ""),
        };
        let at = listed.join(", ");
        say(format!("The quer{y} at {at} then leave{s} it out."), false);
    }
    Ok(DeleteLook {
        hash: it.hash(),
        says,
        force: !named.is_empty() || released.is_some(),
        named,
        released,
    })
}

/// The question both UIs put under what [`look_keeping`] says.
pub const TURN_BACK: &str = "Turn back into text?";

/// What turning `item` back into text (`keep_text`) would drop, for the question of both UIs:
/// `Owner and Status go, and 1 link.` Nothing to say, and so nothing to ask, where only its id,
/// type and key go, or while it is as it was `made` of the text, by the hash it had then. An
/// error where it can't be turned back, as [`run`] says it.
pub fn look_keeping(ws: &Workspace, item: &str, made: Option<&str>) -> Result<DeleteLook> {
    let args = DeleteArgs {
        shown: None,
        items: vec![item.to_string()],
        expected: Vec::new(),
        force: false,
        keep_text: true,
    };
    let it = ws.item(asked(ws, &args)?.set[0]);
    let hash = it.hash();
    let goes = goes(ws, it).filter(|_| made != Some(hash.as_str()));
    Ok(DeleteLook {
        hash,
        says: (goes.into_iter().map(|text| Say { text, warns: true })).collect(),
        named: Vec::new(),
        released: None,
        force: false,
    })
}

/// The fields and links that go with the tags of `it`, but for its key.
fn goes(ws: &Workspace, it: &crate::scan::Item) -> Option<String> {
    let model = &ws.project().model;
    let def = model.item_type(&it.item_type);
    let key = crate::graph::key_in(model, it);
    let mut names: Vec<String> = Vec::new();
    for f in it.raw_fields.iter().filter(|f| !f.value.trim().is_empty()) {
        let field = def.and_then(|d| d.field(&f.name));
        let is_key = field.is_some_and(|d| d.unique) && key.as_deref() == Some(f.value.trim());
        if is_key && f.unknown.is_empty() {
            continue;
        }
        let name = field.map_or_else(
            || f.name.clone(),
            |d| d.shown_name(&model.display).into_owned(),
        );
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if it.obsolete {
        names.push("the obsolete mark".into());
    }
    let links = match it.links.len() {
        0 => None,
        1 => Some("1 link".to_string()),
        n => Some(format!("{n} links")),
    };
    let several = names.len() > 1;
    let fields = names.pop().map(|last| match names.is_empty() {
        true => last,
        false => format!("{} and {last}", names.join(", ")),
    });
    let go = |many: bool| if many { "go" } else { "goes" };
    let said = match (fields, links) {
        (None, None) => None,
        (None, Some(l)) => Some(format!("{l} {}.", go(it.links.len() > 1))),
        (Some(f), None) => Some(format!("{f} {}.", go(several))),
        (Some(f), Some(l)) => Some(format!("{f} {}, and {l}.", go(several))),
    };
    said.map(|s| super::link::asking::capital(&s))
}

/// Why the released items `items` had better stay.
fn so_that(ws: &Workspace, items: &[usize]) -> &'static str {
    let keyless = |i: &usize| ws.summary(*i).key.is_none();
    match (items.iter().any(keyless), items.len()) {
        (true, _) => ", so that whoever has that release finds it",
        (false, 1) => ", so that its key is not given again",
        (false, _) => ", so that their keys are not given again",
    }
}

/// That it is not known whether an item was released.
fn unknown(why: &str) -> String {
    format!("Whether a release holds it is not known: {why}")
}

/// Why the items `held`, each in the tag beside it, are not deleted, and what to do; `words`:
/// the items as the call named them, with its flags.
fn refuse_released(ws: &Workspace, held: &[(usize, String)], words: &Word) -> String {
    /// How many items of a tag are named.
    const NAMED: usize = 10;
    let mut tags: Vec<(&str, Vec<usize>)> = Vec::new();
    for (i, tag) in held {
        match tags.iter_mut().find(|(t, _)| t == tag) {
            Some((_, items)) => items.push(*i),
            None => tags.push((tag, vec![*i])),
        }
    }
    let said: Vec<String> = (tags.iter())
        .map(|(tag, items)| {
            let mut names: Vec<String> = (items.iter().take(NAMED))
                .map(|i| name(ws.summary(*i)))
                .collect();
            if let more @ 1.. = items.len().saturating_sub(NAMED) {
                names.push(format!("{more} more"));
            }
            let are = if items.len() == 1 { "is" } else { "are" };
            format!("{} {are} in {tag}", names.join(", "))
        })
        .collect();
    let items: Vec<usize> = held.iter().map(|(i, _)| *i).collect();
    let how = match (items.as_slice(), items.iter().all(|i| ws.item(*i).obsolete)) {
        (_, true) => "obsolete already: leave it there".to_string(),
        ([i], _) => {
            let word = super::command_word(&name(ws.summary(*i)));
            crate::hint!("retire it (`tyr obsolete {}`)", word)
        }
        _ => "retire each (`tyr obsolete ITEM`)".to_string(),
    };
    crate::hint!(
        "{}: {how}{}, or delete all the same (`tyr delete {} --force`)",
        said.join("; "),
        so_that(ws, &items),
        words
    )
}

/// The file of item `i`, and which item it is there.
fn place_of(ws: &Workspace, i: usize) -> (&std::path::Path, Which<'_>) {
    let it = ws.item(i);
    let nth = ws.place_in_file(i);
    (&it.path, Which { id: &it.id, nth })
}

/// Why item `i` cannot be taken out of the source file it is in, if it cannot.
pub fn kept_by_its_comment(ws: &Workspace, i: usize) -> Option<crate::Error> {
    let it = ws.item(i);
    if !in_source(ws, it) {
        return None;
    }
    crate::edit::check_deletable(&ws.project().model, &[place_of(ws, i)], false).err()
}

/// The links written in the items `set` to others, and how many items outside it still link
/// so to each target, here or in a project the model lists.
fn links_gone(ws: &Workspace, set: &[usize]) -> Vec<LinkGone> {
    let w = ws.snapshot().world();
    let listed = crate::users::Listed::new(&w);
    let mut out: Vec<LinkGone> = Vec::new();
    for &i in set {
        for e in w.edges(ItemRef::local(i)).iter().filter(|e| e.outgoing) {
            if e.other.is_local() && set.contains(&e.other.item) {
                continue;
            }
            let link_type = &w.link(e).link_type;
            let mut others: Vec<ItemRef> = (w.edges(e.other).iter())
                .filter(|o| !o.outgoing && w.link(o).link_type == *link_type)
                .map(|o| o.other)
                .filter(|o| listed.sees(o.project))
                .filter(|o| !(o.is_local() && set.contains(&o.item)))
                .filter(|o| !w.item(*o).obsolete)
                .collect();
            others.sort_unstable_by_key(|o| (o.project, o.item));
            others.dedup();
            let gone = LinkGone {
                item: name(ws.summary(i)),
                link_type: link_type.clone(),
                target: ws.name_across(e.other),
                left: others.len(),
            };
            if !out.contains(&gone) {
                out.push(gone);
            }
        }
    }
    out
}

/// `3-6`, or `3` for one line.
fn lines(line: usize, end_line: usize) -> String {
    match line == end_line {
        true => line.to_string(),
        false => format!("{line}-{end_line}"),
    }
}

/// What a call is about, once nothing refuses it.
struct Asked {
    /// The items, each once.
    set: Vec<usize>,
    /// The ids that another item keeps, with the place of the one deleted.
    kept_ids: Vec<(String, String)>,
    /// Those in documents whose id goes with them: a release may hold them.
    documents: Vec<usize>,
    /// Why it is not known whether one of them was released.
    note: Option<String>,
}

/// Whether `it` is in a source file, where only its comment goes.
fn in_source(ws: &Workspace, it: &crate::scan::Item) -> bool {
    !(ws.project().model.file_type_for(&it.path)).is_some_and(|ft| ft.is_markdown())
}

/// The items of `args`, refused where one of them cannot be deleted.
fn asked(ws: &Workspace, args: &DeleteArgs) -> Result<Asked> {
    if args.items.is_empty() {
        bail!(InvalidInput, "name the items to delete");
    }
    if !args.expected.is_empty() && args.expected.len() != args.items.len() {
        bail!(
            InvalidInput,
            "expected has {} hashes for {} items: give one per item, in order",
            args.expected.len(),
            args.items.len()
        );
    }
    let mut set: Vec<usize> = Vec::new();
    for (n, r) in args.items.iter().enumerate() {
        let i = match ws.resolve_place(r)? {
            Some(i) => i,
            None => ws.resolve_own(r, "delete")?,
        };
        ws.check_expected(i, args.expected.get(n).map(String::as_str))?;
        if ws.item(i).id.is_empty() {
            bail!(InvalidInput, "{r} has no id; assign ids first");
        }
        // Said before anything else: no `--force` gets such an item deleted.
        if args.keep_text && in_source(ws, ws.item(i)) {
            bail!(
                InvalidInput,
                "{r} is in a source file: --keep-text is for Markdown, where the text can stay as prose"
            );
        }
        if !set.contains(&i) {
            set.push(i);
        }
    }
    let model = &ws.project().model;
    let in_comments: Vec<_> = (set.iter())
        .filter(|&&i| in_source(ws, ws.item(i)))
        .map(|&i| place_of(ws, i))
        .collect();
    crate::edit::check_deletable(model, &in_comments, false)?;
    // Links and references to an id that another item keeps lead to that one.
    let stays = |i: usize| {
        let items = &ws.project().items;
        ws.place_in_file(i)?;
        (0..items.len()).find(|j| items[*j].id == items[i].id && !set.contains(j))
    };
    let mut kept_ids: Vec<(String, String)> = Vec::new();
    let mut last: Vec<usize> = Vec::new();
    for &i in &set {
        match stays(i) {
            Some(_) => kept_ids.push((ws.item(i).id.clone(), ws.item(i).location())),
            None => last.push(i),
        }
    }
    let w = ws.snapshot().world();
    let mut refused: Vec<String> = Vec::new();
    // Whether all that link could go in the same call.
    let mut together = true;
    let mut linking: Vec<(&std::path::Path, Which)> = Vec::new();
    for &i in &last {
        let from: Vec<String> = w
            .edges(ItemRef::local(i))
            .into_iter()
            .filter(|e| !e.outgoing && e.other != ItemRef::local(i))
            .filter(|e| !(e.other.is_local() && set.contains(&e.other.item)))
            .map(|e| {
                let name = ws.name_across(e.other);
                if !e.other.is_local() {
                    together = false;
                    return name;
                }
                let it = ws.item(e.other.item);
                if !in_source(ws, it) {
                    return name;
                }
                linking.push(place_of(ws, e.other.item));
                format!("{name} in the source file {}", it.file)
            })
            .collect();
        if !from.is_empty() {
            refused.push(format!(
                "{} is linked from {}",
                name(ws.summary(i)),
                from.join(", ")
            ));
        }
    }
    if !refused.is_empty() {
        let them = match together && crate::edit::comments_let_go(model, &linking) {
            true => " delete them together (`tyr delete ITEM ITEM`),",
            false => "",
        };
        bail!(
            NotAllowed,
            "{}: unlink those first,{them} or retire it (`tyr obsolete ITEM`)",
            refused.join("; ")
        );
    }
    // The test of a source file goes with its function, also after a release (ADR 0062).
    let documents: Vec<usize> = (last.iter().copied())
        .filter(|i| !in_source(ws, ws.item(*i)))
        .collect();
    let mut note = None;
    if !args.force {
        let mut named: Vec<String> = Vec::new();
        let mut removes: Vec<String> = Vec::new();
        for &i in &last {
            let me = name(ws.summary(i));
            let mut at: Vec<String> = Vec::new();
            for r in crate::refs::referrers(&w, ItemRef::local(i)) {
                if r.item.is_some_and(|j| set.contains(&j)) {
                    continue;
                }
                let place = format!("{}:{}", r.file, r.line);
                if !at.contains(&place) {
                    at.push(place);
                }
                let from = match r.item {
                    Some(j) => name(ws.summary(j)),
                    None => r.file.clone(),
                };
                let cmd = crate::hint!(
                    "`tyr ref {} --remove {}`",
                    super::name_word(&from),
                    super::name_word(&me)
                );
                if !removes.contains(&cmd) {
                    removes.push(cmd);
                }
            }
            if !at.is_empty() {
                named.push(format!("{me} is named at {}", at.join(", ")));
            }
        }
        let released = released::released(ws, &documents);
        let words: Vec<Word> = args.items.iter().map(|i| super::name_word(i)).collect();
        let words = match args.keep_text {
            true => crate::words!("{} --keep-text", Word::all(&words)),
            false => Word::all(&words),
        };
        let named = match named.is_empty() {
            true => None,
            false => Some(crate::hint!(
                "{}: remove those references first ({}), or delete anyway, leaving them dangling (`tyr delete {} --force`)",
                named.join("; "),
                removes.join(", "),
                words
            )),
        };
        // Both at once: one `--force` overrides both.
        let held = (!released.held.is_empty()).then(|| refuse_released(ws, &released.held, &words));
        if held.is_some() || named.is_some() {
            let why: Vec<String> = [held, named].into_iter().flatten().collect();
            bail!(NotAllowed, "{}", why.join(". Besides, "));
        }
        note = released.unknown.as_deref().map(unknown);
    } else if let Some(shown) = &args.shown {
        let held = released::released(ws, &documents).held;
        if let Some((i, tag)) = held.iter().find(|(_, tag)| tag != shown) {
            let me = name(ws.summary(*i));
            bail!(Conflict, "{me} is in {tag} by now: nothing deleted");
        }
    }
    Ok(Asked {
        set,
        kept_ids,
        documents,
        note,
    })
}

pub fn run(ws: &mut Workspace, args: &DeleteArgs) -> Result<DeleteResult> {
    ws.require_write("delete items")?;
    let Asked {
        set,
        kept_ids,
        note,
        ..
    } = asked(ws, args)?;
    let ids: Vec<&str> = set.iter().map(|&i| ws.item(i).id.as_str()).collect();
    // The items and documents around the deleted ones, whose check the write changes.
    let mut around: Vec<String> = kept_ids.iter().map(|(id, _)| id.clone()).collect();
    let mut files: Vec<String> = Vec::new();
    for &i in &set {
        let (n, f) = ws.neighbours(i);
        for x in n {
            if !ids.contains(&x.as_str()) && !around.contains(&x) {
                around.push(x);
            }
        }
        for x in f {
            if !files.contains(&x) {
                files.push(x);
            }
        }
    }
    let deleted: Vec<ItemSummary> = set.iter().map(|&i| ws.summary(i)).collect();
    // Opened as another project's external: that project's links to them count too.
    let named: Vec<(String, String)> = (deleted.iter())
        .map(|s| {
            (
                s.id.clone(),
                s.key.clone().unwrap_or_else(|| s.short_id.clone()),
            )
        })
        .collect();
    let mut before = ws.findings_around(&around, &files)?;
    before.extend(ws.home_findings(&named));
    let targets: Vec<(std::path::PathBuf, String, String, Option<usize>)> = set
        .iter()
        .zip(&deleted)
        .map(|(&i, s)| {
            (
                ws.item(i).path.clone(),
                ws.item(i).id.clone(),
                s.file.clone(),
                ws.place_in_file(i),
            )
        })
        .collect();
    let model = ws.project().model.clone();
    let paths: std::collections::BTreeSet<_> = targets.iter().map(|(path, ..)| path).collect();
    for path in paths {
        crate::edit::writable(&model, path)?;
    }
    // How each stands in its file, said before the first is gone and the lines move: here for
    // Markdown, `asked` said it of those in source files.
    if set.len() > 1 {
        let in_documents: Vec<_> = (set.iter())
            .filter(|&&i| !in_source(ws, ws.item(i)))
            .map(|&i| place_of(ws, i))
            .collect();
        crate::edit::check_deletable(&model, &in_documents, args.keep_text)?;
    }
    let links_gone = links_gone(ws, &set);
    let from_comments: Vec<usize> = (0..set.len())
        .filter(|&k| in_source(ws, ws.item(set[k])))
        .collect();
    let mut code_left = Vec::new();
    for path in targets
        .iter()
        .map(|(path, ..)| path)
        .collect::<std::collections::BTreeSet<_>>()
    {
        let here: Vec<usize> = (0..targets.len())
            .filter(|&k| targets[k].0 == *path)
            .collect();
        let which = |&k: &usize| Which {
            id: &targets[k].1,
            nth: targets[k].3,
        };
        let gone: Vec<Which> = here.iter().map(which).collect();
        for (n, test, line) in crate::edit::places::tests_left(&model, path, &gone)? {
            let of = &deleted[here[n]];
            let left = CodeLeft {
                item: name(of.clone()),
                name: test,
                file: of.file.clone(),
                line,
            };
            code_left.push((here[n], left));
        }
    }
    // As the items were named, not file by file.
    code_left.sort_by_key(|(k, _)| *k);
    let mut code_left: Vec<CodeLeft> = code_left.into_iter().map(|(_, c)| c).collect();
    let mut files_removed = Vec::new();
    let mut files_empty: Vec<String> = Vec::new();
    let mut kept = Vec::new();
    // Top down in each file, so that each kept text's lines are where it ends up.
    let mut order: Vec<usize> = (0..targets.len()).collect();
    order.sort_by_key(|&k| (targets[k].2.clone(), deleted[k].line));
    ws.together(|ws| {
        // How many are gone from each file, which the places of those below count.
        let mut gone: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for ((path, id, file, nth), s) in order.iter().map(|&k| (&targets[k], &deleted[k])) {
            let above = gone.entry(file).or_default();
            let which = Which {
                id,
                nth: nth.map(|n| n - *above),
            };
            *above += 1;
            let done = if args.keep_text {
                crate::edit::unwrap_item(&model, path, which).map(|k| {
                    if let Some((line, end_line, heading)) = k {
                        kept.push(KeptText {
                            item: name(s.clone()),
                            file: file.clone(),
                            line,
                            end_line,
                            heading,
                        });
                    }
                    None
                })
            } else {
                crate::edit::delete_item(&model, path, which).map(Some)
            };
            let Some(done) = done? else { continue };
            if done.file {
                files_removed.push(file.clone());
            }
            for c in code_left.iter_mut().filter(|c| c.file == *file) {
                if c.line > done.line {
                    c.line -= done.lines;
                }
            }
        }
        for &k in &from_comments {
            let (path, _, file, _) = &targets[k];
            if crate::edit::is_empty(path) && !files_empty.contains(file) {
                files_empty.push(file.clone());
            }
        }
        crate::edit::written();
        ws.refresh_written()
    })?;
    // A document the deletion removed has nothing left to report.
    files.retain(|f| !files_removed.contains(f));
    let mut after = ws.findings_around(&around, &files)?;
    after.extend(ws.home_findings(&named));
    let mut findings = super::new_findings(&before, after);
    // An id that another item keeps still leads somewhere.
    let gone: Vec<(String, String)> = (named.into_iter())
        .filter(|(id, _)| !ws.graph().by_id.contains_key(id))
        .collect();
    findings.extend(ws.findings_of_users(&gone));
    let ids: Vec<&str> = around.iter().map(String::as_str).collect();
    let again = super::known_gaps::opened_by_write(ws, &findings, &ids);
    findings.extend(again);
    let stays = (kept_ids.into_iter())
        .filter_map(|(id, deleted)| {
            let it = ws.project().items.iter().find(|it| it.id == id)?;
            Some(Stays {
                deleted,
                file: it.file.clone(),
                line: it.line,
            })
        })
        .collect();
    Ok(DeleteResult {
        deleted,
        from_comments,
        code_left,
        links_gone,
        stays,
        files_removed,
        files_empty,
        kept,
        note,
        findings,
    })
}

fn name(s: ItemSummary) -> String {
    s.key.unwrap_or(s.short_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;

    fn item(n: u32, id: u32, text: &str) -> String {
        format!(
            "```xml tyr\n<tyr-item id=\"8aa15014-0a1b-4c2d-8e3f-00000000000{id}\" type=\"req\">\n```\n\n### Item {n}\n\n{text}\n\n```xml tyr\n<tyr-field name=\"key\">R-{id}</tyr-field>\n</tyr-item>\n```\n"
        )
    }

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let model = concat!(
            "items:\n  - name: req\n    files: [markdown, rust]\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "links:\n  - {name: refines, from: req, to: req}\n",
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        for (f, text) in files {
            std::fs::write(d.path().join(f), text).unwrap();
        }
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn delete(ws: &mut Workspace, items: &[&str], keep_text: bool) -> Result<DeleteResult> {
        let args = DeleteArgs {
            shown: None,
            items: items.iter().map(|s| s.to_string()).collect(),
            expected: Vec::new(),
            force: false,
            keep_text,
        };
        run(ws, &args)
    }

    /// <tyr-item id="20b62f35-90a7-4a29-aba2-b1e5e0c09cf6" type="unittest">
    /// A refusal offers to delete the linking items along only where all of them can be: one in a
    /// source file is named with its file, and none is offered while its comment holds code.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn together_only_where_all_can_go() {
        let d = tempfile::tempdir().unwrap();
        let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
        write(
            "tyr-model.yaml",
            "items:\n  - name: req\nlinks:\n  - {name: refines, from: req, to: req}\n",
        );
        let id = |n: usize| format!("0000000{n}-0000-4000-8000-000000000000");
        let link = format!(
            "<tyr-link type=\"refines\" target=\"{}\"></tyr-link>",
            id(1)
        );
        write(
            "a.md",
            &format!(
                "<tyr-item id=\"{}\" type=\"req\">\nOne\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\">\nTwo\n{link}\n</tyr-item>\n",
                id(1),
                id(2)
            ),
        );
        let refused = || {
            let mut ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
            delete(&mut ws, &[&id(1)], false).unwrap_err().message
        };
        assert!(refused().contains("delete them together"), "{}", refused());
        for code in ["", "fn a() {}\n"] {
            write(
                "t.rs",
                &format!(
                    "/// <tyr-item id=\"{}\" type=\"req\">\n/// Three\n/// {link}\n{code}/// </tyr-item>\nfn t() {{}}\n",
                    id(3)
                ),
            );
            let said = refused();
            assert!(said.contains(" in the source file t.rs"), "{said}");
            let offered = said.contains("delete them together");
            assert_eq!(offered, code.is_empty(), "{said}");
        }
    }

    /// <tyr-item id="3f7d81c6-9b25-4e0a-a6d4-52c0e8b1974a" type="unittest">
    /// `delete FILE:LINE` takes the one of two items with the same id that is there, and
    /// never the other: the first or the second, equal or not, in one file and in two, with
    /// `\r\n` line ends and with `keep_text`, though another item links to the id and names
    /// it; both are refused together then. The answer says where the other stays.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_of_two_copies_by_its_place() {
        let (one, other) = (item(1, 1, "The first."), item(3, 3, "Another."));
        let user = item(2, 2, "See <tyr-ref target=\"8aa15014-0a1b-4c2d-8e3f-000000000001\">R-1</tyr-ref>.")
            .replace(
                "</tyr-item>",
                "<tyr-link type=\"refines\" target=\"8aa15014-0a1b-4c2d-8e3f-000000000001\"/>\n</tyr-item>",
            );
        for (nl, same) in [("\n", true), ("\n", false), ("\r\n", true), ("\r\n", false)] {
            let copy = match same {
                true => one.clone(),
                false => item(1, 1, "The copy, edited."),
            };
            let crlf = |t: String| t.replace('\n', nl);
            let head = crlf("# Doc\n\n".to_string());
            let [one, other, user, copy] =
                [&one, &other, &user, &copy].map(|t| crlf(format!("{t}\n")));
            // In one file and in two: the texts, where each copy is, and what is left
            // without it.
            let in_one = format!("{head}{one}{other}{copy}{user}");
            let line = |text: &str, at: usize| text[..at].matches('\n').count() + 2;
            let second = head.len() + one.len() + other.len();
            let a = format!("{head}{one}{user}");
            let b = format!("{head}{other}{copy}");
            let two = [
                ("a.md", line(&a, head.len())),
                ("b.md", line(&b, head.len() + other.len())),
            ];
            let one_file = [
                ("a.md", line(&in_one, head.len())),
                ("a.md", line(&in_one, second)),
            ];
            let left_in_one = [
                format!("{head}{other}{copy}{user}"),
                format!("{head}{one}{other}{user}"),
            ];
            let left_in_two = [
                (format!("{head}{user}"), b.clone()),
                (a.clone(), format!("{head}{other}")),
            ];
            for k in [0, 1] {
                // Any line of the item: its fences, its tags, its text.
                for within in [-1i64, 0, 4, 6, 10] {
                    let (d, mut ws) = project(&[("a.md", &in_one)]);
                    let (f, at) = one_file[k];
                    let place = format!("{f}:{}", at as i64 + within);
                    let r = delete(&mut ws, &[&place], false).unwrap();
                    let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
                    assert_eq!(now, left_in_one[k], "{place}");
                    assert_eq!(r.stays.len(), 1);
                    assert_eq!(r.stays[0].deleted, format!("{f}:{at}"));
                    let stays = &r.stays[0];
                    assert_eq!(
                        ws.resolve_place(&format!("{}:{}", stays.file, stays.line))
                            .unwrap(),
                        ws.resolve("R-1").ok()
                    );
                }
                let (d, mut ws) = project(&[("a.md", &a), ("b.md", &b)]);
                let place = format!("{}:{}", two[k].0, two[k].1);
                delete(&mut ws, &[&place], false).unwrap();
                let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
                let left = (read("a.md"), read("b.md"));
                // A blank line at a file's end goes with its last item.
                let trimmed =
                    |t: &(String, String)| (t.0.trim_end().to_string(), t.1.trim_end().to_string());
                assert_eq!(trimmed(&left), trimmed(&left_in_two[k]), "{place}");

                let (d, mut ws) = project(&[("a.md", &in_one)]);
                let place = format!("a.md:{}", one_file[k].1);
                let r = delete(&mut ws, &[&place], true).unwrap();
                assert_eq!(r.kept.len(), 1);
                let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
                assert_eq!(now.matches("<tyr-item").count(), 3);
                let (first, last) = (if k == 0 { &copy } else { &one }, now.find("<tyr-item"));
                assert!(now.contains(first.trim_end()), "{now}");
                assert!(last.is_some());
            }
            // Both: nothing would be left of what R-2 links to.
            let (d, mut ws) = project(&[("a.md", &in_one)]);
            let places = one_file.map(|(f, at)| format!("{f}:{at}"));
            let e = delete(&mut ws, &[&places[0], &places[1]], false).unwrap_err();
            assert!(e.message.contains("is linked from R-2"), "{}", e.message);
            let user_at = format!("a.md:{}", line(&in_one, second + copy.len()));
            let r = delete(&mut ws, &[&places[1], &user_at, &places[0]], false).unwrap();
            assert_eq!((r.deleted.len(), r.stays.len()), (3, 0));
            let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
            assert_eq!(now.trim_end(), format!("{head}{other}").trim_end());
        }
    }

    /// <tyr-item id="b81e6d42-07fa-4c93-8d1b-6e5f29a3c70d" type="unittest">
    /// What a place names: a line with the tags of two items is refused with the lines of
    /// each, copies that share a tag block come apart, a line without an item is not found,
    /// a copy in a source file goes without the code below it, the hash expected is the copy's
    /// own, and the check names the command for each of the two, saying in what they differ; for
    /// two in source files an id of its own comes first.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_place_names() {
        let two = format!("# Doc\n\n{}\n{}", item(1, 1, "A."), item(1, 1, "B."))
            .replace("</tyr-item>\n```\n\n```xml tyr\n", "</tyr-item>\n");
        let (d, mut ws) = project(&[("a.md", &two)]);
        let copies: Vec<usize> = (two.lines().enumerate())
            .filter(|(_, l)| l.starts_with("<tyr-item"))
            .map(|(n, _)| n + 1)
            .collect();
        let as_shown = format!("a.md:{}-{}", copies[1], copies[1] + 9);
        assert_eq!(ws.resolve_place(&as_shown).unwrap(), Some(1));
        // The fences around the shared block are lines between one item's tags.
        for (line, item) in [(copies[1] - 1, 0), (copies[1], 1), (copies[1] + 1, 1)] {
            let found = ws.resolve_place(&format!("a.md:{line}")).unwrap();
            assert_eq!(found, Some(item), "{line}");
        }
        let (_d, joined) = project(&[(
            "a.md",
            &two.replace("</tyr-item>\n<tyr-item", "</tyr-item><tyr-item"),
        )]);
        let e = joined.resolve_place(&format!("a.md:{}", copies[1] - 1));
        let e = e.unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Ambiguous);
        let lines = format!("a.md:{}, a.md:{}", copies[0], copies[1] - 1);
        assert!(e.message.ends_with(&lines), "{}", e.message);
        for place in ["a.md:1", "a.md:999", "a.md:0"] {
            let e = delete(&mut ws, &[place], false).unwrap_err();
            assert_eq!(e.message, format!("no item at {place}"));
        }
        let e = delete(&mut ws, &["b.md:1"], false).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotFound);
        let found = |ws: &Workspace| -> Vec<String> {
            crate::check::check(&ws.snapshot().world())
                .into_iter()
                .filter(|d| d.code == crate::diagnostic::Code::DuplicateId)
                .map(|d| d.message)
                .collect()
        };
        let says = format!(
            "id 8aa15014 is also used at a.md:{0}, and the two differ in text: carry over what \
             you need to the one you keep, run `tyr check` again, since that moves lines, then delete the other (`tyr delete a.md:{1}` or `tyr delete a.md:{0}`), or give this one an id of its own",
            copies[0], copies[1]
        );
        assert!(found(&ws)[0].starts_with(&says), "{:?}", found(&ws));
        // The hash is that of the copy named, not of the other.
        let hashes: Vec<String> = ws.project().items.iter().map(|i| i.hash()).collect();
        let mut args = DeleteArgs {
            shown: None,
            items: vec![format!("a.md:{}", copies[1])],
            expected: vec![hashes[0].clone()],
            force: false,
            keep_text: false,
        };
        assert_eq!(
            run(&mut ws, &args).unwrap_err().kind,
            crate::ErrorKind::Conflict
        );
        args.expected = vec![hashes[1].clone()];
        run(&mut ws, &args).unwrap();
        let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
        assert_eq!(now, format!("# Doc\n\n{}", item(1, 1, "A.")));

        let code = "// <tyr-item id=\"8aa15014-0a1b-4c2d-8e3f-000000000001\" type=\"req\" key=\"R-1\">\n// In code.\n// </tyr-item>\nfn a() {}\n";
        let (_d, mut ws) = project(&[("a.md", &item(1, 1, "A.")), ("b.rs", code)]);
        assert!(
            found(&ws)[0].contains(
                "then delete the other (`tyr delete b.rs:1` or `tyr delete a.md:2`), or give"
            ),
            "{:?}",
            found(&ws)
        );
        let r = delete(&mut ws, &["a.md:2"], false).unwrap();
        assert_eq!(r.files_removed, ["a.md"]);
        let (d, mut ws) = project(&[("a.rs", code), ("b.rs", &code.replace("fn a", "fn b"))]);
        let own = "a.rs:1: give this one an id of its own (remove `id=\"…\"` from its tag, then `tyr check --fix`), or delete one of the two (`tyr delete b.rs:1` or `tyr delete a.rs:1`)";
        assert!(found(&ws)[0].ends_with(own), "{:?}", found(&ws));
        let r = delete(&mut ws, &["b.rs:2"], false).unwrap();
        assert_eq!((r.stays[0].file.as_str(), r.stays[0].line), ("a.rs", 1));
        let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
        assert_eq!(
            (read("a.rs").as_str(), read("b.rs").as_str()),
            (code, "fn b() {}\n")
        );
    }

    /// <tyr-item id="c5f37717-3d55-43e5-a621-9b68a644fd22" type="unittest">
    /// Test items leave their source file without a byte of code: one alone, two of one comment,
    /// the last of a file, by id and by place. The answer names the test left without an item
    /// with its line as the file is then, in the order of the items, and none that keeps another item or is no test; it says
    /// for each link how many items still link so, obsolete ones and those deleted along not
    /// counted; and it names a source file that is empty now, which stays. What a UI asks first
    /// says the same.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_test_item_leaves_the_code() {
        let id = |n: u32| format!("0000000{n}-0a1b-4c2d-8e3f-000000000000");
        let tag = |n: u32, more: &str| {
            format!(
                "/// <tyr-item id=\"{}\" type=\"req\"{more}>\n/// Checks {n}.\n/// <tyr-link type=\"refines\" target=\"8aa15014-0a1b-4c2d-8e3f-000000000001\"></tyr-link>\n/// </tyr-item>\n",
                id(n)
            )
        };
        let text = format!(
            "//! Tests.\n\n{}///\n{}#[test]\nfn one() {{}}\n\n{}#[test]\nfn two() {{}}\n\n{}fn helper() {{}}\n",
            tag(2, ""),
            tag(3, ""),
            tag(4, ""),
            tag(5, " obsolete=\"true\"")
        );
        let files = [
            ("a.md", item(1, 1, "A.")),
            ("t.rs", text.clone()),
            ("u.rs", tag(6, "")),
            (
                "s.rs",
                format!("{}#[test]\nfn six() {{}}\n", tag(7, " obsolete=\"true\"")),
            ),
        ];
        let files = files.each_ref().map(|(f, t)| (*f, t.as_str()));
        let go = |items: &[&str]| {
            let (d, mut ws) = project(&files);
            let r = delete(&mut ws, items, false).unwrap();
            let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
            let left = (r.code_left.iter()).map(|c| format!("{} {}:{}", c.name, c.file, c.line));
            let links = r.links_gone.iter().map(LinkGone::others);
            let said: (Vec<String>, Vec<String>) = (left.collect(), links.collect());
            (read("t.rs"), read("u.rs"), said, r)
        };
        // One of two items of a test: the other keeps it.
        let (t, _, (left, links), r) = go(&[&id(2)]);
        assert_eq!(t, text.replace(&format!("{}///\n", tag(2, "")), ""));
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(links, ["3 other items still link so to R-1"]);
        assert_eq!(r.from_comments, [0]);
        // Both, in any order, and the one below by its place.
        let (t, _, (left, links), _) = go(&["t.rs:16", &id(3), &id(2)]);
        let none = format!("{}///\n{}", tag(2, ""), tag(3, ""));
        assert_eq!(t, text.replace(&none, "").replace(&tag(4, ""), ""));
        assert_eq!(left, ["fn two t.rs:7", "fn one t.rs:4"]);
        assert_eq!(links, ["1 other item still refines R-1"; 3]);
        // In the order they were named, whatever their files are called.
        let (_, _, (left, _), r) = go(&[&id(4), &id(7)]);
        assert_eq!(left, ["fn two t.rs:16", "fn six s.rs:2"]);
        let named: Vec<&str> = r.code_left.iter().map(|c| c.item.as_str()).collect();
        assert_eq!(named, ["00000004", "00000007"]);
        // No test, and a file with nothing else.
        let (_, u, (left, _), r) = go(&[&id(5), &id(6)]);
        assert!(left.is_empty(), "{left:?}");
        assert_eq!((u.as_str(), r.files_empty), ("", vec!["u.rs".to_string()]));
        let (_, _, (_, links), _) = go(&[&id(2), &id(3), &id(4), &id(6)]);
        assert_eq!(links, ["no other item refines R-1"; 4]);

        let (_d, ws) = project(&files[..2]);
        let l = look(&ws, &id(4)).unwrap();
        let says: Vec<_> = l.says.iter().map(|s| s.text.as_str()).collect();
        let all = [
            "Its comment goes from t.rs:15-18.",
            "fn two stays, without a test item.",
        ];
        assert_eq!(says, all);
        assert_eq!(l.hash, ws.item(ws.resolve(&id(4)).unwrap()).hash());
        let one = [
            ("a.md", item(1, 1, "A.")),
            ("t.rs", tag(2, "") + "#[test]\nfn one() {}\n"),
        ];
        let (_d, ws) = project(&one.each_ref().map(|(f, t)| (*f, t.as_str())));
        let l = look(&ws, &id(2)).unwrap();
        let last = Say {
            text: "No other item refines R-1.".into(),
            warns: true,
        };
        assert_eq!(l.says.last(), Some(&last));
        assert!(
            look(&ws, "R-1")
                .unwrap_err()
                .message
                .contains("is linked from")
        );
    }

    /// <tyr-item id="3d4a9563-af18-4917-9fde-c89fa15707d1" type="unittest">
    /// Where a comment holds more than the item, `delete` names the line and writes nothing,
    /// `force` or not, before it says what links to or names the item: alone, and as the second
    /// of two, the first staying too. `keep_text` is refused in a source file, and so is another
    /// `expected` than the item's hash.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_test_item_in_the_way_of_code_stays() {
        let good = "/// <tyr-item id=\"00000002-0a1b-4c2d-8e3f-000000000000\" type=\"req\">\n/// Two.\n/// </tyr-item>\nfn t() {}\n";
        let bad = "/// <tyr-item id=\"00000003-0a1b-4c2d-8e3f-000000000000\" type=\"req\">\nfn u() {}\n/// </tyr-item>\n";
        let user = item(
            1,
            1,
            "See <tyr-ref target=\"00000003-0a1b-4c2d-8e3f-000000000000\">x</tyr-ref>.",
        );
        let files = [("a.md", user.as_str()), ("g.rs", good), ("t.rs", bad)];
        let (d, mut ws) = project(&files);
        let why = "00000003 cannot be deleted from its comment: code stands between its tags, on line 2; edit t.rs:1-3 (`tyr edit 00000003`)";
        for (items, force) in [
            (vec!["00000003"], false),
            (vec!["00000003"], true),
            (vec!["00000002", "00000003"], true),
        ] {
            let args = DeleteArgs {
                shown: None,
                items: items.iter().map(|s| s.to_string()).collect(),
                expected: Vec::new(),
                force,
                keep_text: false,
            };
            assert_eq!(run(&mut ws, &args).unwrap_err().message, why);
        }
        assert_eq!(look(&ws, "00000003").unwrap_err().message, why);
        let e = delete(&mut ws, &["00000002"], true).unwrap_err();
        assert!(e.message.contains("is for Markdown"), "{}", e.message);
        let args = DeleteArgs {
            shown: None,
            items: vec!["00000002".into()],
            expected: vec!["0".into()],
            force: false,
            keep_text: false,
        };
        let e = run(&mut ws, &args).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Conflict);
        for (f, t) in files {
            assert_eq!(std::fs::read_to_string(d.path().join(f)).unwrap(), t);
        }
    }

    /// <tyr-item id="b1c7d2a4-6e0f-4c35-9a1b-7f42d08e5c93" type="unittest">
    /// Refusing to delete what many tests of one source file link to reads that file once, not
    /// once per test, and still says that they can be deleted together.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_linking_tests_cost_one_read() {
        let of = |n: usize| {
            let tests: String = (0..n)
                .map(|k| {
                    format!("/// <tyr-item id=\"{k:08x}-0a1b-4c2d-8e3f-000000000000\" type=\"req\">\n/// Checks.\n/// <tyr-link type=\"refines\" target=\"8aa15014-0a1b-4c2d-8e3f-000000000001\"></tyr-link>\n/// </tyr-item>\nfn t{k}() {{}}\n\n")
                })
                .collect();
            project(&[("a.md", &item(1, 1, "A.")), ("t.rs", &tests)])
        };
        let refused = |(_, ws): &mut (tempfile::TempDir, Workspace)| {
            let e = delete(ws, &["R-1"], false).unwrap_err();
            assert!(e.message.contains("delete them together"), "{}", e.message);
        };
        let (mut small, mut large) = (of(25), of(400));
        let g = crate::growth::growth(25, || refused(&mut small), || refused(&mut large));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
