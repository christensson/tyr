//! The form of [`super`]: items made of the text chosen, and a new item
//! ([`super::new_item`]).

use super::*;

/// The splits offered, the one taken, and the items it makes.
#[derive(Clone)]
struct Plan {
    offered: Vec<(Split, usize)>,
    now: Split,
    items: Vec<Planned>,
}

/// One item the form makes.
#[derive(Clone, Default)]
struct Planned {
    prose: String,
    line: u64,
    title: String,
    first: String,
    mark: Option<String>,
    /// Its text starts with a heading: that is its title.
    headed: bool,
}

fn planned(part: &Part, blocks: &[Block], words: &[String], split: Split) -> Vec<Planned> {
    let lines: Vec<&str> = part.text.lines().collect();
    itemize::proposals(&part.text, blocks, words, split)
        .into_iter()
        .map(|p| {
            let (a, b) = (&blocks[p.blocks.start], &blocks[p.blocks.end - 1]);
            let first = (lines[a.lines.start..b.lines.end].iter())
                .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                .map(|l| l.trim().chars().take(80).collect())
                .unwrap_or_default();
            Planned {
                prose: lines[a.lines.start..b.lines.end].join("\n"),
                line: part.line + a.lines.start as u64,
                title: p.title,
                first,
                mark: p.mark,
                headed: matches!(a.kind, BlockKind::Heading(_)),
            }
        })
        .collect()
}

/// The form right after the last chosen block, or where a new item goes: how to split the
/// text, or the place, title and text; the type, the required fields and links, the items it
/// makes and the command; Make (Create) writes them in one `create`.
pub(super) fn form_body() -> AnyView {
    let s = store();
    let state = st();
    let new = state.new.clone();
    let is_new = new.with_untracked(Option::is_some);
    let asked_for = match new.get_untracked() {
        // One item, of the text typed.
        Some(n) => {
            let part = Part {
                line: 0,
                text: String::new(),
                hash: None,
                blocks: Vec::new(),
            };
            Some((n.outline.file, part, Vec::new()))
        }
        None => untrack(chosen_part).map(|(c, part, blocks)| (c.file, part, blocks)),
    };
    let Some((doc_file, part, blocks)) = asked_for else {
        return ().into_any();
    };
    let model = StoredValue::new(s.model.get_untracked());
    let types = model.with_value(|m| types_for(m, &doc_file));
    if types.is_empty() {
        return view! { <div class="edit-form make-items" role="alert">{format!("No item type may be in {doc_file} (the model's files and paths)")}</div> }.into_any();
    }
    let file = StoredValue::new(doc_file);
    // The document's items, nearest first (above, then below): their ids and types. The type
    // is the nearest one's above, else the one most items of the document have.
    let (near, above) = DRAWN.with(|d| {
        let d = d.borrow();
        match new.get_untracked() {
            Some(n) => {
                let (ids, above) = n.near();
                let of = |id: &String| d.items.iter().find(|(i, _, _)| i == id);
                let near = ids.iter().filter_map(of);
                (
                    near.map(|(i, t, _)| (i.clone(), t.clone())).collect(),
                    above,
                )
            }
            None => {
                let k = d
                    .parts
                    .iter()
                    .position(|p| p.line == part.line)
                    .unwrap_or(0);
                nearest(&d.items, k)
            }
        }
    });
    let most = || {
        let count = |t: &String| near.iter().filter(|(_, x)| x == t).count();
        near.iter().map(|(_, t)| t).max_by_key(|t| count(t))
    };
    let start = (near.first().filter(|_| above).map(|(_, t)| t))
        .or_else(most)
        .filter(|t| types.iter().any(|(x, _)| x == *t))
        .cloned()
        .unwrap_or_else(|| types[0].0.clone());
    // The line above the item, for the key offered.
    let key_line = new.with_untracked(|n| n.as_ref().and_then(|n| n.line()));
    let key_line = (near.first().filter(|_| above))
        .and_then(|(id, _)| (s.index).with_untracked(|i| i.find(id).map(|r| r.line + 1)))
        .or(key_line);
    let nearest = StoredValue::new(near);
    // The answers outlive this view, as the title and text do: back from another
    // perspective, they are as they were.
    let ty = RwSignal::from(st().ty);
    // What the choice makes for the type and split, worked out where it is read (cheap
    // for a choice's few blocks; a memo of its own costs the wasm more).
    let hash = StoredValue::new(part.hash.clone());
    let split = RwSignal::new(None::<Split>);
    let chosen = StoredValue::new((part, blocks, types));
    let plan = move || -> Plan {
        if is_new {
            return Plan {
                offered: Vec::new(),
                now: Split::ALL[0],
                items: vec![Planned::default()],
            };
        }
        let t = ty.get();
        let s = split.get();
        chosen.with_value(|(part, blocks, types)| {
            let words = (types.iter().find(|(x, _)| *x == t))
                .map(|(_, w)| w.clone())
                .unwrap_or_default();
            let offered = itemize::splits(&part.text, blocks, &words);
            let now = s
                .filter(|s| offered.iter().any(|(x, _)| x == s))
                .unwrap_or_else(|| itemize::default_split(&part.text, blocks, &words, &offered));
            let items = planned(part, blocks, &words, now);
            Plan {
                offered,
                now,
                items,
            }
        })
    };
    let items = move || plan().items;
    // Values: a choice for all (nothing chosen), a key for all, others per item.
    let values = RwSignal::from(st().values);
    let per_item = RwSignal::from(st().per_item);
    let links = RwSignal::from(st().links);
    let busy = RwSignal::new(false);
    // A key refused because another item has it, and why.
    let refused = RwSignal::new(Refused::default());
    // The key offered: the next free one where the text is, `#` counting up for several.
    let key_for = move |f: &Asked| -> String {
        let items = items();
        let key = s.index.with_untracked(|i| {
            file.with_value(|file| {
                let at = At {
                    file,
                    line: match is_new {
                        true => key_line,
                        false => items.first().map(|p| p.line as usize),
                    },
                    ..Default::default()
                };
                model.with_value(|m| offered(i, m, &ty.get(), f, at, &refused.get()))
            })
        });
        match number_prefix(&key).filter(|_| items.len() > 1) {
            Some(p) => format!("{p}#"),
            None => key,
        }
    };
    // Each required link: what it may reach, and the target the nearest item of the type has
    // for it, first; without one nothing is chosen (a wrong trace is worse than a question).
    let link_choices = move |t: &str| -> Vec<LinkChoice> {
        let rules = model.with_value(|m| required_links(m, t));
        s.index
            .with_untracked(|i| nearest.with_value(|n| link_choices_in(i, n, t, rules)))
    };
    let model2 = s.model;
    let fields = crate::effects::memo(move || model2.with(|m| asked(m, &ty.get())));
    let types_names = move || -> Vec<String> {
        chosen.with_value(|(_, _, types)| types.iter().map(|(t, _)| t.clone()).collect())
    };
    // A type taken (the first, or chosen): its key offered, its choices unchosen, its
    // links' suggested targets.
    let take = move |t: String| {
        values.set(Vec::new());
        refused.set(Default::default());
        per_item.set(Vec::new());
        links.set(
            link_choices(&t)
                .into_iter()
                .filter_map(|l| Some((l.name, l.near?)))
                .collect(),
        );
        ty.set(t);
    };
    if ty.with_untracked(String::is_empty) {
        take(start);
    }
    // Kept as offered while the form is open, whatever others write: the key made is the
    // one shown.
    let keys = crate::effects::memo(move || {
        fields.with(|f| {
            (f.iter().filter(|f| f.unique && f.values.is_empty()))
                .map(|f| (f.name.clone(), key_for(f)))
                .collect::<Vec<_>>()
        })
    });
    let value_of = move |f: &Asked| {
        let typed = values
            .with(|v| (v.iter().find(|(n, _)| *n == f.name)).map(|(_, x)| x.trim().to_string()));
        match typed {
            Some(v) => v,
            None => keys.with(|k| {
                (k.iter().find(|(n, _)| *n == f.name)).map_or_else(String::new, |(_, x)| x.clone())
            }),
        }
    };
    let set_value = move |name: String, x: String| {
        values.update(|v| match v.iter_mut().find(|(n, _)| *n == name) {
            Some(e) => e.1 = x,
            None => v.push((name, x)),
        })
    };
    let item_value = move |k: usize, name: &str| {
        per_item.with_untracked(|p| {
            p.get(k)
                .and_then(|f| f.iter().find(|(n, _)| n == name))
                .map(|(_, x)| x.clone())
                .unwrap_or_default()
        })
    };
    let set_item_value = move |k: usize, name: String, x: String| {
        per_item.update(|p| {
            while p.len() <= k {
                p.push(Vec::new());
            }
            match p[k].iter_mut().find(|(n, _)| *n == name) {
                Some(e) => e.1 = x,
                None => p[k].push((name, x)),
            }
        })
    };
    // Every choice made and every required value given: Make waits for them (no default
    // is chosen for the user). The choices first, then the values each item needs.
    let missing = move || -> Vec<String> {
        let n = items().len();
        let t = ty.get();
        let mut out = Vec::new();
        if is_new {
            let state = st();
            if (state.new).with(|n| n.as_ref().is_some_and(|n| n.at.is_none())) {
                out.push("Place".to_string());
            }
            // A heading the text starts with is the title.
            let headed = state.text.with(|x| x.trim_start().starts_with('#'));
            if !headed && state.title.with(|x| x.trim().is_empty()) {
                out.push(crate::words::name_text(&t, "title"));
            }
        }
        let name = |f: &Asked| crate::words::name_text(&t, &f.name);
        fields.with(|f| {
            let chosen = (f.iter())
                .filter(|x| {
                    (!x.values.is_empty() || x.unique) && x.required && value_of(x).is_empty()
                })
                .map(name);
            let given = (f.iter())
                .filter(|x| x.values.is_empty() && !x.unique)
                .filter(|x| {
                    per_item.with(|p| {
                        (0..n).any(|k| {
                            (p.get(k).into_iter().flatten())
                                .find(|(m, _)| *m == x.name)
                                .is_none_or(|(_, v)| v.trim().is_empty())
                        })
                    })
                })
                .map(name);
            out.extend(chosen.chain(given));
        });
        // A link nothing can be chosen for yet is left to `check`.
        links.with(|given| {
            let unchosen = link_choices(&t)
                .into_iter()
                .filter(|l| !l.targets.is_empty() && !given.iter().any(|(n, _)| *n == l.name));
            out.extend(unchosen.map(|l| l.name));
        });
        out
    };
    let args = move || -> Value {
        let list = items();
        let n = list.len();
        let state = st();
        let all: Vec<String> = fields.with(|f| {
            (f.iter().filter(|x| !x.values.is_empty() || x.unique))
                .map(|x| (&x.name, value_of(x)))
                .filter(|(_, v)| !v.is_empty())
                .map(|(n, v)| format!("{n}={v}"))
                .collect()
        });
        let link: Vec<String> = links.with(|l| l.iter().map(|(n, t)| format!("{n}={t}")).collect());
        let one = |k: usize, it: &Planned| {
            let mut f = all.clone();
            per_item.with(|p| {
                for (name, x) in p.get(k).into_iter().flatten() {
                    if !x.is_empty() {
                        f.push(format!("{name}={x}"));
                    }
                }
            });
            let mut a = json!({"fields": f, "link": link});
            if !is_new {
                a["prose"] = json!(it.prose);
                a["line"] = json!(it.line);
            }
            let t = state.title.get();
            if n == 1 && !it.headed && !t.trim().is_empty() {
                a["title"] = json!(t.trim());
            }
            a
        };
        let mut a = match is_new {
            true => {
                let mut a = state
                    .new
                    .with(|n| n.as_ref().map(|n| n.args()))
                    .unwrap_or_default();
                let text = state.text.get();
                if !text.trim().is_empty() {
                    a["text"] = json!(text.trim_end());
                }
                a
            }
            false => json!({"file": file.get_value(), "expected": hash.get_value()}),
        };
        a["type"] = json!(ty.get());
        if n == 1 {
            let o = one(0, &list[0]);
            for (k, v) in o.as_object().into_iter().flatten() {
                a[k] = v.clone();
            }
        } else {
            a["items"] = list.iter().enumerate().map(|(k, it)| one(k, it)).collect();
        }
        a
    };
    let command = move || {
        let a = args();
        if let Some(items) = a["items"].as_array() {
            let (t, f) = (ty.get(), file.get_value());
            return format!(
                "tyr create {t} {f} --from items.json   ({} items)",
                items.len()
            );
        }
        let name = |id: &str| {
            s.index
                .with_untracked(|i| i.find(id).map_or_else(|| id.to_string(), |r| r.name()))
        };
        new_item::command(&a, &name)
    };
    let make = move || {
        if busy.get_untracked() || !missing().is_empty() || untrack(items).is_empty() {
            return;
        }
        busy.set(true);
        let file = file.get_value();
        st().said.set(String::new());
        let form = st().gone.get_untracked();
        let done = if is_new { "Created" } else { "Made" };
        write_in_form("create", args(), done, move |r| {
            busy.try_set(false);
            let v = match r {
                Ok(v) => v,
                // Taken since it was offered: the next free one is, the rest kept.
                Err(e) => {
                    // Gone meanwhile (another document): said as any other refusal.
                    if fields.try_get_untracked().is_none() {
                        store().toast(e.message, true);
                        return;
                    }
                    let taken = fields.with_untracked(|f| {
                        (f.iter().filter(|f| f.unique))
                            .map(|f| (f.name.clone(), untrack(|| value_of(f))))
                            .find(|(n, v)| says_taken(&e.message, n, v))
                    });
                    if let Some((name, v)) = taken {
                        values.update(|x| x.retain(|(n, _)| *n != name));
                        refused.set((v, e.message));
                        show_answer(format!("[data-value=\"{name}\"]"));
                    } else {
                        // The form as it is, saying why; the keyboard where it is about.
                        let title = is_new && e.message.contains("title");
                        let at = if title {
                            "[data-title]"
                        } else {
                            "[data-act=make]"
                        };
                        show_answer(at.to_string());
                        st().said.set(e.message);
                    }
                    return;
                }
            };
            let made: Vec<&Value> = match v["created"].as_array() {
                Some(a) => a.iter().collect(),
                None => vec![&v],
            };
            let ids: Vec<String> = made
                .iter()
                .filter_map(|x| x["id"].as_str().map(str::to_string))
                .collect();
            let names: Vec<String> = (made.iter())
                .map(|x| {
                    x["key"]
                        .as_str()
                        .or(x["short_id"].as_str())
                        .or(x["id"].as_str())
                        .unwrap_or("")
                        .to_string()
                })
                .collect();
            // Another form meanwhile stays, and so does what the user has gone on to.
            let here = fields.try_get_untracked().is_some();
            if st().gone.get_untracked() == form {
                let_go();
            }
            // An item just made is not in the index yet: focused by its key.
            if let Some(first) = names.first().filter(|_| here) {
                store().focus(first);
                st().landed.set(is_new);
            }
            if is_new {
                return;
            }
            // The document may have been drawn with them already (the change's event
            // came before this answer): that drawing counts as having shown them.
            let made = Made {
                file,
                ids,
                names,
                seen: false,
            };
            let made = DRAWN.with(|d| {
                let d = d.borrow();
                let drawn: Vec<String> = d.items.iter().map(|(i, _, _)| i.clone()).collect();
                still_made(made, &d.file, &drawn)
            });
            st().made.try_set(made);
        });
    };
    // Escape and Cancel with something typed ask once more.
    let armed = RwSignal::new(false);
    let close = move || {
        if typed() && !armed.get_untracked() {
            armed.set(true);
            into_view(".form-actions");
        } else {
            new_item::close_form();
        }
    };
    if is_new {
        new_item::follow_changes(file.get_value());
    }
    show_form(true);
    // What stays while the controls below are set again: another type takes nothing typed
    // away. The places are set again only when others are offered.
    let head = is_new.then(|| {
        let t = ty.get_untracked();
        let places = crate::effects::memo(|| {
            st().new.with(|n| n.as_ref().map(|n| (n.offered(), n.gone.clone())))
        });
        let place = move || places.get().map_or_else(String::new, |(o, gone)| place_row(&o, gone));
        let label = |n: &str| escape(&crate::words::name_text(&t, n));
        let state = st();
        let (title, text) = (state.title.get_untracked(), state.text.get_untracked());
        let types = types_names();
        let type_row = match types.len() {
            1 => String::new(),
            _ => type_row(&types, &t),
        };
        let html = format!(
            "{type_row}<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" class=\"wide\" data-title placeholder=\"What it requires, in a few words\" value=\"{}\"></label><label class=\"row tall\"><span class=\"label\">{}</span><textarea class=\"wide\" rows=\"4\" data-text placeholder=\"What it requires (Markdown). Empty: the type's template, to be replaced later\">{}</textarea></label>",
            label("title"), escape(&title), label("text"), escape(&text)
        );
        view! {
            <h4>{move || st().new.with(|n| n.as_ref().map(|n| n.title()))}</h4>
            <div inner_html=place></div>
            <div class="asked" inner_html=html></div>
        }
        .into_any()
    });
    // The form's controls as HTML, set again when the type or the split changes: a view
    // per control would cost the wasm dearly. Their answers come back by `data-*`.
    let controls = move || -> String {
        let t = ty.get();
        let p = plan();
        let f = fields.get();
        let mut h = String::new();
        if !is_new {
            h.push_str("<div class=\"row\"><span class=\"label\">Make</span><div class=\"seg\" role=\"group\" aria-label=\"How to split the text\">");
            for (sp, n) in &p.offered {
                let on = *sp == p.now;
                h.push_str(&format!(
                    "<button type=\"button\" data-split=\"{sp:?}\" aria-pressed=\"{on}\"{}>{} ({n})</button>",
                    if on { " class=\"active\"" } else { "" },
                    sp.label()
                ));
            }
            h.push_str("</div></div>");
            h.push_str(&type_row(&types_names(), &t));
        }
        if !is_new && p.items.len() == 1 && !p.items[0].headed {
            let first: String = p.items[0].title.chars().take(80).collect();
            h.push_str(&format!(
                "<label class=\"row\"><span class=\"label\">Title</span><input type=\"text\" data-title placeholder=\"None: the first line is the title\" value=\"{}\"><span class=\"muted hint\">“{}”</span></label>",
                escape(&st().title.get_untracked()), escape(&first)
            ));
        }
        for n in f.iter().filter(|n| !n.values.is_empty() || n.unique) {
            let (name, shown) = (
                escape(&n.name),
                escape(&crate::words::name_text(&t, &n.name)),
            );
            let now = untrack(|| value_of(n));
            if n.values.is_empty() {
                let none = if n.required { "" } else { " · empty: no key" };
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{shown}</span><input type=\"text\" data-value=\"{name}\" value=\"{}\"><span class=\"muted hint\">{} · # counts up{none}</span></label>",
                    escape(&now), escape(&n.hint)
                ));
                if let Some(why) = refused.with(|r| why_refused(r, &n.name).map(escape)) {
                    h.push_str(&format!("<p class=\"error-text\" role=\"alert\">{why}</p>"));
                }
            } else {
                let opts: String = (n.values.iter())
                    .map(|v| {
                        format!(
                            "<option value=\"{}\"{}>{}</option>",
                            escape(v),
                            if *v == now { " selected" } else { "" },
                            escape(&crate::words::value_text(&t, &n.name, &json!(v)))
                        )
                    })
                    .collect();
                let (unchosen, sel) = if now.is_empty() {
                    (" class=\"unchosen\"", " selected")
                } else {
                    ("", "")
                };
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{shown}</span><select required{unchosen} data-value=\"{name}\"><option value=\"\"{sel} disabled>Choose…</option>{opts}</select></label>"
                ));
            }
        }
        let chosen_links = links.get_untracked();
        for l in link_choices(&t) {
            let now = (chosen_links.iter().find(|(n, _)| *n == l.name)).map(|(_, v)| v);
            h.push_str(&link_row(&l, now.map(String::as_str)));
        }
        let asked: Vec<&str> = (f.iter())
            .filter(|n| n.values.is_empty() && !n.unique)
            .map(|n| n.name.as_str())
            .collect();
        if is_new {
            for a in &asked {
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" class=\"wide\" data-k=\"0\" data-item=\"{}\" value=\"{}\"></label>",
                    escape(&crate::words::name_text(&t, a)), escape(a), escape(&item_value(0, a))
                ));
            }
            return h;
        }
        h.push_str(
            "<table class=\"items-preview\"><thead><tr><th>#</th><th>Title</th><th>First line</th>",
        );
        for a in &asked {
            let shown = crate::words::name_text(&t, a);
            h.push_str(&format!("<th>{}</th>", escape(&shown)));
        }
        h.push_str("</tr></thead><tbody>");
        for (k, it) in p.items.iter().enumerate() {
            let shown = escape(&it.title);
            let mark = (it.mark.as_ref())
                .map(|m| format!("<span class=\"mark-warn\">{}</span>", escape(m)))
                .unwrap_or_default();
            h.push_str(&format!(
                "<tr><td>{}</td><td class=\"t\"><span class=\"t-text\" title=\"{shown}\">{shown}</span>{mark}</td><td class=\"muted\">{}</td>",
                k + 1, escape(&it.first)
            ));
            for a in &asked {
                h.push_str(&format!(
                    "<td><input type=\"text\" data-k=\"{k}\" data-item=\"{0}\" aria-label=\"{0} of item {1}\" value=\"{2}\"></td>",
                    escape(a), k + 1, escape(&item_value(k, a))
                ));
            }
            h.push_str("</tr>");
        }
        h.push_str("</tbody></table>");
        h
    };
    // An answer given in the controls.
    let given = move |ev: web_sys::Event| {
        let Some(e) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        // A field left after typing gives its value again: nothing new was answered.
        if ev.type_() == "change" && !e.is_instance_of::<web_sys::HtmlSelectElement>() {
            return;
        }
        let value = match (
            e.dyn_ref::<web_sys::HtmlInputElement>(),
            e.dyn_ref::<web_sys::HtmlSelectElement>(),
            e.dyn_ref::<web_sys::HtmlTextAreaElement>(),
        ) {
            (Some(i), _, _) => i.value(),
            (_, Some(s), _) => s.value(),
            (_, _, Some(t)) => t.value(),
            _ => return,
        };
        let state = st();
        armed.set(false);
        if state.said.with_untracked(|x| !x.is_empty()) {
            state.said.set(String::new());
        }
        if e.has_attribute("data-type") {
            take(value);
            return;
        }
        if e.has_attribute("data-place") {
            let _ = (e.class_list()).toggle_with_force("unchosen", value.is_empty());
            // Chosen again: no longer asked for.
            let row = e.closest("label").ok().flatten();
            if let Some(why) = row.and_then(|l| l.previous_element_sibling()) {
                why.remove();
            }
            state.new.update(|n| {
                if let (Some(n), Ok(k)) = (n, value.parse::<usize>()) {
                    n.at = n.offered().into_iter().nth(k).map(|(at, _)| at);
                }
            });
            return;
        }
        if e.has_attribute("data-title") {
            state.title.set(value);
            return;
        }
        if e.has_attribute("data-text") {
            state.text.set(value);
            return;
        }
        state.answered.set(true);
        if let (Some(k), Some(name)) = (
            e.get_attribute("data-k").and_then(|k| k.parse().ok()),
            e.get_attribute("data-item"),
        ) {
            set_item_value(k, name, value);
        } else if let Some(name) = e.get_attribute("data-value") {
            let _ = e
                .class_list()
                .toggle_with_force("unchosen", value.is_empty());
            // Why the key before was refused: not said of the one typed.
            let why = e.closest("label").ok().flatten();
            if let Some(why) = why.and_then(|l| l.next_element_sibling())
                && why.class_list().contains("error-text")
            {
                why.remove();
                refused.update_untracked(|r| *r = Default::default());
            }
            set_value(name, value);
        } else if let Some(name) = e.get_attribute("data-link") {
            let _ = (e.class_list()).toggle_with_force("unchosen", value.is_empty());
            links.update(|l| match l.iter_mut().find(|(x, _)| *x == name) {
                Some(x) => x.1 = value,
                None => l.push((name, value)),
            });
        }
    };
    view! {
        <div class="edit-form make-items" role="group" aria-label=move || {
                (st().new.with(|n| n.as_ref().map(|n| n.title())))
                    .unwrap_or_else(|| "Make items of the chosen text".to_string())
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" { ev.prevent_default(); ev.stop_propagation(); close(); }
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) { ev.prevent_default(); make(); }
            }
            on:click=move |ev| {
                if let Some(b) = target_with(&ev, "data-split") {
                    split.set(Split::ALL.into_iter().find(|x| format!("{x:?}") == b));
                }
            }
            on:input=given
            on:change=given>
            {head}
            <div class="asked" inner_html=controls></div>
            <pre class="cmd" hidden=move || st().new.with(|n| n.as_ref().is_some_and(|n| n.at.is_none()))>{command}</pre>
            {move || Some(st().said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text" role="alert">{e}</p> })}
            <div class="form-actions"
            on:click=move |ev| match target_with(&ev, "data-act").as_deref() {
                Some("make") => make(),
                Some("cancel") => close(),
                _ => {}
            }><span class="btns" inner_html=move || {
                let n = items().len();
                let m = missing();
                let ready = n > 0 && m.is_empty() && !busy.get();
                let label = match (is_new, n) {
                    (true, _) => "Create".to_string(),
                    (_, 1) => "Make 1 item".to_string(),
                    _ => format!("Make {n} items"),
                };
                let tip = match (m.is_empty(), is_new) {
                    (true, true) => "Create it (Ctrl+Enter)".to_string(),
                    (true, false) => "Make them (Ctrl+Enter)".to_string(),
                    _ => format!("Give {} first", m.join(", ")),
                };
                format!(
                    "<button type=\"button\" class=\"primary\" data-act=\"make\" aria-keyshortcuts=\"Control+Enter\" title=\"{}\"{}>{label}</button><button type=\"button\" data-act=\"cancel\">Cancel</button>",
                    escape(&tip), if ready { "" } else { " disabled" }
                )
            }></span>
            // Beside the buttons, which stay where they are under the pointer.
            <span role="status" class=move || if armed.get() { "notice" } else { "muted" }>{move || {
                let (n, m) = (items().len(), missing());
                if armed.get() {
                    "Escape or Cancel again drops what you typed".to_string()
                } else if n == 0 {
                    "Nothing to make: a heading alone stays the document's; choose the text under it too".to_string()
                } else if m.is_empty() {
                    String::new()
                } else if is_new {
                    format!("Give {} first", m.join(", "))
                } else {
                    format!("Give {} for every item", m.join(", "))
                }
            }}</span></div>
        </div>
    }
    .into_any()
}

/// The value of attribute `attr` on the element an event came from or the nearest
/// element around it that has one.
pub(super) fn target_with(ev: &web_sys::Event, attr: &str) -> Option<String> {
    let e = ev.target()?.dyn_into::<web_sys::Element>().ok()?;
    e.closest(&format!("[{attr}]")).ok()??.get_attribute(attr)
}

/// The document's items `items` (id, type, the number of prose parts before each) nearest
/// to prose part `k`, first those above it, and whether there is one.
fn nearest(items: &[(String, String, usize)], k: usize) -> (Vec<(String, String)>, bool) {
    let (above, below): (Vec<_>, Vec<_>) = items.iter().partition(|(_, _, at)| *at <= k);
    let first = !above.is_empty();
    let near = above.into_iter().rev().chain(below);
    (
        near.map(|(i, t, _)| (i.clone(), t.clone())).collect(),
        first,
    )
}

/// A link a new item needs: its type, the items it may reach (id, shown), and the one to
/// start on, if any.
#[derive(Debug, PartialEq)]
struct LinkChoice {
    name: String,
    targets: Vec<(String, String)>,
    near: Option<String>,
}

/// The link types an item of type `t` must have one of, with the types each may reach.
fn required_links(m: &Value, t: &str) -> Vec<(String, Vec<String>)> {
    let list = |v: &Value| -> Vec<String> {
        (v.as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    (m["links"].as_array().into_iter().flatten())
        .filter(|l| l["require_outgoing"].as_bool() == Some(true))
        .filter(|l| {
            let from = list(&l["from"]);
            from.is_empty() || from.iter().any(|f| f == t)
        })
        .map(|l| (l["name"].as_str().unwrap_or("").to_string(), list(&l["to"])))
        .collect()
}

/// What each of `rules` ([`required_links`]) may reach in `idx`. One is suggested, and
/// first, only where an item of type `t` in the document has it (`near`: the document's
/// items, nearest first).
fn link_choices_in(
    idx: &crate::state::Index,
    near: &[(String, String)],
    t: &str,
    rules: Vec<(String, Vec<String>)>,
) -> Vec<LinkChoice> {
    let choice = |(name, to): (String, Vec<String>)| {
        let mut targets: Vec<(String, String)> = (idx.rows.iter())
            .filter(|r| to.is_empty() || to.contains(&r.ty))
            .map(|r| {
                let title = r.title.clone().unwrap_or_default();
                (r.id.clone(), format!("{} {title}", r.name()))
            })
            .collect();
        let suggested = (near.iter().filter(|(_, x)| x == t))
            .filter_map(|(id, _)| idx.find(id))
            .flat_map(|r| {
                r.links
                    .iter()
                    .filter(|l| l.ty == name && l.project.is_none())
            })
            .find_map(|l| targets.iter().position(|(id, _)| *id == l.target));
        let near = suggested.map(|k| {
            let one = targets.remove(k);
            targets.insert(0, one);
            targets[0].0.clone()
        });
        LinkChoice {
            name,
            targets,
            near,
        }
    };
    rules.into_iter().map(choice).collect()
}

/// A required link's row: its targets, `now` chosen, or nothing yet.
fn link_row(l: &LinkChoice, now: Option<&str>) -> String {
    let name = escape(&l.name);
    if l.targets.is_empty() {
        return format!(
            "<p class=\"row\"><span class=\"label\">{name}</span><span class=\"muted\">no item to link to yet: link it later</span></p>"
        );
    }
    let mut opts = String::new();
    for (id, label) in &l.targets {
        opts.push_str(&format!(
            "<option value=\"{}\"{}>{}</option>",
            escape(id),
            if now == Some(id) { " selected" } else { "" },
            escape(label)
        ));
    }
    let (class, sel) = match now {
        None => (" class=\"unchosen\"", " selected"),
        Some(_) => ("", ""),
    };
    format!(
        "<label class=\"row\"><span class=\"label\">{name}</span><select required{class} data-link=\"{name}\"><option value=\"\"{sel} disabled>Choose…</option>{opts}</select></label>"
    )
}

/// The row with the item's type, `now` chosen, of `types`.
fn type_row(types: &[String], now: &str) -> String {
    let mut h =
        "<label class=\"row\"><span class=\"label\">Type</span><select data-type>".to_string();
    for x in types {
        let sel = if x == now { " selected" } else { "" };
        h.push_str(&format!("<option{sel}>{}</option>", escape(x)));
    }
    h.push_str("</select></label>");
    h
}

/// A new item's place: the `offered` ones to choose from (the first is where the form was
/// opened for), said when there is one; when the heading it was for is `gone`, that is said
/// and nothing is chosen.
fn place_row(offered: &[(new_item::Spot, String)], gone: Option<String>) -> String {
    let now = untrack(|| st().new.with(|n| n.as_ref().and_then(|n| n.at.clone())));
    let mut h = String::new();
    if let Some(g) = gone.filter(|_| now.is_none()) {
        h.push_str(&format!(
            "<p class=\"error-text\" role=\"alert\">The heading {} is no longer in the document: choose the place again</p>",
            escape(&g)
        ));
    }
    if let ([(_, words)], Some(_)) = (offered, &now) {
        h.push_str(&format!(
            "<p class=\"row\"><span class=\"label\">Place</span><span>{}</span></p>",
            escape(words)
        ));
        return h;
    }
    let mut opts = String::new();
    for (k, (at, words)) in offered.iter().enumerate() {
        opts.push_str(&format!(
            "<option value=\"{k}\"{}>{}</option>",
            if now.as_ref() == Some(at) {
                " selected"
            } else {
                ""
            },
            escape(words)
        ));
    }
    let (class, none) = match now {
        None => (
            " class=\"unchosen\"",
            "<option value=\"\" selected disabled>Choose…</option>",
        ),
        Some(_) => ("", ""),
    };
    h.push_str(&format!(
        "<label class=\"row\"><span class=\"label\">Place</span><select data-place{class}>{none}{opts}</select></label>"
    ));
    h
}

/// Bring the form into view once it is drawn; `opened`: with the keyboard in its first
/// control (a new item's title; else what still needs a choice first).
pub(super) fn show_form(opened: bool) {
    request_animation_frame(move || {
        let Some(f) = doc().and_then(|d| d.query_selector(".make-items").ok().flatten()) else {
            return;
        };
        let opts = web_sys::ScrollIntoViewOptions::new();
        opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
        f.scroll_into_view_with_scroll_into_view_options(&opts);
        // The first the selectors find, in their order.
        let find = |sel: &str| f.query_selector(sel).ok().flatten();
        let first = find(".wide[data-title]").or_else(|| match opened {
            true => find("select.unchosen, .seg button.active, select, input"),
            false => find("select, input"),
        });
        if let Some(e) = first.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = e.focus();
        }
    });
}

/// The form's element `sel` in view, once drawn: a form may be taller than the window.
pub(super) fn into_view(sel: &'static str) {
    request_animation_frame(move || {
        let e = doc().and_then(|d| {
            d.query_selector(&format!(".make-items {sel}"))
                .ok()
                .flatten()
        });
        if let Some(e) = e {
            let opts = web_sys::ScrollIntoViewOptions::new();
            opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
            e.scroll_into_view_with_scroll_into_view_options(&opts);
        }
    });
}

/// The keyboard to the form's control `sel`, once drawn.
fn show_answer(sel: String) {
    request_animation_frame(move || {
        let e = doc().and_then(|d| {
            d.query_selector(&format!(".make-items {sel}"))
                .ok()
                .flatten()
        });
        if let Some(e) = e.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = e.focus();
        }
    });
}

pub(super) fn first_line(s: &str) -> String {
    match s.lines().count() {
        0 | 1 => s.to_string(),
        _ => format!("{}…", s.lines().next().unwrap_or("")),
    }
}

/// `w` as one word for a shell.
pub(super) fn shell_word(w: &str) -> String {
    let plain = !w.is_empty()
        && w.chars()
            .all(|c| c.is_alphanumeric() || "-_./:=,+@%#".contains(c));
    match plain {
        true => w.to_string(),
        false => format!("'{}'", w.replace('\'', "'\\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="37c39d0c-733a-4038-ac7e-9270ebefa4a7" type="unittest">
    /// A required link starts on the target the nearest item of the type in the document has
    /// for it; without such an item, or none with that link, on nothing chosen, never on an
    /// unrelated item. One with nothing to link to says so instead of asking.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_required_link_is_suggested_or_asked() {
        use crate::state::{Index, Row, RowLink};
        let row = |id: &str, ty: &str, to: Option<&str>| Row {
            id: id.into(),
            key: Some(id.to_uppercase()),
            ty: ty.into(),
            title: Some("T".into()),
            file: "a.md".into(),
            line: 1,
            end_line: None,
            status: None,
            links: (to.into_iter())
                .map(|t| RowLink {
                    ty: "refines".into(),
                    target: t.into(),
                    project: None,
                })
                .collect(),
            hash: String::new(),
            obsolete: false,
            names: Vec::new(),
        };
        let rows = vec![
            row("s1", "sys", None),
            row("s2", "sys", None),
            row("r1", "req", Some("s1")),
            row("r2", "req", Some("s2")),
            row("r3", "req", None),
        ];
        let idx = Index::new(rows, Default::default(), 1);
        let m = json!({"links": [
            {"name": "refines", "from": ["req"], "to": ["sys"], "require_outgoing": true},
            {"name": "about", "from": ["req"], "to": ["plan"], "require_outgoing": true},
            {"name": "relates", "from": [], "to": []}
        ]});
        assert!(required_links(&m, "sys").is_empty());
        let near = |ids: &[(&str, &str)]| -> LinkChoice {
            let near: Vec<(String, String)> = ids
                .iter()
                .map(|(i, t)| (i.to_string(), t.to_string()))
                .collect();
            let mut c = link_choices_in(&idx, &near, "req", required_links(&m, "req"));
            assert_eq!((c.len(), c[1].targets.len()), (2, 0));
            assert!(link_row(&c[1], None).contains("no item to link to yet"));
            c.remove(0)
        };
        let c = near(&[("s1", "sys"), ("r3", "req"), ("r2", "req"), ("r1", "req")]);
        assert_eq!(c.near.as_deref(), Some("s2"));
        assert_eq!(c.targets[0], ("s2".to_string(), "S2 T".to_string()));
        assert!(!link_row(&c, c.near.as_deref()).contains("unchosen"));
        for none in [near(&[]), near(&[("r3", "req")]), near(&[("s1", "sys")])] {
            assert_eq!((none.near.as_deref(), none.targets.len()), (None, 2));
            let row = link_row(&none, None);
            assert!(
                row.contains("unchosen") && row.contains("selected disabled>Choose…"),
                "{row}"
            );
        }
        // Above first, the last one of them nearest; then below.
        let items =
            [("a", 0), ("b", 1), ("c", 2)].map(|(i, k)| (i.to_string(), "req".to_string(), k));
        let (n, above) = nearest(&items, 1);
        let ids: Vec<&str> = n.iter().map(|(i, _)| i.as_str()).collect();
        assert_eq!((ids, above), (vec!["b", "a", "c"], true));
        assert!(!nearest(&items[2..], 0).1);
    }

    /// <tyr-item id="3372fb46-1385-45ee-a341-b7c1dbe914f2" type="unittest">
    /// Nothing typed in the form goes without a word: Escape and Cancel both close through
    /// one question, another form or editor of the text asks first whether the form is in the
    /// way, the document is not read again while it is open, and a refused write is said in
    /// the form.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_typed_is_kept() {
        let code = include_str!("form.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let choosing = include_str!("../itemize.rs");
        let close = &code[code.find("let close = move || {").unwrap()..];
        let close = &close[..close.find("};").unwrap()];
        assert!(
            close.contains("typed() && !armed.get_untracked()"),
            "{close}"
        );
        assert_eq!(code.matches("close();").count(), 1);
        assert!(code.contains("Some(\"cancel\") => close(),"));
        let choose = &choosing[choosing.find("fn choose(").unwrap()..];
        assert!(choose[..choose.find("\n}\n").unwrap()].contains("if in_the_way()"));
        assert!(code.contains("write_in_form(\"create\""));
        // Leaving a field is no new answer: it neither takes the question back nor the reason.
        let given = &code[code.find("let given = move").unwrap()..];
        assert!(
            given.find("ev.type_() == \"change\"").unwrap()
                < given.find("armed.set(false)").unwrap()
        );
        // Closed, a form leaves nothing for the next: neither Make items' title.
        let new = include_str!("new_item.rs");
        let close = &new[new.find("fn close_form()").unwrap()..];
        assert!(close.contains("state.form.set(false);\n        forget();"));
        let document = crate::views::SOURCE;
        let busy = &document[document.find("fn busy(&self)").unwrap()..];
        assert!(busy[..busy.find("\n    }").unwrap()].contains("crate::itemize::open()"));
        assert!(document.contains("if !crate::itemize::in_the_way() { draft.set("));
    }
}
