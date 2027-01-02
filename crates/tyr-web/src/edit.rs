//! Editing (ADR 0021, plain mode): fields, title, text, links, new items, obsolete,
//! delete, review and `check --fix`, each one operation as on the CLI. Writes carry the
//! item's hash as `expected`, so a change made meanwhile (by an agent, say) is refused
//! with a conflict instead of overwritten; unsaved text is kept as a draft.

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use tyr_core::model::WebLink;

use crate::api::{self, ApiError};
use crate::drafts::{self, Of};
use crate::icons::{Icon, icon};
use crate::leave::Leave;
use crate::state::{Checked, Diag, OwnId, Persp, Route, Row, TypeOf, Wait, save, saved, store};
use tyr_core::api::left::{Reported, left};
use tyr_core::api::still_decided::StillDecided;
use tyr_core::shell::Word;

/// Whether the current project can be written.
pub fn writable() -> bool {
    store().served().is_some_and(|p| !p.readonly)
}

/// Why the current project cannot be written, said where a write control would be and by
/// a key that would write (`e`, `R`); none when it can. `review`: the link's item and
/// target, for the exact `tyr review` command.
pub fn read_only_why(review: Option<(&str, &str)>) -> Option<String> {
    let s = store();
    let here = s.served()?;
    let server_readonly = s.hello.with_untracked(|h| {
        h.as_ref()
            .is_some_and(|h| h.projects.iter().any(|p| p.home && p.readonly))
    });
    let dir = here.maintained_in.as_deref();
    read_only_reason(
        here.home,
        here.readonly,
        server_readonly,
        &here.id,
        dir,
        review,
    )
}

/// [`read_only_why`] for a project served as `home` (the opened one) or an external,
/// `readonly` or not, by a server started with `--readonly` or not: with `--readonly`
/// nothing is written; an external the opened project's model marks `readonly: true` is
/// changed in its own directory, `maintained_in` (`tyr -C DIR`, ADR 0013), and one it no
/// longer lists is read-only until the server ends.
pub fn read_only_reason(
    home: bool,
    readonly: bool,
    server_readonly: bool,
    id: &str,
    maintained_in: Option<&str>,
    review: Option<(&str, &str)>,
) -> Option<String> {
    if !readonly {
        return None;
    }
    if home || server_readonly {
        return Some("Read-only: started with --readonly.".to_string());
    }
    let Some(dir) = maintained_in else {
        return Some(format!(
            "Read-only here: this project's model no longer lists '{id}' under externals."
        ));
    };
    use tyr_core::api::name_word;
    let own = |command: &Word| {
        tyr_core::api::projects::in_own_directory(std::path::Path::new(dir), command)
    };
    let review = review.map_or(String::new(), |(item, target)| {
        tyr_core::hint!(
            "mark the link reviewed with `{}`, or ",
            own(&tyr_core::words!(
                "review {} --to {}",
                name_word(item),
                name_word(target)
            ))
        )
    });
    Some(tyr_core::hint!(
        "Read-only here: this project's model marks '{id}' `readonly: true` under externals; \
         {review}change it in its own directory with `{}`.",
        own(&"webui".into())
    ))
}

/// A note in a write control's place, saying `why` (from [`read_only_why`]), its
/// commands as code. `id` names it for `R`, which says the same.
pub fn read_only_note(why: String, id: &'static str) -> AnyView {
    let parts = why
        .split('`')
        .enumerate()
        .map(|(i, p)| {
            let p = p.to_string();
            if i % 2 == 1 {
                view! { <code>{p}</code> }.into_any()
            } else {
                p.into_any()
            }
        })
        .collect_view();
    view! { <p class="muted small read-only-note" id=id data-why=why>{parts}</p> }.into_any()
}

/// Where a write control would be but there is no room for [`read_only_note`]: the word,
/// with the reason as its tooltip.
pub fn read_only_badge() -> AnyView {
    match read_only_why(None) {
        Some(why) => {
            view! { <span class="muted small read-only-badge" title=why>"Read-only"</span> }
                .into_any()
        }
        None => ().into_any(),
    }
}

/// A key that would write in a read-only project (`e`, `R`): says why in a notice;
/// whether it did. `note` names a [`read_only_note`] shown, whose words it takes.
pub fn say_read_only(note: Option<&str>) -> bool {
    let shown = note
        .and_then(|id| web_sys::window()?.document()?.get_element_by_id(id))
        .and_then(|e| e.get_attribute("data-why"));
    match shown.or_else(|| read_only_why(None)) {
        Some(why) => {
            // A warning, as the TUI's status line: nothing was done.
            store().toast_warn(why);
            true
        }
        None => false,
    }
}

/// What a write's answer says, for its notice: the item it wrote, the project it wrote in
/// when that is not the opened one (`project`, its name), and the first line of what the
/// check now finds about it (`findings`), with how many more, as the TUI's status line. Last,
/// and no warning, that an item is decided as before with another content.
pub fn told(v: &Value, done: &str, project: Option<&str>) -> (String, bool) {
    let (mut t, warn) = written(v, done, project);
    if v["links"][0]["mark"].is_string() {
        t = format!("{t} · {}", tyr_core::api::review::undo::TAKES_BACK);
    }
    if let Ok(still) = serde_json::from_value::<StillDecided>(v["still"].clone()) {
        t = format!("{t} · {}", still.words(false));
    }
    (t, warn)
}

/// [`told`] but for what stays decided.
fn written(v: &Value, done: &str, project: Option<&str>) -> (String, bool) {
    if let Some(t) = links_told(v, project) {
        return t;
    }
    // `move` of one item: said as `create` says where, with its answer's findings.
    let one = (v["moved"].as_array()).filter(|m| m.len() == 1).map(|m| {
        let mut one = m[0].clone();
        one["findings"] = v["findings"].clone();
        one
    });
    let v = one.as_ref().unwrap_or(v);
    let item = v["item"]["key"]
        .as_str()
        .or(v["item"]["short_id"].as_str())
        .or(v["from"]["key"].as_str())
        .or(v["deleted"][0]["key"].as_str())
        .or(v["deleted"][0]["short_id"].as_str())
        .unwrap_or("");
    // Several items: how many.
    let many = v["items"].as_u64().filter(|_| v["changed"].is_array());
    let many = many.map(|n| crate::shell::counted(n as usize, "item", "items"));
    // `review`: the link marked, as `tyr review` names it. A document's are those that lose
    // their heading.
    let chapter = v["moved"]["heading"].as_str();
    let links = v["links"]
        .as_array()
        .filter(|l| l.iter().all(|l| l["link"].is_null()));
    let link = links.filter(|l| l.len() == 1).map(|l| {
        let n = |x: &Value| {
            x["key"]
                .as_str()
                .or(x["short_id"].as_str())
                .unwrap_or("")
                .to_string()
        };
        format!(
            "{} {} {}",
            n(&l[0]["item"]),
            l[0]["type"].as_str().unwrap_or(""),
            n(&l[0]["target"])
        )
    });
    // `link` and `unlink`: the link written or removed, as `tyr link` names it.
    let n = |x: &Value| {
        x["key"]
            .as_str()
            .or(x["short_id"].as_str())
            .unwrap_or("")
            .to_string()
    };
    let link = link.or_else(|| {
        let types = v["link_types"].as_array()?;
        let types: Vec<&str> = types.iter().filter_map(Value::as_str).collect();
        Some(format!(
            "{} {} {}",
            n(&v["from"]),
            types.join(", "),
            n(&v["to"])
        ))
    });
    let item = link.as_deref().unwrap_or(item);
    // What a write cut off before this one left; one item's answer has it among its findings.
    let note = v["note"].as_str().map(str::to_string);
    let mut findings: Vec<String> = v["findings"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let m = f.as_str().or(f["message"].as_str())?;
                    let m = tyr_core::api::chosen::named(f["item"].as_str(), m);
                    // Counted by code where several items changed.
                    let n = f["count"].as_u64().unwrap_or(1) as usize;
                    Some(std::iter::repeat_n(m, n))
                })
                .flatten()
                .collect()
        })
        .unwrap_or_default();
    findings.splice(0..0, note);
    // `check --fix`: what it had to leave, such as a file it may not write; or it found nothing.
    let checked = v["files_scanned"].is_u64();
    if checked {
        let notes = v["notes"].as_array().into_iter().flatten();
        findings.extend(notes.filter_map(|n| n.as_str().map(str::to_string)));
    }
    let done = match checked && v["fixed"].as_array().is_none_or(Vec::is_empty) {
        true => "Nothing tyr can fix",
        false => done,
    };
    // Which new links wait for a review that nobody asked for, and why: before the rest, in
    // place of the finding that says the same.
    let waits = waits_told(v);
    if waits.is_some() {
        let said = format!("[{}]", tyr_core::api::link::asking::SAID);
        findings.retain(|f| !f.contains(&said));
    }
    // The link was there before: nothing was written.
    let there = v["link_types"].is_array() && v["changed"] == false;
    let several = v["moved"].as_array().filter(|m| m.len() > 1);
    let mut t = if let Some(said) = crate::itemize::like::told(v) {
        said
    } else if let Some(m) = several {
        let file = m[0]["file"].as_str().unwrap_or("");
        format!("{done} {} items to {file}", m.len())
    } else if there && done == "Linked" {
        format!("{item} is there already")
    } else if let Some(n) = many {
        format!("{done} {n}")
    } else if item.is_empty() {
        // A chapter goes to the last of the files written.
        let to = chapter.and_then(|_| v["files"].as_array()?.last()?.as_str());
        match (to.or(v["file"].as_str()), v["line"].as_u64()) {
            // `create` in a document says where, as `tyr create` does.
            (Some(f), Some(l)) if v["place"]["text"].is_string() => {
                let name = chapter.or(v["key"].as_str()).or(v["short_id"].as_str());
                let name = name.or(v["id"].as_str()).unwrap_or("");
                let place = v["place"]["text"].as_str().unwrap_or("");
                let note = v["place"]["note"].as_str();
                let note = note.map_or_else(String::new, |n| format!("; {n}"));
                let name = if name.is_empty() {
                    ""
                } else {
                    &format!(" {name}")
                };
                format!("{done}{name} {place}, {f}:{l}{note}")
            }
            (Some(f), Some(l)) => match v["key"].as_str() {
                Some(k) => format!("{done} {k} at {f}:{l}"),
                None => format!("{done} at {f}:{l}"),
            },
            _ => done.to_string(),
        }
    } else {
        format!("{done}: {item}")
    };
    if let Some(p) = project {
        t.push_str(&format!(" in {p}"));
    }
    t.extend(waits.as_deref());
    // `delete`: the test that has no item any more.
    if let Some(c) = v["code_left"][0]["name"].as_str() {
        t.push_str(&format!("; {c} stays, without a test item"));
    }
    let (t, found) = with_findings(t, &findings);
    (t, found || waits.is_some())
}

/// What the answer `v` of `link` or `create` says of links that wait for a review though none
/// was asked for (`to_review`): why, and where they are.
fn waits_told(v: &Value) -> Option<String> {
    let why = match &v["to_review"] {
        Value::Array(all) => {
            let first = all.first()?.as_str()?;
            match all.len() {
                1 => format!("; {first}"),
                n => format!("; {first} (and {} more)", n - 1),
            }
        }
        one => format!(", {}", one.as_str()?),
    };
    Some(format!("{why} (see Review)"))
}

/// `t` and the first of the `findings` after it; whether there is one.
pub(crate) fn with_findings(mut t: String, findings: &[String]) -> (String, bool) {
    match findings {
        [] => {}
        [one] => t.push_str(&format!(" — check: {one}")),
        [one, more @ ..] => t.push_str(&format!(" — check: {one} (+{} more: Check)", more.len())),
    }
    (t, !findings.is_empty())
}

/// [`told`] of links pointed at another item, in the core's words, which say already that they
/// need a review; `None` for any other answer.
fn links_told(v: &Value, project: Option<&str>) -> Option<(String, bool)> {
    if !v["instead_of"].is_object() {
        return None;
    }
    let (said, findings) = pointed(v)?;
    let place = project.map_or(String::new(), |p| format!(" in {p}"));
    Some(with_findings(
        format!("{}{place}", tyr_core::api::link::asking::capital(&said)),
        &findings,
    ))
}

/// What `link` says it pointed at another item, and what else the check finds.
pub fn pointed(v: &Value) -> Option<(String, Vec<String>)> {
    use tyr_core::api::link::{LinkManyResult, LinkResult};
    if v["from"].is_object() {
        let r: LinkResult = serde_json::from_value(v.clone()).ok()?;
        return Some((r.pointed()?, r.other_findings()));
    }
    let r: LinkManyResult = serde_json::from_value(v.clone()).ok()?;
    let old = r.instead_of.as_ref()?.full_name();
    // Where every item linked to it already, no link names it.
    let to = r.changed.first().map(|c| c.to.as_str());
    let said = r.said(&old, Some(to.unwrap_or("the item chosen")));
    let mut findings: Vec<String> = r.note.iter().cloned().collect();
    let found = r.other_findings();
    findings.extend(
        found
            .iter()
            .flat_map(|f| std::iter::repeat_n(f.said(), f.count)),
    );
    Some((said, findings))
}

/// Run a write operation on the current project, tell its result, read the project again.
pub fn write(
    name: &'static str,
    args: Value,
    done: &'static str,
    then: impl FnOnce(Result<Value, ApiError>) + 'static,
) {
    write_boxed(name, args, done.into(), true, false, Box::new(then));
}

/// [`write`] from a form that shows itself why it was refused (`then` gets the error): no
/// message over its buttons.
pub fn write_in_form(
    name: &'static str,
    args: Value,
    done: &'static str,
    then: impl FnOnce(Result<Value, ApiError>) + 'static,
) {
    write_boxed(name, args, done.into(), false, false, Box::new(then));
}

/// [`write`] of an editor's text. With `fill` ([`needs_fix`]) tyr then writes the words of the
/// file's references, lists and tables: `then` is called before that, and one notice tells
/// what is left after both.
pub fn write_text(
    name: &'static str,
    args: Value,
    done: &'static str,
    fill: bool,
    then: impl FnOnce(Result<Value, ApiError>) + 'static,
) {
    write_boxed(name, args, done.into(), true, fill, Box::new(then));
}

/// [`write`]'s body, once: generic, each caller's `then` would copy the whole future
/// into the wasm. `say_refused`: a notice tells why it was refused, not the form alone;
/// `fill`: see [`write_text`].
pub fn write_boxed(
    name: &'static str,
    args: Value,
    done: String,
    say_refused: bool,
    fill: bool,
    then: Box<dyn FnOnce(Result<Value, ApiError>)>,
) {
    let s = store();
    let p = s.project();
    let elsewhere = elsewhere();
    // What the check said before the write: what is out of date since then is no news.
    let was = match fill
        && s.checked
            .with_untracked(|(of, w)| *of == p && *w == Wait::Done)
    {
        true => s.diags.get_untracked(),
        false => Vec::new(),
    };
    let ids = s.writes_to(name, &args);
    spawn_local(async move {
        let r = api::op(&p, name, args).await.map(|(v, at)| {
            s.wrote_at(at, &ids);
            v
        });
        s.waited();
        let mut v = match &r {
            Ok(v) => v.clone(),
            Err(e) => {
                if say_refused {
                    s.toast(e.message.clone(), true);
                }
                return then(r);
            }
        };
        s.written();
        let file = v["file"].as_str().or(v["item"]["file"].as_str());
        let file = file.filter(|_| fill).map(str::to_string);
        // Told below: at once, or with what is left when the second write is done.
        then(r);
        let mut refused = None;
        if let Some(file) = file {
            let filled = api::op(&p, "assign_ids", json!({"paths": [file]})).await;
            // Not told as this window's (`wrote_at`): it names no hash, so that another's change
            // of the item just before may be read with it. Review then asks once too often.
            let filled = filled.map(|(v, _)| v);
            s.waited();
            match filled {
                Ok(f) => {
                    s.unheard();
                    let now = api::op_as::<Checked>(&p, "shown", json!({})).await;
                    filled_in(&mut v, &f, &file, &was, now.map(|(c, _)| c.diagnostics));
                }
                // The first write stands, and what it found, also what a fix would write.
                Err(e) => refused = Some(e.message),
            }
        }
        let (t, warn) = told(&v, &done, elsewhere.as_deref());
        if warn {
            s.toast_warn(t);
        } else {
            s.toast(t, false);
        }
        if let Some(why) = refused {
            s.toast(format!("{NOT_FILLED}: {why}"), true);
        }
    });
}

/// What a save says when only its second write was refused.
const NOT_FILLED: &str = "The text of its references, lists and tables was not written";

/// The answer `v` of a write once `fixed`, `assign_ids`' answer, wrote what tyr keeps in
/// `file`: only the findings that are left, by the check before (`was`) and `now`.
fn filled_in(
    v: &mut Value,
    fixed: &Value,
    file: &str,
    was: &[Diag],
    now: Result<Vec<Diag>, ApiError>,
) {
    let said: Vec<String> = (v["findings"].as_array().into_iter().flatten())
        .filter_map(|f| f.as_str().map(str::to_string))
        .collect();
    let mut left = match now {
        Ok(now) => {
            fn of(all: &[Diag]) -> Vec<Reported<'_>> {
                all.iter().map(Diag::reported).collect()
            }
            left(&said, file, &of(was), &of(&now))
        }
        // Not known: nothing is said to be right.
        Err(e) => {
            let mut left = said;
            left.retain(|l| !l.contains("`tyr check --fix`"));
            left.push(format!("The check could not be read: {}", e.message));
            left
        }
    };
    let notes = fixed["notes"].as_array().into_iter().flatten();
    left.extend(notes.filter_map(|n| n.as_str().map(str::to_string)));
    v["findings"] = json!(left);
}

/// The name of the project shown when it is not the opened one: a write there names it.
pub fn elsewhere() -> Option<String> {
    store().served().filter(|p| !p.home).map(|p| p.name)
}

/// What an empty field's input says it takes, in words that do not read as a value.
pub fn placeholder(ty: &str) -> String {
    match ty {
        "float" => "a number, such as 2.5".into(),
        "int" => "a whole number".into(),
        "url" => "https://…".into(),
        "bool" => "true or false".into(),
        "string" | "" => String::new(),
        t => format!("a {t} value"),
    }
}

/// A field of an item type as the model declares it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldSpec {
    pub name: String,
    /// Its kind (`int`, `text`, …), or the name of a field type.
    pub ty: String,
    /// The values to choose from, for an enum.
    pub values: Vec<String>,
    pub multiple: bool,
    /// No two items have the same value.
    pub unique: bool,
    /// The template a derived field is computed by (ADR 0026): never written.
    pub derive: Option<String>,
}

impl FieldSpec {
    /// Whether it holds several lines (ADR 0027).
    pub fn long(&self) -> bool {
        self.ty == "text" || self.ty == "markdown"
    }
}

/// The fields of an item type, or of documents ([`DOC_TYPE`]), by its project's model.
pub fn type_fields(ty: &TypeOf) -> Vec<FieldSpec> {
    untrack(|| store().with_model(ty.project(), |m| type_fields_in(m, ty.name())))
}

/// The same, read from the model as `tyr model` gives it.
pub fn type_fields_in(m: &Value, ty: &str) -> Vec<FieldSpec> {
    // A document's fields are declared under `documents:`.
    let def = if ty == DOC_TYPE {
        Some(&m["documents"])
    } else {
        (m["items"].as_array()).and_then(|a| a.iter().find(|t| t["name"] == ty))
    };
    (def.and_then(|t| t["fields"].as_array())
        .into_iter()
        .flatten())
    .map(|f| FieldSpec {
        name: f["name"].as_str().unwrap_or("").to_string(),
        ty: f["type"].as_str().unwrap_or("").to_string(),
        values: (f["values"].as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        multiple: f["multiple"].as_bool().unwrap_or(false),
        unique: f["unique"].as_bool().unwrap_or(false),
        derive: f["derive"].as_str().map(str::to_string),
    })
    .collect()
}

/// `field=value` as the command line takes it: the value of a field that any item type of the model
/// `m` has as one of several lines would name a file by a first `@`.
pub fn field_given(m: &Value, given: &str) -> String {
    let long = |name: &str| {
        (m["items"].as_array().into_iter().flatten())
            .flat_map(|t| t["fields"].as_array().into_iter().flatten())
            .any(|f| f["name"] == name && (f["type"] == "text" || f["type"] == "markdown"))
    };
    match given.split_once('=') {
        Some((name, value)) if value.starts_with('@') && long(name) => format!("{name}=@{value}"),
        _ => given.to_string(),
    }
}

/// The fields a derived field's template reads that the item lacks (`fields` are the
/// item's values): why it has no value. Its document's fields (`doc.NAME`) are not named.
pub fn needs(
    derive: &str,
    specs: &[FieldSpec],
    fields: &serde_json::Map<String, Value>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut word = String::new();
    let mut after_dot = false;
    let mut flush = |word: &mut String, after_dot: bool| {
        if !word.is_empty()
            && !after_dot
            && specs.iter().any(|f| f.name == *word)
            && !fields.contains_key(word.as_str())
            && !out.contains(word)
        {
            out.push(word.clone());
        }
        word.clear();
    };
    for c in derive.chars() {
        if depth > 0 && (c.is_alphanumeric() || c == '_') {
            if word.is_empty() && c.is_ascii_digit() {
                continue;
            }
            word.push(c);
            continue;
        }
        flush(&mut word, after_dot);
        after_dot = c == '.';
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    flush(&mut word, after_dot);
    out
}

/// A value of several lines: Markdown drawn as the item's text is, plain text with its
/// line breaks; cut to its first lines with "Show all" when it is tall.
pub fn long_view(kind: &str, v: &Value, id: Option<&str>, name: &str) -> AnyView {
    let markdown = kind == "markdown";
    let class = if markdown {
        "md long-value"
    } else {
        "long-value plain"
    };
    let html = crate::shell::value_read(v, markdown, id, name, None);
    crate::shell::folds::cut(class, crate::effects::memo(html), RwSignal::new(false))
}

/// Whether perspective `p` edits an item's text and fields where it shows the item; the
/// others open the editor in Browse.
pub fn edits_in_place(p: Persp) -> bool {
    matches!(p, Persp::Browse | Persp::Document | Persp::Search)
}

/// Where the editor of the item named `name` opens from route `r`: None where it is
/// (`shown`: the perspective shows the item and edits in place), else Browse on the item.
pub fn editor_route(r: &Route, name: &str, shown: bool) -> Option<Route> {
    (!(shown && edits_in_place(r.persp))).then(|| Route {
        persp: Persp::Browse,
        item: Some(name.to_string()),
        file: None,
        q: None,
        view: None,
        sort: None,
        base: None,
        ..r.clone()
    })
}

/// Whether the main pane shows item `id` where an editor can open in place: Browse its
/// focused item, Search its chosen items read, Document its items (`text`: those written in
/// it; a listed item's text is edited where it is written).
pub fn shown_here(id: &str, text: bool) -> bool {
    let s = store();
    let r = s.route.get_untracked();
    let row = s.index.with_untracked(|x| x.find(id).cloned());
    match r.persp {
        Persp::Browse => {
            let focused = r
                .item
                .as_deref()
                .and_then(|i| s.index.with_untracked(|x| x.find(i).map(|r| r.id.clone())));
            focused.as_deref() == Some(id)
        }
        Persp::Document => !text || row.is_some_and(|row| r.file.as_deref() == Some(&row.file)),
        Persp::Search => untrack(|| crate::search::reads(id)) == Some(true),
        _ => false,
    }
}

/// Go to Browse on item `id` when the main pane cannot edit it in place.
fn go_to_edit(id: &str, text: bool) {
    let s = store();
    // Named as addresses name items: by key, else short id.
    let name = (s.index.with_untracked(|x| x.find(id).map(|r| r.name())))
        .unwrap_or_else(|| id.to_string());
    let r = s.route.get_untracked();
    if let Some(to) = editor_route(&r, &name, shown_here(id, text)) {
        s.go(to);
    }
}

thread_local! {
    /// The user just opened a text editor: the next one drawn takes the keyboard, one drawn
    /// again for another reason does not.
    static OPENED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// [`go_on_fields`] waits for the form to be drawn, to give it the keyboard.
    static GOES_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The text editors on the page, rich text or Markdown, where the keyboard goes.
const WRITING: &str = ".rich, textarea.plain";

/// The keyboard into the editor in `at`, at the start of the text (below its title).
fn write_in(at: NodeRef<leptos::html::Div>) {
    crate::keyboard::drawn(move || {
        let e = at.try_get_untracked().flatten();
        let e = e.and_then(|e| crate::keyboard::in_it(&e, WRITING).into_iter().next());
        e.is_some_and(|e| {
            crate::keyboard::give(&e);
            crate::wysiwyg::caret_below_title(&e);
            true
        })
    });
}

/// Whether text typed for item `id` (of this project) is kept unsaved while no editor is
/// open on it; tracked.
pub fn unsaved_text(id: &str) -> bool {
    drafts::follow();
    if store().text_edit.with(|e| e.as_deref() == Some(id)) {
        return false;
    }
    drafts::load(&store().project(), &Of::Text(id.to_string())).is_some()
}

/// Open the editor of a Markdown field in the main pane: where the item is in Browse,
/// Document and Search, else in Browse.
pub fn open_field_editor(own: &OwnId, field: &str) {
    let (s, id) = (store(), own.as_str());
    if s.text_edit.with_untracked(|e| e.as_deref() == Some(id)) {
        s.text_edit.set(None);
    }
    // After the navigation: a perspective left behind does not start an editor.
    go_to_edit(id, false);
    OPENED.with(|o| o.set(true));
    s.field_edit.set(Some((id.to_string(), field.to_string())));
}

/// Open the editor of the text of `own` in the main pane: where the item is in Browse,
/// Document and Search, else in Browse (Edit text, the margin's Edit, the item pane's
/// Edit text, `e`), as the TUI's `e` opens the focused item in every view.
pub fn open_text_editor(own: &OwnId) {
    let (s, id) = (store(), own.as_str());
    if !writable() || s.index.with_untracked(|x| x.find(id).is_none()) {
        return;
    }
    if s.field_edit
        .with_untracked(|e| e.as_ref().is_some_and(|(i, _)| i == id))
    {
        s.field_edit.set(None);
    }
    go_to_edit(id, true);
    if s.text_edit.with_untracked(|e| e.as_deref() == Some(id)) {
        // Open already: only the keyboard goes there.
        crate::keyboard::to(&[".text-editor :is(.rich, textarea.plain)"]);
        return;
    }
    OPENED.with(|o| o.set(true));
    s.text_edit.set(Some(id.to_string()));
}

/// What of an item read in Document or Search is edited in place: its text or a field.
/// Memos, so that only that item's body is built again when an editor opens or closes,
/// and an open editor is not built again when the project changes.
#[derive(Clone, Copy)]
pub struct InPlace {
    own: StoredValue<Option<OwnId>>,
    /// Its text is edited.
    pub text: Memo<bool>,
    /// One of its fields is edited.
    field: Memo<Option<String>>,
    /// The index holds the item: the editor needs its row. Read so that an Edit clicked
    /// before it comes opens once it does.
    indexed: Memo<bool>,
}

impl InPlace {
    /// `text_here`: its text is edited here (not in a copy a list shows, edited where it
    /// is written).
    pub fn new(own: Option<OwnId>, text_here: bool) -> Self {
        let s = store();
        let id = OwnId::or_empty(own.as_ref());
        let (a, b, c) = (id.to_string(), id.to_string(), id.to_string());
        InPlace {
            own: StoredValue::new(own),
            text: crate::effects::memo(move || {
                text_here && s.text_edit.with(|e| e.as_deref() == Some(a.as_str()))
            }),
            field: crate::effects::memo(move || {
                s.field_edit
                    .with(|e| e.as_ref().filter(|(i, _)| *i == b).map(|(_, f)| f.clone()))
            }),
            indexed: crate::effects::memo(move || s.index.with(|i| i.find(&c).is_some())),
        }
    }

    /// The editor open on the item, in place of its body; None while none is.
    pub fn editor(&self) -> Option<AnyView> {
        let s = store();
        let (text, field) = (self.text.get(), self.field.get());
        if !(text || field.is_some()) || !self.indexed.get() {
            return None;
        }
        let r = (self.own).with_value(|own| {
            let id = own.as_ref()?.as_str();
            s.index.with_untracked(|i| i.find(id).cloned())
        })?;
        let ed = if text {
            text_editor_read(&r, None, move || s.text_edit.set(None))
        } else {
            text_editor_read(&r, field, move || s.field_edit.set(None))
        };
        Some(view! { <div class="doc-item-body editing">{ed}</div> }.into_any())
    }

    /// The Edit in the item's margin, named `name`: it focuses the item and opens the
    /// editor of its text in place; hidden while it is open, `edit-text` while focused. It
    /// says when text typed there before was not saved.
    pub fn button(self, name: String, focused: Signal<bool>) -> AnyView {
        let text = self.text;
        let own = self.own;
        let unsaved = crate::effects::memo(move || {
            own.with_value(|own| own.as_ref().is_some_and(|own| unsaved_text(own.as_str())))
        });
        view! {
            <button class="sm ghost edit-item" class:unsaved=move || unsaved.get() id=move || (focused.get() && !text.get()).then_some("edit-text")
                class:invisible=move || text.get()
                title="Edit the item's text as written (e)"
                on:click=move |ev| {
                    ev.stop_propagation();
                    crate::shell::focus_in_place(&name);
                    if let Some(own) = own.get_value() {
                        open_text_editor(&own);
                    }
                }>
                {icon(Icon::Pencil)}{part(move || if unsaved.get() { "Edit (unsaved)" } else { "Edit" })}
            </button>
        }
        .into_any()
    }

    /// Move… beside Edit, shown and hidden as that is, its words only where the margin is a
    /// line of its own (a line more in every margin would stretch short items): it focuses the item, named `name`, and
    /// asks in its pane where it goes.
    pub fn move_button(self, name: String) -> AnyView {
        let text = self.text;
        let id = (self.own).with_value(|own| OwnId::or_empty(own.as_ref()).to_string());
        view! {
            <button class="sm ghost edit-item" data-move-here=id.clone() class:invisible=move || text.get()
                title="Move it in this document or to another (tyr move)" aria-label=format!("Move {name}…")
                on:click=move |ev| {
                    ev.stop_propagation();
                    crate::shell::focus_in_place(&name);
                    crate::moving::ask_from(&id);
                }>
                {icon(Icon::Move)}<span class="words">"Move…"</span>
            </button>
        }
        .into_any()
    }
}

/// The button that opens [`open_field_editor`], for an item of the project shown while that is
/// writable.
pub fn edit_field_button(own: Option<&OwnId>, field: &str) -> Option<AnyView> {
    own.filter(|_| writable()).map(|own| {
        let (own, f) = (own.clone(), field.to_string());
        view! {
            <button class="sm ghost edit-field" title=format!("Edit {f} with the text editor (tyr set ITEM {f}=…)")
                on:click=move |ev| { ev.stop_propagation(); open_field_editor(&own, &f); }>
                {icon(Icon::Pencil)}"Edit"
            </button>
        }
        .into_any()
    })
}

/// Link types an item of type `from` of the project shown may have, with the types they reach
/// (`[]`: any).
pub fn link_types(from: &str) -> Vec<(String, Vec<String>)> {
    store().model.with_untracked(|m| link_types_in(m, from))
}

/// The same, read from the model as `tyr model` gives it.
pub fn link_types_in(m: &Value, from: &str) -> Vec<(String, Vec<String>)> {
    let names = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|t| {
                t.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    m["links"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|l| {
                    let f = names(&l["from"]);
                    f.is_empty() || f.iter().any(|x| x == from)
                })
                .fold(Vec::<(String, Vec<String>)>::new(), |mut out, l| {
                    // Rules of one name are one link type, reaching the types of all.
                    let (name, to) = (
                        l["name"].as_str().unwrap_or("").to_string(),
                        names(&l["to"]),
                    );
                    match out.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, have)) if have.is_empty() => {}
                        Some((_, have)) if to.is_empty() => have.clear(),
                        Some((_, have)) => {
                            for t in to {
                                if !have.contains(&t) {
                                    have.push(t);
                                }
                            }
                        }
                        None => out.push((name, to)),
                    }
                    out
                })
        })
        .unwrap_or_default()
}

/// A field's value as `tyr set` takes it: a web link as `title <address>`.
pub fn value_text(v: &Value) -> String {
    if let Some(l) = WebLink::from_json(v) {
        return l.text();
    }
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                x.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| x.to_string())
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// A field's value to read: a web link as its title, opening the address in a new tab;
/// a list as its values; anything else as text.
pub fn field_view(v: &Value) -> AnyView {
    if let Some(l) = WebLink::from_json(v).filter(|l| WebLink::is_web_address(&l.url)) {
        return view! {
            <a class="weblink" href=l.url.clone() target="_blank" rel="noopener noreferrer" title=l.url.clone()>
                <span>{l.title.clone()}</span>{icon(Icon::External)}
            </a>
        }
        .into_any();
    }
    view! { <span>{value_text(v)}</span> }.into_any()
}

/// The built-in type of documents.
pub const DOC_TYPE: &str = "tyr-doc";

thread_local! {
    /// The forms of the item pane and of a document's fields that are open, by what they
    /// write: one drawn again, with another model say, is open again.
    static FORMS: ArcRwSignal<Vec<Of>> = ArcRwSignal::new(Vec::new());
}

/// Whether the form `of` is open (followed).
pub fn form_open(of: &Of) -> bool {
    FORMS.with(|f| f.with(|f| f.contains(of)))
}

fn open_form(of: &Of, open: bool) {
    if untrack(|| form_open(of)) != open {
        FORMS.with(|f| {
            f.update(|f| match open {
                true => f.push(of.clone()),
                false => f.retain(|x| x != of),
            })
        });
    }
}

/// The form `of` an item's or a document's fields goes; what is typed in it stays its draft.
pub fn close_fields(of: &Of) {
    open_form(of, false);
}

/// The form of the fields of `id`, an item or a document's path, with its draft: where the
/// item is drawn, also in a pane folded away, its button is pressed (which reads the draft),
/// else it opens as the item comes.
pub fn go_on_fields(id: &str) {
    let of = Of::Fields(id.to_string());
    let button = crate::keyboard::opener(&of.key());
    if let Some(b) = crate::keyboard::drawn_one(&button) {
        b.click();
        return;
    }
    let s = store();
    open_form(&of, true);
    let r = s.route.get_untracked();
    let to = match s.index.with_untracked(|x| x.find(id).map(|r| r.name())) {
        // Focused already, but not drawn yet.
        Some(name) if r.item.as_deref() == Some(&name) => None,
        Some(name) => editor_route(&r, &name, false),
        None => Some(Route {
            persp: Persp::Document,
            item: None,
            file: Some(id.to_string()),
            q: None,
            view: None,
            sort: None,
            ..r
        }),
    };
    if let Some(to) = to {
        s.go(to);
    }
    GOES_ON.with(|g| g.set(true));
}

/// The keyboard to the form of the fields.
pub fn to_fields() {
    // Not a form in the perspective: that comes before the item pane.
    let of = [".inspector", ".doc-about"].map(|p| format!("{p} {FIRST_FIELD}"));
    crate::keyboard::to(&of.each_ref().map(String::as_str));
}

/// The forms of `id`, an item or a document's path, are left: closed, their drafts kept.
pub fn leave_forms(id: &str) {
    for of in [Of::Fields(id.to_string()), Of::Link(id.to_string())] {
        open_form(&of, false);
    }
    crate::pointing::leave(id);
}

/// How a field of an open form follows the item.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum FieldFollow {
    /// Not touched here: theirs is taken.
    Take,
    /// Not changed there, or to the same: what is typed stands.
    Stand,
    /// Changed in both, to different values: the user chooses.
    Choose,
}

/// How a field follows: `start` its value when the typing started, `mine` as typed, `now`
/// as written; a `list` compares by its values (`a,b` is `a, b`).
fn follow_field(start: &str, mine: &str, now: &str, list: bool) -> FieldFollow {
    if same_value(start, now, list) {
        FieldFollow::Stand
    } else if same_value(mine, start, list) {
        FieldFollow::Take
    } else if same_value(mine, now, list) {
        FieldFollow::Stand
    } else {
        FieldFollow::Choose
    }
}

fn same_value(a: &str, b: &str, list: bool) -> bool {
    a == b || list && a.split(',').map(str::trim).eq(b.split(',').map(str::trim))
}

/// A field of the open form, or the title (no `spec`).
#[derive(Clone)]
struct Typed {
    spec: Option<FieldSpec>,
    /// Its value when the typing started, moved on as the item is followed.
    start: RwSignal<String>,
    mine: RwSignal<String>,
}

/// The title of an item, as `show` gives it, as it is written, with its Markdown: what `set`
/// takes.
pub fn title_written(v: &Value) -> &str {
    (v["title_source"].as_str().or(v["title"].as_str())).unwrap_or("")
}

impl Typed {
    /// Its name in the draft; the title, which is no field, has none.
    fn name(&self) -> &str {
        self.spec.as_ref().map_or("", |f| &f.name)
    }

    fn list(&self) -> bool {
        self.spec.as_ref().is_some_and(|f| f.multiple)
    }

    /// Its value in `v`, an item as `show` gives it.
    fn written(&self, v: &Value) -> String {
        match &self.spec {
            Some(f) => value_text(&v["fields"][&f.name]),
            None => title_written(v).to_string(),
        }
    }

    /// Follow `v`; whether it waits for a choice.
    fn follow(&self, v: &Value) -> bool {
        let now = self.written(v);
        let (start, mine) = (self.start.get_untracked(), self.mine.get_untracked());
        let how = follow_field(&start, &mine, &now, self.list());
        if how == FieldFollow::Take {
            self.mine.set(now.clone());
        }
        if how != FieldFollow::Choose && start != now {
            self.start.set(now);
        }
        how == FieldFollow::Choose
    }

    fn touched(&self) -> bool {
        let start = self.start.get();
        self.mine.with(|m| !same_value(m, &start, self.list()))
    }
}

/// The fields of an item, or of a document (`type` [`DOC_TYPE`], `id` its path: no title
/// to set, it is the file's), with a form to change them: a widget per field from the
/// model. Built once per item: `v`, the item as read last, is followed in it, field by
/// field while the form is open; `gone`: it was deleted meanwhile. The key comes first,
/// with what a new one affects ([`crate::change_key`]). `folds`: a section of the item pane,
/// open while the form is or a new key left something to be done.
pub fn fields_editor(v: Signal<Value>, gone: Signal<bool>, folds: bool) -> AnyView {
    let first = v.get_untracked();
    // Another project's item is edited in its project: a form open on an item of this one with
    // the same id is not its.
    let ours = first["project"].is_null();
    let item = first["id"].as_str().unwrap_or("").to_string();
    let ty = TypeOf::of_item(&first);
    let is_doc = ty.name() == DOC_TYPE;
    let project = store().project();
    let of = StoredValue::new((project, Of::Fields(item.clone())));
    let editing = crate::effects::memo(move || ours && of.with_value(|(_, of)| form_open(of)));
    let set_editing = move |open| {
        of.try_with_value(|(_, of)| open_form(of, open));
    };
    let item_id = item.clone();
    let busy = RwSignal::new(false);
    let restored = RwSignal::new(false);
    let model = StoredValue::new(type_fields(&ty));
    let ty = StoredValue::new(ty);
    let title = (!is_doc).then_some(None);
    // Its key is changed only where it is edited.
    let key = (ours.then(|| ty.with_value(|t| t.name().to_string())))
        .and_then(|t| (store().model).with_untracked(|m| crate::asked::key_field(m, &t)));
    let is_key = |f: &FieldSpec| key.as_ref().is_some_and(|k| k.name == f.name);
    let (keyed, own): (Vec<_>, Vec<_>) = model.with_value(|m| {
        (m.iter().filter(|f| f.derive.is_none()))
            .cloned()
            .partition(is_key)
    });
    let keyed = keyed.into_iter().map(Some);
    let typed: Vec<Typed> = (keyed.chain(title).chain(own.into_iter().map(Some)))
        .map(|spec| {
            let t = Typed {
                spec,
                start: RwSignal::new(String::new()),
                mine: RwSignal::new(String::new()),
            };
            t.start.set(t.written(&first));
            t.mine.set(t.written(&first));
            t
        })
        .collect();
    let key = key.map(|f| {
        let ty = ty.get_value();
        crate::change_key::Key::new(&item, ty.name(), f, typed[0].start, typed[0].mine)
    });
    if let Some(k) = key {
        k.follow(move || editing.get() && !busy.get());
    }
    let typed = StoredValue::new(typed);
    // Why the last save was refused: the field it is about, its value then, and the reason.
    let refused = RwSignal::new(None::<(Option<usize>, String, String)>);
    // The item as followed last.
    let seen = StoredValue::new(first.clone());
    // Which of them wait for a choice.
    let choose = RwSignal::new(Vec::<bool>::new());
    let follow = move || {
        let waits: Vec<bool> =
            v.with(|v| typed.with_value(|t| t.iter().map(|t| t.follow(v)).collect()));
        choose.maybe_update(|c| {
            let other = *c != waits;
            // Chosen: the save refused for it is answered.
            if c.contains(&true) && !waits.contains(&true) {
                refused.update(|r| drop(r.take_if(|(_, _, why)| why == CHANGED)));
            }
            *c = waits;
            other
        });
    };
    // Opened: as the item is, with what was typed before.
    let start = move || {
        let d = of.with_value(|(p, of)| drafts::open(p, of));
        let d: Option<Value> = d.and_then(|d| serde_json::from_str(&d.text).ok());
        restored.set(d.is_some());
        v.with_untracked(|v| {
            typed.with_value(|t| {
                for t in t {
                    let now = t.written(v);
                    let before = d.as_ref().map(|d| &d[t.name()]);
                    let of = |k: usize| before.and_then(|b| b[k].as_str()).map(str::to_string);
                    t.start.set(of(0).unwrap_or_else(|| now.clone()));
                    t.mine.set(of(1).unwrap_or(now));
                }
            })
        });
        seen.set_value(v.get_untracked());
        refused.set(None);
        untrack(follow);
    };
    if editing.get_untracked() {
        start();
        if GOES_ON.with(|g| g.replace(false)) {
            to_fields();
        }
    }
    crate::effects::effect(move || {
        // What a save writes comes back as a change: looked at once it has answered.
        if editing.get() && !busy.get() && v.with(|v| seen.with_value(|s| s != v)) {
            seen.set_value(v.get_untracked());
            follow();
        }
    });
    let leave = Leave::new();
    // What is typed is kept: of each field touched, where it started and what it is.
    crate::effects::effect(move || {
        if !editing.get() {
            return;
        }
        let mut kept = serde_json::Map::new();
        typed.with_value(|t| {
            for t in t.iter().filter(|t| t.touched()) {
                kept.insert(t.name().into(), json!([t.start.get(), t.mine.get()]));
            }
        });
        leave.stay();
        of.with_value(|(p, of)| match kept.is_empty() {
            true => drafts::drop(p, of),
            false => drafts::keep(p, of, "", &Value::Object(kept).to_string()),
        });
    });
    // The form goes: the keyboard to its Edit button.
    let to_edit = move || {
        if let Some(b) = of.try_with_value(|(_, of)| crate::keyboard::opener(&of.key())) {
            crate::keyboard::after(&[&b]);
        }
    };
    let done = move || {
        set_editing(false);
        of.try_with_value(|(p, of)| drafts::drop(p, of));
    };
    // Escape and Cancel.
    let out = move || {
        if busy.get_untracked() {
            // Being written: kept, should it be refused.
            set_editing(false);
        } else if leave.now(typed.with_value(|t| t.iter().any(|t| untrack(|| t.touched())))) {
            done();
        } else {
            return;
        }
        to_edit();
    };
    let waiting = move || choose.with(|c| c.contains(&true));
    let save_fields = move || {
        if busy.get_untracked() || gone.get_untracked() || untrack(waiting) {
            return;
        }
        let mut args = json!({"item": item});
        let mut pairs = Vec::new();
        let mut new_key = false;
        v.with_untracked(|v| {
            typed.with_value(|t| {
                for (n, t) in t.iter().enumerate() {
                    let mine = t.mine.get_untracked();
                    if same_value(&mine, &t.written(v), t.list()) {
                        continue;
                    }
                    if n == 0 {
                        new_key = key.is_some();
                    }
                    match &t.spec {
                        Some(f) => pairs.push(format!("{}={mine}", f.name)),
                        None => args["title"] = json!(mine),
                    }
                }
            });
            if !is_doc {
                args["expected"] = v["hash"].clone();
            }
        });
        if pairs.is_empty() && args.get("title").is_none() {
            done();
            return;
        }
        if !pairs.is_empty() {
            args["fields"] = json!(pairs);
        }
        let draft = of.get_value();
        let sent = drafts::mine(&draft.0, &draft.1);
        let mine =
            typed.with_value(|t| t.iter().map(|t| t.mine.get_untracked()).collect::<Vec<_>>());
        busy.set(true);
        refused.try_set(None);
        let then = move |r: Result<Value, ApiError>| {
            if let Err(e) = &r {
                refused.try_set(typed.try_with_value(|t| refusal(t, e)));
                // Closed meanwhile: what was typed waits behind Edit.
                if !untrack(|| form_open(&draft.1)) {
                    store().toast(e.message.clone(), true);
                }
            }
            if r.is_ok() {
                // The user may have gone on to another item: the draft goes all the same.
                drafts::saved(&draft.0, &draft.1, sent.as_ref());
                // More was typed meanwhile: it goes on, from what was just written.
                let more = typed.try_with_value(|t| {
                    let more = t
                        .iter()
                        .zip(&mine)
                        .any(|(t, m)| t.mine.with_untracked(|x| x != m));
                    if more {
                        t.iter().zip(mine).for_each(|(t, m)| t.start.set(m));
                    }
                    more
                });
                if more != Some(true) {
                    open_form(&draft.1, false);
                    to_edit();
                }
            }
            busy.try_set(false);
        };
        match key.filter(|_| new_key) {
            Some(k) => crate::change_key::save(k, args, Box::new(then)),
            None => write_in_form("set", args, "Saved", then),
        }
    };
    let save_fields = StoredValue::new(save_fields);
    let unsaved = crate::effects::memo(move || {
        drafts::follow();
        of.with_value(|(p, of)| drafts::load(p, of)).is_some()
    });
    let field = move |k: usize, t: &Typed| {
        let t2 = t.clone();
        let sig = t.mine;
        let input = match &t.spec {
            None => {
                let name = ty.with_value(|ty| crate::words::name_text(ty, "title"));
                view! { <label>{name}<input type="text" prop:value=move || sig.get() on:input=move |ev| sig.set(event_target_value(&ev))/></label> }.into_any()
            }
            Some(f) => ty.with_value(|ty| field_input(ty, f, t.mine)),
        };
        let clash = move || {
            choose
                .with(|c| c.get(k).copied().unwrap_or(false))
                .then(|| {
                    clash_row(
                        t2.written(&v.get()),
                        t2.start,
                        t2.mine,
                        Callback::new(move |()| follow()),
                    )
                })
        };
        let why = move || {
            // The key's own check may say so already.
            if k == 0
                && key.is_some_and(|k| {
                    k.says
                        .with(|s| matches!(s, crate::change_key::Says::Refused(_)))
                })
            {
                return None;
            }
            refused.with(|r| {
                (r.as_ref())
                    .filter(|(at, was, _)| *at == Some(k) && sig.with(|x| x == was))
                    .map(|(_, _, why)| refused_view(why))
            })
        };
        let Some(key) = key.filter(|_| k == 0) else {
            return view! { {input}{part(clash)}{part(why)} }.into_any();
        };
        view! { <div class="key-field">{key.input()}</div>{part(clash)}{part(why)}{key.view()} }
            .into_any()
    };
    let edit = part(move || {
        (ours && writable() && !editing.get()).then(|| view! {
                    <button class="sm ghost head-action" data-opens=of.with_value(|(_, of)| of.key()) on:click=move |ev| {
                        let form = crate::shell::around(&ev, "section");
                        start();
                        set_editing(true);
                        crate::keyboard::within(form, FIRST_FIELD);
                    } title=if is_doc { "Set a field of the document (tyr set FILE)" } else { "Set a field or the title (tyr set)" }>{icon(Icon::Pencil)}{if unsaved.get() { "Edit (unsaved)" } else { "Edit" }}</button>
                })
    });
    let id_l = item_id.clone();
    let body = view! {
            {part(move || if editing.get() {
                let derived: Vec<FieldSpec> = model.with_value(|m| m.iter().filter(|f| f.derive.is_some()).cloned().collect());
                view! {
                    <form class="edit-form" data-form=of.with_value(|(_, of)| of.key()) on:submit=move |ev| { ev.prevent_default(); save_fields.with_value(|f| f()); }
                        on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            out();
                        } else {
                            crate::leave::saves(&ev);
                        }>
                        {part(move || restored.get().then(|| view! { <p class="notice">"What you typed before is back."</p> }))}
                        {part(move || gone.get().then(|| view! { <p class="error-text" role="alert">"It was deleted meanwhile. What you typed is kept here for copying; Cancel drops it."</p> }))}
                        {typed.with_value(|t| t.iter().enumerate().map(|(k, t)| field(k, t)).collect_view())}
                        {(!derived.is_empty()).then(|| view! {
                            <p class="muted small derived-note">
                                {icon(Icon::Sigma)}"Derived, never set: "
                                {derived.iter().map(|f| view! { <span class="derived-name" title=format!("Derived: {}", f.derive.clone().unwrap_or_default())>{ty.with_value(|ty| crate::words::name_label(ty, &f.name))}</span> }).collect_view()}
                            </p>
                        })}
                        {part(move || refused.with(|r| (r.as_ref()).filter(|(at, ..)| at.is_none()).map(|(_, _, why)| refused_view(why))))}
                        <div class="form-actions">
                            <button type="submit" class="primary" data-save aria-keyshortcuts="Control+Enter" title="Save (Ctrl+Enter): tyr set" disabled=move || busy.get() || gone.get() || waiting() aria-busy=move || busy.get().to_string()>{part(move || busy.get().then(crate::icons::spinner))}"Save"</button>
                            <button type="button" on:click=move |_| out()>"Cancel"</button>
                            {leave.note("")}
                            {part(move || waiting().then(|| view! { <span class="muted small">"Choose where both changed a field"</span> }))}
                        </div>
                    </form>
                }.into_any()
            } else {
                v.with(|v| ty.with_value(|ty| model.with_value(|m| fields_read(v, ty, m))))
            })}
            {(ours && !is_doc).then(|| of.with_value(|(p, _)| crate::change_key::left_view(p.clone(), item_id)))}
    };
    if !folds {
        return view! { <section><h3>"Fields"{edit}</h3>{body}</section> }.into_any();
    }
    let held = crate::effects::memo(move || {
        editing.get() || ours && of.with_value(|(p, _)| crate::change_key::has_left(p, &id_l))
    });
    let head = crate::shell::folds::Head {
        action: edit,
        held: Some(held),
        ..crate::shell::folds::Head::new("fields", "Fields")
    };
    crate::shell::folds::section(head, body.into_any())
}

/// What the keyboard goes to when the field form opens: not the key, which few edits are
/// about and letters typed too soon would change.
const FIRST_FIELD: &str = ".edit-form :is(input, textarea, select, button):not(.key-field *)";

/// Whether a save was refused because the item changed: a conflict has other reasons too, such
/// as a merge left unresolved in the file, which no choice between two texts answers.
fn item_changed(e: &ApiError) -> bool {
    tyr_core::api::review::changed_while_read("", &e.kind, &e.message).is_some()
}

/// Said of a save of fields refused because the item changed.
const CHANGED: &str =
    "It changed meanwhile. The form now has the new values: look, then save again.";

/// Where in the form `t` a refused save is told: at the field its message names, with the
/// value that was refused (another one takes the message away), else above the buttons.
fn refusal(t: &[Typed], e: &ApiError) -> (Option<usize>, String, String) {
    if item_changed(e) {
        return (None, String::new(), CHANGED.into());
    }
    let at = t
        .iter()
        .position(|t| t.spec.is_some() && e.message.contains(&format!("field '{}'", t.name())));
    let was = at.map_or_else(String::new, |k| t[k].mine.get_untracked());
    (at, was, e.message.clone())
}

fn refused_view(why: &str) -> AnyView {
    view! { <p class="error-text" role="alert">{crate::shell::said(why)}</p> }.into_any()
}

/// The keyboard to the field above the row of the button pressed, which goes: letters
/// typed next would run as shortcuts.
fn to_field(ev: &web_sys::MouseEvent) {
    let field = crate::shell::around(ev, ".field-clash").and_then(|r| r.previous_element_sibling());
    if field.is_some() {
        crate::keyboard::within(field, "input, textarea, select, button");
    }
}

/// Below a field changed here and meanwhile there, to `now`: which one stands. `follow`
/// looks again which fields wait.
fn clash_row(
    now: String,
    start: RwSignal<String>,
    mine: RwSignal<String>,
    follow: Callback<()>,
) -> AnyView {
    let theirs = match now.trim().is_empty() {
        true => view! { <span>"It was emptied meanwhile."</span> }.into_any(),
        false if now.contains('\n') || now.chars().count() > 80 => {
            view! { <span>"Changed meanwhile to:"</span><pre class="theirs">{now.clone()}</pre> }
                .into_any()
        }
        false => view! { <span>"Changed meanwhile to "<em>{now.clone()}</em>"."</span> }.into_any(),
    };
    let (keep, take) = (now.clone(), now);
    view! {
        <div class="field-clash" role="status">{theirs}
            <span class="btns">
                <button type="button" class="sm" title="Save yours over theirs"
                    on:click=move |ev| { to_field(&ev); start.set(keep.clone()); follow.run(()); }>"Keep mine"</button>
                <button type="button" class="sm" title="Drop yours and take theirs"
                    on:click=move |ev| { to_field(&ev); start.set(take.clone()); mine.set(take.clone()); follow.run(()); }>"Use theirs"</button>
            </span>
        </div>
    }
    .into_any()
}

/// The fields of `v`, of type `ty` with the fields `model`, to read: the values, then the
/// derived fields without one, which say what they need.
fn fields_read(v: &Value, ty: &TypeOf, model: &[FieldSpec]) -> AnyView {
    let own = OwnId::of_item(v).filter(|_| ty.name() != DOC_TYPE);
    let none = serde_json::Map::new();
    let current = v["fields"].as_object().unwrap_or(&none);
    let spec = |k: &str| model.iter().find(|f| f.name == k);
    let written = (current.iter()).map(|(k, v)| (k.as_str(), Some(v), spec(k)));
    let without = (model.iter())
        .filter(|f| f.derive.is_some() && !current.contains_key(&f.name))
        .map(|f| (f.name.as_str(), None, Some(f)));
    let rows: Vec<AnyView> = (written.chain(without))
        .filter(|(k, ..)| *k != "key")
        .map(|(k, v, f)| field_row(ty, k, v, f, model, current, own.as_ref()))
        .collect();
    match rows.is_empty() {
        true => view! { <p class="muted">"No fields."</p> }.into_any(),
        false => view! { <dl class="fields">{rows}</dl> }.into_any(),
    }
}

/// A field's input in the edit form, labelled with its name as the model shows it: a fixed
/// value (enum, bool) chosen in a [`crate::choice::choice_box`] showing the values so, several
/// of a multiple enum ticked, text of several lines in a text area, anything else typed.
/// `sig` holds the value as written.
pub fn field_input(ty: &TypeOf, f: &FieldSpec, sig: RwSignal<String>) -> AnyView {
    let name = crate::words::name_text(ty, &f.name);
    let fixed: Vec<String> = match f.ty.as_str() {
        "bool" => vec!["true".into(), "false".into()],
        _ => f.values.clone(),
    };
    let chosen = !fixed.is_empty();
    let widget = if chosen && f.multiple {
        let choices = crate::words::value_choices(ty, &f.name, &fixed);
        let order = StoredValue::new(fixed);
        view! {
            <span class="choices" role="group" aria-label=name.clone()>
                {choices.into_iter().map(|c| {
                    let v = c.value.clone();
                    let on = move || sig.with(|s| s.split(',').any(|x| x.trim() == v));
                    let v2 = c.value.clone();
                    view! { <label class="check"><input type="checkbox" prop:checked=on on:change=move |ev| {
                        let tick = event_target_checked(&ev);
                        let now: Vec<String> = sig.with_untracked(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && *x != v2).collect());
                        // In the model's order; a value it no longer has is kept, after them.
                        let mut all = order.with_value(|o| o.iter().filter(|o| now.contains(o) || (tick && **o == v2)).cloned().collect::<Vec<_>>());
                        all.extend(now.iter().filter(|x| order.with_value(|o| !o.contains(x))).cloned());
                        sig.set(all.join(","));
                    }/><span>{c.shown}</span>{crate::choice::written_view(c.written)}</label> }
                }).collect_view()}
            </span>
        }
        .into_any()
    } else if chosen {
        let mut choices = vec![crate::choice::Choice {
            value: String::new(),
            shown: "—".into(),
            written: None,
            group: None,
            project: None,
        }];
        choices.extend(crate::words::value_choices(ty, &f.name, &fixed));
        crate::choice::choice_box(
            name.clone(),
            choices,
            sig.into(),
            Some("—"),
            None,
            Callback::new(move |v: String| sig.set(v)),
        )
    } else if f.long() {
        // As tall as its text, within reason; Markdown is also edited with the text editor
        // ("Edit" beside the value).
        let rows = move || sig.with(|t| t.lines().count() + 1).clamp(3, 12).to_string();
        view! { <textarea class="long" rows=rows spellcheck="true" aria-label=name.clone()
            placeholder=if f.ty == "markdown" { "Markdown, over several lines" } else { "Text, over several lines" }
            prop:value=move || sig.get() on:input=move |ev| sig.set(event_target_value(&ev))></textarea> }.into_any()
    } else {
        view! { <input type="text" aria-label=name.clone() placeholder=placeholder(&f.ty) prop:value=move || sig.get() on:input=move |ev| sig.set(event_target_value(&ev))/> }.into_any()
    };
    // A box or a group is not a labelable element: the label is a caption beside it.
    match !chosen {
        true => view! { <label>{crate::words::name_label(ty, &f.name)}{widget}</label> }.into_any(),
        false => view! { <div class="field-choice">{crate::words::name_label(ty, &f.name)}{widget}</div> }.into_any(),
    }
}

/// A field in the item pane: a derived one marked with its template, one of several lines
/// below its name across the pane; its name, and a fixed value, as the model shows them
/// (ADR 0037). `own`: the item, which has the Edit, for one of the project shown.
fn field_row(
    ty: &TypeOf,
    name: &str,
    v: Option<&Value>,
    spec: Option<&FieldSpec>,
    model: &[FieldSpec],
    fields: &serde_json::Map<String, Value>,
    own: Option<&OwnId>,
) -> AnyView {
    if let Some(src) = spec.and_then(|f| f.derive.clone()) {
        let tip = format!("Derived: {src}");
        let value = match v {
            Some(v) => crate::words::value_view(ty, name, v),
            None => {
                let n = needs(&src, model, fields);
                let why = if n.is_empty() {
                    "no value".to_string()
                } else {
                    format!("needs {}", n.join(", "))
                };
                view! { <span class="muted">"— "<span class="small">{why}</span></span> }.into_any()
            }
        };
        return view! {
            <dt class="derived" title=tip.clone()>{crate::words::name_text(ty, name)}<span class="derived-mark" aria-label="derived">{icon(Icon::Sigma)}</span></dt>
            <dd class="derived" title=tip>{value}</dd>
        }
        .into_any();
    }
    match (spec.filter(|f| f.long()), v) {
        (Some(f), Some(v)) => {
            // A document's have no item, but its project's references.
            let id = match ty.project() {
                None => Some(OwnId::or_empty(own)),
                Some(_) => None,
            };
            let edit = (f.ty == "markdown")
                .then(|| edit_field_button(own, name))
                .flatten();
            view! {
                <dt class="long">{crate::words::name_view(ty, name)}{edit}</dt>
                <dd class="long">{long_view(&f.ty, v, id, name)}</dd>
            }
            .into_any()
        }
        _ => view! { <dt>{crate::words::name_view(ty, name)}</dt><dd>{v.map(|v| crate::words::value_view(ty, name, v))}</dd> }.into_any(),
    }
}

/// Remove a link (tyr unlink), from the item that writes it.
pub fn unlink_button(this: &Value, l: &Value) -> AnyView {
    // Another project's item: its links are removed there.
    if !writable() || !removable(l) || this["project"].is_string() {
        return ().into_any();
    }
    let this_id = this["id"].as_str().unwrap_or("").to_string();
    let outgoing = l["outgoing"].as_bool().unwrap_or(true);
    // An outgoing link names its target as written: it may be missing (deleted).
    let other = if outgoing {
        l["target"].as_str().or(l["item"]["id"].as_str())
    } else {
        l["item"]["id"].as_str()
    }
    .unwrap_or("")
    .to_string();
    let (from, to) = if outgoing {
        (this_id, other)
    } else {
        (other, this_id)
    };
    let ty = l["type"].as_str().unwrap_or("").to_string();
    // Asked once, in place: a link removed by a stray click is hard to notice.
    let asking = RwSignal::new(false);
    let mark = format!("{from} {ty} {to}");
    let of = crate::keyboard::marked("data-unlink", &mark);
    let own = StoredValue::new(format!("button{of}"));
    let to_no = StoredValue::new(format!("{of} [data-no]"));
    let keep = move || {
        asking.set(false);
        own.with_value(|b| crate::keyboard::after(&[b]));
    };
    view! {
        {part(move || if asking.get() {
            let (mark, own) = (mark.clone(), mark.clone());
            let (from, to, ty) = (from.clone(), to.clone(), ty.clone());
            view! {
                <span class="confirm" data-unlink=own on:click=|ev| ev.stop_propagation()
                    on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" { ev.stop_propagation(); keep(); }>
                    "Unlink?"
                    <button class="sm danger" on:click=move |_| {
                        let next = beside_unlinked(&mark);
                        write("unlink", json!({"from": from, "to": to, "link_type": ty}), "Removed the link", move |r| {
                            asking.try_set(false);
                            let next: Vec<&str> = next.iter().skip(usize::from(r.is_ok())).map(String::as_str).collect();
                            crate::keyboard::after(&next);
                        });
                    }>"Yes"</button>
                    <button class="sm" data-no on:click=move |_| keep()>"No"</button>
                </span>
            }.into_any()
        } else {
            view! {
                <button class="icon sm x" data-unlink=mark.clone() title=format!("Remove the link (tyr unlink {})", ty) aria-label="Remove the link"
                    on:click=move |ev| { ev.stop_propagation(); asking.set(true); to_no.with_value(|n| crate::keyboard::to(&[n])); }>{icon(Icon::X)}</button>
            }.into_any()
        })}
    }
    .into_any()
}

/// The remove buttons that may have the keyboard once the link marked `mark` was to be
/// removed: its own, for one that stays, then the next link's, the one's before, Add link.
fn beside_unlinked(mark: &str) -> Vec<String> {
    let marks = crate::keyboard::marks("data-unlink");
    let k = marks.iter().position(|m| m == mark);
    let near = k.map(|k| [Some(k), Some(k + 1), k.checked_sub(1)]);
    (near.into_iter().flatten().flatten())
        .filter_map(|k| marks.get(k))
        .map(|m| format!("button{}", crate::keyboard::marked("data-unlink", m)))
        .chain(["[data-opens^=\"link/\"]".to_string()])
        .collect()
}

/// Whether link `l` of `show` is written in this project, so that `unlink` here can remove
/// it: an outgoing link is (into another project too); an incoming one only when its item
/// is not another project's, which writes it.
pub fn removable(l: &Value) -> bool {
    l["outgoing"] != false || l["item"]["project"].is_null()
}

/// Add a link from the item: the link types its type may have, then the target, in this
/// project or in another one the type reaches.
///
/// Built once per item, as [`fields_editor`]: a change to the item takes nothing away. The
/// button, for the heading of the links, and the form it opens below them.
pub fn add_link(v: Signal<Value>, gone: Signal<bool>) -> (AnyView, AnyView) {
    let hash = move || v.with_untracked(|v| v["hash"].clone());
    let v = v.get_untracked();
    let none = || (().into_any(), ().into_any());
    if !writable() || v["project"].is_string() {
        return none();
    }
    let from = v["id"].as_str().unwrap_or("").to_string();
    let item_type = v["type"].as_str().unwrap_or("").to_string();
    let types = link_types(&item_type);
    if types.is_empty() {
        return none();
    }
    let of = StoredValue::new((store().project(), Of::Link(from.clone())));
    let open = crate::effects::memo(move || of.with_value(|(_, of)| form_open(of)));
    let ty = RwSignal::new(types[0].0.clone());
    let target = RwSignal::new(String::new());
    let seen = StoredValue::new(crate::finder::Seen::default());
    // Opened with the link chosen before and not made.
    let names: Vec<String> = types.iter().map(|(n, _)| n.clone()).collect();
    let start = StoredValue::new(move || {
        let d = of.with_value(|(p, of)| drafts::open(p, of));
        let Some(d) = d.and_then(|d| serde_json::from_str::<Value>(&d.text).ok()) else {
            return;
        };
        let known = |n: &&str| names.iter().any(|x| x == n);
        if let (Some(t), Some(to)) = (d["type"].as_str().filter(known), d["to"].as_str()) {
            if let Ok(i) = serde_json::from_value(d["item"].clone()) {
                crate::finder::remember(&[i]);
            }
            // A draft of an earlier tyr has none: the link then waits for a review.
            let read = d["read"].as_str().unwrap_or("");
            seen.update_value(|s| s.chosen(to, read));
            ty.set(t.to_string());
            target.set(to.to_string());
        }
    });
    if open.get_untracked() {
        start.with_value(|f| f());
    }
    crate::effects::effect(move || {
        if !open.get() {
            return;
        }
        let (t, to) = (ty.get(), target.get());
        of.with_value(|(p, of)| match to.is_empty() {
            true => drafts::drop(p, of),
            false => {
                let item = untrack(|| crate::finder::known(&to));
                let read = seen.with_value(|s| s.of(&to));
                let d = json!({"type": t, "to": to, "item": item, "read": read});
                drafts::keep(p, of, "", &d.to_string());
            }
        });
    });
    let done = move || {
        of.try_with_value(|(p, of)| {
            open_form(of, false);
            drafts::drop(p, of);
            crate::keyboard::after(&[&crate::keyboard::opener(&of.key())]);
        });
        target.try_set(String::new());
        seen.try_set_value(Default::default());
    };
    let busy = RwSignal::new(false);
    // Escape and Cancel: at once, nothing typed is in it but a choice; that is kept while it
    // is being written, should it be refused.
    let out = move || match busy.get_untracked() {
        true => {
            of.with_value(|(_, of)| {
                open_form(of, false);
                crate::keyboard::after(&[&crate::keyboard::opener(&of.key())]);
            });
        }
        false => done(),
    };
    let unsaved = crate::effects::memo(move || {
        drafts::follow();
        of.with_value(|(p, of)| drafts::load(p, of)).is_some()
    });
    let from2 = from.clone();
    let ask = crate::effects::memo(move || tyr_core::api::wire::FindArgs {
        from: vec![item_type.clone()],
        link: Some(ty.get()),
        without: vec![from2.clone()],
        ..Default::default()
    });
    let submit = NodeRef::<leptos::html::Button>::new();
    // The target chosen, the next Enter links.
    let picked = Callback::new(move |(i, hash): (tyr_core::api::ItemSummary, String)| {
        let to = crate::finder::value(&i);
        seen.update_value(|s| s.chosen(&to, &hash));
        target.set(to);
        crate::keyboard::drawn(move || {
            let b = submit.try_get_untracked().flatten();
            b.inspect(|b| crate::keyboard::give(b)).is_some()
        });
    });
    let button = part(move || {
        (!open.get()).then(|| view! {
        <button class="sm ghost head-action" data-opens=of.with_value(|(_, of)| of.key()) on:click=move |ev| {
            let form = crate::shell::around(&ev, "section");
            start.with_value(|f| f());
            of.with_value(|(_, of)| open_form(of, true));
            crate::keyboard::within(form, ".edit-form .choice-btn");
        } title="Add a link (tyr link)">{icon(Icon::Plus)}{if unsaved.get() { "Add link (unfinished)" } else { "Add link" }}</button>
    })
    });
    let form = part(move || {
        open.get().then(|| {
            let from = from.clone();
            view! {
                <form class="edit-form inline" data-form=of.with_value(|(_, of)| of.key())
                    on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        out();
                    } else {
                        crate::leave::saves(&ev);
                    }
                    on:submit=move |ev| {
                    ev.prevent_default();
                    let to = target.get_untracked();
                    if to.is_empty() || busy.get_untracked() { return; }
                    busy.set(true);
                    let read = seen.with_value(|s| s.of(&to));
                    write("link", json!({"from": from, "to": to, "link_type": ty.get_untracked(), "expected": hash(), "to_read": read}), "Linked", move |r| {
                        busy.try_set(false);
                        if r.is_ok() { done(); }
                    });
                }>
                    <select aria-label="Link type" prop:value=move || ty.get()
                        on:change=move |ev| { ty.set(event_target_value(&ev)); target.set(String::new()); }>
                        {types.iter().map(|(n, _)| view! { <option value=n.clone()>{n.clone()}</option> }).collect_view()}
                    </select>
                    {crate::finder::target_box("Target", ask.into(), target.into(), picked)}
                    <button type="submit" class="primary" data-save node_ref=submit
                        aria-keyshortcuts="Control+Enter" title="Add the link (Ctrl+Enter): tyr link"
                        prop:disabled=move || busy.get() || gone.get() || target.with(String::is_empty)>"Link"</button>
                    <button type="button" on:click=move |_| out()>"Cancel"</button>
                </form>
            }
    })
    });
    (button, form)
}

/// What an item of another project, `project`, shown here offers in place of writes: "KEY
/// is in PROJECT: edit it there", the link going to it in its project; "read-only from
/// here" for a project served read-only (`--readonly`, or an external the opened project's
/// model marks `readonly: true`), the link then to view it.
fn elsewhere_note(v: &Value, project: &str) -> AnyView {
    let s = store();
    let name = v["key"]
        .as_str()
        .or(v["short_id"].as_str())
        .unwrap_or("")
        .to_string();
    let served = s.hello.with_untracked(|h| {
        (h.as_ref()).and_then(|h| h.projects.iter().find(|p| p.id == project).cloned())
    });
    // Read-only there: marked so by the model, or every project with `--readonly`.
    let (what, link) = elsewhere_words(
        &name,
        served.as_ref().map_or(project, |p| p.name.as_str()),
        served.as_ref().map(|p| p.readonly),
    );
    let to = (served.is_some()).then(|| crate::shell::other_route(project, &name));
    view! {
        <p class="muted small elsewhere-note">
            {what}
            {match to {
                Some(to) => crate::shell::route_chip(link.to_string(), format!("{name} in its project"), to),
                None => ().into_any(),
            }}
        </p>
    }
    .into_any()
}

/// [`elsewhere_note`]'s words: what it says, and its link's text (none when the project is
/// not served here: `read_only` is then `None`).
pub fn elsewhere_words(
    name: &str,
    project: &str,
    read_only: Option<bool>,
) -> (String, &'static str) {
    match read_only {
        Some(true) => (
            format!("{name} is in {project}, read-only from here: "),
            "view it there",
        ),
        Some(false) => (format!("{name} is in {project}: "), "edit it there"),
        None => (format!("{name} is in {project}, not served here."), ""),
    }
}

/// Insert reference… of an item, open while `referring`: beside its actions, which are drawn
/// again with every change of the item, as this is not.
pub fn refer_to(v: Signal<Value>, referring: RwSignal<bool>) -> AnyView {
    let name = v.with_untracked(|v| {
        (v["key"].as_str().or(v["short_id"].as_str()))
            .unwrap_or("")
            .to_string()
    });
    let hash = Signal::derive(move || v.with(|v| v["hash"].as_str().map(str::to_string)));
    let id = v.with_untracked(|v| v["id"].as_str().unwrap_or("").to_string());
    part(move || {
        referring.get().then(|| {
            let id = id.clone();
            let place = format!("Write into the text of {name}");
            let kind = crate::build::Kind::Reference;
            let close = move || crate::build::close_refer(referring, &id);
            crate::build::refer_form(name.clone(), place, hash, kind, Vec::new(), close)
        })
    })
}

/// The inspector's actions that write: new items, obsolete, delete; `referring`: whether
/// [`refer_to`] is open.
///
/// Drawn again with each answer about the item: a question open then (`asking`) stays, the
/// keyboard in it.
pub fn item_actions(v: &Value, referring: RwSignal<bool>, asking: Asking) -> AnyView {
    use crate::itemize::Beside;
    if let Some(p) = v["project"].as_str() {
        return elsewhere_note(v, p);
    }
    if let Some(why) = read_only_why(None) {
        return read_only_note(why, "actions-note");
    }
    if !writable() {
        return ().into_any();
    }
    let s = store();
    let id = v["id"].as_str().unwrap_or("").to_string();
    let name = v["key"]
        .as_str()
        .or(v["short_id"].as_str())
        .unwrap_or("")
        .to_string();
    // As the builder names what it writes into ([`refer_to`]).
    let named = StoredValue::new(name.clone());
    let hash = v["hash"].as_str().unwrap_or("").to_string();
    let ty = v["type"].as_str().unwrap_or("").to_string();
    let obsolete = v["obsolete"] == true;
    let Asking {
        confirm,
        retiring,
        turning,
        look,
        asked,
    } = asking;
    if untrack(|| asking.any()) {
        crate::keyboard::if_nowhere(&["[data-keep]"]);
    }
    // What the delete takes along is the server's to say, which refuses here what it would
    // then; the delete is of what was shown.
    // So with what goes when it is turned back into text (`back`).
    let to_delete = id.clone();
    let ask_delete = move |back: bool, then: Box<dyn FnOnce()>| {
        let args = match back {
            true => crate::itemize::back::looked_at(&to_delete),
            false => json!({"item": to_delete}),
        };
        let asked = asked.get_value();
        asked.read(0, "deleting", Some(args), move |r| match r {
            Ok(v) => {
                if look.with_untracked(|l| *l != v) {
                    look.set(v);
                }
                then();
            }
            Err(e) => {
                confirm.set(false);
                turning.set(false);
                store().toast(e.message, true);
            }
        });
    };
    let ask_delete = StoredValue::new_local(ask_delete);
    // Asked again with every change of the project: other items decide what it says too.
    crate::effects::effect(move || {
        s.index.track();
        let back = turning.get_untracked();
        if back || confirm.get_untracked() {
            let then = || crate::keyboard::if_nowhere(&["[data-keep]"]);
            ask_delete.with_value(|ask| ask(back, Box::new(then)));
        }
    });
    // The form stands where the item will be, not here (`itemize`): this pane is drawn again
    // with every change.
    let (id1, id2, h1) = (id.clone(), id.clone(), hash.clone());
    let delete = Callback::new(move |()| {
        // The focus goes beside the item, not to an address that names nothing.
        let next = s.index.with_untracked(|i| i.beside(&id2));
        write(
            "delete",
            look.with_untracked(|l| {
                json!({"items": [id2], "expected": [l["hash"]], "force": l["force"], "shown": l["released"].as_str().unwrap_or("")})
            }),
            "Deleted",
            move |r| {
                if r.is_ok() {
                    match &next {
                        Some(k) => store().focus_row(k),
                        None => store().clear_focus(),
                    }
                    crate::keyboard::after(&[".tree"]);
                }
            },
        );
    });
    // Asked only while active items link to it.
    let link_here = if obsolete { None } else { obsolete_question(v) };
    let retire = Callback::new(move |()| {
        let done = if obsolete {
            "Brought back"
        } else {
            "Marked obsolete"
        };
        let args = json!({"item": id1, "undo": obsolete, "expected": h1});
        // The buttons are drawn again with the change, which may come before the answer.
        crate::keyboard::after(&[RETIRE]);
        write("obsolete", args, done, |_| {
            crate::keyboard::after(&[RETIRE])
        });
    });
    let no_way = match crate::itemize::ways(&ty).is_empty() {
        true => Some("No link type in the model reaches this item's type from another"),
        false => obsolete.then_some("This item is obsolete: bring it back to link to it"),
    };
    // Its text kept as the document's prose (ADR 0039): a Markdown item nothing links to.
    // Followed: the items that link to it may come after it.
    let back = crate::itemize::turn_back_blocked(v).get();
    let id3 = StoredValue::new(id.clone());
    // Not a callback of this drawing: the answer may come once the actions are drawn anew.
    let turn_now = move |id: String| {
        let hash = look.with_untracked(|l| l["hash"].clone());
        crate::itemize::back::turn_back(vec![id], vec![hash]);
    };
    let id4 = id.clone();
    let turn = Callback::new(move |()| turn_now(id4.clone()));
    let new_from = StoredValue::new((id.clone(), name.clone()));
    let new = move |how| new_from.with_value(|(i, n)| crate::itemize::open_beside(i, n, how));
    let is_moving =
        crate::effects::memo(move || new_from.with_value(|(i, _)| crate::moving::is_open(i)));
    view! {
        <div class="actions">
            <button class="sm" data-new="after" on:click=move |_| new(Beside::After) title="New item after this one, in its file (tyr create --after); in a source file its place is asked for">{icon(Icon::Plus)}"New after"</button>
            <button class="sm" data-new="like" on:click=move |_| new(Beside::Like) title="New item after this one with its short fields and links upstream (tyr create --like)">{icon(Icon::Copy)}"New like this…"</button>
            <button class="sm" data-new="down" on:click=move |_| new(Beside::Down) prop:disabled=no_way.is_some()
                title=no_way.unwrap_or("New item downstream, linked to this one (tyr create --link)")>{icon(Icon::Down)}"New downstream"</button>
            <button class="sm" data-move aria-expanded=move || is_moving.get().to_string() on:click=move |_| new_from.with_value(|(i, _)| crate::moving::ask(i))
                title="Move it under another heading, next to another item or into another file (tyr move)">{icon(Icon::Move)}"Move…"</button>
            <button class="sm" data-split on:click=move |_| new_from.with_value(|(i, _)| crate::splitting::open(i)) prop:disabled=obsolete
                title="Make two items of this one: deal out its text, and the links to it">{icon(Icon::Split)}"Split…"</button>
            <button class="sm" data-opens=new_from.with_value(|(i, _)| crate::build::refers(i)) on:click=move |_| named.with_value(|n| crate::build::toggle_refer(referring, n)) title="Write a reference, a list kept by a query, or a table into its text (tyr ref)">{icon(Icon::Reference)}"Insert reference…"</button>
            {part(move || match link_here.clone().filter(|_| retiring.get()) {
                Some(ask) => confirm_view(ask, "Mark obsolete", retiring, RETIRE, retire),
                None => {
                    let asks = link_here.is_some();
                    view! {
                        <button class="sm" data-ask="obsolete" on:click=move |ev| if asks { open_confirm(&ev, retiring) } else { retire.run(()) }
                            title="tyr obsolete">{icon(if obsolete { Icon::Undo } else { Icon::Archive })}{if obsolete { "Bring back" } else if asks { "Mark obsolete…" } else { "Mark obsolete" }}</button>
                    }.into_any()
                }
            })}
            {part(move || if turning.get() {
                let ask = look.with(|l| crate::itemize::back::question(&crate::itemize::back::says(l)));
                confirm_view(ask, "Turn back", turning, "[data-ask='back']", turn)
            } else {
                view! { <button class="sm" data-ask="back" prop:disabled=back.is_some()
                title=back.clone().map_or("Take its tags, fields and links off: its text stays where it is, as the document's prose (tyr delete --keep-text)".to_string(), |w| format!("Turn back into text: {w}"))
                on:click=move |ev| {
                    let around = crate::shell::around(&ev, ".actions");
                    let id = id3.get_value();
                    confirm.set(false);
                    ask_delete.with_value(|ask| ask(true, Box::new(move || {
                        if look.with_untracked(|l| crate::itemize::back::says(l).is_empty()) {
                            return turn_now(id);
                        }
                        turning.set(true);
                        crate::keyboard::within(around, "[data-keep]");
                        crate::keyboard::if_nowhere(&["[data-keep]"]);
                    })));
                }>{icon(Icon::Undo)}"Turn back into text"</button> }.into_any()
            })}
            {part(move || if confirm.get() {
                confirm_view(look.with(delete_question), "Delete", confirm, "[data-ask='delete']", delete)
            } else {
                view! { <button class="sm danger-ghost" data-ask="delete" on:click=move |ev| {
                    let around = crate::shell::around(&ev, ".actions");
                    turning.set(false);
                    ask_delete.with_value(|ask| ask(false, Box::new(move || {
                        confirm.set(true);
                        crate::keyboard::within(around, "[data-keep]");
                        // The actions may be drawn anew since the click.
                        crate::keyboard::if_nowhere(&["[data-keep]"]);
                    })));
                } title="tyr delete: only an item nothing links to; in a source file its comment, never code">{icon(Icon::Trash)}"Delete…"</button> }.into_any()
            })}
        </div>
        {part(move || is_moving.get().then(|| new_from.with_value(|(_, n)| crate::moving::form(Signal::stored(n.clone())))))}
    }
    .into_any()
}

/// The questions open in the item pane's actions: whether to delete the item, to turn it back
/// into text (one of these two at a time), and to mark it obsolete.
#[derive(Clone, Copy)]
pub struct Asking {
    confirm: RwSignal<bool>,
    retiring: RwSignal<bool>,
    turning: RwSignal<bool>,
    /// What the delete or turning back asked about would do, as the server says it.
    look: RwSignal<Value>,
    /// Its question on its way, which the actions drawn anew do not end.
    asked: StoredValue<crate::latest::Latest>,
}

impl Asking {
    /// Whether one is open (followed).
    pub fn any(self) -> bool {
        self.confirm.get() || self.retiring.get() || self.turning.get()
    }

    pub fn new() -> Self {
        Asking {
            confirm: RwSignal::new(false),
            retiring: RwSignal::new(false),
            turning: RwSignal::new(false),
            look: RwSignal::new(Value::Null),
            asked: StoredValue::new(crate::latest::Latest::of_view()),
        }
    }
}

const RETIRE: &str = "[data-ask='obsolete']";

/// Where a [`confirm_view`] may stand.
const CONFIRMS: &str = ".actions, .choose-bar";

/// The question of a confirm opened by [`open_confirm`], in place of its button: `yes` runs
/// `go`; **Keep** or Escape closes it, the keyboard back on that `button` (a selector).
pub(crate) fn confirm_view(
    ask: String,
    yes: &'static str,
    asking: RwSignal<bool>,
    button: &'static str,
    go: Callback<()>,
) -> AnyView {
    let label = ask.clone();
    let back = move |around: Option<web_sys::Element>| {
        asking.set(false);
        crate::keyboard::within(around, button);
    };
    view! {
        <span class="confirm" role="group" aria-label=label
            on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" {
                ev.prevent_default();
                ev.stop_propagation();
                back(crate::shell::around(&ev, CONFIRMS));
            }>
            {ask}
            <button class="sm danger" on:click=move |_| { asking.set(false); go.run(()); }>{yes}</button>
            <button class="sm" data-keep on:click=move |ev| back(crate::shell::around(&ev, CONFIRMS))>"Keep"</button>
        </span>
    }
    .into_any()
}

/// Ask first, in place of the button pressed: the keyboard goes to what changes nothing.
fn open_confirm(ev: &web_sys::MouseEvent, asking: RwSignal<bool>) {
    let around = crate::shell::around(ev, ".actions");
    asking.set(true);
    crate::keyboard::within(around, "[data-keep]");
}

/// What Mark obsolete asks for the item `show` gave as `v`: only while active items link
/// to it, naming them, since their links would then be to an obsolete item.
pub fn obsolete_question(v: &Value) -> Option<String> {
    const NAMED: usize = 5;
    let mut names: Vec<String> = Vec::new();
    for l in v["links_in"].as_array().into_iter().flatten() {
        if l["item"]["obsolete"] == true {
            continue;
        }
        let name = crate::views::name_of(&l["item"]);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let n = names.len();
    if n == 0 {
        return None;
    }
    if n > NAMED {
        names.truncate(NAMED);
        names.push(format!("{} more", n - NAMED));
    }
    let last = names.pop().unwrap_or_default();
    let who = match names.is_empty() {
        true => last,
        false => format!("{} and {last}", names.join(", ")),
    };
    Some(match n {
        1 => format!("Mark it obsolete? {who} still links to it."),
        _ => format!("Mark it obsolete? {who} still link to it."),
    })
}

/// The delete confirm's question: what the server says the delete would do (`look`).
pub fn delete_question(look: &Value) -> String {
    let says = look["says"].as_array().into_iter().flatten();
    let says = says.filter_map(|s| s["text"].as_str());
    std::iter::once("Delete it?")
        .chain(says)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The choices of a new item downstream of an item of type `ty`: each type with a link
/// type that reaches `ty` (not one written downwards), with the link type's name, once
/// each, though the model has several rules of that name (one for coverage, say).
pub fn downstream_choices(m: &Value, ty: &str) -> Vec<(String, String)> {
    let mut choices: Vec<(String, String)> = Vec::new();
    for l in m["links"].as_array().into_iter().flatten() {
        let reaches = l["to"]
            .as_array()
            .is_some_and(|t| t.iter().any(|x| x == ty));
        if !reaches || l["direction"] == "down" {
            continue;
        }
        for f in l["from"].as_array().into_iter().flatten() {
            if let (Some(f), Some(n)) = (f.as_str(), l["name"].as_str()) {
                let c = (f.to_string(), n.to_string());
                if !choices.contains(&c) {
                    choices.push(c);
                }
            }
        }
    }
    choices
}

/// [`text_editor`] once the item's text is read (at once when it has been): built once,
/// with "Loading…" until then.
pub fn text_editor_read(
    row: &Row,
    field: Option<String>,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> AnyView {
    let s = store();
    let row = row.clone();
    let id = row.id.clone();
    // The text it starts from, kept once read: the editor is not built again.
    let start = Memo::new(
        move |prev: Option<&Option<crate::state::Detail>>| match prev {
            Some(Some(d)) => Some(d.clone()),
            _ => s.detail(&id),
        },
    );
    let ready = crate::effects::memo(move || start.with(Option::is_some));
    // One editor for every caller: a closure type of its own would copy it. Run with
    // `try_run`: a save's answer may come after the editor is gone.
    let close = Callback::new(move |()| {
        close();
        crate::keyboard::after(&[]);
    });
    part(move || match ready.get() {
        true => start
            .get_untracked()
            .map(|d| text_editor(&row, field.clone(), d, close))
            .unwrap_or_else(|| ().into_any()),
        false => crate::shell::loading_block("Loading…"),
    })
}

/// What the editor does when the item changed while it is open ([`on_change`]).
#[derive(Debug, PartialEq)]
pub(crate) enum Follow {
    /// Nothing typed: take theirs.
    Take,
    /// Theirs left the edited text as it was: only the hash moves.
    Rebase,
    /// Both changed different lines: the merge, with how many of their lines it took.
    Merged(tyr_core::diff::Merged),
    /// Both changed the same lines, or where the draft started is not known: the user
    /// chooses.
    Ask,
}

/// How to follow a change of the item: `text` is the typed text, `orig` the text on
/// disk it was opened on, `started` where the typing started (None for a restored draft,
/// whose start is not known), `now` the text on disk now. A restored draft of the item's
/// text is never rebased or merged: what it started from is not known. What was typed is on
/// disk already where the editor was closed while it was saved: nothing to choose.
pub(crate) fn on_change(
    text: &str,
    orig: &str,
    started: Option<&str>,
    now: &str,
    field: bool,
) -> Follow {
    if text == orig || text == now {
        return Follow::Take;
    }
    if now == orig && (started.is_some() || field) {
        return Follow::Rebase;
    }
    match started.map(|from| tyr_core::diff::merge(from, text, now)) {
        Some(Ok(m)) => Follow::Merged(m),
        _ => Follow::Ask,
    }
}

/// How many of their lines Keep mine drops: their changes since the typing started, or,
/// for a restored draft, the lines where theirs differs from mine.
pub(crate) fn dropped(started: Option<&str>, mine: &str, theirs: &str) -> usize {
    let from = started.unwrap_or(mine);
    tyr_core::diff::merge(from, from, theirs).map_or(0, |m| m.theirs_lines)
}

/// What the editor edits in an item's detail: its text, or a field's value.
fn edited(d: &crate::state::Detail, field: Option<&str>) -> String {
    match field {
        Some(f) => d.fields.get(f).map(value_text).unwrap_or_default(),
        None => d.data.clone(),
    }
}

/// The plain-mode text editor of an item: its text as written (the data view: without
/// comment markers), saved with `tyr set --text` and the hash it started from; or, with
/// `field`, a Markdown field's value, saved with `tyr set NAME=…` (ADR 0027). When the
/// item changes meanwhile, a banner offers to compare, keep mine or use theirs; a change
/// that leaves the edited text as it was is taken in silently, and one to other lines than
/// those typed in is merged into the typed text ([`on_change`]).
pub fn text_editor(
    row: &Row,
    field: Option<String>,
    start: crate::state::Detail,
    close: Callback<()>,
) -> AnyView {
    let s = store();
    let project = s.project();
    let item_id = row.id.clone();
    // A field's draft is kept apart from the text's.
    let of = match &field {
        Some(f) => Of::Field(item_id.clone(), f.clone()),
        None => Of::Text(item_id.clone()),
    };
    let form = of.key();
    let name = crate::views::name_now(row);
    let fd = StoredValue::new(field.clone());
    let pick = move |d: &crate::state::Detail| fd.with_value(|f| edited(d, f.as_deref()));
    let start_text = pick(&start);
    let label = {
        let of = field
            .as_ref()
            .map(|f| crate::words::name_text(&TypeOf::own(&row.ty), f));
        crate::effects::memo(move || {
            format!("{} of {}", of.as_deref().unwrap_or("Text"), name.get())
        })
    };
    let (base, text, restored) = match drafts::open(&project, &of) {
        Some(d) if d.text != start_text => (d.base, d.text, true),
        _ => (start.hash.clone(), start_text.clone(), false),
    };
    // The rich editor unless the user chose Markdown; text with CR is edited as written.
    let rich =
        RwSignal::new(saved("tyr-editor").as_deref() != Some("plain") && !text.contains('\r'));
    // Where the draft started, for the three-way compare (unknown for a restored draft).
    let started = RwSignal::new((!restored).then(|| start_text.clone()));
    let file = row.file.clone();
    let refs_in = StoredValue::new(field.is_none().then(|| (file.clone(), item_id.clone())));
    // The text as it was on disk: a restored draft differs from it, and is not replaced
    // when the item changes (the banner asks instead).
    let orig = RwSignal::new(start_text.clone());
    let base = RwSignal::new(base);
    let text = RwSignal::new(text);
    let compare = RwSignal::new(false);
    let busy = RwSignal::new(false);
    // Why the last save was refused, and whether that is the item having changed.
    let saved_err = RwSignal::new(None::<(bool, String)>);
    let leave = Leave::new();
    let (i0, i1) = (item_id.clone(), item_id.clone());
    // Whether the item is still there, by its hash in the index.
    let now = crate::effects::memo(move || {
        let i = i0.clone();
        s.index.with(|x| x.find(&i).map(|r| r.hash.clone()))
    });
    // Theirs: the item's text as it is now, once read.
    let theirs = crate::effects::memo(move || {
        now.get()?;
        s.detail(&i1)
    });
    // Their change taken into the typed text: how many of their lines.
    let merged = RwSignal::new(None::<usize>);
    // Whether a choice between the two is waited for.
    let asked = StoredValue::new(false);
    // The item changed: followed, taken in or merged when nothing needs choosing. Looked at
    // again when the base moves: a choice made, like a merge, answers the save refused for it.
    crate::effects::effect(move || {
        // What a save writes comes back as a change: looked at once it has answered.
        if busy.get() {
            return;
        }
        base.track();
        let Some(r) = theirs.get() else {
            return;
        };
        let (mut asks, mut over) = (false, asked.get_value());
        if r.hash != base.get_untracked() {
            let now = pick(&r);
            let follow = started.with_untracked(|from| {
                on_change(
                    &text.get_untracked(),
                    &orig.get_untracked(),
                    from.as_deref(),
                    &now,
                    fd.with_value(Option::is_some),
                )
            });
            match follow {
                Follow::Take | Follow::Merged(_) => {
                    if let Follow::Merged(m) = follow {
                        text.set(m.text);
                        merged.set(Some(m.theirs_lines));
                        over = true;
                    } else {
                        text.set(now.clone());
                    }
                    orig.set(now.clone());
                    started.set(Some(now));
                    base.set(r.hash.clone());
                }
                Follow::Rebase => base.set(r.hash.clone()),
                Follow::Ask => asks = true,
            }
        }
        asked.set_value(asks);
        if over && !asks {
            saved_err.update(|e| drop(e.take_if(|(changed, _)| *changed)));
        }
    });
    // What is typed is kept, unless it is as it was.
    let pid = StoredValue::new((project.clone(), of));
    let kept = move |t: &str| {
        let same = orig.with_untracked(|o| o == t);
        pid.with_value(|(p, of)| match same {
            true => drafts::drop(p, of),
            false => drafts::keep(p, of, &base.get_untracked(), t),
        });
    };
    // A draft follows its base (Keep mine, Use theirs), so a reload offers the same choice.
    crate::effects::effect(move || {
        base.track();
        text.with_untracked(|t| kept(t));
    });
    let conflict = move || match (now.get(), theirs.get()) {
        (None, _) => Some(None),
        _ if busy.get() => None,
        (_, Some(r)) if r.hash != base.get() => Some(Some(r)),
        _ => None,
    };
    let item2 = item_id.clone();
    let do_save = move |expected: String| {
        let (p, of) = pid.get_value();
        let (sent, written) = (drafts::mine(&p, &of), text.get_untracked());
        // References, lists and tables added in the editor are tags only: their text is
        // written after the save, as `check --fix` does, in this file. Decided now: the
        // editor may be gone when the answer comes.
        let fix_refs = fd.with_value(Option::is_none)
            && needs_fix(&orig.get_untracked(), &text.get_untracked());
        busy.set(true);
        saved_err.set(None);
        let args = match fd.get_value() {
            Some(f) => {
                json!({"item": item2.clone(), "fields": [format!("{f}={}", text.get_untracked())], "expected": expected})
            }
            None => {
                json!({"item": item2.clone(), "text": text.get_untracked(), "expected": expected})
            }
        };
        write_text("set", args, "Saved", fix_refs, move |r| {
            // More was typed meanwhile: it goes on, from the text just written.
            let more = text.try_with_untracked(|t| *t != written) == Some(true);
            if more && r.is_ok() {
                orig.set(written.clone());
                started.set(Some(written));
            }
            busy.try_set(false);
            match r {
                Ok(_) => {
                    drafts::saved(&p, &of, sent.as_ref());
                    // The editor may be gone by now (the user moved on): try.
                    if !more {
                        close.try_run(());
                    }
                }
                Err(e) => {
                    saved_err.try_set(Some((item_changed(&e), e.message)));
                    // Save, disabled while it waited, let the keyboard go.
                    crate::keyboard::if_nowhere(&[".text-editor :is(.rich, textarea.plain)"]);
                }
            }
        });
    };
    let do_save = StoredValue::new_local(do_save);
    // Escape and Cancel.
    let out = move || {
        if crate::leave::builder_first(".text-editor") {
            return;
        }
        if busy.get_untracked() {
            // Being written: kept, should it be refused.
        } else if leave.now(text.with_untracked(|t| orig.with_untracked(|o| o != t))) {
            pid.with_value(|(p, of)| drafts::drop(p, of));
        } else {
            return;
        }
        close.try_run(());
    };
    let at = NodeRef::<leptos::html::Div>::new();
    // The editor takes the keys when the user opened it, and after a switch between Rich
    // text and Markdown.
    let taking = StoredValue::new(OPENED.with(|o| o.replace(false)));
    crate::effects::effect(move || {
        rich.track();
        if at.get().is_some()
            && taking.try_update_value(|t| std::mem::replace(t, true)) == Some(true)
        {
            write_in(at);
        }
    });
    let save_tip = if field.is_some() {
        "Save (Ctrl+Enter): tyr set NAME=…, refused if the item changed meanwhile"
    } else {
        "Save (Ctrl+Enter): tyr set --text, refused if the item changed meanwhile"
    };
    view! {
        <div class="text-editor" node_ref=at data-form=form
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                // The editor's lists and popups keep theirs; what lies over the page goes first.
                let over = s.find.open.get_untracked() || s.panes.drawer.with_untracked(Option::is_some);
                if ev.key() == "Escape" && !ev.is_composing() && !over {
                    ev.prevent_default();
                    ev.stop_propagation();
                    out();
                } else {
                    crate::leave::saves(&ev);
                }
            }>
            {restored.then(|| view! { <p class="notice">"Your unsaved text from before is back."</p> })}
            {part(move || merged.get().map(|n| view! {
                <p class="notice">{format!(
                    "Merged their change ({n} line{}) into your text: Save writes both.",
                    if n == 1 { "" } else { "s" }
                )}</p>
            }))}
            {part(move || conflict().map(|c| match c {
                None => view! {
                    <div class="banner err">
                        <strong>{format!("{} was deleted outside this window.", name.get())}</strong>
                        " Your text is kept here; copy it, or discard it."
                    </div>
                }.into_any(),
                Some(r) => {
                    let (r2, r3) = (r.clone(), r.clone());
                    let n = dropped(started.get().as_deref(), &text.get(), &pick(&r));
                    let drops = format!("Keep mine drops their change of {n} line{}.", if n == 1 { "" } else { "s" });
                    view! {
                        <div class="banner">
                            <strong>{format!("{} changed outside this window.", name.get())}</strong>
                            " Compare your text with theirs, then keep one. " {drops.clone()}
                            <div class="form-actions">
                                <button on:click=move |_| compare.update(|c| *c = !*c)>{part(move || if compare.get() { "Hide compare" } else { "Compare" })}</button>
                                <button on:click=move |_| { base.set(r2.hash.clone()); write_in(at); } title=format!("Save yours over theirs. {drops}")>"Keep mine"</button>
                                <button on:click=move |_| { let t = pick(&r3); orig.set(t.clone()); started.set(Some(t.clone())); text.set(t); saved_err.set(None); base.set(r3.hash.clone()); write_in(at); } title="Drop yours and take theirs">"Use theirs"</button>
                            </div>
                        </div>
                    }.into_any()
                }
            }))}
            {part(move || (compare.get()).then(|| theirs.get().map(|r| {
                // Each side compared with where both started; without it, yours with theirs.
                let (left, right) = match started.get() {
                    Some(from) => (
                        ("They changed", crate::wdiff::html(&crate::wdiff::diff(&from, &pick(&r)))),
                        ("You changed", crate::wdiff::html(&crate::wdiff::diff(&from, &text.get()))),
                    ),
                    None => (
                        ("Theirs (now on disk)", crate::md::escape(&pick(&r))),
                        ("Yours, compared with theirs", crate::wdiff::html(&crate::wdiff::diff(&pick(&r), &text.get()))),
                    ),
                };
                view! {
                    <div class="compare">
                        <div><h4>{left.0}</h4><pre class="wdiff" inner_html=left.1></pre></div>
                        <div><h4>{right.0}</h4><pre class="wdiff" inner_html=right.1></pre></div>
                    </div>
                }
            })))}
            {crate::wysiwyg::text_box(
                rich,
                text,
                label.into(),
                Callback::new(move |md: String| {
                    leave.stay();
                    kept(&md);
                    text.set(md);
                }),
                Callback::new(move |()| if conflict().is_none() && !busy.get_untracked() { do_save.with_value(|f| f(base.get_untracked())); }),
                // References are written into an item's text, not into a field.
                refs_in.get_value(),
                crate::wysiwyg::Headings::One,
                (Signal::derive(move || orig.with(|t| t.contains('\r'))), 0),
            )}
            {part(move || saved_err.get().map(|(_, e)| view! { <p class="error-text">{crate::shell::said(&e)}</p> }))}
            <div class="form-actions">
                <button class="primary" data-save disabled=move || busy.get() || conflict().is_some() aria-busy=move || busy.get().to_string()
                    on:click=move |_| do_save.with_value(|f| f(base.get_untracked()))
                    title=save_tip>{part(move || busy.get().then(crate::icons::spinner))}"Save"</button>
                <button on:click=move |_| out()>"Cancel"</button>
                {leave.note("Ctrl+Enter saves. Refused if the item changed meanwhile.")}
            </div>
        </div>
    }
    .into_any()
}

/// Whether `after` holds a tag that `before` does not, of what the editor writes as tags
/// only: references without their text (`<tyr-ref target="…"/>`), lists, queries and
/// tables (`/` List of items…, Table of items…), each compared as written, so that one
/// put in place of another counts. Then `assign_ids` on the file writes their text after
/// the save ([`write_text`]).
pub fn needs_fix(before: &str, after: &str) -> bool {
    fn tags(t: &str) -> std::collections::HashMap<&str, usize> {
        let mut n = std::collections::HashMap::new();
        for (i, _) in t.match_indices("<tyr-") {
            let tag = &t[i..t[i..].find('>').map_or(t.len(), |e| i + e + 1)];
            let bare = tag.starts_with("<tyr-ref") && tag.ends_with("/>");
            if bare
                || ["<tyr-query", "<tyr-list", "<tyr-table"]
                    .iter()
                    .any(|b| tag.starts_with(b))
            {
                *n.entry(tag).or_default() += 1;
            }
        }
        n
    }
    let had = tags(before);
    tags(after)
        .into_iter()
        .any(|(t, k)| had.get(t).copied().unwrap_or(0) < k)
}

/// What the rich editor tells the switch above it: it cannot keep the text, and why. A
/// context, so that each editor's own Markdown area takes over.
#[derive(Clone, Copy)]
pub struct EditorMode {
    pub rich: RwSignal<bool>,
    pub why: RwSignal<Option<String>>,
}

/// The text editors' **Rich text | Markdown** switch (an item's text, a document's prose),
/// the choice kept in `tyr-editor`; `cr`: the text has CR line ends, which only the
/// Markdown editor keeps. Under it, why a text is edited as Markdown whatever the choice
/// ([`EditorMode`]). One view for both editors: two copies cost the wasm.
pub fn mode_switch(rich: RwSignal<bool>, cr: Signal<bool>) -> AnyView {
    let why = RwSignal::new(None::<String>);
    provide_context(EditorMode { rich, why });
    view! {
        <div class="seg mode" role="group" aria-label="Editor">
            <button type="button" aria-pressed=move || rich.get().to_string() class:active=move || rich.get()
                on:click=move |_| { why.set(None); rich.set(true); save("tyr-editor", "rich"); }
                disabled=move || cr.get()
                title=move || if cr.get() {
                    "This text has CR LF line ends, which only the Markdown editor keeps"
                } else {
                    "Edit as rendered text; blocks it cannot keep are edited as Markdown"
                }>"Rich text"</button>
            <button type="button" aria-pressed=move || (!rich.get()).to_string() class:active=move || !rich.get()
                on:click=move |_| { why.set(None); rich.set(false); save("tyr-editor", "plain"); }
                title="Edit the Markdown as written in the file">"Markdown"</button>
        </div>
        <p class="mode-why" role="status">{part(move || match cr.get() {
            true => Some("This text has CR LF line ends, which Rich text can't keep, so it is edited as Markdown.".to_string()),
            false => why.get(),
        })}</p>
    }
    .into_any()
}

/// Mark `link` reviewed (tyr review ITEM --to TARGET --link TYPE --expected HASH), `args` as
/// `review` takes it (`views::to_mark`); refused when its target or its own item changed since
/// they were read (`expected`, `expected_item`). `then` learns whether the write answered that it was marked,
/// and whether it was refused for such a change.
pub fn mark_reviewed(args: Value, link: &Value, then: impl FnOnce(bool, bool) + 'static) {
    use tyr_core::api::review::{changed_while_read, not_waiting};
    let (project, link) = (store().project(), link.clone());
    // The link alone, as the list has it now.
    let mut still = args.clone();
    still["list"] = json!(true);
    still["reviewed_version"] = json!(false);
    if let Some(o) = still.as_object_mut() {
        o.retain(|k, _| !k.starts_with("expected"));
    }
    // Off its button at once, to the list: drawn again, it is the next link's, and the same key
    // would mark that one too.
    if crate::keyboard::is_in("#mark-reviewed") {
        crate::keyboard::now(&["#review-list"]);
    }
    let made = crate::views::review_marking();
    write_in_form("review", args, crate::state::MARKED, move |r| {
        made(r.as_ref().ok());
        let mut changed = false;
        if let Err(e) = r.as_ref().map_err(Clone::clone) {
            let target = crate::views::name_of(&link["target"]);
            let why = changed_while_read(&target, &e.kind, &e.message);
            changed = why.is_some();
            spawn_local(async move {
                let said = match why {
                    None => e.message,
                    // Changed back to what was reviewed: nothing to look at again.
                    Some(said) => match api::read(&project, "review", still).await {
                        Ok(v) if v["links"].as_array().is_some_and(Vec::is_empty) => {
                            let item = crate::views::name_of(&link["item"]);
                            let ty = link["type"].as_str().unwrap_or("");
                            not_waiting(&format!("{item} {ty} → {target}"), true)
                        }
                        _ => said,
                    },
                };
                store().toast(said, true);
            });
        }
        then(r.is_ok_and(|v| v["reviewed"] == true), changed);
        crate::keyboard::after(&["#review-list"]);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="a6e560b0-36a6-40f6-9371-37d6f83fee8e" type="unittest">
    /// Only a refusal because the item changed goes with the choice between the two texts: a
    /// merge left unresolved in the file, a conflict too, and any other reason stay said.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_choice_answers_only_a_changed_item() {
        let e = |kind: &str, message: &str| ApiError {
            kind: kind.into(),
            message: message.into(),
        };
        let changed = "P-1 changed since it was read (its hash is a, not b); read it again";
        let unresolved = "a.md:3 holds an unresolved merge conflict; resolve it first";
        assert!(item_changed(&e("conflict", changed)));
        assert!(!item_changed(&e("conflict", unresolved)));
        assert!(!item_changed(&e("invalid", "field 'owner': not a name")));
        assert_eq!(refusal(&[], &e("conflict", changed)).2, CHANGED);
        assert_eq!(refusal(&[], &e("conflict", unresolved)).2, unresolved);
    }

    /// <tyr-item id="8903919e-70b3-4320-9c0c-d4a5cbde7392" type="unittest">
    /// The form of the fields offers the title as it is written, where its Markdown makes it
    /// differ from the title shown, so that saving another word keeps `\*all\*`.
    /// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_title_is_offered_as_written() {
        let v = json!({"title": "Keep *all*", "title_source": r"Keep \*all\*"});
        assert_eq!(title_written(&v), r"Keep \*all\*");
        assert_eq!(title_written(&json!({"title": "Range [°C]"})), "Range [°C]");
    }

    /// <tyr-item id="def6592b-cbf3-409d-b15b-089687cb9a29" type="unittest">
    /// The notice after a link was written says that it waits for a review and why, and that Review
    /// has it, in place of the check's line that says the same; so for the links of a new item, the
    /// first of several with how many more. A link that counts as reviewed is told as before.
    /// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_that_waits_is_said_with_the_reason() {
        let link = |why: Value| {
            let v = json!({"from": {"key": "SW-1"}, "to": {"key": "SYS-2"}, "link_types": ["refines"],
                "changed": true, "to_review": why,
                "findings": ["[unreviewed-link] SW-1 refines SYS-2", "[other] x"]});
            told(&v, "Linked", None)
        };
        assert_eq!(
            link(json!("to be reviewed: it changed since you chose it")),
            ("Linked: SW-1 refines SYS-2, to be reviewed: it changed since you chose it (see Review) — check: [other] x".to_string(), true)
        );
        let (t, _) = link(Value::Null);
        assert!(
            t.starts_with("Linked: SW-1 refines SYS-2 — check: [unreviewed-link]"),
            "{t}"
        );
        let new = |all: Value| {
            told(
                &json!({"key": "SW-9", "file": "a.md", "line": 3, "to_review": all}),
                "Created",
                None,
            )
        };
        let why = "refines SYS-2, to be reviewed: it changed since you chose it";
        assert_eq!(
            new(json!([why])),
            (format!("Created SW-9 at a.md:3; {why} (see Review)"), true)
        );
        let (t, _) = new(json!([why, "tests SYS-3, x", "tests SYS-4, x"]));
        assert!(
            t.ends_with(&format!("; {why} (and 2 more) (see Review)")),
            "{t}"
        );
        assert_eq!(
            new(json!([])),
            ("Created SW-9 at a.md:3".to_string(), false)
        );
    }

    /// <tyr-item id="24a70b55-34f0-47a3-81a4-751381ea41e3" type="unittest">
    /// A link is offered for removal when it is written here: an outgoing one (into another
    /// project too) and an incoming one from this project, not one whose item is another
    /// project's.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_links_written_here_are_removable() {
        let out = json!({"outgoing": true, "item": {"id": "A"}});
        let out_ext =
            json!({"outgoing": true, "project": "lib", "item": {"id": "L", "project": "lib"}});
        let dangling = json!({"outgoing": true, "item": null, "target": "gone"});
        let inc = json!({"outgoing": false, "item": {"id": "B"}});
        let inc_ext = json!({"outgoing": false, "item": {"id": "C", "project": "customer"}});
        assert!(removable(&out));
        assert!(removable(&out_ext));
        assert!(removable(&dangling));
        assert!(removable(&inc));
        assert!(!removable(&inc_ext));
    }

    /// <tyr-item id="0f4fc61c-deb0-48fc-be5e-0a2b5c520e44" type="unittest">
    /// A writable project, an external too, has no read-only reason; an external the model
    /// marks `readonly: true` says so with the commands in its own directory, for a link
    /// the exact `tyr -C DIR review` command, and one the model no longer lists says that; a
    /// `--readonly` server names `--readonly`, for an external too.
    /// <tyr-link type="verifies" target="1d0eaa33-09e6-4148-9eb4-6c26a5956964"></tyr-link>
    /// </tyr-item>
    #[test]
    fn read_only_says_why_in_each_case() {
        assert_eq!(
            read_only_reason(true, false, false, "home", None, None),
            None
        );
        // An external is written like the opened project.
        assert_eq!(
            read_only_reason(false, false, false, "ext", None, Some(("A", "B"))),
            None
        );
        let dir = Some("/src/lib");
        let ext = read_only_reason(
            false,
            true,
            false,
            "lib/ext",
            dir,
            Some(("CUS-1", "home:SYS-1")),
        );
        assert_eq!(
            ext.as_deref(),
            Some(concat!(
                "Read-only here: this project's model marks 'lib/ext' `readonly: true` under ",
                "externals; mark the link reviewed with `tyr -C /src/lib review CUS-1 --to ",
                "home:SYS-1`, or change it in its own directory with `tyr -C /src/lib webui`."
            ))
        );
        let ext = read_only_reason(false, true, false, "lib/ext", dir, None).unwrap();
        assert!(
            ext.ends_with("with `tyr -C /src/lib webui`.") && !ext.contains("review"),
            "{ext}"
        );
        assert_eq!(
            read_only_reason(false, true, false, "lib/ext", None, None).as_deref(),
            Some("Read-only here: this project's model no longer lists 'lib/ext' under externals.")
        );
        for (home, server) in [(true, true), (false, true)] {
            assert_eq!(
                read_only_reason(home, true, server, "p", dir, Some(("A", "B"))).as_deref(),
                Some("Read-only: started with --readonly.")
            );
        }
    }

    /// <tyr-item id="8e65d9c4-aede-4aeb-a87b-6267564bff78" type="unittest">
    /// Review's card, the item pane's actions and the keys `e` and `R` say why through the
    /// one read-only helper, and Review's intro names (R) only where it can be pressed.
    /// <tyr-link type="verifies" target="1d0eaa33-09e6-4148-9eb4-6c26a5956964"></tyr-link>
    /// </tyr-item>
    #[test]
    fn write_controls_say_why_when_read_only() {
        let views = crate::views::SOURCE;
        let card = &views[views
            .find("<section class=\"rcard changed-card\" aria-label")
            .unwrap()..];
        let card = &card[..card.find("rcard-body").unwrap()];
        assert!(card.contains("crate::edit::read_only_why(Some((&item, &target)))"));
        assert!(card.contains("format!(\"{p}:{}\", name(&l[\"target\"]))"));
        assert!(card.contains("read_only_note(why, \"mark-reviewed-note\")"));
        assert!(card.contains("(!writable).then(crate::edit::read_only_badge)"));
        let shell = crate::shell::SOURCE;
        let keys = &shell[shell.find("fn edit_focused() {").unwrap()..];
        let keys = &keys[..keys.find("fn keys() {").unwrap()];
        assert!(keys.contains("crate::edit::say_read_only(None)"), "e");
        assert!(
            keys.contains("crate::edit::say_read_only(Some(\"mark-reviewed-note\"))"),
            "R"
        );
        let edit = include_str!("edit.rs");
        let actions = &edit[edit.find("pub fn item_actions(").unwrap()..];
        assert!(actions[..400].contains("read_only_note(why, \"actions-note\")"));
        assert!(crate::views::review_intro(true).contains("(R)"));
        assert!(!crate::views::review_intro(false).contains("(R)"));
    }

    /// <tyr-item id="32dcc139-9bbd-4fed-9b98-e2e78bb0b2ef" type="unittest">
    /// An item of another project shown in the item pane offers no write: its actions say
    /// where it is with a link to edit it there (to view it, for an external the model marks
    /// `readonly: true`), and neither Edit, Add link nor a link's remove are offered.
    /// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_projects_item_is_edited_there() {
        assert_eq!(
            elsewhere_words("CUS-1", "Customer", Some(false)),
            ("CUS-1 is in Customer: ".to_string(), "edit it there")
        );
        assert_eq!(
            elsewhere_words("CUS-1", "Customer", Some(true)),
            (
                "CUS-1 is in Customer, read-only from here: ".to_string(),
                "view it there"
            )
        );
        assert_eq!(elsewhere_words("CUS-1", "c/x", None).1, "");
        let edit = include_str!("edit.rs");
        let body = |name: &str| {
            let at = edit.find(name).unwrap();
            &edit[at..at + 300]
        };
        assert!(body("pub fn item_actions(").contains("return elsewhere_note(v, p);"));
        assert!(body("pub fn add_link(").contains("v[\"project\"].is_string()"));
        assert!(body("pub fn unlink_button(").contains("this[\"project\"].is_string()"));
        assert!(edit.contains("(ours && writable() && !editing.get())"));
    }

    /// <tyr-item id="927ffa73-52bb-42e1-a61b-c4e635240fff" type="unittest">
    /// Edit text in the item pane and `e` open the focused item's text from every
    /// perspective: where it is in Browse, Document and Search, else in Browse on the item
    /// named by its key (Review, Impact, Log, Check, Model), and the help says so.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn edit_text_opens_from_every_perspective() {
        for p in Persp::ALL {
            let r = Route {
                project: "p".into(),
                persp: p,
                item: Some("REQ-2".into()),
                file: Some("specs/below.md".into()),
                q: None,
                view: None,
                sort: None,
                base: None,
            };
            match editor_route(&r, "REQ-2", true) {
                None => assert!(matches!(p, Persp::Browse | Persp::Document | Persp::Search)),
                Some(to) => {
                    assert_eq!(to.persp, Persp::Browse, "{p:?}");
                    assert_eq!(to.item.as_deref(), Some("REQ-2"), "{p:?}");
                    assert_eq!(to.file, None, "{p:?}");
                }
            }
        }
        let (_, help) = (crate::shell::KEYS.iter())
            .find(|(k, _)| *k == "e")
            .expect("e in the help");
        assert!(
            help.contains("Browse, Document and Search, else in Browse"),
            "{help}"
        );
    }

    /// <tyr-item id="5dff4b9b-6b7f-4c02-9648-1eb13aabb5e5" type="unittest">
    /// Browse, Document and Search edit an item's text and fields where they show it, the
    /// search and its address kept; the other perspectives, or an item they do not show
    /// (in Search, focused but not chosen), open the editor in Browse on the item.
    /// <tyr-link type="verifies" target="cfcae4ef-91bc-4c34-a123-8003d1dfecdf"></tyr-link>
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn editors_open_where_the_item_is() {
        let here = [Persp::Browse, Persp::Document, Persp::Search];
        for p in Persp::ALL {
            assert_eq!(edits_in_place(p), here.contains(&p), "{p:?}");
        }
        let search = Route {
            project: "p".into(),
            persp: Persp::Search,
            item: Some("REQ-1".into()),
            file: None,
            q: Some("widget".into()),
            view: None,
            sort: None,
            base: None,
        };
        assert_eq!(editor_route(&search, "REQ-1", true), None);
        // Focused but not chosen: Browse, on the item.
        let to = editor_route(&search, "REQ-1", false).unwrap();
        assert_eq!(
            (to.persp, to.item.as_deref(), to.q),
            (Persp::Browse, Some("REQ-1"), None)
        );
        let review = Route {
            persp: Persp::Review,
            item: Some("REQ-2".into()),
            ..search.clone()
        };
        let to = editor_route(&review, "REQ-2", true).unwrap();
        assert_eq!(to.persp, Persp::Browse);
        assert_eq!(to.item.as_deref(), Some("REQ-2"));
        assert_eq!(to.project, "p");
    }

    /// <tyr-item id="7ea6cbc3-6c21-41db-85f9-6eb4c5a4441b" type="unittest">
    /// When the item changes while its text is edited, the editor takes theirs if nothing
    /// was typed, only moves the hash if theirs left the text as it was, merges a change of
    /// other lines (their title with my body), and asks on the same lines or for a restored
    /// draft; Keep mine counts the lines of theirs it drops.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_meanwhile_is_merged_when_it_can_be() {
        let orig = "### Title\n\nBody.\n";
        let mine = "### Title\n\nBody, mine.\n";
        let title = "### Their title\n\nBody.\n";
        let body = "### Title\n\nBody, theirs.\n";
        assert_eq!(
            on_change(orig, orig, Some(orig), title, false),
            Follow::Take
        );
        assert_eq!(
            on_change(mine, orig, Some(orig), orig, false),
            Follow::Rebase
        );
        let Follow::Merged(m) = on_change(mine, orig, Some(orig), title, false) else {
            panic!("not merged")
        };
        assert_eq!(m.text, "### Their title\n\nBody, mine.\n");
        assert_eq!(m.theirs_lines, 1);
        assert_eq!(on_change(mine, orig, Some(orig), body, false), Follow::Ask);
        // A restored draft: where it started is not known.
        assert_eq!(on_change(mine, orig, None, title, false), Follow::Ask);
        assert_eq!(on_change(mine, orig, None, orig, false), Follow::Ask);
        assert_eq!(on_change(mine, orig, None, orig, true), Follow::Rebase);
        // Saved after the editor was closed and opened again.
        assert_eq!(on_change(mine, orig, None, mine, false), Follow::Take);
        assert_eq!(dropped(Some(orig), mine, body), 1);
        assert_eq!(dropped(None, mine, title), 2);
    }

    /// <tyr-item id="adc395e0-0cc3-4588-8093-35f5f9961f64" type="unittest">
    /// With two rules of one link type name (one for coverage), "New downstream" offers
    /// each type once and "Add link" the link type once, reaching the types of both.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn create_offers_each_choice_once() {
        let m = json!({"links": [
            {"name": "refines", "from": ["sw"], "to": ["stk"]},
            {"name": "refines", "from": ["sw"], "to": ["stk", "sys"]},
            {"name": "verifies", "from": ["test"], "to": ["sw"], "direction": "down"}
        ]});
        assert_eq!(
            downstream_choices(&m, "stk"),
            [("sw".to_string(), "refines".to_string())]
        );
        assert_eq!(
            link_types_in(&m, "sw"),
            [(
                "refines".to_string(),
                vec!["stk".to_string(), "sys".to_string()]
            )]
        );
    }

    /// <tyr-item id="c7a91e3d-4b25-4f86-9d10-2e8b5f6a7c04" type="unittest">
    /// "Add link" offers the link types the model allows from the item's type (a link
    /// type without `from` allows every type), and a write's notice names the item, the
    /// link with its type and target, or where a new item went, the project when it is an
    /// external, and the first line of what the check now finds about it, with how many
    /// more, for every write; a move says where the item is now, a write of many items how
    /// many, and a link that was there before that nothing was written.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_offered_and_writes_told() {
        let m = json!({"links": [
            {"name": "refines", "from": ["sw_req"], "to": ["sys_req"]},
            {"name": "verifies", "from": ["test"], "to": ["sw_req"]},
            {"name": "relates", "from": [], "to": []}
        ]});
        let names: Vec<String> = link_types_in(&m, "sw_req")
            .into_iter()
            .map(|l| l.0)
            .collect();
        assert_eq!(names, ["refines", "relates"]);
        assert_eq!(link_types_in(&m, "test")[0].1, ["sw_req"]);
        let set = json!({"item": {"key": "SW-1"}, "findings": ["SW-1 lacks a link"]});
        assert_eq!(
            told(&set, "Saved", None),
            ("Saved: SW-1 — check: SW-1 lacks a link".to_string(), true)
        );
        // Decided as before with another text: said last, and no warning by itself.
        let mut still = json!({"item": {"key": "SW-1"}, "still": {"count": 1, "items": ["SW-1"],
            "values": ["agreed"], "parts": ["text"], "back": "tyr set SW-1 status=draft"}});
        let stays = "SW-1 stays agreed, now with another text";
        assert_eq!(
            told(&still, "Saved", None),
            (format!("Saved: SW-1 · {stays}"), false)
        );
        still["findings"] = json!(["A"]);
        let (said, warn) = told(&still, "Saved", None);
        assert!(
            warn && said.ends_with(&format!("check: A · {stays}")),
            "{said}"
        );
        let cut = json!({"items": 2, "changed": [], "note": "warning: cut off: a.md",
            "findings": [{"code": "stale-ref", "message": "…", "count": 1}]});
        assert_eq!(
            told(&cut, "Changed", None).0,
            "Changed 2 items — check: warning: cut off: a.md (+1 more: Check)"
        );
        // Every write the same way: the first finding, and how many more.
        let deleted = json!({"deleted": [{"key": "SW-2"}],
            "findings": ["error[dangling-ref]: …", "warning[stale-ref]: …"]});
        assert_eq!(
            told(&deleted, "Deleted", None),
            (
                "Deleted: SW-2 — check: error[dangling-ref]: … (+1 more: Check)".to_string(),
                true
            )
        );
        let of_a_test = json!({"deleted": [{"short_id": "1cb97a70"}],
            "code_left": [{"name": "fn too_hot"}]});
        assert_eq!(
            told(&of_a_test, "Deleted", None).0,
            "Deleted: 1cb97a70; fn too_hot stays, without a test item"
        );
        let reviewed = json!({"links": [{"item": {"short_id": "1cb97a70"}, "type": "verifies",
            "target": {"key": "SW-1", "short_id": "8b8e"}}], "reviewed": true});
        assert_eq!(
            told(&reviewed, "Marked reviewed", None),
            ("Marked reviewed: 1cb97a70 verifies SW-1".to_string(), false)
        );
        // In an external project: named after what changed, before the findings.
        let there = json!({"links": [{"item": {"key": "CUS-1"}, "type": "allocated_to",
            "target": {"key": "SYS-1"}}], "findings": ["warning[suspect-link]: …"]});
        assert_eq!(
            told(&there, "Marked reviewed", Some("Customer requirements")),
            (
                "Marked reviewed: CUS-1 allocated_to SYS-1 in Customer requirements — check: \
                 warning[suspect-link]: …"
                    .to_string(),
                true
            )
        );
        let linked = json!({"from": {"key": "TEST-1"}, "link_types": ["verifies"],
            "to": {"key": "SW-1"}, "changed": true});
        let there = json!({"from": {"key": "SW-1"}, "link_types": ["refines"],
            "to": {"key": "SYS-1"}, "changed": false});
        assert_eq!(
            told(&there, "Linked", None).0,
            "SW-1 refines SYS-1 is there already"
        );
        let many = json!({"items": 30, "changed": [], "findings": [
            {"code": "suspect-link", "count": 9, "message": "m"}]});
        assert_eq!(
            told(&many, "Changed", None).0,
            "Changed 30 items — check: m (+8 more: Check)"
        );
        let two = json!({"moved": [{"file": "a.md"}, {"file": "a.md"}]});
        assert_eq!(told(&two, "Moved", None).0, "Moved 2 items to a.md");
        assert_eq!(
            told(&linked, "Linked", None),
            ("Linked: TEST-1 verifies SW-1".to_string(), false)
        );
        let created = json!({"id": "7bb0", "file": "src/lib.rs", "line": 12});
        assert_eq!(
            told(&created, "Created", None),
            ("Created at src/lib.rs:12".to_string(), false)
        );
        let keyed = json!({"id": "7bb0", "key": "SW-3", "file": "a.md", "line": 4});
        assert_eq!(
            told(&keyed, "Created", None),
            ("Created SW-3 at a.md:4".to_string(), false)
        );
        // In a document: where, and a title level unlike the item's beside it.
        let placed = json!({"id": "7bb0", "key": "SW-3", "file": "a.md", "line": 4, "place": {
            "text": "under Limits, after SW-2",
            "note": "its title is level 2; SW-2 beside it is level 3"}});
        assert_eq!(
            told(&placed, "Created", None).0,
            "Created SW-3 under Limits, after SW-2, a.md:4; its title is level 2; SW-2 beside it is level 3"
        );
        let moved = json!({"moved": [placed], "findings": []});
        assert_eq!(
            told(&moved, "Moved", None).0,
            "Moved SW-3 under Limits, after SW-2, a.md:4; its title is level 2; SW-2 beside it is level 3"
        );
    }

    /// <tyr-item id="a5ab7d37-5e72-4c51-a11c-ef606e7ce368" type="unittest">
    /// Mark obsolete asks only when active items link to the item: it names each once, the first
    /// five of many with how many more; links from obsolete items and the item's own ask nothing.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn mark_obsolete_names_who_links_here() {
        let from = |names: &[&str]| -> Vec<Value> {
            (names.iter())
                .map(|n| json!({"outgoing": false, "item": {"key": n}}))
                .collect()
        };
        let ask = |names: &[&str]| obsolete_question(&json!({"links_in": from(names)}));
        assert_eq!(ask(&[]), None);
        let own = json!({"links_out": from(&["R-1"]), "links_in": [
            {"item": {"key": "R-2", "obsolete": true}}
        ]});
        assert_eq!(obsolete_question(&own), None);
        assert_eq!(
            ask(&["R-2", "R-2"]).as_deref(),
            Some("Mark it obsolete? R-2 still links to it.")
        );
        assert_eq!(
            ask(&["R-2", "R-3", "R-4"]).as_deref(),
            Some("Mark it obsolete? R-2, R-3 and R-4 still link to it.")
        );
        assert_eq!(
            ask(&["1", "2", "3", "4", "5", "6", "7"]).as_deref(),
            Some("Mark it obsolete? 1, 2, 3, 4, 5 and 2 more still link to it.")
        );
    }

    /// <tyr-item id="a6ff38f8-1545-4814-8caf-2186b0ea9f56" type="unittest">
    /// The delete confirm asks in the core's sentences, one after the other: what goes, what
    /// stays without an item, and what is then missing or dangles.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn delete_confirm_says_what_goes() {
        let look = json!({"hash": "x", "named": [], "says": [
            {"text": "Its comment goes from t.c:3-6.", "warns": false},
            {"text": "No other item verifies SW-1.", "warns": true}
        ]});
        assert_eq!(
            delete_question(&look),
            "Delete it? Its comment goes from t.c:3-6. No other item verifies SW-1."
        );
    }

    /// <tyr-item id="04277171-dfca-4061-aed5-7bb1f533aaeb" type="unittest">
    /// The item pane knows a derived field by its template and a field of several lines by
    /// its kind; a derived field without a value names the item's fields it needs (not its
    /// document's).
    /// <tyr-link type="verifies" target="cfcae4ef-91bc-4c34-a123-8003d1dfecdf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn derived_and_long_fields_in_the_item_pane() {
        let m = json!({"items": [{"name": "req", "fields": [
            {"name": "sequence", "type": "int"},
            {"name": "weight", "type": "float"},
            {"name": "ref", "derive": "BRK-{doc.domain}-{pad(sequence, 3)}-{weight * 2}"},
            {"name": "rationale", "type": "markdown"},
            {"name": "notes", "type": "text"}
        ]}], "documents": {"fields": [{"name": "domain", "type": "string"}]}});
        let f = type_fields_in(&m, "req");
        assert_eq!(f.len(), 5);
        assert_eq!(
            f[2].derive.as_deref(),
            Some("BRK-{doc.domain}-{pad(sequence, 3)}-{weight * 2}")
        );
        assert!(f[3].long() && f[4].long() && !f[0].long());
        assert_eq!(type_fields_in(&m, DOC_TYPE)[0].name, "domain");
        let src = f[2].derive.clone().unwrap();
        let none = serde_json::Map::new();
        assert_eq!(needs(&src, &f, &none), ["sequence", "weight"]);
        let mut some = serde_json::Map::new();
        some.insert("sequence".into(), json!(7));
        assert_eq!(needs(&src, &f, &some), ["weight"]);
        // `BRK` and `domain` outside a hole or after `doc.` are not fields of the item.
        assert!(needs("{doc.sequence}", &f, &none).is_empty());
        // The Model perspective shows how a derived field is computed.
        use crate::model::rows::{FieldValue, field_rows};
        let rows = field_rows(&m["items"][0]["fields"], &Default::default());
        assert_eq!(
            rows[2].value,
            FieldValue::Derived("BRK-{doc.domain}-{pad(sequence, 3)}-{weight * 2}".into())
        );
        assert_eq!(rows[3].value, FieldValue::Kind("markdown".into()));
    }

    /// <tyr-item id="97ce5a30-8e08-4477-96dd-f328c73f403a" type="unittest">
    /// An empty field's input says in words what it takes, never a bare type name that
    /// reads as a value (`float`).
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn empty_fields_say_what_they_take() {
        assert_eq!(placeholder("float"), "a number, such as 2.5");
        assert_eq!(placeholder("int"), "a whole number");
        assert_eq!(placeholder("string"), "");
        assert_eq!(placeholder("sw_key"), "a sw_key value");
    }

    /// <tyr-item id="78f36e1b-cb02-4dd8-8486-f0610f2990ca" type="unittest">
    /// A web link field is edited as `title <address>`, the form `tyr set` takes, and a
    /// list as its values joined by commas; never as JSON.
    /// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn values_are_written_as_tyr_set_takes_them() {
        let link = json!({"title": "ISO 26262", "url": "https://example.org/iso"});
        assert_eq!(value_text(&link), "ISO 26262 <https://example.org/iso>");
        assert_eq!(value_text(&json!(["a", "b"])), "a,b");
        assert_eq!(value_text(&Value::Null), "");
        assert_eq!(value_text(&json!("D")), "D");
    }

    /// <tyr-item id="c8e9ed21-71da-4bc3-b91d-f2a04d4d51de" type="unittest">
    /// A save and the text tyr writes after it make one notice: it says what is left, not the
    /// command that has just been run, and what the second write had to leave. Without the
    /// check it does not say that nothing is left. A second write that is refused is an error
    /// of its own, beside the first one's answer as it was.
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_save_and_its_references_are_told_once() {
        let said = |v: &Value| told(v, "Saved", None);
        let suspect = "warning[suspect-link]: the link from SW-1 is suspect now";
        let set = json!({"item": {"key": "R-1"}, "findings": [
            "warning[stale-ref]: reference to R-2 has no text; `tyr check --fix` writes it",
            suspect,
        ]});
        let none = || Ok(Vec::new());
        let mut v = set.clone();
        filled_in(&mut v, &json!({}), "a.md", &[], none());
        assert_eq!(said(&v), (format!("Saved: R-1 — check: {suspect}"), true));
        let mut clean = json!({"item": {"key": "R-1"}, "findings": [set["findings"][0]]});
        let notes = json!({"notes": ["left b.md: it is read-only"]});
        let mut noted = clean.clone();
        filled_in(&mut clean, &json!({}), "a.md", &[], none());
        assert_eq!(said(&clean), ("Saved: R-1".into(), false));
        filled_in(&mut noted, &notes, "a.md", &[], none());
        assert!(said(&noted).1 && said(&noted).0.contains("left b.md"));
        // Still so by the check.
        let still = |file: &str| Diag {
            file: file.into(),
            code: "stale-ref".into(),
            message: "reference to R-2 has no text; `tyr check --fix` writes it".into(),
            ..Diag::default()
        };
        for (file, warns) in [("a.md", true), ("b.md", false)] {
            let mut v = json!({"item": {"key": "R-1"}, "findings": [set["findings"][0]]});
            filled_in(&mut v, &json!({}), "a.md", &[], Ok(vec![still(file)]));
            assert_eq!(said(&v).1, warns, "{file}");
        }
        let mut v = json!({"item": {"key": "R-1"}});
        let offline = ApiError {
            kind: "io".into(),
            message: "no answer".into(),
        };
        filled_in(&mut v, &json!({}), "a.md", &[], Err(offline));
        assert!(said(&v).1 && said(&v).0.contains("could not be read: no answer"));
        // Refused: nothing is filled in, both are told; the form has gone on by then.
        let code = include_str!("edit.rs");
        let write = &code[code.find("pub fn write_boxed(").unwrap()..];
        let write = &write[..write.find("\n}\n").unwrap()];
        let at = |t: &str| write.find(t).unwrap_or_else(|| panic!("{t}"));
        assert!(at("then(r);\n        let mut refused") < at("\"assign_ids\""));
        assert!(at("filled_in(&mut v") < at("Err(e) => refused = Some(e.message)"));
        assert!(at("told(&v, &done") < at("{NOT_FILLED}: {why}\"), true"));
    }

    /// <tyr-item id="d9f3b92e-e8d1-411f-a1cd-702af41cb581" type="unittest">
    /// **Fix what tyr can** says when there was nothing to write, and warns of the files it
    /// had to leave.
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_fix_says_what_it_did() {
        let done = "Fixed what tyr can fix";
        let mut v = json!({"files_scanned": 3, "items": 9, "diagnostics": []});
        let nothing = "Nothing tyr can fix".to_string();
        assert_eq!(told(&v, done, None), (nothing.clone(), false));
        v["notes"] = json!(["left b.md: it is read-only"]);
        let left = format!("{nothing} — check: left b.md: it is read-only");
        assert_eq!(told(&v, done, None), (left, true));
        v["fixed"] = json!([{"file": "a.md", "refs": 1}]);
        assert!(told(&v, done, None).0.starts_with(done));
    }

    /// <tyr-item id="64640141-f042-4c79-8938-b9bf567588d8" type="unittest">
    /// A save is followed by `assign_ids` on the file when the text gained a reference
    /// without its text, a list, a query or a table, never when it holds the same tags
    /// or lost one; the rich editor puts the builder's block at the caret, and the item
    /// editor no longer calls `ref` for it.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn needs_fix_after_new_tags() {
        let table = "<tyr-table columns=\"key, title\">\n<tyr-query q='true'/>\n</tyr-table>";
        let base = "One.\n\nTwo.";
        assert!(needs_fix(
            base,
            "One.\n\nSee <tyr-ref target=\"a\"/>.\n\nTwo."
        ));
        assert!(needs_fix(base, &format!("One.\n\n{table}\n\nTwo.")));
        assert!(needs_fix(
            base,
            "One.\n\n<tyr-list>\n\n- <tyr-ref target=\"a\"/>\n\n</tyr-list>"
        ));
        let with = format!("One.\n\n{table}\n\nTwo.");
        // One table in place of another, the count the same.
        assert!(needs_fix(
            &with,
            &with.replace("q='true'", "q='type == \"req\"'")
        ));
        // A filled block moved, or a written reference: nothing to fill.
        assert!(!needs_fix(&with, &format!("Two.\n\n{table}\n\nOne.")));
        assert!(!needs_fix(&with, &with.replace("Two.", "Two, edited.")));
        assert!(!needs_fix(&with, base));
        assert!(!needs_fix(
            "<tyr-ref target=\"a\">A-1</tyr-ref>",
            "Now <tyr-ref target=\"a\">A-1</tyr-ref>."
        ));
        let w = include_str!("wysiwyg.rs");
        assert!(w.contains("inserting.set(Some(kind));"));
        assert!(w.contains(
            r#"&atom_html(&format!(" data-src=\"{}\"", escape(&src)), &atom_view(&src)),"#
        ));
        assert!(!w.contains("Save the text first"));
        let src = include_str!("edit.rs");
        let editor = &src[src.find("pub fn text_editor(").unwrap()..];
        assert!(!editor[..editor.find("pub fn mark_reviewed(").unwrap()].contains("refer_form"));
    }

    /// <tyr-item id="25ff581a-cdc3-449c-a2f3-02952c0db776" type="unittest">
    /// An open field form follows its item field by field: a value nobody typed over is
    /// taken as it is now, what is typed stands where the field did not change or changed to
    /// the same, and where both changed it the user chooses. A list's values compare
    /// without their spaces.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_field_form_follows_its_item() {
        use FieldFollow::*;
        for (start, mine, now, how) in [
            ("a", "a", "a", Stand),
            ("a", "a", "b", Take),
            ("a", "a", "", Take),
            ("a", "x", "a", Stand),
            ("a", "b", "b", Stand),
            ("a", "x", "b", Choose),
            ("a", "", "b", Choose),
            ("a", " a", "b", Choose),
        ] {
            assert_eq!(
                follow_field(start, mine, now, false),
                how,
                "{start} {mine} {now}"
            );
        }
        assert_eq!(follow_field("a,b", "a, b", "a,b,c", true), Take);
        assert_eq!(follow_field("a", "a,b", "a, b", true), Stand);
        assert_eq!(follow_field("a", "a,b", "a, c", true), Choose);
        // Save waits for the choice, and both answers are there.
        let edit = include_str!("edit.rs");
        let form = &edit[edit.find("pub fn fields_editor(").unwrap()..];
        let form = &form[..form.find("\n}\n").unwrap()];
        assert!(form.contains("|| untrack(waiting)"));
        assert!(form.contains("drafts::keep(") && form.contains("drafts::drop("));
        let clash = &edit[edit.find("fn clash_row(").unwrap()..];
        let clash = &clash[..clash.find("\n}\n").unwrap()];
        assert!(clash.contains("\"Keep mine\"") && clash.contains("\"Use theirs\""));
    }
}
