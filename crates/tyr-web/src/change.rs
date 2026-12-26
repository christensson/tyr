//! **Change 32 items…** in Search: a form above the matches that changes the items chosen
//! together (ADR 0052). What would change is looked at first (`set` with `check`), with the
//! items' hashes, and that is what is written: an item changed meanwhile refuses all, and
//! the form shows anew. The form keeps the items it was opened for, whatever is searched or
//! chosen after, and says so.

use std::collections::{BTreeMap, HashSet};

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use crate::api::{self, ApiError};
use crate::choice::{Choice, choice_box};
use crate::drafts::{self, Of};
use crate::edit::{FieldSpec, field_input, type_fields_in, write_in_form};
use crate::itemize::shell_word;
use crate::md::escape;
use crate::shell::{counted, focus_in};
use crate::state::store;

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
    /// Escape with something given asks once more.
    armed: RwSignal<bool>,
    /// Counts the forms opened and closed: an answer that comes later is not for the next.
    turn: StoredValue<u32>,
}

impl Change {
    pub fn new() -> Change {
        Change {
            ids: RwSignal::new(None),
            project: StoredValue::new(String::new()),
            field: RwSignal::new(String::new()),
            how: RwSignal::new(How::Set),
            value: RwSignal::new(String::new()),
            done: RwSignal::new(None),
            said: RwSignal::new(String::new()),
            restored: RwSignal::new(false),
            busy: RwSignal::new(false),
            armed: RwSignal::new(false),
            turn: StoredValue::new(0),
        }
    }

    /// Nothing given, nothing said.
    fn clear(&self) {
        self.field.set(String::new());
        self.how.set(How::Set);
        self.value.set(String::new());
        self.done.set(None);
        self.said.set(String::new());
        self.restored.set(false);
        self.busy.set(false);
        self.armed.set(false);
        self.turn.update_value(|t| *t += 1);
    }

    /// The form goes from the page; its draft stays.
    fn put_aside(&self) {
        self.ids.set(None);
        self.clear();
    }

    /// Whether something was given that Escape would lose (followed).
    fn given(&self) -> bool {
        self.how.get() == How::Remove || self.value.with(|v| !v.trim().is_empty())
    }
}

/// A form as it is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    ids: Vec<String>,
    field: String,
    how: How,
    value: String,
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
            c.field.set(k.field);
            c.how.set(k.how);
            c.value.set(k.value);
            c.restored.set(true);
        }
    }
    c.done.set(None);
    c.said.set(String::new());
    c.ids.set(Some(ids));
    focus_in(None, FIRST);
}

/// Where the keyboard goes as the form opens, and after a write.
const FIRST: &str = ".change-form .choice-btn";

/// Cancelled: the form goes, with its draft.
fn close() {
    let c = state();
    drafts::drop(&c.project.get_value(), &Of::Many);
    c.put_aside();
    focus_in(None, ".change-chosen, #search-results");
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
/// not the key nor another unique one, no derived one, none of several lines.
fn common_fields(m: &Value, types: &[String]) -> Common {
    let of: Vec<Vec<FieldSpec>> = (types.iter())
        .map(|t| {
            let mut f = type_fields_in(m, t);
            f.retain(|f| f.name != "key" && !f.unique && f.derive.is_none() && !f.long());
            f
        })
        .collect();
    let mut out = Common::default();
    let mut names: Vec<&String> = Vec::new();
    for f in of.iter().flatten() {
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
        let mut same = true;
        for f in all {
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

/// The first `n` of `names`, and how many more there are.
fn some_names<S: AsRef<str>>(names: &[S], total: usize, n: usize) -> String {
    let first: Vec<&str> = names.iter().take(n).map(AsRef::as_ref).collect();
    match total.saturating_sub(first.len()) {
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    }
}

/// The command that does what the form does, the items cut short when they are many.
fn command(verb: &str, names: &[String], rest: &str) -> String {
    let mut cmd = format!("tyr {verb}");
    let cut = if names.len() > 6 { 3 } else { names.len() };
    for n in &names[..cut] {
        cmd.push_str(&format!(" {}", shell_word(n)));
    }
    if cut < names.len() {
        cmd.push_str(&format!(" … ({} items)", names.len()));
    }
    format!("{cmd} {rest}")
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
    match n("unchanged") {
        0 => {}
        1 => h.push_str(" 1 has it already."),
        k => h.push_str(&format!(" {k} have it already.")),
    }
    let changed: Vec<&Value> = v["changed"].as_array().into_iter().flatten().collect();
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
    let turn = match (n("suspect"), checked) {
        (0, _) => String::new(),
        (1, true) => "1 reviewed link turns suspect.".to_string(),
        (1, false) => "1 reviewed link turned suspect.".to_string(),
        (k, true) => format!("{k} reviewed links turn suspect."),
        (k, false) => format!("{k} reviewed links turned suspect."),
    };
    if !turn.is_empty() {
        h.push_str(&format!("<p class=\"turns\">{turn}</p>"));
    }
    // What the check then says besides.
    for f in v["findings"].as_array().into_iter().flatten() {
        if f["code"] != "suspect-link" {
            let m = f["message"].as_str().unwrap_or("");
            let n = f["count"].as_u64().unwrap_or(1) as usize;
            let more = if n > 1 {
                format!(" (and {} more)", n - 1)
            } else {
                String::new()
            };
            h.push_str(&format!(
                "<p class=\"turns\">Check: {}{more}</p>",
                escape(m)
            ));
        }
    }
    h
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
    (move || match open_now.get() {
        true => untrack(form),
        false => unfinished(),
    })
    .into_any()
}

/// The line of a form left with a reload.
fn unfinished() -> AnyView {
    drafts::follow();
    let project = store().route.with(|r| r.project.clone());
    let Some(k) = kept(&project).filter(|_| crate::edit::writable()) else {
        return ().into_any();
    };
    let what = format!("Change {}", counted(k.ids.len(), "item", "items"));
    let sure = RwSignal::new(false);
    view! {
        <p class="notice left-form">{format!("{what}: not finished, what you gave is kept.")}
            <button class="sm" on:click=move |_| open(k.ids.clone())>"Continue"</button>
            <button class="sm ghost" on:click=move |_| match sure.get_untracked() {
                true => { drafts::discard(&project, &Of::Many); focus_in(None, "#search-results"); }
                false => sure.set(true),
            }>{move || if sure.get() { "Really drop it" } else { "Drop it" }}</button></p>
    }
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
        let arg = c
            .value
            .with(|v| c.field.with(|f| field_arg(f, c.how.get(), v)))?;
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
    let turn = StoredValue::new(0u32);
    let last = StoredValue::new(None::<Asked>);
    crate::effects::effect(move || {
        let _ = (s.rev.get(), again.get());
        turn.update_value(|t| *t += 1);
        let mine = turn.get_value();
        let Some(a) = asked.get() else {
            last.set_value(None);
            return look.set(None);
        };
        let was = last.with_value(Clone::clone);
        last.set_value(Some(a.clone()));
        let same = was.as_ref().is_some_and(|w| w.same(&a));
        if !same {
            c.said.set(String::new());
            c.done.set(None);
        } else if was.is_some_and(|w| w.hashes != a.hashes)
            && look.with_untracked(|l| matches!(l, Some((_, Ok(_)))))
        {
            c.said.set(ANEW.into());
        }
        let project = s.project();
        // Typing rests first.
        let wait = std::time::Duration::from_millis(if same { 0 } else { 200 });
        set_timeout(
            move || {
                if turn.try_get_value() != Some(mine) {
                    return;
                }
                spawn_local(async move {
                    let r = api::read(&project, "set", a.args(true)).await;
                    if turn.try_get_value() == Some(mine) {
                        look.set(Some((a, r.map(|v| as_many(&v)))));
                    }
                });
            },
            wait,
        );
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
        };
        let p = c.project.get_value();
        match (c.given(), serde_json::to_string(&k)) {
            (true, Ok(text)) => drafts::keep(&p, &Of::Many, "", &text),
            _ => drafts::drop(&p, &Of::Many),
        }
    });
    let go = move || {
        if c.busy.get_untracked() || ready.get_untracked().is_none() {
            return;
        }
        let Some(a) = asked.get_untracked() else {
            return;
        };
        let mine = c.turn.get_value();
        let project = c.project.get_value();
        let sent = drafts::load(&project, &Of::Many);
        c.busy.set(true);
        c.said.set(String::new());
        write_in_form("set", a.args(false), "Changed", move |r| {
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
                    // The items stay for the next field.
                    c.value.set(String::new());
                    c.how.set(How::Set);
                    c.restored.set(false);
                    c.done.set(Some(as_many(&v)));
                    focus_in(None, FIRST);
                }
                Err(e) if e.kind == "conflict" => {
                    c.said.set(ANEW.into());
                    let _ = again.try_update(|n| *n += 1);
                }
                Err(e) => c.said.set(e.message),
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
        focus_in(None, FIRST);
    });
    view! {
        <div class="edit-form change-form" role="group" aria-label=title aria-busy=move || c.busy.get().to_string()
            // Sent: what is given now would be lost.
            on:beforeinput=move |ev| if c.busy.get_untracked() { ev.prevent_default(); }
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                if c.busy.get_untracked() && ev.key() != "Tab" { ev.prevent_default(); return; }
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    if c.armed.get_untracked() || !untrack(|| c.given()) { close(); } else { c.armed.set(true); }
                } else {
                    c.armed.set(false);
                    let in_text = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).is_some();
                    if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key() || in_text) { ev.prevent_default(); go.run(()); }
                }
            }>
            <h4>{title}</h4>
            {items_line(names)}
            {others_chosen(rows)}
            {move || c.restored.get().then(|| view! { <p class="notice">"What you gave before is back."</p> })}
            {field_rows(common, Callback::new(move |()| ty()))}
            {move || lacking_lines(&common.get(), types, leave_out)}
            <div class="answer" role="status">
                {move || Some(c.said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text">{crate::shell::said(&e)}</p> })}
                {move || {
                    let ty = ty();
                    let word = |f: &str, v: &str| crate::words::value_text(&ty, f, &Value::from(v));
                    if let Some(v) = c.done.get() {
                        let field = crate::words::column_text(v["changed"][0]["name"].as_str().unwrap_or(""));
                        return view! { <div class="done" inner_html=changed_html(&v, &field, &word)></div> }.into_any();
                    }
                    look.with(|l| match l {
                        Some((_, Ok(v))) => view! { <div class:old=waiting inner_html=answer_html(v, &word)></div> }.into_any(),
                        // A stale index: the event that brings the change asks again.
                        Some((_, Err(e))) if e.kind == "conflict" => crate::shell::loading("Looking…").into_any(),
                        Some((_, Err(e))) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                        None if asked.with(Option::is_some) => crate::shell::loading("Looking…").into_any(),
                        None => ().into_any(),
                    })
                }}
            </div>
            {move || ready.get().and_then(|_| asked.get()).map(|a| view! {
                <pre class="cmd">{names.with(|n| command("set", n, &shell_word(&a.arg)))}</pre>
            })}
            {move || c.armed.get().then(|| view! { <p class="notice" role="status">"Press Escape again to drop what you gave."</p> })}
            <div class="form-actions">
                <button type="button" class="primary" aria-keyshortcuts="Control+Enter" title="Write it (Ctrl+Enter)"
                    disabled=move || c.busy.get() || ready.get().is_none() aria-busy=move || c.busy.get().to_string()
                    on:click=move |_| go.run(())>{move || c.busy.get().then(crate::icons::spinner)}
                    {move || match ready.get() {
                        Some(n) => format!("Set {}", counted(n as usize, "item", "items")),
                        None => "Set".to_string(),
                    }}</button>
                <button type="button" disabled=move || c.busy.get() on:click=move |_| close()>{move || if c.done.with(Option::is_some) { "Close" } else { "Cancel" }}</button>
                {move || waiting().then(|| crate::shell::loading("Looking…"))}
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
        {move || names.with(|n| match n.len() {
            0..=5 => view! { <p class="muted">{n.join(", ")}</p> }.into_any(),
            k => view! {
                <details class="of-items"><summary>{some_names(n, k, 5)}</summary><p>{n.join(", ")}</p></details>
            }.into_any(),
        })}
        {move || Some(gone.get()).filter(|n| *n > 0).map(|n| view! {
            <p class="notice">{format!("{} deleted meanwhile, and left out.", counted(n, "item was", "items were"))}</p>
        })}
    }
    .into_any()
}

/// Said when other items are chosen in the matches than the form is about.
fn others_chosen(rows: Memo<Rows>) -> AnyView {
    let c = state();
    let chosen = store().search.selected;
    let now = crate::effects::memo(move || {
        let n = chosen.with(HashSet::len);
        let same = chosen.with(|x| c.ids.with(|i| same_items(i.as_deref(), x)));
        (!same && !rows.with(Vec::is_empty)).then_some(n)
    });
    (move || {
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
    .into_any()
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
            {move || common.with(|x| {
                let ty = ty.run(());
                let names: Vec<Choice> = (x.fields.iter())
                    .map(|f| Choice::new(&f.name, crate::words::name_text(&ty, &f.name)))
                    .collect();
                match names.is_empty() {
                    true => view! { <p class="muted">"These items have no field that several can be given at once."</p> }.into_any(),
                    false => view! {
                        <div class="field-choice">"Field"{choice_box("Field".into(), names, c.field.into(), Some("Choose a field…"), Some("change-field".into()), pick)}</div>
                    }.into_any(),
                }
            })}
            {hows}
            {move || value.get().map(|f| field_input(&ty.run(()), &f, c.value))}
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
            x.differ.join(", ")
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
        assert_eq!(two.differ, ["limit"]);
    }

    /// <tyr-item id="2e7b4c90-1d5a-4a86-8c3f-90b6d1e7a245" type="unittest">
    /// What is asked of `set` replaces, adds, takes away or removes, and nothing while no
    /// value is given; the preview and the write send the same items with the hashes shown;
    /// the command names a few of many items and says how many.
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
        let names: Vec<String> = (1..=32).map(|n| format!("SYS-{n}")).collect();
        assert_eq!(
            command("set", &names, "status=done"),
            "tyr set SYS-1 SYS-2 SYS-3 … (32 items) status=done"
        );
        assert_eq!(
            command("set", &names[..2], "a=b"),
            "tyr set SYS-1 SYS-2 a=b"
        );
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
            "30 items change in 2 files. 2 have it already. \
             draft → in review 28 S-1, S-2, S-3 and 25 more \
             no value → in review 2 S-8, S-9 9 reviewed links turn suspect."
        );
        v["checked"] = json!(false);
        let done = plain(&changed_html(&v, "Status", &word));
        assert!(done.starts_with(
            "Changed 30 items in 2 files. 2 have it already. Status before and now: draft →"
        ));
        assert!(done.ends_with("9 reviewed links turned suspect."));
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
