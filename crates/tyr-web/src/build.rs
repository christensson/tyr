//! Builders (ADR 0021, M4): a reference, a list, a list kept by a query and a table, each
//! written by one `ref` call; and prose between items, edited with `edit_doc`. The form
//! shows the `tyr ref` command it runs, so the user learns the words an agent uses.
//! Opened from the text editor (`/` List of items…, Table of items…), the form inserts
//! the list's or table's tags at the caret instead ([`insert_form`], [`block_source`]),
//! and `check --fix` on the file writes their rows after the save.

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::shell::Word;
use tyr_core::words;

use crate::api;
use crate::drafts::{self, Of};
use crate::edit::{write, write_text};
use crate::icons::{Icon, icon};
use crate::leave::Leave;
use crate::state::store;

/// What the builder writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A mention in the text becomes a `<tyr-ref>`.
    Reference,
    /// Items added to a `<tyr-list>`.
    List,
    /// Items added to a `<tyr-table>`.
    Table,
}

/// A heading a list or table can go after: its text, and its line where another heading of
/// the document reads the same.
pub type Chapter = (String, Option<usize>);

/// The headings of a document, each its text and line, as [`Chapter`]s.
pub fn chapters<'a>(headings: impl Iterator<Item = (&'a str, usize)> + Clone) -> Vec<Chapter> {
    (headings.clone())
        .map(|(h, line)| {
            let several = headings.clone().filter(|(o, _)| *o == h).count() > 1;
            (h.to_string(), several.then_some(line))
        })
        .collect()
}

/// The builder's choices, as the user left them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub to: Vec<String>,
    pub mention: String,
    pub key_title: bool,
    pub query: String,
    /// The other project whose items the query asks for; empty: this one.
    pub project: String,
    pub by_key: bool,
    pub limit: String,
    pub columns: String,
    /// In a document: the heading whose section a new list or table ends (`after`); empty
    /// for the document's end.
    pub after: String,
    /// With `after`: the heading's line, where another reads the same.
    pub line: Option<usize>,
}

fn words(s: &str) -> Vec<String> {
    s.split([',', ' '])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The `ref` arguments for a builder's choices, or what is missing.
pub fn ref_args(
    kind: Kind,
    from: &str,
    expected: Option<&str>,
    s: &Spec,
) -> Result<Value, &'static str> {
    let q = s.query.trim();
    let mut a = json!({"from": from});
    match kind {
        Kind::Reference => {
            let [to] = s.to.as_slice() else {
                return Err("Choose the item to refer to");
            };
            a["to"] = json!([to]);
            if !s.mention.trim().is_empty() {
                a["mention"] = json!(s.mention.trim());
            }
        }
        Kind::List | Kind::Table => {
            if s.to.is_empty() && q.is_empty() {
                return Err("Choose items, or give a query");
            }
            if !s.to.is_empty() {
                a["to"] = json!(s.to);
            }
            if kind == Kind::List {
                a["list"] = json!(true);
            } else {
                a["table"] = json!(true);
                let c = words(&s.columns);
                if !c.is_empty() {
                    a["columns"] = json!(c);
                }
            }
            if !s.after.trim().is_empty() {
                a["after"] = json!(s.after.trim());
                if let Some(n) = s.line {
                    a["line"] = json!(n);
                }
            }
            if !q.is_empty() {
                a["query"] = json!(q);
                if !s.project.is_empty() {
                    a["query_project"] = json!(s.project);
                }
                if s.by_key {
                    a["sort"] = json!("key");
                }
                match s.limit.trim() {
                    "" => {}
                    n => match n.parse::<usize>() {
                        Ok(n) if n > 0 => a["limit"] = json!(n),
                        _ => return Err("The limit is a number of items"),
                    },
                }
            }
        }
    }
    if s.key_title {
        a["show"] = json!("key-title");
    }
    if let Some(e) = expected {
        a["expected"] = json!(e);
    }
    Ok(a)
}

/// Quote a word for a shell of the computer with the project when it needs it.
fn sh(w: &str) -> Word {
    tyr_core::shell::word(w, posix)
}

fn option(flag: &str, w: &str) -> Word {
    tyr_core::shell::option(flag, w, posix)
}

fn posix(w: &str) -> String {
    if !w.is_empty()
        && w.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:,".contains(c))
    {
        w.to_string()
    } else {
        format!("'{}'", w.replace('\'', r"'\''"))
    }
}

/// The `tyr ref` command that writes the same as `args` (without `expected`).
pub fn ref_command(args: &Value) -> Word {
    let mut c = vec!["tyr ref".into(), sh(args["from"].as_str().unwrap_or(""))];
    for t in args["to"].as_array().into_iter().flatten() {
        c.push(sh(t.as_str().unwrap_or("")));
    }
    for flag in ["list", "table"] {
        if args[flag] == json!(true) && !(flag == "table" && args["columns"].is_array()) {
            c.push(words!("--{flag}"));
        }
    }
    if let Some(cols) = args["columns"].as_array() {
        let cols: Vec<&str> = cols.iter().filter_map(Value::as_str).collect();
        c.push(option("--columns", &cols.join(",")));
    }
    for (flag, key) in [
        ("--mention", "mention"),
        ("-q", "query"),
        ("--query-project", "query_project"),
        ("--sort", "sort"),
        ("--show", "show"),
        ("--after", "after"),
    ] {
        if let Some(v) = args[key].as_str() {
            let v = match key {
                "query" => tyr_core::shell::query(v),
                _ => v.into(),
            };
            c.push(option(flag, &v));
        }
    }
    for flag in ["limit", "line"] {
        if let Some(n) = args[flag].as_u64() {
            c.push(words!("--{flag} {n}"));
        }
    }
    Word::all(&c)
}

/// The fields of any item type of a project's model (its JSON); none known while it is not read.
pub fn field_names(model: &Value) -> Option<Vec<String>> {
    let fields = (model["items"].as_array().into_iter().flatten())
        .flat_map(|t| t["fields"].as_array().into_iter().flatten())
        .filter_map(|f| f["name"].as_str().map(str::to_string));
    (!model.is_null()).then(|| fields.collect())
}

/// What is wrong with the columns of a table that asks the projects `asked` (`None`: the one
/// shown), by the rule `ref` and `check` apply (ADR 0071): each is a field of one of them. While
/// what one of them has is not known, none is refused here: `check` judges it.
pub fn column_problem(asked: &[Option<&str>], columns: &[String], of: &Fields) -> Option<String> {
    let known: Option<Vec<Vec<String>>> = asked.iter().map(|p| of(*p)).collect();
    tyr_core::refs::column_problem_with(columns, asked, |c| {
        (known.as_ref()).is_none_or(|all| all.iter().flatten().any(|f| f == c))
    })
}

/// The fields of a project's model ([`field_names`]), by its id; `None`: of the one shown.
type Fields<'a> = dyn Fn(Option<&str>) -> Option<Vec<String>> + 'a;

/// An item as a tag names it: its project when it is another one, and its id.
type Named = (Option<String>, String);

/// The tags a list or table of the builder's choices is written as, by tyr-core's
/// `refs::new_block` (as `ref` writes a new one), in the data view (no comment prefix,
/// `\n`): the items chosen by their ids (`id_of` one as named: its project, when another,
/// and its id), then the query. A table's columns are fields of the projects these ask, by
/// `fields`.
/// What is missing or wrong is said instead.
pub fn block_source(
    kind: Kind,
    s: &Spec,
    fields: &Fields,
    id_of: &dyn Fn(&str) -> Option<Named>,
) -> Result<String, String> {
    use tyr_core::refs::{Show, new_block, query_tag_in, ref_tag};
    // The same checks as `ref`'s arguments: items or a query, a limit that is a number.
    ref_args(kind, "", None, s).map_err(str::to_string)?;
    let show = if s.key_title {
        Show::KeyTitle
    } else {
        Show::Key
    };
    let (mut tags, mut asked) = (Vec::new(), Vec::new());
    for t in &s.to {
        let (project, id) = id_of(t).ok_or_else(|| format!("No item {t}"))?;
        tags.push(ref_tag(&id, project.as_deref(), show));
        asked.push(project);
    }
    let q = s.query.trim();
    if !q.is_empty() {
        let limit = s.limit.trim().parse::<usize>().ok();
        tags.push(query_tag_in(
            q,
            Some(s.project.as_str()).filter(|p| !p.is_empty()),
            s.by_key.then_some("key"),
            limit,
            s.key_title.then_some(Show::KeyTitle),
        ));
        asked.push(Some(s.project.clone()).filter(|p| !p.is_empty()));
    }
    let columns = (kind == Kind::Table).then(|| words(&s.columns));
    if let Some(c) = &columns {
        // Each project once, in the order the table asks them.
        let mut once: Vec<Option<&str>> = Vec::new();
        for p in asked.iter().map(Option::as_deref) {
            if !once.contains(&p) {
                once.push(p);
            }
        }
        if let Some(m) = column_problem(&once, c, fields) {
            return Err(m);
        }
    }
    let joined = columns.map(|c| c.join(", "));
    Ok(new_block(&tags, joined.as_deref(), "", "\n").text)
}

/// What the insert form says will be written, and when.
pub fn written_when_saved(kind: Kind, file: &str) -> String {
    let what = if kind == Kind::Table { "rows" } else { "items" };
    let command = words!("tyr check --fix {}", tyr_core::api::name_word(file));
    // None that leaves the file out: it would write more than this one.
    let command = command.text().map_or(String::new(), |c| format!("{c}; "));
    format!("{what} filled when you save ({command}none with write_results: false)")
}

/// The query box's example: a query for the model's first item type, so that it runs as
/// written.
pub fn query_example(model: &Value) -> String {
    let t = model["items"][0]["name"].as_str().unwrap_or("sw_req");
    format!("CEL, as tyr list -q: type == \"{t}\"")
}

/// What the query preview says: how many items the query finds, the first few, and how
/// many of them a limit keeps (the order is the list's own).
pub fn found(keys: &[String], limit: Option<usize>) -> String {
    let n = keys.len();
    let mut t = format!("Finds {n} item{}", if n == 1 { "" } else { "s" });
    if n > 0 {
        let shown: Vec<&str> = keys.iter().take(8).map(String::as_str).collect();
        t.push_str(&format!(
            ": {}{}",
            shown.join(", "),
            if n > shown.len() { ", …" } else { "" }
        ));
    }
    if let Some(l) = limit.filter(|l| *l < n) {
        t.push_str(&format!("; the limit keeps {l}"));
    }
    t
}

/// What `list` is asked for the preview of the query `q` over `project`, else this one.
fn preview_args(q: &str, project: &str) -> Value {
    let mut a = json!({"query": q, "select": ["key"]});
    if !project.is_empty() {
        a["project"] = json!(project);
    }
    a
}

/// The ids of the projects that `model` lists as externals.
fn external_ids(model: &Value) -> Vec<String> {
    let all = model["externals"].as_array().into_iter().flatten();
    all.filter_map(|x| x["id"].as_str().map(str::to_string))
        .collect()
}

/// Whose items a query asks for, where the model lists `others`.
fn project_choice(others: &[String], spec: RwSignal<Spec>) -> Option<AnyView> {
    if others.is_empty() {
        return None;
    }
    let choice = |id: String, label: String| {
        let value = id.clone();
        let chosen = move || spec.with(|sp| sp.project == id);
        view! { <option value=value selected=chosen>{label}</option> }.into_any()
    };
    let own = choice(
        String::new(),
        format!("this project ({})", store().project()),
    );
    let others = others.iter().map(|p| choice(p.clone(), p.clone()));
    let all = std::iter::once(own).chain(others).collect_view();
    Some(
        view! {
            <label class="field"><span>"Items of"</span>
                <select title="The project whose items the query finds (tyr ref --query-project ID)"
                    on:change=move |ev| { let p = event_target_value(&ev); spec.update(|sp| sp.project = p); }>{all}</select>
            </label>
        }
        .into_any(),
    )
}

/// The box an item is chosen in: where the builder's keys go first.
pub const REFER_FIRST: &str = "form.builder .picks .choice-btn";

/// Insert reference… pressed, of what the builder writes into, `from`: the builder opens with the keyboard in it, or
/// closes, asking first as by its Cancel.
pub fn toggle_refer(open: RwSignal<bool>, from: &str) {
    if open.get_untracked() {
        let form = crate::keyboard::marked("data-form", &refers(from));
        match crate::keyboard::drawn_one(&format!("{form} [data-leave]")) {
            Some(cancel) => cancel.click(),
            None => open.set(false),
        }
        return;
    }
    open.set(true);
    crate::keyboard::to(&[REFER_FIRST]);
}

/// The name (`data-opens`) of the button that opens Insert reference… of `from`, an item's id
/// or a document's file: both can be on the page.
pub fn refers(from: &str) -> String {
    format!("refer/{from}")
}

/// Closed, written or not: the button of `from` ([`refers`]) has the keyboard again.
pub fn close_refer(open: RwSignal<bool>, from: &str) {
    open.set(false);
    crate::keyboard::after(&[&crate::keyboard::opener(&refers(from))]);
}

/// The builder, writing into `from` (an item, or a Markdown file for its text outside
/// items). `close` is called after a write.
///
/// `headings`: a document's headings, offered as where a new list or table goes (after
/// the section of one); none for an item, where it goes at the end of its text.
pub fn refer_form(
    from: String,
    place: String,
    expected: Signal<Option<String>>,
    start: Kind,
    headings: Vec<Chapter>,
    close: impl Fn() + Send + Sync + 'static,
) -> AnyView {
    // One form for every caller: a closure type of its own would copy it. Run with
    // `try_run`: a write's answer may come after the form is gone.
    let close = Callback::new(move |()| close());
    refer_form_built(
        (from.clone(), from),
        place,
        expected,
        start,
        headings,
        None,
        close,
    )
}

/// The builder opened from the text editor: a list or table of items whose tags `insert`
/// gets (the editor puts them at its caret), written into `file`, in the text of `item`, when
/// that is saved. Escape or Cancel inserts nothing.
pub fn insert_form(
    (file, item): (String, String),
    start: Kind,
    insert: Callback<String>,
    close: Callback<()>,
) -> AnyView {
    let place = match start {
        Kind::Table => "Table of items at the caret",
        _ => "List of items at the caret",
    };
    refer_form_built(
        (file, item),
        place.into(),
        Signal::stored(None),
        start,
        Vec::new(),
        Some(insert),
        close,
    )
}

/// The columns a new table starts with.
const COLUMNS: &str = "key, title";

/// Whether something is typed in the builder: the items picked are only chosen.
fn typed_in(sp: &Spec) -> bool {
    let own = |t: &str| !t.trim().is_empty();
    own(&sp.query) || own(&sp.mention) || own(&sp.limit) || sp.columns != COLUMNS
}

/// `within`: whose queries tell the project a new one most likely asks.
fn refer_form_built(
    (from, within): (String, String),
    place: String,
    expected: Signal<Option<String>>,
    start: Kind,
    headings: Vec<Chapter>,
    insert: Option<Callback<String>>,
    close: Callback<()>,
) -> AnyView {
    let s = store();
    let inserting = insert.is_some();
    let own = match inserting {
        true => format!("insert/{from}"),
        false => refers(&from),
    };
    let action = if inserting { "Insert" } else { "Write" };
    let kind = RwSignal::new(start);
    // The projects a query can ask, and the one that the queries there ask already.
    let others = s.model.with_untracked(external_ids);
    let spec = RwSignal::new(Spec {
        columns: COLUMNS.into(),
        project: Some(s.likely_project(&within))
            .filter(|p| others.contains(p))
            .unwrap_or_default(),
        ..Spec::default()
    });
    let from_c = from.clone();
    let args = crate::effects::memo(move || {
        spec.with(|sp| ref_args(kind.get(), &from_c, expected.get().as_deref(), sp))
    });
    // In insert mode: the tags it inserts, or what is wrong.
    let source = crate::effects::memo(move || {
        if !inserting {
            return Err(String::new());
        }
        let id_of = |name: &str| crate::finder::known(name).map(|i| (i.project, i.id));
        // Judged again once the model of another project is read.
        let fields = |p: Option<&str>| s.with_model(p, field_names);
        spec.with(|sp| block_source(kind.get(), sp, &fields, &id_of))
    });
    // The query's items now: asked 300 ms after the query (or the kind) last changed.
    let preview = RwSignal::new(None::<Result<Vec<String>, String>>);
    let asked = crate::latest::Latest::of_view();
    let query = crate::effects::memo(move || {
        (kind.get() != Kind::Reference)
            .then(|| spec.with(|sp| (sp.query.trim().to_string(), sp.project.clone())))
            .filter(|q| !q.0.is_empty())
    });
    let previewed = StoredValue::new(None::<String>);
    crate::effects::effect(move || {
        let q = query.get();
        let project = q.as_ref().map(|q| q.1.clone());
        // What another project has is not what is asked for now.
        if q.is_none() || previewed.with_value(|was| *was != project) {
            preview.set(None);
        }
        previewed.set_value(project);
        let args = q.map(|(q, p)| preview_args(&q, &p));
        asked.read(300, "list", args, move |r| {
            preview.set(Some(match r {
                Ok(v) => Ok(v["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|row| match &row[0] {
                        Value::String(k) => k.clone(),
                        _ => "(no key)".into(),
                    })
                    .collect()),
                // Its other lines point into the query, which the box shows.
                Err(e) => Err(e.message.lines().next().unwrap_or_default().to_string()),
            }));
        });
    });
    // Nothing is inserted while its query fails, or before it was asked of the project chosen.
    let unsure = move || match preview.get() {
        Some(r) => r.is_err(),
        None => query.with(Option::is_some),
    };
    let busy = RwSignal::new(false);
    let leave = Leave::new();
    // Escape and Cancel.
    let out = move || {
        if leave.now(spec.with_untracked(typed_in)) {
            close.try_run(());
        }
    };
    crate::effects::effect(move || {
        spec.track();
        leave.stay();
    });
    let add_pick = Callback::new(move |(i, _): (tyr_core::api::ItemSummary, String)| {
        let name = crate::finder::name(&i);
        spec.update(|sp| {
            if kind.get_untracked() == Kind::Reference {
                sp.to.clear();
            }
            if !sp.to.contains(&name) {
                sp.to.push(name);
            }
        });
    });
    let tab = move |k: Kind, label: &'static str, hint: &'static str| {
        view! {
            <button type="button" title=hint aria-pressed=move || (kind.get() == k).to_string()
                class:active=move || kind.get() == k on:click=move |_| {
                    kind.set(k);
                    if k == Kind::Reference { spec.update(|sp| sp.to.truncate(1)); }
                }>{label}</button>
        }
    };
    // Of the project asked, whose types those are.
    let example = Signal::derive(move || {
        let of = spec.with(|sp| sp.project.clone());
        s.with_model(
            Some(&of).filter(|p| !p.is_empty()).map(String::as_str),
            query_example,
        )
    });
    let field = move |label: &'static str,
                      get: fn(&Spec) -> String,
                      set: fn(&mut Spec, String),
                      ph: Signal<String>| {
        view! {
            <label class="field"><span>{label}</span>
                <input type="text" placeholder=move || ph.get() prop:value=move || spec.with(get)
                    on:input=move |ev| { let v = event_target_value(&ev); spec.update(|sp| set(sp, v)); }/>
            </label>
        }
    };
    view! {
        <form class="edit-form builder" data-form=own
            on:keydown=move |ev| if ev.key() == "Escape" {
                // Nothing inserted; the editor around keeps its Escape for itself.
                ev.prevent_default();
                ev.stop_propagation();
                out();
            } else {
                crate::leave::saves(&ev);
            }
            on:submit=move |ev| {
            ev.prevent_default();
            if busy.get_untracked() { return; }
            if let Some(ins) = insert {
                // Refused while the query fails: what it inserts would not fill.
                if let (Ok(src), false) = (source.get_untracked(), untrack(unsure)) {
                    ins.run(src);
                }
                return;
            }
            if let Ok(a) = args.get_untracked() {
                let done = match kind.get_untracked() { Kind::Reference => "Reference written", Kind::List => "List written", Kind::Table => "Table written" };
                busy.set(true);
                write("ref", a, done, move |r| { busy.try_set(false); if r.is_ok() { close.try_run(()); } });
            }
        }>
            <h4>{place}</h4>
            <div class="seg" role="group" aria-label="What to write">
                {(!inserting).then(|| tab(Kind::Reference, "Reference", "Turn a mention in the text into a <tyr-ref>"))}
                {tab(Kind::List, "List", "Add items to a <tyr-list>, or keep it filled by a query")}
                {tab(Kind::Table, "Table", "Add items to a <tyr-table> with columns")}
            </div>
            <div class="picks">
                {part(move || spec.with(|sp| sp.to.clone()).into_iter().map(|t| {
                    let t2 = t.clone();
                    let label = format!("Remove {t}");
                    view! { <span class="chip">{t}<button type="button" aria-label=label.clone() title=label on:click=move |_| spec.update(|sp| sp.to.retain(|x| *x != t2))>{icon(Icon::X)}</button></span> }
                }).collect_view())}
                {crate::finder::target_box("Item", Signal::stored(Default::default()), Signal::stored(String::new()), add_pick)}
            </div>
            {part(move || match kind.get() {
                Kind::Reference => field("Mention", |sp| sp.mention.clone(), |sp, v| sp.mention = v,
                    "Text that becomes the reference (default: its key)".into()).into_any(),
                k => view! {
                    {project_choice(&others, spec)}
                    {field("Query", |sp| sp.query.clone(), |sp, v| sp.query = v, example)}
                    {part(move || preview.get().map(|p| match p {
                        Ok(keys) => {
                            let limit = spec.with(|sp| sp.limit.trim().parse::<usize>().ok());
                            view! { <p class="muted small preview" aria-live="polite">{found(&keys, limit)}</p> }.into_any()
                        }
                        Err(e) => view! { <p class="error-text small preview">{crate::shell::said(&e)}</p> }.into_any(),
                    }))}
                    {part(move || (!spec.with(|sp| sp.query.trim().is_empty())).then(|| view! {
                        <div class="form-actions">
                            <label class="check"><input type="checkbox" prop:checked=move || spec.with(|sp| sp.by_key)
                                on:change=move |ev| { let c = event_target_checked(&ev); spec.update(|sp| sp.by_key = c); }/>"order by key"</label>
                            {field("Limit", |sp| sp.limit.clone(), |sp, v| sp.limit = v, "all".into())}
                        </div>
                    }))}
                    {(k == Kind::Table).then(|| field("Columns", |sp| sp.columns.clone(), |sp, v| sp.columns = v, "key, title, status".into()))}
                    {(!headings.is_empty()).then(|| { let hs = headings.clone(); let hs2 = hs.clone(); view! {
                        <label class="field"><span>"Place"</span>
                            <select title="Where a new list or table goes (tyr ref FILE --after HEADING)"
                                on:change=move |ev| {
                                    let (after, line) = event_target_value(&ev).parse::<usize>().ok().and_then(|n| hs2.get(n).cloned()).unwrap_or_default();
                                    spec.update(|sp| { sp.after = after; sp.line = line; });
                                }>
                                <option value="" selected=move || spec.with(|sp| sp.after.is_empty())>"At the end of the document"</option>
                                {hs.into_iter().enumerate().map(|(n, (h, line))| {
                                    let label = match line { Some(l) => format!("At the end of “{h}” (line {l})"), None => format!("At the end of “{h}”") };
                                    view! {
                                    <option value=n.to_string() selected=move || spec.with(|sp| sp.after == h && sp.line == line)>{label}</option>
                                } }).collect_view()}
                            </select>
                        </label>
                    } })}
                }.into_any(),
            })}
            <label class="check"><input type="checkbox" prop:checked=move || spec.with(|sp| sp.key_title)
                on:change=move |ev| { let c = event_target_checked(&ev); spec.update(|sp| sp.key_title = c); }/>"show the title too"</label>
            {if inserting {
                let f = from.clone();
                view! {
                    <pre class="cmd small source" aria-label="Markdown it inserts"><code>{part(move || match source.get() { Ok(src) => src, Err(e) => e })}</code></pre>
                    <p class="muted small written-when">{part(move || written_when_saved(kind.get(), &f))}</p>
                }.into_any()
            } else {
                part(move || match args.get() {
                    Ok(a) => crate::effects::command_view(Some(ref_command(&a)), true),
                    Err(e) => view! { <p class="cmd small"><code>{e}</code></p> }.into_any(),
                })
            }}
            <div class="form-actions">
                <button type="submit" class="primary" data-save aria-keyshortcuts="Control+Enter" title=format!("{action} it (Ctrl+Enter)")
                    prop:disabled=move || busy.get() || if inserting { source.with(Result::is_err) || unsure() } else { args.with(Result::is_err) }
                    aria-busy=move || busy.get().to_string()>{part(move || busy.get().then(crate::icons::spinner))}{action}</button>
                <button type="button" data-leave on:click=move |_| out()>"Cancel"</button>
                {leave.note("")}
            </div>
        </form>
    }
    .into_any()
}

/// A part of a document's text, where it stands: what an edit of it starts from.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Prose {
    pub line: u64,
    pub hash: Option<String>,
    pub text: String,
}

/// Which draft of a document's text: its name and its place.
pub type ProseDraft = (String, String);

/// An edit of a document's text, begun now or before.
#[derive(Clone, Debug, PartialEq)]
pub struct ProseEdit {
    /// The name of its draft ([`Of::Prose`]).
    name: String,
    base: Prose,
    pub typed: String,
    /// One from before.
    restored: bool,
    /// The part as it is now, where that is not what it started from.
    now: Option<Prose>,
}

impl ProseEdit {
    /// Of `part`, going on with `draft`, its name and place, where it has one.
    pub fn open(part: Prose, draft: Option<ProseDraft>) -> ProseEdit {
        let before = draft.and_then(|(name, place)| {
            let d = drafts::take(&place)?;
            Some((name, serde_json::from_str::<Prose>(&d.base).ok()?, d.text))
        });
        match before {
            Some((name, base, typed)) => {
                let same = base.text == part.text;
                ProseEdit {
                    name,
                    typed,
                    restored: true,
                    now: (!same).then(|| part.clone()),
                    base: if same { part } else { base },
                }
            }
            None => ProseEdit {
                name: drafts::name(),
                typed: part.text.clone(),
                base: part,
                restored: false,
                now: None,
            },
        }
    }
}

/// Whether `now` is `was`, changed: under the same first heading, or with half its words.
/// Another text is never offered to be written over.
fn alike(was: &str, now: &str) -> bool {
    let heading =
        |t: &str| (t.lines().find(|l| l.starts_with('#'))).map(|l| l.trim_end().to_string());
    let words = |t: &str| -> std::collections::BTreeSet<String> {
        (t.split(|c: char| !c.is_alphanumeric()))
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let (a, b) = (words(was), words(now));
    let shared = a.intersection(&b).count();
    heading(was).is_some_and(|h| heading(now) == Some(h)) || shared > 0 && shared * 2 >= a.len()
}

/// The drafts of a document's text, `(which, what it started from, what was typed)`, at the
/// lines of its `parts` they belong to now: the part with the text it started from, the
/// nearest of equal ones; else that text as changed meanwhile ([`alike`]). `None`: it is
/// gone. One that is the document's text already, saved from another window, is left out.
pub fn prose_drafts<T>(parts: &[Prose], drafts: Vec<(T, Prose, String)>) -> Vec<(T, Option<u64>)> {
    let mut out = Vec::new();
    for (name, base, typed) in drafts {
        let nearest = |is: &dyn Fn(&str) -> bool| {
            (parts.iter().filter(|p| is(&p.text)))
                .map(|p| p.line)
                .min_by_key(|l| l.abs_diff(base.line))
        };
        let at = nearest(&|t| t == base.text);
        if at.is_none() && parts.iter().any(|p| p.text == typed) {
            continue;
        }
        out.push((name, at.or_else(|| nearest(&|t| alike(&base.text, t)))));
    }
    out
}

/// A prose part of a Markdown document, edited in place with `edit_doc`: the part's text
/// as read is `replace` (its `line` chooses among repeats), and its hash as read is
/// `expected`, so a change made to that text meanwhile is refused as a conflict instead
/// of overwritten. `draft` holds what is typed, so that it outlives a redraw.
///
/// As rich text (the item editor's, with its **Rich text | Markdown** choice) or as
/// written. `doc` gives prose without CR and `edit_doc` writes the file's line ends, so a
/// CRLF document needs no Markdown-only rule; blocks left alone keep their bytes (ADR
/// 0021). References, lists and tables inserted get their text after the save, as in
/// items.
pub fn prose_editor(
    file: String,
    edit: ProseEdit,
    draft: RwSignal<String>,
    close: Callback<()>,
) -> AnyView {
    let st = store();
    let ProseEdit {
        name,
        base,
        restored,
        now,
        ..
    } = edit;
    let of = StoredValue::new((st.project(), Of::Prose(name, file.clone())));
    // Saved, dropped, or as it was: closed, and no draft left.
    let done = move || {
        of.try_with_value(|(p, of)| drafts::drop(p, of));
        close.try_run(());
    };
    let busy = RwSignal::new(false);
    let leave = Leave::new();
    let rows = base.text.lines().count().clamp(2, 30) + 1;
    let file = StoredValue::new(file);
    let rich = RwSignal::new(crate::state::saved("tyr-editor").as_deref() != Some("plain"));
    // The text and hash the edit is based on; "Keep mine" moves them to theirs.
    let base = RwSignal::new(base);
    // What is typed is kept, unless it is as it was.
    let kept = move |t: &str| {
        base.with_untracked(|b| {
            of.with_value(|(p, of)| match b.text == t {
                true => drafts::drop(p, of),
                false => drafts::keep(p, of, &json!(b).to_string(), t),
            })
        });
    };
    // After a refused save, or changed since a draft from before: the text as it is now
    // (`None` when that part is gone).
    let theirs = RwSignal::new(now.map(Some));
    let save = move || {
        if busy.get_untracked() {
            return;
        }
        let now = draft.get_untracked();
        let Prose { text, hash, line } = base.get_untracked();
        if now == text {
            done();
            return;
        }
        // Decided now: the editor may be gone when the answer comes.
        let fix = crate::edit::needs_fix(&text, &now);
        let f = file.get_value();
        let (p, draft_of) = of.get_value();
        let sent = drafts::mine(&p, &draft_of);
        let (was, written) = (text.clone(), now.clone());
        busy.set(true);
        write_text(
            "edit_doc",
            json!({"file": f, "replace": text, "with": now,
                   "line": line, "expected": hash}),
            "Saved",
            fix,
            move |r| {
                busy.try_set(false);
                match r {
                    Ok(_) => {
                        // The editor may be gone (the user moved on): its draft goes too.
                        drafts::saved(&p, &draft_of, sent.as_ref());
                        // More was typed meanwhile: it goes on, from the text just written.
                        match draft.try_get_untracked() {
                            Some(t) if t != written => {
                                let (text, hash) = (written, None);
                                base.set(Prose { line, hash, text });
                                kept(&t);
                            }
                            _ => {
                                close.try_run(());
                            }
                        }
                    }
                    Err(e) if e.kind == "conflict" || e.kind == "not-found" => {
                        let p = st.project();
                        spawn_local(async move {
                            let Some(f) = file.try_get_value() else {
                                return;
                            };
                            let v = api::read(&p, "doc", json!({"file": f})).await;
                            theirs
                                .try_set(Some(v.ok().and_then(|v| nearest_prose(&v, line, &was))));
                        });
                    }
                    Err(_) => {}
                }
            },
        );
    };
    let wrap = NodeRef::<leptos::html::Div>::new();
    crate::wysiwyg::takes_keys(rich, wrap);
    let changed = Callback::new(move |md: String| {
        leave.stay();
        kept(&md);
        draft.set(md);
    });
    let saving = Callback::new(move |()| save());
    // Escape and Cancel.
    let out = move || {
        if crate::leave::builder_first(".prose-edit") {
            return;
        }
        if busy.get_untracked() {
            // Being written: kept, should it be refused.
            close.try_run(());
        } else if leave.now(draft.with_untracked(|t| base.with_untracked(|b| b.text != *t))) {
            done();
        }
    };
    view! {
        <div class="edit-form prose-edit" node_ref=wrap data-form=of.with_value(|(_, of)| of.key())
            on:keydown=move |ev| {
                // Popups of the rich editor stop their Escape: this one is the editor's.
                if ev.key() == "Escape" && !ev.is_composing() {
                    ev.prevent_default();
                    ev.stop_propagation();
                    out();
                } else {
                    crate::leave::saves(&ev);
                }
            }>
            {restored.then(|| view! { <p class="notice">"Your unsaved text from before is back."</p> })}
            {part(move || theirs.get().map(|t| match t {
                Some(now) => {
                    let text = now.text.clone();
                    view! {
                        <div class="banner" role="alert">
                            <strong>"This text was changed meanwhile."</strong>
                            " Theirs is below; yours stays in the editor."
                            <pre class="theirs">{text}</pre>
                            <div class="form-actions">
                                <button class="primary" on:click=move |_| { base.set(now.clone()); theirs.set(None); draft.with_untracked(|t| kept(t)); save(); }>"Keep mine"</button>
                                <button on:click=move |_| done()>"Use theirs"</button>
                            </div>
                        </div>
                    }.into_any()
                }
                None => view! {
                    <div class="banner err" role="alert">
                        <strong>"This text is gone: it was changed or removed meanwhile."</strong>
                        " Copy yours from the editor before you close it."
                    </div>
                }.into_any(),
            }))}
            // Prose never holds a CR: `doc` gives it without, `edit_doc` writes the file's.
            {crate::wysiwyg::text_box(rich, draft, "Text between items".into(), changed, saving, file.try_get_value().map(|f| (f.clone(), f)), crate::wysiwyg::Headings::Levels, (Signal::stored(false), rows))}
            <div class="form-actions">
                <button class="primary" data-save prop:disabled=move || busy.get() aria-busy=move || busy.get().to_string() on:click=move |_| save()>{part(move || busy.get().then(crate::icons::spinner))}"Save (Ctrl+Enter)"</button>
                <button on:click=move |_| out()>"Cancel"</button>
                {leave.note("tyr doc FILE --replace: changes this text where it stands")}
            </div>
        </div>
    }
    .into_any()
}

/// The prose part of a `doc` answer that `was` is now, the nearest to `line`.
pub fn nearest_prose(v: &Value, line: u64, was: &str) -> Option<Prose> {
    v["parts"]
        .as_array()?
        .iter()
        .filter(|p| !p["listed"].as_bool().unwrap_or(false))
        .filter_map(|p| {
            Some(Prose {
                text: p["text"].as_str()?.to_string(),
                hash: p["hash"].as_str().map(str::to_string),
                line: p["line"].as_u64()?,
            })
        })
        .filter(|p| alike(was, &p.text))
        .min_by_key(|p| p.line.abs_diff(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="6778524a-accd-463c-b380-a0983332c058" type="unittest">
    /// What is typed in the form of a reference, a list or a table is asked about before it
    /// goes, its limit too; the items only picked are not.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_builder_with_something_typed_asks() {
        let new = || Spec {
            columns: COLUMNS.into(),
            ..Spec::default()
        };
        let picked = Spec {
            to: vec!["SW-1".into()],
            ..new()
        };
        assert!(!typed_in(&new()) && !typed_in(&picked));
        let typed: [fn(&mut Spec); 4] = [
            |s| s.query = "x".into(),
            |s| s.mention = "x".into(),
            |s| s.limit = "5".into(),
            |s| s.columns = "key".into(),
        ];
        for set in typed {
            let mut s = new();
            set(&mut s);
            assert!(typed_in(&s));
        }
    }

    /// <tyr-item id="663af2c6-72dd-45d2-9118-77d06e4bfa0f" type="unittest">
    /// In a document, a list or table placed at the end of a heading's section is written
    /// with `after`, and the command shows `--after`, with the line of one of two equal
    /// headings; a reference takes no place.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn builder_places_after_a_heading() {
        let mut sp = Spec {
            query: "asil == \"D\"".into(),
            columns: "key, title".into(),
            after: "Safety levels".into(),
            ..Spec::default()
        };
        let a = ref_args(Kind::Table, "doc.md", None, &sp).unwrap();
        assert_eq!(a["after"], "Safety levels");
        assert_eq!(
            ref_command(&a),
            "tyr ref doc.md --columns key,title -q 'asil == \"D\"' --after 'Safety levels'"
        );
        // Of two equal headings, the one of the line it is on.
        let all = [("A", 1), ("Tests", 4), ("B", 9), ("Tests", 12)];
        let hs = chapters(all.into_iter());
        assert_eq!(hs[0], ("A".to_string(), None));
        (sp.after, sp.line) = hs[3].clone();
        let a = ref_args(Kind::Table, "doc.md", None, &sp).unwrap();
        assert_eq!((&a["after"], &a["line"]), (&json!("Tests"), &json!(12)));
        assert!(
            ref_command(&a)
                .or_why()
                .ends_with(" --after Tests --line 12")
        );
        sp.to = vec!["SW-1".into()];
        let r = ref_args(Kind::Reference, "doc.md", None, &sp).unwrap();
        assert!(r.get("after").is_none() && r.get("line").is_none());
    }

    /// <tyr-item id="cdead0c9-630b-49e2-ac97-9637b351c46d" type="unittest">
    /// The builder's choices become the `ref` arguments and the `tyr ref` command they
    /// stand for; what is missing is said instead; the query's preview says what a limit
    /// keeps, and its example names the model's first item type; a refused prose edit offers
    /// the prose nearest to where it was.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn builders_write_one_ref_call() {
        let sp = |to: &[&str], q: &str| Spec {
            to: to.iter().map(|s| s.to_string()).collect(),
            query: q.into(),
            columns: "key, title status".into(),
            ..Spec::default()
        };
        // A reference: one item, and the mention when given.
        assert_eq!(
            ref_args(Kind::Reference, "SW-1", Some("h"), &sp(&[], "")),
            Err("Choose the item to refer to")
        );
        let mut r = sp(&["SW-2"], "");
        r.mention = " SW 2 ".into();
        let a = ref_args(Kind::Reference, "SW-1", Some("h"), &r).unwrap();
        assert_eq!(
            a,
            json!({"from": "SW-1", "to": ["SW-2"], "mention": "SW 2", "expected": "h"})
        );
        assert_eq!(ref_command(&a), "tyr ref SW-1 SW-2 --mention 'SW 2'");
        // A list kept by a query, ordered by key, with a limit.
        let mut l = sp(&[], "type == \"sw_req\"");
        l.by_key = true;
        l.limit = "5".into();
        let a = ref_args(Kind::List, "doc.md", None, &l).unwrap();
        assert_eq!(
            ref_command(&a),
            "tyr ref doc.md --list -q 'type == \"sw_req\"' --sort key --limit 5"
        );
        // No form for Windows holds a double quote: single ones mean the same in a query.
        assert_eq!(
            tyr_core::shell::as_on_windows(|| ref_command(&a)),
            "tyr ref doc.md --list -q \"type == 'sw_req'\" --sort key --limit 5"
        );
        l.limit = "five".into();
        assert!(ref_args(Kind::List, "doc.md", None, &l).is_err());
        // The query's example names the model's first item type.
        let m = json!({"items": [{"name": "stk-req"}, {"name": "sw-req"}]});
        assert_eq!(
            query_example(&m),
            "CEL, as tyr list -q: type == \"stk-req\""
        );
        assert_eq!(
            ref_args(Kind::List, "doc.md", None, &sp(&[], " ")),
            Err("Choose items, or give a query")
        );
        // A table with its columns; the query's options stay out without a query.
        let mut t = sp(&["A", "B"], "");
        t.by_key = true;
        t.key_title = true;
        let a = ref_args(Kind::Table, "SW-1", None, &t).unwrap();
        assert_eq!(a["columns"], json!(["key", "title", "status"]));
        assert_eq!(a.get("sort"), None);
        assert_eq!(
            ref_command(&a),
            "tyr ref SW-1 A B --columns key,title,status --show key-title"
        );
        // The query's preview says what a limit keeps.
        let keys: Vec<String> = (1..=10).map(|n| format!("SW-{n}")).collect();
        assert_eq!(
            found(&keys, Some(3)),
            "Finds 10 items: SW-1, SW-2, SW-3, SW-4, SW-5, SW-6, SW-7, SW-8, …; the limit keeps 3"
        );
        assert_eq!(found(&keys[..1], Some(3)), "Finds 1 item: SW-1");
        assert_eq!(found(&[], None), "Finds 0 items");
        // After a refused prose edit: the prose nearest to where it was.
        let doc = json!({"parts": [
            {"line": 1, "text": "# T", "hash": "a"},
            {"line": 4, "item": {"item": "SW-1"}},
            {"line": 9, "text": "## R", "hash": "b"},
            {"line": 11, "text": "listed", "listed": true},
        ]});
        assert_eq!(
            nearest_prose(&doc, 8, "## R"),
            Some(Prose {
                text: "## R".into(),
                hash: Some("b".into()),
                line: 9
            })
        );
        assert_eq!(nearest_prose(&json!({}), 8, "## R"), None);
    }

    /// <tyr-item id="c2403bb5-a62c-4d60-aca7-e77394eab401" type="unittest">
    /// A draft of a document's text comes back at the text it started from, wherever that
    /// stands now, the nearest of equal ones; at that text as changed meanwhile, which is
    /// then said; never at another text, which **Keep mine** would replace: its text gone,
    /// it has no place. Two windows' drafts of one text stand at it both, and one saved
    /// from another window is no draft any more.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn drafts_of_prose_find_their_text() {
        let p = |line, text: &str| Prose {
            line,
            hash: Some(format!("h{line}")),
            text: text.into(),
        };
        let d = |n: &str, line, base: &str, typed: &str| {
            (n.to_string(), p(line, base), typed.to_string())
        };
        let at = |parts: &[Prose], drafts| prose_drafts::<String>(parts, drafts);
        let parts = [p(3, "Alpha."), p(20, "Beta."), p(30, "Alpha.")];
        // Moved down, and equal texts.
        assert_eq!(
            at(&parts, vec![d("1", 9, "Beta.", "Beta!")]),
            [("1".into(), Some(20))]
        );
        assert_eq!(
            at(&parts, vec![d("1", 28, "Alpha.", "A")]),
            [("1".into(), Some(30))]
        );
        // Its text gone; and two windows.
        assert_eq!(
            at(
                &parts,
                vec![
                    d("1", 19, "Old.", "New."),
                    d("2", 20, "Beta.", "B"),
                    d("3", 20, "Beta.", "C")
                ]
            ),
            [
                ("1".into(), None),
                ("2".into(), Some(20)),
                ("3".into(), Some(20))
            ]
        );
        // Changed meanwhile: by its heading, by its words.
        let now = [
            p(3, "# Water\n\nNew words."),
            p(9, "The fan runs at night."),
        ];
        assert_eq!(
            at(
                &now,
                vec![
                    d("1", 9, "# Water\n\nOld.", "x"),
                    d("2", 3, "The fan runs by day.", "y")
                ]
            ),
            [("1".into(), Some(3)), ("2".into(), Some(9))]
        );
        assert!(!alike("# Vents\n\nBeta prose.", "# Water\n\nAlpha prose."));
        assert!(!alike("", "Alpha."));
        // Saved in another window; and no text left.
        assert!(at(&parts, vec![d("1", 20, "Old.", "Beta.")]).is_empty());
        assert_eq!(
            at(&[], vec![d("1", 20, "Old.", "New.")]),
            [("1".into(), None)]
        );
    }

    /// <tyr-item id="f363a209-80dd-4547-a487-48aa9bf88b06" type="unittest">
    /// The project chosen under "Items of" is the one that the call, its command, the Markdown
    /// inserted and the preview ask, and without one none of them names a project; without a
    /// query it is left out. What the preview found for another project is taken away at once.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_query_asks_the_project_chosen() {
        let model = json!({"externals": [{"id": "demo/lamp"}, {"id": "demo/oil"}]});
        assert_eq!(external_ids(&model), ["demo/lamp", "demo/oil"]);
        assert!(external_ids(&json!({})).is_empty());
        let mut s = Spec {
            query: "type == \"req\"".into(),
            columns: "key".into(),
            ..Spec::default()
        };
        for project in ["", "demo/oil"] {
            s.project = project.into();
            let own = project.is_empty();
            for kind in [Kind::List, Kind::Table] {
                let a = ref_args(kind, "N-1", None, &s).unwrap();
                assert_eq!(a["query_project"].as_str().unwrap_or_default(), project);
                let said = ref_command(&a)
                    .or_why()
                    .contains(" --query-project demo/oil");
                assert_eq!(said, !own);
                let src = block_source(kind, &s, &|_| None, &|_| None).unwrap();
                assert_eq!(src.contains(" project=\"demo/oil\""), !own, "{src}");
                assert_eq!(src.contains("project="), !own, "{src}");
            }
            let p = preview_args("q", project);
            assert_eq!(p["project"].as_str().unwrap_or_default(), project);
        }
        s.query.clear();
        s.to.push("SW-1".into());
        let a = ref_args(Kind::Table, "N-1", None, &s).unwrap();
        assert_eq!(a.get("query_project"), None);
        let form = include_str!("build.rs");
        let form = &form[form.find("fn refer_form_built(").unwrap()..];
        assert!(form.contains("previewed.with_value(|was| *was != project)"));
        assert!(form.contains("preview_args(&q, &p)"));
        assert!(form.contains("None => query.with(Option::is_some)"));
        assert!(form.contains(".filter(|p| others.contains(p))"));
    }

    /// <tyr-item id="147623b2-3f66-48e3-8b6e-3e026938df34" type="unittest">
    /// A new table takes a column that a project it asks has, by the item or the query chosen, of
    /// two whose models contradict each other: the other project's own field over its items,
    /// not over the project shown's alone, and the other way round; over both, either. One that
    /// none of them has is refused and names them. Before the other model is read, or where it
    /// can't be, none is refused, also where the project shown lacks it.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_table_takes_the_columns_of_the_projects_it_asks() {
        use tyr_core::api::{Access, Workspace, ops};
        let top = std::env::temp_dir().join(format!("tyr-web-columns-{}", std::process::id()));
        crate::contradicting::contradicting(&top);
        let model = |dir: &str| {
            let model = top.join(dir).join("tyr-model.yaml");
            let text = std::fs::read_to_string(&model).unwrap();
            // A field that only this project has.
            let own = format!(
                "  - name: only\n    fields:\n      - {{name: {dir}_own, type: string}}\nlayouts:"
            );
            std::fs::write(&model, text.replacen("layouts:", &own, 1)).unwrap();
            let mut ws = Workspace::open(&top.join(dir), Access::ReadOnly).unwrap();
            let m = ops::find("model").unwrap().run(&mut ws, json!({}));
            m.unwrap().to_json()
        };
        let (vehicle, platform) = (model("vehicle"), model("platform"));
        std::fs::remove_dir_all(&top).ok();
        let ids = |k: &str| match k {
            "theirs" => Some((Some("t/other".to_string()), "1111aaaa".to_string())),
            _ => Some((None, "2222bbbb".to_string())),
        };
        for (here, there, own, other) in [
            (&vehicle, &platform, "vehicle_own", "platform_own"),
            (&platform, &vehicle, "platform_own", "vehicle_own"),
        ] {
            let read = |p: Option<&str>| field_names(if p.is_some() { there } else { here });
            let unread =
                |p: Option<&str>| field_names(if p.is_some() { &Value::Null } else { here });
            let table = |to: &[&str], q: &str, project: &str, c: &str, of: &Fields| {
                let s = Spec {
                    to: to.iter().map(|t| t.to_string()).collect(),
                    query: q.into(),
                    project: project.into(),
                    columns: format!("key, grade, {c}"),
                    ..Spec::default()
                };
                block_source(Kind::Table, &s, of, &ids)
            };
            for (to, q, project) in [
                (&["theirs"][..], "", ""),
                (&[], "true", "t/other"),
                (&["theirs"], "true", "t/other"),
            ] {
                assert!(table(to, q, project, other, &read).is_ok());
                let e = table(to, q, project, own, &read).unwrap_err();
                let says = format!("column '{own}', which is no field of t/other nor one of");
                assert!(e.contains(&says), "{e}");
                for c in [own, other, "misspelt"] {
                    assert!(table(to, q, project, c, &unread).is_ok());
                }
            }
            // A project chosen for a query that is not given asks nothing.
            for (q, project) in [("true", ""), ("", "t/other")] {
                assert!(table(&["ours"], q, project, own, &read).is_ok());
                assert!(table(&["ours"], q, project, own, &unread).is_ok());
                let e = table(&["ours"], q, project, other, &read).unwrap_err();
                assert!(e.contains("which is no field of this project nor"), "{e}");
            }
            for c in [own, other] {
                assert!(table(&["theirs"], "true", "", c, &read).is_ok());
            }
            let e = table(&["theirs", "ours"], "", "", "misspelt", &read).unwrap_err();
            assert!(e.contains("no field of t/other or this project nor"), "{e}");
        }
        let form = include_str!("build.rs");
        let form = &form[form.find("fn refer_form_built(").unwrap()..];
        assert!(form.contains("|p: Option<&str>| s.with_model(p, field_names)"));
    }

    /// <tyr-item id="21006716-af67-4fe5-a892-0655b35a709b" type="unittest">
    /// Opened from the text editor, the builder writes the list's or table's tags as
    /// tyr-core's `new_block` writes a new one for `ref`: items by their ids, the query
    /// with its order and limit, a table's columns; an unknown item, a wrong column and a
    /// missing choice are said instead, and the form says `check --fix` fills them on save.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn insert_mode_writes_the_block() {
        use tyr_core::refs::{Show, new_block, query_tag, ref_tag};
        let model = json!({"items": [{"name": "req", "fields": [{"name": "asil"}]}]});
        let model = |_: Option<&str>| field_names(&model);
        let ids = |k: &str| match k {
            "SW-1" => Some((None, "1111aaaa".to_string())),
            "SW-2" => Some((None, "2222bbbb".to_string())),
            "demo/pump:PRD-1" => Some((Some("demo/pump".to_string()), "3333cccc".to_string())),
            _ => None,
        };
        let spec = |to: &[&str], q: &str| Spec {
            to: to.iter().map(|s| s.to_string()).collect(),
            query: q.into(),
            columns: "key, title asil".into(),
            ..Spec::default()
        };
        // A list by keys: references by id.
        let got = block_source(Kind::List, &spec(&["SW-1", "SW-2"], ""), &model, &ids).unwrap();
        let want = new_block(
            &[
                ref_tag("1111aaaa", None, Show::Key),
                ref_tag("2222bbbb", None, Show::Key),
            ],
            None,
            "",
            "\n",
        );
        assert_eq!(got, want.text);
        assert!(
            got.starts_with("<tyr-list>\n\n- <tyr-ref target=\"1111aaaa\"/>"),
            "{got}"
        );
        // An item of another project names it.
        let got = block_source(Kind::List, &spec(&["demo/pump:PRD-1"], ""), &model, &ids);
        assert!((got.unwrap()).contains("<tyr-ref target=\"3333cccc\" project=\"demo/pump\"/>"));
        // A list by a query, ordered by key, with a limit, the titles shown.
        let mut q = spec(&[], "type == \"req\"");
        q.by_key = true;
        q.limit = "3".into();
        q.key_title = true;
        let got = block_source(Kind::List, &q, &model, &ids).unwrap();
        let tag = query_tag(
            "type == \"req\"",
            Some("key"),
            Some(3),
            Some(Show::KeyTitle),
        );
        assert_eq!(got, new_block(&[tag], None, "", "\n").text);
        // A table with its columns, joined as `ref` joins them.
        let got = block_source(Kind::Table, &spec(&["SW-1"], ""), &model, &ids).unwrap();
        assert_eq!(
            got,
            "<tyr-table columns=\"key, title, asil\">\n<tyr-ref target=\"1111aaaa\"/>\n</tyr-table>"
        );
        // Refused with what is wrong.
        let mut bad = spec(&["SW-1"], "");
        bad.columns = "key, size".into();
        let e = block_source(Kind::Table, &bad, &model, &ids).unwrap_err();
        assert!(e.contains("column 'size'"), "{e}");
        assert_eq!(
            block_source(Kind::List, &spec(&["SW-9"], ""), &model, &ids),
            Err("No item SW-9".into())
        );
        assert_eq!(
            block_source(Kind::List, &spec(&[], ""), &model, &ids),
            Err("Choose items, or give a query".into())
        );
        assert_eq!(
            written_when_saved(Kind::Table, "reqs/sw.md"),
            "rows filled when you save (tyr check --fix reqs/sw.md; none with write_results: false)"
        );
        assert_eq!(
            written_when_saved(Kind::List, "a.md"),
            "items filled when you save (tyr check --fix a.md; none with write_results: false)"
        );
        let on_windows =
            |file| tyr_core::shell::as_on_windows(|| written_when_saved(Kind::List, file));
        // For either system in quotes: a `&` would start another command.
        assert_eq!(
            written_when_saved(Kind::List, "R&D.md"),
            on_windows("R&D.md")
        );
        assert_eq!(
            on_windows("R&D.md"),
            "items filled when you save (tyr check --fix \"R&D.md\"; none with write_results: false)"
        );
        assert_eq!(
            on_windows("“a|b”.md"),
            "items filled when you save (none with write_results: false)"
        );
        // The form: Insert instead of Write, no Reference tab, the source shown.
        let src = include_str!("build.rs");
        let form = &src[src.find("fn refer_form_built(").unwrap()..];
        for part in [
            r#"let action = if inserting { "Insert" } else { "Write" };"#,
            r#"{(!inserting).then(|| tab(Kind::Reference"#,
            r#"aria-label="Markdown it inserts""#,
            "ins.run(src);",
        ] {
            assert!(form.contains(part), "{part}");
        }
    }
}
