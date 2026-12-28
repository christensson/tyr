//! The Model perspective, in two views with their own addresses: the Summary of what
//! `tyr-model.yaml` allows (`summary.rs`: the trace, the coverage rules; `cards.rs`: the
//! item type cards, link types, externals, documents, autolinks, layouts) and the Source,
//! the file as written, edited with `edit_model`: checked before it is written, and
//! refused when the file changed meanwhile.

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::coverage::{Excused, covered_from_line, exception_lines, may_be_in_line};

use crate::api;
use crate::drafts::{self, Of};
use crate::icons::{Icon, icon};
use crate::leave::Leave;
use crate::state::{Persp, store};

mod cards;
mod diagram;
pub(crate) mod rows;
pub mod summary;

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

/// Where a rule's missing links may be, in `tyr coverage`'s words; None without a project
/// that is not available.
pub fn may_be_in(row: &Value) -> Option<String> {
    may_be_in_line(&list(&row["may_be_in"]))
}

/// Which projects' links cover a rule's items, in `tyr coverage`'s words; None without.
pub fn covered_from(row: &Value) -> Option<String> {
    let rows: Vec<(&str, usize)> = (row["covered_from"].as_array().into_iter().flatten())
        .filter_map(|c| Some((c["project"].as_str()?, c["items"].as_u64()? as usize)))
        .collect();
    covered_from_line(&rows)
}

/// What a coverage rule's exceptions excuse, in `tyr coverage`'s lines; none without
/// exceptions.
pub fn not_needed(row: &Value) -> Vec<String> {
    let n = |v: &Value| v.as_u64().unwrap_or(0) as usize;
    let rows: Vec<Excused> = (row["not_needed"].as_array().into_iter().flatten())
        .map(|x| Excused {
            items: x["items"].as_str().unwrap_or("?").to_string(),
            reason: x["reason"].as_str().unwrap_or("").to_string(),
            count: n(&x["count"]),
            linked: n(&x["linked"]),
            names: (x["linked_items"].as_array().into_iter().flatten())
                .filter_map(|i| i["key"].as_str().or(i["short_id"].as_str()))
                .map(str::to_string)
                .collect(),
        })
        .collect();
    exception_lines(&rows)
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

/// Said when the file is another than the one the edit started from.
const CHANGED: &str = "tyr-model.yaml changed since you opened it.";

pub fn model() -> AnyView {
    let s = store();
    // Not the route: switching the view reads nothing again.
    let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    let source =
        crate::effects::memo(move || s.route.with(|r| r.view.as_deref() == Some("source")));
    // A model that can't be read any more, or can again, moves no revision: the file is read
    // again all the same.
    let broken = crate::effects::memo(move || s.broken().map(|b| b.message));
    let structured = crate::effects::resource(move || {
        let p = project.get();
        let _ = (s.rev.get(), broken.get());
        async move { api::read(&p, "model", json!({})).await }
    });
    // The coverage counts the Summary shows beside each rule.
    // Read while the Summary is shown, not for the Source.
    let info = crate::effects::resource(move || {
        let p = project.get();
        let _ = (s.rev.get(), broken.get());
        let shown = !source.get();
        async move {
            if shown {
                Some(api::read(&p, "info", json!({})).await)
            } else {
                None
            }
        }
    });
    // `again` reads the file again on demand: a model broken otherwise than before
    // publishes no change of the project.
    let again = RwSignal::new(0u32);
    let raw = crate::effects::resource(move || {
        let p = project.get();
        let _ = (s.rev.get(), broken.get(), again.get());
        async move { api::read(&p, "model", json!({"raw": true})).await }
    });
    // The text being edited, the hash of the file it started from, and the last check.
    let draft = RwSignal::new(None::<(String, String)>);
    // It is one from before.
    let restored = RwSignal::new(false);
    // The text the editor was opened on; not known of one from before.
    let opened = StoredValue::new(None::<String>);
    let leave = Leave::new();
    let editing = crate::effects::memo(move || draft.with(Option::is_some));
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
    // One left unsaved before is gone on with, in the Source; another project's stays there.
    let of = crate::effects::memo(move || (project.get(), crate::edit::writable()));
    crate::effects::effect(move || {
        let (p, writable) = of.get();
        let before = drafts::open(&p, &Of::Model).filter(|_| writable);
        opened.set_value(None);
        theirs.set(None);
        verdict.set(None);
        leave.stay();
        restored.set(before.is_some());
        if before.is_some() && !source.get_untracked() {
            let mut r = s.route.get_untracked();
            r.view = Some("source".to_string());
            s.go_replace(r);
        }
        draft.set(before.map(|d| (d.text, d.base)));
    });
    // Nothing was typed: as opened, or as the file is now.
    let untouched = move || {
        let now = raw.with_untracked(|r| match r {
            Some(Ok(v)) => v["text"].as_str().map(str::to_string),
            _ => None,
        });
        draft.with_untracked(|d| {
            d.as_ref().is_none_or(|(t, _)| {
                opened.with_value(|o| o.as_ref() == Some(t)) || now.as_ref() == Some(t)
            })
        })
    };
    // What is typed is kept until it is saved or dropped.
    let kept = move || {
        let p = s.project();
        match draft.get_untracked() {
            Some((text, hash)) if !untouched() => drafts::keep(&p, &Of::Model, &hash, &text),
            _ => drafts::drop(&p, &Of::Model),
        }
    };
    let to_edit = || crate::keyboard::after(&[&crate::keyboard::opener(&Of::Model.key())]);
    let drop_it = move || {
        draft.set(None);
        theirs.set(None);
        verdict.set(None);
        restored.set(false);
        drafts::drop(&s.project(), &Of::Model);
        to_edit();
    };
    // Escape and Cancel; not while it is written, which may be refused.
    let out = move || {
        if !busy.get_untracked() && leave.now(!untouched()) {
            drop_it();
        }
    };
    // The keyboard in the text: on Edit, and after a check or a refused save, whose button
    // loses it while it waits.
    let typing = || crate::keyboard::to(&[".model-editor textarea"]);
    // Edit starts from the file as it is now, not as last shown, in the Source.
    let start = move || {
        show_view(true);
        fetch_raw(Box::new(move |text, hash| {
            let _ = verdict.try_set(None);
            let _ = theirs.try_set(None);
            let _ = restored.try_set(false);
            opened.try_update_value(|o| *o = Some(text.clone()));
            let _ = draft.try_set(Some((text, hash)));
            typing();
        }));
    };
    // The file changed while it is edited: said at once, not first when it is saved. A text
    // nothing was typed in follows the file.
    crate::effects::effect(move || {
        let Some((t, h)) = raw.with(|r| match r {
            Some(Ok(v)) => Some((
                v["text"].as_str().unwrap_or("").to_string(),
                v["hash"].as_str().unwrap_or("").to_string(),
            )),
            _ => None,
        }) else {
            return;
        };
        let Some((mine, base)) = draft.get_untracked() else {
            return;
        };
        if base == h || busy.get_untracked() {
            return;
        }
        if mine == t || untouched() {
            opened.set_value(Some(t.clone()));
            theirs.set(None);
            draft.set(Some((t, h)));
            kept();
        } else if opened.with_value(|o| o.as_ref() == Some(&t)) {
            // The text it started from, written again: saved here while more was typed.
            theirs.set(None);
            draft.set(Some((mine, h)));
            kept();
        } else {
            verdict.set(Some((CHANGED.into(), true)));
            theirs.set(Some((t, h)));
        }
    });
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
        leave.stay();
        let (sent, on_disk) = (drafts::load(&p, &Of::Model), text.clone());
        let args = json!({"content": text, "expected": hash, "check": !write});
        if write {
            spawn_local(async move {
                let r = api::read(&p, "edit_model", args).await;
                s.waited();
                // More was typed meanwhile: it goes on, from the text just written.
                let more = draft
                    .try_get_untracked()
                    .flatten()
                    .filter(|d| d.0 != on_disk);
                if more.is_some() && r.is_ok() {
                    opened.try_set_value(Some(on_disk));
                }
                let _ = busy.try_set(false);
                match r {
                    Ok(v) => {
                        let st = store();
                        let what = if v["written"] == true {
                            "Model saved"
                        } else {
                            "No change to save"
                        };
                        crate::chapters::written();
                        // In an external project: named.
                        let t = match crate::edit::elsewhere() {
                            Some(p) if v["written"] == true => format!("{what} in {p}"),
                            _ => what.to_string(),
                        };
                        st.toast(t, false);
                        // Types and fields the forms offer come from the model.
                        st.model_changed();
                        drafts::saved(&p, &Of::Model, sent.as_ref());
                        if more.is_none() {
                            let _ = draft.try_set(None);
                            to_edit();
                        }
                        let _ = theirs.try_set(None);
                        let _ = restored.try_set(false);
                        again.update(|n| *n += 1);
                    }
                    Err(e) if e.kind == "conflict" => {
                        let _ = verdict.try_set(Some((CHANGED.into(), true)));
                        typing();
                        fetch_raw(Box::new(move |t, h| {
                            let _ = theirs.try_set(Some((t, h)));
                        }));
                    }
                    Err(e) => {
                        let _ = verdict.try_set(Some((e.message, true)));
                        typing();
                    }
                }
            });
        } else {
            spawn_local(async move {
                let r = api::read(&p, "edit_model", args).await;
                let _ = busy.try_set(false);
                let _ = verdict.try_set(Some(checked(&r)));
                typing();
            });
        }
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            out();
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
                        {part(move || (editing.get() && !source.get()).then(|| view! { <span class="mt-dot" role="img" aria-label="an edit not saved" title="An edit not saved"></span> }))}</button>
                </div>
                {part(move || (!crate::edit::writable()).then(crate::edit::read_only_badge))}
                {part(move || (crate::edit::writable() && !editing.get()).then(|| view! {
                    <button class="sm ghost" data-opens=Of::Model.key() on:click=move |_| start() title="Edit the model as written (tyr model --replace / tyr_edit_model)">{icon(Icon::Pencil)}"Edit"</button>
                }))}
            </div>
            {part(move || if !source.get() {
                summary::summary(structured, info)
            } else { view! {
            <div class="model-file">
                <div class="toolbar">
                    <h3>{part(move || match raw.get() {
                        Some(Ok(v)) => v["path"].as_str().unwrap_or("tyr-model.yaml").to_string(),
                        _ => "tyr-model.yaml".to_string(),
                    })}</h3>
                    {part(move || (!editing.get()).then(|| view! {
                        <button class="sm ghost" on:click=move |_| again.update(|n| *n += 1) title="Read tyr-model.yaml again">{icon(Icon::Reload)}"Read again"</button>
                    }))}
                </div>
                {part(move || if editing.get() {
                    view! {
                        <div class="model-editor" data-form=Of::Model.key() on:keydown=on_key>
                            {part(move || restored.get().then(|| view! { <p class="notice">"Your unsaved text from before is back."</p> }))}
                            <textarea class="source" rows="30" spellcheck="false" aria-label="tyr-model.yaml"
                                prop:value=move || draft.with(|d| d.as_ref().map(|d| d.0.clone()).unwrap_or_default())
                                on:input=move |ev| {
                                    let t = event_target_value(&ev);
                                    draft.update(|d| if let Some(d) = d { d.0 = t; });
                                    leave.stay();
                                    // That the file changed stands until it is chosen.
                                    if theirs.with_untracked(Option::is_none) { verdict.set(None); }
                                    kept();
                                }></textarea>
                            <div role="status" aria-live="polite">
                                {part(move || verdict.get().map(|(t, err)| view! {
                                    <pre class=if err { "verdict error-text" } else { "verdict" }>{crate::shell::said(&t)}</pre>
                                }))}
                            </div>
                            {part(move || theirs.get().map(|(t, h)| {
                                let (t2, h2) = (t.clone(), h.clone());
                                view! {
                                    <div class="actions">
                                        <button on:click=move |_| {
                                            draft.update(|d| if let Some(d) = d { d.1 = h.clone(); });
                                            kept();
                                            theirs.set(None);
                                            verdict.set(None);
                                            typing();
                                        } title="Save your text over the file as it is now">"Keep mine"</button>
                                        <button on:click=move |_| {
                                            theirs.set(None);
                                            verdict.set(None);
                                            opened.set_value(Some(t2.clone()));
                                            draft.set(Some((t2.clone(), h2.clone())));
                                            kept();
                                            typing();
                                        } title="Drop your changes and edit the file as it is now">"Use theirs"</button>
                                    </div>
                                    <details><summary>"The file now"</summary><pre class="source">{t}</pre></details>
                                }
                            }))}
                            <div class="actions">
                                <button prop:disabled=move || busy.get() aria-busy=move || (busy.get() && !saving.get()).to_string() on:click=move |_| run(false)
                                    title="Validate without writing: tyr model --check">{part(move || (busy.get() && !saving.get()).then(crate::icons::spinner))}"Check"</button>
                                <button class="primary" prop:disabled=move || busy.get() aria-busy=move || (busy.get() && saving.get()).to_string() on:click=move |_| run(true)
                                    title="Write it when it is a valid model (Ctrl+Enter)">{part(move || (busy.get() && saving.get()).then(crate::icons::spinner))}"Save"</button>
                                <button prop:disabled=move || busy.get() on:click=move |_| out() title="Drop your changes">"Cancel"</button>
                                {leave.note("")}
                            </div>
                            <p class="muted">"It is written only when the whole file is a valid model, and refused when the file changed since you opened it."</p>
                        </div>
                    }.into_any()
                } else {
                    match raw.get() {
                        Some(Ok(v)) => view! { <pre class="source">{v["text"].as_str().unwrap_or("").to_string()}</pre> }.into_any(),
                        Some(Err(e)) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                        None => crate::shell::loading_block("Loading…"),
                    }
                })}
            </div>
            }.into_any() })}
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
    /// says nothing. The projects whose links cover items are named with how many, and those
    /// not available where missing links may be.
    /// <tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"></tyr-link>
    /// <tyr-link type="verifies" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"></tyr-link>
    /// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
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
        let row = json!({"may_be_in": ["user"],
            "covered_from": [{"project": "a", "items": 1}, {"project": "b", "items": 2}]});
        assert_eq!(
            may_be_in(&row).as_deref(),
            Some("missing links may be in user (not available)")
        );
        assert_eq!(may_be_in(&json!({})), None);
        assert_eq!(
            covered_from(&row).as_deref(),
            Some("covered by links in a (1 item), b (2 items)")
        );
        assert_eq!(covered_from(&json!({})), None);
    }

    /// <tyr-item id="6609a5c4-d9c1-434d-a5de-1644bf4d065e" type="unittest">
    /// The model's text is kept as it is typed and gone on with when Model is opened again;
    /// Escape and Cancel ask once more where something was typed, and saving or dropping it leaves no
    /// draft. A change of the file meanwhile is said, not taken over the text.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_models_text_is_kept() {
        let src = include_str!("model.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        let part = |from: &str, to: &str| {
            let s = &src[src.find(from).unwrap_or_else(|| panic!("{from}"))..];
            &s[..s.find(to).unwrap()]
        };
        assert!(part("on:input=move", "}></textarea>").contains("kept();"));
        assert!(part("let kept = move", "\n    };").contains("drafts::keep(&p, &Of::Model"));
        assert!(
            part("let (p, writable) = of.get();", "\n    });")
                .contains("drafts::open(&p, &Of::Model)")
        );
        let escape = part("ev.key() == \"Escape\"", "} else if");
        assert!(escape.contains("out();"));
        assert!(part("let out = move", "\n    };").contains("leave.now(!untouched())"));
        assert!(
            part("st.model_changed();", "again.update").contains("drafts::saved(&p, &Of::Model")
        );
        assert!(part("let drop_it = move", "\n    };").contains("drafts::drop("));
        // The text area shows the draft, also when it follows the file or takes theirs.
        assert!(part("<textarea class", "on:input").contains("prop:value=move || draft.with("));
        // The dot on the tab says so in every perspective.
        assert!(crate::shell::SOURCE.contains("(p == Persp::Model && unsaved.get())"));
    }
}
