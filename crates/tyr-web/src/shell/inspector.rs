//! The item pane: an item's problems, results, fields, links, actions and references.

use super::*;
use crate::drafts::Of;
use crate::pictures::Images;
use tyr_core::api::check::shown;

/// The item inspector: what `tyr show` gives, read as the TUI reads it.
#[component]
pub(super) fn Inspector() -> impl IntoView {
    let s = store();
    // Fetched again when the item, an item linking to it or its document changed, not on
    // every change of the project: an open form keeps what the user typed.
    // What the address names and the id it had when it was read: a key may change while a
    // form of the item is open, which is not the item gone. No id of another project's item,
    // which one of this project may have too.
    let read = StoredValue::new((String::new(), String::new()));
    let was = move |item: &str| read.with_value(|(i, id)| (i == item).then(|| id.clone()));
    let signature = crate::effects::memo(move || {
        let item = s.route.with(|r| r.item.clone())?;
        s.index.with(|i| {
            let row = (i.find(&item)).or_else(|| i.find(&was(&item)?));
            let at = |f: &str| s.file_revs.with_value(|v| v.get(f).copied());
            Some(changes_with(i, row, at, || s.rev.get()))
        })
    });
    // Another item chosen ends the read of the one before.
    let about = move || {
        s.route.with(|r| {
            let item = r.item.as_deref().unwrap_or_default();
            format!("{} {item}", r.project)
        })
    };
    let shown = crate::effects::resource_for(about, move || {
        let item = s.route.with(|r| r.item.clone());
        let p = s.route.with(|r| r.project.clone());
        let _ = signature.get();
        async move {
            match item {
                Some(i) => {
                    let mut r = api::read(&p, "show", json!({"item": i})).await;
                    if is_gone(&r)
                        && let Some(id) = was(&i).filter(|id| untrack(|| has_form(id)))
                    {
                        r = api::read(&p, "show", json!({"item": id})).await;
                    }
                    if let Ok(v) = &r {
                        Images::of_show(&p, v).answered().await;
                    }
                    if let (Ok(v), true) =
                        (&r, s.route.with_untracked(|r| r.item.as_ref() == Some(&i)))
                    {
                        read.set_value((i, own_id(v)));
                    }
                    Some(r)
                }
                None => None,
            }
        }
    });
    // Shared with Browse (its links to other projects); an answer that failed is kept as
    // such, so that Browse stops waiting for it.
    crate::effects::effect(move || {
        let v = match shown.get() {
            Some(Some(Ok(v))) => {
                s.remember(&v);
                Some(v)
            }
            Some(Some(Err(e))) => s.route.with_untracked(|r| r.item.clone()).map(|i| {
                let id = s
                    .index
                    .with_untracked(|x| x.find(&i).map_or(i, |r| r.id.clone()));
                json!({"id": id, "error": e.message})
            }),
            _ => None,
        };
        s.shown.set(v);
    });
    // What else the body is drawn by: the model, and which projects can be read and
    // written. Every write moves its project's revision in `hello`, so the body itself
    // tracks nothing: an open form keeps what is typed in it.
    let served = crate::effects::memo(move || {
        s.hello.with(|h| {
            (h.iter().flat_map(|h| &h.projects))
                .map(|p| format!("{} {} {}\n", p.id, p.readonly, p.unavailable.is_some()))
                .collect::<String>()
        })
    });
    // The item as read last, and what the body is built for: the item, its type and the
    // above. The body follows the item itself; built again, it would take the caret, and
    // the next letters would be shortcuts. One deleted meanwhile stays while a form of it
    // is open.
    let now = Memo::new(move |prev: Option<&Value>| match shown.get() {
        Some(Some(Ok(v))) => v,
        _ => prev.cloned().unwrap_or_default(),
    });
    let gone = crate::effects::memo(move || shown.get().flatten().is_some_and(|r| is_gone(&r)));
    let what = Memo::new(move |prev: Option<&Shows>| match shown.get() {
        None => Shows::Nothing(true),
        Some(None) => Shows::Nothing(false),
        Some(Some(Err(e))) => match prev {
            // The item the address names, by whichever key.
            Some(Shows::Item { id, .. })
                if s.route
                    .with(|r| r.item.as_ref().and_then(|i| was(i)).as_ref() == Some(id))
                    && has_form(id) =>
            {
                prev.cloned().unwrap_or(Shows::Nothing(true))
            }
            _ => Shows::Failed(e.message),
        },
        Some(Some(Ok(v))) => Shows::Item {
            id: v["id"].as_str().unwrap_or("").to_string(),
            project: v["project"].as_str().map(str::to_string),
            of: format!("{}\n{}", v["type"], served.get()),
            model: s.model.get(),
        },
    });
    // The forms of an item left are closed, their drafts kept.
    let left = StoredValue::new((String::new(), None));
    crate::effects::effect(move || {
        let item = what.with(|w| match w {
            Shows::Item { id, project, .. } => (id.clone(), project.clone()),
            _ => Default::default(),
        });
        let before = left.get_value();
        if before != item {
            crate::edit::leave_forms(&before.0);
            left.set_value(item);
        }
    });
    view! {
        <aside class="inspector" id="inspector" aria-label="Item" class:closed=move || !crate::panes::is_open(Pane::Inspector)
            class:drawer=move || crate::panes::is_drawer(Pane::Inspector)>
            {crate::panes::rail(Pane::Inspector)}
            {crate::panes::close_button(Pane::Inspector)}
            {part(move || match what.get() {
                Shows::Nothing(true) => view! { <p class="muted pad">{loading("Loading…")}</p> }.into_any(),
                Shows::Nothing(false) => empty_state(Icon::Browse, "No item selected", "Click one in the tree, or press Ctrl K to go to one.").into_any(),
                Shows::Failed(e) => view! { <div class="pad"><p class="error-text">{said(&e)}</p></div> }.into_any(),
                Shows::Item { id, .. } => {
                    crate::keyboard::keep(".inspector .edit-form", false);
                    untrack(|| inspector_body(id, now, gone))
                }
            })}
        </aside>
    }
}

/// What the item pane shows, as far as its body is built again for it.
#[derive(Clone, PartialEq)]
enum Shows {
    /// Nothing yet (`true`), or no item is selected.
    Nothing(bool),
    Failed(String),
    Item {
        id: String,
        /// Another one than the project shown, which may hold an item of the same id.
        project: Option<String>,
        /// Its type, and the projects served.
        of: String,
        model: Value,
    },
}

/// The id of the item `v` of the project shown; empty for another project's.
pub(super) fn own_id(v: &Value) -> String {
    let id = v["id"].as_str().filter(|_| v["project"].is_null());
    id.unwrap_or_default().to_string()
}

/// What changes with the item shown, whose row in the index `row` is; `at`: the revision of a
/// file, `rev`: the project's.
pub(super) fn changes_with(
    i: &crate::state::Index,
    row: Option<&crate::state::Row>,
    at: impl Fn(&str) -> Option<u64>,
    rev: impl FnOnce() -> u64,
) -> String {
    let Some(row) = row else {
        // Another project's item: a change of it, or of a link to it here, is a new revision of
        // this project too.
        return rev().to_string();
    };
    // Moved, or its document given other fields: neither changes its hash.
    let at = [at(&row.file), at("")];
    let mut sig = format!("{} {} {at:?} ", row.hash, row.file);
    for r in &i.rows {
        if r.links.iter().any(|l| l.target == row.id) {
            sig.push_str(&r.hash);
        }
    }
    sig
}

/// Whether an answer says that there is no such item; any other error says nothing of it.
fn is_gone(r: &Result<Value, api::ApiError>) -> bool {
    r.as_ref().is_err_and(|e| e.kind == "not-found")
}

/// Whether a form of the item `id` is open in the pane.
fn has_form(id: &str) -> bool {
    let id = id.to_string();
    crate::edit::form_open(&Of::Fields(id.clone()))
        || crate::pointing::is_open(&id)
        || crate::edit::form_open(&Of::Link(id))
}

fn link_row(this: &Value, l: &Value) -> AnyView {
    let item = &l["item"];
    // A target that is not loaded (another project not available, or missing) is named
    // by the start of its id.
    let name = item["key"]
        .as_str()
        .or(item["short_id"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            l["target"]
                .as_str()
                .unwrap_or("?")
                .chars()
                .take(8)
                .collect()
        });
    let project = l["project"].as_str().map(str::to_string);
    let title = item["title"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| match &project {
            Some(p) => format!("in {p}, not available"),
            None => "missing".into(),
        });
    let ty = l["type"].as_str().unwrap_or("").to_string();
    let review = l["review"].as_str().map(str::to_string);
    let n = name.clone();
    let s = store();
    let ext = project.is_some();
    // An item of this project, or of another one served here, can be shown; one of a
    // project not available, or a missing one, not.
    let place = views::link_place(l, &s.served_ids(), &s.project());
    let to = match &place {
        views::Place::Served(p) => Some(other_route(p, &name)),
        _ => None,
    };
    let here = place == views::Place::Here;
    let goes = here || to.is_some();
    let tip = title.clone();
    let chip = match to.clone() {
        Some(r) => route_chip(name, title.clone(), r),
        None if here => item_chip(name, title.clone()),
        // Nowhere to go: named, not a link.
        None => view! { <span class="chip inert" title=title.clone()>{name}</span> }.into_any(),
    };
    // The whole row goes to the linked item; its controls do their own thing.
    view! {
        <li class="link" class:ext=ext class:inert=!goes on:click=move |_| if selecting() {
            match &to { Some(r) => s.go(r.clone()), None if here => s.focus(&n), None => {} }
        }>
            <span class="ltype">{ty}</span>
            {chip}
            <span class="ltitle" title=tip>
                {project.map(|p| view! { <span class="proj" title=format!("In project {p}")>{icon(Icon::External)}</span> })}
                {title}
            </span>
            {review.map(|r| review_badge(r, views::review_place(this, l, &available(), &s.project())))}
            {crate::pointing::button(this, l)}
            {crate::edit::unlink_button(this, l)}
        </li>
    }
    .into_any()
}

/// The ids of the served projects that are available (loaded).
fn available() -> Vec<String> {
    store().hello.with_untracked(|h| {
        (h.iter().flat_map(|h| &h.projects))
            .filter(|p| p.unavailable.is_none())
            .map(|p| p.id.clone())
            .collect()
    })
}

/// A link's review state (`suspect`, `unreviewed`), a link to the Review row where it is
/// reviewed (`views::review_place`): here, or in the project it is written in.
fn review_badge(state: String, to: Option<(crate::state::Route, crate::state::Pick)>) -> AnyView {
    let class = format!("state {state}");
    let Some((to, pick)) = to else {
        return view! { <span class=class>{state}</span> }.into_any();
    };
    let s = store();
    let title = if to.project == s.project() {
        "Open this link in Review (5)".to_string()
    } else {
        let name = (s.hello.with_untracked(|h| {
            h.as_ref().and_then(|h| {
                h.projects
                    .iter()
                    .find(|p| p.id == to.project)
                    .map(|p| p.name.clone())
            })
        }))
        .unwrap_or_else(|| to.project.clone());
        format!("Written in {name}: open it in Review there")
    };
    let href = to.url();
    view! {
        <a class=class href=href title=title on:click=move |ev| {
            ev.stop_propagation();
            if opens_elsewhere(&ev) { return; }
            ev.prevent_default();
            s.pick.set(Some(pick.clone()));
            s.go(to.clone());
        }>{state}</a>
    }
    .into_any()
}

/// The item's document, by its title with its own fields, as `show` gives it (`doc`);
/// nothing when the document has no fields.
fn doc_about(v: &Value) -> Option<AnyView> {
    let d = &v["doc"];
    let fields = d["fields"].as_object().filter(|f| !f.is_empty())?;
    let title = d["title"].as_str().unwrap_or("").to_string();
    // Named and valued as the model shows them (ADR 0037).
    let t = crate::edit::DOC_TYPE;
    let about = (fields.iter())
        .map(|(k, v)| {
            format!(
                "{}: {}",
                crate::words::name_text(t, k),
                crate::words::value_text(t, k, v)
            )
        })
        .collect::<Vec<_>>()
        .join("  ");
    Some(
        view! {
            <div class="insp-doc" title="The document's fields (set them in Document)">
                {icon(Icon::File)}<span class="dtitle">{title}</span><span class="muted">{about}</span>
            </div>
        }
        .into_any(),
    )
}

/// The body for the item `id`, built once: `now` is the item as read last, `gone` that it
/// was deleted meanwhile. What shows it is drawn again when it changes; its forms are not.
fn inspector_body(id: String, now: Memo<Value>, gone: Memo<bool>) -> AnyView {
    // Another item read has a body of its own: nothing of it comes in here.
    let v = Memo::new(move |prev: Option<&Value>| {
        now.with(|n| match prev {
            Some(p) if n["id"] != id.as_str() || n["project"] != p["project"] => p.clone(),
            _ => n.clone(),
        })
    });
    // A document is no item of a run.
    let results_of = {
        let doc = v.with_untracked(|v| v["type"] == tyr_core::model::DOC_TYPE);
        let id = v.with_untracked(|v| v["id"].as_str().unwrap_or("").to_string());
        let of = v.with_untracked(|v| v["project"].as_str().map(str::to_string));
        move || (!doc).then(|| crate::views::results::item::of_item(id, of))
    };
    let link_of = v.with_untracked(|v| v["id"].as_str().unwrap_or("").to_string());
    let referring = RwSignal::new(false);
    let asking = crate::edit::Asking::new();
    let gone = Signal::from(gone);
    view! {
        <div class="insp">
            {part(move || insp_head(v.get()))}
            {untrack(results_of)}
            {crate::edit::fields_editor(v.into(), gone)}
            <section>
                {part(move || v.with(|v| links_list(v, true)))}
                {crate::pointing::in_pane(link_of, gone)}
                {crate::edit::add_link(v.into(), gone)}
            </section>
            <section>{part(move || v.with(|v| links_list(v, false)))}</section>
            <section><h3>"Actions"</h3>
                {part(move || v.with(|v| crate::edit::item_actions(v, referring, asking)))}
                {crate::edit::refer_to(v.into(), referring)}
            </section>
            {part(move || v.with(references))}
        </div>
    }
    .into_any()
}

/// The links of `v` up or down, headed with how many.
fn links_list(v: &Value, up: bool) -> AnyView {
    let links: Vec<AnyView> = (v["links_out"].as_array().into_iter())
        .chain(v["links_in"].as_array())
        .flatten()
        .filter(|l| (l["direction"] == "up") == up)
        .map(|l| link_row(v, l))
        .collect();
    let (i, name) = match up {
        true => (Icon::Up, "Upstream"),
        false => (Icon::Down, "Downstream"),
    };
    view! {
        <h3>{icon(i)}{name}<span class="count">{links.len()}</span></h3>
        <ul class="links">{links}</ul>
    }
    .into_any()
}

/// The top of the pane: the item's key, title and place, what to do with its text, and its
/// problems.
fn insp_head(v: Value) -> AnyView {
    let s = store();
    let name = v["key"]
        .as_str()
        .or(v["short_id"].as_str())
        .unwrap_or("")
        .to_string();
    let id = v["id"].as_str().unwrap_or("").to_string();
    let title = v["title"].as_str().unwrap_or("").to_string();
    let ty = v["type"].as_str().unwrap_or("").to_string();
    let ty_pin = ty.clone();
    let file = v["file"].as_str().unwrap_or("").to_string();
    let line = v["line"].as_u64().unwrap_or(0);
    // What this project's index, check and pins say by an id is of its own items: another
    // project's may have the same one.
    let of = v["project"].as_str().map(str::to_string);
    let own = of.is_none();
    let (id_d, id_k) = (id.clone(), id.clone());
    let of_k = of.clone();
    let whole = of.as_ref().map(|p| format!("{p}:{name}"));
    let about = move |of: RwSignal<Vec<crate::state::Diag>>| -> Vec<crate::state::Diag> {
        // Another project's, which this one must cover, is named whole.
        if let Some(whole) = &whole {
            let is = |x: &&crate::state::Diag| x.of_another().as_ref() == Some(whole);
            return of.with(|d| d.iter().filter(is).cloned().collect());
        }
        // Named by key or short id: matched against the item's row.
        let Some(row) = s.index.with(|i| i.find(&id_d).cloned()) else {
            return Vec::new();
        };
        of.with(|d| d.iter().filter(|x| x.is_about(&row)).cloned().collect())
    };
    let (n1, id1) = (name.clone(), id.clone());
    // Where it is now: the pane is not read again when lines are written above the item, or
    // when it is moved. Another project's is where it was read.
    let read_at = (file.clone(), line);
    let row_id = own.then(|| id.clone());
    let where_ = crate::effects::memo(move || {
        let row = row_id.as_ref().and_then(|id| {
            s.index
                .with(|i| i.find(id).map(|r| (r.file.clone(), r.line as u64)))
        });
        row.unwrap_or_else(|| read_at.clone())
    });
    view! {
            <div class="insp-head">
                <div class="insp-key">
                    <span class="key">{name.clone()}</span>
                    <span class="type">{ty}</span>
                    {
                        // Marked obsolete: said, as the TUI says "(obsolete)".
                        let (id_o, there) = (id.clone(), v["obsolete"] == true);
                        move || (if own { s.index.with(|i| i.find(&id_o).is_some_and(|r| r.obsolete)) } else { there }).then(|| view! {
                            <span class="obsolete-tag" title="Marked obsolete (tyr obsolete); Bring back undoes it">"obsolete"</span>
                        })
                    }
                    {own.then(|| marks(&id))}
                    {
                        // Pin or unpin it (p): a document by its path.
                        let doc = (ty_pin == tyr_core::model::DOC_TYPE).then(|| file.clone());
                        let named = of.as_ref().map_or_else(|| id.clone(), |p| format!("{p}:{id}"));
                        let (id_p, doc_p) = (named.clone(), doc.clone());
                        let pinned = crate::effects::memo(move || crate::pins::is_pinned(&id_p, doc_p.as_deref()));
                        let id_t = named;
                        view! {
                            <button class="icon sm ghost pin-toggle" class:active=move || pinned.get()
                                aria-pressed=move || pinned.get().to_string() aria-label="Pinned"
                                title=move || if pinned.get() { "Unpin (p)" } else { "Pin (p)" }
                                on:click=move |_| crate::pins::toggle(&id_t, doc.as_deref())>
                                {part(move || icon(if pinned.get() { Icon::Unpin } else { Icon::Pin }))}
                            </button>
                        }
                    }
                </div>
                <h2 class="insp-title">{title}</h2>
                {
                    // Its document, with an address of its own (opens in a new tab too).
                    // Another project's in that project, whose document it is; named only, where
                    // that is not served.
                    let there = of.as_ref().map(|p| other_route(p, &id));
                    let goes = of.as_ref().is_none_or(|p| s.served_ids().contains(p));
                    let at = part(move || where_.with(|(f, l)| format!("{f}:{l}")));
                    let to = move || in_document(there.clone().unwrap_or_else(|| s.route.get()), where_.get().0);
                    let to2 = to.clone();
                    if !goes {
                        view! { <span class="where">{at}</span> }.into_any()
                    } else {
                    view! { <a class="where" href=move || to().url() title="Show it in its document" on:click=move |ev| {
                        if ev.ctrl_key() || ev.meta_key() || ev.shift_key() { return; }
                        ev.prevent_default();
                        s.go(to2());
                    }>{at}</a> }.into_any()
                    }
                }
                {doc_about(&v)}
            </div>
            <div class="actions">
                <button class="sm ghost" on:click=move |_| copy(&n1, "key") title="Copy the key (y)">{icon(Icon::Copy)}"Key"</button>
                <button class="sm ghost" on:click=move |_| copy(&id1, "id") title="Copy the id (Y)">{icon(Icon::Copy)}"Id"</button>
                {
                    // Its text, where the item is shown, else in Browse: an item of this
                    // project, not a document.
                    let id_e = id.clone();
                    let ours = crate::effects::memo(move || s.index.with(|i| i.find(&id_e).is_some()));
                    let (id_e, id_u) = (id.clone(), id.clone());
                    let unsaved = crate::effects::memo(move || crate::edit::unsaved_text(&id_u));
                    (own && crate::edit::writable() && ty_pin != tyr_core::model::DOC_TYPE).then(|| view! {
                        <Show when=move || ours.get()>
                            <button class="sm ghost" aria-keyshortcuts="e" on:click={let id = id_e.clone(); move |_| crate::edit::open_text_editor(&id)}
                                title="Edit the item's text as written: in place in Browse, Document and Search, else in Browse (e)">
                                {icon(Icon::Pencil)}{part(move || if unsaved.get() { "Edit text (unsaved draft)" } else { "Edit text" })}
                            </button>
                        </Show>
                    })
                }
            </div>
            // What only the strict check finds comes last, muted: no problems of the item. Before
            // it what is still missing and accepted, with the reason.
            {part(move || [(s.diags, "Problems"), (s.only_strict, shown::HEADING)].map(|(of, heading)| {
                let (diags, muted) = (about(of), of == s.only_strict);
                let known = muted.then(|| known_gaps_of(&id_k, of_k.as_deref()));
                let found = (!diags.is_empty()).then(|| view! {
                    <section class:only-strict=muted><h3>{heading}</h3><ul class="diags">
                        {diags.into_iter().map(|d| view! {
                            <li class=format!("diag {}", if muted { "" } else { d.severity.as_str() })>
                                <span class="sev">{(!muted).then(|| icon(if d.severity == "error" { Icon::Error } else { Icon::Warning }))}</span>
                                <span class="msg">{said(&d.message)}</span>
                                <span class="code">{d.code}</span>
                            </li>
                        }).collect_view()}
                    </ul></section>
                });
                view! { {known}{found} }
            }).into_iter().collect_view())}
    }
    .into_any()
}

/// `r` in Document, at `file`.
pub(super) fn in_document(r: crate::state::Route, file: String) -> crate::state::Route {
    crate::state::Route {
        persp: Persp::Document,
        file: Some(file),
        ..r
    }
}

/// What the item `id`, of project `of` if that is another one, lacks that the project knows and
/// accepts, and why.
fn known_gaps_of(id: &str, of: Option<&str>) -> AnyView {
    let said: Vec<String> = store().known_gaps.with(|g| {
        (g.iter())
            .filter(|g| {
                g.items
                    .iter()
                    .any(|m| m["id"] == id && m["project"].as_str() == of)
            })
            .map(crate::state::KnownGaps::said)
            .collect()
    });
    (!said.is_empty())
        .then(|| {
            view! {
                <section class="only-strict known-gaps"><h3>{shown::KNOWN_HEADING}</h3><ul class="diags">
                    {said.into_iter().map(|t| view! {
                        <li class="diag"><span class="sev"></span><span class="msg">{t}</span></li>
                    }).collect_view()}
                </ul></section>
            }
        })
        .into_any()
}

/// What `v` refers to, and what refers to it.
fn references(v: &Value) -> AnyView {
    let refs = v["refs"].as_array().cloned().unwrap_or_default();
    let by = v["referenced_by"].as_array().cloned().unwrap_or_default();
    let listed = v["listed_by"].as_array().cloned().unwrap_or_default();
    let s = store();
    view! {
            {(!refs.is_empty() || !by.is_empty() || !listed.is_empty()).then(|| view! {
                <section>
                    <h3>"References"</h3>
                    <ul class="links">
                        {refs.iter().map(|r| {
                            let n = r["item"]["key"].as_str().or(r["item"]["short_id"].as_str()).unwrap_or("?").to_string();
                            let t = r["item"]["title"].as_str().unwrap_or("").to_string();
                            let n2 = n.clone();
                            view! { <li class="link" on:click=move |_| if selecting() { s.focus(&n2) }><span class="ltype">"refers to"</span>{item_chip(n, t.clone())}<span class="ltitle" title=t.clone()>{t.clone()}</span></li> }
                        }).collect_view()}
                        {by.iter().map(|r| {
                            let at = format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]);
                            let item = r["item"]["key"].as_str().or(r["item"]["short_id"].as_str()).map(str::to_string);
                            let t = r["item"]["title"].as_str().unwrap_or("").to_string();
                            let n2 = item.clone();
                            view! { <li class="link" class:inert=n2.is_none() on:click=move |_| if let Some(n) = &n2 && selecting() { s.focus(n) }><span class="ltype">"referred by"</span>{item.map(|n| item_chip(n, t))}<span class="ltitle muted" title=at.clone()>{at.clone()}</span></li> }
                        }).collect_view()}
                        {listed.iter().map(|r| {
                            let at = format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]);
                            let q = r["q"].as_str().unwrap_or_default().to_string();
                            let tip = format!("{at} {q}");
                            view! { <li class="link inert"><span class="ltype">{if q.is_empty() { "listed in" } else { "queried in" }}</span><span class="ltitle muted" title=tip>{at}" "<code>{q}</code></span></li> }
                        }).collect_view()}
                    </ul>
                </section>
            })}
    }
    .into_any()
}
