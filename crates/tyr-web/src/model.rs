//! The Model perspective, in two views with their own addresses: the Summary of what
//! `tyr-model.yaml` allows (`summary.rs`: the trace, the coverage rules, item and link
//! types) and the Source, the file as written, edited with `edit_model`: checked before
//! it is written, and refused when the file changed meanwhile.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use crate::api;
use crate::icons::{Icon, icon};
use crate::state::{Persp, store};

mod rows;
mod summary;

/// An item type as the Model perspective lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeRow {
    pub name: String,
    /// The file types and paths its items may be written in.
    pub place: String,
    /// Its fields, each with what the model asks of it.
    pub fields: Vec<String>,
}

/// A link rule as the Model perspective lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkRow {
    pub name: String,
    pub from: String,
    pub to: String,
    /// What the rule asks beyond allowing the link: coverage, review.
    pub rules: Vec<&'static str>,
}

/// Show the Summary, or the Source (`?view=source`), as a step in the history.
pub fn show_view(source: bool) {
    let s = store();
    let mut r = s.route.get_untracked();
    if r.persp != Persp::Model {
        r.persp = Persp::Model;
        r.file = None;
        r.q = None;
    }
    r.view = source.then(|| "source".to_string());
    s.go(r);
}

/// `v` and the palette: the Source from the Summary (or elsewhere), else the Summary.
pub fn toggle_view() {
    let shown = store()
        .route
        .with_untracked(|r| r.persp == Persp::Model && r.view.as_deref() == Some("source"));
    show_view(!shown);
}

fn list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// What a coverage rule (a `RuleCoverage` row) could not check, in `tyr coverage`'s words:
/// "not checked: links into P from 2 items (not available)"; None when it checked all.
pub fn not_checked(row: &Value) -> Option<String> {
    let unavailable = list(&row["unavailable"]);
    if unavailable.is_empty() {
        return None;
    }
    let from = match row["unchecked"].as_u64().unwrap_or(0) {
        0 => String::new(),
        1 => " from 1 item".into(),
        n => format!(" from {n} items"),
    };
    Some(format!(
        "not checked: links into {}{from} (not available)",
        unavailable.join(", ")
    ))
}

/// A link rule without types allows every type.
fn any(s: String) -> String {
    if s.is_empty() { "any type".into() } else { s }
}

/// The rows of the item and link tables, from the `model` operation's result.
pub fn rows(m: &Value) -> (Vec<TypeRow>, Vec<LinkRow>) {
    let types = m["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let mut place = list(&t["files"]).join(", ");
            let paths = list(&t["paths"]);
            if !paths.is_empty() {
                place.push_str(&format!(" in {}", paths.join(", ")));
            }
            if let Some(l) = t.get("autolinks") {
                place.push_str(&format!("; text {}", autolink_names(l)));
            }
            let fields = t["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| {
                    let mut s = f["name"].as_str().unwrap_or("?").to_string();
                    let ty = f["type"].as_str().unwrap_or("");
                    let values = list(&f["values"]);
                    if let Some(d) = f["derive"].as_str() {
                        // Computed, never written (ADR 0026).
                        s.push_str(&format!(" = {d}"));
                    } else if !values.is_empty() {
                        s.push_str(&format!(": {}", values.join(" | ")));
                    } else if let Some(r) = f["regex"].as_str() {
                        s.push_str(&format!(": {r}"));
                    } else if !ty.is_empty() {
                        s.push_str(&format!(": {ty}"));
                    }
                    let links = f.get("autolinks").map(autolink_names);
                    let marks: Vec<&str> = [
                        (f["required"] == true).then_some("required"),
                        (f["unique"] == true).then_some("unique"),
                        (f["multiple"] == true).then_some("several"),
                        links.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    if !marks.is_empty() {
                        s.push_str(&format!(" ({})", marks.join(", ")));
                    }
                    s
                })
                .collect();
            TypeRow {
                name: t["name"].as_str().unwrap_or("?").to_string(),
                place,
                fields,
            }
        })
        .collect();
    let links = m["links"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| LinkRow {
            name: l["name"].as_str().unwrap_or("?").to_string(),
            from: any(list(&l["from"]).join(", ")),
            to: any(list(&l["to"]).join(", ")),
            rules: [
                (l["require_incoming"] == true).then_some("every target needs one"),
                (l["require_outgoing"] == true).then_some("every source needs one"),
                (l["review"] == true).then_some("reviewed"),
            ]
            .into_iter()
            .flatten()
            .collect(),
        })
        .collect();
    (types, links)
}

/// A list of autolinks as an item type or field names them: `autolinks: a, b`, or
/// `autolinks: none` for an empty one.
fn autolink_names(v: &Value) -> String {
    match list(v) {
        l if l.is_empty() => "autolinks: none".into(),
        l => format!("autolinks: {}", l.join(", ")),
    }
}

/// The model's autolinks as the Model perspective lists them: name, match, address and
/// the text shown (ADR 0031).
pub fn autolink_rows(m: &Value) -> Vec<[String; 4]> {
    (m["autolinks"].as_array().into_iter().flatten())
        .map(|a| {
            let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
            let text = a["text"].as_str().unwrap_or("the match").to_string();
            [s("name"), s("match"), s("url"), text]
        })
        .collect()
}

/// What a checked (not written) model change says: the counts, else the error.
fn checked(r: &Result<Value, api::ApiError>) -> (String, bool) {
    match r {
        Ok(v) if v["changed"] == false => ("No change.".into(), false),
        Ok(v) => {
            let mut t = format!(
                "Valid: {} item types, {} link rules.",
                v["item_types"], v["link_rules"]
            );
            for e in list(&v["externals"]) {
                t.push_str(&format!(" {e}"));
            }
            (t, false)
        }
        Err(e) => (e.message.clone(), true),
    }
}

pub fn model() -> AnyView {
    let s = store();
    // Not the route: switching the view reads nothing again.
    let project = Memo::new(move |_| s.route.with(|r| r.project.clone()));
    let source = Memo::new(move |_| s.route.with(|r| r.view.as_deref() == Some("source")));
    let structured = LocalResource::new(move || {
        let p = project.get();
        let _ = s.rev.get();
        async move { api::read(&p, "model", json!({})).await }
    });
    // The coverage counts the Summary shows beside each rule.
    // Read while the Summary is shown, not for the Source.
    let info = LocalResource::new(move || {
        let p = project.get();
        let _ = s.rev.get();
        let shown = !source.get();
        async move {
            if shown {
                Some(api::read(&p, "info", json!({})).await)
            } else {
                None
            }
        }
    });
    // `again` reads the file again on demand: a model left broken on disk publishes no
    // change of the project.
    let again = RwSignal::new(0u32);
    let raw = LocalResource::new(move || {
        let p = project.get();
        let _ = (s.rev.get(), again.get());
        async move { api::read(&p, "model", json!({"raw": true})).await }
    });
    // The text being edited, the hash of the file it started from, and the last check.
    let draft = RwSignal::new(None::<(String, String)>);
    let editing = Memo::new(move |_| draft.with(Option::is_some));
    let verdict = RwSignal::new(None::<(String, bool)>);
    // The file changed since the draft started: its text and hash, for Keep mine / Use theirs.
    let theirs = RwSignal::new(None::<(String, String)>);
    let busy = RwSignal::new(false);
    // What is busy: saving (Save), else checking (Check).
    let saving = RwSignal::new(false);
    let fetch_raw = move |then: Box<dyn FnOnce(String, String)>| {
        let p = s.project();
        spawn_local(async move {
            if let Ok(v) = api::read(&p, "model", json!({"raw": true})).await {
                then(
                    v["text"].as_str().unwrap_or("").to_string(),
                    v["hash"].as_str().unwrap_or("").to_string(),
                );
            }
        });
    };
    // Edit starts from the file as it is now, not as last shown, in the Source.
    let start = move || {
        show_view(true);
        fetch_raw(Box::new(move |text, hash| {
            let _ = verdict.try_set(None);
            let _ = theirs.try_set(None);
            let _ = draft.try_set(Some((text, hash)));
        }));
    };
    let run = move |write: bool| {
        let Some((text, hash)) = draft.get_untracked() else {
            return;
        };
        if busy.get_untracked() {
            return;
        }
        let p = s.project();
        busy.set(true);
        saving.set(write);
        let args = json!({"content": text, "expected": hash, "check": !write});
        if write {
            spawn_local(async move {
                let r = api::read(&p, "edit_model", args).await;
                let _ = busy.try_set(false);
                match r {
                    Ok(v) => {
                        let st = store();
                        let what = if v["written"] == true {
                            "Model saved"
                        } else {
                            "No change to save"
                        };
                        // In an external project: named.
                        let t = match crate::edit::elsewhere() {
                            Some(p) if v["written"] == true => format!("{what} in {p}"),
                            _ => what.to_string(),
                        };
                        st.toast(t, false);
                        // Types and fields the forms offer come from the model.
                        st.model_changed();
                        let _ = draft.try_set(None);
                        again.update(|n| *n += 1);
                    }
                    Err(e) if e.kind == "conflict" => {
                        let _ = verdict.try_set(Some((
                            "tyr-model.yaml changed since you opened it.".into(),
                            true,
                        )));
                        fetch_raw(Box::new(move |t, h| {
                            let _ = theirs.try_set(Some((t, h)));
                        }));
                    }
                    Err(e) => {
                        let _ = verdict.try_set(Some((e.message, true)));
                    }
                }
            });
        } else {
            spawn_local(async move {
                let r = api::read(&p, "edit_model", args).await;
                let _ = busy.try_set(false);
                let _ = verdict.try_set(Some(checked(&r)));
            });
        }
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            draft.set(None);
        } else if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) {
            ev.prevent_default();
            run(true);
        }
    };
    view! {
        <div class="pad model-view">
            <div class="toolbar mt-head">
                <h2>"Model"</h2>
                <div class="seg" role="group" aria-label="Model view">
                    <button class:active=move || !source.get() aria-pressed=move || (!source.get()).to_string() on:click=move |_| show_view(false)
                        title="What the model allows, in brief: traceability, coverage rules, item and link types (v)">{icon(Icon::Table)}"Summary"</button>
                    <button class:active=move || source.get() aria-pressed=move || source.get().to_string() on:click=move |_| show_view(true)
                        title="tyr-model.yaml as written (v)">{icon(Icon::Code)}"Source"
                        {move || (editing.get() && !source.get()).then(|| view! { <span class="mt-dot" role="img" aria-label="an edit not saved" title="An edit not saved"></span> })}</button>
                </div>
                {move || (!crate::edit::writable()).then(crate::edit::read_only_badge)}
                {move || (crate::edit::writable() && !editing.get()).then(|| view! {
                    <button class="sm ghost" on:click=move |_| start() title="Edit the model as written (tyr model --replace / tyr_edit_model)">{icon(Icon::Pencil)}"Edit"</button>
                })}
            </div>
            {move || if !source.get() {
                summary::summary(structured, info)
            } else { view! {
            <div class="model-file">
                <div class="toolbar">
                    <h3>{move || match raw.get() {
                        Some(Ok(v)) => v["path"].as_str().unwrap_or("tyr-model.yaml").to_string(),
                        _ => "tyr-model.yaml".to_string(),
                    }}</h3>
                    {move || (!editing.get()).then(|| view! {
                        <button class="sm ghost" on:click=move |_| again.update(|n| *n += 1) title="Read tyr-model.yaml again">{icon(Icon::Reload)}"Read again"</button>
                    })}
                </div>
                {move || if editing.get() {
                    let text = draft.with_untracked(|d| d.as_ref().map(|d| d.0.clone()).unwrap_or_default());
                    view! {
                        <div class="model-editor" on:keydown=on_key>
                            <textarea class="source" rows="30" spellcheck="false" aria-label="tyr-model.yaml"
                                prop:value=text
                                on:input=move |ev| {
                                    let t = event_target_value(&ev);
                                    draft.update(|d| if let Some(d) = d { d.0 = t; });
                                    verdict.set(None);
                                }></textarea>
                            <div role="status" aria-live="polite">
                                {move || verdict.get().map(|(t, err)| view! {
                                    <pre class=if err { "verdict error-text" } else { "verdict" }>{t}</pre>
                                })}
                            </div>
                            {move || theirs.get().map(|(t, h)| {
                                let (t2, h2) = (t.clone(), h.clone());
                                view! {
                                    <div class="actions">
                                        <button on:click=move |_| {
                                            draft.update(|d| if let Some(d) = d { d.1 = h.clone(); });
                                            theirs.set(None);
                                            verdict.set(None);
                                        } title="Save your text over the file as it is now">"Keep mine"</button>
                                        <button on:click=move |_| {
                                            draft.set(None);
                                            theirs.set(None);
                                            verdict.set(None);
                                            draft.set(Some((t2.clone(), h2.clone())));
                                        } title="Drop your changes and edit the file as it is now">"Use theirs"</button>
                                    </div>
                                    <details><summary>"The file now"</summary><pre class="source">{t}</pre></details>
                                }
                            })}
                            <div class="actions">
                                <button prop:disabled=move || busy.get() aria-busy=move || (busy.get() && !saving.get()).to_string() on:click=move |_| run(false)
                                    title="Validate without writing: tyr model --check">{move || (busy.get() && !saving.get()).then(crate::icons::spinner)}"Check"</button>
                                <button class="primary" prop:disabled=move || busy.get() aria-busy=move || (busy.get() && saving.get()).to_string() on:click=move |_| run(true)
                                    title="Write it when it is a valid model (Ctrl+Enter)">{move || (busy.get() && saving.get()).then(crate::icons::spinner)}"Save"</button>
                                <button on:click=move |_| draft.set(None) title="Esc">"Cancel"</button>
                            </div>
                            <p class="muted">"It is written only when the whole file is a valid model, and refused when the file changed since you opened it."</p>
                        </div>
                    }.into_any()
                } else {
                    match raw.get() {
                        Some(Ok(v)) => view! { <pre class="source">{v["text"].as_str().unwrap_or("").to_string()}</pre> }.into_any(),
                        Some(Err(e)) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                        None => crate::shell::loading_block("Loading…"),
                    }
                }}
            </div>
            }.into_any() }}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="bfa54c69-ea0d-460d-900a-9f4f09a2e664" type="unittest">
    /// A coverage rule that could not check links into a project that is not available
    /// says so in `tyr coverage`'s words, with the items left out; one that checked all
    /// says nothing.
    /// <tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_not_checked() {
        assert_eq!(
            not_checked(&json!({"unavailable": ["up"]})).as_deref(),
            Some("not checked: links into up (not available)")
        );
        assert_eq!(
            not_checked(&json!({"unavailable": ["up", "gone"], "unchecked": 2})).as_deref(),
            Some("not checked: links into up, gone from 2 items (not available)")
        );
        assert_eq!(
            not_checked(&json!({"covered": 1, "total": 1, "percent": 100.0})),
            None
        );
    }

    /// <tyr-item id="92de7b2f-056f-4295-8fb6-fc12ad32fe1a" type="unittest">
    /// The Model perspective lists each item type with where its items are written and
    /// its fields with their values or pattern and marks, and each link rule with its
    /// source and target types (any type when it names none) and what it requires.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn model_rows() {
        let m = json!({
            "items": [{"name": "sw-req", "files": ["markdown"], "paths": ["reqs/sw/**"],
                "fields": [
                    {"name": "key", "type": "pattern", "regex": "SW-\\d+", "required": true, "unique": true},
                    {"name": "status", "type": "enum", "values": ["draft", "done"]},
                    {"name": "tags", "type": "string", "multiple": true}
                ]}],
            "links": [{"name": "verifies", "from": ["test"], "to": ["sw-req"], "require_incoming": true, "review": true},
                {"name": "relates"}]
        });
        let (types, links) = rows(&m);
        assert_eq!(
            types,
            [TypeRow {
                name: "sw-req".into(),
                place: "markdown in reqs/sw/**".into(),
                fields: vec![
                    "key: SW-\\d+ (required, unique)".into(),
                    "status: draft | done".into(),
                    "tags: string (several)".into()
                ]
            }]
        );
        assert_eq!(
            links[..1],
            [LinkRow {
                name: "verifies".into(),
                from: "test".into(),
                to: "sw-req".into(),
                rules: vec!["every target needs one", "reviewed"]
            }]
        );
        assert_eq!(
            (links[1].from.as_str(), links[1].to.as_str()),
            ("any type", "any type")
        );
    }

    /// <tyr-item id="3814a5c7-0a12-4020-9118-dbbd006472c2" type="unittest">
    /// The Model perspective lists the autolinks (name, match, address, the text shown) and
    /// marks the item types and fields that name their own, `none` for an empty list.
    /// <tyr-link type="verifies" target="b5711e78-3faa-474d-b910-83d2c96cb53d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn autolinks_listed() {
        let m = json!({
            "autolinks": [{"name": "tracker", "match": "BUG-(\\d+)", "url": "https://issues.example.com/$1"},
                {"name": "wiki", "match": "W-(\\d+)", "url": "https://wiki.example.com/$1", "text": "wiki $1"}],
            "items": [{"name": "a", "files": ["markdown"], "autolinks": ["wiki"], "fields": [
                {"name": "why", "type": "markdown", "autolinks": ["wiki", "tracker"]},
                {"name": "notes", "type": "text", "autolinks": []}]}],
            "links": []
        });
        assert_eq!(
            autolink_rows(&m),
            [
                [
                    "tracker",
                    "BUG-(\\d+)",
                    "https://issues.example.com/$1",
                    "the match"
                ]
                .map(String::from),
                ["wiki", "W-(\\d+)", "https://wiki.example.com/$1", "wiki $1"].map(String::from),
            ]
        );
        let (types, _) = rows(&m);
        assert_eq!(types[0].place, "markdown; text autolinks: wiki");
        assert_eq!(
            types[0].fields,
            [
                "why: markdown (autolinks: wiki, tracker)",
                "notes: text (autolinks: none)"
            ]
        );
    }
}
