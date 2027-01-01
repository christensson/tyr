//! Impact: what changed since a version and which items that reaches, the diff beside it.

use super::*;
use tyr_core::api::became::Became;
use tyr_core::api::history;

/// Impact's changed items in groups, as the TUI shows them (`Change::GROUPS`): now obsolete, in
/// force again, modified, added, removed, then those whose links' review fingerprints alone
/// changed; each with its heading and count.
pub fn impact_groups(changed: &[Value]) -> Vec<(String, Vec<Value>)> {
    (history::Change::GROUPS.into_iter())
        .map(|(g, became, title)| {
            let of = |c: &&Value| c["change"] == g.word() && became_of(c) == became;
            let list: Vec<Value> = changed.iter().filter(of).cloned().collect();
            (format!("{title} ({})", list.len()), list)
        })
        .collect()
}

/// What became of the changed item `c`: made obsolete, or put in force again.
pub(super) fn became_of(c: &Value) -> Option<Became> {
    Became::parse(c["became"].as_str())
}

/// What Impact chooses the row of `item` by, and asks its diff with: its id; a document's
/// name, which no item has.
pub fn row_id(item: &Value) -> String {
    match super::diff::is_document(item) {
        true => super::diff::document_name(item),
        false => item["id"].as_str().unwrap_or("").to_string(),
    }
}

/// Impact's changed items' ids ([`row_id`]) in the order its list shows them
/// (`impact_groups`), each with whether it is a document's.
pub fn impact_order(changed: &[Value]) -> Vec<(String, bool)> {
    (impact_groups(changed).into_iter())
        .flat_map(|(_, list)| list)
        .map(|c| (row_id(&c["item"]), super::diff::is_document(&c["item"])))
        .collect()
}

/// The focus as Impact's rows follow it: none while the document's row chosen at the focus
/// `at` stays chosen, which has no item to focus, and the focus is still that one.
pub fn focus_beside(at: Option<&Focus>, focus: Focus) -> Focus {
    match at {
        Some(f) if *f == focus => Focus::None,
        _ => focus,
    }
}

/// An item's id where the project's items are read, else the name as it is (the index
/// may still be another project's).
pub(super) fn id_here(name: &str) -> String {
    let s = store();
    if !s.index_here() {
        return name.to_string();
    }
    s.index.with_untracked(|i| {
        i.find(name)
            .map_or_else(|| name.to_string(), |r| r.id.clone())
    })
}

/// The row Impact chooses, given each row's item (`ids`), the item of the row chosen
/// (`pointed`, by id where the items are read) and the focus: none while that item, one an
/// agent pointed at, waits for its list (`waits`: another base is read), else `row_for`.
pub fn impact_row(
    ids: &[&str],
    pointed: Option<&str>,
    focus: &Focus,
    waits: bool,
) -> Option<(usize, bool)> {
    let at = pointed.and_then(|c| ids.iter().position(|i| *i == c));
    if at.is_none() && waits {
        return None;
    }
    row_for(ids, at, focus, None)
}

/// Whether the item an agent pointed at (`pick`, by id) is in none of the rows (`ids`) of
/// the list it waits for: the list is the one asked for last (`settled`), and the project's
/// items are read (the focus no longer pending), so that a row's id can be told.
pub fn impact_missed(ids: &[&str], pick: Option<&str>, focus: &Focus, settled: bool) -> bool {
    settled && !matches!(focus, Focus::Pending(_)) && pick.is_some_and(|p| !ids.contains(&p))
}

/// Whether the note about the item `missed` is over: the list (`ids`) holds it now, or the
/// focus went on to another item than the row chosen for it.
pub fn missed_stale(ids: &[&str], missed: &str, chosen: Option<&str>, focus: &Focus) -> bool {
    ids.contains(&missed)
        || matches!(focus, Focus::Id(f) if f != missed && chosen != Some(f.as_str()))
}

/// What Impact says of the item `name` an agent pointed at that is not in its list
/// (`any`: whether the list holds another).
pub fn impact_missed_note(name: &str, base: &str, any: bool) -> String {
    let since = if base.is_empty() {
        "the last commit"
    } else {
        base
    };
    let then = if any {
        "the first one is shown"
    } else {
        "there are none"
    };
    format!("{name} is not among the changes since {since}: {then}")
}

/// An item's name, `PROJECT:KEY` for one of another project: its key alone may be an item's
/// of this one.
pub fn whole_name(item: &Value) -> String {
    match item["project"].as_str() {
        Some(p) => format!("{p}:{}", name_of(item)),
        None => name_of(item),
    }
}

/// How the row of `v`, an affected or a changed item, is marked: its link waits for a review
/// (`suspect`, `unreviewed`), or was reviewed since the change.
pub fn row_mark(v: &Value) -> Option<String> {
    history::review_mark(v["review"].as_str(), v["reviewed"] == true).map(str::to_string)
}

fn mark(v: &Value) -> Option<AnyView> {
    let m = row_mark(v)?;
    // Reviewed since: as quiet as unreviewed.
    let class = v["review"].as_str().unwrap_or("unreviewed");
    Some(view! { <span class=format!("state {class}")>{m}</span> }.into_any())
}

/// What changed in the modified item `c`: `(text, fields)`; of a document the new values.
pub fn what_changed(c: &Value) -> Option<String> {
    if super::diff::is_document(&c["item"]) {
        let d = super::diff::document_change(c);
        return Some(d.words(c["change"] == "modified"));
    }
    let parts: Vec<String> = (c["parts"].as_array().into_iter().flatten())
        .filter_map(|p| p.as_str().map(str::to_string))
        .collect();
    let words = history::modified_words(
        &parts,
        c["affects"] != false,
        became_of(c),
        c["other_fields"] == true,
    );
    // The heading says what became of it.
    let words = history::below_heading(&words, became_of(c));
    (c["change"] == "modified" && !words.is_empty()).then(|| format!("({words})"))
}

/// The line below the affected items, or in their place: how many more changed themselves.
pub fn themselves(v: &Value) -> Option<String> {
    let n = v["also_changed"].as_u64().filter(|n| *n > 0)?;
    let none = v["affected"].as_array().is_none_or(Vec::is_empty);
    Some(history::also_changed_line(n as usize, none))
}

/// The items a change reaches, `title` over them, and `also` below; neither, no title. One of
/// another project says which.
fn reached(title: &'static str, list: Vec<Value>, also: Option<String>) -> Option<AnyView> {
    let n = list.len();
    let row = |a: Value| {
        let item = &a["item"];
        let via = format!(
            "via {} ({})",
            a["via"].as_str().unwrap_or(""),
            a["link"].as_str().unwrap_or("")
        );
        // By id: its key may be an item's of this project too. Another project's with the
        // project: one copied from this project has the same ids.
        let id = item["id"].as_str().unwrap_or("");
        let id = match item["project"].as_str() {
            Some(p) => format!("{p}:{id}"),
            None => id.to_string(),
        };
        let title = item["title"].as_str().unwrap_or("").to_string();
        let mark = mark(&a);
        view! {
            <li on:click=move |_| if selecting() { store().focus_row(&id) }>
                {item_chip(whole_name(item), title.clone())}
                <span class="ltitle">{title}</span>
                <span class="muted">{via}</span>
                {mark}
            </li>
        }
    };
    (n > 0 || also.is_some()).then(|| {
        view! {
            <h3>{format!("{title} ({n})")}</h3>
            <ul class="queue">{list.into_iter().map(row).collect_view()}</ul>
            {also.map(|a| view! { <p class="muted">{a}</p> })}
        }
        .into_any()
    })
}

/// How the row of `r`, which refers to modified items, reads: the item's title, or the line
/// of a document, and what it refers to.
pub fn refers_words(r: &Value) -> (String, String) {
    let to: Vec<&str> = (r["to"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let title = match r["item"].is_object() {
        true => r["item"]["title"].as_str().unwrap_or("").to_string(),
        false => format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]),
    };
    (title, format!("ref → {}", to.join(", ")))
}

/// What refers to a modified item and is not affected by it; nothing, no title. A line of a
/// document's text opens the document.
fn refers(list: Vec<Value>) -> Option<AnyView> {
    let n = list.len();
    let row = |r: Value| {
        let (title, to) = refers_words(&r);
        let file = r["file"].as_str().unwrap_or("").to_string();
        let item = r.get("item").filter(|i| i.is_object());
        let id = item.and_then(|i| i["id"].as_str().map(str::to_string));
        let chip = item.map(|i| item_chip(whole_name(i), title.clone()));
        let go = move |_| {
            if !selecting() {
                return;
            }
            match &id {
                Some(id) => store().focus_row(id),
                None => store().open_file(file.clone()),
            }
        };
        view! {
            <li on:click=go>{chip}<span class="ltitle">{title}</span><span class="muted">{to}</span></li>
        }
    };
    (n > 0).then(|| {
        view! {
            <h3>{format!("Refer to a change ({n})")}</h3>
            <ul class="queue">{list.into_iter().map(row).collect_view()}</ul>
        }
        .into_any()
    })
}

/// The other projects a change reaches: "Reaches demo/cust-a (2 items), demo/cust-b (1
/// item)".
pub fn reaches(v: &Value) -> Option<String> {
    let parts: Vec<String> = (v["reaches"].as_array().into_iter().flatten())
        .map(|r| {
            let n = r["items"].as_u64().unwrap_or(0);
            let s = if n == 1 { "" } else { "s" };
            format!("{} ({n} item{s})", r["project"].as_str().unwrap_or(""))
        })
        .collect();
    (!parts.is_empty()).then(|| format!("Reaches {}", parts.join(", ")))
}

/// What changed beside the items, a line each, as the TUI says it.
pub fn beside_items(v: &Value) -> Vec<String> {
    let tests: Vec<&str> = (v["test_code_changed"].as_array().into_iter().flatten())
        .filter_map(|i| i["key"].as_str().or(i["short_id"].as_str()))
        .collect();
    let name = |k: &str| v[k].as_str().unwrap_or_default();
    let model = (v["model_changed"] == true)
        .then(|| history::model_changed_words(name("base"), name("head")));
    let files = super::diff::outside(v);
    (model.into_iter().chain(files))
        .chain(history::test_code_words(&tests))
        .collect()
}

pub(super) fn impact() -> AnyView {
    let s = store();
    // The version compared with, as the address has it (back, forward, a bookmark); not once
    // the address has gone on to another perspective.
    let in_address = move |r: &crate::state::Route| {
        (r.persp == Persp::Impact).then(|| r.base.clone().unwrap_or_default())
    };
    let first = s.route.with_untracked(in_address).unwrap_or_default();
    let base = RwSignal::new(first.clone());
    let typed = RwSignal::new(first);
    crate::effects::effect(move || {
        if let Some(b) = s.route.with(in_address)
            && base.with_untracked(|now| *now != b)
        {
            typed.set(b.clone());
            base.set(b);
        }
    });
    // Another version to compare with ends the read of the one before.
    let about = move || s.route.with(|r| format!("{} {}", r.project, base.get()));
    let res = crate::effects::resource_for(about, move || {
        let p = s.route.with(|r| r.project.clone());
        let b = base.get();
        let asked = (b.clone(), s.rev.get(), s.vcs_rev.get());
        async move {
            let args = if b.is_empty() {
                json!({})
            } else {
                json!({"base": b})
            };
            // With its project and what it was asked for: the answer kept while another is
            // read may be another's.
            let r = api::read(&p, "impact", args).await;
            (p, asked, r)
        }
    });
    // The answer for the project shown.
    let shown = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    let here = move || {
        (res.get())
            .filter(|(p, _, _)| shown.with(|s| s == p))
            .map(|(_, _, r)| r)
    };
    let chosen = RwSignal::new(None::<String>);
    // The focus a document's row was chosen beside (`focus_beside`).
    let beside = RwSignal::new(None::<Focus>);
    // The item an agent pointed at, with its project, until its list is read; and, when
    // that list does not hold it, its id and what to say, until the user chooses.
    let pick = RwSignal::new(None::<(String, String)>);
    let missed = RwSignal::new(None::<(String, String)>);
    let by_user = move || {
        pick.set(None);
        missed.set(None);
    };
    // A row chosen by the user: an item takes the focus, a document leaves it.
    let choose = move |id: String, document: bool| {
        if document {
            beside.set(Some(untrack(focus)));
        } else {
            beside.set(None);
            s.focus_row(&id);
        }
        chosen.set(Some(id));
        by_user();
    };
    crate::effects::effect(move || {
        shown.track();
        missed.set(None);
    });
    // An item's changes an agent pointed at: that item, since that base.
    crate::effects::effect(move || {
        if let Some(Pick::Change { item, base: b }) = s.pick.get() {
            s.pick.set(None);
            let b = b.unwrap_or_default();
            typed.set(b.clone());
            base.set(b);
            s.focus_row(&item);
            // Rows are chosen by id.
            chosen.set(Some(id_here(&item)));
            beside.set(None);
            missed.set(None);
            pick.set(Some((s.route.with_untracked(|r| r.project.clone()), item)));
        }
    });
    // The changed item focused, else the first, chosen (`row_for`).
    crate::effects::effect(move || {
        let Some(Ok(v)) = here() else { return };
        let changed = v["changed"].as_array().cloned().unwrap_or_default();
        let ids: Vec<String> = changed
            .iter()
            .map(|c| match super::diff::is_document(&c["item"]) {
                true => row_id(&c["item"]),
                false => id_here(&row_id(&c["item"])),
            })
            .collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let at = focus();
        let focus = beside.with_untracked(|b| focus_beside(b.as_ref(), at.clone()));
        // The row chosen, by id: an agent may have pointed at an item by its name before
        // the project's items were read.
        let pointed = chosen.with_untracked(|c| c.as_deref().map(id_here));
        let waits = (pick.get())
            .filter(|(p, _)| shown.with_untracked(|s| s == p))
            .map(|(_, item)| id_here(&item));
        let now = (
            base.get_untracked(),
            s.rev.get_untracked(),
            s.vcs_rev.get_untracked(),
        );
        let settled = res.with_untracked(|r| r.as_ref().is_some_and(|(_, asked, _)| *asked == now));
        let gone = impact_missed(&ids, waits.as_deref(), &focus, settled);
        let mut waiting = waits.is_some();
        if let Some((id, _)) = missed.get_untracked()
            && missed_stale(&ids, &id, chosen.get_untracked().as_deref(), &focus)
        {
            missed.set(None);
        }
        if let Some(id) = waits.filter(|_| gone) {
            let name = s
                .index
                .with_untracked(|i| i.find(&id).map_or_else(|| id.clone(), |r| r.name()));
            let note = impact_missed_note(&name, &now.0, !ids.is_empty());
            missed.set(Some((id, note)));
            chosen.set(None);
        }
        if settled && !matches!(focus, Focus::Pending(_)) && pick.with_untracked(Option::is_some) {
            pick.set(None);
            waiting = false;
        }
        // Not in the list: nothing to wait for, so the first row.
        let pointed = pointed.filter(|_| !gone);
        if let Some((k, take)) = impact_row(&ids, pointed.as_deref(), &focus, waiting) {
            if chosen.with_untracked(|c| c.as_deref() != Some(ids[k])) {
                chosen.set(Some(ids[k].to_string()));
            }
            let document = super::diff::is_document(&changed[k]["item"]);
            beside.set(document.then_some(at));
            if take && !document {
                s.follow_row(ids[k]);
            }
        }
    });
    // j k ↑ ↓ choose the next changed item or the one before, in the order shown, as a
    // click on its row does.
    steps_list(Persp::Impact, move |down| {
        let ids: Vec<(String, bool)> = res
            .try_with_untracked(|r| match r {
                Some((p, _, Ok(v))) if shown.with_untracked(|s| s == p) => {
                    impact_order(v["changed"].as_array().map_or(&[][..], Vec::as_slice))
                }
                _ => Vec::new(),
            })
            .unwrap_or_default();
        // By id: an agent may have pointed at an item by its key before the items were read.
        let at = chosen
            .try_get_untracked()
            .flatten()
            .map(|c| id_here(&c))
            .and_then(|c| ids.iter().position(|(i, _)| *i == c));
        let Some(k) = stepped(ids.len(), at, down) else {
            return false;
        };
        let (id, document) = ids[k].clone();
        choose(id, document);
        scroll_active("impact-list");
        true
    });
    // Read again also with the same base.
    let compare = move |b: String| {
        base.set(b.clone());
        let mut r = s.route.get_untracked();
        r.base = Some(b).filter(|b| !b.is_empty());
        s.go(r);
    };
    // No row chosen yet as the address's item waits for the project's items.
    let waiting = Signal::derive(move || {
        chosen.with(Option::is_none) && matches!(focus(), Focus::Pending(_))
    });
    let args = Signal::derive(move || {
        chosen.get().map(|id| {
            let b = base.get();
            if b.is_empty() {
                json!({"item": id})
            } else {
                json!({"item": id, "base": b})
            }
        })
    });
    view! {
        <div class="split" style=crate::panes::Share::Impact.style()>
            <div class="pad list-pane" id="impact-list" tabindex="0" role="region" aria-label="Changes">
                <form class="base" on:submit=move |ev| { ev.prevent_default(); by_user(); compare(typed.get_untracked().trim().to_string()); }>
                    <label>"Changes since "<input type="text" placeholder="HEAD (a branch, tag or commit)" prop:value=move || typed.get() on:input=move |ev| typed.set(event_target_value(&ev))/></label>
                    <button type="submit" class="sm">"Compare"</button>
                </form>
                {part(move || match here() {
                    None => crate::shell::loading_block("Loading…"),
                    Some(Err(e)) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                    Some(Ok(v)) => {
                        let changed = v["changed"].as_array().cloned().unwrap_or_default();
                        let affected = v["affected"].as_array().cloned().unwrap_or_default();
                        let upstream = v["upstream"].as_array().cloned().unwrap_or_default();
                        let notes = v["notes"].as_array().cloned().unwrap_or_default();
                        view! {
                            <h2>{format!("Impact: changes since {}", v["base"].as_str().unwrap_or("HEAD"))}</h2>
                            {part(move || missed.get().map(|(_, m)| view! { <p class="muted" role="status">{m}</p> }))}
                            {changed.is_empty().then(|| view! { <p class="muted">"No item changed. What a change of an item would reach stands under Downstream in Browse."</p> })}
                            {impact_groups(&changed).into_iter().map(|(title, list)| {
                                (!list.is_empty()).then(|| view! {
                                    <h3>{title}</h3>
                                    <ul class="queue">{list.into_iter().map(|c| {
                                        let id = row_id(&c["item"]);
                                        let id2 = id.clone();
                                        let document = super::diff::is_document(&c["item"]);
                                        let chip = match document {
                                            true => super::diff::changed_chip(&c["item"]),
                                            false => item_chip(whole_name(&c["item"]), c["item"]["title"].as_str().unwrap_or("").to_string()),
                                        };
                                        view! { <li class:active=move || chosen.get().as_deref() == Some(id2.as_str()) on:click=move |_| choose(id.clone(), document)>
                                            {chip}
                                            <span class="ltitle">{c["item"]["title"].as_str().unwrap_or("").to_string()}</span>
                                            {super::diff::prose_words(&c, false).or_else(|| what_changed(&c)).map(|p| { let whole = p.clone(); view! { <span class="muted" title=whole>{p}</span> } })}
                                            {mark(&c)}
                                        </li> }
                                    }).collect_view()}</ul>
                                })
                            }).collect_view()}
                            {reaches(&v).map(|r| view! { <p>{r}</p> })}
                            {reached("Affected downstream", affected, themselves(&v))}
                            {reached("Upstream, linked to a change", upstream, None)}
                            {refers(v["refers"].as_array().cloned().unwrap_or_default())}
                            {beside_items(&v).into_iter().map(|l| view! { <p>{crate::shell::said(&l)}</p> }).collect_view()}
                            {notes.into_iter().map(|n| view! { <p class="muted">{n.as_str().unwrap_or("").to_string()}</p> }).collect_view()}
                        }.into_any()
                    }
                })}
            </div>
            <crate::panes::ShareSplitter which=crate::panes::Share::Impact/>
            <div class="pad diff-pane" tabindex="0" role="region" aria-label="Diff">{diff_panel_with(args, by_revision(), waiting, |_, _| None)}</div>
        </div>
    }
    .into_any()
}
