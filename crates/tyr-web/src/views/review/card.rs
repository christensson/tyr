//! What Review shows beside its list: the code of the item judged and its target, in the
//! core's parts, order and words ([`tyr_core::api::review::card`]), as the TUI does.

use tyr_core::api::review::card::{
    Beside, Changed, Code, Field, FieldNow, Judged, Other, Part, Target,
};

use super::*;

/// The answer `v` of `ops/judged`. By hand: serde's reading of these five types is 16 KB of
/// the wasm. `None`: not that answer.
pub fn judged_of(v: &Value) -> Option<Judged> {
    let text = |v: &Value, n: &str| v[n].as_str().map(str::to_string);
    let number = |v: &Value| v.as_u64().map(|n| n as usize);
    let texts = |v: &Value| -> Option<Vec<String>> {
        (v.as_array()?.iter())
            .map(|t| t.as_str().map(str::to_string))
            .collect()
    };
    let field = |f: &Value| {
        Some(FieldNow {
            name: text(f, "name")?,
            label: text(f, "label")?,
            value: f.get("value")?.clone(),
            text: text(f, "text")?,
            shown: text(f, "shown")?,
            long: f["long"].as_bool()?,
            counts: f["counts"].as_bool()?,
            derived: f["derived"].as_bool()?,
            markdown: f["markdown"].as_bool()?,
        })
    };
    let other = |o: &Value| {
        let (at, o) = (number(&o[0])?, &o[1]);
        let other = Other {
            link_type: text(o, "link_type")?,
            id: text(o, "id")?,
            project: text(o, "project"),
            name: text(o, "name")?,
            title: text(o, "title")?,
            state: text(o, "state")?,
            recorded: text(o, "recorded"),
        };
        Some((at, other))
    };
    let b = &v["beside"];
    let code = match b.get("code") {
        None | Some(Value::Null) => None,
        Some(c) => Some(Code {
            line: number(&c["line"])?,
            lines: texts(&c["lines"])?,
            more: number(&c["more"])?,
        }),
    };
    Some(Judged {
        hash: text(v, "hash")?,
        item_read: text(v, "item_read").unwrap_or_default(),
        item_type: text(v, "type")?,
        title: text(v, "title")?,
        text: text(v, "text")?,
        fields: (v["fields"].as_array()?.iter())
            .map(field)
            .collect::<Option<_>>()?,
        beside: Beside {
            types: texts(&b["types"])?,
            others: (b["others"].as_array()?.iter())
                .map(other)
                .collect::<Option<_>>()?,
            code,
        },
    })
}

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
    // None: another project's target.
    let own = OwnId::of_item(&l["target"]);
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
                        {text.then(|| text_now(&j.text, own.as_ref()))}
                        <div class="now-fields">
                            {fields.iter().map(|&k| field_now(&j.fields[k], changed.is_none(), own.as_ref())).collect_view()}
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
    crate::effects::part(move || {
        if s.diff_rich.get() {
            view! { <div class="md" on:click=follow_refs inner_html=read(&text)></div> }.into_any()
        } else {
            view! { <div class="plain">{text.clone()}</div> }.into_any()
        }
    })
}

fn text_now(text: &str, own: Option<&OwnId>) -> AnyView {
    let own = own.cloned();
    written_or_read(text, move |t| {
        markdown_read(t, true, Read::item(own.as_ref().map(OwnId::as_str)), None)
    })
}

/// A field as it is now, a long one below its name; `plain`: in the model's plain words, as
/// written beside a diff, which has it so.
fn field_now(f: &FieldNow, plain: bool, own: Option<&OwnId>) -> AnyView {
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
        let (own, field) = (own.cloned(), f.name.clone());
        written_or_read(text, move |t| {
            let what = Read::field(own.as_ref().map(OwnId::as_str), &field);
            markdown_read(t, false, what, None)
        })
    } else {
        view! { <div class="plain">{text.clone()}</div> }.into_any()
    };
    view! { <section class="field-block"><h4 class="laid-name">{name}" "{not}</h4>{body}</section> }
        .into_any()
}

/// The other links to the target, each leading to the item it is written in; its state and the
/// commit that recorded its review end the row.
fn others_now(heading: String, links: &[usize], more: Option<String>, b: &Beside) -> AnyView {
    let rows = (links.iter())
        .filter_map(|k| b.others.iter().find(|(n, _)| n == k))
        .map(|(_, o)| {
            let end = o.recorded.as_deref().unwrap_or_default();
            link_row(
                &o.link_type,
                other_chip(o),
                o.title.clone(),
                Some((&o.state, end)),
            )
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

/// The chip of the item `name` of `project`, of this one without: of another it leads to
/// `there`, its name in that project, where that is served.
pub fn chip_of(project: Option<&str>, name: String, title: String, there: &str) -> AnyView {
    match project {
        None => crate::shell::item_chip(name, title),
        Some(p) if store().served_ids().iter().any(|s| s == p) => {
            crate::shell::route_chip(name, title, crate::shell::other_route(p, there))
        }
        Some(_) => view! { <span class="chip inert" title=title>{name}</span> }.into_any(),
    }
}

fn other_chip(o: &Other) -> AnyView {
    let project = o.project.as_deref();
    // Its address names it without its project.
    let there = project.and_then(|p| o.name.strip_prefix(p)?.strip_prefix(':'));
    let there = there.unwrap_or(&o.id);
    chip_of(project, o.name.clone(), o.title.clone(), there)
}

/// A link of type `ty` to the target, from the item of `chip`, with its state and what is said
/// of that.
pub fn link_row(ty: &str, chip: AnyView, title: String, state: Option<(&str, &str)>) -> AnyView {
    let state = state.map(|(s, more)| {
        let class = format!("state {s}");
        view! { <span class=class>{s.to_string()}</span><span class="muted">{more.to_string()}</span> }
            .into_any()
    });
    view! {
        <li class="link inert">
            <span class="ltype">{format!("{ty} ←")}</span>
            {chip}
            <span class="ltitle" title=title.clone()>{title.clone()}</span>
            {state}
        </li>
    }
    .into_any()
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
