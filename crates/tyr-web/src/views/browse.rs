//! Browse: the focused item with the items it links to and those that link to it, its text
//! editor, and the page a new item is written on.

use super::*;

/// A Browse card of a linked item that is not in this project.
fn other_card(l: &Value, served: &[String]) -> AnyView {
    let s = store();
    let name = name_of(&l["item"]);
    let name = if name == "?" {
        l["target"]
            .as_str()
            .unwrap_or("?")
            .chars()
            .take(8)
            .collect()
    } else {
        name
    };
    let ty = l["type"].as_str().unwrap_or("").to_string();
    match link_place(l, served, &s.project()) {
        Place::Served(p) => {
            let title = l["item"]["title"].as_str().unwrap_or("").to_string();
            let to = crate::shell::other_route(&p, &name);
            view! {
                <button class="card ext" title=format!("In project {p}") on:click=move |_| s.go(to.clone())>
                    <div class="card-head"><span class="key">{name}</span><span class="ltype">{ty}</span>{icon(Icon::External)}</div>
                    <div class="card-title">{title}</div>
                </button>
            }
            .into_any()
        }
        place => {
            let why = match place {
                Place::Unavailable(p) => format!("in {p}, not available"),
                _ => "missing".to_string(),
            };
            let tip = why.clone();
            view! {
                <div class="card ext inert" title=tip>
                    <div class="card-head"><span class="key">{name}</span><span class="ltype">{ty}</span>{icon(Icon::External)}</div>
                    <div class="card-title muted">{why}</div>
                </div>
            }
            .into_any()
        }
    }
}

/// The page of an item that a new one is asked for from, with the form below its text.
fn new_item_page() -> AnyView {
    let s = store();
    let id = crate::itemize::page_of().unwrap_or_default();
    view! {
        <div class="browse">
            <article class="item-page">
                {part(move || match s.index.with(|x| x.find(&id).cloned()) {
                    Some(row) => item_body(&row, None),
                    None => view! { <p class="muted">"The item was deleted meanwhile."</p> }.into_any(),
                })}
                <div class="form-slot">{crate::itemize::form_body()}</div>
            </article>
        </div>
    }
    .into_any()
}

/// Browse with the text editor on `row`'s text, or on its Markdown field (ADR 0027).
fn editor_page(row: &Row, field: Option<String>) -> AnyView {
    let s = store();
    let name = name_now(row);
    let what = (field.as_ref()).map_or("Editing the text as written".to_string(), |f| {
        format!("Editing {f}")
    });
    let close = if field.is_some() {
        Callback::new(move |()| s.field_edit.set(None))
    } else {
        Callback::new(move |()| s.text_edit.set(None))
    };
    view! {
        <div class="browse">
            <article class="item-page">
                <div class="item-meta"><span class="key">{part(move || name.get())}</span><span class="type">{row.ty.clone()}</span><span class="muted">{what}</span></div>
                {crate::edit::text_editor_read(row, field, move || close.run(()))}
            </article>
        </div>
    }
    .into_any()
}

pub(super) fn browse() -> AnyView {
    let s = store();
    // An editor on another item than the focused one closes (its draft is kept): it does
    // not open again on its own when that item is focused again. Not while leaving Browse.
    let focused = crate::effects::memo(move || {
        let item = s.route.with(|r| r.item.clone());
        item.and_then(|i| s.index.with_untracked(|x| x.find(&i).map(|r| r.id.clone())))
    });
    crate::effects::effect(move || {
        let f = focused.get();
        if s.route.with_untracked(|r| r.persp != Persp::Browse) {
            return;
        }
        if s.text_edit.with_untracked(|e| e.is_some() && *e != f) {
            s.text_edit.set(None);
        }
        if s.field_edit
            .with_untracked(|e| e.as_ref().is_some_and(|(i, _)| Some(i) != f.as_ref()))
        {
            s.field_edit.set(None);
        }
    });
    let item = crate::effects::memo(move || s.route.with(|r| r.item.clone()));
    // The focused item's editor: its id, and the Markdown field edited, if not its text.
    // Deleted meanwhile, the item keeps its editor and what is typed, for copying, while the
    // address names it: the item found last, by the address's name for it.
    let found = StoredValue::new((String::new(), String::new()));
    let editing = crate::effects::memo(move || {
        let item = item.get()?;
        let id = s.index.with(|x| x.find(&item).map(|r| r.id.clone()));
        let id = match id {
            Some(id) => {
                found.set_value((item, id.clone()));
                id
            }
            None => found.with_value(|(i, id)| (*i == item).then(|| id.clone()))?,
        };
        let field = s
            .field_edit
            .with(|e| (e.as_ref().filter(|(i, _)| *i == id)).map(|(_, f)| f.clone()));
        let text = s.text_edit.with(|e| e.as_ref() == Some(&id));
        (text || field.is_some()).then_some((id, field))
    });
    // Built once too: the form follows the project by itself.
    let split = crate::effects::memo(move || item.with(|i| crate::splitting::is_of(i.as_deref())));
    crate::effects::effect(move || {
        let i = item.get();
        if s.route.with_untracked(|r| r.persp == Persp::Browse) {
            crate::splitting::page_is_of(i.as_deref());
        }
    });
    view! {
        {crate::itemize::unfinished()}
        {part(move || {
            if split.get() {
                return crate::splitting::page();
            }
            // The editor is built once: changes to the project reach it through its own
            // signals (the conflict banner), a key changed meanwhile through its heading.
            if let Some((id, field)) = editing.get()
                && let Some(row) = s.index.with_untracked(|x| x.find(&id).cloned())
            {
                return editor_page(&row, field);
            }
            let item = item.get();
            // The form of a new item after or downstream of this one: built once, below the
            // item's text, so that a change to the project takes nothing typed away. The
            // item may be gone meanwhile.
            if crate::itemize::on_page(item.as_deref()) {
                return new_item_page();
            }
            let Some(row) = item.and_then(|i| s.index.with(|x| x.find(&i).cloned())) else {
                return overview();
            };
            // A new item just made has the keyboard.
            request_animation_frame(crate::itemize::settle);
            let (up, down) = s.index.with(|idx| {
                let up: Vec<(Row, String)> = row.links.iter().filter(|l| !idx.down_types.contains(&l.ty))
                    .filter_map(|l| idx.to(l).map(|i| (idx.rows[i].clone(), l.ty.clone())))
                    .chain(idx.rows.iter().filter_map(|r| r.links.iter().find(|l| idx.leads_to(l, &row) && idx.down_types.contains(&l.ty)).map(|l| (r.clone(), l.ty.clone()))))
                    .collect();
                let ext: Vec<(String, String)> = row.links.iter().filter(|l| idx.to(l).is_none() && !idx.down_types.contains(&l.ty)).map(|l| {
                    // Named by project and short id until the item pane gives its key.
                    let short = &l.target[..8.min(l.target.len())];
                    (l.project.as_ref().map_or_else(|| short.to_string(), |p| format!("{p}:{short}")), l.ty.clone())
                }).collect();
                let down: Vec<(Row, String)> = idx.rows.iter().filter_map(|r| r.links.iter().find(|l| idx.leads_to(l, &row) && !idx.down_types.contains(&l.ty)).map(|l| (r.clone(), l.ty.clone())))
                    .chain(row.links.iter().filter(|l| idx.down_types.contains(&l.ty)).filter_map(|l| idx.to(l).map(|i| (idx.rows[i].clone(), l.ty.clone()))))
                    .collect();
                ((up, ext), down)
            });
            let ((up, ext), down) = (up, down);
            // Links to items not in this project, as the item pane read them (`show`
            // names their project); until it has, as the links are written. Read in their
            // own closures: the answer redraws the lanes' cards, not the item.
            let id = row.id.clone();
            // None: waiting; Some(None): the item pane could not read it.
            let others = crate::effects::memo(move || {
                let served = s.hello.with(|h| h.as_ref().map(|h| h.projects.iter().map(|p| p.id.clone()).collect::<Vec<_>>()).unwrap_or_default());
                let home = s.project();
                s.shown.with(|v| {
                    v.as_ref().filter(|v| v["id"] == id.as_str()).map(|v| {
                        if v.get("error").is_some() {
                            return None;
                        }
                        let all: Vec<Value> = (v["links_out"].as_array().into_iter())
                            .chain(v["links_in"].as_array())
                            .flatten()
                            .filter(|l| link_place(l, &served, &home) != Place::Here)
                            .cloned()
                            .collect();
                        Some(all.into_iter().partition::<Vec<Value>, _>(|l| l["direction"] == "up"))
                    })
                })
            });
            let failed = move || others.with(|o| matches!(o, Some(None)));
            let lane = move |up: bool| {
                move || others.with(|o| o.clone().flatten().map(|(u, d)| if up { u } else { d }))
            };
            let (n_up, n_down) = (up.len(), down.len());
            let (up_none, down_none) = (up.is_empty(), down.is_empty());
            let (ext_up, ext_down) = (lane(true), lane(false));
            let (ext_up2, ext_down2) = (lane(true), lane(false));
            let n_ext = ext.len();
            view! {
                <div class="browse">
                    <section class="lane up" aria-label="Upstream">
                        <h3>{icon(Icon::Up)}"Upstream"<span class="count">{part(move || n_up + ext_up2().map_or(n_ext, |e| e.len()))}</span></h3>
                        {up.iter().map(|(r, l)| card(r, Some(l.clone()))).collect_view()}
                        {part(move || match ext_up() {
                            Some(e) => {
                                let served = s.served_ids();
                                let none = up_none && e.is_empty();
                                view! {
                                    {e.iter().map(|l| other_card(l, &served)).collect_view()}
                                    {none.then(|| view! { <p class="muted">"Nothing above it."</p> })}
                                }.into_any()
                            }
                            None => {
                                let none = up_none && ext.is_empty();
                                view! {
                                    {ext.iter().map(|(k, l)| {
                                        // Where it is comes with the item pane's answer.
                                        let what = if failed() { "In another project, or missing" } else { "Loading…" };
                                        view! { <div class="card ext inert" title=what><div class="card-head"><span class="key">{k.clone()}</span><span class="ltype">{l.clone()}</span>{icon(Icon::External)}</div><div class="card-title muted">{(!failed()).then(crate::icons::spinner)}{what}</div></div> }
                                    }).collect_view()}
                                    {none.then(|| view! { <p class="muted">"Nothing above it."</p> })}
                                }.into_any()
                            }
                        })}
                    </section>
                    <article class="item-page" class:obsolete=row.obsolete>
                        {{
                            // Edit text at the item's top right, beside its key line,
                            // above its title and text, whatever fields wrap beside it.
                            let own = OwnId::of_row(&row);
                            let draft = crate::drafts::load(&s.project(), &crate::drafts::Of::Text(row.id.clone())).is_some();
                            let edit = Some(if crate::edit::writable() { view! {
                                <button id="edit-text" class="sm edit-text" aria-keyshortcuts="e" on:click=move |_| crate::edit::open_text_editor(&own) title="Edit the item's text as written (e)">{icon(Icon::Pencil)}{if draft { "Edit text (unsaved draft)" } else { "Edit text" }}</button>
                            }.into_any() } else { crate::edit::read_only_badge() });
                            item_body(&row, edit)
                        }}
                    </article>
                    <section class="lane down" aria-label="Downstream">
                        <h3>{icon(Icon::Down)}"Downstream"<span class="count">{part(move || n_down + ext_down2().map_or(0, |e| e.len()))}</span></h3>
                        {down.iter().map(|(r, l)| card(r, Some(l.clone()))).collect_view()}
                        {part(move || {
                            let e = ext_down().unwrap_or_default();
                            let served = s.served_ids();
                            let none = down_none && e.is_empty();
                            view! {
                                {e.iter().map(|l| other_card(l, &served)).collect_view()}
                                {none.then(|| view! { <p class="muted">"Nothing below it."</p> })}
                            }
                        })}
                    </section>
                </div>
            }.into_any()
        })}
    }
    .into_any()
}
