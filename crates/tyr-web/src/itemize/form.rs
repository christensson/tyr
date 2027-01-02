//! The form of [`super`]: items made of the text chosen, and a new item
//! ([`super::new_item`]).

use super::*;
use crate::latest::Latest;
use crate::state::TypeOf;
use tyr_core::api::heading_and_rest;
use tyr_core::api::wire::FindArgs;
use tyr_core::shell::{self, Word};

/// The splits offered, the one taken, what becomes of each block, and the items it makes.
#[derive(Clone)]
struct Plan {
    offered: Vec<(Split, usize)>,
    now: Split,
    rows: Vec<Row>,
    items: Vec<Planned>,
}

/// Made anew only for another type or split: comparing every row would cost the wasm more.
impl PartialEq for Plan {
    fn eq(&self, _: &Plan) -> bool {
        false
    }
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
    /// The number its text starts with.
    number: Option<String>,
}

/// The items `rows` of the part make.
fn planned(part: &Part, rows: &[Row]) -> Vec<Planned> {
    let lines: Vec<&str> = part.text.lines().collect();
    itemize::items(rows)
        .map(|p| {
            let own = &lines[p.lines.clone()];
            let first = (own.iter())
                .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                .map(|l| l.trim().chars().take(80).collect())
                .unwrap_or_default();
            Planned {
                prose: own.join("\n"),
                line: part.line + p.lines.start as u64,
                title: p.title.clone(),
                first,
                mark: p.mark.clone(),
                headed: p.headed,
                number: p.number.clone(),
            }
        })
        .collect()
}

/// The browser's own expression for `pattern`, a key's; none where it can't read it, and no
/// number of the text is then taken for a key.
fn key_pattern(pattern: &str) -> Option<js_sys::RegExp> {
    let new = js_sys::Reflect::get(&js_sys::global(), &"RegExp".into()).ok()?;
    let args = js_sys::Array::of2(&format!("^(?:{pattern})$").into(), &"u".into());
    js_sys::Reflect::construct(new.dyn_ref::<js_sys::Function>()?, &args)
        .ok()?
        .dyn_into()
        .ok()
}

/// What finds the form on the page.
const FORM: &str = ".make-items";

thread_local! {
    /// The form drawn last, by the number of those let go before it, and the model it asks by.
    static DRAWN_BY: RefCell<Option<(u32, Value)>> = const { RefCell::new(None) };
    /// Where the keyboard was in that form when the user went elsewhere, with its text then:
    /// one changed since is not put back as it was.
    static LEFT_AT: RefCell<Option<((u32, String), crate::keyboard::Held)>> =
        const { RefCell::new(None) };
}

/// The form right after the last chosen block, or where a new item goes: how to split the
/// text, or the place, title and text; the type, the required fields and links, the items it
/// makes and the command; Make (Create) writes them in one `create`. The model changed on
/// disk draws it again, alone, under the hands of who types in it.
pub fn form_body() -> AnyView {
    crate::effects::part(move || {
        let model = store().model.get();
        st().remade.track();
        untrack(|| {
            let form = st().gone.get();
            let before = DRAWN_BY.replace(Some((form, model.clone())));
            let before = before.filter(|(f, _)| *f == form).map(|(_, m)| m);
            let again = before.is_some() && crate::keyboard::there(FORM);
            if let Some(old) = before.filter(|m| *m != model) {
                let asks = |m: &Value| questions(m, &form_file(), &st().ty.get());
                if asks(&old) != asks(&model) {
                    store().toast("The model changed: the form follows it", false);
                }
            }
            if again {
                crate::keyboard::keep(FORM, true);
            }
            let body = body();
            if !again {
                show_form(true);
            }
            body
        })
    })
}

/// The file the form writes in.
fn form_file() -> String {
    let s = st();
    let new = (s.new).with(|n| n.as_ref().map(|n| n.file.file.clone()));
    new.or_else(|| s.choice.with(|c| c.as_ref().map(|c| c.file.clone())))
        .unwrap_or_default()
}

/// What the form asks by the model `m` for an item of type `t` in `file`: the types to choose
/// from, the fields, the links.
fn questions(m: &Value, file: &str, t: &str) -> (Vec<String>, Vec<Asked>, Vec<LinkRule>) {
    let types = types_for(m, file).into_iter().map(|(t, _)| t).collect();
    (types, asked(m, t), link_rules(m, t))
}

fn body() -> AnyView {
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
            Some((n.file.file, part, Vec::new()))
        }
        None => untrack(chosen_part).map(|(c, part, blocks)| (c.file, part, blocks)),
    };
    let Some((doc_file, part, blocks)) = asked_for else {
        return ().into_any();
    };
    let model = StoredValue::new(s.model.get_untracked());
    let mut types = model.with_value(|m| types_for(m, &doc_file));
    // Downstream: the types with a link to the item it was asked for from, and that link's.
    let down = new.with_untracked(|n| match n.as_ref().map(|n| &n.ask) {
        Some(new_item::Ask::Down { id, .. }) => Some(id.clone()),
        _ => None,
    });
    let from = (down.as_ref()).and_then(|id| s.index.with_untracked(|i| i.find(id).cloned()));
    let ways = from.as_ref().map(|r| ways(&r.ty)).unwrap_or_default();
    let ways = StoredValue::new(new.with_untracked(|n| match n {
        Some(n) => n.in_order(ways),
        None => ways,
    }));
    if down.is_some() {
        types = ways.with_value(|w| w.iter().map(|(t, _)| (t.clone(), Vec::new())).collect());
    }
    let down = StoredValue::new(down);
    // In a document to be named: the types that may be in one, whatever its path.
    let named = new.with_untracked(|n| n.as_ref().is_some_and(|n| n.ask == new_item::Ask::File));
    if named {
        let all = model.with_value(new_item::document_types);
        types = all.into_iter().map(|t| (t, Vec::new())).collect();
    }
    // Like another item: of its type.
    let is_like = is_new && untrack(|| like::with(|_| ())).is_some();
    if is_like {
        types.retain(|(t, _)| *t == state.ty.get_untracked());
    }
    if types.is_empty() {
        return view! { <div class="edit-form make-items" role="alert">{format!("No item type may be in {doc_file} (the model's files and paths)")}</div> }.into_any();
    }
    let file = StoredValue::new(doc_file);
    // The document's items, nearest first (above, then below): their ids and types. The type
    // is the nearest one's above, else the one most items of the document have.
    let (near, above) = match new.get_untracked() {
        Some(n) => {
            let (ids, above) = n.near();
            let typed = s.index.with_untracked(|i| {
                (ids.iter().filter_map(|id| i.find(id)))
                    .map(|r| (r.id.clone(), r.ty.clone()))
                    .collect::<Vec<_>>()
            });
            (typed, above)
        }
        None => DRAWN.with(|d| {
            let d = d.borrow();
            let k = (d.parts.iter())
                .position(|p| p.line == part.line)
                .unwrap_or(0);
            nearest(&d.items, k)
        }),
    };
    let most = || {
        let count = |t: &String| near.iter().filter(|(_, x)| x == t).count();
        near.iter().map(|(_, t)| t).max_by_key(|t| count(t))
    };
    let first = near.first().filter(|_| above).map(|(_, t)| t);
    let start = (first
        .or_else(most)
        .filter(|_| !named && down.with_value(Option::is_none)))
    .and_then(|t| types.iter().position(|(x, _)| x == t))
    .unwrap_or(0);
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
    let split = RwSignal::from(st().split);
    let chosen = StoredValue::new((part, blocks, types));
    let model2 = s.model;
    // The optional ones for one new item only: of several, each would need its own.
    let fields = crate::effects::memo(move || {
        let mut f = model2.with(|m| asked(m, &ty.get()));
        f.retain(|f| is_new || !f.optional);
        f
    });
    let plan = crate::effects::memo(move || {
        if is_new {
            return Plan {
                offered: Vec::new(),
                now: Split::ALL[0],
                rows: Vec::new(),
                items: vec![Planned::default()],
            };
        }
        let t = ty.get();
        let s = split.get();
        let key = fields.with(|f| {
            let f = f.iter().find(|f| f.key && f.kind == "pattern")?;
            key_pattern(&f.hint)
        });
        chosen.with_value(|(part, blocks, types)| {
            let words = (types.iter().find(|(x, _)| *x == t))
                .map(|(_, w)| w.clone())
                .unwrap_or_default();
            let look = Look::new(&part.text, blocks, &words, &|x| {
                key.as_ref().is_some_and(|r| r.test(x))
            });
            let offered = look.splits();
            let now = s
                .filter(|s| offered.iter().any(|(x, _)| x == s))
                .unwrap_or_else(|| look.first(&offered));
            let rows = look.rows(now);
            let items = planned(part, &rows);
            Plan {
                offered,
                now,
                rows,
                items,
            }
        })
    });
    let items = move || plan.with(|p| p.items.clone());
    // The file a new item goes in: changes only downstream, with the type or as typed.
    let file_now = crate::effects::memo(move || {
        let new = st().new.with(|n| n.as_ref().map(|n| n.file.file.clone()));
        new.unwrap_or_else(|| file.get_value())
    });
    // Values: a choice for all (nothing chosen), a key for all, others per item.
    let values = RwSignal::from(st().values);
    let per_item = RwSignal::from(st().per_item);
    let links = RwSignal::from(st().links);
    let busy = RwSignal::new(false);
    // A key refused because another item has it, and why.
    let refused = RwSignal::new(Refused::default());
    // The field that holds the key of the items of a text, and the keys the text gives them.
    let key_asked =
        move || -> Option<Asked> { fields.with(|f| f.iter().find(|f| f.key && !is_new).cloned()) };
    let own_keys = move || {
        let Some(key) = key_asked() else {
            return FromText::None;
        };
        let refused = refused.get();
        let line = chosen.with_value(|(part, ..)| part.line as usize);
        s.index.with(|i| {
            let mut taken: Vec<(String, String)> = Vec::new();
            for (k, v) in model.with_value(|m| values_of(i, m, &key.name)) {
                let r = &i.rows[k];
                let mut by = tyr_core::scan::short_id(&r.id).to_string();
                if r.obsolete {
                    by.push_str(" (obsolete)");
                }
                taken.push((v.to_string(), by));
            }
            // Not in the index yet.
            if !refused.0.is_empty() {
                taken.push((refused.0, "another item".to_string()));
            }
            plan.with(|p| itemize::from_text(&p.rows, line, &taken))
        })
    };
    // The key offered: the next free one where the text is, `#` counting up for several; of
    // one item the number of its text.
    let key_for = move |f: &Asked| -> String {
        let items = items();
        if items.len() == 1
            && f.key
            && let FromText::Keys(k) = own_keys()
        {
            return k.concat();
        }
        let file = file_now.get();
        // Next to the item it was asked for from, or downstream of it.
        let from = st().new.with_untracked(|n| {
            let id = n.as_ref().and_then(|n| n.from().map(str::to_string));
            id.filter(|_| down.with_value(Option::is_none))
        });
        let key = s.index.with_untracked(|i| {
            down.with_value(|down| {
                let at = At {
                    beside: from.as_deref(),
                    upstream: down.as_deref(),
                    file: &file,
                    line: match is_new {
                        true => key_line,
                        false => items.first().map(|p| p.line as usize),
                    },
                };
                model.with_value(|m| offered(i, m, &ty.get(), f, at, &refused.get()))
            })
        });
        match number_prefix(&key).filter(|_| items.len() > 1) {
            Some(p) => format!("{p}#"),
            None => key,
        }
    };
    // Each required link: what it may reach, the target the nearest item of the type has for
    // it first. Nothing is chosen but the item a downstream one was asked for from: a wrong
    // trace is worse than a question.
    let link_choices = move |t: &str| -> Vec<LinkChoice> {
        let mut rules = model.with_value(|m| link_rules(m, t));
        // Downstream: the link to the item it was asked for from, required or not.
        let to = st()
            .new
            .with_untracked(|n| match n.as_ref().map(|n| &n.ask) {
                Some(new_item::Ask::Down { id, link, .. }) => Some((link.clone(), id.clone())),
                _ => None,
            });
        if let Some((link, _)) = &to
            && !rules.iter().any(|r| r.name == *link)
        {
            let types = model.with_value(|m| crate::edit::link_types_in(m, t));
            let asked = types.into_iter().filter(|(n, _)| n == link);
            rules.extend(asked.map(|(name, to)| LinkRule {
                name,
                to,
                optional: None,
            }));
        }
        // And each it has as the item it is like.
        let own = untrack(|| like::with(like::links)).unwrap_or_default();
        for (link, ..) in &own {
            if !rules.iter().any(|r| r.name == *link) {
                let types = model.with_value(|m| crate::edit::link_types_in(m, t));
                let to = types.into_iter().find(|(n, _)| n == link);
                rules.push(LinkRule {
                    name: link.clone(),
                    to: to.map(|(_, to)| to).unwrap_or_default(),
                    optional: Some(NOT_NEEDED.to_string()),
                });
            }
        }
        s.index.with_untracked(|i| {
            nearest.with_value(|n| {
                let mut c = link_choices_in(i, n, t, rules);
                if let Some((link, id)) = &to
                    && let Some(c) = c.iter_mut().find(|c| c.name == *link)
                {
                    c.prefer(id);
                }
                for (link, to, names) in own {
                    if let Some(c) = c.iter_mut().find(|c| c.name == link) {
                        c.own(to, names);
                    }
                }
                c
            })
        })
    };
    // Of the links that may go to other projects: those with nothing to choose, and the
    // projects that could not be looked in; and those whose first choice, the target the
    // nearest item has, can still be linked to. The index holds this project's items only,
    // so the server is asked.
    let nothing = RwSignal::new(Vec::<(String, Vec<String>)>::new());
    let near_far = RwSignal::new(Vec::<(String, Near, String)>::new());
    let look = move |t: String| {
        let far: Vec<LinkChoice> = (link_choices(&t).into_iter()).filter(|l| l.far).collect();
        nothing.set(Vec::new());
        near_far.set(Vec::new());
        let form = st().gone.get_untracked();
        leptos::task::spawn_local(async move {
            for l in far {
                let ask = |words: String| FindArgs {
                    words,
                    from: vec![t.clone()],
                    link: Some(l.name.clone()),
                    limit: Some(1),
                    ..Default::default()
                };
                let any = crate::finder::ask(ask(String::new())).await;
                let found = match &l.near {
                    Some(n) => crate::finder::ask(ask(n.target.clone())).await.ok(),
                    None => None,
                };
                // Another type or another form meanwhile, or none.
                if ty.try_get_untracked().as_ref() != Some(&t) || st().gone.get_untracked() != form
                {
                    return;
                }
                if let Ok(any) = any
                    && any.items.is_empty()
                {
                    nothing.try_update(|n| n.push((l.name.clone(), any.unavailable)));
                }
                if let (Some(n), Some(f)) = (l.near, found)
                    && (f.items.first()).is_some_and(|i| crate::finder::value(i) == n.target)
                {
                    let hash = f.hashes.into_iter().next().unwrap_or_default();
                    near_far.try_update(|x| x.push((l.name, n, hash)));
                }
            }
        });
    };
    let types_names = move || -> Vec<String> {
        ways.with_value(|w| {
            if !w.is_empty() {
                return (w.iter().map(|(t, l)| format!("{t} ({l})"))).collect();
            }
            chosen.with_value(|(_, _, types)| types.iter().map(|(t, _)| t.clone()).collect())
        })
    };
    // Which of them is taken.
    let type_now = move || -> usize {
        let t = ty.get();
        let link = (st().new).with_untracked(|n| match n.as_ref().map(|n| &n.ask) {
            Some(new_item::Ask::Down { link, .. }) => link.clone(),
            _ => String::new(),
        });
        let way = ways.with_value(|w| w.iter().position(|(x, l)| *x == t && *l == link));
        way.or_else(|| chosen.with_value(|(_, _, types)| types.iter().position(|(x, _)| *x == t)))
            .unwrap_or(0)
    };
    // The type `k` taken (the first, or chosen): its key offered, its choices and links
    // unchosen. What was answered before and still fits it stays.
    let take = move |k: usize| {
        let t = chosen.with_value(|(_, _, types)| types[k].0.clone());
        let way = ways.with_value(|w| w.get(k).map(|(_, l)| l.clone()));
        let parent = down.get_value().filter(|_| way.is_some());
        if named || parent.is_some() {
            // Downstream, another file: that of the item's others of the type.
            st().new.update(|n| {
                let Some(n) = n else { return };
                if let (new_item::Ask::Down { link: l, .. }, Some(link)) = (&mut n.ask, way) {
                    *l = link;
                }
                let to = match &parent {
                    Some(_) => n.down_file(&t),
                    None => new_item::start_file(&t),
                };
                if !untrack(|| st().file_typed.get())
                    && to != n.file.file
                    && (named || !to.is_empty())
                {
                    n.go_to(Places {
                        file: to,
                        ..Default::default()
                    });
                }
            });
        }
        let asks = model.with_value(|m| asked(m, &t));
        let fits =
            |n: &String, x: &String| (asks.iter()).any(|f| f.name == *n && !f.unique && f.takes(x));
        values.update(|v| v.retain(|(n, x)| fits(n, x)));
        per_item.update(|p| p.iter_mut().for_each(|v| v.retain(|(n, x)| fits(n, x))));
        refused.set(Default::default());
        let had = links.get_untracked();
        // The item it was asked for from, as it was then.
        st().new.with_untracked(|n| {
            if let Some(new_item::Ask::Down { id, read, .. }) = n.as_ref().map(|n| &n.ask) {
                st().seen.update(|s| s.chosen(id, read));
            }
        });
        links.set(
            link_choices(&t)
                .into_iter()
                .filter_map(|l| {
                    let kept = had.iter().find(|(n, x)| *n == l.name && l.reaches(x));
                    let to = kept.map(|(_, x)| x.clone()).or(l.start)?;
                    Some((l.name, to))
                })
                .collect(),
        );
        ty.set(t.clone());
        look(t);
    };
    let known = |t: &str| chosen.with_value(|(_, _, types)| types.iter().any(|(x, _)| x == t));
    match ty.get_untracked() {
        t if !known(&t) => take(start),
        t => {
            // From before: what the model has no longer is not asked for, nor sent.
            let has = link_choices(&t);
            links.update(|l| l.retain(|(n, _)| has.iter().any(|c| c.name == *n)));
            // A value it has no longer stays, shown as such, for the user to choose another.
            look(t)
        }
    }
    // A link's target deleted or made obsolete meanwhile, or of a type the link may not reach
    // any more: to be chosen again.
    let lost = crate::effects::memo(move || {
        let t = ty.get();
        s.index.with(|i| {
            links.with(|l| {
                let may = match l.is_empty() {
                    true => Vec::new(),
                    false => untrack(|| link_choices(&t)),
                };
                let may = |n: &String, ty: &String| {
                    let c = may.iter().find(|c| c.name == *n);
                    c.is_none_or(|c| c.to.is_empty() || c.to.contains(ty))
                };
                // Those of other projects are not in the index.
                let gone = |n: &String, t: &str| {
                    !t.contains(':') && i.find(t).is_none_or(|r| r.obsolete || !may(n, &r.ty))
                };
                (l.iter().filter(|(n, t)| t.split(',').any(|t| gone(n, t))))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    let redraw = RwSignal::new(0u32);
    crate::effects::effect(move || {
        let gone = lost.get();
        if gone.is_empty() {
            return;
        }
        links.update(|l| l.retain(|x| !gone.contains(x)));
        redraw.update(|n| *n += 1);
        let names: Vec<String> = gone.into_iter().map(|(n, _)| n).collect();
        st().said.set(format!(
            "The item chosen for {} is gone, obsolete or of a type that link no longer goes to: choose another",
            names.join(", ")
        ));
    });
    // Kept as offered while the form is open, whatever others write: the key made is the
    // one shown.
    let keys = crate::effects::memo(move || {
        fields.with(|f| {
            (f.iter().filter(|f| !f.typed() && f.values.is_empty()))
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
    // Of several items: whether their keys are the numbers of the text, until counting up is
    // chosen or a key typed.
    let by_text = move || {
        let name = key_asked()?.name;
        let typed = values.with(|v| v.iter().any(|(n, _)| *n == name));
        match own_keys() {
            FromText::Keys(k) if k.len() > 1 => Some((k, !typed)),
            _ => None,
        }
    };
    // The key of each item of a text, as shown and as written.
    let item_keys = move || {
        let n = plan.with(|p| p.items.len());
        let Some(f) = key_asked() else {
            return Vec::new();
        };
        if let Some((keys, true)) = by_text() {
            return keys;
        }
        let v = value_of(&f);
        let Some(prefix) = v.strip_suffix('#') else {
            return vec![v; n];
        };
        let refused = refused.get().0;
        let first = s.index.with(|i| {
            let taken = model.with_value(|m| values_of(i, m, &f.name));
            let taken = taken.into_iter().map(|(_, v)| v);
            free_after(taken.chain([refused.as_str()]), prefix)
        });
        itemize::counted_up(&first, n)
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
    // What is wrong with the file asked for, while it is typed: by the model, else as the
    // server says; and whether it is wrong or not complete yet.
    let file_note = crate::effects::memo(move || {
        let refused = (st().new).with(|n| {
            let n = n.as_ref().filter(|n| n.asks_file())?;
            Some(n.file.refused.clone())
        })?;
        let by_model =
            model.with_value(|m| ty.with(|t| file_now.with(|f| new_item::file_note(m, t, f))));
        by_model.or(refused.map(|e| (e, true)))
    });
    let makes_document = crate::effects::memo(move || {
        let makes = st()
            .new
            .with(|n| n.as_ref().is_some_and(|n| n.makes_document()));
        makes && file_note.with(Option::is_none)
    });
    // Every choice made and every required value given: Make waits for them (no default
    // is chosen for the user). The choices first, then the values each item needs.
    let missing = move || -> Vec<String> {
        let n = items().len();
        let t = ty.get();
        let mut out = Vec::new();
        if is_new {
            let state = st();
            let reading = (state.new).with(|n| n.as_ref().is_some_and(|n| n.reading()));
            if file_note.with(Option::is_some) {
                out.push("another File".to_string());
            } else if reading || file_now.with(|f| f.trim().is_empty()) {
                out.push("File".to_string());
            }
            if makes_document.get() && state.doc_title.with(|x| x.trim().is_empty()) {
                out.push("Document title".to_string());
            }
            if (state.new).with(|n| n.as_ref().is_some_and(|n| n.at.is_none())) {
                out.push("Place".to_string());
            }
            // A heading the text starts with is the title.
            let markdown = file_now.with(|f| is_markdown(f));
            let headed = markdown && state.text.with(|x| heading_and_rest(x).is_some());
            if !headed && state.title.with(|x| x.trim().is_empty()) {
                out.push(crate::words::name_text(&TypeOf::own(&t), "title"));
            }
        }
        let name = |f: &Asked| crate::words::name_text(&TypeOf::own(&t), &f.name);
        fields.with(|f| {
            let chosen = (f.iter()).filter(|x| !x.typed()).filter_map(|x| {
                let own = (x.key && !is_new).then(|| item_keys().into_iter().next());
                let now = own.flatten().unwrap_or_else(|| value_of(x));
                x.missing(&now, name(x))
            });
            let given = (f.iter())
                .filter(|x| x.typed() && !x.optional)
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
                .filter(|l| l.optional.is_none() && !given.iter().any(|(n, _)| *n == l.name))
                .filter(|l| match l.far {
                    true => !nothing.with(|x| x.iter().any(|(n, _)| *n == l.name)),
                    false => !l.targets.is_empty(),
                });
            out.extend(unchosen.map(|l| l.name));
        });
        out
    };
    let args = move || -> Value {
        let list = items();
        let n = list.len();
        let state = st();
        let all: Vec<String> = fields.with(|f| {
            (f.iter().filter(|x| !x.typed()))
                .filter(|x| !x.key || is_new)
                .map(|x| (&x.name, value_of(x)))
                .filter(|(_, v)| !v.is_empty())
                .map(|(n, v)| format!("{n}={v}"))
                .collect()
        });
        let link: Vec<String> = links.with(|l| l.iter().map(|(n, t)| format!("{n}={t}")).collect());
        let (key, keys) = (key_asked(), item_keys());
        let one = |k: usize, it: &Planned| {
            let mut f = all.clone();
            let own = keys.get(k).filter(|x| !x.is_empty());
            f.extend(key.iter().zip(own).map(|(f, x)| format!("{}={x}", f.name)));
            per_item.with(|p| {
                // One of the type before whose field is a choice now is no answer.
                let typed = |n: &str| fields.with(|f| f.iter().any(|x| x.name == n && x.typed()));
                for (name, x) in p.get(k).into_iter().flatten() {
                    if !x.trim().is_empty() && typed(name) {
                        f.push(format!("{name}={x}"));
                    }
                }
            });
            // Chosen once for all of them: nobody read each pair.
            let mut a = json!({"fields": f, "link": link, "unreviewed": n > 1});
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
                if makes_document.get() {
                    a["doc_title"] = json!(state.doc_title.with(|t| t.trim().to_string()));
                }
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
            let beside = state
                .new
                .with(|n| n.as_ref().is_some_and(|n| !n.in_source()));
            like::with(|l| fields.with(|f| like::args(l, f, beside, &mut a)));
        } else {
            a["items"] = list.iter().enumerate().map(|(k, it)| one(k, it)).collect();
        }
        a["links_read"] = state.seen.with(|s| links_read(&a, s));
        a
    };
    let command = move || {
        let a = args();
        // What the form would refuse is shown, and not to be copied.
        let whole = missing().is_empty();
        if let Some(items) = a["items"].as_array() {
            let cmd = new_item::items_command(&ty.get(), &file.get_value(), items);
            // On Windows it names a file that is not there.
            return crate::effects::command_view(Some(cmd), whole && !shell::on_windows());
        }
        let name = |id: &str| {
            crate::finder::known(id).map_or_else(|| id.to_string(), |i| crate::finder::name(&i))
        };
        let placed = st().new.with(|n| n.as_ref().is_none_or(|n| n.at.is_some()));
        let cmd = placed.then(|| model2.with_untracked(|m| new_item::command(&a, &name, m)));
        crate::effects::command_view(cmd, whole)
    };
    let make = move || {
        if busy.get_untracked() || !missing().is_empty() || untrack(items).is_empty() {
            return;
        }
        busy.set(true);
        let file = file.get_value();
        st().said.set(String::new());
        let form = st().gone.get_untracked();
        let draft = (
            st().home.get_untracked(),
            Of::New(st().draft.get_untracked()),
        );
        let done = if is_new { "Created" } else { "Made" };
        // References, lists and tables come from the editor as tags only: their text is
        // written after the item, as when one is saved. The form may be gone by then.
        let fix = is_new && crate::edit::needs_fix("", &st().text.get_untracked());
        let then = move |r: Result<Value, crate::api::ApiError>| {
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
                        (f.iter().filter(|f| f.unique && !f.optional))
                            .flat_map(|f| {
                                let mut all = match f.key && !is_new {
                                    true => untrack(item_keys),
                                    false => Vec::new(),
                                };
                                all.push(untrack(|| value_of(f)));
                                all.into_iter().map(|v| (f.name.clone(), v))
                            })
                            .find(|(n, v)| says_taken(&e.message, n, v))
                    });
                    if let Some((name, v)) = taken {
                        // A key typed for items of a text stays in its field, to be changed.
                        if is_new {
                            values.update(|x| x.retain(|(n, _)| *n != name));
                        }
                        refused.set((v, e.message));
                        show_answer(format!("[data-value=\"{name}\"]"));
                    } else {
                        // Other code stands where it was to go: where is asked again.
                        if tyr_core::api::create::other_code_there(&e.kind, &e.message) {
                            st().new.update(|n| {
                                if let Some(n) = n {
                                    n.at = None;
                                }
                            });
                            st().placed.update(|n| *n += 1);
                        }
                        // The form as it is, saying why; the keyboard where it is about.
                        show_answer(about(&e.message, &untrack(|| file_now.get())));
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
            if is_new {
                drafts::drop(&draft.0, &draft.1);
            }
            if st().gone.get_untracked() == form {
                let_go();
            }
            // An item just made is not in the index yet: focused by its key.
            if let Some(first) = names.first().filter(|_| here) {
                let mut to = store().focus_route(first);
                // The document made, or added to, opens.
                if named {
                    to.file = v["file"].as_str().map(str::to_string);
                }
                store().go(to);
                st().landed.set(true);
            }
            if is_new {
                return;
            }
            // The document may have been drawn with them already (the change's event
            // came before this answer): that drawing counts as having shown them.
            back::made(&ids);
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
        };
        write_boxed("create", args(), done.into(), false, fix, Box::new(then));
    };
    // Escape and Cancel with something typed ask once more.
    let armed = RwSignal::new(false);
    let close = move || {
        if crate::leave::builder_first(".make-items") {
            return;
        }
        if typed() && !armed.get_untracked() {
            armed.set(true);
            into_view(".form-actions");
        } else {
            new_item::close_form();
        }
    };
    if is_new {
        new_item::follow_changes();
        new_item::keep_draft();
    }
    // Whether the field, or the link's type after `→`, still has what the original has.
    let is_own = move |key: &str| {
        let link = key.strip_prefix('→');
        let held = match link {
            Some(ty) => links.with(|l| l.iter().find(|(n, _)| n == ty).map(|(_, t)| t.clone())),
            None => fields.with(|f| {
                let f = f.iter().find(|f| f.name == key)?;
                per_item.track();
                Some(match f.typed() {
                    true => item_value(0, key),
                    false => value_of(f),
                })
            }),
        };
        held.is_some_and(|h| like::with(|l| like::is_own(l, key, &h)) == Some(true))
    };
    let mark = move |key: &str| {
        let words = untrack(|| like::with(|l| like::mark_of(l, key)).flatten());
        words.map_or_else(String::new, |w| {
            like::mark(key, &w, !untrack(|| is_own(key)))
        })
    };
    if is_like {
        like::follow_original(redraw);
        crate::effects::effect(move || {
            // Followed also while no row has a mark.
            links.track();
            values.track();
            per_item.track();
            like::show_marks(is_own);
        });
    }
    // What stays while the controls below are set again: another type takes nothing typed
    // away. The places are set again only when others are offered.
    let head = is_new.then(|| {
        let t = ty.get_untracked();
        let places = crate::effects::memo(|| {
            // Their words, and which is chosen: the same on other lines set nothing again.
            st().new.with(|n| n.as_ref().map(|n| (n.shown(), n.gone.clone())))
        });
        let place = move || {
            let gone = places.get().and_then(|(_, gone)| gone);
            let offered = st().new.with_untracked(|n| {
                let n = n.as_ref().filter(|n| !n.file.file.trim().is_empty());
                n.map(|n| n.offered())
            });
            if offered.is_none() {
                return String::new();
            }
            st().placed.track();
            crate::keyboard::keep(FORM, true);
            place_row(&offered.unwrap_or_default(), gone)
        };
        let label = |n: &str| escape(&crate::words::name_text(&TypeOf::own(&t), n));
        // Another item goes in the file of the place chosen.
        let asks_file = named || down.with_value(Option::is_some);
        let file_row = asks_file.then(|| {
            let offered = RwSignal::new(Vec::<String>::new());
            let files = move || -> String {
                offered.with(|f| {
                    (f.iter())
                        .map(|f| format!("<option value=\"{}\">", escape(f)))
                        .collect()
                })
            };
            // Asked for once for each type, never while the file is typed.
            let asks = Latest::of_view();
            crate::effects::effect(move || {
                asks.ask(0, new_item::files_for(ty.get(), down.get_value()), move |f| {
                    offered.try_set(f);
                });
            });
            let now = escape(&file_now.get_untracked());
            let row = format!("<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" class=\"wide\" data-file list=\"new-item-files\" aria-describedby=\"new-item-file-note\" required placeholder=\"reqs/new.md\" value=\"{now}\"></label>", label("file"));
            crate::effects::effect(move || {
                let wrong = file_note.with(|n| n.as_ref().is_some_and(|n| n.1));
                let e = doc().and_then(|d| d.query_selector(".make-items [data-file]").ok()?);
                if let Some(e) = e {
                    let _ = e.set_attribute("aria-invalid", if wrong { "true" } else { "false" });
                }
            });
            let note = move || match file_note.get() {
                Some((why, wrong)) => {
                    let class = if wrong { "error-text" } else { "muted small" };
                    format!("<p class=\"{class}\">{}</p>", escape(&why))
                }
                None => String::new(),
            };
            let title = move || match makes_document.get() {
                true => format!(
                    "<label class=\"row\"><span class=\"label\">Document title</span><input type=\"text\" class=\"wide\" data-doc-title required placeholder=\"What the new document is about\" value=\"{}\"></label>",
                    escape(&st().doc_title.get_untracked())
                ),
                false => String::new(),
            };
            view! {
                <div class="asked" inner_html=row></div>
                <datalist id="new-item-files" inner_html=files></datalist>
                <div class="asked" id="new-item-file-note" role="status" inner_html=note></div>
                <div class="asked" inner_html=title></div>
            }
        });
        let types = types_names();
        let type_row = match types.len() {
            1 => String::new(),
            _ => type_row(&types, untrack(type_now)),
        };
        let html = format!(
            "{type_row}<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" class=\"wide\" data-title required placeholder=\"What it requires, in a few words\" value=\"{}\"></label>",
            label("title"), escape(&st().title.get_untracked())
        );
        view! {
            <h4>{crate::effects::part(move || st().new.with(|n| n.as_ref().map(|n| n.title())))}</h4>
            {like::head(is_own)}
            {st().restored.get_untracked().then(|| view! { <p class="notice">"What you typed before is back."</p> })}
            {file_row}
            <div class="asked" inner_html=place></div>
            <div class="asked" inner_html=html></div>
            {text_row(crate::words::name_text(&TypeOf::own(&t), "text"), file.get_value(), armed)}
        }
        .into_any()
    });
    // The keys that count up, whatever the text has.
    let counting = move || key_asked().map_or_else(String::new, |f| key_for(&f));
    // The form's controls as HTML, set again when the type or the split changes: a view
    // per control would cost the wasm dearly. Their answers come back by `data-*`.
    let controls = move || -> String {
        crate::keyboard::keep(FORM, true);
        let t = ty.get();
        let p = plan.get();
        let f = fields.get();
        redraw.track();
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
            h.push_str(&type_row(&types_names(), type_now()));
        }
        if !is_new && p.items.len() == 1 && !p.items[0].headed {
            let first: String = p.items[0].title.chars().take(80).collect();
            h.push_str(&format!(
                "<label class=\"row\"><span class=\"label\">Title</span><input type=\"text\" data-title placeholder=\"None: the first line is the title\" value=\"{}\"><span class=\"muted hint\">“{}”</span></label>",
                escape(&st().title.get_untracked()), escape(&first)
            ));
        }
        for n in f.iter().filter(|n| !n.optional) {
            if n.typed() {
                // Asked per item: of several in the preview below.
                if is_new {
                    h.push_str(&like::marked(
                        field_row(&t, n, &item_value(0, &n.name)),
                        &mark(&n.name),
                    ));
                }
                continue;
            }
            let now = untrack(|| value_of(n));
            if n.values.is_empty() {
                let (name, shown) = (
                    escape(&n.name),
                    escape(&crate::words::name_text(&TypeOf::own(&t), &n.name)),
                );
                let none = if n.required { "" } else { " · empty: no key" };
                let is_key = n.key && !is_new;
                // Not again for each letter typed.
                let text = if is_key { untrack(by_text) } else { None };
                if let Some((keys, on)) = &text {
                    let button = |act: &str, on: bool, label: &str| {
                        let class = if on { " class=\"active\"" } else { "" };
                        format!(
                            "<button type=\"button\" data-keys=\"{act}\" aria-pressed=\"{on}\"{class}>{}</button>",
                            escape(label)
                        )
                    };
                    h.push_str(&format!(
                        "<div class=\"row\"><span class=\"label\">{shown}</span><div class=\"seg\" role=\"group\" aria-label=\"{shown}\">{}{}</div></div>",
                        button("text", *on, &crate::views::capitalized(&itemize::from_text_words(keys))),
                        button("count", !on, "Counting up")
                    ));
                }
                if !text.is_some_and(|(_, on)| on) {
                    h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{shown}</span><input type=\"text\" data-value=\"{name}\" value=\"{}\"><span class=\"muted hint\">{} · # counts up{none}</span></label>",
                    escape(&now), escape(&n.hint)
                ));
                }
                // Right below its field, where `set` finds it.
                if let Some(why) =
                    refused.with(|r| why_refused(r, &n.name).map(crate::md::code_spans))
                {
                    h.push_str(&format!("<p class=\"error-text\" role=\"alert\">{why}</p>"));
                }
                if is_key && let FromText::No(why) = own_keys() {
                    h.push_str(&format!(
                        "<p class=\"muted small\">{}</p>",
                        escape(&crate::views::capitalized(&why))
                    ));
                }
            } else {
                h.push_str(&like::marked(field_row(&t, n, &now), &mark(&n.name)));
            }
        }
        let chosen_links = links.get_untracked();
        for l in link_choices(&t).into_iter().filter(|l| !l.far) {
            let now = (chosen_links.iter().find(|(n, _)| *n == l.name)).map(|(_, v)| v);
            let row = link_row(&l, now.map(String::as_str));
            h.push_str(&like::marked(row, &mark(&format!("→{}", l.name))));
        }
        h
    };
    let set_link = move |name: &str, to: Option<String>| {
        armed.set(false);
        st().said.set(String::new());
        st().answered.set(true);
        links.update(|l| {
            l.retain(|(n, _)| n != name);
            l.extend(to.map(|t| (name.to_string(), t)));
        });
    };
    // The links that may go to other projects, whose items the server finds.
    let far_rows = move || {
        let t = ty.get();
        redraw.track();
        let far = link_choices(&t).into_iter().filter(|l| l.far);
        far.map(|l| {
            let mark = mark(&format!("→{}", l.name));
            far_row(
                &t,
                l,
                mark,
                nothing,
                near_far,
                links,
                Callback::new(move |(n, to): (String, _)| set_link(&n, to)),
            )
        })
        .collect_view()
    };
    // The fields the item may be given too, folded: unfolded as left last, and when one of
    // them has a value.
    let more = move || -> String {
        crate::keyboard::keep(FORM, true);
        let t = ty.get();
        redraw.track();
        let mut filled = false;
        let rows: Vec<String> = fields.with(|f| {
            (f.iter().filter(|n| n.optional))
                .map(|n| {
                    let now = match n.typed() {
                        true => item_value(0, &n.name),
                        false => untrack(|| value_of(n)),
                    };
                    filled |= !now.trim().is_empty();
                    like::marked(field_row(&t, n, &now), &mark(&n.name))
                })
                .collect()
        });
        if rows.is_empty() {
            return String::new();
        }
        let open = filled || crate::state::saved(MORE).as_deref() == Some("open");
        format!(
            "<details{}><summary data-more>More fields ({})</summary><div class=\"asked\">{}</div></details>",
            if open { " open" } else { "" },
            rows.len(),
            rows.concat()
        )
    };
    // The items the text makes, below the answers.
    let preview = move || -> String {
        crate::keyboard::keep(FORM, true);
        let t = ty.get();
        let p = plan.get();
        let f = fields.get();
        let keys = item_keys();
        redraw.track();
        let asked: Vec<&str> = (f.iter())
            .filter(|n| n.typed())
            .map(|n| n.name.as_str())
            .collect();
        let head = match key_asked() {
            Some(k) => escape(&crate::words::name_text(&TypeOf::own(&t), &k.name)),
            None => "#".to_string(),
        };
        // Which items there are, and that some text is in none or in another's.
        let beside = itemize::beside_items(&p.rows);
        let mut h = String::new();
        if !beside.is_empty() {
            h.push_str(&format!("<p class=\"small\" role=\"status\">{beside}</p>"));
        }
        h.push_str(&format!(
            "<table class=\"items-preview\"><thead><tr><th>{head}</th><th>Title</th><th>First line</th>"
        ));
        for a in &asked {
            let shown = crate::words::name_text(&TypeOf::own(&t), a);
            h.push_str(&format!("<th>{}</th>", escape(&shown)));
        }
        h.push_str("</tr></thead><tbody>");
        let mut k = 0;
        for r in &p.rows {
            let shown = escape(&r.text);
            if let Some(said) = r.said() {
                let stays = if r.becomes == itemize::Becomes::Heading {
                    " stays"
                } else {
                    ""
                };
                h.push_str(&format!(
                    "<tr class=\"beside{stays}\"><td></td><td colspan=\"{}\">{}: <span class=\"muted\">{shown}</span></td></tr>",
                    2 + asked.len(), escape(&said)
                ));
                continue;
            }
            let it = &p.items[k];
            let key = keys.get(k).map_or("", String::as_str);
            let own = itemize::differs(key, it.number.as_ref());
            let warn = |m: &Option<String>| {
                (m.as_ref()).map_or_else(String::new, |m| {
                    format!("<span class=\"mark-warn\">{}</span>", escape(m))
                })
            };
            let key = match keys.is_empty() {
                true => (k + 1).to_string(),
                false => escape(key),
            };
            h.push_str(&format!(
                "<tr><td>{key}{}</td><td class=\"t\"><span class=\"t-text\" title=\"{shown}\">{shown}</span>{}</td><td class=\"muted\">{}</td>",
                warn(&own), warn(&it.mark), escape(&it.first)
            ));
            for a in &asked {
                h.push_str(&format!(
                    "<td><input type=\"text\" data-k=\"{k}\" data-own=\"{0}\" aria-label=\"{0} of item {1}\" value=\"{2}\"></td>",
                    escape(a), k + 1, escape(&item_value(k, a))
                ));
            }
            h.push_str("</tr>");
            k += 1;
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
        // The text's editor has fields of its own, and says itself what it holds.
        // Nor is what is typed to find a link's target an answer.
        if e.closest(".item-text, .seg, .choice")
            .ok()
            .flatten()
            .is_some()
        {
            return;
        }
        let value = match (
            e.dyn_ref::<web_sys::HtmlInputElement>(),
            e.dyn_ref::<web_sys::HtmlSelectElement>(),
            e.dyn_ref::<web_sys::HtmlTextAreaElement>(),
        ) {
            // The boxes ticked, in the model's order.
            (Some(i), ..) if i.type_() == "checkbox" => ticked(&e),
            (Some(i), ..) => i.value(),
            (_, Some(s), _) => s.value(),
            (.., Some(t)) => t.value(),
            _ => return,
        };
        let state = st();
        armed.set(false);
        if state.said.with_untracked(|x| !x.is_empty()) {
            state.said.set(String::new());
        }
        if e.has_attribute("data-type") {
            if let Ok(k) = value.parse() {
                take(k);
                state.answered.set(true);
            }
            // Another type's file, unless one was typed.
            if let Some(f) =
                doc().and_then(|d| d.query_selector(".make-items [data-file]").ok().flatten())
                && let Some(f) = f.dyn_ref::<web_sys::HtmlInputElement>()
            {
                f.set_value(&file_now.get_untracked());
            }
            return;
        }
        if e.has_attribute("data-place") {
            mark_unchosen(&e, value.is_empty());
            state.answered.set(true);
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
        if e.has_attribute("data-doc-title") {
            state.doc_title.set(value);
            return;
        }
        state.answered.set(true);
        if e.has_attribute("data-file") {
            state.file_typed.set(true);
            state.new.update(|n| {
                if let Some(n) = n {
                    n.type_file(&value);
                }
            });
            return;
        }
        if let (Some(k), Some(name)) = (
            e.get_attribute("data-k").and_then(|k| k.parse().ok()),
            e.get_attribute("data-own"),
        ) {
            set_item_value(k, name, value);
        } else if let Some(name) = e.get_attribute("data-value") {
            mark_unchosen(
                &e,
                value.is_empty()
                    && (e.dyn_ref::<web_sys::HtmlSelectElement>()).is_some_and(|s| s.required()),
            );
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
            // Emptied again where the link is not needed.
            let hash = crate::finder::hash_now(&value);
            st().seen.update(|s| s.chosen(&value, &hash));
            set_link(&name, Some(value).filter(|v| !v.is_empty()));
            mark_unchosen(&e, false);
        }
    };
    view! {
        <div class="edit-form make-items" data-form=move || Of::New(st().draft.get()).key() role="group" aria-busy=move || busy.get().to_string()
            // Sent: what is typed now would be lost with the form.
            on:beforeinput=move |ev| if busy.get_untracked() { ev.prevent_default(); }
            aria-label=move || {
                (st().new.with(|n| n.as_ref().map(|n| n.title())))
                    .unwrap_or_else(|| "Make items of the chosen text".to_string())
            }
            on:keydown=move |ev| {
                if busy.get_untracked() && ev.key() != "Escape" && ev.key() != "Tab" { ev.prevent_default(); return; }
                // From the title straight into the text, past the editor's buttons, which
                // Shift+Tab reaches from there; Enter too.
                let on = match ev.key().as_str() {
                    "Tab" => !ev.shift_key(),
                    "Enter" => !(ev.ctrl_key() || ev.meta_key() || ev.is_composing()),
                    _ => false,
                };
                if on && target_with(&ev, "data-title").is_some() && focus_text() { ev.prevent_default(); }
                if ev.key() == "Escape" { ev.prevent_default(); ev.stop_propagation(); close(); }
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) { ev.prevent_default(); make(); }
            }
            on:click=move |ev| {
                if let Some(b) = target_with(&ev, "data-split") {
                    split.set(Split::ALL.into_iter().find(|x| format!("{x:?}") == b));
                }
                if let Some(b) = target_with(&ev, "data-keys")
                    && let Some(Asked { name, .. }) = untrack(key_asked)
                {
                    values.update(|v| v.retain(|(n, _)| *n != name));
                    if b == "count" {
                        set_value(name, untrack(counting));
                    }
                    redraw.update(|n| *n += 1);
                }
                if target_with(&ev, "data-fill").is_some() {
                    like::fill_in();
                }
                if target_with(&ev, "data-start-text").is_some() {
                    like::take_text();
                    crate::keyboard::drawn(focus_text);
                }
                // Switched between Rich text and Markdown: on in the text.
                if crate::shell::around(&ev, ".seg.mode button").is_some() {
                    crate::keyboard::drawn(focus_text);
                }
                // Before it opens or closes.
                if target_with(&ev, "data-more").is_some() {
                    let open = doc().and_then(|d| d.query_selector(".make-items details[open]").ok().flatten()).is_some();
                    crate::state::save(MORE, if open { "" } else { "open" });
                }
            }
            on:input=given
            on:change=given
            // To another part of the page: back in the form, the keyboard is here again. A
            // control only drawn again has nothing the keyboard goes to.
            on:focusout=move |ev| if ev.related_target().is_some() {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
                if let Some(at) = e.and_then(|e| crate::keyboard::held(FORM, &e)) {
                    LEFT_AT.set(Some((left_as(), at)));
                }
            }>
            {head}
            <div class="asked" inner_html=controls></div>
            {crate::effects::part(far_rows)}
            {is_new.then(|| view! { <div class="asked" inner_html=more></div> })}
            {(!is_new).then(|| view! { <div class="asked" inner_html=preview></div> })}
            {crate::effects::part(command)}
            {crate::effects::part(move || Some(st().said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text" role="alert">{crate::shell::said(&e)}</p> }))}
            <div class="form-actions"
            on:click=move |ev| match target_with(&ev, "data-act").as_deref() {
                Some("make") => make(),
                Some("cancel") => close(),
                _ => {}
            }><span class="btns" inner_html=move || {
                let n = items().len();
                let m = missing();
                let busy = busy.get();
                let spinner = if busy { crate::icons::spinner_html() } else { String::new() };
                let ready = n > 0 && m.is_empty() && !busy;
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
                    "<button type=\"button\" class=\"primary\" data-act=\"make\" aria-keyshortcuts=\"Control+Enter\" title=\"{}\"{} aria-busy=\"{busy}\">{spinner}{label}</button><button type=\"button\" data-act=\"cancel\">Cancel</button>",
                    escape(&tip), if ready { "" } else { " disabled" }
                )
            }></span>
            {crate::effects::part(move || like::text_note().map(|n| view! { <span class="error-text warn" role="status">{n}</span> }))}
            // Beside the buttons, which stay where they are under the pointer.
            <span role="status" class=move || if armed.get() { "notice" } else { "muted" }>{crate::effects::part(move || {
                let (n, m) = (items().len(), missing());
                if armed.get() {
                    crate::leave::AGAIN.to_string()
                } else if n == 0 {
                    "Nothing to make: a heading alone stays the document's; choose the text under it too".to_string()
                } else if m.is_empty() {
                    let does = if is_new { "creates" } else { "makes" };
                    format!("Ctrl+Enter {does}")
                } else if is_new {
                    format!("Give {} first", m.join(", "))
                } else {
                    format!("Give {} for every item", m.join(", "))
                }
            })}</span></div>
        </div>
    }
    .into_any()
}

/// The control a refusal is about: the field it names, the title, the file (`file`: the
/// one asked for); empty when it is about none of them.
fn about(message: &str, file: &str) -> String {
    if tyr_core::api::create::other_code_there("conflict", message) {
        return "[data-place]".to_string();
    }
    let field = (message.split_once("field '")).and_then(|(_, m)| Some(m.split_once('\'')?.0));
    match field {
        Some("title") => "[data-title]".to_string(),
        Some(f) => format!("[data-value=\"{f}\"], [data-own=\"{f}\"]"),
        None if message.starts_with("the title ") => "[data-title]".to_string(),
        None if !file.is_empty() && message.contains(file)
            || [
                " file type",
                " files (",
                " file path",
                "outside the project",
            ]
            .iter()
            .any(|w| message.contains(w)) =>
        {
            "[data-file]".to_string()
        }
        None => String::new(),
    }
}

/// The value of attribute `attr` on the element an event came from or the nearest
/// element around it that has one.
pub(crate) fn target_with(ev: &web_sys::Event, attr: &str) -> Option<String> {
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

/// What the nearest item of a new item's type links to: offered first, never chosen.
#[derive(Clone, Debug, PartialEq)]
struct Near {
    /// Its id, `PROJECT:ID` in another project.
    target: String,
    /// The name of the item that links to it.
    of: String,
}

impl Near {
    /// `shown`, the target's name and title, with where it is from.
    fn said(&self, shown: &str) -> String {
        format!("{shown} (as {})", self.of)
    }
}

/// A link a new item needs: its type, the items it may reach (id, shown), and what is first
/// among them.
#[derive(Debug, PartialEq)]
struct LinkChoice {
    name: String,
    targets: Vec<(String, String)>,
    near: Option<Near>,
    /// Chosen when the form opens: the item a downstream one was asked for from.
    start: Option<String>,
    /// The types it may reach.
    to: Vec<String>,
    /// Some of them are another project's: the server finds the targets (`targets` is
    /// empty), written `PROJECT:ID` there.
    far: bool,
    /// `Some` where the item can do without it: what stands beside it ([`beside_optional`]).
    optional: Option<String>,
}

impl LinkChoice {
    /// Whether the target `x` (its id, `PROJECT:ID` in another project), chosen for another
    /// type, is one of this link too.
    fn reaches(&self, x: &str) -> bool {
        if !self.far {
            return self.targets.iter().any(|(t, _)| t == x);
        }
        untrack(|| crate::finder::known(x)).is_some_and(|i| {
            let ty = match &i.project {
                // Any type of that project, or this one.
                Some(p) if self.to.contains(&format!("{p}:*")) => return true,
                Some(p) => format!("{p}:{}", i.item_type),
                None => i.item_type,
            };
            self.to.contains(&ty)
        })
    }

    /// Offer the target `to` of the item the new one is like, named `names`: several, joined
    /// by commas, are one choice.
    fn own(&mut self, to: String, names: String) {
        self.near = None;
        if to.contains(',') {
            if std::mem::take(&mut self.far) {
                self.targets.clear();
            }
            self.targets.insert(0, (to, names));
        } else if let Some(k) = self.targets.iter().position(|(t, _)| *t == to) {
            self.targets[..=k].rotate_right(1);
        }
    }

    /// Start on the target `id`, first, where the link may reach it.
    fn prefer(&mut self, id: &str) {
        if self.far {
            self.start = Some(id.to_string());
        } else if let Some(k) = self.targets.iter().position(|(t, _)| t == id) {
            self.targets[..=k].rotate_right(1);
            self.start = Some(id.to_string());
        }
    }
}

/// A link a new item is asked for: the types it may reach, and whether an item can do
/// without it.
#[derive(Debug, PartialEq)]
struct LinkRule {
    name: String,
    to: Vec<String>,
    /// `Some` where the item can do without it: what stands beside it.
    optional: Option<String>,
}

/// What stands beside a link that an item can do without, by what the model requires of it
/// (`require_outgoing`): the links that can stand in for it, or that not every item needs it.
fn beside_optional(name: &str, rule: &Value) -> Option<String> {
    let rule = rule.as_object()?;
    let all = rule.get("any_of").and_then(Value::as_array);
    let others: Vec<&str> = (all.into_iter().flatten())
        .filter_map(Value::as_str)
        .filter(|n| *n != name)
        .collect();
    let excused = (rule.get("except").and_then(Value::as_array)).is_some_and(|e| !e.is_empty());
    Some(match (others.as_slice(), excused) {
        ([], _) => NOT_NEEDED.to_string(),
        (o, false) => format!("this or {} is needed", o.join(" or ")),
        (o, true) => format!("this or {}; not every item needs one", o.join(" or ")),
    })
}

/// The links an item of type `t` must have by the model `m`, an error without: each one's
/// name and the types it may reach. One the rule excuses some items from (`except`), or
/// that another link can stand in for (`any_of`), is offered and may be left out.
fn link_rules(m: &Value, t: &str) -> Vec<LinkRule> {
    let list = |v: &Value| -> Vec<String> {
        (v.as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    (m["links"].as_array().into_iter().flatten())
        .filter(|l| l["require_outgoing"] == true || l["require_outgoing"]["severity"] == "error")
        .filter(|l| {
            let from = list(&l["from"]);
            from.is_empty() || from.iter().any(|f| f == t)
        })
        .map(|l| LinkRule {
            name: l["name"].as_str().unwrap_or("").to_string(),
            to: list(&l["to"]),
            optional: beside_optional(l["name"].as_str().unwrap_or(""), &l["require_outgoing"]),
        })
        .collect()
}

/// What each of `rules` ([`link_rules`]) may reach in `idx`; of one that may go to another
/// project, only what is offered first: the target that the nearest item of type `t` with
/// such a link has (`near`: the document's items, nearest first).
fn link_choices_in(
    idx: &crate::state::Index,
    near: &[(String, String)],
    t: &str,
    rules: Vec<LinkRule>,
) -> Vec<LinkChoice> {
    let choice = |LinkRule { name, to, optional }: LinkRule| {
        let far = to.iter().any(|t| t.contains(':'));
        if far {
            let near = (near.iter().filter(|(_, x)| x == t))
                .filter_map(|(id, _)| idx.find(id))
                .flat_map(|r| r.links.iter().map(move |l| (r, l)))
                .filter(|(_, l)| l.ty == name)
                .find_map(|(r, l)| {
                    let target = match &l.project {
                        Some(p) => format!("{p}:{}", l.target),
                        None => idx.find(&l.target).filter(|r| !r.obsolete)?.id.clone(),
                    };
                    Some(Near {
                        target,
                        of: r.name(),
                    })
                });
            return LinkChoice {
                name,
                targets: Vec::new(),
                near,
                start: None,
                to,
                far,
                optional,
            };
        }
        let mut targets: Vec<(String, String)> = (idx.rows.iter())
            .filter(|r| !r.obsolete && (to.is_empty() || to.contains(&r.ty)))
            .map(|r| {
                let title = r.title.clone().unwrap_or_default();
                (r.id.clone(), format!("{} {title}", r.name()))
            })
            .collect();
        let first = (near.iter().filter(|(_, x)| x == t))
            .filter_map(|(id, _)| idx.find(id))
            .flat_map(|r| r.links.iter().map(move |l| (r, l)))
            .filter(|(_, l)| l.ty == name && l.project.is_none())
            .find_map(|(r, l)| Some((r, targets.iter().position(|(id, _)| *id == l.target)?)));
        let near = first.map(|(r, k)| {
            targets[..=k].rotate_right(1);
            Near {
                target: targets[0].0.clone(),
                of: r.name(),
            }
        });
        LinkChoice {
            name,
            targets,
            near,
            start: None,
            to,
            far,
            optional,
        }
    };
    rules.into_iter().map(choice).collect()
}

/// The row of a link that may go to other projects: a box that finds its targets; where
/// there is none, that is said, and which projects could not be looked in.
fn far_row(
    t: &str,
    l: LinkChoice,
    mark: String,
    nothing: RwSignal<Vec<(String, Vec<String>)>>,
    near: RwSignal<Vec<(String, Near, String)>>,
    links: RwSignal<Vec<(String, String)>>,
    set: Callback<(String, Option<String>)>,
) -> AnyView {
    let name = StoredValue::new(l.name.clone());
    let ask = FindArgs {
        from: vec![t.to_string()],
        link: Some(l.name.clone()),
        ..Default::default()
    };
    let ask = Signal::stored(ask);
    let now = crate::effects::memo(move || {
        let n = name.get_value();
        links.with(|l| {
            (l.iter().find(|(x, _)| *x == n)).map_or_else(String::new, |(_, t)| t.clone())
        })
    });
    let none = crate::effects::memo(move || {
        let n = name.get_value();
        nothing.with(|x| {
            x.iter()
                .find(|(m, _)| *m == n)
                .map(|(_, u)| none_to_link(u))
        })
    });
    let first = crate::effects::memo(move || {
        let n = name.get_value();
        let (_, near, hash) = near.with(|x| x.iter().find(|(m, ..)| *m == n).cloned())?;
        Some(crate::finder::First {
            item: crate::finder::known(&near.target)?,
            said: near.said(""),
            hash,
        })
    });
    let pick = Callback::new(move |(i, hash): (tyr_core::api::ItemSummary, String)| {
        let to = crate::finder::value(&i);
        st().seen.update(|s| s.chosen(&to, &hash));
        set.run((name.get_value(), Some(to)));
    });
    let optional = l.optional;
    let label = l.name;
    view! {
        <div class="row far"><span class="label" aria-hidden="true">{label.clone()}</span>
            {crate::effects::part(move || match none.get() {
                Some(none) => view! { <span class="muted">{none}</span> }.into_any(),
                None => view! {
                    {crate::finder::target_box_with(&label, ask, now.into(), first.into(), pick)}
                    {optional.clone().map(|beside| view! {
                        {crate::effects::part(move || now.with(|n| !n.is_empty()).then(|| view! {
                            <button type="button" class="icon sm" title="Leave the link out" aria-label="Leave the link out"
                                on:click=move |_| set.run((name.get_value(), None))>{crate::icons::icon(crate::icons::Icon::X)}</button>
                        }))}
                        <span class="muted hint">{beside}</span>
                    })}
                }.into_any(),
            })}
            <span class="far-mark" inner_html=mark></span>
        </div>
    }
    .into_any()
}

/// Beside a link the model does not ask of every item.
const NOT_NEEDED: &str = "not every item needs it";

/// For each link that `create` is sent with `a`, the version its target was chosen at; of
/// several items none counts as reviewed.
fn links_read(a: &Value, seen: &crate::finder::Seen) -> Value {
    let read = |l: &Value| Some(seen.of(l.as_str()?.split_once('=')?.1));
    let links = a["link"].as_array().into_iter().flatten();
    links.map(|l| read(l).unwrap_or_default()).collect()
}

/// What stands in place of a choice when no item can be linked to; `unavailable`: the
/// projects that could not be looked in.
fn none_to_link(unavailable: &[String]) -> String {
    match unavailable {
        [] => "no item to link to yet: link it later".to_string(),
        u => format!("not available: {}; link it later", u.join(", ")),
    }
}

/// A required link's row: its targets, `now` chosen, or nothing yet.
fn link_row(l: &LinkChoice, now: Option<&str>) -> String {
    let name = escape(&l.name);
    if l.targets.is_empty() {
        return format!(
            "<p class=\"row\"><span class=\"label\">{name}</span><span class=\"muted\">{}</span></p>",
            none_to_link(&[])
        );
    }
    let mut opts = String::new();
    for (id, label) in &l.targets {
        let near = l.near.as_ref().filter(|n| n.target == *id);
        let label = near.map_or_else(|| label.clone(), |n| n.said(label));
        opts.push_str(&format!(
            "<option value=\"{}\"{}>{}</option>",
            escape(id),
            if now == Some(id) { " selected" } else { "" },
            escape(&label)
        ));
    }
    if let Some(beside) = &l.optional {
        let beside = escape(beside);
        return format!(
            "<label class=\"row\"><span class=\"label\">{name}</span><select data-link=\"{name}\"><option value=\"\">None</option>{opts}</select><span class=\"muted hint\">{beside}</span></label>"
        );
    }
    let (class, sel) = match now {
        None => (UNCHOSEN, " selected"),
        Some(_) => ("", ""),
    };
    format!(
        "<label class=\"row\"><span class=\"label\">{name}</span><select required{class} data-link=\"{name}\"><option value=\"\"{sel} disabled>Choose…</option>{opts}</select></label>"
    )
}

/// The row with the item's type, the `now`-th of `types` chosen.
fn type_row(types: &[String], now: usize) -> String {
    let mut h =
        "<label class=\"row\"><span class=\"label\">Type</span><select data-type>".to_string();
    for (k, x) in types.iter().enumerate() {
        let sel = if k == now { " selected" } else { "" };
        h.push_str(&format!(
            "<option value=\"{k}\"{sel}>{}</option>",
            escape(x)
        ));
    }
    h.push_str("</select></label>");
    h
}

/// Where the browser keeps whether **More fields** is unfolded.
const MORE: &str = "tyr-more-fields";

/// [`field_row_in`], named as the model shows the field and its values.
pub(crate) fn field_row(t: &str, n: &Asked, now: &str) -> String {
    let value = |v: &str| crate::words::value_text(&TypeOf::own(t), &n.name, &json!(v));
    field_row_in(
        n,
        &crate::words::name_text(&TypeOf::own(t), &n.name),
        &value,
        now,
    )
}

/// The row of the field `n` of a new item, `shown` its name and `now` its value: its fixed
/// values (each as `value` shows it) to choose one of, or boxes to tick several, and one held
/// that the model has no longer, said to be so; a text area for several lines; else typed.
fn field_row_in(n: &Asked, shown: &str, value: &dyn Fn(&str) -> String, now: &str) -> String {
    let (name, shown) = (escape(&n.name), escape(shown));
    let label = format!("<span class=\"label\">{shown}</span>");
    let needed = if n.optional { "" } else { " required" };
    if n.typed() {
        let named = format!("{needed} data-k=\"0\" data-own=\"{name}\"");
        // HTML drops a line break right after the tag.
        if n.kind == "text" || n.kind == "markdown" {
            return format!(
                "<label class=\"row tall\">{label}<textarea class=\"long wide\" rows=\"3\" spellcheck=\"true\"{named}>\n{}</textarea></label>",
                escape(now)
            );
        }
        let takes = match (n.kind == n.hint, n.multiple) {
            (_, true) => "several, separated by commas".to_string(),
            (true, _) => crate::edit::placeholder(&n.kind),
            _ => format!("as {}", n.hint),
        };
        return format!(
            "<label class=\"row\">{label}<input type=\"text\" class=\"wide\"{named} placeholder=\"{}\" value=\"{}\"></label>",
            escape(&takes),
            escape(now)
        );
    }
    // What the user had chosen stays in sight, said to be gone, until another is chosen.
    let lost = n.lost(now);
    let gone = |v: &str| escape(&format!("{v}: no longer in the model"));
    if n.multiple {
        let on = |v: &String| now.split(',').any(|x| x == v);
        let lost = lost.iter().map(|v| {
            format!(
                "<label class=\"check lost\"><input type=\"checkbox\" aria-invalid=\"true\" data-value=\"{name}\" value=\"{}\" checked>{}</label>",
                escape(v),
                gone(v)
            )
        });
        let boxes: String = (n.values.iter())
            .map(|v| {
                format!(
                    "<label class=\"check\"><input type=\"checkbox\" data-value=\"{name}\" value=\"{}\"{}>{}</label>",
                    escape(v),
                    if on(v) { " checked" } else { "" },
                    escape(&value(v))
                )
            })
            .chain(lost)
            .collect();
        return format!(
            "<div class=\"row\">{label}<span class=\"choices\" role=\"group\" aria-label=\"{shown}\">{boxes}</span></div>"
        );
    }
    let opts: String = (n.values.iter())
        .map(|v| {
            format!(
                "<option value=\"{}\"{}>{}</option>",
                escape(v),
                if v == now { " selected" } else { "" },
                escape(&value(v))
            )
        })
        .collect();
    let (class, none) = match (n.optional, now.is_empty()) {
        (true, _) => ("", "<option value=\"\">None</option>"),
        (_, true) => (
            UNCHOSEN,
            "<option value=\"\" selected disabled>Choose…</option>",
        ),
        _ => ("", "<option value=\"\" disabled>Choose…</option>"),
    };
    let (class, lost) = match lost.first() {
        Some(v) => (
            UNCHOSEN,
            format!(
                "<option value=\"{}\" selected disabled>{}</option>",
                escape(v),
                gone(v)
            ),
        ),
        None => (class, String::new()),
    };
    format!(
        "<label class=\"row\">{label}<select{needed}{class} data-value=\"{name}\">{none}{lost}{opts}</select></label>"
    )
}

/// The values ticked in the group of boxes `e` is one of.
pub(crate) fn ticked(e: &web_sys::Element) -> String {
    let group = e.closest(".choices").ok().flatten();
    let on = group.and_then(|g| g.query_selector_all("input:checked").ok());
    let on = on
        .iter()
        .flat_map(|l| (0..l.length()).filter_map(|k| l.item(k)));
    let values: Vec<String> = on
        .filter_map(|n| Some(n.dyn_into::<web_sys::HtmlInputElement>().ok()?.value()))
        .collect();
    values.join(",")
}

/// The attributes of a select nothing is chosen in yet.
const UNCHOSEN: &str = " class=\"unchosen\" aria-invalid=\"true\"";

/// Show that the select `e` still needs a choice, or no longer does.
pub(crate) fn mark_unchosen(e: &web_sys::Element, unchosen: bool) {
    let _ = (e.class_list()).toggle_with_force("unchosen", unchosen);
    let _ = match unchosen {
        true => e.set_attribute("aria-invalid", "true"),
        false => e.remove_attribute("aria-invalid"),
    };
}

/// A new item's text in the editor an item's text is edited in, as rich text or Markdown.
/// Its title is asked for above it: a heading the text is given with (pasted) goes there
/// while that is empty.
fn text_row(label: String, file: String, armed: RwSignal<bool>) -> AnyView {
    use crate::wysiwyg::{Headings, rich_editor};
    let text = RwSignal::from(st().text);
    let rich = RwSignal::new(crate::state::saved("tyr-editor").as_deref() != Some("plain"));
    let titled = file.is_empty() || is_markdown(&file);
    let typed = move |md: String, done: bool| {
        armed.set(false);
        let state = st();
        if state.said.with_untracked(|x| !x.is_empty()) {
            state.said.set(String::new());
        }
        let first = (titled && done && state.title.with_untracked(|t| t.trim().is_empty()))
            .then(|| heading_and_rest(&md))
            .flatten();
        let Some((title, rest, _)) = first else {
            return text.set(md);
        };
        if let Some(i) =
            doc().and_then(|d| d.query_selector(".make-items [data-title]").ok().flatten())
            && let Some(i) = i.dyn_ref::<web_sys::HtmlInputElement>()
        {
            i.set_value(&title);
        }
        state.title.set(title);
        text.set(rest);
        crate::keyboard::drawn(focus_text);
    };
    let changed = Callback::new(move |md: String| typed(md, true));
    let area = label.clone();
    view! {
        <div class="row tall"><span class="label" aria-hidden="true">{label.clone()}</span>
            <div class="wide item-text">
                {crate::edit::mode_switch(rich, Signal::stored(false))}
                {like::start_text()}
                {crate::effects::part(move || if rich.get() {
                    // Ctrl+Enter is the form's, as in its other fields.
                    rich_editor(text, Signal::stored(label.clone()), changed, Callback::new(|()| ()), Some((file.clone(), file.clone())), Headings::Below)
                } else {
                    view! {
                        <textarea class="plain" rows="8" spellcheck="true" aria-label=area.clone()
                            prop:value=move || text.get()
                            on:input=move |ev| typed(event_target_value(&ev), false)
                            on:change=move |ev| typed(event_target_value(&ev), true)></textarea>
                    }.into_any()
                })}
                <p class="muted small" class:invisible=move || text.with(|t| !t.trim().is_empty())>"Empty: the template's text, to be replaced later"</p>
            </div>
        </div>
    }
    .into_any()
}

/// The keyboard into the text's editor, after what is there.
fn focus_text() -> bool {
    let e = doc().and_then(|d| {
        (d.query_selector(".make-items .item-text :is(.rich, textarea.plain)")
            .ok())
        .flatten()
    });
    let Some(e) = e.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) else {
        return false;
    };
    crate::keyboard::give(&e);
    let sel = web_sys::window().and_then(|w| w.get_selection().ok().flatten());
    if let (Some(sel), Some(last)) = (sel, e.last_element_child())
        && e.class_list().contains("rich")
    {
        let _ = sel.select_all_children(&last);
        let _ = sel.collapse_to_end();
    }
    true
}

/// The form open now, and its text ([`LEFT_AT`]).
fn left_as() -> (u32, String) {
    (st().gone.get_untracked(), st().text.get_untracked())
}

/// A new item's place: the `offered` ones to choose from (the first is where the form was
/// opened for), said when there is one; when the heading it was for is `gone`, that is said
/// and nothing is chosen.
fn place_row(offered: &[(new_item::Spot, String)], gone: Option<String>) -> String {
    let now = untrack(|| st().new.with(|n| n.as_ref().and_then(|n| n.at.clone())));
    let mut h = String::new();
    if let Some(g) = gone.filter(|_| now.is_none()) {
        h.push_str(&format!(
            "<p class=\"error-text\" role=\"alert\">{} is no longer in the document: choose the place again</p>",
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
    let words: Vec<String> = offered.iter().map(|(_, w)| w.clone()).collect();
    let titled = new_item::titled(&words);
    for (k, ((at, _), words)) in offered.iter().zip(&titled).enumerate() {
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
            UNCHOSEN,
            "<option value=\"\" selected disabled>Choose…</option>",
        ),
        Some(_) => ("", ""),
    };
    h.push_str(&format!(
        "<label class=\"row\"><span class=\"label\">Place</span><select data-place{class}>{none}{opts}</select></label>"
    ));
    h
}

/// Bring the form into view once it is drawn, the keyboard where it was in it when it was
/// left; `opened` for the first time: in its first control (a new item's title; else what
/// still needs a choice first).
pub(super) fn show_form(opened: bool) {
    crate::keyboard::drawn(move || {
        show_in(opened, 30);
        true
    });
}

/// The document or page it stands on may have to be drawn first: looked for with each frame.
fn show_in(opened: bool, tries: u32) {
    let Some(f) = doc().and_then(|d| d.query_selector(".make-items").ok().flatten()) else {
        if tries > 0 && opened_now() {
            request_animation_frame(move || show_in(opened, tries - 1));
        }
        return;
    };
    let opts = web_sys::ScrollIntoViewOptions::new();
    // Taller than the window: from its top.
    let tall = web_sys::window()
        .and_then(|w| w.inner_height().ok()?.as_f64())
        .is_some_and(|h| f.get_bounding_client_rect().height() > h - 120.0);
    opts.set_block(match tall {
        true => web_sys::ScrollLogicalPosition::Start,
        false => web_sys::ScrollLogicalPosition::Nearest,
    });
    // The first the selectors find, in their order.
    let find = |sel: &str| f.query_selector(sel).ok().flatten();
    // What a document is asked first, while it is empty; else the item's title.
    let empty = |sel: &str| {
        let e = find(sel)?;
        (e.dyn_ref::<web_sys::HtmlInputElement>()?.value().is_empty()).then_some(e)
    };
    let form = left_as();
    let left = LEFT_AT.with_borrow(|l| l.clone().filter(|(f, _)| *f == form));
    if left.is_some_and(|(_, at)| at.give(FORM, true)) {
        f.scroll_into_view_with_scroll_into_view_options(&opts);
        return;
    }
    let first = empty("[data-file]").or_else(|| empty("[data-doc-title]"));
    let first = first
        .or_else(|| find("[data-title]"))
        .or_else(|| match opened {
            true => find("select.unchosen, .seg button.active, select, input"),
            false => find("select, input"),
        });
    if let Some(e) = first.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
        crate::keyboard::give(&e);
    }
    // After the focus, which scrolls too.
    f.scroll_into_view_with_scroll_into_view_options(&opts);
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

/// The keyboard to the form's control `sel`, once drawn. Without one it stays where it is,
/// or goes back to the button pressed, which lost it while it waited.
fn show_answer(sel: String) {
    crate::keyboard::drawn(move || {
        let find = |sel: &str| {
            let sel = format!(".make-items :is({sel})");
            doc().and_then(|d| d.query_selector(&sel).ok().flatten())
        };
        let e = (Some(&sel).filter(|s| !s.is_empty())).and_then(|s| find(s));
        let there = sel.is_empty() || e.is_some();
        let e = e.or_else(|| {
            let lost = doc()
                .and_then(|d| d.active_element())
                .is_none_or(|e| e.tag_name() == "BODY");
            lost.then(|| find("[data-act=make]")).flatten()
        });
        if let Some(e) = e.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            // One of the folded fields: a control not shown takes no keyboard.
            if let Some(more) = e.closest("details").ok().flatten() {
                let _ = more.set_attribute("open", "");
            }
            crate::keyboard::give(&e);
        }
        there
    });
}

/// `w` for a POSIX shell. One of the characters that need no quotes begins a comment (`#`), or, in
/// zsh, stands for the path of a program (`=`), where it is a word's first.
fn posix(w: &str) -> String {
    let plain = match w.starts_with(['#', '=']) {
        true => "",
        false => "-_./:=,+@%#",
    };
    shell::single_quoted(w, plain)
}

/// `w` as one word for a shell of the computer with the project ([`shell::set_windows`]).
pub(crate) fn shell_word(w: &str) -> Word {
    shell::word(w, posix)
}

/// `flag w`, the word as [`shell_word`] writes it ([`shell::option`]).
pub(crate) fn option(flag: &str, w: &str) -> Word {
    shell::option(flag, w, posix)
}

/// [`option`] of a flag that reads standard input for `-`: a text that is only that has a line
/// break after it, which tyr doesn't write.
pub(super) fn text_option(flag: &str, text: &str) -> Word {
    option(flag, if text == "-" { "-\n" } else { text })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="bb15fc5a-0eaf-4ed6-83dd-b5cc1c894ca2" type="unittest">
    /// The commands shown are for the shells of the computer the server runs on: each greeting
    /// says whether that is Windows, before anything is drawn from it. For any other a word is
    /// quoted as it was, `#` being no reason to.
    /// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn commands_are_for_the_servers_shells() {
        for code in [include_str!("../main.rs"), include_str!("../state.rs")] {
            let set = code
                .find("tyr_core::shell::set_windows(h.windows);")
                .unwrap();
            let after = code[set..].lines().nth(1).unwrap();
            assert!(after.contains("hello.set(Some(h));"), "{after}");
        }
        if !cfg!(windows) {
            assert_eq!(shell_word("a#b,c=%"), "a#b,c=%");
            assert_eq!(shell_word("it's $5"), "'it'\\''s $5'");
            assert_eq!(shell_word(""), "''");
        }
    }

    /// <tyr-item id="4885274c-fde3-4459-8f13-e1c7b2e20f79" type="unittest">
    /// The other fields of a new item have the controls their kinds need: a choice that
    /// starts on none and may go back to it, a box per value of several, an area for text of
    /// several lines, which keeps an empty first line, and a line that says what it takes;
    /// a required one starts on a choice to make. A value held that the model has no longer is
    /// shown as such, chosen or ticked, never another in its place. They come after everything asked for, a
    /// refusal about one unfolds them, and a click in one is none on a reference.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn other_fields_have_their_controls() {
        let m = json!({"items": [{"name": "req", "fields": [
            {"name": "asil", "type": "enum", "values": ["qm", "a"], "required": true},
            {"name": "status", "type": "enum", "values": ["draft", "ok"]},
            {"name": "markets", "type": "enum", "values": ["eu", "us"], "multiple": true},
            {"name": "why", "type": "markdown"},
            {"name": "speed", "type": "float"},
            {"name": "tags", "type": "string", "multiple": true},
            {"name": "part", "type": "pattern", "regex": "P-\\d+"}
        ]}]});
        let f = asked(&m, "req");
        let row = |k: usize, now: &str| field_row_in(&f[k], "Name", &|v| v.to_uppercase(), now);
        assert!(row(0, "").contains("<select required class=\"unchosen\""));
        assert!(row(0, "").contains("selected disabled>Choose…"));
        let one = row(1, "ok");
        assert!(one.contains("<option value=\"\">None</option>"), "{one}");
        assert!(one.contains("<option value=\"ok\" selected>OK</option>"));
        assert!(!row(1, "").contains("unchosen") && !row(1, "").contains("required"));
        let several = row(2, "us");
        assert_eq!(several.matches("type=\"checkbox\"").count(), 2);
        assert!(several.contains("value=\"us\" checked>US"), "{several}");
        // The browser shows the first choice where none is selected.
        let gone = row(0, "d<");
        assert!(gone.contains("class=\"unchosen\" aria-invalid=\"true\""));
        assert!(
            gone.contains("value=\"d&lt;\" selected disabled>d&lt;: no longer in the model<"),
            "{gone}"
        );
        assert_eq!(gone.matches(" selected").count(), 1);
        let gone = row(1, "final");
        assert!(gone.contains(">None</option><option value=\"final\" selected disabled>final: no"));
        let gone = row(2, "eu,cn");
        assert_eq!(gone.matches(" checked>").count(), 2, "{gone}");
        assert!(gone.contains("value=\"cn\" checked>cn: no longer in the model<"));
        assert!(row(3, "\nA <b>").contains(">\n\nA &lt;b&gt;</textarea>"));
        assert!(row(4, "").contains("placeholder=\"a number, such as 2.5\""));
        assert!(row(5, "").contains("several, separated by commas"));
        assert!(row(6, "P-1").contains("placeholder=\"as P-\\d+\" value=\"P-1\""));

        let code = include_str!("form.rs");
        let at = |what: &str| code.find(what).unwrap_or_else(|| panic!("no {what}"));
        // The document reads a click on that attribute as one on a reference to an item.
        assert!(!code.contains(concat!("data-", "item=")));
        assert!(at("{crate::effects::part(far_rows)}\n") < at("inner_html=more>"));
        let show = &code[at("fn show_answer(")..];
        assert!(show.find("closest(\"details\")") < show.find("keyboard::give(&e)"));
    }

    /// <tyr-item id="a75f8563-29ea-4a4d-b38b-ffae663bf283" type="unittest">
    /// The form sends the links chosen once for several new items as not reviewed, and those of
    /// one item as reviewed.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_for_several_items_wait() {
        let code = include_str!("form.rs");
        let sends = concat!(r#""link": link, "unrev"#, r#"iewed": n > 1}"#);
        assert_eq!(code.matches(sends).count(), 1);
    }

    /// <tyr-item id="feed68f6-1526-4d5d-96ea-72ffb35b5c9e" type="unittest">
    /// Each link sent with a new item names the version its target was chosen at, in the order of
    /// the links, also of an item of another project; one whose version is not known, as in a draft
    /// of an earlier tyr, names none.
    /// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn each_link_names_the_version_chosen() {
        let mut seen = crate::finder::Seen::default();
        seen.chosen("lib:2", "h2");
        seen.chosen("1", "h1");
        let a = json!({"link": ["refines=1", "tests=3", "refines=lib:2"]});
        assert_eq!(links_read(&a, &seen), json!(["h1", "", "h2"]));
        assert_eq!(links_read(&json!({"items": []}), &seen), json!([]));
        let code = include_str!("form.rs");
        // Last: what the item is like takes links of its own out.
        let at = |s: &str| code.find(s).unwrap();
        assert!(at("like::args(l, f, beside") < at("links_read(&a, s)"));
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c837" type="unittest">
    /// The target of the item a new one is like stands first; several of one type are one
    /// choice, also of another project's items. A form that is like none is unchanged by it.
    /// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_as_the_original_are_offered() {
        let choice = |far: bool| LinkChoice {
            name: "refines".into(),
            targets: match far {
                true => Vec::new(),
                false => vec![("a".into(), "A".into()), ("b".into(), "B".into())],
            },
            near: None,
            start: None,
            to: vec!["sys".into()],
            far,
            optional: None,
        };
        let mut one = choice(false);
        one.own("b".into(), "B".into());
        assert!(one.reaches("a") && one.reaches("b"));
        let row = link_row(&one, Some("b"));
        assert!(row.contains("Choose…</option><option value=\"b\" selected>B<"));
        let mut two = choice(false);
        two.own("a,b".into(), "A, B".into());
        let row = link_row(&two, Some("a,b"));
        assert!(row.contains("<option value=\"a,b\" selected>A, B<") && two.reaches("a"));
        let mut far = choice(true);
        far.own("p/q:a".into(), "p/q:A".into());
        assert!(far.far && far.targets.is_empty());
        far.own("p/q:a,p/q:b".into(), "p/q:A, p/q:B".into());
        assert!(!far.far && far.reaches("p/q:a,p/q:b"));
    }

    /// <tyr-item id="37c39d0c-733a-4038-ac7e-9270ebefa4a7" type="unittest">
    /// A required link starts on nothing chosen, the target that the nearest item of the type
    /// in the document has first, once and named as that item's; without such an item, or none
    /// with that link, the targets as they are, never an obsolete one. Asked for downstream it
    /// starts on that item. One with nothing to link to says so instead of asking.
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
            status_otherwise: false,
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
            row("r4", "req", Some("s3")),
            Row {
                obsolete: true,
                ..row("s3", "sys", None)
            },
        ];
        let idx = Index::new(rows, Default::default(), 1);
        let m = json!({"links": [
            {"name": "refines", "from": ["req"], "to": ["sys"], "require_outgoing": true},
            {"name": "about", "from": ["req"], "to": ["plan"], "require_outgoing": true},
            {"name": "relates", "from": [], "to": []}
        ]});
        assert!(link_rules(&m, "sys").is_empty());
        let near = |ids: &[(&str, &str)]| -> LinkChoice {
            let near: Vec<(String, String)> = ids
                .iter()
                .map(|(i, t)| (i.to_string(), t.to_string()))
                .collect();
            let mut c = link_choices_in(&idx, &near, "req", link_rules(&m, "req"));
            assert_eq!((c.len(), c[1].targets.len()), (2, 0));
            assert!(link_row(&c[1], None).contains("no item to link to yet"));
            c.remove(0)
        };
        let c = near(&[("s1", "sys"), ("r3", "req"), ("r2", "req"), ("r1", "req")]);
        let as_r2 = Near {
            target: "s2".into(),
            of: "R2".into(),
        };
        assert_eq!((c.near.as_ref(), &c.start), (Some(&as_r2), &None));
        let ids = |c: &LinkChoice| -> Vec<String> {
            c.targets.iter().map(|(id, _)| id.clone()).collect()
        };
        assert_eq!(ids(&c), ["s2", "s1"]);
        let row = link_row(&c, c.start.as_deref());
        assert!(
            row.contains("selected disabled>Choose…</option><option value=\"s2\">S2 T (as R2)<"),
            "{row}"
        );
        assert_eq!(row.matches("(as ").count(), 1);
        // Downstream: the item it was asked for from, chosen; the neighbour's after it.
        let mut down = near(&[("r2", "req")]);
        down.prefer("s1");
        assert_eq!(
            (down.start.as_deref(), ids(&down)[0].as_str()),
            (Some("s1"), "s1")
        );
        let row = link_row(&down, down.start.as_deref());
        assert!(!row.contains("unchosen") && row.contains("value=\"s1\" selected>S1 T<"));
        // One the link may not reach is not chosen.
        down.prefer("s3");
        assert_eq!(down.start.as_deref(), Some("s1"));
        // Only that is ever chosen for the user.
        let code = include_str!("form.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        assert!(code.contains("kept.map(|(_, x)| x.clone()).or(l.start)?;"));
        let ids = [("r3", "req"), ("s1", "sys"), ("r4", "req")];
        for none in [
            near(&[]),
            near(&ids[..1]),
            near(&ids[1..2]),
            near(&ids[2..]),
        ] {
            assert_eq!((none.near.as_ref(), none.targets.len()), (None, 2));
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

    /// <tyr-item id="d8e13b12-7a16-48a1-93c8-50692d371f50" type="unittest">
    /// A required link whose rule reaches another project's types is asked for with a box
    /// that finds its items there, what the nearest item of the type links to first, its
    /// project kept, and nothing chosen; a rule that excuses some items is offered and may stay empty. A
    /// target in another project is not taken for a deleted one, and where none can be
    /// found the form says why.
    /// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_into_another_project_is_asked() {
        use crate::state::{Index, Row, RowLink};
        let mut r1 = Row::test("r1", "R-1", "a.md", 1, &[]);
        r1.links = vec![RowLink {
            ty: "satisfies".into(),
            target: "p1".into(),
            project: Some("demo/pump".into()),
        }];
        let mut r2 = Row::test("r2", "R-2", "a.md", 9, &[("mixed", "r1")]);
        r2.links.push(RowLink {
            ty: "mixed".into(),
            target: "p2".into(),
            project: Some("demo/pump".into()),
        });
        let idx = Index::new(vec![r1, r2], Default::default(), 1);
        let except = json!({"severity": "error", "except": [{"items": "x", "reason": "y"}]});
        let m = json!({"links": [
            {"name": "satisfies", "from": ["req"], "to": ["demo/pump:prd"], "require_outgoing": true},
            {"name": "mixed", "from": ["req"], "to": ["req", "demo/pump:*"], "require_outgoing": except},
            {"name": "refines", "from": ["req"], "to": ["req"], "require_outgoing": except},
            {"name": "wanted", "from": ["req"], "to": ["demo/pump:prd"], "require_outgoing": "warn"},
            {"name": "asked", "from": ["req"], "to": ["demo/pump:prd"],
              "require_outgoing": {"severity": "warn", "except": []}}
        ]});
        let near = [("r1", "req"), ("r2", "req")].map(|(i, t)| (i.to_string(), t.to_string()));
        let c = link_choices_in(&idx, &near, "req", link_rules(&m, "req"));
        let short: Vec<(&str, bool, bool, Option<&str>)> = (c.iter())
            .map(|l| {
                let near = l.near.as_ref().map(|n| n.target.as_str());
                (l.name.as_str(), l.far, l.optional.is_some(), near)
            })
            .collect();
        assert!(c.iter().all(|l| l.start.is_none()));
        assert_eq!(
            short,
            [
                ("satisfies", true, false, Some("demo/pump:p1")),
                ("mixed", true, true, Some("r1")),
                ("refines", false, true, None),
            ]
        );
        let row = link_row(&c[2], None);
        assert!(row.contains("<option value=\"\">None</option>") && row.contains(NOT_NEEDED));
        // One that another link can stand in for is needed, that or the other.
        let rule = |v: Value| beside_optional("verifies", &v);
        let any = json!(["verifies", "verifies_part"]);
        assert_eq!(
            rule(json!({"severity": "error", "any_of": any})).unwrap(),
            "this or verifies_part is needed"
        );
        assert_eq!(
            rule(json!({"any_of": any, "except": [{"items": "x", "reason": "y"}]})).unwrap(),
            "this or verifies_part; not every item needs one"
        );
        assert_eq!(rule(except.clone()).unwrap(), NOT_NEEDED);
        assert!(rule(json!(true)).is_none());
        assert!(
            !row.contains("required") && !row.contains("unchosen"),
            "{row}"
        );
        assert_eq!(none_to_link(&[]), "no item to link to yet: link it later");
        assert_eq!(
            none_to_link(&["demo/pump".into()]),
            "not available: demo/pump; link it later"
        );
        let code = include_str!("form.rs");
        assert!(code.contains("!t.contains(':') && i.find(t).is_none()"));
    }

    /// <tyr-item id="3372fb46-1385-45ee-a341-b7c1dbe914f2" type="unittest">
    /// Nothing typed in the form goes without a word: Escape and Cancel both close through
    /// one question, another form or editor of the text asks first whether the form is in the
    /// way, the document is not read again while it is open, and a refused write is said in
    /// the form, the keyboard at the field it names. In Browse the form is drawn once, before what a change to the project
    /// draws again, and another item looked at meanwhile offers to continue it.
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
        assert!(code.contains("write_boxed(\"create\""));
        // Leaving a field is no new answer: it neither takes the question back nor the reason.
        let given = &code[code.find("let given = move").unwrap()..];
        assert!(
            given.find("ev.type_() == \"change\"").unwrap()
                < given.find("armed.set(false)").unwrap()
        );
        // The keyboard goes to the field a refusal names.
        let about = |m: &str| super::about(m, "d/new.xyz");
        let key = about("field 'key' does not match 'SW-[0-9]+'");
        assert_eq!(key, "[data-value=\"key\"], [data-own=\"key\"]");
        assert_eq!(about("the title is given twice: …"), "[data-title]");
        assert_eq!(
            about("d/new.xyz is not a file type the model knows"),
            "[data-file]"
        );
        assert_eq!(
            about("'../a.md' is a link to a file outside the project"),
            "[data-file]"
        );
        // Other code stands where the item was to go: where is asked again.
        let moved = "line 9 of d/new.xyz changed since it was read: it holds `a` now, not `b`";
        assert_eq!(about(moved), "[data-place]");
        let refused = &code[code.find("other_code_there(&e.kind").unwrap()..];
        assert!(refused.find("n.at = None;").unwrap() < refused.find("show_answer(").unwrap());
        // About nothing it asks for: the keyboard stays where it is.
        assert_eq!(about("no item has the title"), "");
        // Closed, a form leaves nothing for the next: neither Make items' title.
        let new = include_str!("new_item.rs");
        let close = &new[new.find("fn close_form()").unwrap()..];
        assert!(close.contains("state.form.set(false);\n        forget();"));
        let document = crate::views::SOURCE;
        let busy = &document[document.find("fn busy(&self)").unwrap()..];
        assert!(busy[..busy.find("\n    }").unwrap()].contains("crate::itemize::open()"));
        assert!(document.contains("on:click=move |_| if !crate::itemize::in_the_way() {"));
        let browse = &document[document.find("pub(super) fn browse()").unwrap()..];
        let page = browse.find("return new_item_page();").unwrap();
        assert!(page < browse.find("x.find(&i).cloned())) else {\n").unwrap());
        for view in ["pub(super) fn browse()", "pub(super) fn document()"] {
            let v = &document[document.find(view).unwrap()..];
            let v = &v[..v.find("\n}\n").unwrap()];
            assert!(v.contains("{crate::itemize::unfinished()}"), "{view}");
        }
    }

    /// <tyr-item id="e0bd15d6-a054-4a1d-8131-1f65e8edcc8a" type="unittest">
    /// The model changed on disk draws the form again and nothing else, saying so where it
    /// asks for something else; the keyboard stays at its letter, also where a part of the
    /// form is drawn again, and only a form that opens, or comes back, is given it.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_form_follows_the_model() {
        let model = |part: &str, other: &str| {
            json!({
                "items": [
                    {"name": "req", "fields": [
                        {"name": "part", "type": "enum", "values": [part], "required": true}
                    ]},
                    {"name": "sys", "fields": [{"name": other, "type": "string"}]}
                ],
                "links": [{"name": "refines", "from": ["req"], "to": ["sys"], "require_outgoing": true}]
            })
        };
        let asks = |m: &Value| questions(m, "reqs/a.md", "req");
        let was = asks(&model("ccc", "note"));
        assert_eq!(
            (was.1[0].name.as_str(), was.2[0].name.as_str()),
            ("part", "refines")
        );
        assert_ne!(was, asks(&model("ddd", "note")));
        // Another type's field is nothing to say.
        assert_eq!(was, asks(&model("ccc", "remark")));

        let code = include_str!("form.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let form = &code[code.find("pub fn form_body()").unwrap()..];
        let form = &form[..form.find("\n}\n").unwrap()];
        let at = |s: &str| form.find(s).unwrap_or_else(|| panic!("{s}"));
        assert!(at("store().model.get();") < at("untrack(|| {"));
        assert!(at("crate::keyboard::keep(FORM, true);") < at("let body = body();"));
        assert!(form.contains("if !again {\n                show_form(true);"));
        assert_eq!(code.matches("show_form(true)").count(), 1);
        // Each part set again as HTML that holds a field.
        for part in [
            "let place = move",
            "let controls = move",
            "let more = move",
            "let preview = move",
        ] {
            let c = &code[code.find(part).unwrap_or_else(|| panic!("{part}"))..];
            assert!(
                c[..c.find("\n    };").unwrap()].contains("keyboard::keep(FORM, true);"),
                "{part}"
            );
        }
    }

    /// <tyr-item id="f72c34a7-1e9e-4442-980b-3a2de20d090a" type="unittest">
    /// One form asks for every new item, in the order file, place, type, title, text, then
    /// the key, the required fields and the links; its text has the editor of an item's
    /// text, in Rich text or Markdown, and offers no heading on the first line; the other
    /// fields come last, folded. The item pane has no form of its own.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_form_for_every_new_item() {
        let code = include_str!("form.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let head = &code[code.find("let head = is_new.then(").unwrap()..];
        let at = |what: &str| head.find(what).unwrap_or_else(|| panic!("no {what}"));
        let order = [
            "{file_row}",
            "inner_html=place>",
            "inner_html=html>",
            "{text_row(",
            "let controls = move",
            "for n in f.iter().filter(|n| !n.optional)",
            "link_row(&l",
            "let more = move",
        ];
        assert!(order.map(at).is_sorted());
        assert!(at("{type_row}<label") < at("data-title"));
        let text = &code[code.find("fn text_row(").unwrap()..];
        assert!(text.contains("crate::edit::mode_switch("));
        assert!(text.contains("Headings::Below"));
        let edit = include_str!("../edit.rs");
        let pane = &edit[edit.find("pub fn item_actions(").unwrap()..];
        assert!(pane.contains("crate::itemize::open_beside("));
        assert!(!edit.contains("fn new_item_form("));
    }

    /// <tyr-item id="755985b3-e185-461b-94f0-26a1e7761fa9" type="unittest">
    /// The form's items are the core's plan of the chosen text: each with the lines of its row,
    /// at its line of the file, its title and the number its text starts with; what is joined
    /// or left out keeps its row between them. The items are sent with the keys shown, and a
    /// key that was typed and refused stays in its field.
    /// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_form_makes_what_its_rows_show() {
        let text = "It can.\n\nR-5 It can.\nMore.  \n\nA note.\n\nR-6 It shall.\n";
        let part = Part {
            text: text.into(),
            line: 11,
            hash: None,
            blocks: Vec::new(),
        };
        let blocks = tyr_core::markdown::blocks(text);
        let look = Look::new(text, &blocks, &["shall".into()], &|x| {
            x.strip_prefix("R-")
                .is_some_and(|n| n.parse::<u32>().is_ok())
        });
        let rows = look.rows(look.first(&look.splits()));
        let made: Vec<_> = (planned(&part, &rows).into_iter())
            .map(|p| (p.line, p.prose, p.number.unwrap()))
            .collect();
        assert_eq!(
            made,
            [
                (
                    13,
                    "R-5 It can.\nMore.  \n\nA note.".to_string(),
                    "R-5".to_string()
                ),
                (18, "R-6 It shall.".into(), "R-6".into()),
            ]
        );
        let said: Vec<_> = rows.iter().map(|r| r.said().is_none()).collect();
        assert_eq!(said, [false, true, false, true]);

        let code = include_str!("form.rs");
        let code = code.split("mod tests").next().unwrap();
        let args = code.split("let args = move").nth(1).unwrap();
        assert!(
            args.split("let ")
                .take(12)
                .any(|l| l.contains("item_keys()"))
        );
        let refused = code.split("refused.set((v, e.message))").next().unwrap();
        let kept = "if is_new {\n                            values.update(|x| x.retain(";
        assert!(refused[refused.len() - 200..].contains(kept));
        // Why it was refused stands right below the field, where typing takes it away.
        let label = code
            .split("# counts up{none}</span></label>")
            .nth(1)
            .unwrap();
        assert!(label.find("why_refused(r, &n.name)") < label.find("FromText::No(why)"));
        // Make asks for the keys shown, not for one typed.
        let missing = code.split("filter_map(|x| x.missing").count();
        assert_eq!(
            (
                missing,
                code.matches("item_keys().into_iter().next()").count()
            ),
            (1, 1)
        );
    }
}
