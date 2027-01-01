//! The diff panel: a change's hunks in one column or two, with the changed words marked.

use super::*;

use tyr_core::api::diff::{FieldDiff, Moved, TextDiff};
use tyr_core::api::history;

use crate::edit::{FieldSpec, type_fields_in};
use crate::state::Route;

use crate::md::Leaf;

/// The rows of a hunk side by side, by its lines' `op`: an unchanged line on both sides,
/// a run of removed lines beside the run of added lines that follows it, row by row, the
/// longer one's rest beside nothing. Each row: the line on the old side, on the new.
pub fn pair_rows(ops: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::new();
    let mut k = 0;
    while k < ops.len() {
        match ops[k] {
            "delete" | "insert" => {
                let start = k;
                while k < ops.len() && ops[k] == "delete" {
                    k += 1;
                }
                let dels: Vec<usize> = (start..k).collect();
                let mid = k;
                while k < ops.len() && ops[k] == "insert" {
                    k += 1;
                }
                let ins: Vec<usize> = (mid..k).collect();
                for r in 0..dels.len().max(ins.len()) {
                    rows.push((dels.get(r).copied(), ins.get(r).copied()));
                }
            }
            _ => {
                rows.push((Some(k), Some(k)));
                k += 1;
            }
        }
    }
    rows
}

/// A line of a diff's text as runs of words, each with whether it changed: the line's
/// segments when it changed and has any, else its text as one unchanged run.
pub(super) fn line_segments(l: &Value) -> Vec<(String, bool)> {
    let op = l["op"].as_str().unwrap_or("equal");
    match l["segments"].as_array() {
        Some(segs) if op != "equal" && !segs.is_empty() => segs
            .iter()
            .map(|sg| {
                (
                    sg["text"].as_str().unwrap_or("").to_string(),
                    sg["changed"].as_bool().unwrap_or(false),
                )
            })
            .collect(),
        _ => vec![(l["text"].as_str().unwrap_or("").to_string(), false)],
    }
}

/// A line of a diff's text: its words, the changed ones marked, in one span beside the
/// sign, so that the marks stay inline and wrap with the text.
fn diff_line(l: &Value) -> AnyView {
    let runs = line_segments(l)
        .into_iter()
        .map(|(t, changed)| {
            if changed {
                view! { <mark>{t}</mark> }.into_any()
            } else {
                view! { <span>{t}</span> }.into_any()
            }
        })
        .collect_view();
    view! { <span class="dt">{runs}</span> }.into_any()
}

/// A hunk of a diff's text: inline, a line under the other, or old beside new.
fn diff_hunk(h: &Value, side: bool) -> AnyView {
    let lines = h["lines"].as_array().cloned().unwrap_or_default();
    let sign = |op: &str| match op {
        "insert" => "+",
        "delete" => "−",
        _ => " ",
    };
    if !side {
        return view! {
            <div class="hunk">{lines.into_iter().map(|l| {
                let op = l["op"].as_str().unwrap_or("equal").to_string();
                view! { <div class=format!("dl {op}")><span class="sign">{sign(&op)}</span>{diff_line(&l)}</div> }
            }).collect_view()}</div>
        }
        .into_any();
    }
    let ops: Vec<&str> = lines
        .iter()
        .map(|l| l["op"].as_str().unwrap_or("equal"))
        .collect();
    let cell = |k: Option<usize>, old: bool| {
        match k {
        Some(k) => {
            let op = ops[k];
            // An unchanged line on both sides; a changed one on its own side.
            let shown = if op == "equal" { "equal" } else { op };
            view! { <div class=format!("dl {shown}")><span class="sign">{sign(op)}</span>{diff_line(&lines[k])}</div> }.into_any()
        }
        None => view! { <div class="dl none" aria-hidden="true" title=if old { "added" } else { "removed" }></div> }.into_any(),
    }
    };
    view! {
        <div class="hunk side">{pair_rows(&ops).into_iter().map(|(a, b)| view! { {cell(a, true)}{cell(b, false)} }).collect_view()}</div>
    }
    .into_any()
}

/// What `new` changed in `old`: the changed lines, the words in them marked, with three lines
/// around each.
pub(crate) fn hunks_view(old: &str, new: &str) -> AnyView {
    let hunks = tyr_core::diff::hunks(old, new, &Default::default());
    if hunks.is_empty() {
        let same = match old == new {
            true => "Nothing.",
            false => "Only how its lines end.",
        };
        return view! { <p class="muted">{same}</p> }.into_any();
    }
    (hunks.iter())
        .map(|h| diff_hunk(&serde_json::to_value(h).unwrap_or_default(), false))
        .collect_view()
        .into_any()
}

/// Whether diffs are shown side by side now: as chosen, else when the diff is wide; never
/// in a narrow window.
pub fn diff_side_now() -> bool {
    let s = store();
    !narrow_window()
        && s.diff_side
            .get_untracked()
            .unwrap_or(s.diff_wide.get_untracked())
}

/// The window is narrower than the layout that stacks the panes.
fn narrow_window() -> bool {
    web_sys::window()
        .and_then(|w| w.inner_width().ok())
        .and_then(|w| w.as_f64())
        .is_some_and(|w| w < f64::from(crate::panes::STACKED))
}

/// Show diffs side by side or inline, and keep the choice.
pub fn set_diff_side(side: bool) {
    let s = store();
    s.diff_side.set(Some(side));
    crate::state::save(
        crate::state::DIFF_SIDE_KEY,
        if side { "side" } else { "inline" },
    );
}

/// Show a diff's text as rich text or as Markdown, and keep the choice.
pub fn set_diff_rich(rich: bool) {
    store().diff_rich.set(rich);
    crate::state::save(
        crate::state::DIFF_TEXT_KEY,
        if rich { "rich" } else { "markdown" },
    );
}

/// Unchanged lines around a change of the text that the Markdown view shows, as `tyr diff`.
const CONTEXT: usize = 3;

/// Arguments for `diff` that give each item's whole text: a rich diff compares blocks
/// that 3 lines of context would cut.
pub fn whole_texts(args: &Value) -> Value {
    let mut a = args.clone();
    if let Some(o) = a.as_object_mut() {
        o.insert("context".into(), json!(1_000_000));
    }
    a
}

/// A diff read with [`whole_texts`] made as `tyr diff` gives it: each item's text's
/// hunks with 3 lines of context, computed as the server does, and its whole texts kept
/// in `old` and `new` for the rich text.
pub fn with_texts(mut v: Value) -> Value {
    for d in v["items"].as_array_mut().into_iter().flatten() {
        let Some(lines) = d["text"]["hunks"].as_array().map(|h| {
            h.iter()
                .flat_map(|h| h["lines"].as_array().cloned().unwrap_or_default())
                .collect::<Vec<Value>>()
        }) else {
            continue;
        };
        let side = |keep: &str| {
            (lines.iter())
                .filter(|l| l["op"] == "equal" || l["op"] == keep)
                .map(|l| l["text"].as_str().unwrap_or(""))
                .collect::<Vec<&str>>()
                .join("\n")
        };
        let (old, new) = (side("delete"), side("insert"));
        let opts = tyr_core::diff::Options {
            context: CONTEXT,
            ignore_whitespace: false,
        };
        let hunks = tyr_core::diff::hunks(&old, &new, &opts);
        d["text"]["hunks"] = serde_json::to_value(hunks).unwrap_or_default();
        d["text"]["old"] = old.into();
        d["text"]["new"] = new.into();
    }
    v
}

/// Two versions of a text as rich text: their blocks compared ([`crate::rdiff`]), as HTML in
/// one piece, and whether what they read changed, not only their Markdown.
pub fn rich_html(old: &[Leaf], new: &[Leaf], context: usize, side: bool) -> (String, bool) {
    let hunks = crate::rdiff::compare(old, new, context);
    let html = (hunks.iter())
        .map(|h| crate::rdiff::hunk_html(h, side))
        .collect();
    (html, crate::rdiff::reads_otherwise(&hunks))
}

/// A text, or a long field's Markdown, as rich text; a note with a way to the Markdown when
/// only the Markdown changed.
fn rich_text(old: &str, new: &str, what: Read, context: usize, side: bool) -> AnyView {
    let (old, new, what) = (old.to_string(), new.to_string(), Reads::of(what));
    // Compared again when the items its references name come or are called otherwise; the rest
    // of the diff is not drawn again for that.
    let read = crate::effects::memo(move || {
        let leaves = |t: &str| crate::shell::markdown_leaves(t, what.read());
        rich_html(&leaves(&old), &leaves(&new), context, side)
    });
    let otherwise = crate::effects::memo(move || read.with(|r| r.1));
    view! {
        {part(move || (!otherwise.get()).then(|| view! {
            <p class="diff-note">"Only the Markdown changed, not what it shows."
                <button class="sm" on:click=move |_| set_diff_rich(false)>"Markdown"</button></p>
        }))}
        <div class="diff-text md rdiff" on:click=follow_refs inner_html=move || read.with(|r| r.0.clone())></div>
    }
        .into_any()
}

/// A [`Read`] kept for reading again.
#[derive(Clone)]
enum Reads {
    Item(String),
    Field(String, String),
    Other,
    Elsewhere,
}

impl Reads {
    fn of(what: Read) -> Reads {
        match what {
            Read::Item(id) => Reads::Item(id.into()),
            Read::Field(id, name) => Reads::Field(id.into(), name.into()),
            Read::Prose | Read::Other => Reads::Other,
            Read::Elsewhere => Reads::Elsewhere,
        }
    }

    fn read(&self) -> Read<'_> {
        match self {
            Reads::Item(id) => Read::Item(id),
            Reads::Field(id, name) => Read::Field(id, name),
            Reads::Other => Read::Other,
            Reads::Elsewhere => Read::Elsewhere,
        }
    }
}

/// The changed fields of a diff's item: the long values, each whole with its change as a
/// text's (the core's rule, [`FieldDiff::text`]), then the short ones, for the table.
pub fn long_and_short(d: &Value) -> (Vec<(FieldDiff, TextDiff)>, Vec<FieldDiff>) {
    let opts = tyr_core::diff::Options {
        context: usize::MAX,
        ignore_whitespace: false,
    };
    let (mut long, mut short) = (Vec::new(), Vec::new());
    for f in fields_of(d) {
        match f.text(&opts) {
            Some(t) => long.push((f, t)),
            None => short.push(f),
        }
    }
    (long, short)
}

/// How the changed field `name` of a diff's item reads where it holds Markdown, by the `fields`
/// that the model of its project, as it is now, gives its type: both versions, also the one from
/// when it did not. `None`: as written, as one of a model that is not known.
fn reads_as<'a>(d: &'a Value, name: &'a str, fields: &[FieldSpec]) -> Option<Read<'a>> {
    let markdown = (fields.iter()).any(|s| s.name == name && s.ty == "markdown");
    markdown.then(|| field_read(d, name))
}

/// The field `name` of a diff's item, whose references are looked up if it is an own one.
fn field_read<'a>(d: &'a Value, name: &'a str) -> Read<'a> {
    let own = (d["item"]["id"].as_str()).filter(|_| d["item"]["project"].is_null());
    Read::field(own, name)
}

/// A long field's change below its name: Markdown as the item's text is shown, another
/// value always as written.
fn long_field(d: &Value, f: &FieldDiff, t: &TextDiff, side: bool, rich: bool) -> AnyView {
    let ty = TypeOf::of_item(&d["item"]);
    let of = json!({"item": {"id": d["item"]["id"], "project": d["item"]["project"]}});
    let (of, name, t) = (StoredValue::new(of), f.name.clone(), t.clone());
    // Followed, and this value alone drawn again when the model says something else of the
    // field: another model read redraws nothing here.
    let markdown = {
        let name = name.clone();
        crate::effects::memo(move || {
            let fields = store().with_model(ty.project(), |m| type_fields_in(m, ty.name()));
            of.with_value(|d| reads_as(d, &name, &fields).is_some())
        })
    };
    let shown = part(move || {
        let markdown = markdown.get();
        if rich && markdown {
            return of
                .with_value(|d| rich_text(&t.old, &t.new, field_read(d, &name), usize::MAX, side));
        }
        let hunks = (t.hunks.iter())
            .map(|h| diff_hunk(&serde_json::to_value(h).unwrap_or_default(), side))
            .collect_view();
        view! { <div class=if markdown { "diff-text" } else { "diff-text value" }>{hunks}</div> }
            .into_any()
    });
    view! { <h4 class="diff-name">{f.name.clone()}</h4>{shown} }.into_any()
}

/// The short values that changed, a row each: old → new, or what a list lost and gained.
fn short_fields(fields: Vec<FieldDiff>) -> AnyView {
    let rows = (fields.into_iter())
        .map(|f| {
            let side = |v: Option<String>, list: Vec<String>| {
                v.or_else(|| (!list.is_empty()).then(|| list.join(", ")))
            };
            let (old, new) = (side(f.old, f.removed), side(f.new, f.added));
            view! { <tr><td class="muted">{f.name}</td><td><del>{old}</del></td><td>"→"</td><td><ins>{new}</ins></td></tr> }
        })
        .collect_view();
    view! { <table class="diff-fields">{rows}</table> }.into_any()
}

/// What a changed item (`diff`'s or `impact`'s, `d`) says of the text it was made from or
/// turned back into, in the core's words: all of it (`full`, as under a diff's item) or
/// only what happened, as a row says it.
pub(super) fn prose_words(d: &Value, full: bool) -> Option<String> {
    let p: tyr_core::api::from_text::Prose =
        serde_json::from_value(d.get("prose")?.clone()).ok()?;
    let added = d["change"] == "added";
    Some(match full {
        true => p.describe(added),
        false => tyr_core::api::from_text::Prose::row(added),
    })
}

/// Where the text of an added item of a diff (`d`) stood, in the core's words.
pub(super) fn stood_words(d: &Value) -> Option<String> {
    let from: tyr_core::api::diff::stood::StoodIn =
        serde_json::from_value(d.get("stood_in")?.clone()).ok()?;
    let own: tyr_core::api::ItemSummary = serde_json::from_value(d["item"].clone()).ok()?;
    Some(from.words(&own))
}

/// The fields that changed, as `diff` and `impact` give them.
fn fields_of(d: &Value) -> Vec<FieldDiff> {
    (d["fields"].as_array().into_iter().flatten())
        .filter_map(|f| serde_json::from_value(f.clone()).ok())
        .collect()
}

/// What a row on a document says of it. Read by name: a deserializer for each of its types
/// is 8 kB of wasm.
pub fn document_change(d: &Value) -> history::DocumentChange {
    history::DocumentChange {
        moved: d["moved"]["from"].as_str().map(|from| Moved {
            from: from.to_string(),
            to: String::new(),
        }),
        fields: fields_of(d),
        derived: d["derived"]["items"].as_u64().map(|n| history::Derived {
            fields: texts(&d["derived"]["fields"]),
            types: Vec::new(),
            items: n as usize,
        }),
    }
}

/// Of a document in a diff: which derived fields of how many items its change changes.
pub fn derived_words(d: &Value) -> Option<String> {
    document_change(d).derived.map(|d| d.words())
}

/// The strings of list `v`; none when it is absent.
fn texts(v: &Value) -> Vec<String> {
    (v.as_array().into_iter().flatten())
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

/// What `impact` or `diff` says of the files that changed outside of items.
pub(super) fn outside(v: &Value) -> Option<String> {
    let o = &v["outside"];
    let n = |name: &str| o[name].as_u64().unwrap_or(0) as usize;
    let of = history::Outside {
        count: n("count"),
        files: texts(&o["files"]),
        in_other_projects: n("in_other_projects"),
    };
    of.line()
}

/// What a diff says beside its items: the lines about the model, whether nothing changed
/// ("No changes to items.": the items were compared, and neither they nor the model
/// did), and its notes, what changed outside of items first.
pub fn diff_words(v: &Value) -> (Vec<String>, bool, Vec<String>) {
    let model = texts(&v["model"]);
    let none = model.is_empty() && v["items"].as_array().is_some_and(Vec::is_empty);
    let mut notes: Vec<String> = outside(v).into_iter().collect();
    notes.extend(texts(&v["notes"]));
    notes.extend(texts(&v["not_kept"]["lines"]));
    (model, none, notes)
}

/// Which project the `diff` with these arguments is asked of (`home`: the one shown), and
/// with what: a `project` in them names another (a commit of its repository, in the Log), and
/// `read` the hash its item was read at (Review), which `diff` does not take.
pub fn diff_asks(args: &Value, home: &str) -> (String, Value) {
    let mut a = args.clone();
    a.as_object_mut().and_then(|o| o.remove("read"));
    let project = (a.as_object_mut())
        .and_then(|o| o.remove("project"))
        .and_then(|p| p.as_str().map(str::to_string));
    (project.unwrap_or_else(|| home.to_string()), a)
}

/// `v`, a diff asked of `project`, as another project shows it: its items named with
/// their project.
pub fn from_project(mut v: Value, project: &str) -> Value {
    for d in v["items"].as_array_mut().into_iter().flatten() {
        if d["item"]["project"].is_null() {
            d["item"]["project"] = project.into();
        }
    }
    v
}

/// Whether a changed `item` is a document, whose own fields changed.
pub fn is_document(item: &Value) -> bool {
    item["type"] == tyr_core::model::DOC_TYPE
}

/// What names the document `item` in `diff`, and its row (the core's rule).
pub fn document_name(item: &Value) -> String {
    let text = |k: &str| item[k].as_str().unwrap_or("").to_string();
    history::document_name(&tyr_core::api::ItemSummary {
        id: text("id"),
        short_id: text("short_id"),
        file: text("file"),
        project: item["project"].as_str().map(str::to_string),
        key: None,
        item_type: String::new(),
        title: String::new(),
        line: 0,
        end_line: 0,
        obsolete: false,
    })
}

/// Where the chip of the document `item` goes: Document, in the project it is in (`here`: the
/// address now). `None` for one of a project not served here.
pub fn document_route(item: &Value, served: &[String], here: &Route) -> Option<Route> {
    let project = match link_place(&json!({"item": item}), served, &here.project) {
        Place::Here => here.project.clone(),
        Place::Served(p) => p,
        _ => return None,
    };
    Some(Route {
        // The focus stays, as for a row about no item.
        item: here.item.clone().filter(|_| project == here.project),
        project,
        persp: Persp::Document,
        file: item["file"].as_str().map(str::to_string),
        ..Default::default()
    })
}

/// The chip of a changed item: to it, also in another project served here; a document's
/// opens it in Document.
pub(super) fn changed_chip(item: &Value) -> AnyView {
    let s = store();
    let title = item["title"].as_str().unwrap_or("").to_string();
    let name = name_of(item);
    if is_document(item) {
        let name = impact::whole_name(item);
        return match document_route(item, &s.served_ids(), &s.route.get_untracked()) {
            Some(to) => crate::shell::route_chip(name, title, to),
            None => view! { <span class="chip" title=title>{name}</span> }.into_any(),
        };
    }
    match link_place(&json!({"item": item}), &s.served_ids(), &s.project()) {
        Place::Served(p) => {
            let to = crate::shell::other_route(&p, &name);
            crate::shell::route_chip(name, title, to)
        }
        _ => item_chip(name, title),
    }
}

/// A diff as `tyr diff` gives it: what changed in the model, then per item the change, the
/// text and each long field by words, inline or side by side, as rich text or as Markdown,
/// its short fields and its links, then its notes.
pub fn diff_view(v: &Value, side: bool, rich: bool) -> AnyView {
    let (model, none, notes) = diff_words(v);
    view! {
        {(!model.is_empty()).then(|| view! {
            <div class="diff-item">
                <div class="diff-head"><span class="change">"model"</span></div>
                <ul class="diff-links diff-model">{model.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
            </div>
        })}
        {none.then(|| view! { <p class="muted">"No changes to items."</p> })}
        {diff_items(v, side, rich)}
        {notes.into_iter().map(|n| view! { <p class="diff-note">{n}</p> }).collect_view()}
    }
    .into_any()
}

/// The changed items of a diff.
fn diff_items(v: &Value, side: bool, rich: bool) -> AnyView {
    (v["items"].as_array().cloned().unwrap_or_default())
        .into_iter()
        .map(|d| {
            let change = d["change"].as_str().unwrap_or("").to_string();
            let (long, short) = long_and_short(&d);
            let links = d["links"].as_array().cloned().unwrap_or_default();
            let hunks = d["text"]["hunks"].as_array().cloned().unwrap_or_default();
            let moved = d["moved"]["to"].as_str().map(|t| format!("moved from {} to {t}", d["moved"]["from"].as_str().unwrap_or("")));
            view! {
                <div class="diff-item">
                    <div class="diff-head">
                        <span class=format!("change c-{change}")>{change.clone()}</span>
                        {changed_chip(&d["item"])}
                        <span class="ltitle">{d["item"]["title"].as_str().unwrap_or("").to_string()}</span>
                        {impact::became_of(&d).map(|b| view! { <span class="change c-modified">{b.words()}</span> })}
                        {moved.map(|m| view! { <span class="muted">{m}</span> })}
                        {d["formatting_only"].as_bool().unwrap_or(false).then(|| view! { <span class="muted">"formatting only"</span> })}
                        {prose_words(&d, true).or_else(|| stood_words(&d)).or_else(|| derived_words(&d)).map(|p| view! { <span class="muted">{p}</span> })}
                    </div>
                    {(!hunks.is_empty()).then(|| if rich {
                        let own = OwnId::of_item(&d["item"]);
                        let what = Read::item(own.as_ref().map(OwnId::as_str));
                        let text = |k: &str| d["text"][k].as_str().unwrap_or("");
                        rich_text(text("old"), text("new"), what, CONTEXT, side)
                    } else {
                        view! { <div class="diff-text">{hunks.iter().map(|h| diff_hunk(h, side)).collect_view()}</div> }.into_any()
                    })}
                    {long.iter().map(|(f, t)| long_field(&d, f, t, side, rich)).collect_view()}
                    {(!short.is_empty()).then(|| short_fields(short))}
                    {(!links.is_empty()).then(|| view! {
                        <ul class="diff-links">{links.into_iter().map(|l| {
                            let ch = l["change"].as_str().unwrap_or("").to_string();
                            let target = l["item"].as_object().map(|_| name_of(&l["item"])).unwrap_or_else(|| l["target"].as_str().unwrap_or("").chars().take(8).collect());
                            view! { <li class=format!("c-{ch}")>{format!("{} {} → ", link_change(&ch), l["type"].as_str().unwrap_or(""))}<strong>{target}</strong></li> }
                        }).collect_view()}</ul>
                    })}
                </div>
            }
        })
        .collect_view()
        .into_any()
}

/// What became of a link, before its type and target: `added link`, `review removed:`.
pub fn link_change(change: &str) -> String {
    match change {
        "unreviewed" => "review removed:".into(),
        _ => format!("{change} link"),
    }
}

/// Whether a diff shows a text, an item's or a long field's, for the switches above it.
pub fn has_text(d: &Value) -> bool {
    (d["items"].as_array().into_iter().flatten()).any(|d| {
        (d["text"]["hunks"].as_array()).is_some_and(|h| !h.is_empty())
            || !long_and_short(d).0.is_empty()
    })
}

/// Whether a diff shows no change: no item, or items marked unchanged.
pub fn no_change(d: &Value) -> bool {
    d["items"]
        .as_array()
        .is_none_or(|items| items.iter().all(|i| i["change"] == "unchanged"))
}

/// A diff loaded on demand: `args` for the `diff` operation, `None` shows nothing.
pub(super) fn diff_panel(args: Signal<Option<Value>>) -> AnyView {
    diff_panel_with(args, by_revision(), Signal::stored(false), |_, _| None)
}

/// A diff's key that moves with every change to the project: read again on each.
pub(super) fn by_revision() -> Signal<String> {
    let s = store();
    Signal::derive(move || s.rev.get().to_string())
}

/// The key of a diff of one item, `target` (`None`: not among the project's items) at
/// revision `rev`: it moves when the item's text, fields, links or file change, and with
/// every revision for an item the index does not hold (another project's).
pub fn diff_key(target: Option<&Row>, rev: u64) -> String {
    match target {
        Some(r) => format!("{} {}", r.hash, r.file),
        None => format!("revision {rev}"),
    }
}

/// What a diff panel shows, from the arguments its answer was read with (`read`: `None`
/// before the first answer, `Some(None)` when no diff was asked) and those `wanted` now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffShown {
    /// The answer: it was read for the arguments wanted.
    Answer,
    /// "Comparing…": the answer is not read yet, or is for other arguments (the row chosen
    /// before), or nothing is chosen while the choice is `waiting`.
    Comparing,
    /// "No change chosen".
    NoneChosen,
}

/// What a diff panel shows (`DiffShown`): never an answer read for other arguments than
/// those wanted, so that a row chosen never shows the diff of the row chosen before.
pub fn diff_shown(
    read: Option<Option<&Value>>,
    wanted: Option<&Value>,
    waiting: bool,
) -> DiffShown {
    match (read, wanted) {
        (Some(Some(a)), Some(w)) if a == w => DiffShown::Answer,
        (_, None) if waiting => DiffShown::Comparing,
        (Some(_), None) => DiffShown::NoneChosen,
        _ => DiffShown::Comparing,
    }
}

/// Whether a diff's part goes back to its top as what it shows goes from `was` (`None`:
/// the panel just drawn) to `now`: another row chosen, or none, or a panel drawn anew in a
/// part that stays (Review's, after a row whose target is shown as it is now); not the
/// same row read again.
pub fn back_to_top(was: Option<Option<&Value>>, now: Option<&Value>) -> bool {
    was != Some(now)
}

/// Scroll the part holding the diff `panel` (Log's and Impact's diff, Review's card) to
/// its top when another row is chosen (`back_to_top`); a rescan keeps where it is. Not
/// generic, unlike `diff_panel_with`: one copy in the app.
fn top_on_another_row(args: Signal<Option<Value>>, panel: NodeRef<leptos::html::Div>) {
    Effect::new(move |was: Option<Option<Value>>| {
        let now = args.get();
        if back_to_top(was.as_ref().map(Option::as_ref), now.as_ref())
            && let Some(part) = panel.get_untracked().and_then(|p| p.parent_element())
        {
            part.set_scroll_top(0);
        }
        now
    });
}

/// A diff, with what `extra` adds for the arguments it was read with and its answer: in
/// place of the diff when that has no change, after it otherwise, after the error (its
/// answer null) when it could not be read. Read again when `args`,
/// `keyed` (what the diff shows changed) or the history moves; while the arguments read
/// with are not those wanted (another row chosen), it says it compares (`diff_shown`), as
/// it does while nothing is chosen and the choice `waiting` (for the project's items).
pub(super) fn diff_panel_with(
    args: Signal<Option<Value>>,
    keyed: Signal<String>,
    waiting: Signal<bool>,
    extra: impl Fn(&Value, &Value) -> Option<AnyView> + Copy + Send + Sync + 'static,
) -> AnyView {
    let s = store();
    // The project, not the whole address: choosing a row also moves the focus.
    let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    // Another row chosen ends the read of the one before.
    let about = move || format!("{} {:?}", project.get(), args.get());
    let d = crate::effects::resource_for(about, move || {
        let p = project.get();
        let a = args.get();
        // What it shows changed; a commit changes what "uncommitted" or HEAD shows.
        let _ = (keyed.get(), s.vcs_rev.get());
        async move {
            let a = a?;
            let r = if a["answer"].is_object() {
                // What there is to show, when it cannot be asked.
                Ok(a["answer"].clone())
            } else {
                let (of, asked) = diff_asks(&a, &p);
                let r = api::read(&of, "diff", whole_texts(&asked)).await;
                let r = r.map(with_texts);
                if of == p {
                    r
                } else {
                    r.map(|v| from_project(v, &of))
                }
            };
            // Which of its fields are Markdown is known before it is drawn.
            if let Ok(v) = &r {
                let items = v["items"].as_array().into_iter().flatten();
                s.defs_for(items.map(|d| &d["item"])).await;
            }
            Some((a, r))
        }
    });
    // Wide enough to show old beside new: measured as drawn and as the window changes.
    let panel = NodeRef::<leptos::html::Div>::new();
    let narrow = RwSignal::new(narrow_window());
    // Tolerant of a panel gone before a frame it asked for: the signals may be disposed.
    let measure = move || {
        let n = narrow_window();
        if narrow.try_get_untracked().is_some_and(|was| was != n) {
            narrow.try_set(n);
        }
        if let Some(el) = panel.try_get_untracked().flatten() {
            let wide = el.client_width() >= 900;
            if s.diff_wide.get_untracked() != wide {
                s.diff_wide.set(wide);
            }
        }
    };
    let h = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || h.remove());
    crate::effects::effect(move || {
        if panel.get().is_some() {
            measure();
        }
    });
    top_on_another_row(args, panel);
    // And again, once drawn, as a list's share or a pane beside the perspective moves it.
    crate::effects::effect(move || {
        let _ = (
            crate::panes::layout(),
            s.panes.log_share.get(),
            s.panes.impact_share.get(),
            s.panes.review_list_share.get(),
        );
        let cb = wasm_bindgen::closure::Closure::once_into_js(measure);
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(wasm_bindgen::JsCast::unchecked_ref(&cb));
        }
    });
    let side = crate::effects::memo(move || {
        !narrow.get() && s.diff_side.get().unwrap_or(s.diff_wide.get())
    });
    let rich = s.diff_rich;
    // A memo: the diff is drawn again only when what is shown changes, not with every
    // change to the address or the items that `args` and `waiting` follow (it would lose
    // the pane's scroll and what is unfolded).
    let shown = crate::effects::memo(move || {
        let w = args.get();
        d.with(|r| {
            let at = r.as_ref().map(|r| r.as_ref().map(|(a, _)| a));
            diff_shown(at, w.as_ref(), waiting.get())
        })
    });
    view! {
        <div class="diff" node_ref=panel>
            {part(move || {
                match (shown.get(), d.get()) {
                (DiffShown::Answer, Some(Some((a, Ok(v))))) => {
                    let empty = no_change(&v);
                    let text = !empty && has_text(&v);
                    let bar = text.then(|| view! {
                        <div class="diff-bar">
                            <div class="seg" role="group" aria-label="How the text is shown">
                                <button class:active=move || rich.get() aria-pressed=move || rich.get().to_string() title="The text as it reads, the changed words marked (v)"
                                    on:click=move |_| set_diff_rich(true)>"Rich text"</button>
                                <button class:active=move || !rich.get() aria-pressed=move || (!rich.get()).to_string() title="The Markdown as written in the file (v)"
                                    on:click=move |_| set_diff_rich(false)>"Markdown"</button>
                            </div>
                            <div class="seg layout" role="group" aria-label="How the diff is laid out">
                                <button class:active=move || !side.get() aria-pressed=move || (!side.get()).to_string() title="Old and new text, a line under the other (s)"
                                    on:click=move |_| set_diff_side(false)>"Inline"</button>
                                <button class:active=move || side.get() aria-pressed=move || side.get().to_string() title="Old text beside the new (s)"
                                    on:click=move |_| set_diff_side(true)>{icon(Icon::SideBySide)}"Side by side"</button>
                            </div>
                        </div>
                    });
                    match (extra(&a, &v), empty) {
                        (Some(x), true) => x,
                        (x, _) => view! { {bar}{part(move || diff_view(&v, side.get(), rich.get()))}{x} }.into_any(),
                    }
                }
                (DiffShown::Answer, Some(Some((a, Err(e))))) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p>{extra(&a, &Value::Null)} }.into_any(),
                (DiffShown::NoneChosen, _) => empty_state(Icon::Review, "No change chosen", "Choose one in the list to see what changed, word by word.").into_any(),
                _ => crate::shell::loading_block("Comparing…"),
            }})}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contradicting;
    use tyr_core::api::{Access, Workspace, ops};

    /// <tyr-item id="d8068914-8425-43cd-b788-1b2417524a81" type="unittest">
    /// Which long fields of a compared item are Markdown is said by the model of the project it
    /// belongs to, of two whose models contradict each other, seen from either; of an item whose
    /// project's model is not known none is, whatever the project shown says. A reference in one
    /// of another project reads as its text.
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// <tyr-link type="verifies" target="d51555a6-6a1f-4b35-a20d-04cd2c6d5622"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_field_is_markdown_by_its_own_projects_model() {
        let top = std::env::temp_dir().join(format!("tyr-web-compared-{}", std::process::id()));
        contradicting::contradicting(&top);
        let fields = |dir: &str| {
            let mut ws = Workspace::open(&top.join(dir), Access::ReadOnly).unwrap();
            let m = ops::find("model").unwrap().run(&mut ws, json!({}));
            type_fields_in(&m.unwrap().to_json(), "prd_req")
        };
        let (vehicle, platform) = (fields("vehicle"), fields("platform"));
        std::fs::remove_dir_all(&top).ok();
        let own = json!({"item": {"id": contradicting::BAY, "type": "prd_req"}});
        for (theirs, ours, field, not) in [
            (&platform, &vehicle, "test_field", "notes"),
            (&vehicle, &platform, "notes", "test_field"),
        ] {
            let other = json!({"item": {
                "id": contradicting::BAY, "type": "prd_req", "project": "t/other",
            }});
            // As `defs_for` leaves it, with the model and where that can't be read.
            assert!(matches!(
                reads_as(&other, field, theirs),
                Some(Read::Elsewhere)
            ));
            assert!(reads_as(&other, not, theirs).is_none());
            assert!(reads_as(&other, field, &[]).is_none() && reads_as(&other, not, &[]).is_none());
            // The project's own, whose fields of these names are the other way round.
            assert!(
                matches!(reads_as(&own, not, ours), Some(Read::Field(i, n)) if i == contradicting::BAY && n == not)
            );
            assert!(reads_as(&own, field, ours).is_none());
        }
        // Asked with the project of the item, and before it is drawn.
        let code = include_str!("diff.rs");
        let code = &code[..code.find("\nmod tests").unwrap()];
        assert!(code.contains("with_model(ty.project(), |m| type_fields_in(m, ty.name()))"));
        assert!(code.contains("s.defs_for(items.map(|d| &d[\"item\"])).await;"));
    }

    /// <tyr-item id="e28a33d4-b620-4f69-956c-5440e8b7cd3d" type="unittest">
    /// A reference in another project's text reads as its text in a comparison and in Review's
    /// card, neither missing nor a link, whatever the project shown has by its id; one of the
    /// project shown that finds nothing is missing.
    /// <tyr-link type="verifies" target="d51555a6-6a1f-4b35-a20d-04cd2c6d5622"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anothers_references_read_as_their_text() {
        let id = "4be1dd16-0000-4000-8000-000000000000";
        let mut item = json!({"id": id});
        let own = |v: &Value| OwnId::of_item(v);
        let kept = |own: Option<&OwnId>| {
            let id = own.map(OwnId::as_str);
            (Reads::of(Read::item(id)), Reads::of(Read::field(id, "why")))
        };
        let (text, field) = kept(own(&item).as_ref());
        assert!(matches!(text.read(), Read::Item(i) if i == id));
        assert!(matches!(field.read(), Read::Field(i, "why") if i == id));
        item["project"] = "t/platform".into();
        let (text, field) = kept(own(&item).as_ref());
        assert!(matches!(text.read(), Read::Elsewhere));
        assert!(matches!(field.read(), Read::Elsewhere));

        let reference = format!("See <tyr-ref target=\"{id}\">the wiper</tyr-ref>.");
        let html = |r: &dyn crate::md::Resolve| crate::md::leaves(&reference, r)[0].html.clone();
        let theirs = html(&crate::shell::Elsewhere);
        assert!(theirs.contains("the wiper"), "{theirs}");
        assert!(!theirs.contains("missing") && !theirs.contains("data-item"));
        assert!(html(&()).contains("missing"));
        let shell = include_str!("../shell.rs");
        for reads in [
            "Read::Elsewhere => md::leaves(&text, &Elsewhere),",
            "(Read::Elsewhere, _) => &Elsewhere,",
        ] {
            assert!(shell.contains(reads), "{reads}");
        }
        // Review's card takes nothing but such an id.
        let card = include_str!("review/card.rs");
        for f in ["fn text_now(", "fn field_now("] {
            let head = &card[card.find(f).unwrap()..];
            let head = &head[..head.find('{').unwrap()];
            assert!(head.contains("own: Option<&OwnId>"), "{head}");
        }
    }
}
