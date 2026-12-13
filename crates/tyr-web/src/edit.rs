//! Editing (ADR 0021, plain mode): fields, title, text, links, new items, obsolete,
//! delete, review and `check --fix`, each one operation as on the CLI. Writes carry the
//! item's hash as `expected`, so a change made meanwhile (by an agent, say) is refused
//! with a conflict instead of overwritten; unsaved text is kept as a draft.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use tyr_core::model::WebLink;

use crate::api::{self, ApiError};
use crate::icons::{Icon, icon};
use crate::state::{Persp, Route, Row, save, saved, store};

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
/// changed in its own directory, `maintained_in` (`tyr -C DIR`, ADR 0013).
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
            "Read-only here: project '{id}' is served read-only."
        ));
    };
    let own = |command: &str| {
        tyr_core::api::projects::in_own_directory(std::path::Path::new(dir), command)
    };
    let review = review.map_or(String::new(), |(item, target)| {
        format!(
            "mark the link reviewed with `{}`, or ",
            own(&format!("review {item} --to {target}"))
        )
    });
    Some(format!(
        "Read-only here: this project's model marks '{id}' `readonly: true` under externals; \
         {review}change it in its own directory with `{}`.",
        own("webui")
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
/// check now finds about it (`findings`), with how many more, as the TUI's status line.
fn told(v: &Value, done: &str, project: Option<&str>) -> (String, bool) {
    let item = v["item"]["key"]
        .as_str()
        .or(v["item"]["short_id"].as_str())
        .or(v["from"]["key"].as_str())
        .or(v["deleted"][0]["key"].as_str())
        .or(v["deleted"][0]["short_id"].as_str())
        .unwrap_or("");
    // `review`: the link marked, as `tyr review` names it.
    let link = v["links"].as_array().filter(|l| l.len() == 1).map(|l| {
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
    let findings: Vec<String> = v["findings"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| f.as_str().or(f["message"].as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut t = if item.is_empty() {
        match (v["file"].as_str(), v["line"].as_u64()) {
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
    match findings.as_slice() {
        [] => {}
        [one] => t.push_str(&format!(" — check: {one}")),
        [one, more @ ..] => t.push_str(&format!(" — check: {one} (+{} more: Check)", more.len())),
    }
    (t, !findings.is_empty())
}

/// Run a write operation on the current project, tell its result, read the project again.
pub fn write(
    name: &'static str,
    args: Value,
    done: &'static str,
    then: impl FnOnce(Result<Value, ApiError>) + 'static,
) {
    write_boxed(name, args, done, Box::new(then));
}

/// [`write`]'s body, once: generic, each caller's `then` would copy the whole future
/// into the wasm.
fn write_boxed(
    name: &'static str,
    args: Value,
    done: &'static str,
    then: Box<dyn FnOnce(Result<Value, ApiError>)>,
) {
    let s = store();
    let p = s.project();
    let elsewhere = elsewhere();
    spawn_local(async move {
        let r = api::read(&p, name, args).await;
        match &r {
            Ok(v) => {
                let (t, warn) = told(v, done, elsewhere.as_deref());
                if warn {
                    s.toast_warn(t);
                } else {
                    s.toast(t, false);
                }
                s.written();
            }
            Err(e) => s.toast(e.message.clone(), true),
        }
        then(r);
    });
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
    /// The template a derived field is computed by (ADR 0026): never written.
    pub derive: Option<String>,
}

impl FieldSpec {
    /// Whether it holds several lines (ADR 0027).
    pub fn long(&self) -> bool {
        self.ty == "text" || self.ty == "markdown"
    }
}

/// The model's fields of an item type, or of documents ([`DOC_TYPE`]).
pub fn type_fields(ty: &str) -> Vec<FieldSpec> {
    store().model.with_untracked(|m| type_fields_in(m, ty))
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
        derive: f["derive"].as_str().map(str::to_string),
    })
    .collect()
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

/// Whether a value of several lines is shown cut to its first lines, with "Show all".
pub fn tall(text: &str) -> bool {
    text.lines().count() > LONG_LINES || text.len() > LONG_LINES * 80
}

/// How many lines of a long value the item pane shows before "Show all".
pub const LONG_LINES: usize = 8;

/// A value of several lines: Markdown drawn as the item's text is, plain text with its
/// line breaks; cut to its first lines with "Show all" when it is tall.
pub fn long_view(kind: &str, v: &Value, id: &str, name: &str) -> AnyView {
    let t = value_text(v);
    let tall = tall(&t);
    let open = RwSignal::new(false);
    let cut = move || tall && !open.get();
    let body = if kind == "markdown" {
        let html = crate::shell::markdown_read(&t, false, crate::shell::Read::Field(id, name));
        view! { <div class="md long-value" class:clamped=cut inner_html=html></div> }.into_any()
    } else {
        let html = crate::shell::plain_read(&t, id, name);
        view! { <div class="long-value plain" class:clamped=cut inner_html=html></div> }.into_any()
    };
    view! {
        {body}
        {tall.then(|| view! {
            <button class="sm ghost show-all" aria-expanded=move || open.get().to_string()
                on:click=move |ev| { ev.stop_propagation(); open.update(|o| *o = !*o); }>
                {move || if open.get() { "Show less" } else { "Show all" }}
            </button>
        })}
    }
    .into_any()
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
        ..r.clone()
    })
}

/// Whether the main pane shows item `id` where an editor can open in place: Browse its
/// focused item, Search its chosen items read, Document its items (`text`: those written in
/// it; a listed item's text is edited where it is written).
fn shown_here(id: &str, text: bool) -> bool {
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
        Persp::Search => crate::search::reads(id),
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

/// Open the editor of a Markdown field in the main pane: where the item is in Browse,
/// Document and Search, else in Browse.
pub fn open_field_editor(id: &str, field: &str) {
    let s = store();
    if s.text_edit.with_untracked(|e| e.as_deref() == Some(id)) {
        s.text_edit.set(None);
    }
    // After the navigation: a perspective left behind does not start an editor.
    go_to_edit(id, false);
    s.field_edit.set(Some((id.to_string(), field.to_string())));
}

/// Open the editor of item `id`'s text in the main pane: where the item is in Browse,
/// Document and Search, else in Browse (Edit text, the margin's Edit, the item pane's
/// Edit text, `e`), as the TUI's `e` opens the focused item in every view.
pub fn open_text_editor(id: &str) {
    let s = store();
    if !writable() || s.index.with_untracked(|x| x.find(id).is_none()) {
        return;
    }
    if s.field_edit
        .with_untracked(|e| e.as_ref().is_some_and(|(i, _)| i == id))
    {
        s.field_edit.set(None);
    }
    go_to_edit(id, true);
    s.text_edit.set(Some(id.to_string()));
}

/// What of an item read in Document or Search is edited in place: its text or a field.
/// Memos, so that only that item's body is built again when an editor opens or closes,
/// and an open editor is not built again when the project changes.
#[derive(Clone, Copy)]
pub struct InPlace {
    id: StoredValue<String>,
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
    pub fn new(id: &str, text_here: bool) -> Self {
        let s = store();
        let (a, b, c) = (id.to_string(), id.to_string(), id.to_string());
        InPlace {
            id: StoredValue::new(id.to_string()),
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
        let r = self
            .id
            .with_value(|id| s.index.with_untracked(|i| i.find(id).cloned()))?;
        let ed = if text {
            text_editor_read(&r, None, move || s.text_edit.set(None))
        } else {
            text_editor_read(&r, field, move || s.field_edit.set(None))
        };
        Some(view! { <div class="doc-item-body editing">{ed}</div> }.into_any())
    }

    /// The Edit in the item's margin, named `name`: it focuses the item and opens the
    /// editor of its text in place; hidden while it is open, `edit-text` while focused.
    pub fn button(self, name: String, focused: Signal<bool>) -> AnyView {
        let text = self.text;
        let id = self.id;
        view! {
            <button class="sm ghost edit-item" id=move || (focused.get() && !text.get()).then_some("edit-text")
                class:invisible=move || text.get()
                title="Edit the item's text as written (e)"
                on:click=move |ev| {
                    ev.stop_propagation();
                    crate::shell::focus_in_place(&name);
                    open_text_editor(&id.get_value());
                }>
                {icon(Icon::Pencil)}"Edit"
            </button>
        }
        .into_any()
    }
}

/// The button that opens [`open_field_editor`], for a writable project.
pub fn edit_field_button(id: &str, field: &str) -> Option<AnyView> {
    (writable() && !id.is_empty()).then(|| {
        let (id, f) = (id.to_string(), field.to_string());
        view! {
            <button class="sm ghost edit-field" title=format!("Edit {f} with the text editor (tyr set ITEM {f}=…)")
                on:click=move |ev| { ev.stop_propagation(); open_field_editor(&id, &f); }>
                {icon(Icon::Pencil)}"Edit"
            </button>
        }
        .into_any()
    })
}

/// The fields a new item of type `ty` must be given (the title aside): name, the values
/// to choose from (empty: typed), and what is typed (a pattern, a kind).
pub fn required_fields_in(m: &Value, ty: &str) -> Vec<(String, Vec<String>, String)> {
    (m["items"].as_array().into_iter().flatten())
        .find(|t| t["name"] == ty)
        .and_then(|t| t["fields"].as_array())
        .into_iter()
        .flatten()
        .filter(|f| f["required"].as_bool().unwrap_or(false))
        .map(|f| {
            // A bool's values are chosen too.
            let values = match f["type"].as_str() {
                Some("bool") => vec!["true".to_string(), "false".to_string()],
                _ => (f["values"].as_array().into_iter().flatten())
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect(),
            };
            let hint = f["regex"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| f["type"].as_str().unwrap_or("").to_string());
            (f["name"].as_str().unwrap_or("").to_string(), values, hint)
        })
        .collect()
}

/// A key for the next item after one keyed `like`: its prefix and `#`, which `create`
/// turns into the next free number (`SW-BRK-2` gives `SW-BRK-#`).
pub fn next_key_like(like: &str) -> Option<String> {
    let prefix = like.trim_end_matches(|c: char| c.is_ascii_digit());
    (prefix.len() < like.len() && !prefix.is_empty()).then(|| format!("{prefix}#"))
}

/// Link types an item of type `from` may have, with the types they reach (`[]`: any).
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

/// The inspector's fields, with an editor: a widget per field from the model.
/// The built-in type of documents.
pub const DOC_TYPE: &str = "tyr-doc";

/// The fields of an item, or of a document (`type` [`DOC_TYPE`], `id` its path: no title
/// to set, it is the file's).
pub fn fields_editor(v: &Value) -> AnyView {
    // Another project's item is edited in its project.
    let ours = v["project"].is_null();
    let item = v["id"].as_str().unwrap_or("").to_string();
    let hash = v["hash"].as_str().unwrap_or("").to_string();
    let ty = v["type"].as_str().unwrap_or("").to_string();
    let ty_read = ty.clone();
    let ty_form = ty.clone();
    let title = v["title"].as_str().unwrap_or("").to_string();
    let is_doc = ty == DOC_TYPE;
    let current = v["fields"].as_object().cloned().unwrap_or_default();
    let editing = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let model = type_fields(&ty);
    let spec = |k: &str| model.iter().find(|f| f.name == k).cloned();
    // The values, then the derived fields without one, which say what they need.
    let mut shown: Vec<(String, Option<Value>, Option<FieldSpec>)> = current
        .iter()
        .filter(|(k, _)| k.as_str() != "key")
        .map(|(k, v)| (k.clone(), Some(v.clone()), spec(k)))
        .collect();
    for f in model
        .iter()
        .filter(|f| f.derive.is_some() && f.name != "key")
    {
        if !current.contains_key(&f.name) {
            shown.push((f.name.clone(), None, Some(f.clone())));
        }
    }
    let derived: Vec<FieldSpec> = model
        .iter()
        .filter(|f| f.derive.is_some())
        .cloned()
        .collect();
    let values: Vec<(FieldSpec, RwSignal<String>)> = model
        .iter()
        .filter(|f| f.derive.is_none())
        .map(|f| {
            let cur = current.get(&f.name).map(value_text).unwrap_or_default();
            (f.clone(), RwSignal::new(cur))
        })
        .collect();
    let title_sig = RwSignal::new(title.clone());
    let values2 = values.clone();
    let current2 = current.clone();
    let save_fields = move || {
        let mut pairs = Vec::new();
        for (f, sig) in &values2 {
            let new = sig.get_untracked();
            let old = current2.get(&f.name).map(value_text).unwrap_or_default();
            // A list compares by its values: `a,b` is `a, b`.
            let parts =
                |t: &str| -> Vec<String> { t.split(',').map(|x| x.trim().to_string()).collect() };
            if new != old && !(f.multiple && parts(&new) == parts(&old)) {
                pairs.push(format!("{}={new}", f.name));
            }
        }
        let new_title = title_sig.get_untracked();
        if pairs.is_empty() && new_title == title {
            editing.set(false);
            return;
        }
        let mut args = if is_doc {
            json!({"item": item})
        } else {
            json!({"item": item, "expected": hash})
        };
        if !pairs.is_empty() {
            args["fields"] = json!(pairs);
        }
        if new_title != title {
            args["title"] = json!(new_title);
        }
        busy.set(true);
        write("set", args, "Saved", move |r| {
            busy.set(false);
            if r.is_ok() {
                editing.set(false);
            }
        });
    };
    let save_fields = StoredValue::new(save_fields);
    let id = if is_doc {
        String::new()
    } else {
        v["id"].as_str().unwrap_or("").to_string()
    };
    view! {
        <section>
            <h3>"Fields"
                {move || (ours && writable() && !editing.get()).then(|| view! {
                    <button class="sm ghost head-action" on:click=move |_| editing.set(true) title=if is_doc { "Set a field of the document (tyr set FILE)" } else { "Set a field or the title (tyr set)" }>{icon(Icon::Pencil)}"Edit"</button>
                })}
            </h3>
            {move || if editing.get() {
                view! {
                    <form class="edit-form" on:submit=move |ev| { ev.prevent_default(); save_fields.with_value(|f| f()); }>
                        {(!is_doc).then(|| view! { <label>{crate::words::name_text(&ty_form, "title")}<input type="text" prop:value=move || title_sig.get() on:input=move |ev| title_sig.set(event_target_value(&ev))/></label> })}
                        {values.iter().filter(|(f, _)| f.name != "key").map(|(f, sig)| field_input(&ty_form, f, *sig)).collect_view()}
                        {(!derived.is_empty()).then(|| view! {
                            <p class="muted small derived-note">
                                {icon(Icon::Sigma)}"Derived, never set: "
                                {derived.iter().map(|f| view! { <span class="derived-name" title=format!("Derived: {}", f.derive.clone().unwrap_or_default())>{crate::words::name_label(&ty_form, &f.name)}</span> }).collect_view()}
                            </p>
                        })}
                        <div class="form-actions">
                            <button type="submit" class="primary" disabled=move || busy.get() aria-busy=move || busy.get().to_string()>{move || busy.get().then(crate::icons::spinner)}"Save"</button>
                            <button type="button" on:click=move |_| editing.set(false)>"Cancel"</button>
                        </div>
                    </form>
                }.into_any()
            } else if shown.is_empty() {
                view! { <p class="muted">"No fields."</p> }.into_any()
            } else {
                view! { <dl class="fields">{shown.iter().map(|(k, v, f)| field_row(&ty_read, k, v.as_ref(), f.as_ref(), &model, &current, &id)).collect_view()}</dl> }.into_any()
            }}
        </section>
    }
    .into_any()
}

/// A field's input in the edit form, labelled with its name as the model shows it: a fixed
/// value (enum, bool) chosen in a [`crate::choice::choice_box`] showing the values so, several
/// of a multiple enum ticked, text of several lines in a text area, anything else typed.
/// `sig` holds the value as written.
fn field_input(ty: &str, f: &FieldSpec, sig: RwSignal<String>) -> AnyView {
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
/// (ADR 0037).
fn field_row(
    ty: &str,
    name: &str,
    v: Option<&Value>,
    spec: Option<&FieldSpec>,
    model: &[FieldSpec],
    fields: &serde_json::Map<String, Value>,
    id: &str,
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
            let edit = (f.ty == "markdown")
                .then(|| edit_field_button(id, name))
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
    view! {
        {move || if asking.get() {
            let (from, to, ty) = (from.clone(), to.clone(), ty.clone());
            view! {
                <span class="confirm" on:click=|ev| ev.stop_propagation()
                    on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" { ev.stop_propagation(); asking.set(false); }>
                    "Unlink?"
                    <button class="sm danger" on:click=move |_| {
                        write("unlink", json!({"from": from, "to": to, "link_type": ty}), "Removed the link", move |_| asking.set(false));
                    }>"Yes"</button>
                    <button class="sm" on:click=move |_| asking.set(false)>"No"</button>
                </span>
            }.into_any()
        } else {
            view! {
                <button class="icon sm x" title=format!("Remove the link (tyr unlink {})", ty) aria-label="Remove the link"
                    on:click=move |ev| { ev.stop_propagation(); asking.set(true); }>{icon(Icon::X)}</button>
            }.into_any()
        }}
    }
    .into_any()
}

/// Whether link `l` of `show` is written in this project, so that `unlink` here can remove
/// it: an outgoing link is (into another project too); an incoming one only when its item
/// is not another project's, which writes it.
pub fn removable(l: &Value) -> bool {
    l["outgoing"] != false || l["item"]["project"].is_null()
}

/// Add a link from the item: the link types its type may have, then the target by key.
pub fn add_link(v: &Value) -> AnyView {
    if !writable() || v["project"].is_string() {
        return ().into_any();
    }
    let s = store();
    let from = v["id"].as_str().unwrap_or("").to_string();
    let hash = v["hash"].as_str().unwrap_or("").to_string();
    let types = link_types(v["type"].as_str().unwrap_or(""));
    if types.is_empty() {
        return ().into_any();
    }
    let open = RwSignal::new(false);
    let ty = RwSignal::new(types[0].0.clone());
    let target = RwSignal::new(String::new());
    let types2 = types.clone();
    let options = move || {
        let t = ty.get();
        let reach: Vec<String> = types2
            .iter()
            .find(|(n, _)| *n == t)
            .map(|(_, r)| r.clone())
            .unwrap_or_default();
        s.index.with(|i| {
            i.rows
                .iter()
                .filter(|r| r.id != from && (reach.is_empty() || reach.contains(&r.ty)))
                .map(|r| (r.name(), r.title()))
                .collect::<Vec<_>>()
        })
    };
    let from2 = v["id"].as_str().unwrap_or("").to_string();
    view! {
        {move || if open.get() {
            let options = options.clone();
            let from = from2.clone();
            let hash = hash.clone();
            view! {
                <form class="edit-form inline" on:submit=move |ev| {
                    ev.prevent_default();
                    let to = target.get_untracked();
                    let to = to.split(':').next().unwrap_or("").trim().to_string();
                    if to.is_empty() { return; }
                    write("link", json!({"from": from, "to": to, "link_type": ty.get_untracked(), "expected": hash}), "Linked", move |r| {
                        if r.is_ok() { open.set(false); target.set(String::new()); }
                    });
                }>
                    <select aria-label="Link type" prop:value=move || ty.get() on:change=move |ev| ty.set(event_target_value(&ev))>
                        {types.iter().map(|(n, _)| view! { <option value=n.clone()>{n.clone()}</option> }).collect_view()}
                    </select>
                    <input type="text" list="link-targets" placeholder="Key of the item to link to" aria-label="Target"
                        prop:value=move || target.get() on:input=move |ev| target.set(event_target_value(&ev))/>
                    <datalist id="link-targets">
                        {move || options().into_iter().map(|(n, t)| view! { <option value=n>{t}</option> }).collect_view()}
                    </datalist>
                    <button type="submit" class="primary">"Link"</button>
                    <button type="button" on:click=move |_| open.set(false)>"Cancel"</button>
                </form>
            }.into_any()
        } else {
            view! { <button class="sm ghost" on:click=move |_| open.set(true) title="Add a link (tyr link)">{icon(Icon::Plus)}"Add link"</button> }.into_any()
        }}
    }
    .into_any()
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

/// The inspector's actions that write: new items, obsolete, delete.
pub fn item_actions(v: &Value) -> AnyView {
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
    let hash = v["hash"].as_str().unwrap_or("").to_string();
    let ty = v["type"].as_str().unwrap_or("").to_string();
    let file = v["file"].as_str().unwrap_or("").to_string();
    let obsolete = s
        .index
        .with_untracked(|i| i.find(&id).is_some_and(|r| r.obsolete));
    let confirm = RwSignal::new(false);
    // The references that name it dangle once it is deleted: the confirm says where, and
    // the delete then goes through (`force`).
    let (ask, force) = delete_question(v);
    let creating = RwSignal::new(None::<bool>);
    let referring = RwSignal::new(false);
    let (id1, id2, h1, h2) = (id.clone(), id.clone(), hash.clone(), hash.clone());
    let (h3, n3) = (hash.clone(), name.clone());
    // Its text kept as the document's prose (ADR 0039): a Markdown item nothing links to.
    let back = crate::itemize::turn_back_blocked(v);
    let id3 = id.clone();
    view! {
        <div class="actions">
            <button class="sm" on:click=move |_| creating.set(Some(false)) title="New item after this one, of its type, in its file (tyr create --after)">{icon(Icon::Plus)}"New after"</button>
            <button class="sm" on:click=move |_| creating.set(Some(true)) title="New item downstream, linked to this one (tyr create --link)">{icon(Icon::Down)}"New downstream"</button>
            <button class="sm" on:click=move |_| referring.update(|o| *o = !*o) title="Write a reference, a list kept by a query, or a table into its text (tyr ref)">{icon(Icon::Reference)}"Insert reference…"</button>
            <button on:click=move |_| {
                write("obsolete", json!({"item": id1, "undo": obsolete, "expected": h1}), if obsolete { "Brought back" } else { "Marked obsolete" }, |_| {});
            } class="sm" title="tyr obsolete">{icon(if obsolete { Icon::Undo } else { Icon::Archive })}{if obsolete { "Bring back" } else { "Mark obsolete" }}</button>
            <button class="sm" prop:disabled=back.is_some()
                title=back.clone().map_or("Take its tags, fields and links off: its text stays where it is, as the document's prose (tyr delete --keep-text)".to_string(), |w| format!("Turn back into text: {w}"))
                on:click=move |_| crate::itemize::turn_back(vec![id3.clone()])>{icon(Icon::Undo)}"Turn back into text"</button>
            {move || if confirm.get() {
                let (id, h) = (id2.clone(), h2.clone());
                view! {
                    <span class="confirm">{ask.clone()}
                        <button class="sm danger" on:click=move |_| {
                            // The focus goes beside the item, not to an address that names nothing.
                            let next = s.index.with_untracked(|i| i.beside(&id));
                            write("delete", json!({"items": [id], "expected": [h], "force": force}), "Deleted", move |r| {
                                if r.is_ok() {
                                    match &next {
                                        Some(k) => store().focus_row(k),
                                        None => store().clear_focus(),
                                    }
                                }
                            });
                            confirm.set(false);
                        }>"Delete"</button>
                        <button class="sm" on:click=move |_| confirm.set(false)>"Keep"</button>
                    </span>
                }.into_any()
            } else {
                view! { <button class="sm danger-ghost" on:click=move |_| confirm.set(true) title="tyr delete: only an item nothing links to">{icon(Icon::Trash)}"Delete…"</button> }.into_any()
            }}
        </div>
        {move || creating.get().map(|down| new_item_form(down, &id, &name, &ty, &file, creating))}
        {move || referring.get().then(|| crate::build::refer_form(n3.clone(), format!("Write into the text of {n3}"), Some(h3.clone()), crate::build::Kind::Reference, Vec::new(), move || referring.set(false)))}
    }
    .into_any()
}

/// The delete confirm's question for the item `show` gave as `v`, and whether the delete
/// must be forced: the places of the references, lists and tables that name it, which then
/// dangle, and the queries whose lists show it, which then leave it out.
pub fn delete_question(v: &Value) -> (String, bool) {
    let place = |x: &Value| {
        let at = format!(
            "{}:{}",
            x["file"].as_str().unwrap_or(""),
            x["line"].as_u64().unwrap_or(0)
        );
        match x["item"]["key"].as_str().or(x["item"]["short_id"].as_str()) {
            Some(k) => format!("{at} ({k})"),
            None => at,
        }
    };
    let mut named: Vec<String> = Vec::new();
    for x in v["referenced_by"].as_array().into_iter().flatten() {
        let p = place(x);
        if !named.contains(&p) {
            named.push(p);
        }
    }
    let listed: Vec<String> = (v["listed_by"].as_array().into_iter().flatten())
        .map(place)
        .collect();
    let mut q = if named.is_empty() {
        "Delete it from its file?".to_string()
    } else {
        format!(
            "Delete it? Named at {}; {} then dangle.",
            named.join(", "),
            if named.len() == 1 {
                "that reference would"
            } else {
                "those references would"
            }
        )
    };
    if !listed.is_empty() {
        q.push_str(&format!(
            " The quer{} at {} then leave{} it out.",
            if listed.len() == 1 { "y" } else { "ies" },
            listed.join(", "),
            if listed.len() == 1 { "s" } else { "" }
        ));
    }
    (q, !named.is_empty())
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

/// Where a new item of type `t` downstream of `parent` (an id) goes, and a key it is
/// numbered like: the file and key of the parent's last item of that type below it (its
/// sibling), else the first file holding that type and an item of the type there.
pub fn downstream_place(rows: &[Row], parent: &str, t: &str) -> (String, Option<String>) {
    let sibling = rows.iter().rfind(|r| {
        r.ty == t
            && r.links
                .iter()
                .any(|l| l.project.is_none() && l.target == parent)
    });
    match sibling {
        Some(r) => {
            let like = r.key.clone().or_else(|| {
                rows.iter()
                    .filter(|x| x.ty == t && x.file == r.file)
                    .find_map(|x| x.key.clone())
            });
            (r.file.clone(), like)
        }
        None => {
            let first = rows.iter().find(|r| r.ty == t);
            let file = first.map(|r| r.file.clone()).unwrap_or_default();
            let like = rows
                .iter()
                .filter(|r| r.ty == t && r.file == file)
                .find_map(|r| r.key.clone());
            (file, like)
        }
    }
}

/// Where a new item goes: after the item, or downstream of it (linked) in a file.
enum Place<'a> {
    After,
    Down { link: &'a str, file: String },
}

/// `create`'s arguments for the new-item form: the text only when one is typed (else the
/// type's template writes its own, which `check` warns about until it is replaced).
fn create_args(
    ty: &str,
    title: &str,
    fields: serde_json::Map<String, Value>,
    text: &str,
    id: &str,
    place: Place,
) -> Value {
    let mut args = json!({"type": ty, "title": title, "fields": fields});
    if !text.trim().is_empty() {
        args["text"] = json!(text.trim_end());
    }
    match place {
        Place::Down { link, file } => {
            args["link"] = json!([format!("{link}={id}")]);
            args["file"] = json!(file);
        }
        Place::After => args["after"] = json!(id),
    }
    args
}

fn new_item_form(
    down: bool,
    id: &str,
    name: &str,
    ty: &str,
    file: &str,
    open: RwSignal<Option<bool>>,
) -> AnyView {
    let s = store();
    // Downstream: the types with a link type that reaches this item's type.
    let mut choices: Vec<(String, String)> = Vec::new();
    if down {
        choices = s.model.with_untracked(|m| downstream_choices(m, ty));
        if choices.is_empty() {
            return view! { <p class="muted small">"No link type in the model reaches this item's type from another."</p> }.into_any();
        }
    } else {
        choices.push((ty.to_string(), String::new()));
    }
    let pick = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let title = RwSignal::new(String::new());
    let text = RwSignal::new(String::new());
    // The required fields of the type chosen, and what is typed for them: the key as the
    // next free number after an item of that type (this one, for an item after it).
    let values = RwSignal::new(std::collections::HashMap::<String, String>::new());
    let own_key = s
        .index
        .with_untracked(|i| i.find(id).and_then(|r| r.key.clone()));
    let required = move |t: &str| s.model.with_untracked(|m| required_fields_in(m, t));
    let parent = id.to_string();
    let prefill = move |t: String| {
        let like = if !down {
            own_key.clone()
        } else {
            s.index
                .with_untracked(|i| downstream_place(&i.rows, &parent, &t).1)
        };
        let key_field = s.model.with_untracked(|m| {
            (m["items"].as_array().into_iter().flatten())
                .find(|x| x["name"] == t.as_str())
                .and_then(|x| x["fields"].as_array())
                .and_then(|f| f.iter().find(|f| f["unique"].as_bool().unwrap_or(false)))
                .and_then(|f| f["name"].as_str().map(str::to_string))
        });
        let mut v = std::collections::HashMap::new();
        if let (Some(k), Some(like)) = (key_field, like.as_deref().and_then(next_key_like)) {
            v.insert(k, like);
        }
        values.set(v);
    };
    prefill(choices[0].0.clone());
    let parent = id.to_string();
    let file_for = move |t: &str| -> String {
        s.index
            .with_untracked(|i| downstream_place(&i.rows, &parent, t).0)
    };
    let target_file = RwSignal::new(if down {
        file_for(&choices[0].0)
    } else {
        file.to_string()
    });
    let choices2 = choices.clone();
    let choices3 = choices.clone();
    let ty_new = ty.to_string();
    let (id, name) = (id.to_string(), name.to_string());
    view! {
        <form class="edit-form" on:submit=move |ev| {
            ev.prevent_default();
            if busy.get_untracked() {
                return;
            }
            let (t, link) = choices2[pick.get_untracked()].clone();
            // A required value to choose, left unchosen: its box takes the keys (a box is no
            // input the browser checks).
            let unchosen = required(&t).into_iter().find(|(n, options, _)| {
                !options.is_empty() && values.with_untracked(|v| v.get(n).is_none_or(|x| x.trim().is_empty()))
            });
            if let Some((n, _, _)) = unchosen {
                s.toast(format!("Choose a value for {}", crate::words::name_text(&t, &n)), true);
                focus_data_k(&format!("new/{n}"));
                return;
            }
            let fields: serde_json::Map<String, Value> = values
                .get_untracked()
                .into_iter()
                .filter(|(_, v)| !v.trim().is_empty())
                .map(|(k, v)| (k, Value::from(v.trim())))
                .collect();
            let place = if down {
                Place::Down { link: &link, file: target_file.get_untracked() }
            } else {
                Place::After
            };
            let args = create_args(&t, &title.get_untracked(), fields, &text.get_untracked(), &id, place);
            busy.set(true);
            write("create", args, "Created", move |r| {
                busy.try_set(false);
                if let Ok(v) = r {
                    open.set(None);
                    // By key where it has one: the index may not hold the new item yet.
                    let one = if v["id"].is_string() { &v } else { &v["items"][0] };
                    if let Some(k) = one["key"].as_str().or(one["id"].as_str()) {
                        store().focus(k);
                    }
                }
            });
        }>
            <h4>{if down { format!("New item downstream of {name}") } else { format!("New item after {name}") }}</h4>
            {down.then(|| view! {
                <label>{crate::words::name_text(ty_new.as_str(), "type")}<select on:change=move |ev| {
                    let k: usize = event_target_value(&ev).parse().unwrap_or(0);
                    pick.set(k);
                    target_file.set(file_for(&choices[k].0));
                    prefill(choices[k].0.clone());
                }>{choices.iter().enumerate().map(|(k, (t, l))| view! { <option value=k.to_string()>{format!("{t} ({l} {name})")}</option> }).collect_view()}</select></label>
                <label>{crate::words::name_text(ty_new.as_str(), "file")}<input type="text" placeholder="reqs/new.md" prop:value=move || target_file.get() on:input=move |ev| target_file.set(event_target_value(&ev))/></label>
            })}
            <label>{crate::words::name_text(ty_new.as_str(), "title")}<input type="text" required placeholder="What it requires, in a few words" prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev))/></label>
            <label>{crate::words::name_text(ty_new.as_str(), "text")}<textarea rows="4" placeholder="What it requires (Markdown). Empty: the type's template" prop:value=move || text.get() on:input=move |ev| text.set(event_target_value(&ev))></textarea></label>
            {move || {
                let t = choices3[pick.get()].0.clone();
                required(&t).into_iter().map(|(name, options, hint)| {
                    let (n1, n2) = (name.clone(), name.clone());
                    let current = move || values.with(|v| v.get(&n1).cloned().unwrap_or_default());
                    let set = move |v: String| values.update(|m| { m.insert(n2.clone(), v); });
                    if options.is_empty() {
                        view! { <label>{crate::words::name_label(&t, &name)}<input type="text" required placeholder=hint prop:value=current on:input=move |ev| set(event_target_value(&ev))/></label> }.into_any()
                    } else {
                        let choices = crate::words::value_choices(&t, &name, &options);
                        let k = format!("new/{name}");
                        let boxed = crate::choice::choice_box(
                            crate::words::name_text(&t, &name),
                            choices,
                            Signal::derive(current),
                            Some("choose…"),
                            Some(k),
                            Callback::new(set),
                        );
                        view! { <div class="field-choice">{crate::words::name_label(&t, &name)}{boxed}</div> }.into_any()
                    }
                }).collect_view()
            }}
            <div class="form-actions">
                <button type="submit" class="primary" aria-disabled=move || busy.get().to_string() aria-busy=move || busy.get().to_string()>{move || busy.get().then(crate::icons::spinner)}"Create"</button>
                <button type="button" on:click=move |_| open.set(None)>"Cancel"</button>
            </div>
        </form>
    }
    .into_any()
}

/// A draft of an item's text: the hash it started from and the text.
fn draft_key(project: &str, id: &str) -> String {
    format!("tyr-draft:{project}:{id}")
}

pub fn load_draft(project: &str, id: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(&saved(&draft_key(project, id))?).ok()?;
    Some((
        v["base"].as_str()?.to_string(),
        v["text"].as_str()?.to_string(),
    ))
}

fn store_draft(project: &str, id: &str, base: &str, text: &str) {
    save(
        &draft_key(project, id),
        &json!({"base": base, "text": text}).to_string(),
    );
}

pub fn drop_draft(project: &str, id: &str) {
    if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = st.remove_item(&draft_key(project, id));
    }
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
    let close = Callback::new(move |()| close());
    (move || match ready.get() {
        true => start
            .get_untracked()
            .map(|d| text_editor(&row, field.clone(), d, close))
            .unwrap_or_else(|| ().into_any()),
        false => crate::shell::loading_block("Loading…"),
    })
    .into_any()
}

/// What the editor does when the item changed while it is open ([`on_change`]).
#[derive(Debug, PartialEq)]
enum Follow {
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
/// text is never rebased or merged: what it started from is not known.
fn on_change(text: &str, orig: &str, started: Option<&str>, now: &str, field: bool) -> Follow {
    if text == orig {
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
fn dropped(started: Option<&str>, mine: &str, theirs: &str) -> usize {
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
    let id = match &field {
        Some(f) => format!("{item_id}:{f}"),
        None => item_id.clone(),
    };
    let name = row.name();
    let fd = StoredValue::new(field.clone());
    let pick = move |d: &crate::state::Detail| fd.with_value(|f| edited(d, f.as_deref()));
    let start_text = pick(&start);
    let label = match &field {
        Some(f) => format!("{} of {name}", crate::words::name_text(&row.ty, f)),
        None => format!("Text of {name}"),
    };
    let (base, text, restored) = match load_draft(&project, &id) {
        Some((b, t)) if t != start_text => (b, t, true),
        _ => (start.hash.clone(), start_text.clone(), false),
    };
    // The rich editor unless the user chose Markdown; text with CR is edited as written.
    let rich =
        RwSignal::new(saved("tyr-editor").as_deref() != Some("plain") && !text.contains('\r'));
    // Where the draft started, for the three-way compare (unknown for a restored draft).
    let started = RwSignal::new((!restored).then(|| start_text.clone()));
    let file = row.file.clone();
    let refs_in = StoredValue::new(field.is_none().then(|| file.clone()));
    // The text as it was on disk: a restored draft differs from it, and is not replaced
    // when the item changes (the banner asks instead).
    let orig = RwSignal::new(start_text.clone());
    let base = RwSignal::new(base);
    let text = RwSignal::new(text);
    let compare = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let saved_err = RwSignal::new(None::<String>);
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
    // The item changed: followed, taken in or merged when nothing needs choosing.
    crate::effects::effect(move || {
        if let Some(r) = theirs.get()
            && r.hash != base.get_untracked()
        {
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
                    } else {
                        text.set(now.clone());
                    }
                    orig.set(now.clone());
                    started.set(Some(now));
                    base.set(r.hash.clone());
                }
                Follow::Rebase => base.set(r.hash.clone()),
                Follow::Ask => {}
            }
        }
    });
    // A draft follows its base (Keep mine, Use theirs), so a reload offers the same choice.
    let (p4, i4) = (project.clone(), id.clone());
    crate::effects::effect(move || {
        let b = base.get();
        if text.get_untracked() != orig.get_untracked() {
            store_draft(&p4, &i4, &b, &text.get_untracked());
        }
    });
    let conflict = move || match (now.get(), theirs.get()) {
        (None, _) => Some(None),
        (_, Some(r)) if r.hash != base.get() => Some(Some(r)),
        _ => None,
    };
    let (p2, i2, item2) = (project.clone(), id.clone(), item_id.clone());
    let do_save = move |expected: String| {
        let (p, i) = (p2.clone(), i2.clone());
        let f2 = file.clone();
        // References, lists and tables added in the editor are tags only: their text is
        // written after the save, as `check --fix` does, in this file. Decided now: the
        // editor may be gone when the answer comes.
        let fix_refs = fd.with_value(Option::is_none)
            && needs_fix(&orig.get_untracked(), &text.get_untracked());
        busy.set(true);
        let args = match fd.get_value() {
            Some(f) => {
                json!({"item": item2.clone(), "fields": [format!("{f}={}", text.get_untracked())], "expected": expected})
            }
            None => {
                json!({"item": item2.clone(), "text": text.get_untracked(), "expected": expected})
            }
        };
        write("set", args, "Saved", move |r| {
            busy.set(false);
            match r {
                Ok(_) => {
                    drop_draft(&p, &i);
                    if fix_refs {
                        write("assign_ids", json!({"paths": [f2.clone()]}), FILLED, |_| {});
                    }
                    // The editor may be gone by now (the user moved on): try.
                    close.try_run(());
                }
                Err(e) if e.kind == "conflict" => saved_err.set(Some(e.message)),
                Err(e) => saved_err.set(Some(e.message)),
            }
        });
    };
    let do_save = StoredValue::new_local(do_save);
    let pid = StoredValue::new((project.clone(), id.clone()));
    let n4 = StoredValue::new(name.clone());
    let n2 = name.clone();
    let lb = StoredValue::new(label);
    let save_tip = if field.is_some() {
        "Save (Ctrl+Enter): tyr set NAME=…, refused if the item changed meanwhile"
    } else {
        "Save (Ctrl+Enter): tyr set --text, refused if the item changed meanwhile"
    };
    view! {
        <div class="text-editor">
            {restored.then(|| view! { <p class="notice">"Your unsaved text from before is back."</p> })}
            {move || merged.get().map(|n| view! {
                <p class="notice">{format!(
                    "Merged their change ({n} line{}) into your text: Save writes both.",
                    if n == 1 { "" } else { "s" }
                )}</p>
            })}
            {move || conflict().map(|c| match c {
                None => view! {
                    <div class="banner err">
                        <strong>{format!("{n2} was deleted outside this window.")}</strong>
                        " Your text is kept here; copy it, or discard it."
                    </div>
                }.into_any(),
                Some(r) => {
                    let (r2, r3) = (r.clone(), r.clone());
                    let n = dropped(started.get().as_deref(), &text.get(), &pick(&r));
                    let drops = format!("Keep mine drops their change of {n} line{}.", if n == 1 { "" } else { "s" });
                    view! {
                        <div class="banner">
                            <strong>{format!("{} changed outside this window.", n4.get_value())}</strong>
                            " Compare your text with theirs, then keep one. " {drops.clone()}
                            <div class="form-actions">
                                <button on:click=move |_| compare.update(|c| *c = !*c)>{move || if compare.get() { "Hide compare" } else { "Compare" }}</button>
                                <button on:click=move |_| base.set(r2.hash.clone()) title=format!("Save yours over theirs. {drops}")>"Keep mine"</button>
                                <button on:click=move |_| { text.set(pick(&r3)); base.set(r3.hash.clone()); } title="Drop yours and take theirs">"Use theirs"</button>
                            </div>
                        </div>
                    }.into_any()
                }
            })}
            {move || (compare.get()).then(|| theirs.get().map(|r| {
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
            }))}
            {mode_switch(rich, Signal::derive(move || orig.with(|t| t.contains('\r'))))}
            {move || if rich.get() {
                let pid = pid;
                crate::wysiwyg::rich_editor(
                    text,
                    lb.get_value(),
                    Callback::new(move |md: String| {
                        pid.with_value(|(p, i)| store_draft(p, i, &base.get_untracked(), &md));
                        text.set(md);
                    }),
                    Callback::new(move |()| if conflict().is_none() && !busy.get_untracked() { do_save.with_value(|f| f(base.get_untracked())); }),
                    // References are written into an item's text, not into a field.
                    refs_in.get_value(),
                    false,
                )
            } else {
                view! {
                    <textarea class="plain" spellcheck="true" aria-label=lb.get_value()
                        prop:value=move || text.get()
                        on:input=move |ev| {
                            let t = event_target_value(&ev);
                            pid.with_value(|(p, i)| store_draft(p, i, &base.get_untracked(), &t));
                            text.set(t);
                        }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            if (ev.ctrl_key() || ev.meta_key()) && ev.key() == "Enter" {
                                ev.prevent_default();
                                if conflict().is_none() && !busy.get_untracked() { do_save.with_value(|f| f(base.get_untracked())); }
                            }
                        }></textarea>
                }.into_any()
            }}
            {move || saved_err.get().map(|e| view! { <p class="error-text">{e}</p> })}
            <div class="form-actions">
                <button class="primary" disabled=move || busy.get() || conflict().is_some() aria-busy=move || busy.get().to_string()
                    on:click=move |_| do_save.with_value(|f| f(base.get_untracked()))
                    title=save_tip>{move || busy.get().then(crate::icons::spinner)}"Save"</button>
                <button on:click=move |_| { drop_draft(&project, &id); close.try_run(()); }>"Cancel"</button>
                <span class="muted small">"Ctrl+Enter saves. Refused if the item changed meanwhile."</span>
            </div>
        </div>
    }
    .into_any()
}

/// What a save that needed [`needs_fix`] says after `assign_ids` wrote the text.
pub const FILLED: &str = "References, lists and tables written";

/// Whether `after` holds a tag that `before` does not, of what the editor writes as tags
/// only: references without their text (`<tyr-ref target="…"/>`), lists, queries and
/// tables (`/` List of items…, Table of items…), each compared as written, so that one
/// put in place of another counts. Then `assign_ids` on the file writes their text after
/// the save.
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

/// The text editors' **Rich text | Markdown** switch (an item's text, a document's prose),
/// the choice kept in `tyr-editor`; `cr`: the text has CR line ends, which only the
/// Markdown editor keeps. One view for both editors: two copies cost the wasm.
pub fn mode_switch(rich: RwSignal<bool>, cr: Signal<bool>) -> AnyView {
    view! {
        <div class="seg mode" role="group" aria-label="Editor">
            <button type="button" aria-pressed=move || rich.get().to_string() class:active=move || rich.get()
                on:click=move |_| { rich.set(true); save("tyr-editor", "rich"); }
                disabled=move || cr.get()
                title=move || if cr.get() {
                    "This text has CR LF line ends, which only the Markdown editor keeps"
                } else {
                    "Edit as rendered text; blocks it cannot keep are edited as Markdown"
                }>"Rich text"</button>
            <button type="button" aria-pressed=move || (!rich.get()).to_string() class:active=move || !rich.get()
                on:click=move |_| { rich.set(false); save("tyr-editor", "plain"); }
                title="Edit the Markdown as written in the file">"Markdown"</button>
        </div>
    }
    .into_any()
}

/// Mark a link reviewed (tyr review ITEM --to TARGET --link TYPE); `then` learns whether
/// the write answered that it was.
pub fn mark_reviewed(item: &str, target: &str, ty: &str, then: impl FnOnce(bool) + 'static) {
    write(
        "review",
        json!({"items": [item], "to": target, "link": ty}),
        "Marked reviewed",
        |r| then(r.is_ok_and(|v| v["reviewed"] == true)),
    );
}

/// Gives the keys to the control named `data-k="k"`.
fn focus_data_k(k: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| {
            d.query_selector(&format!("[data-k=\"{k}\"]"))
                .ok()
                .flatten()
        })
        .and_then(|e| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(e).ok())
    {
        let _ = el.focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    /// the exact `tyr -C DIR review` command; a `--readonly` server names `--readonly`, for
    /// an external too.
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
        let card = &views[views.find("<section class=\"rcard changed-card\"").unwrap()..];
        let card = &card[..card.find("rcard-body").unwrap()];
        assert!(card.contains("crate::edit::read_only_why(Some((&item, &target)))"));
        assert!(card.contains("format!(\"{p}:{}\", name(&l[\"target\"]))"));
        assert!(card.contains("read_only_note(why, \"mark-reviewed-note\")"));
        assert!(card.contains("(!writable).then(crate::edit::read_only_badge)"));
        let shell = crate::shell::SOURCE;
        let keys = &shell[shell.find("\"e\" => {").unwrap()..];
        let keys = &keys[..keys.find("\"f\" =>").unwrap()];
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
        assert_eq!(dropped(Some(orig), mine, body), 1);
        assert_eq!(dropped(None, mine, title), 2);
    }

    /// <tyr-item id="adc395e0-0cc3-4588-8093-35f5f9961f64" type="unittest">
    /// With two rules of one link type name (one for coverage), "New downstream" offers
    /// each type once and "Add link" the link type once, reaching the types of both; a new
    /// item goes to the file of the parent's last item of its type, numbered like it, else
    /// to the first file of the type, numbered like an item there.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn create_offers_each_choice_once_by_the_neighbours() {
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
        let sel: crate::state::Selected = serde_json::from_value(json!({
            "columns": ["id", "key", "type", "title", "file", "line", "end_line", "obsolete", "hash", "link_ids"],
            "rows": [
                ["aaaa-1", "STK-1", "stk", "Top", "stk.md", 3, 5, false, "h", []],
                ["aaaa-2", "STK-2", "stk", "Other", "stk.md", 9, 11, false, "h", []],
                ["bbbb-1", "SW-ARCH-1", "sw", "A", "arch.md", 1, 2, false, "h", ["refines aaaa-2"]],
                ["bbbb-2", "SW-EXP-1", "sw", "E", "export.md", 1, 2, false, "h", ["refines aaaa-1"]],
                ["bbbb-3", "SW-EXP-2", "sw", "F", "export.md", 4, 5, false, "h", ["refines aaaa-1"]],
            ],
        }))
        .unwrap();
        let rows = sel.into_rows();
        assert_eq!(
            downstream_place(&rows, "aaaa-1", "sw"),
            ("export.md".to_string(), Some("SW-EXP-2".to_string()))
        );
        assert_eq!(
            downstream_place(&rows, "aaaa-9", "sw"),
            ("arch.md".to_string(), Some("SW-ARCH-1".to_string()))
        );
    }

    /// <tyr-item id="7c9c82a2-96ad-4215-9ccc-790bb25cd481" type="unittest">
    /// The new-item form sends the text typed below the title to `create`, and no text
    /// when none is typed, downstream (linked, in the file chosen) and after the item.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_item_form_sends_its_text() {
        let down = Place::Down {
            link: "refines",
            file: "sw.md".into(),
        };
        let a = create_args(
            "sw",
            "Hold",
            Default::default(),
            "It shall hold.\n",
            "aaaa-1",
            down,
        );
        assert_eq!(a["text"], "It shall hold.");
        assert_eq!(a["link"], json!(["refines=aaaa-1"]));
        assert_eq!(a["file"], "sw.md");
        let b = create_args(
            "sw",
            "Hold",
            Default::default(),
            "  ",
            "aaaa-1",
            Place::After,
        );
        assert!(b.get("text").is_none());
        assert_eq!(b["after"], "aaaa-1");
    }

    /// <tyr-item id="c7a91e3d-4b25-4f86-9d10-2e8b5f6a7c04" type="unittest">
    /// "Add link" offers the link types the model allows from the item's type (a link
    /// type without `from` allows every type), and a write's notice names the item, the
    /// link with its type and target, or where a new item went, the project when it is an
    /// external, and the first line of what the check now finds about it, with how many
    /// more, for every write.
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
        // Every write the same way: the first finding, and how many more.
        let deleted = json!({"deleted": [{"key": "SW-2"}],
            "findings": ["error[dangling-ref]: …", "warning[stale]: …"]});
        assert_eq!(
            told(&deleted, "Deleted", None),
            (
                "Deleted: SW-2 — check: error[dangling-ref]: … (+1 more: Check)".to_string(),
                true
            )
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
    }

    /// <tyr-item id="a6ff38f8-1545-4814-8caf-2186b0ea9f56" type="unittest">
    /// The delete confirm names the places of the references that name the item, which
    /// then dangle (the delete is then forced), and the queries that leave it out; an item
    /// nothing names is asked about plainly and not forced.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn delete_confirm_names_references() {
        assert_eq!(
            delete_question(&json!({"key": "SW-1"})),
            ("Delete it from its file?".to_string(), false)
        );
        let v = json!({"referenced_by": [
            {"file": "a.md", "line": 3, "item": null},
            {"file": "b.md", "line": 9, "item": {"key": "SW-2"}}
        ], "listed_by": [{"file": "a.md", "line": 12, "item": null, "q": "true"}]});
        assert_eq!(
            delete_question(&v),
            (
                "Delete it? Named at a.md:3, b.md:9 (SW-2); those references would then \
                 dangle. The query at a.md:12 then leaves it out."
                    .to_string(),
                true
            )
        );
    }

    /// <tyr-item id="04277171-dfca-4061-aed5-7bb1f533aaeb" type="unittest">
    /// The item pane knows a derived field by its template and a field of several lines by
    /// its kind; a derived field without a value names the item's fields it needs (not its
    /// document's), and a value taller than 8 lines is cut, with Show all.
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
        assert!(!tall("one\ntwo"));
        assert!(tall(&"line\n".repeat(9)));
        assert!(tall(&"word ".repeat(200)));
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

    /// <tyr-item id="1e1b3423-dcab-42cd-ba0d-167e3b84bedd" type="unittest">
    /// A new item is asked for the fields its type requires, with their values (a bool's
    /// true and false) or the pattern to type, and its key is offered as the next free number after a sibling's.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_item_is_asked_what_its_type_requires() {
        let m = json!({"items": [{"name": "sw_req", "fields": [
            {"name": "key", "type": "pattern", "regex": "SW-[A-Z]+-\\d+", "required": true, "unique": true},
            {"name": "asil", "type": "enum", "values": ["QM", "A"], "required": true},
            {"name": "status", "type": "enum", "values": ["draft"]},
            {"name": "safe", "type": "bool", "required": true}
        ]}]});
        let req = required_fields_in(&m, "sw_req");
        assert_eq!(req.len(), 3);
        assert_eq!(req[2].1, ["true", "false"]);
        assert_eq!(req[0].2, "SW-[A-Z]+-\\d+");
        assert_eq!(req[1].1, ["QM", "A"]);
        assert!(required_fields_in(&m, "other").is_empty());
        assert_eq!(next_key_like("SW-BRK-12").as_deref(), Some("SW-BRK-#"));
        assert_eq!(next_key_like("ABC"), None);
        assert_eq!(next_key_like("42"), None);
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
}
