//! The Model perspective, in two views with their own addresses: the Summary of what
//! `tyr-model.yaml` allows (`summary.rs`: the trace, the coverage rules; `cards.rs`: the
//! item type cards, link types, externals, documents, autolinks, layouts) and the Source,
//! the file as written, edited with `edit_model`: checked before it is written, and
//! refused when the file changed meanwhile, whose change is then merged (`both.rs`).

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::coverage::{
    Excused, copies_line, covered_from_line, exception_lines, may_be_in_line, other_version_line,
    read_other_version, test_gone_line,
};
use tyr_core::api::wire::ModelEntry;

use crate::api;
use crate::drafts::{self, Of};
use crate::icons::{Icon, icon};
use crate::leave::Leave;
use crate::state::{Persp, store};
use both::Edit;
use place::Mark;

mod both;
mod cards;
mod caret;
mod diagram;
mod place;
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

/// Where a rule's missing links may be and why its numbers may promise too much, in `tyr
/// coverage`'s words.
pub fn doubts(row: &Value) -> Vec<String> {
    (may_be_in_line(&list(&row["may_be_in"])).into_iter())
        .chain(test_gone_line(
            row["test_gone"].as_u64().unwrap_or(0) as usize,
            &(row["test_gone_items"].as_array().into_iter().flatten())
                .map(crate::views::whole_name)
                .collect::<Vec<_>>(),
        ))
        .chain(copies_line(
            row["copies"].as_u64().unwrap_or(0) as usize,
            &(row["copies_items"].as_array().into_iter().flatten())
                .map(crate::views::whole_name)
                .collect::<Vec<_>>(),
        ))
        .chain(other_version_line(&read_other_version(
            &row["other_version"],
        )))
        .collect()
}

/// Which projects' links cover a rule's items, in `tyr coverage`'s words; None without.
pub fn covered_from(row: &Value) -> Option<String> {
    let rows: Vec<(&str, usize)> = (row["covered_from"].as_array().into_iter().flatten())
        .filter_map(|c| Some((c["project"].as_str()?, c["items"].as_u64()? as usize)))
        .collect();
    covered_from_line(&rows)
}

/// A coverage rule's known gaps, in `tyr coverage`'s words, by reason; none without.
pub fn known_gaps(row: &Value) -> Vec<String> {
    (row["known_gaps"].as_array().into_iter().flatten())
        .map(|g| {
            let n = g["count"].as_u64().unwrap_or(0) as usize;
            tyr_core::api::known_gaps::heading(n, g["reason"].as_str().unwrap_or(""))
        })
        .collect()
}

/// How many of a coverage rule's items without the link are known gaps.
pub fn known_count(row: &Value) -> usize {
    (row["known_gaps"].as_array().into_iter().flatten())
        .filter_map(|g| g["count"].as_u64())
        .sum::<u64>() as usize
}

/// How much of a rule's bar is filled, and whether it is full: never with a known gap, however
/// few they are among the items.
pub fn filled(percent: f64, known: usize) -> (f64, bool) {
    match known {
        0 => (percent, percent >= 100.0),
        _ => (percent.min(95.0), false),
    }
}

/// The bar of a coverage rule, with its share in whole percent in the core's words.
pub fn bar(row: &Value, percent: f64) -> AnyView {
    let known = known_count(row);
    let (width, full) = filled(percent, known);
    let whole = tyr_core::api::coverage::whole_percent(percent, known);
    view! {
        <div class="bar" title=format!("{whole} %")><div class="fill" class:full=full style=format!("width:{width}%")></div></div>
    }
    .into_any()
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

/// Said of a refused save, once their change was looked at.
const REFUSED: &str = "Not saved: tyr-model.yaml had changed. Save again to write your text.";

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
    // Each read of the file has its number, in the order asked: an answer older than one
    // followed already, or than a save, says nothing of the file now.
    let asked = StoredValue::new(0u32);
    let ask = move || {
        asked.update_value(|n| *n += 1);
        asked.get_value()
    };
    // The project and the number of the read `raw` holds, set with it.
    let came = StoredValue::new((String::new(), 0u32));
    let raw = crate::effects::resource(move || {
        let p = project.get();
        let _ = (s.rev.get(), broken.get(), again.get());
        let n = ask();
        async move {
            let r = api::read(&p, "model", json!({"raw": true})).await;
            let _ = came.try_set_value((p, n));
            r
        }
    });
    // The text being edited, with what it started from, and the last check.
    let draft = RwSignal::new(None::<Edit>);
    // It is one from before.
    let restored = RwSignal::new(false);
    let leave = Leave::new();
    let editing = crate::effects::memo(move || draft.with(Option::is_some));
    let verdict = RwSignal::new(None::<(String, bool)>);
    // The last save was refused because the file changed, and nothing was chosen on since.
    let clashed = StoredValue::new(false);
    // The last read that was followed; older ones are not.
    let seen = StoredValue::new(0u32);
    let busy = RwSignal::new(false);
    // What is busy: saving (Save), else checking (Check).
    let saving = RwSignal::new(false);
    let fetch_raw = move |then: Box<dyn FnOnce(String, String)>| {
        let p = s.project();
        let n = ask();
        spawn_local(async move {
            // The answer for a project no longer shown is nobody's.
            if let Ok(v) = api::read(&p, "model", json!({"raw": true})).await
                && s.project() == p
            {
                let _ = seen.try_update_value(|s| *s = n.max(*s));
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
        verdict.set(None);
        leave.stay();
        restored.set(before.is_some());
        if before.is_some() && !source.get_untracked() {
            let mut r = s.route.get_untracked();
            r.view = Some("source".to_string());
            s.go_replace(r);
        }
        draft.set(before.map(Edit::of_draft));
    });
    let untouched = move || draft.with_untracked(|d| d.as_ref().is_none_or(Edit::untouched));
    // What is typed is kept until it is saved or dropped.
    let kept = move || {
        let p = s.project();
        draft.with_untracked(|d| match d {
            Some(d) if !d.untouched() => drafts::keep(&p, &Of::Model, &d.kept(), &d.text),
            _ => drafts::drop(&p, &Of::Model),
        });
    };
    let to_edit = || crate::keyboard::after(&[&crate::keyboard::opener(&Of::Model.key())]);
    let drop_it = move || {
        draft.set(None);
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
    // The line of the Source one was led to.
    let mark = RwSignal::new(None::<Mark>);
    // Edit starts from the file as it is now, not as last shown, in the Source, on the line one
    // was led to.
    let start = move || {
        show_view(true);
        fetch_raw(Box::new(move |text, hash| {
            // Asked twice, the first answer is typed in already.
            if draft.try_with_untracked(Option::is_none) == Some(true) {
                verdict.set(None);
                restored.set(false);
                let at = mark
                    .with_untracked(|m| (m.as_ref().filter(|m| m.text == text)).map(|m| m.line));
                draft.set(Some(Edit::start(text, hash)));
                if let Some(line) = at {
                    caret::go_to(line);
                }
                typing();
            }
        }));
    };
    // Another text in the editor, the caret where it was.
    let changed = move |d: Edit| {
        let was = draft.with_untracked(|w| w.as_ref().map(|w| w.text.clone()));
        if let Some(was) = was.filter(|w| *w != d.text) {
            caret::put_text(&was, &d.text);
            // It was about the text before.
            verdict.set(None);
        }
        draft.set(Some(d));
        kept();
    };
    // The file is `now`: their change is taken in, merged or asked about.
    let follow = move |now: String, hash: String| {
        if let Some(mut d) = draft.try_get_untracked().flatten() {
            let was = d.clone();
            d.follow(now, hash);
            if d != was {
                changed(d);
            }
        }
    };
    // The file changed while it is edited: said at once, not first when it is saved. What a
    // save writes comes back as a change too: looked at once it has answered.
    crate::effects::effect(move || {
        if busy.get() {
            return;
        }
        let Some((t, h)) = raw.with(|r| match r {
            Some(Ok(v)) => Some((
                v["text"].as_str().unwrap_or("").to_string(),
                v["hash"].as_str().unwrap_or("").to_string(),
            )),
            _ => None,
        }) else {
            return;
        };
        // Another project's is still there until this one's is read.
        let (p, n) = came.get_value();
        if p == project.get() && n > seen.get_value() {
            seen.set_value(n);
            follow(t, h);
        }
    });
    let chosen = Callback::new(move |mine: bool| {
        if let Some(mut d) = draft.get_untracked() {
            match mine {
                true => d.keep_mine(),
                false => d.use_theirs(),
            }
            changed(d);
            // A save refused before, for the change now chosen on.
            if clashed.get_value() {
                clashed.set_value(false);
                verdict.set(None);
            }
            typing();
        }
    });
    // Save waits for the choice.
    let asks = crate::effects::memo(move || {
        draft.with(|d| d.as_ref().is_some_and(|d| d.theirs.is_some()))
    });
    // Of the ways to a line, only the last one asked for.
    let way = crate::latest::Latest::of_view();
    crate::effects::effect(move || {
        let _ = project.get();
        if !source.get() {
            mark.set(None);
        }
    });
    // The text the Source shows: the one being edited, else the file's.
    let file = move || {
        let here = came.with_value(|(p, _)| *p == s.project());
        raw.with_untracked(|r| match r {
            Some(Ok(v)) if here => v["text"].as_str().map(str::to_string),
            _ => None,
        })
    };
    let shown =
        move || (draft.with_untracked(|d| d.as_ref().map(|d| d.text.clone()))).or_else(file);
    let to_line = Callback::new(move |line: usize| {
        show_view(true);
        if editing.get_untracked() {
            caret::go_to(line);
            typing();
        } else if let Some(text) = shown() {
            mark.set(Some(Mark { line, text }));
            place::show_mark();
            to_edit();
        }
    });
    let to_entry = Callback::new(move |entry: Option<ModelEntry>| {
        show_view(true);
        // The Summary counts the entries of the file: found there, then in the text edited.
        if let (Some(entry), Some(text)) = (entry, file()) {
            let of = text.clone();
            place::of_entry(&way, &text, &entry, move |line| {
                if let Some(line) = shown().and_then(|now| caret::line_now(&of, &now, line)) {
                    to_line.run(line);
                }
            });
        }
    });
    // The text the verdict is about: more may be typed before it is said.
    let judged = StoredValue::new(String::new());
    let run = move |write: bool| {
        let Some(d) = draft.get_untracked() else {
            return;
        };
        if busy.get_untracked() || (write && d.theirs.is_some()) {
            return;
        }
        let (text, hash) = (d.text, d.base);
        let p = s.project();
        busy.set(true);
        saving.set(write);
        leave.stay();
        let (sent, on_disk) = (drafts::mine(&p, &Of::Model), text.clone());
        judged.set_value(text.clone());
        clashed.set_value(false);
        let args = match write {
            true => json!({"content": text, "expected": hash}),
            // Of the text alone, whatever the file holds by now.
            false => json!({"content": text, "check": true}),
        };
        if write {
            s.model_sent();
            spawn_local(async move {
                let r = api::read(&p, "edit_model", args).await;
                s.waited();
                // More was typed meanwhile: it goes on, from the text just written.
                // Of another project, gone to meanwhile, nothing here is touched.
                let here = s.project() == p;
                let mut more = false;
                if r.is_ok() && here {
                    // What was asked until now may be from before the save; `again` reads anew.
                    seen.set_value(asked.get_value());
                    draft.try_update(|d| {
                        if let Some(d) = d.as_mut().filter(|d| d.text != on_disk) {
                            d.saved(on_disk);
                            more = true;
                        }
                    });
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
                        let mut t = match crate::edit::elsewhere() {
                            Some(p) if v["written"] == true => format!("{what} in {p}"),
                            _ => what.to_string(),
                        };
                        let access = st.model_saved();
                        if !access.is_empty() {
                            t = format!("{t} · {access}");
                        }
                        st.toast(t, false);
                        // Types and fields the forms offer come from the model.
                        st.model_changed();
                        drafts::saved(&p, &Of::Model, sent.as_ref());
                        if here && !more {
                            let _ = draft.try_set(None);
                            to_edit();
                        }
                        if here {
                            let _ = verdict.try_set(None);
                            let _ = restored.try_set(false);
                        }
                        again.update(|n| *n += 1);
                    }
                    _ if !here => {}
                    Err(e) if e.kind == "conflict" => {
                        let _ = verdict.try_set(Some((e.message, true)));
                        let _ = clashed.try_set_value(true);
                        typing();
                        fetch_raw(Box::new(move |t, h| {
                            follow(t, h);
                            // Chosen on before the file was read.
                            if clashed.try_get_value() != Some(true) {
                                return;
                            }
                            // The banner says it where the user has to choose.
                            let said = (!asks.try_get_untracked().unwrap_or(true))
                                .then(|| (REFUSED.to_string(), true));
                            let _ = verdict.try_set(said);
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
                // Of the text as it was sent.
                let same = |d: &Option<Edit>| d.as_ref().is_some_and(|d| d.text == on_disk);
                if draft.try_with_untracked(same) == Some(true) {
                    let _ = verdict.try_set(Some(checked(&r)));
                }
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
                summary::summary(structured, info, raw, to_entry, to_line)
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
                            {both::notices(draft, chosen)}
                            <div class="numbered">
                            {place::gutter(move || draft.with(|d| d.as_ref().map(|d| d.text.clone()).unwrap_or_default()))}
                            <textarea class="source" wrap="off" spellcheck="false" aria-label="tyr-model.yaml"
                                prop:value=move || draft.with(|d| d.as_ref().map(|d| tyr_core::diff::in_text_box(&d.text)).unwrap_or_default())
                                on:input=move |ev| {
                                    let t = event_target_value(&ev);
                                    draft.update(|d| if let Some(d) = d { d.typed(&t); });
                                    leave.stay();
                                    verdict.set(None);
                                    kept();
                                }
                                on:scroll=move |ev| place::follow_scroll(&ev)></textarea>
                            </div>
                            <div role="status" aria-live="polite">
                                {part(move || verdict.get().map(|(t, err)| match err {
                                    true => place::error(t, shown().filter(|t| *t == judged.get_value()), to_line),
                                    false => view! { <pre class="verdict">{crate::shell::said(&t)}</pre> }.into_any(),
                                }))}
                            </div>
                            <div class="actions">
                                <button prop:disabled=move || busy.get() aria-busy=move || (busy.get() && !saving.get()).to_string() on:click=move |_| run(false)
                                    title="Validate without writing: tyr model --check">{part(move || (busy.get() && !saving.get()).then(crate::icons::spinner))}"Check"</button>
                                <button class="primary" prop:disabled=move || busy.get() || asks.get() aria-busy=move || (busy.get() && saving.get()).to_string() on:click=move |_| run(true)
                                    title="Write it when it is a valid model (Ctrl+Enter)">{part(move || (busy.get() && saving.get()).then(crate::icons::spinner))}"Save"</button>
                                <button prop:disabled=move || busy.get() on:click=move |_| out() title="Drop your changes">"Cancel"</button>
                                {leave.note("")}
                            </div>
                            <p class="muted">"It is written only when the whole file is a valid model. When somebody else changes the file meanwhile, both changes are kept, or you choose."</p>
                        </div>
                    }.into_any()
                } else {
                    match raw.get() {
                        Some(Ok(v)) => place::reading(v["text"].as_str().unwrap_or("").to_string(), mark),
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
            doubts(&row),
            ["missing links may be in user (not available)"]
        );
        assert!(doubts(&json!({})).is_empty());
        let lacks =
            json!({"other_version": [{"project": "a/lib", "version": "v1", "copy": "lacks"}]});
        assert_eq!(
            doubts(&lacks),
            ["the copy of a/lib here is without version v1, which the model names"]
        );
        let copies =
            json!({"copies": 1, "copies_items": [{"id": "x", "key": "R-2", "title": "T"}]});
        let said = "not counted: R-2, its id is that of another item";
        assert_eq!(doubts(&copies), [said]);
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
        assert!(part("on:input=move", "on:scroll=move").contains("kept();"));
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

    /// <tyr-item id="edbf29dd-dbb0-4002-8103-e1a686c04535" type="unittest">
    /// Whoever brings the file as it is now, the project's change or a refused save, has it
    /// followed by the text being edited; not another project's file, nor a read asked before
    /// one already followed or before a save. A refused save writes nothing by itself.
    /// <tyr-link type="verifies" target="e7e9e35f-4f97-4b39-9ea1-54efe54e0585"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_file_is_followed_in_order() {
        let src = include_str!("model.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        let part = |from: &str, to: &str| {
            let s = &src[src.find(from).unwrap_or_else(|| panic!("{from}"))..];
            &s[..s.find(to).unwrap()]
        };
        let refused = part("e.kind == \"conflict\"", "Err(e) => {");
        assert!(refused.contains("fetch_raw(") && refused.contains("follow(t, h);"));
        assert!(!refused.contains("run(") && !refused.contains("edit_model"));
        let change = part("let (p, n) = came.get_value();", "\n    });");
        assert!(change.contains("p == project.get() && n > seen.get_value()"));
        assert!(change.contains("follow(t, h);"));
        let fetched = part("let fetch_raw = move", "\n    };");
        assert!(fetched.contains("let n = ask();") && fetched.contains("n.max(*s)"));
        assert!(fetched.contains("s.project() == p"));
        let saved = part("if r.is_ok() && here {", "d.saved(on_disk)");
        assert!(saved.contains("seen.set_value(asked.get_value());"));
    }
}
