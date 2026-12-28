//! What Review shows beside its list: the code of the item judged and its target, in the
//! core's parts, order and words ([`tyr_core::api::review::card`]), as the TUI does.

use tyr_core::api::review::card::{Beside, Changed, Field, FieldNow, Judged, Other, Part, Target};

use super::*;

/// What changed in the target, of its diff's answer `d`: whether its text did, and the names
/// of the fields that did. `None` without a comparison.
pub fn changed_in(d: &Value) -> Option<(bool, Vec<String>)> {
    let i = d["items"].get(0)?;
    let fields = (i["fields"].as_array().into_iter().flatten())
        .filter_map(|f| f["name"].as_str().map(str::to_string));
    Some((!i["text"].is_null(), fields.collect()))
}

/// The parts of the target `j`, named `name`, for a link of type `ty`.
pub fn parts_of(
    j: &Judged,
    name: &str,
    ty: &str,
    changed: Option<&(bool, Vec<String>)>,
) -> Vec<Part> {
    let fields: Vec<Field> = j.fields.iter().map(FieldNow::field).collect();
    let names: Vec<&str> = (changed.iter())
        .flat_map(|(_, f)| f.iter().map(String::as_str))
        .collect();
    let others: Vec<&str> = j.beside.types.iter().map(String::as_str).collect();
    let target = Target {
        name,
        changed: changed.map(|(text, _)| Changed {
            text: *text,
            fields: &names,
        }),
        text: !j.text.trim().is_empty(),
        fields: &fields,
        others: &others,
    };
    tyr_core::api::review::card::parts(&target, ty)
}

/// The target of link `l` as it was read with what is marked (`j`), less what its diff `d`
/// shows above it already; without one (`Null`), whole.
pub(super) fn target_whole(l: &Value, j: &Judged, d: &Value) -> AnyView {
    let changed = changed_in(d);
    let of = |v: &Value| v.as_str().unwrap_or("").to_string();
    let id = of(&l["target"]["id"]);
    let parts = parts_of(j, &name_of(&l["target"]), &of(&l["type"]), changed.as_ref());
    let head = changed.is_none().then(|| {
        view! {
            <div class="item-meta"><span class="type">{j.item_type.clone()}</span></div>
            <h1 class="item-title">{j.title.clone()}</h1>
        }
    });
    let parts = (parts.into_iter())
        .filter_map(|p| match p {
            // The diff, drawn above.
            Part::Changed => None,
            Part::Now {
                heading,
                text,
                fields,
            } => Some(
                view! {
                    <section class="now">
                        <h4>{heading}</h4>
                        {text.then(|| text_now(&j.text, &id))}
                        <div class="now-fields">
                            {fields.iter().map(|&k| field_now(&j.fields[k], changed.is_none(), &id)).collect_view()}
                        </div>
                    </section>
                }
                .into_any(),
            ),
            Part::Others {
                heading,
                links,
                more,
            } => Some(others_now(heading, &links, more, &j.beside)),
        })
        .collect_view();
    view! { {head}{parts} }.into_any()
}

/// A Markdown text as the diffs show theirs (`v`): as it reads, or as written.
fn written_or_read(text: &str, read: impl Fn(&str) -> String + Send + 'static) -> AnyView {
    let s = store();
    let text = text.to_string();
    (move || {
        if s.diff_rich.get() {
            view! { <div class="md" on:click=follow_refs inner_html=read(&text)></div> }.into_any()
        } else {
            view! { <div class="plain">{text.clone()}</div> }.into_any()
        }
    })
    .into_any()
}

fn text_now(text: &str, id: &str) -> AnyView {
    let id = id.to_string();
    written_or_read(text, move |t| markdown_read(t, true, Read::Item(&id)))
}

/// A field as it is now, a long one below its name; `plain`: in the model's plain words, as
/// written beside a diff, which has it so.
fn field_now(f: &FieldNow, plain: bool, id: &str) -> AnyView {
    let (name, text) = match plain {
        true => (&f.label, &f.shown),
        false => (&f.name, &f.text),
    };
    let sign = f.derived.then(|| icon(Icon::Sigma));
    let not = (!f.counts).then(|| {
        view! { <span class="muted">{format!("({})", tyr_core::api::review::NOT_COUNTED)}</span> }
    });
    let name = view! { <span class="muted" title=f.name.clone()>{name.clone()}{sign}</span> };
    if !f.long {
        let value = match *text == f.text {
            true => crate::edit::field_view(&f.value),
            false => view! { <span title=f.text.clone()>{text.clone()}</span> }.into_any(),
        };
        return view! { <span class="field">{name}{value}{not}</span> }.into_any();
    }
    let body = if f.markdown {
        let (id, field) = (id.to_string(), f.name.clone());
        written_or_read(text, move |t| {
            markdown_read(t, false, Read::Field(&id, &field))
        })
    } else {
        view! { <div class="plain">{text.clone()}</div> }.into_any()
    };
    view! { <section class="field-block"><h4 class="laid-name">{name}" "{not}</h4>{body}</section> }
        .into_any()
}

/// The other links to the target, each leading to the item it is written in. The end of a
/// row is free for more about the link.
fn others_now(heading: String, links: &[usize], more: Option<String>, b: &Beside) -> AnyView {
    let rows = (links.iter())
        .filter_map(|k| b.others.iter().find(|(n, _)| n == k))
        .map(|(_, o)| {
            view! {
                <li class="link inert">
                    <span class="ltype">{format!("{} ←", o.link_type)}</span>
                    {other_chip(o)}
                    <span class="ltitle" title=o.title.clone()>{o.title.clone()}</span>
                    <span class=format!("state {}", o.state)>{o.state.clone()}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="now">
            <h4>{heading}</h4>
            <ul class="links">{rows}</ul>
            {more.map(|m| view! { <p class="muted">{m}</p> })}
        </section>
    }
    .into_any()
}

fn other_chip(o: &Other) -> AnyView {
    let served = |p: &String| store().served_ids().contains(p);
    match &o.project {
        None => crate::shell::item_chip(o.name.clone(), o.title.clone()),
        Some(p) if served(p) => {
            // Its address names it without its project.
            let name = o.name.strip_prefix(&format!("{p}:")).unwrap_or(&o.id);
            let to = crate::shell::other_route(p, name);
            crate::shell::route_chip(o.name.clone(), o.title.clone(), to)
        }
        Some(_) => view! { <span class="chip inert">{o.name.clone()}</span> }.into_any(),
    }
}

/// The code below the comment of the item judged, in `file`, with where the rest of it is.
pub(super) fn code_below(b: &Beside, file: &str) -> Option<AnyView> {
    let c = b.code.as_ref()?;
    let mut whole = store().route.get_untracked();
    (whole.persp, whole.file) = (Persp::Document, Some(file.to_string()));
    let more = c.more_lines().map(|m| {
        let href = whole.url();
        view! {
            <a class="code-more" href=href on:click=move |ev| {
                if crate::shell::opens_elsewhere(&ev) { return; }
                ev.prevent_default();
                store().go(whole.clone());
            }>{format!("… {m} (2: the whole file)")}</a>
        }
    });
    Some(
        view! {
            <section class="now">
                <h4>{c.heading(file)}</h4>
                <pre class="code-below">{c.lines.join("\n")}</pre>
                {more}
            </section>
        }
        .into_any(),
    )
}
