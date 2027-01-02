//! **Change 32 items…** in Search: a form above the matches that sets a field of the items
//! chosen, changes their links or moves them, together (ADR 0052). What would change is looked at first (`set` with `check`), with the
//! items' hashes, and that is what is written: an item changed meanwhile refuses all, and
//! the form shows anew. The form keeps the items it was opened for, whatever is searched or
//! chosen after, and says so.

use std::collections::{BTreeMap, HashSet};

use crate::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tyr_core::api::link::asking::{LinkAsk, Linked, LinksArgs};
use tyr_core::shell::Word;
use tyr_core::words;
use wasm_bindgen::JsCast;

use crate::api::ApiError;
use crate::choice::{Choice, choice_box};
use crate::drafts::{self, Of};
use crate::edit::{FieldSpec, field_input, type_fields_in, write_in_form};
use crate::itemize::{option, shell_word};
use crate::leave::Leave;
use crate::md::escape;
use crate::pointing::Looking;
use crate::shell::counted;
use crate::state::{TypeOf, store};

/// What the form does with the items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    #[default]
    Set,
    Link,
    /// By `moving.rs`, whose form stands in this one.
    Move,
}

/// What to do with their links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Links {
    #[default]
    Add,
    Point,
    Remove,
}

/// What to do with the field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum How {
    #[default]
    Set,
    Add,
    Take,
    Remove,
}

/// The form's state, kept while the app is open: another perspective and back finds it.
#[derive(Clone, Copy)]
pub struct Change {
    /// The items, by id, in the order of the matches; `None`: no form.
    ids: RwSignal<Option<Vec<String>>>,
    project: StoredValue<String>,
    mode: RwSignal<Mode>,
    links: RwSignal<Links>,
    /// Which links are pointed or removed: their type and target ([`link_value`]).
    old: RwSignal<String>,
    /// The link's type, and its target as `finder::value` has it.
    link: RwSignal<String>,
    to: RwSignal<String>,
    /// The path typed for a new file to move into.
    path: RwSignal<String>,
    field: RwSignal<String>,
    how: RwSignal<How>,
    value: RwSignal<String>,
    /// What the last write did.
    done: RwSignal<Option<Value>>,
    /// Why nothing was written, or that what is shown is new.
    said: RwSignal<String>,
    /// Its answers are from before.
    restored: RwSignal<bool>,
    busy: RwSignal<bool>,
    leave: Leave,
    /// Counts the forms opened and closed: an answer that comes later is not for the next.
    turn: StoredValue<u32>,
}

impl Change {
    pub fn new() -> Change {
        Change {
            ids: RwSignal::new(None),
            project: StoredValue::new(String::new()),
            mode: RwSignal::new(Mode::Set),
            links: RwSignal::new(Links::Add),
            old: RwSignal::new(String::new()),
            link: RwSignal::new(String::new()),
            to: RwSignal::new(String::new()),
            path: RwSignal::new(String::new()),
            field: RwSignal::new(String::new()),
            how: RwSignal::new(How::Set),
            value: RwSignal::new(String::new()),
            done: RwSignal::new(None),
            said: RwSignal::new(String::new()),
            restored: RwSignal::new(false),
            busy: RwSignal::new(false),
            leave: Leave::new(),
            turn: StoredValue::new(0),
        }
    }

    /// Nothing given, nothing said.
    fn clear(&self) {
        self.mode.set(Mode::Set);
        self.links.set(Links::Add);
        self.old.set(String::new());
        self.link.set(String::new());
        self.to.set(String::new());
        self.path.set(String::new());
        self.field.set(String::new());
        self.how.set(How::Set);
        self.value.set(String::new());
        self.done.set(None);
        self.said.set(String::new());
        self.restored.set(false);
        self.busy.set(false);
        self.leave.stay();
        self.turn.update_value(|t| *t += 1);
    }

    /// The form goes from the page; its draft stays.
    fn put_aside(&self) {
        crate::moving::leave_many();
        self.ids.set(None);
        self.clear();
    }

    /// Whether something was given that Escape would lose (followed).
    fn given(&self) -> bool {
        self.typed()
            || self.mode.get() == Mode::Move
                && crate::moving::many_given().is_some_and(|(_, chosen)| chosen)
    }

    /// Whether there is something to keep as a draft (followed).
    fn typed(&self) -> bool {
        self.how.get() == How::Remove
            || self.value.with(|v| !v.trim().is_empty())
            || self.to.with(|t| !t.is_empty())
            || self.old.with(|t| !t.is_empty())
            || self.path.with(|p| !p.is_empty())
    }
}

/// A form as it is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    ids: Vec<String>,
    mode: Mode,
    field: String,
    how: How,
    value: String,
    links: Links,
    old: String,
    link: String,
    to: String,
    /// What the target is called, where it is another project's.
    item: Option<tyr_core::api::ItemSummary>,
    path: String,
}

fn state() -> Change {
    store().search.change
}

fn kept(project: &str) -> Option<Kept> {
    serde_json::from_str(&drafts::load(project, &Of::Many)?.text).ok()
}

/// The form for the items chosen in the matches; open already, it is for these now. What was
/// given and not written stays in it.
pub fn open_chosen() {
    crate::search::chosen_whole(|ids| {
        if !ids.is_empty() {
            open(ids);
        }
    });
}

/// "Change the chosen items…" of Go to.
pub fn open_from_anywhere() {
    let s = store();
    if let Some(why) = crate::edit::read_only_why(None) {
        return s.toast(why, true);
    }
    if s.search.selected.with_untracked(|c| c.len()) < 2 {
        return s.toast("Choose two or more items in Search first", false);
    }
    s.persp(crate::state::Persp::Search);
    open_chosen();
}

fn open(ids: Vec<String>) {
    let c = state();
    let project = store().project();
    let again = c.ids.with_untracked(Option::is_some) && c.project.with_value(|p| *p == project);
    if !again {
        c.clear();
        c.project.set_value(project.clone());
        if let Some(k) = kept(&project) {
            let _ = drafts::open(&project, &Of::Many);
            crate::finder::remember(k.item.as_slice());
            c.mode.set(k.mode);
            c.links.set(k.links);
            c.old.set(k.old);
            c.link.set(k.link);
            c.to.set(k.to);
            c.path.set(k.path);
            c.field.set(k.field);
            c.how.set(k.how);
            c.value.set(k.value);
            c.restored.set(true);
        }
    }
    c.done.set(None);
    c.said.set(String::new());
    c.ids.set(Some(ids));
    focus_first();
}

/// The keyboard to the first thing to give, where there is one, else to the kind of change.
fn focus_first() {
    crate::keyboard::to(&[
        ".change-form .change-rows .choice-btn",
        ".change-form .seg .active",
    ]);
}

/// [`focus_first`] after a write, whose button is off: not from what the user has gone on
/// to.
fn focus_after() {
    if crate::keyboard::at().is_none() || crate::keyboard::is_in(".change-form") {
        focus_first();
    }
}

/// The items were moved, as `v`, the answer of `move`, says.
pub fn moved(v: &Value) {
    let c = state();
    if c.ids.with_untracked(Option::is_some) {
        c.path.set(String::new());
        c.done.set(Some(v.clone()));
        focus_after();
    }
}

/// Move writes the items chosen: the form waits, as for its own writes, until [`sent`].
pub fn sending() -> u32 {
    let c = state();
    c.busy.set(true);
    c.turn.get_value()
}

/// The answer to what was sent at `turn` is there.
pub fn sent(turn: u32) {
    let c = state();
    if c.turn.get_value() == turn {
        c.busy.set(false);
    }
}

/// Escape or Cancel, here or beside Move: the form goes, with its draft.
pub fn close() {
    let c = state();
    if c.busy.get_untracked() || !c.leave.now(untrack(|| c.given())) {
        return;
    }
    drafts::drop(&c.project.get_value(), &Of::Many);
    c.put_aside();
    crate::keyboard::after(&[".change-chosen", "#search-results"]);
}

/// The question of [`close`], beside Cancel, Move's too.
pub fn note() -> AnyView {
    state().leave.note("")
}

/// The fields offered for items of several types, and why others are not.
#[derive(Clone, Debug, Default, PartialEq)]
struct Common {
    fields: Vec<FieldSpec>,
    /// A type, and the fields others of the types have and it lacks.
    lacking: Vec<(String, Vec<String>)>,
    /// Fields that are not the same in every type.
    differ: Vec<String>,
}

/// The fields every one of `types` has in the model `m` and that many items can be given:
/// not the key nor another unique one, no derived one, none of several lines, in any type.
fn common_fields(m: &Value, types: &[String]) -> Common {
    let of: Vec<Vec<FieldSpec>> = types.iter().map(|t| type_fields_in(m, t)).collect();
    let can = |f: &FieldSpec| f.name != "key" && !f.unique && f.derive.is_none() && !f.long();
    let mut out = Common::default();
    let mut names: Vec<&String> = Vec::new();
    for f in of.iter().flatten().filter(|f| can(f)) {
        if !names.contains(&&f.name) {
            names.push(&f.name);
        }
    }
    for name in names {
        let have: Vec<Option<&FieldSpec>> = (of.iter())
            .map(|fs| fs.iter().find(|f| f.name == *name))
            .collect();
        let mut all = have.iter().flatten();
        let Some(first) = all.next() else { continue };
        let mut one = (*first).clone();
        let mut same = can(first);
        for f in all {
            same &= can(f);
            same &= f.multiple == one.multiple && f.values.is_empty() == one.values.is_empty();
            same &= !f.values.is_empty() || f.ty == one.ty;
            one.values.retain(|v| f.values.contains(v));
        }
        same &= one.values.is_empty() == first.values.is_empty();
        if have.iter().any(Option::is_none) {
            for (t, _) in types.iter().zip(&have).filter(|(_, h)| h.is_none()) {
                match out.lacking.iter_mut().find(|(x, _)| x == t) {
                    Some((_, l)) => l.push(name.clone()),
                    None => out.lacking.push((t.clone(), vec![name.clone()])),
                }
            }
        } else if same {
            out.fields.push(one);
        } else {
            out.differ.push(name.clone());
        }
    }
    out
}

/// `set`'s `fields` for the answers; `None` while something is to be given.
fn field_arg(field: &str, how: How, value: &str) -> Option<String> {
    let value = value.trim();
    if field.is_empty() || value.is_empty() && how != How::Remove {
        return None;
    }
    Some(match how {
        How::Set => format!("{field}={value}"),
        How::Add => format!("{field}+={value}"),
        How::Take => format!("{field}-={value}"),
        How::Remove => format!("{field}="),
    })
}

/// The link types every one of `types` may have.
fn common_links(m: &Value, types: &[String]) -> Vec<String> {
    let of = |t: &String| -> Vec<String> {
        let l = crate::edit::link_types_in(m, t);
        l.into_iter().map(|(n, _)| n).collect()
    };
    let mut all = types.iter().map(of);
    let mut out = all.next().unwrap_or_default();
    for l in all {
        out.retain(|n| l.contains(n));
    }
    out
}

/// Of links from several items to one, and of the one left of them: nobody read each pair.
const TO_REVIEW: &str = " Each new link needs a review.";
const ONE_TO_REVIEW: &str = " The new link needs a review.";

/// What a link of type `link` to `to` of the items does, given how many `have` it already,
/// as HTML.
fn link_html(link: &str, to: &str, items: usize, have: usize, review: bool) -> String {
    let what = format!("{} → {}", escape(link), escape(to));
    let mut h = match items - have {
        0 => format!("<p><strong>Nothing to link</strong>: {what}."),
        1 => format!("<p><strong>1 item gets the link</strong> {what}."),
        n => format!("<p><strong>{n} items get the link</strong> {what}."),
    };
    h.push_str(&already(have));
    if review && items > have {
        h.push_str(match items {
            1 => ONE_TO_REVIEW,
            _ => TO_REVIEW,
        });
    }
    h + "</p>"
}

/// Whether links of type `link` are reviewed that are written in `project`; none: the one shown.
pub fn reviewed_type(project: Option<&str>, link: &str) -> bool {
    store().with_model(project, |m| {
        let l = m["links"].as_array();
        l.is_some_and(|l| l.iter().any(|l| l["name"] == link && l["review"] == true))
    })
}

fn already(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => " 1 has it already.".into(),
        n => format!(" {n} have it already."),
    }
}

/// What the check says after a write, as HTML; suspect links have a line of their own.
fn check_html(v: &Value) -> String {
    let mut h = String::new();
    // What a write cut off before this one left.
    if let Some(note) = v["note"].as_str() {
        h.push_str(&format!("<p class=\"turns\">{}</p>", escape(note)));
    }
    for f in v["findings"].as_array().into_iter().flatten() {
        if f["code"] != "suspect-link" {
            let m = f.as_str().or(f["message"].as_str()).unwrap_or("");
            let m = tyr_core::api::chosen::named(f["item"].as_str(), m);
            let more = match f["count"].as_u64().unwrap_or(1) {
                0 | 1 => String::new(),
                n => format!(" (and {} more)", n - 1),
            };
            h.push_str(&format!(
                "<p class=\"turns\">Check: {}{more}</p>",
                escape(&m)
            ));
        }
    }
    h
}

/// What `link` did, as HTML.
fn linked_html(v: &Value, link: &str, to: &str) -> String {
    // One item: whether it changed.
    let (links, have) = match v["changed"].as_bool() {
        Some(new) => (u64::from(new), u64::from(!new)),
        None => (
            v["links"].as_u64().unwrap_or(0),
            v["unchanged"].as_u64().unwrap_or(0),
        ),
    };
    let what = format!("{} → {}", escape(link), escape(to));
    let mut h = match links {
        0 => format!("<p><strong>Nothing was linked</strong>: {what}."),
        n => format!(
            "<p><strong>Linked {}</strong>: {what}.",
            counted(n as usize, "item", "items")
        ),
    };
    h.push_str(&already(have as usize));
    // As `tyr link` says it.
    let reviewed = v["reviewed"]
        .as_u64()
        .unwrap_or(u64::from(v["reviewed"] == true));
    if reviewed > 0 {
        let n = counted(reviewed as usize, "link", "links");
        h.push_str(&format!(" {n} reviewed: the target as it is now."));
    } else if v["unreviewed"] == true {
        h.push_str(ONE_TO_REVIEW);
    } else if v["unreviewed"].as_u64() > Some(0) {
        h.push_str(TO_REVIEW);
    }
    h + "</p>" + &check_html(v)
}

/// What `move` did, as HTML.
fn moved_html(v: &Value) -> String {
    let moved = v["moved"].as_array().cloned().unwrap_or_default();
    let n = counted(moved.len(), "item", "items");
    let Some(first) = moved.first() else {
        return String::new();
    };
    let file = escape(first["file"].as_str().unwrap_or(""));
    let mut h = match first["place"]["text"].as_str() {
        Some(p) => format!(
            "<p><strong>Moved {n}</strong> to {file}, {}.</p>",
            escape(p)
        ),
        None => format!("<p><strong>Moved {n}</strong> to {file}.</p>"),
    };
    for f in v["files_removed"].as_array().into_iter().flatten() {
        let f = escape(f.as_str().unwrap_or(""));
        h.push_str(&format!("<p>Removed {f}, which held nothing else.</p>"));
    }
    for f in v["files_empty"].as_array().into_iter().flatten() {
        let f = escape(f.as_str().unwrap_or(""));
        h.push_str(&format!("<p>{f} is empty now; it stays.</p>"));
    }
    h + &check_html(v)
}

/// What `link` or `unlink` did to the links pointed at another item, or removed, as HTML.
fn pointed_html(v: &Value, what: &str) -> String {
    use tyr_core::api::link::LinkManyResult;
    use tyr_core::api::link::asking::capital;
    let many = || serde_json::from_value::<LinkManyResult>(v.clone()).ok();
    let mut rest = json!({"note": v["note"], "findings": v["findings"]});
    let said = match crate::edit::pointed(v) {
        Some((said, _)) => {
            // Said already.
            if let Some(f) = rest["findings"].as_array_mut() {
                f.retain(|f| f["code"] != tyr_core::api::link::asking::SAID && !is_said(f));
            }
            said
        }
        None => many().map_or_else(
            || format!("removed the link {what}"),
            |r| r.said(what, None),
        ),
    };
    let said = escape(&capital(&said));
    format!("<p><strong>{said}.</strong></p>{}", check_html(&rest))
}

/// Whether a finding of one item says that its link needs a review.
fn is_said(f: &Value) -> bool {
    let said = format!("[{}]", tyr_core::api::link::asking::SAID);
    f.as_str().is_some_and(|f| f.contains(&said))
}

/// A link of the items as it is chosen: its type and target.
fn link_value(l: &Linked) -> String {
    format!("{}\t{}", l.link_type, l.target)
}

/// What is asked of the server about the links of `ids`: which they have, and, once it is all
/// given, what the change would do.
fn links_asked(ids: Vec<String>, links: Links, old: &str, to: &str) -> Option<LinksArgs> {
    if links == Links::Add || ids.is_empty() {
        return None;
    }
    let to = (links == Links::Point).then(|| to.to_string());
    let ask = (old.split_once('\t'))
        .filter(|_| to.as_ref().is_none_or(|t| !t.is_empty()))
        .map(|(ty, old)| LinkAsk {
            link_type: ty.into(),
            old: old.into(),
            to,
        });
    Some(LinksArgs { items: ids, ask })
}

/// The command that points the links of the items `l` at `to`, or removes them.
fn point_command(names: &[String], obsolete: bool, l: &Linked, to: Option<&str>) -> Word {
    let old = l.to.full_name();
    match to {
        Some(to) => {
            let cmd = link_command("link", names, obsolete, &l.link_type, to);
            words!("{} {}", cmd, option("--instead-of", &old))
        }
        None => link_command("unlink", names, obsolete, &l.link_type, &old),
    }
}

/// `tyr link` or `unlink` of several items: named by a query, since it takes one source. One that
/// doesn't speak of `obsolete` leaves those items out: said where there are some.
fn link_command(verb: &str, names: &[String], obsolete: bool, link: &str, to: &str) -> Word {
    let rest = words!("{} {}", shell_word(link), shell_word(to));
    if let [one] = names {
        return words!("tyr {verb} {} {}", shell_word(one), rest);
    }
    // In the quotes of JSON, which a query reads alike.
    let all: Vec<String> = names.iter().map(|n| json!(n).to_string()).collect();
    let too = match obsolete {
        true => " && (obsolete || !obsolete)",
        false => "",
    };
    let q = format!("key in [{}]{too}", all.join(", "));
    words!(
        "tyr {verb} {} {}",
        option("-q", &tyr_core::shell::query(&q)),
        rest
    )
}

/// The first `n` of `names`, and how many more there are.
fn some_names<S: AsRef<str>>(names: &[S], total: usize, n: usize) -> String {
    let first: Vec<&str> = names.iter().take(n).map(AsRef::as_ref).collect();
    match total.saturating_sub(first.len()) {
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    }
}

/// What `set` is given of a field, as a word of its command.
fn set_word(model: &Value, arg: &str) -> Word {
    shell_word(&crate::edit::field_given(model, arg))
}

/// The command that does what the form does, each of the items named.
fn command(verb: &str, names: &[String], rest: &Word) -> Word {
    let names = names.iter().map(|n| shell_word(n));
    let cmd: Vec<Word> = (std::iter::once(words!("tyr {verb}")).chain(names))
        .chain([rest.clone()])
        .collect();
    Word::all(&cmd)
}

/// `set`'s answer about one item in the shape of the one about several.
fn as_many(v: &Value) -> Value {
    if !v["item"].is_object() {
        return v.clone();
    }
    let name = (v["item"]["key"].as_str()).or(v["item"]["short_id"].as_str());
    let changed: Vec<Value> = (v["changed"].as_array().into_iter().flatten())
        .map(|c| {
            let mut c = c.clone();
            c["count"] = json!(1);
            c["items"] = json!([name]);
            c
        })
        .collect();
    let n = usize::from(!changed.is_empty());
    json!({"items": n, "files": n, "unchanged": 1 - n, "changed": changed,
           "suspect": v["suspect"], "checked": v["checked"], "findings": v["findings"]})
}

/// What a write did, or with `checked` would do, as HTML: how many items, each change from
/// an old value to a new one with its items, those that have it already, the links that turn
/// suspect. `word` gives a field's value as it is shown.
fn answer_html(v: &Value, word: &dyn Fn(&str, &str) -> String) -> String {
    changed_html(v, "", word)
}

/// [`answer_html`] of a write, of the field shown as `field`.
fn changed_html(v: &Value, field: &str, word: &dyn Fn(&str, &str) -> String) -> String {
    let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
    let checked = v["checked"] == true;
    let (items, files) = (n("items"), counted(n("files"), "file", "files"));
    let mut h = match (items, checked) {
        (0, _) => "<p><strong>Nothing to change.</strong>".to_string(),
        (1, true) => format!("<p><strong>1 item changes</strong> in {files}."),
        (_, true) => format!("<p><strong>{items} items change</strong> in {files}."),
        _ => format!(
            "<p><strong>Changed {}</strong> in {files}.",
            counted(items, "item", "items")
        ),
    };
    h.push_str(&already(n("unchanged")));
    let changed: Vec<&Value> = v["changed"].as_array().into_iter().flatten().collect();
    let turn = match (n("suspect"), checked) {
        (0, _) => String::new(),
        (1, true) => "1 reviewed link turns suspect.".to_string(),
        (1, false) => "1 reviewed link turned suspect.".to_string(),
        (k, true) => format!("{k} reviewed links turn suspect."),
        (k, false) => format!("{k} reviewed links turned suspect."),
    };
    if !turn.is_empty() {
        h.push_str(&format!(" <span class=\"turns\">{turn}</span>"));
    }
    if !checked && !changed.is_empty() {
        h.push_str(&format!(" {} before and now:", escape(field)));
    }
    h.push_str("</p>");
    if !changed.is_empty() {
        h.push_str("<ul class=\"changes\">");
        for c in &changed {
            let name = c["name"].as_str().unwrap_or("");
            let side = |k: &str| match c[k].as_str() {
                Some(x) => format!("<span>{}</span>", escape(&word(name, x))),
                None => "<span class=\"muted\">no value</span>".to_string(),
            };
            let names: Vec<&str> = (c["items"].as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .collect();
            let count = c["count"].as_u64().unwrap_or(0) as usize;
            h.push_str(&format!(
                "<li>{} → {} <span class=\"count\">{count}</span> <span class=\"muted\">{}</span></li>",
                side("old"),
                side("new"),
                escape(&some_names(&names, count, 3))
            ));
        }
        h.push_str("</ul>");
    }
    if n("more") > 0 {
        h.push_str(&format!("<p>and {} more changes</p>", n("more")));
    }
    h + &check_html(v)
}

/// What is asked of the server: the items with their hashes as shown, and the change.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    ids: Vec<String>,
    hashes: Vec<String>,
    arg: String,
}

impl Asked {
    fn args(&self, check: bool) -> Value {
        json!({"items": self.ids, "fields": [self.arg], "expected": self.hashes, "check": check})
    }

    /// Whether `now` asks for the same change of the same items.
    fn same(&self, now: &Asked) -> bool {
        self.ids == now.ids && self.arg == now.arg
    }
}

/// The items of the form that are in the project: id, name, type and hash.
type Rows = Vec<(String, String, String, String)>;

/// Said when an item was changed by somebody else after its change was shown.
const ANEW: &str =
    "An item changed meanwhile. What would change now is shown again: look, then press the button.";

/// Why a change was refused because of what is in the project now, in the core's words, which
/// name the item or file, and what to do; `shown`: what it would change is shown again.
fn refused(why: &str, shown: bool) -> String {
    let what = match shown {
        true => "What would change now is shown again: look, then press the button.",
        false => "Look at what is shown, then press the button again.",
    };
    format!("{}. {what}", why.trim_end_matches('.'))
}

/// Below the search box: the form, or the line that says one is not finished.
pub fn view() -> AnyView {
    let s = store();
    let c = state();
    // Another project's form is put aside: its draft waits there.
    crate::effects::effect(move || {
        let p = s.route.with(|r| r.project.clone());
        if c.ids.with_untracked(Option::is_some) && c.project.with_value(|x| *x != p) {
            c.put_aside();
        }
    });
    let open_now = crate::effects::memo(move || c.ids.with(Option::is_some));
    part(move || match open_now.get() {
        true => untrack(form),
        false => unfinished(),
    })
}

/// A line for each form left with a reload, or by another window.
fn unfinished() -> AnyView {
    drafts::follow();
    let project = store().route.with(|r| r.project.clone());
    if !crate::edit::writable() {
        return ().into_any();
    }
    (drafts::all(&project, &Of::Many.key()).into_iter())
        .filter_map(|l| Some((l.place, serde_json::from_str(&l.draft.text).ok()?)))
        .map(|(place, k): (String, Kept)| {
            let what = format!("Change {}", counted(k.ids.len(), "item", "items"));
            let sure = RwSignal::new(false);
            let at = place.clone();
            view! {
                <p class="notice left-form">{format!("{what}: not finished, what you gave is kept.")}
                    <button class="sm" on:click=move |_| { drafts::take(&at); open(k.ids.clone()); }>"Continue"</button>
                    <button class="sm ghost" on:click=move |_| match sure.get_untracked() {
                        true => { drafts::discard(&place); crate::keyboard::after(&["#search-results"]); }
                        false => sure.set(true),
                    }>{part(move || if sure.get() { "Really drop it" } else { "Drop it" })}</button></p>
            }
        })
        .collect_view()
        .into_any()
}

fn form() -> AnyView {
    let s = store();
    let c = state();
    // The items as the index has them; none while it is being read.
    let rows = crate::effects::memo(move || -> Rows {
        c.ids.with(|ids| {
            s.index.with(|i| {
                (ids.iter().flatten().filter_map(|id| i.find(id)))
                    .map(|r| (r.id.clone(), r.name(), r.ty.clone(), r.hash.clone()))
                    .collect()
            })
        })
    });
    let names = crate::effects::memo(move || {
        rows.with(|r| r.iter().map(|r| r.1.clone()).collect::<Vec<_>>())
    });
    let obsolete = move || {
        rows.with(|r| {
            s.index
                .with_untracked(|i| (r.iter().filter_map(|r| i.find(&r.0))).any(|r| r.obsolete))
        })
    };
    // The types, each with its items' names.
    let types = crate::effects::memo(move || {
        let mut t: BTreeMap<String, Vec<String>> = BTreeMap::new();
        rows.with(|r| {
            for (_, name, ty, _) in r {
                t.entry(ty.clone()).or_default().push(name.clone());
            }
        });
        t
    });
    let common = Memo::new(move |_| {
        let types: Vec<String> = types.with(|t| t.keys().cloned().collect());
        s.model.with(|m| common_fields(m, &types))
    });
    let ty = move || types.with_untracked(|t| t.keys().next().cloned().unwrap_or_default());
    let title = move || format!("Change {}", counted(rows.with(Vec::len), "item", "items"));
    let asked = crate::effects::memo(move || {
        if c.mode.get() != Mode::Set {
            return None;
        }
        let arg = c
            .value
            .with(|v| c.field.with(|f| field_arg(f, c.how.get(), v)))?;
        // Not offered for these items: what was given waits until they can have it.
        common.with(|x| {
            x.fields
                .iter()
                .find(|x| c.field.with(|f| *f == x.name))
                .map(|_| ())
        })?;
        rows.with(|r| {
            (!r.is_empty()).then(|| Asked {
                ids: r.iter().map(|r| r.0.clone()).collect(),
                hashes: r.iter().map(|r| r.3.clone()).collect(),
                arg,
            })
        })
    });
    // What would change, looked at again when the answers, the items or the project change.
    let look = RwSignal::new(None::<(Asked, Result<Value, ApiError>)>);
    let again = RwSignal::new(0u32);
    let looks = crate::latest::Latest::of_view();
    let last = StoredValue::new(None::<Asked>);
    // A refusal named what changed before the change was heard of.
    let told = StoredValue::new(false);
    crate::effects::effect(move || {
        let _ = (s.rev.get(), again.get());
        let Some(a) = asked.get() else {
            looks.forget();
            last.set_value(None);
            return look.set(None);
        };
        let was = last.with_value(Clone::clone);
        last.set_value(Some(a.clone()));
        let same = was.as_ref().is_some_and(|w| w.same(&a));
        if !same {
            // Given anew: no longer what was there before.
            if was.is_some() {
                c.restored.set(false);
            }
            c.said.set(String::new());
            c.done.set(None);
        } else if was.is_some_and(|w| w.hashes != a.hashes)
            // Not over why it was refused, which says more.
            && !told.try_update_value(std::mem::take).unwrap_or(false)
            && look.with_untracked(|l| matches!(l, Some((_, Ok(_)))))
        {
            c.said.set(ANEW.into());
        }
        // Typing rests first.
        let wait = if same { 0 } else { 200 };
        looks.read(wait, "set", Some(a.args(true)), move |r| {
            look.set(Some((a, r.map(|v| as_many(&v)))));
        });
    });
    // What is shown is about what is given now, with something to write.
    let ready = crate::effects::memo(move || {
        let now = asked.get()?;
        look.with(|l| match l {
            Some((a, Ok(v))) if *a == now => v["items"].as_u64().filter(|n| *n > 0),
            _ => None,
        })
    });
    let waiting = move || {
        asked.with(|now| now.is_some() && look.with(|l| l.as_ref().map(|(a, _)| a) != now.as_ref()))
    };
    // What is given is kept until it is written or cancelled.
    crate::effects::effect(move || {
        let Some(ids) = c.ids.get() else { return };
        let k = Kept {
            ids,
            field: c.field.get(),
            how: c.how.get(),
            value: c.value.get(),
            mode: c.mode.get(),
            links: c.links.get(),
            old: c.old.get(),
            link: c.link.get(),
            to: c.to.get(),
            item: c.to.with(|t| crate::finder::known(t)),
            path: c.path.get(),
        };
        c.leave.stay();
        let p = c.project.get_value();
        match (c.typed(), serde_json::to_string(&k)) {
            (true, Ok(text)) => drafts::keep(&p, &Of::Many, "", &text),
            _ => drafts::drop(&p, &Of::Many),
        }
    });
    let adds = move || c.mode.get() == Mode::Link && c.links.get() == Links::Add;
    // Their links, and what pointing or removing some of them would do.
    let looking = Looking::new(crate::effects::memo(move || {
        if c.mode.get() != Mode::Link {
            return None;
        }
        let ids = rows.with(|r| r.iter().map(|r| r.0.clone()).collect());
        c.old
            .with(|old| c.to.with(|to| links_asked(ids, c.links.get(), old, to)))
    }));
    let old = crate::effects::memo(move || {
        let l = looking.links().and_then(Result::ok).unwrap_or_default();
        c.old.with(|o| l.into_iter().find(|l| link_value(l) == *o))
    });
    // The link given: how many items there are, and how many have it already.
    let linking = crate::effects::memo(move || {
        let (link, to) = (c.link.get(), c.to.get());
        if !adds() || link.is_empty() || to.is_empty() {
            return None;
        }
        rows.with(|r| {
            s.index.with(|i| {
                let has = |id: &String| {
                    i.find(id).is_some_and(|r| {
                        r.links.iter().any(|l| {
                            l.ty == link
                                && match &l.project {
                                    Some(p) => to == format!("{p}:{}", l.target),
                                    None => to == l.target,
                                }
                        })
                    })
                };
                let have = r.iter().filter(|r| has(&r.0)).count();
                (!r.is_empty()).then_some((r.len(), have))
            })
        })
    });
    let itself =
        crate::effects::memo(move || c.to.with(|t| rows.with(|r| r.iter().any(|r| r.0 == *t))));
    let to_name = move || {
        c.to.with(|t| crate::finder::known(t).map_or(t.clone(), |i| crate::finder::name(&i)))
    };
    // How many items the main button writes; it is off without.
    let writes = crate::effects::memo(move || match c.mode.get() {
        Mode::Set => ready.get().map(|n| n as usize),
        Mode::Link if !adds() => looking.ready().map(|l| l.links),
        Mode::Link => (linking.get())
            .filter(|(n, have)| n > have && !itself.get())
            .map(|(n, have)| n - have),
        Mode::Move => None,
    });
    // Another answer: what was said of the one before goes.
    crate::effects::effect(move || {
        let _ = (c.mode.get(), c.link.get(), c.links.get());
        let given = c.old.with(|o| !o.is_empty()) | c.to.with(|t| !t.is_empty());
        if c.mode.get_untracked() == Mode::Link && given {
            c.done.set(None);
            c.said.set(String::new());
        }
    });
    let go = move || {
        if c.busy.get_untracked() || writes.get_untracked().is_none() {
            return;
        }
        let set = asked.get_untracked();
        let moves = set.is_none() && !untrack(adds);
        let call = match moves.then(|| looking.call(&untrack(to_name))) {
            Some(None) => return,
            Some(Some(Err(why))) => return c.said.set(why),
            Some(Some(Ok(look))) => Some(look),
            None => None,
        };
        let what = old.get_untracked().map(|l| l.to.full_name());
        let many = rows.with_untracked(|r| r.len() > 1);
        let (op, args, word) = match (&set, call) {
            (Some(a), _) => ("set", a.args(false), "Changed"),
            (_, Some(look)) => {
                let word = match (c.links.get_untracked(), many) {
                    (Links::Remove, true) => "Removed the link from",
                    (Links::Remove, false) => "Removed the link",
                    _ => "Pointed",
                };
                (crate::pointing::op(&look), look.args, word)
            }
            _ => {
                let (ids, hashes): (Vec<String>, Vec<String>) =
                    rows.with_untracked(|r| r.iter().map(|r| (r.0.clone(), r.3.clone())).unzip());
                // Chosen for many at once: nobody read each pair, also of the one left of them.
                let a = json!({"from": ids, "to": [c.to.get_untracked()], "unreviewed": true,
                               "link_type": c.link.get_untracked(), "expected": hashes});
                ("link", a, "Linked")
            }
        };
        let mine = c.turn.get_value();
        let project = c.project.get_value();
        let sent = drafts::mine(&project, &Of::Many);
        c.busy.set(true);
        c.said.set(String::new());
        write_in_form(op, args, word, move |r| {
            if r.is_ok() {
                drafts::saved(&project, &Of::Many, sent.as_ref());
            }
            // Closed meanwhile, or another form: it stays as it is.
            if c.turn.get_value() != mine {
                if let Err(e) = r {
                    store().toast(e.message, true);
                }
                return;
            }
            c.busy.set(false);
            match r {
                Ok(v) => {
                    // The items stay for the next change.
                    match set.is_some() {
                        true => {
                            c.value.set(String::new());
                            c.how.set(How::Set);
                            c.done.set(Some(as_many(&v)));
                        }
                        false if moves => {
                            let v = json!({"said": pointed_html(&v, &what.unwrap_or_default())});
                            c.to.set(String::new());
                            c.old.set(String::new());
                            c.done.set(Some(v));
                        }
                        false => {
                            let mut v = v;
                            v["to_name"] = json!(untrack(to_name));
                            v["link_type"] = json!(c.link.get_untracked());
                            c.to.set(String::new());
                            c.done.set(Some(v));
                        }
                    }
                    c.restored.set(false);
                    focus_after();
                }
                Err(e) if e.kind == "conflict" => {
                    c.said.set(refused(&e.message, set.is_some() || moves));
                    looking.again();
                    let _ = told.try_set_value(asked.try_get_untracked().is_some_and(|a| a == set));
                    let _ = again.try_update(|n| *n += 1);
                    focus_after();
                }
                Err(e) => {
                    c.said.set(e.message);
                    focus_after();
                }
            }
        });
    };
    let go = Callback::new(move |()| go());
    let leave_out = Callback::new(move |ty: String| {
        let left: Vec<String> = rows
            .with_untracked(|r| (r.iter().filter(|r| r.2 != ty).map(|r| r.0.clone())).collect());
        let chosen = store().search.selected;
        let same = c
            .ids
            .with_untracked(|i| same_items(i.as_deref(), &chosen.get_untracked()));
        if same {
            chosen.set(left.iter().cloned().collect());
        }
        c.ids.set(Some(left));
        focus_first();
    });
    view! {
        <div class="edit-form change-form" data-form=Of::Many.key() role="group" aria-label=title aria-busy=move || c.busy.get().to_string()
            // Sent: what is given now would be lost.
            on:beforeinput=move |ev| if c.busy.get_untracked() { ev.prevent_default(); }
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                if c.busy.get_untracked() && ev.key() != "Tab" { ev.prevent_default(); return; }
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    close();
                } else {
                    // Not the box a choice is filtered in: Enter picks there.
                    let in_text = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
                        .is_some_and(|e| matches!(e.closest(".choice"), Ok(None)));
                    if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key() || in_text) { ev.prevent_default(); go.run(()); }
                }
            }>
            <h4>{part(title)}</h4>
            {items_line(names)}
            {part(move || {
                let ids: Vec<String> = rows.with(|r| r.iter().map(|r| r.0.clone()).collect());
                let n = (s.search.results).with(|r| r.in_fields(Some(&ids)));
                (n > 0).then(|| view! {
                    <p class="muted">{format!("{n} of them found by their fields only.")}</p>
                }.into_any())
            })}
            {others_chosen(rows)}
            {part(move || c.restored.get().then(|| view! { <p class="notice">"What you gave before is back."</p> }))}
            <div class="seg" role="group" aria-label="What to do with them">
                {[(Mode::Set, "Set a field"), (Mode::Link, "Links"), (Mode::Move, "Move")].map(|(m, w)| view! {
                    <button type="button" class:active=move || c.mode.get() == m aria-pressed=move || (c.mode.get() == m).to_string()
                        on:click=move |_| if c.mode.get_untracked() != m { c.done.set(None); c.said.set(String::new()); c.mode.set(m); }>{w}</button>
                })}
            </div>
            {part(move || match c.mode.get() {
                Mode::Set => view! {
                    {field_rows(common, Callback::new(move |()| ty()))}
                }.into_any(),
                Mode::Link => links_rows(types, looking, old),
                Mode::Move => move_rows(rows),
            })}
            <div class="answer" role="status">
                {part(move || Some(c.said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text">{crate::shell::said(&e)}</p> }))}
                {part(move || {
                    let ty = TypeOf::own(&ty());
                    let word = |f: &str, v: &str| crate::words::value_text(&ty, f, &Value::from(v));
                    if let Some(v) = c.done.get() {
                        if let Some(h) = v["said"].as_str() {
                            return view! { <div class="done" inner_html=h.to_string()></div> }.into_any();
                        }
                        let link = v["link_type"].as_str().zip(v["to_name"].as_str());
                        if let Some(h) = link.map(|(l, t)| linked_html(&v, l, t)).or_else(|| v["moved"].is_array().then(|| moved_html(&v))) {
                            return view! { <div class="done" inner_html=h></div> }.into_any();
                        }
                        let field = crate::words::column_text(v["changed"][0]["name"].as_str().unwrap_or(""));
                        return view! { <div class="done" inner_html=changed_html(&v, &field, &word)></div> }.into_any();
                    }
                    if let Some((n, have)) = linking.get() {
                        if itself.get() {
                            return view! { <p class="error-text">{format!("{} is one of these items: choose another target.", to_name())}</p> }.into_any();
                        }
                        return view! { <div inner_html=link_html(&c.link.get(), &to_name(), n, have, reviewed_type(None, &c.link.get()))></div> }.into_any();
                    }
                    if c.mode.get() == Mode::Link {
                        return looking.view();
                    }
                    look.with(|l| match l {
                        Some((_, Ok(v))) => view! { <div class:old=waiting inner_html=answer_html(v, &word)></div> }.into_any(),
                        // A stale index: the event that brings the change asks again.
                        Some((_, Err(e))) if e.kind == "conflict" => crate::shell::loading("Looking…").into_any(),
                        Some((_, Err(e))) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                        None if asked.with(Option::is_some) => crate::shell::loading("Looking…").into_any(),
                        None => ().into_any(),
                    })
                })}
            </div>
            {part(move || (c.mode.get() == Mode::Set).then(|| lacking_lines(&common.get(), types, leave_out)))}
            {part(move || writes.get().map(|_| names.with(|n| crate::effects::command_view(Some(match asked.get() {
                    Some(a) => command("set", n, &s.model.with_untracked(|m| set_word(m, &a.arg))),
                    None => match old.get().filter(|_| !adds()) {
                        Some(l) => {
                            let to = (c.links.get() == Links::Point).then(to_name);
                            point_command(n, obsolete(), &l, to.as_deref())
                        }
                        None => {
                            let cmd = link_command("link", n, obsolete(), &c.link.get(), &to_name());
                            // Of several, `tyr link` records none by itself.
                            if n.len() == 1 { words!("{} --unreviewed", cmd) } else { cmd }
                        }
                    },
                }), true))))}
            // Move has buttons of its own.
            <div class="form-actions" hidden=move || c.mode.get() == Mode::Move && crate::moving::many_open()>
                <button type="button" class="primary" hidden=move || c.mode.get() == Mode::Move aria-keyshortcuts="Control+Enter" title="Write it (Ctrl+Enter)"
                    aria-disabled=move || c.busy.get().then_some("true") disabled=move || !c.busy.get() && writes.get().is_none() aria-busy=move || c.busy.get().to_string()
                    on:click=move |_| go.run(())>{part(move || c.busy.get().then(crate::icons::spinner))}
                    {part(move || {
                        let (verb, what) = match (c.mode.get(), c.links.get()) {
                            (Mode::Link, Links::Add) => ("Link", ["item", "items"]),
                            (Mode::Link, Links::Point) => ("Point", ["link", "links"]),
                            (Mode::Link, Links::Remove) => ("Remove", ["link", "links"]),
                            _ => ("Set", ["item", "items"]),
                        };
                        match writes.get() {
                            Some(n) => format!("{verb} {}", counted(n, what[0], what[1])),
                            None => verb.to_string(),
                        }
                    })}</button>
                <button type="button" disabled=move || c.busy.get() on:click=move |_| close()>{part(move || if c.done.with(Option::is_some) { "Close" } else { "Cancel" })}</button>
                {note()}
                {part(move || waiting().then(|| crate::shell::loading("Looking…")))}
            </div>
        </div>
    }
    .into_any()
}

/// Whether the form's items `ids` are those chosen now.
fn same_items(ids: Option<&[String]>, chosen: &HashSet<String>) -> bool {
    ids.is_some_and(|i| i.len() == chosen.len() && i.iter().all(|i| chosen.contains(i)))
}

/// Which items the form is about: some, and all of them on asking. Those deleted since are
/// left out, and counted.
fn items_line(names: Memo<Vec<String>>) -> AnyView {
    let c = state();
    let gone = crate::effects::memo(move || {
        let had = c.ids.with(|i| i.as_ref().map_or(0, Vec::len));
        names.with(|n| {
            if n.is_empty() {
                0
            } else {
                had.saturating_sub(n.len())
            }
        })
    });
    view! {
        {part(move || names.with(|n| match n.len() {
            0..=5 => view! { <p class="muted">{n.join(", ")}</p> }.into_any(),
            k => view! {
                <details class="of-items"><summary>{some_names(n, k, 5)}</summary><p>{n.join(", ")}</p></details>
            }.into_any(),
        }))}
        {part(move || Some(gone.get()).filter(|n| *n > 0).map(|n| view! {
            <p class="notice">{format!("{} deleted meanwhile, and left out.", counted(n, "item was", "items were"))}</p>
        }))}
    }
    .into_any()
}

/// Said when other items are chosen in the matches than the form is about.
fn others_chosen(rows: Memo<Rows>) -> AnyView {
    let chosen = store().search.selected;
    let now = crate::effects::memo(move || {
        // Those deleted since are chosen no more either.
        let ids: Vec<String> = rows.with(|r| r.iter().map(|r| r.0.clone()).collect());
        chosen.with(|x| (!ids.is_empty() && !same_items(Some(&ids), x)).then_some(x.len()))
    });
    part(move || {
        now.get().map(|n| {
            let said = match n {
                0 => "This form keeps its items, though none is chosen in the matches now.".to_string(),
                n => format!(
                    "This form keeps its items, though the matches now have {} chosen.",
                    counted(n, "item", "items")
                ),
            };
            view! {
                <p class="notice others">{said}
                    {(n > 0).then(|| view! { <button type="button" class="sm" on:click=move |_| open_chosen()>"Change the chosen ones instead"</button> })}
                </p>
            }
        })
    })
}

/// What to do with their links, and the questions that asks.
fn links_rows(
    types: Memo<BTreeMap<String, Vec<String>>>,
    looking: Looking,
    old: Memo<Option<Linked>>,
) -> AnyView {
    let c = state();
    const ALL: [(Links, &str); 3] = [
        (Links::Add, "Add a link"),
        (Links::Point, "Point at another item"),
        (Links::Remove, "Remove"),
    ];
    view! {
        <div class="change-rows">
            <label>"Do"<select class="links-do" on:change=move |ev| {
                let k = event_target_value(&ev);
                if let Some((l, _)) = ALL.iter().find(|(l, _)| format!("{l:?}") == k) {
                    c.done.set(None);
                    c.said.set(String::new());
                    c.old.set(String::new());
                    c.to.set(String::new());
                    c.links.set(*l);
                }
            }>
                {ALL.iter().map(|(l, w)| {
                    let l = *l;
                    view! { <option value=format!("{l:?}") selected=move || c.links.get() == l>{*w}</option> }
                }).collect_view()}
            </select></label>
            {part(move || (c.links.get() != Links::Add).then(|| old_rows(types, looking, old)))}
        </div>
        {part(move || (c.links.get() == Links::Add).then(|| link_rows(types)))}
    }
    .into_any()
}

/// Which of the links the items have, each with how many of them have it, and where to.
fn old_rows(
    types: Memo<BTreeMap<String, Vec<String>>>,
    looking: Looking,
    old: Memo<Option<Linked>>,
) -> AnyView {
    let c = state();
    let all = crate::effects::memo(move || {
        let n = types.with(|t| t.values().map(Vec::len).sum());
        let row = |l: &Linked| {
            let shown = format!("{}  {}", l.of(n), l.shown());
            Choice {
                written: None,
                ..Choice::new(&link_value(l), shown)
            }
        };
        Some((looking.links()?).map(|all| all.iter().map(row).collect::<Vec<_>>()))
    });
    let pick = Callback::new(move |o: String| {
        if c.old.with_untracked(|x| *x != o) {
            c.to.set(String::new());
            c.old.set(o);
        }
    });
    // Only what every item that has the link may link to, and not where it leads now.
    let ask = crate::effects::memo(move || match old.get() {
        Some(l) => tyr_core::api::wire::FindArgs {
            from: l.types,
            link: Some(l.link_type),
            now: Some(l.target),
            ..Default::default()
        },
        None => Default::default(),
    });
    let picked = Callback::new(move |(i, _): (tyr_core::api::ItemSummary, String)| {
        c.to.set(crate::finder::value(&i));
    });
    let asks_to =
        crate::effects::memo(move || c.links.get() == Links::Point && old.with(Option::is_some));
    view! {
        {part(move || all.with(|a| match a {
            None => crate::shell::loading("Looking…").into_any(),
            Some(Err(e)) => crate::pointing::refused(e),
            Some(Ok(a)) if a.is_empty() => view! { <p class="muted">"These items have no links of their own."</p> }.into_any(),
            Some(Ok(a)) => view! {
                <div class="field-choice wide">"Links"{choice_box("Links".into(), a.clone(), c.old.into(), Some("Choose a link…"), Some("change-links".into()), pick)}</div>
            }.into_any(),
        }))}
        {part(move || asks_to.get().then(|| view! {
            <div class="field-choice">"Point them at"{crate::finder::target_box("Point them at", ask.into(), c.to.into(), picked)}</div>
        }.into_any()))}
    }
    .into_any()
}

/// The link's type and its target.
fn link_rows(types: Memo<BTreeMap<String, Vec<String>>>) -> AnyView {
    let c = state();
    let names = crate::effects::memo(move || {
        let types: Vec<String> = types.with(|t| t.keys().cloned().collect());
        store().model.with(|m| common_links(m, &types))
    });
    // One type is chosen from the start.
    crate::effects::effect(move || {
        let first = names.with(|n| match n.contains(&c.link.get_untracked()) {
            true => None,
            false => Some(n.first().cloned().unwrap_or_default()),
        });
        if let Some(f) = first {
            c.link.set(f);
            c.to.set(String::new());
        }
    });
    let ask = crate::effects::memo(move || tyr_core::api::wire::FindArgs {
        from: types.with(|t| t.keys().cloned().collect()),
        link: Some(c.link.get()),
        ..Default::default()
    });
    let picked = Callback::new(move |(i, _): (tyr_core::api::ItemSummary, String)| {
        c.to.set(crate::finder::value(&i));
    });
    part(move || {
        names.with(|n| match n.is_empty() {
            true => view! { <p class="muted">"The model has no link type that all these items may have."</p> }.into_any(),
            false => view! {
                <div class="change-rows">
                    <label>"Link"<select on:change=move |ev| { c.link.set(event_target_value(&ev)); c.to.set(String::new()); }>
                        {n.iter().map(|n| {
                            let (v, me) = (n.clone(), n.clone());
                            view! { <option value=v selected=move || c.link.with(|l| *l == me)>{n.clone()}</option> }
                        }).collect_view()}
                    </select></label>
                    <div class="field-choice">"To"{crate::finder::target_box("To", ask.into(), c.to.into(), picked)}</div>
                </div>
            }.into_any(),
        })
    })
}

/// Move's form for these items, asked for again when the form is about others.
fn move_rows(rows: Memo<Rows>) -> AnyView {
    let c = state();
    let ids = move || rows.with_untracked(|r| r.iter().map(|r| r.0.clone()).collect::<Vec<_>>());
    let ask = move || crate::moving::ask_many(&ids(), &c.path.get_untracked());
    crate::effects::effect(move || {
        let _ = c.ids.with(Option::is_some);
        let ids = ids();
        // As it was before another perspective, also when they have been moved.
        let done = c.done.with_untracked(Option::is_some);
        if !ids.is_empty() && !done && !crate::moving::is_moving_many(&ids) {
            ask();
        }
    });
    crate::effects::effect(move || {
        if let Some((path, _)) = crate::moving::many_given() {
            c.path.set(path);
        }
    });
    on_cleanup(|| {
        // Another way of changing them, not another perspective.
        if state()
            .mode
            .try_get_untracked()
            .is_some_and(|m| m != Mode::Move)
        {
            crate::moving::leave_many();
        }
    });
    let name = crate::effects::memo(move || rows.with(|r| counted(r.len(), "item", "items")));
    // Not drawn again with each choice in it.
    let open = crate::effects::memo(crate::moving::many_open);
    part(move || match open.get() {
        true => crate::moving::form(name.into()),
        false => {
            let (note, word) = match c.done.with(Option::is_some) {
                true => ("", "Move them again…"),
                // Another item's Move… has taken its place, or the file is being read.
                false => (
                    "Move… of another item ended the choice of a place here. ",
                    "Choose the place…",
                ),
            };
            view! { <p class="muted">{crate::moving::one_open().then_some(note)}<button type="button" class="sm" on:click=move |_| { c.done.set(None); ask(); }>{word}</button></p> }.into_any()
        }
    })
}

/// Field, what to do with it, and the value.
fn field_rows(common: Memo<Common>, ty: Callback<(), String>) -> AnyView {
    let c = state();
    let spec = crate::effects::memo(move || {
        let f = c.field.get();
        common.with(|x| x.fields.iter().find(|x| x.name == f).cloned())
    });
    // A choice made anew: another field's value is none of this one.
    let pick = Callback::new(move |f: String| {
        if c.field.with_untracked(|x| *x != f) {
            c.value.set(String::new());
            c.how.set(How::Set);
            c.field.set(f);
        }
    });
    let hows = move || {
        let many = spec.with(|f| f.as_ref().map(|f| f.multiple))?;
        let all: &[(How, &str)] = match many {
            true => &[
                (How::Set, "Replace by"),
                (How::Add, "Add"),
                (How::Take, "Take away"),
                (How::Remove, "Remove all"),
            ],
            false => &[(How::Set, "Set to"), (How::Remove, "Remove the value")],
        };
        Some(view! {
            <label>"Do"<select on:change=move |ev| {
                let k = event_target_value(&ev);
                if let Some((h, _)) = all.iter().find(|(h, _)| format!("{h:?}") == k) { c.how.set(*h); }
            }>
                {all.iter().map(|(h, w)| {
                    let h = *h;
                    view! { <option value=format!("{h:?}") selected=move || c.how.get() == h>{*w}</option> }
                }).collect_view()}
            </select></label>
        })
    };
    let value = crate::effects::memo(move || spec.get().filter(|_| c.how.get() != How::Remove));
    view! {
        <div class="change-rows">
            {part(move || common.with(|x| {
                let ty = TypeOf::own(&ty.run(()));
                let names: Vec<Choice> = (x.fields.iter())
                    .map(|f| Choice::new(&f.name, crate::words::name_text(&ty, &f.name)))
                    .collect();
                match names.is_empty() {
                    true => view! { <p class="muted">"These items have no field that several can be given at once."</p> }.into_any(),
                    false => view! {
                        <div class="field-choice">"Field"{choice_box("Field".into(), names, c.field.into(), Some("Choose a field…"), Some("change-field".into()), pick)}</div>
                    }.into_any(),
                }
            }))}
            {part(hows)}
            {part(move || value.get().map(|f| field_input(&TypeOf::own(&ty.run(())), &f, c.value)))}
        </div>
    }
    .into_any()
}

/// Why some fields are not offered, with a way out for each type that lacks them.
fn lacking_lines(
    x: &Common,
    types: Memo<BTreeMap<String, Vec<String>>>,
    leave_out: Callback<String>,
) -> AnyView {
    let mut out: Vec<AnyView> = (x.lacking.iter())
        .map(|(t, fields)| {
            let names = types.with(|m| m.get(t).cloned().unwrap_or_default());
            let fields: Vec<String> = (fields.iter())
                .map(|f| crate::words::column_text(f))
                .collect();
            let said = format!(
                "Not offered: {}. {} no such field ({}).",
                fields.join(", "),
                match names.len() {
                    1 => format!("1 item of type {t} has"),
                    n => format!("{n} items of type {t} have"),
                },
                some_names(&names, names.len(), 3)
            );
            let t = t.clone();
            view! {
                <p class="muted lacks">{said}
                    <button type="button" class="sm" on:click=move |_| leave_out.run(t.clone())>"Leave these out"</button></p>
            }
            .into_any()
        })
        .collect();
    if !x.differ.is_empty() {
        let said = format!(
            "Not offered, since the items' types define them differently: {}.",
            (x.differ.iter())
                .map(|f| crate::words::column_text(f))
                .collect::<Vec<_>>()
                .join(", ")
        );
        out.push(view! { <p class="muted lacks">{said}</p> }.into_any());
    }
    out.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(t: &[&str]) -> Vec<String> {
        t.iter().map(|t| t.to_string()).collect()
    }

    /// <tyr-item id="44df45c2-783b-4907-8d34-800cb03c97e6" type="unittest">
    /// A change refused because the project changed says why in the core's words, which name
    /// the item or file, and what to do next. What a change of the items says does not take
    /// their place.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_refused_change_names_what_changed() {
        assert_eq!(
            refused("reqs/a.md changed meanwhile; nothing was changed", true),
            "reqs/a.md changed meanwhile; nothing was changed. \
             What would change now is shown again: look, then press the button."
        );
        assert!(refused("K-1 has changed.", false).starts_with("K-1 has changed. Look at"));
        let code = include_str!("change.rs");
        let code = &code[..code.find("\n#[cfg(test)]\nmod tests").unwrap()];
        assert!(code.contains("c.said.set(refused(&e.message, set.is_some() || moves));"));
        let anew = code.find("c.said.set(ANEW.into())").unwrap();
        assert!(code[anew - 250..anew].contains("&& !told.try_update_value(std::mem::take)"));
        assert!(code.contains("told.try_set_value(asked.try_get_untracked()"));
        // Nor in the form of a chapter.
        let form = include_str!("chapters/form.rs");
        let what = form.find("\"The chapter changed meanwhile: ").unwrap();
        assert!(form[what - 150..what].contains("state.said.with_untracked(String::is_empty)"));
    }

    /// <tyr-item id="1c9d8a52-6f0e-4d3b-9b61-5a7e2f4c8d13" type="unittest">
    /// For items of several types the fields offered are those every type has the same way,
    /// an enum with the values all of them take; never the key, a unique, a derived or a
    /// long field. A field only some have is named with the type that lacks it, one defined
    /// differently by its name.
    /// <tyr-link type="verifies" target="12954266-19b4-4c7a-9fa6-4eebe2567ff7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fields_common_to_the_types() {
        let m = json!({"items": [
            {"name": "req", "fields": [
                {"name": "key", "type": "rkey", "unique": true},
                {"name": "status", "type": "enum", "values": ["draft", "in_review", "done"]},
                {"name": "tags", "type": "enum", "values": ["heat"], "multiple": true},
                {"name": "ticket", "type": "string", "unique": true},
                {"name": "note", "type": "markdown"},
                {"name": "path", "type": "string", "derive": "{key}"},
                {"name": "limit", "type": "int"},
                {"name": "owner", "type": "string"},
            ]},
            {"name": "spec", "fields": [
                {"name": "ticket", "type": "string"},
                {"name": "status", "type": "enum", "values": ["draft", "done"]},
                {"name": "limit", "type": "string"},
                {"name": "owner", "type": "string"},
            ]},
        ]});
        let names =
            |c: &Common| -> Vec<String> { c.fields.iter().map(|f| f.name.clone()).collect() };
        let one = common_fields(&m, &types(&["req"]));
        assert_eq!(names(&one), ["status", "tags", "limit", "owner"]);
        assert!(one.lacking.is_empty() && one.differ.is_empty());
        let two = common_fields(&m, &types(&["req", "spec"]));
        assert_eq!(names(&two), ["status", "owner"]);
        assert_eq!(two.fields[0].values, ["draft", "done"]);
        assert_eq!(two.lacking, [("spec".to_string(), types(&["tags"]))]);
        assert_eq!(two.differ, ["limit", "ticket"]);
    }

    /// <tyr-item id="2e7b4c90-1d5a-4a86-8c3f-90b6d1e7a245" type="unittest">
    /// What is asked of `set` replaces, adds, takes away or removes, and nothing while no
    /// value is given; the preview and the write send the same items with the hashes shown, and
    /// what was said of them is not said of as many other items, or of another change;
    /// the command names every one of many items.
    /// <tyr-link type="verifies" target="12954266-19b4-4c7a-9fa6-4eebe2567ff7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_shown_is_what_is_sent() {
        let arg = |h, v| field_arg("tags", h, v);
        assert_eq!(arg(How::Set, " heat ").unwrap(), "tags=heat");
        assert_eq!(arg(How::Add, "heat").unwrap(), "tags+=heat");
        assert_eq!(arg(How::Take, "heat").unwrap(), "tags-=heat");
        assert_eq!(arg(How::Remove, "heat").unwrap(), "tags=");
        assert_eq!(
            (arg(How::Set, " "), field_arg("", How::Remove, "")),
            (None, None)
        );
        let a = Asked {
            ids: types(&["id-1", "id-2"]),
            hashes: types(&["h1", "h2"]),
            arg: "tags=heat".into(),
        };
        let (mut look, write) = (a.args(true), a.args(false));
        assert_eq!(write["expected"], json!(["h1", "h2"]));
        look["check"] = json!(false);
        assert_eq!(look, write);
        // What is said stays for these items and this change, also where one of them was
        // changed since, not for as many others.
        let others = Asked {
            ids: types(&["id-1", "id-3"]),
            ..a.clone()
        };
        let cold = Asked {
            arg: "tags=cold".into(),
            ..a.clone()
        };
        let since = Asked {
            hashes: types(&["h1", "h9"]),
            ..a.clone()
        };
        assert!(a.same(&since) && !a.same(&others) && !a.same(&cold));
        let names: Vec<String> = (1..=32).map(|n| format!("SYS-{n}")).collect();
        assert_eq!(
            command("set", &names, &"status=done".into()),
            format!("tyr set {} status=done", names.join(" "))
        );
        let link = || link_command("link", &names, false, "refines", "S-1");
        let quoted = |q: char| names.iter().map(move |n| format!("{q}{n}{q}"));
        let listed = |q: char| quoted(q).collect::<Vec<_>>().join(", ");
        assert_eq!(
            link(),
            format!("tyr link -q 'key in [{}]' refines S-1", listed('"'))
        );
        assert_eq!(
            tyr_core::shell::as_on_windows(link),
            format!("tyr link -q \"key in [{}]\" refines S-1", listed('\''))
        );
        assert_eq!(
            command("set", &names[..2], &"a=b".into()),
            "tyr set SYS-1 SYS-2 a=b"
        );
    }

    /// <tyr-item id="fd83fd70-9fef-490b-bdfa-024c9d0c7672" type="unittest">
    /// Change N items… shows the commands that `form_commands_do_what_the_forms_do` runs: a
    /// value with quotes, and a query that finds an obsolete item among those to link.
    /// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_command_changes_the_same_items() {
        let (forms, name) = crate::effects::form_commands("set");
        let named = |ids: &Value| -> Vec<String> {
            let ids = ids.as_array().unwrap().iter();
            ids.map(|id| name(id.as_str().unwrap())).collect()
        };
        for (a, shown) in &forms {
            let arg = a["fields"][0].as_str().unwrap();
            assert_eq!(
                command(
                    "set",
                    &named(&a["items"]),
                    &set_word(&crate::effects::form_model(), arg)
                ),
                *shown
            );
        }
        for (a, shown) in &crate::effects::form_commands("link").0 {
            let (link, to) = (a["link_type"].as_str().unwrap(), named(&a["to"]));
            assert_eq!(
                link_command("link", &named(&a["from"]), true, link, &to[0]),
                *shown
            );
        }
    }

    /// <tyr-item id="3fa06d1b-72c4-4e59-a1d8-4b8c5e20f967" type="unittest">
    /// The preview says how many items change, from which value to which with the first of
    /// the items, how many have it already and how many reviewed links turn suspect; after
    /// the write the same words give the old values. An answer about one item reads as one
    /// about several, and text is escaped.
    /// <tyr-link type="verifies" target="12954266-19b4-4c7a-9fa6-4eebe2567ff7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_preview_in_words() {
        let plain = |h: &str| {
            let mut out = String::new();
            let mut tag = false;
            for c in h.chars() {
                match c {
                    '<' => {
                        tag = true;
                        out.push(' ')
                    }
                    '>' => tag = false,
                    c if !tag => out.push(c),
                    _ => {}
                }
            }
            out.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let word = |_: &str, v: &str| v.replace('_', " ");
        let mut v = json!({"items": 30, "files": 2, "unchanged": 2, "checked": true, "suspect": 9,
            "changed": [
                {"name": "status", "old": "draft", "new": "in_review", "count": 28,
                 "items": ["S-1", "S-2", "S-3", "S-4"]},
                {"name": "status", "new": "in_review", "count": 2, "items": ["S-8", "S-9"]},
            ],
            "findings": [{"severity": "warning", "code": "suspect-link", "count": 9, "message": "m"}]});
        assert_eq!(
            plain(&answer_html(&v, &word)),
            "30 items change in 2 files. 2 have it already. 9 reviewed links turn suspect. \
             draft → in review 28 S-1, S-2, S-3 and 25 more \
             no value → in review 2 S-8, S-9"
        );
        v["checked"] = json!(false);
        let done = plain(&changed_html(&v, "Status", &word));
        assert!(done.starts_with(
            "Changed 30 items in 2 files. 2 have it already. \
             9 reviewed links turned suspect. Status before and now: draft →"
        ));
        let one = json!({"item": {"key": "S-1"}, "checked": true,
            "changed": [{"name": "owner", "old": "<b>", "new": "me"}]});
        let one = answer_html(&as_many(&one), &word);
        assert!(one.contains("&lt;b&gt;"));
        assert_eq!(
            plain(&one),
            "1 item changes in 1 file. &lt;b&gt; → me 1 S-1"
        );
        let none = as_many(&json!({"item": {"key": "S-1"}, "checked": true, "changed": []}));
        assert_eq!(
            plain(&answer_html(&none, &word)),
            "Nothing to change. 1 has it already."
        );
    }

    /// <tyr-item id="5c29f804-16be-4d73-88fa-d2e4b7039f61" type="unittest">
    /// A link of the chosen items: of a type every one's type may have; how many get it and
    /// how many have it already is said before and after, also for one item; the command
    /// names the items by a query. A move of them says where to, and a file it emptied.
    /// <tyr-link type="verifies" target="12954266-19b4-4c7a-9fa6-4eebe2567ff7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_linked_and_moved() {
        let m = json!({"links": [
            {"name": "refines", "from": ["req", "spec"], "to": ["req"]},
            {"name": "tests", "from": ["spec"], "to": ["req"]},
            {"name": "relates", "from": [], "to": []},
        ]});
        assert_eq!(common_links(&m, &types(&["spec"])).len(), 3);
        assert_eq!(
            common_links(&m, &types(&["req", "spec"])),
            ["refines", "relates"]
        );
        let h = link_html("refines", "S-1", 32, 4, true);
        assert!(h.contains("28 items get the link</strong> refines → S-1. 4 have it already."));
        assert!(link_html("refines", "S-1", 2, 2, true).contains("Nothing to link"));
        // They wait for a review, also the one of a single item left.
        assert!(h.contains("Each new link needs a review."), "{h}");
        let h = link_html("refines", "S-1", 1, 0, true);
        assert!(
            h.contains("The new link needs a review.") && !h.contains("counts as"),
            "{h}"
        );
        assert!(!link_html("refines", "S-1", 32, 4, false).contains("review"));
        let v = json!({"links": 28, "items": 28, "unchanged": 4, "changed": [], "unreviewed": 28});
        let h = linked_html(&v, "refines", "S-1");
        assert!(h.contains("Linked 28 items</strong>: refines → S-1. 4 have it already."));
        assert!(h.contains("Each new link needs a review."), "{h}");
        let h = linked_html(
            &json!({"changed": true, "reviewed": true}),
            "refines",
            "S-1",
        );
        assert!(
            h.contains(" 1 link reviewed: the target as it is now."),
            "{h}"
        );
        let h = linked_html(&json!({"changed": false}), "refines", "S-1");
        assert!(h.contains("Nothing was linked") && h.contains("1 has it already."));
        let names = types(&["B-1", "B-2"]);
        assert_eq!(
            link_command("link", &names, false, "refines", "S-1"),
            "tyr link -q 'key in [\"B-1\", \"B-2\"]' refines S-1"
        );
        assert_eq!(
            link_command("link", &names[..1], false, "refines", "S-1"),
            "tyr link B-1 refines S-1"
        );
        let v = json!({"moved": [{"file": "a.md", "place": {"text": "after S-9"}}, {"file": "a.md"}],
            "files_removed": ["b.md"], "files_empty": ["c.rs"], "findings": ["stale-query: <x>"]});
        assert_eq!(
            moved_html(&v),
            "<p><strong>Moved 2 items</strong> to a.md, after S-9.</p>\
             <p>Removed b.md, which held nothing else.</p>\
             <p>c.rs is empty now; it stays.</p>\
             <p class=\"turns\">Check: stale-query: &lt;x&gt;</p>"
        );
    }

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a33" type="unittest">
    /// The links of the chosen items: which they have is asked first, and nothing is looked at
    /// before the link and, to point it, the new item are chosen. The command names both. What
    /// was done is said in the core's words, with the review it needs once, and each other
    /// finding with the item it is about.
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// <tyr-link type="verifies" target="12954266-19b4-4c7a-9fa6-4eebe2567ff7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_links_pointed_and_removed() {
        let ids = || types(&["a", "b"]);
        assert_eq!(links_asked(ids(), Links::Add, "", ""), None);
        assert_eq!(links_asked(vec![], Links::Point, "verifies\tr", "s"), None);
        let only_links = Some(LinksArgs {
            items: ids(),
            ask: None,
        });
        assert_eq!(links_asked(ids(), Links::Point, "", ""), only_links);
        assert_eq!(
            links_asked(ids(), Links::Point, "verifies\tr", ""),
            only_links
        );
        assert_eq!(links_asked(ids(), Links::Remove, "", ""), only_links);
        let ask = |l, to| {
            links_asked(ids(), l, "verifies\tr", to)
                .unwrap()
                .ask
                .unwrap()
        };
        assert_eq!(ask(Links::Point, "s").to.as_deref(), Some("s"));
        assert_eq!(
            (ask(Links::Remove, "s").to, &*ask(Links::Remove, "").old),
            (None, "r")
        );

        let summary = json!({"id": "r", "short_id": "r", "key": "R-1", "type": "req",
            "title": "Old", "file": "r.md", "line": 1, "end_line": 2, "obsolete": false});
        let l: Linked = serde_json::from_value(json!({"link_type": "verifies", "to": summary,
            "target": "r", "items": 2, "types": ["test"]}))
        .unwrap();
        let names = types(&["T-1", "T-2"]);
        assert_eq!(
            point_command(&names, false, &l, Some("R-2")),
            "tyr link -q 'key in [\"T-1\", \"T-2\"]' verifies R-2 --instead-of R-1"
        );
        assert_eq!(
            point_command(&names[..1], false, &l, None),
            "tyr unlink T-1 verifies R-1"
        );

        let finding = |code: &str, item: &str, m: &str, n: u32| json!({"severity": "warning", "code": code, "count": n, "item": item, "message": m});
        let v = json!({"links": 2, "items": 2, "files": 1, "unchanged": 0, "without": 1,
            "instead_of": summary, "unreviewed": 2,
            "changed": [{"link_type": "verifies", "to": "R-2", "count": 2, "from": ["T-1", "T-2"]}],
            "findings": [finding("unreviewed-link", "T-1", "to review", 2),
                         finding("missing-link", "R-1", "needs <one>", 2)]});
        assert_eq!(
            pointed_html(&v, "R-1"),
            "<p><strong>Pointed 2 links at R-2 (was R-1) in 1 file: to review; \
             1 item without such a link.</strong></p>\
             <p class=\"turns\">Check: R-1: needs &lt;one&gt; (and 1 more)</p>"
        );
        let (told, warn) = crate::edit::told(&v, "Pointed", None);
        assert_eq!(
            told,
            "Pointed 2 links at R-2 (was R-1) in 1 file: to review; \
             1 item without such a link — check: R-1: needs <one> (+1 more: Check)"
        );
        assert!(warn);
        let v = json!({"links": 2, "items": 2, "files": 1, "unchanged": 0, "changed": []});
        assert_eq!(
            pointed_html(&v, "R-1"),
            "<p><strong>Removed 2 links to R-1 in 1 file.</strong></p>"
        );
        // One item: its answer is about the link.
        let from = json!({"id": "t", "short_id": "t", "key": "T-1", "type": "test",
            "title": "", "file": "t.md", "line": 1, "end_line": 2, "obsolete": false});
        let v = json!({"from": from, "link_types": ["verifies"], "to": {"id": "s",
            "short_id": "s", "key": "R-2", "type": "req", "title": "", "file": "r.md",
            "line": 5, "end_line": 6, "obsolete": false}, "changed": true, "unreviewed": true,
            "instead_of": summary, "findings": ["[unreviewed-link] to review", "R-1: no test"]});
        let (told, _) = crate::edit::told(&v, "Pointed", None);
        assert_eq!(
            told,
            "T-1 verifies → R-2 (was R-1): to review — check: R-1: no test"
        );
    }

    /// <tyr-item id="4b18e7f3-05ad-4c62-b7e9-c1d3a6f28e50" type="unittest">
    /// Search offers the change beside Pin chosen once two items are chosen, and Go to has
    /// it as a command; the form keeps its own items, takes the whole of a query's matches
    /// in their order, and is Search's only: it goes with another project, its draft kept.
    /// <tyr-link type="verifies" target="12954266-19b4-4c7a-9fa6-4eebe2567ff7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn offered_in_search() {
        let search = include_str!("search.rs");
        assert!(search.contains("(chosen > 1 && crate::edit::writable())"));
        assert!(search.contains("crate::change::open_chosen()"));
        assert!(include_str!("shell/palette.rs").contains("\"Change the chosen items…\""));
        let code = include_str!("change.rs");
        assert!(code.contains("crate::search::chosen_whole("));
        assert!(code.contains("drafts::keep(&p, &Of::Many"));
        let ids = types(&["a", "b"]);
        let chosen = |x: &[&str]| types(x).into_iter().collect::<HashSet<_>>();
        assert!(same_items(Some(&ids), &chosen(&["b", "a"])));
        assert!(!same_items(Some(&ids), &chosen(&["a"])));
        assert!(!same_items(Some(&ids), &chosen(&["a", "c"])));
    }
}
