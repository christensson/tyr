//! **New like this…** and **Fill in as SW-12** (`tyr create --like`, ADR 0064): the form of a
//! new item filled in from another. What is taken, and the words about it, are the server's
//! ([`LikeLook`]). What is still the original's follows it and is marked so; Create sends the
//! original and only what differs from it, so that no link taken looks reviewed.

use super::*;
use crate::latest::{Latest, Question};
use tyr_core::api::create::like::look::{LikeArgs, LikeLook};

/// Names with a value each: fields, or link types with the target.
type Pairs = Vec<(String, String)>;

/// Asks what a new item like the item `id` takes of it.
pub(super) fn like_of(id: &str) -> Question<Result<LikeLook, crate::api::ApiError>> {
    let project = store().project();
    let args = LikeArgs { item: id.into() };
    let args = serde_json::to_value(args).unwrap_or_default();
    Question::new(async move {
        let look = crate::api::op_as(&project, "like", args).await;
        look.map(|(l, _)| l)
    })
}

/// What the open form is filled in from, by `f`.
pub(super) fn with<T>(f: impl FnOnce(&LikeLook) -> T) -> Option<T> {
    (st().new).with(|n| n.as_ref().and_then(|n| n.like.as_ref()).map(f))
}

/// The links of `l` as the form holds them: one for each type, several targets of it joined
/// by commas, with their names.
pub(super) fn links(l: &LikeLook) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for x in &l.links {
        let name = x.to.full_name();
        match out.iter_mut().find(|(t, ..)| *t == x.link_type) {
            Some((_, to, names)) => {
                to.push_str(&format!(",{}", x.target));
                names.push_str(&format!(", {name}"));
            }
            None => out.push((x.link_type.clone(), x.target.clone(), name)),
        }
    }
    out
}

fn targets(l: &LikeLook) -> Pairs {
    links(l).into_iter().map(|(t, to, _)| (t, to)).collect()
}

fn fields(l: &LikeLook) -> Pairs {
    (l.fields.iter())
        .map(|f| (f.name.clone(), f.value.clone()))
        .collect()
}

fn get<'a>(of: &'a Pairs, name: &str) -> Option<&'a str> {
    of.iter().find(|(n, _)| n == name).map(|(_, x)| x.as_str())
}

/// What the form holds (`held`) where the original had `was` and has `now`: what is still the
/// original's follows it, what was given or emptied stays.
fn follow(held: &mut Pairs, was: &Pairs, now: &Pairs) {
    held.retain(|(n, x)| get(was, n) != Some(x) || get(now, n).is_some());
    for (n, x) in now {
        let at = held.iter().position(|(h, _)| h == n);
        match (at, get(was, n)) {
            (Some(k), Some(w)) if held[k].1 == w => held[k].1 = x.clone(),
            (Some(k), None) if held[k].1.trim().is_empty() => held[k].1 = x.clone(),
            (None, None) => held.push((n.clone(), x.clone())),
            _ => {}
        }
    }
}

/// Whether two texts have the same words.
fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// Fill the form in from `now`, which it was from `was` before: also what is typed for one
/// item only, and its text where that was the original's.
pub(super) fn fill(was: Option<&LikeLook>, now: &LikeLook) {
    let s = st();
    let far: Vec<_> = now.links.iter().map(|l| l.to.clone()).collect();
    crate::finder::remember(&far);
    let asks = (store().model).with_untracked(|m| asked(m, &now.item.item_type));
    let typed = |n: &str| asks.iter().any(|f| f.name == n && f.typed());
    let (own_was, all_was): (Pairs, Pairs) =
        (was.map(fields).unwrap_or_default().into_iter()).partition(|(n, _)| typed(n));
    let (own, all): (Pairs, Pairs) = fields(now).into_iter().partition(|(n, _)| typed(n));
    s.values.update(|v| follow(v, &all_was, &all));
    s.per_item.update(|p| {
        if p.is_empty() {
            p.push(Vec::new());
        }
        follow(&mut p[0], &own_was, &own);
    });
    let was_to = was.map(targets).unwrap_or_default();
    s.links.update(|l| follow(l, &was_to, &targets(now)));
    if was.is_some_and(|w| s.text.with_untracked(|t| is_text(w, t)) && w.text != now.text) {
        s.text.set(now.text.clone());
    }
    s.ty.set(now.item.item_type.clone());
}

/// Whether `text`, not empty, is still that of the original.
fn is_text(l: &LikeLook, text: &str) -> bool {
    !text.trim().is_empty() && same_words(&l.text, text)
}

/// **Fill in as SW-12** of New after.
pub(super) fn fill_in() {
    let from = || {
        st().new
            .with_untracked(|n| match n.as_ref().map(|n| &n.ask) {
                Some(new_item::Ask::After { id, .. }) => Some(id.clone()),
                _ => None,
            })
    };
    let Some(id) = from() else { return };
    new_item::OPENS
        .with(Clone::clone)
        .ask(0, like_of(&id), move |look| match look {
            Err(e) => store().toast(e.message, true),
            // Another form meanwhile.
            Ok(_) if from().as_deref() != Some(&id) => {}
            Ok(look) => {
                fill(None, &look);
                set(Some(look));
                crate::keyboard::to(&[".make-items [data-title]"]);
            }
        });
}

/// The form is filled in from `look`, or no longer from any item: it is drawn anew.
fn set(look: Option<LikeLook>) {
    st().new.update(|n| {
        if let Some(n) = n {
            n.like = look;
        }
    });
    st().remade.update(|n| *n += 1);
}

/// Follow the original while the form is open: what is still its own changes with it, and
/// `redraw` is changed. Gone, its links are asked for again: sent as given ones they would
/// count as reviewed.
pub(super) fn follow_original(redraw: RwSignal<u32>) {
    let s = store();
    let read = crate::effects::memo(move || {
        let id = with(|l| l.item.id.clone());
        (id, s.rev.get(), s.live.get())
    });
    let asks = Latest::of_view();
    crate::effects::effect(move || {
        let (Some(id), ..) = read.get() else { return };
        asks.ask(0, like_of(&id), move |now| {
            let Some(was) = untrack(|| with(Clone::clone)).filter(|w| w.item.id == id) else {
                return;
            };
            match now {
                Ok(now) if now != was => {
                    fill(Some(&was), &now);
                    let other = (fields(&was), targets(&was), &was.text)
                        != (fields(&now), targets(&now), &now.text);
                    let name = now.item.name();
                    st().new.update(|n| {
                        if let Some(n) = n {
                            n.like = Some(now);
                        }
                    });
                    if other {
                        s.toast(format!("{name} changed: the form follows it"), false);
                    }
                    redraw.try_update(|n| *n += 1);
                }
                Err(e) if e.kind == "not-found" => {
                    let to = targets(&was);
                    (st().links).update(|l| l.retain(|(n, x)| get(&to, n) != Some(x)));
                    set(None);
                    let name = was.item.name();
                    let said = format!(
                        "{name} is gone: the values filled in from it stay, its links are not taken"
                    );
                    st().said.set(said);
                }
                _ => {}
            }
        });
    });
}

/// Of `create`'s arguments `a` for the form filled in from `l`, only what differs from it,
/// with the original and its hash. `asks`: the fields the form asks for. `beside`: an item
/// goes right after the original by itself, which it does in a document.
pub(super) fn args(l: &LikeLook, asks: &[Asked], beside: bool, a: &mut Value) {
    let only = |given: &Value, taken: Pairs, asked: &dyn Fn(&str) -> bool| -> Vec<String> {
        let given: Vec<&str> = (given.as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        let name = |x: &str| x.split_once('=').map_or(x, |(n, _)| n).to_string();
        let mut out: Vec<String> = (given.iter())
            .filter(|x| !taken.iter().any(|(n, v)| **x == format!("{n}={v}")))
            .map(|x| x.to_string())
            .collect();
        // Emptied: left out of the new item.
        let gone = (taken.iter()).filter(|(n, _)| asked(n) && !given.iter().any(|x| name(x) == *n));
        out.extend(gone.map(|(n, _)| format!("{n}=")));
        out
    };
    a["fields"] = json!(only(&a["fields"], fields(l), &|n| {
        asks.iter().any(|f| f.name == n)
    }));
    a["link"] = json!(only(&a["link"], targets(l), &|_| true));
    a["like"] = json!(l.item.id);
    // Beside `expected`, which is the code on a source file's line.
    a["expected_like"] = json!(l.hash);
    if let Some(a) = a.as_object_mut() {
        a.remove("type");
        if beside && a.get("after").is_some_and(|x| *x == l.item.id) {
            a.remove("after");
        }
    }
}

/// The mark of a row whose value (`key`: the field's name, or the link's type after `→`) is
/// the original's, hidden while it is `not`.
pub(super) fn mark(key: &str, words: &str, not: bool) -> String {
    let (key, words) = (escape(key), escape(words));
    let hidden = if not { " hidden" } else { "" };
    format!("<span class=\"muted as\" data-as=\"{key}\"{hidden}>{words}</span>")
}

/// `row` of the form with `mark` at its end.
pub(super) fn marked(row: String, mark: &str) -> String {
    match row.rfind("</") {
        Some(at) => format!("{}{mark}{}", &row[..at], &row[at..]),
        None => row,
    }
}

/// The marks of the rows drawn, shown while `is` says their value is the original's.
pub(super) fn show_marks(is: impl Fn(&str) -> bool) {
    let all = doc().and_then(|d| d.query_selector_all(".make-items [data-as]").ok());
    for e in all
        .iter()
        .flat_map(|l| (0..l.length()).filter_map(|k| l.item(k)))
    {
        let Ok(e) = e.dyn_into::<web_sys::Element>() else {
            continue;
        };
        let _ = match is(&e.get_attribute("data-as").unwrap_or_default()) {
            true => e.remove_attribute("hidden"),
            false => e.set_attribute("hidden", ""),
        };
    }
}

/// The words of the mark of field `name`, or of the links of a type (`→` before it), where the
/// original gives one.
pub(super) fn mark_of(l: &LikeLook, key: &str) -> Option<String> {
    let name = l.item.name();
    match key.strip_prefix('→') {
        None => (l.fields.iter().any(|f| f.name == key)).then(|| format!("as {name}")),
        Some(ty) => {
            let link = l.links.iter().find(|x| x.link_type == ty)?;
            let review = if link.review { " · to review" } else { "" };
            Some(format!("as {name}{review}"))
        }
    }
}

/// Whether what the form holds for `key` ([`mark_of`]) is the original's.
pub(super) fn is_own(l: &LikeLook, key: &str, held: &str) -> bool {
    match key.strip_prefix('→') {
        None => get(&fields(l), key) == Some(held),
        Some(ty) => get(&targets(l), ty) == Some(held),
    }
}

/// The lines over the form: what is filled in and still the original's by `own` ([`is_own`]),
/// what not and why, and that nothing will link to the new item.
fn lines(l: &LikeLook, own: impl Fn(&str) -> bool) -> String {
    let name = l.item.name();
    let shown = (l.fields.iter())
        .filter(|f| own(&f.name))
        .map(|f| f.shown.0.clone());
    let links = (l.links.iter().zip(l.link_words()))
        .filter(|(x, _)| own(&format!("→{}", x.link_type)))
        .map(|(_, (w, _))| w);
    let taken: Vec<String> = shown.chain(links).collect();
    let mut h = match taken.is_empty() {
        true => format!("Nothing but the type is filled in as {name}."),
        false => format!("Filled in as {name}: {}.", taken.join(", ")),
    };
    if !l.left_out.is_empty() {
        h.push_str(&format!(" Not taken: {}.", l.left_out.join(", ")));
    }
    let mut out = format!("<p>{}</p>", escape(&h));
    if let Some(none) = l.not_linked("this one") {
        out.push_str(&format!("<p>{}</p>", crate::md::code_spans(&none)));
    }
    out
}

/// Over the form: [`lines`], or in New after the button that fills it in.
pub(super) fn head(own: impl Fn(&str) -> bool + Copy + Send + 'static) -> AnyView {
    let html = move || {
        if let Some(h) = with(|l| lines(l, own)) {
            return h;
        }
        let after = st().new.with(|n| match n.as_ref().map(|n| &n.ask) {
            Some(new_item::Ask::After { name, .. }) => Some(name.clone()),
            _ => None,
        });
        after.map_or_else(String::new, |name| {
            format!("<button type=\"button\" class=\"sm\" data-fill title=\"With its short fields and links upstream (tyr create --like)\">Fill in as {}</button>", escape(&name))
        })
    };
    view! { <div class="like muted small" inner_html=html></div> }.into_any()
}

/// **Start from the text of SW-12**, while the form has no text.
pub(super) fn start_text() -> AnyView {
    let html = || {
        let name = with(|l| (!l.text.trim().is_empty()).then(|| l.item.name())).flatten();
        let none = st().text.with(|t| t.trim().is_empty());
        (name.filter(|_| none)).map_or_else(String::new, |n| {
            let n = escape(&n);
            format!("<button type=\"button\" class=\"sm\" data-start-text>Start from the text of {n}</button>")
        })
    };
    view! { <span inner_html=html></span> }.into_any()
}

/// The original's text into the form.
pub(super) fn take_text() {
    if let Some(t) = untrack(|| with(|l| l.text.clone())) {
        st().text.set(t);
    }
}

/// Beside Create, while the text is still the original's.
pub(super) fn text_note() -> Option<String> {
    let text = st().text.get();
    with(|l| is_text(l, &text).then(|| format!("The text is still that of {}", l.item.name())))
        .flatten()
}

/// What an answer `v` of `create` with `like` says of the new item, in the core's words.
pub(crate) fn told(v: &Value) -> Option<String> {
    let l = v["like"].as_object()?;
    let name = |x: &Value| {
        let name = serde_json::from_value::<tyr_core::api::ItemSummary>(x.clone());
        name.map(|i| i.full_name()).unwrap_or_default()
    };
    let list = |k: &str| l.get(k).and_then(Value::as_array).into_iter().flatten();
    let review: Vec<String> = list("links")
        .filter(|x| x["review"] == true)
        .map(|x| {
            format!(
                "{} → {}",
                x["link_type"].as_str().unwrap_or(""),
                name(&x["to"])
            )
        })
        .collect();
    let excused: Vec<String> = list("excused")
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    let id = v["id"].as_str().unwrap_or("");
    let new = v["key"].as_str().unwrap_or(tyr_core::scan::short_id(id));
    let linked = list("linked_from").next().is_some();
    let mut said = tyr_core::api::create::like::look::made(
        new,
        &name(&v["like"]["item"]),
        &review,
        linked,
        &excused,
    );
    if let Some(note) = v["place"]["note"].as_str() {
        said.push_str(&format!("; {note}"));
    }
    Some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is taken of SW-1: a level, two modes, and links to two items of one type and one
    /// of another project.
    fn look() -> LikeLook {
        let to = |id: &str, project: Option<&str>| json!({"id": id, "key": id.to_uppercase(), "type": "sys", "title": "T", "file": "s.md", "line": 1, "project": project});
        serde_json::from_value(json!({
            "item": {"id": "id-1", "key": "SW-1", "type": "sw", "title": "Stop", "file": "a.md", "line": 3},
            "hash": "0123456789abcdef",
            "text": "It stops.\n",
            "fields": [
                {"name": "level", "value": "B", "shown": ["Level", "B"]},
                {"name": "modes", "value": "cold,wet", "shown": ["Modes", "cold, wet"]},
            ],
            "links": [
                {"link_type": "refines", "to": to("sys-1", None), "target": "sys-1", "review": true},
                {"link_type": "refines", "to": to("sys-2", None), "target": "sys-2", "review": true},
                {"link_type": "about", "to": to("n-1", Some("p/q")), "target": "p/q:n-1", "review": false},
            ],
            "left_out": ["Status (a status is never taken)"],
            "linked": 4,
        }))
        .unwrap()
    }

    fn pairs(of: &[(&str, &str)]) -> Pairs {
        of.iter()
            .map(|(n, x)| (n.to_string(), x.to_string()))
            .collect()
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c833" type="unittest">
    /// Filled in is only what is not given yet. When the original changes, what the form still
    /// has of it follows, gone values too; a value given, or emptied, stays.
    /// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_given_stays() {
        let after = |held: &[(&str, &str)], was: &[(&str, &str)], now: &[(&str, &str)]| {
            let mut held = pairs(held);
            follow(&mut held, &pairs(was), &pairs(now));
            held
        };
        let b = [("level", "B"), ("mode", "cold")];
        assert_eq!(after(&[], &[], &b), pairs(&b));
        let given = [("mode", "hot"), ("level", "B")];
        assert_eq!(after(&[("mode", "hot")], &[], &b), pairs(&given));
        // Changed, gone and new in the original.
        let now = [("level", "C"), ("why", "x")];
        assert_eq!(after(&b, &b, &now), pairs(&now));
        // Another value given, one emptied, a link taken out.
        assert_eq!(
            after(
                &[("level", "D"), ("mode", "")],
                &b,
                &[("level", "C"), ("mode", "wet")]
            ),
            pairs(&[("level", "D"), ("mode", "")])
        );
        assert_eq!(
            after(&[], &b, &[("level", "C"), ("mode", "wet")]),
            Pairs::new()
        );
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c834" type="unittest">
    /// Create sends the item it is like with its hash and only what differs from it: what was
    /// changed, what was emptied as `NAME=`, never a link that is still the original's, which
    /// would count as reviewed. In a source file the place is sent, in a document only another
    /// than right after the original. A field the form does not ask for is not emptied.
    /// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_what_differs_is_sent() {
        let ask = |name: &str| Asked {
            name: name.into(),
            values: Vec::new(),
            required: false,
            unique: false,
            multiple: false,
            optional: true,
            key: false,
            kind: "string".into(),
            hint: String::new(),
        };
        let asks = [ask("level"), ask("modes"), ask("key")];
        let sent = |fields: &[&str], link: &[&str], beside: bool| {
            let mut a = json!({"type": "sw", "after": "id-1", "fields": fields, "link": link, "title": "New"});
            args(&look(), &asks, beside, &mut a);
            a
        };
        let own = ["refines=sys-1,sys-2", "about=p/q:n-1"];
        let a = sent(&["key=SW-2", "level=B", "modes=cold,wet"], &own, true);
        assert_eq!(
            a,
            json!({"like": "id-1", "expected_like": "0123456789abcdef", "fields": ["key=SW-2"], "link": [], "title": "New"})
        );
        let name = |id: &str| id.replace("id-", "SW-");
        assert_eq!(
            new_item::command(&a, &name, &Value::Null),
            "tyr create --like SW-1 --title New -f key=SW-2"
        );
        let a = sent(&["level=C"], &["refines=sys-3"], false);
        assert_eq!(a["fields"], json!(["level=C", "modes="]));
        assert_eq!(a["link"], json!(["refines=sys-3", "about="]));
        assert_eq!(a["after"], "id-1");
        let mut a = json!({"fields": [], "link": own, "expected": "fn a() {"});
        args(&look(), &[ask("level")], true, &mut a);
        assert_eq!(a["fields"], json!(["level="]));
        assert_eq!(a["expected"], "fn a() {");
        assert_eq!(a["expected_like"], "0123456789abcdef");
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c835" type="unittest">
    /// Only a value or link of the original is marked as its, and no longer once another is
    /// given; a link that is reviewed says that it waits for a review. The lines over the form
    /// name what is filled in, what not and why, and that nothing will link to the new item;
    /// the answer names the links to review.
    /// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_the_originals_is_marked() {
        let l = look();
        assert_eq!(mark_of(&l, "level").unwrap(), "as SW-1");
        assert_eq!(mark_of(&l, "→refines").unwrap(), "as SW-1 · to review");
        assert_eq!(mark_of(&l, "→about").unwrap(), "as SW-1");
        assert_eq!(mark_of(&l, "status"), None);
        assert!(is_own(&l, "level", "B") && !is_own(&l, "level", "C"));
        assert!(!is_own(&l, "status", ""));
        assert!(is_own(&l, "→refines", "sys-1,sys-2") && !is_own(&l, "→refines", "sys-1"));
        let row = marked("<label>x</label>".into(), &mark("level", "as SW-1", true));
        assert_eq!(
            row,
            "<label>x<span class=\"muted as\" data-as=\"level\" hidden>as SW-1</span></label>"
        );
        assert_eq!(
            lines(&l, |_| true),
            "<p>Filled in as SW-1: Level, Modes, refines → SYS-1, refines → SYS-2, about → p/q:N-1. Not taken: Status (a status is never taken).</p><p>4 items link to SW-1, none will link to this one.</p>"
        );
        let some = lines(&l, |k| k == "modes" || k == "→about");
        assert!(some.starts_with("<p>Filled in as SW-1: Modes, about → p/q:N-1. Not"));
        assert!(is_text(&l, "It\nstops.") && !is_text(&l, "It stops now."));
        let mut answer = json!({"id": "id-2", "key": "SW-2", "like": {"item": l.item, "links": l.links, "linked_from": [l.item]}});
        assert_eq!(
            told(&answer).unwrap(),
            "SW-2 is new, like SW-1. refines → SYS-1, refines → SYS-2 to review; nothing links to it yet"
        );
        answer["like"] = Value::Null;
        assert_eq!(told(&answer), None);
    }
}
