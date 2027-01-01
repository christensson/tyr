//! **Point at another item…** of a link (`tyr link … --instead-of`, ADR 0064): the form in the
//! item pane, and in Review as an answer to a link that does not hold. Which item it leads to
//! now is said, none is chosen from the start, and what would change is the server's to say
//! ([`Looking`], also for the items chosen in Search): the call that was shown is made, with
//! the hashes of then, so that an item changed meanwhile refuses it.

use crate::prelude::*;
use serde_json::{Value, json};
use tyr_core::api::link::asking::{LinkAsk, Linked, LinksArgs, LinksLook, Look};
use tyr_core::api::wire::FindArgs;

use crate::api::ApiError;
use crate::icons::{Icon, icon};
use crate::latest::Latest;
use crate::state::store;

/// A link of an item of the project shown, to be pointed at another item.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// The item that writes it: its id, name and type.
    pub from: String,
    pub name: String,
    pub item_type: String,
    pub link_type: String,
    /// Where it leads now, as `instead_of` takes it, and what that is called.
    pub old: String,
    pub old_name: String,
}

/// `id`, with its project where that is another one.
fn in_project(project: &Value, id: &str) -> String {
    match project.as_str() {
        Some(p) => format!("{p}:{id}"),
        None => id.to_string(),
    }
}

impl Link {
    /// Link `l` as `show` gives it of the item `this`, which writes it.
    pub fn of_item(this: &Value, l: &Value) -> Link {
        let to = &l["item"];
        // An item that is gone, or whose project is not available: as the link names it.
        let (project, id) = match to["id"].as_str() {
            Some(id) => (&to["project"], id),
            None => (&l["project"], l["target"].as_str().unwrap_or("")),
        };
        let short: String = id.chars().take(8).collect();
        let name = to["key"].as_str().or(to["short_id"].as_str());
        Link::new(
            this,
            l,
            in_project(project, id),
            in_project(project, name.unwrap_or(&short)),
        )
    }

    /// Link `l` as Review lists it.
    pub fn to_review(l: &Value) -> Link {
        let to = &l["target"];
        let id = to["id"].as_str().unwrap_or("");
        let name = in_project(&to["project"], &crate::views::name_of(to));
        Link::new(&l["item"], l, in_project(&to["project"], id), name)
    }

    fn new(from: &Value, l: &Value, old: String, old_name: String) -> Link {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        Link {
            from: s(&from["id"]),
            name: crate::views::name_of(from),
            item_type: s(&from["type"]),
            link_type: s(&l["type"]),
            old,
            old_name,
        }
    }

    /// `T-1 verifies SW-1`.
    fn words(&self) -> String {
        format!("{} {} {}", self.name, self.link_type, self.old_name)
    }

    /// What marks the button of the link.
    fn mark(&self) -> String {
        format!("{} {} {}", self.from, self.link_type, self.old)
    }

    /// What is asked of the server for the item `to`; nothing while none is chosen.
    fn ask(&self, to: String) -> Option<LinksArgs> {
        (!to.is_empty()).then(|| LinksArgs {
            items: vec![self.from.clone()],
            ask: Some(LinkAsk {
                link_type: self.link_type.clone(),
                old: self.old.clone(),
                to: Some(to),
            }),
        })
    }

    /// The items it may be pointed at: not the one it leads to now, nor its own.
    fn find(&self) -> FindArgs {
        FindArgs {
            from: vec![self.item_type.clone()],
            link: Some(self.link_type.clone()),
            without: vec![self.from.clone()],
            now: Some(self.old.clone()),
            ..Default::default()
        }
    }
}

/// What a change of links would do, looked at again with each change of the project.
#[derive(Clone, Copy)]
pub struct Looking {
    ask: Memo<Option<LinksArgs>>,
    /// The last answer, and what it answers.
    now: RwSignal<Option<(LinksArgs, Result<LinksLook, String>)>>,
    /// The links the items have, as answered last, or why that is not known.
    links: RwSignal<Option<Result<Vec<Linked>, String>>>,
    /// The hash of the item the links are to lead to, as it was when it was chosen.
    to_hash: StoredValue<Option<(LinkAsk, Option<String>)>>,
    again: RwSignal<u32>,
}

impl Looking {
    /// What `ask` asks: of its items alone the links they have.
    pub fn new(ask: Memo<Option<LinksArgs>>) -> Looking {
        let l = Looking {
            ask,
            now: RwSignal::new(None),
            links: RwSignal::new(None),
            to_hash: StoredValue::new(None),
            again: RwSignal::new(0),
        };
        let asks = Latest::of_view();
        crate::effects::effect(move || {
            let _ = (store().rev.get(), l.again.get());
            let Some(a) = ask.get() else {
                asks.forget();
                l.to_hash.set_value(None);
                l.links.set(None);
                return l.now.set(None);
            };
            asks.read(0, "links", Some(json!(a)), move |r| {
                let r = r.map_err(|e| e.message).and_then(read);
                if let Some(links) = links_of(&a, &r) {
                    l.links.set(Some(links));
                }
                l.now.set(Some((a, r)));
                l.first_seen();
            });
        });
        l
    }

    /// Of an item just chosen the hash is kept: what the user sees when choosing.
    fn first_seen(self) {
        let Some(look) = untrack(|| self.ready()) else {
            return;
        };
        let ask = self.ask.with_untracked(|a| a.as_ref()?.ask.clone());
        self.to_hash.update_value(|h| {
            if h.as_ref().map(|(a, _)| a) != ask.as_ref() {
                *h = ask.map(|a| (a, look.to_hash));
            }
        });
    }

    /// Asked again though the project did not change here: a write was refused.
    pub fn again(self) {
        let _ = self.again.try_update(|n| *n += 1);
    }

    /// The links the items have, as answered last; why they are not known; nothing before the
    /// first answer.
    pub fn links(self) -> Option<Result<Vec<Linked>, String>> {
        self.links.get()
    }

    /// What would change, while that is what is asked for now.
    pub fn ready(self) -> Option<Look> {
        self.ask.with(|ask| {
            self.now.with(|n| match n {
                Some((a, Ok(l))) if Some(a) == ask.as_ref() => l.look.clone(),
                _ => None,
            })
        })
    }

    /// The call to make now; or why not yet: the item `to` changed since it was chosen.
    pub fn call(self, to: &str) -> Option<Result<Look, String>> {
        let look = untrack(|| self.ready())?;
        let seen = self.to_hash.with_value(Clone::clone);
        if let Some((ask, seen)) = seen
            && seen != look.to_hash
        {
            self.to_hash.set_value(Some((ask, look.to_hash)));
            return Some(Err(format!(
                "{to} changed meanwhile: look at it, then press the button again."
            )));
        }
        Some(Ok(look))
    }

    /// What would change, or why it cannot.
    pub fn view(self) -> AnyView {
        part(move || {
            let ask = self.ask.with(|a| a.as_ref().and_then(|a| a.ask.clone()))?;
            let of_this = |a: &LinksArgs| a.ask.as_ref() == Some(&ask);
            Some(self.now.with(|n| match n {
                Some((a, Ok(l))) if of_this(a) => match (&l.look, &l.refused) {
                    (Some(l), _) => view! { <div inner_html=look_html(l)></div> }.into_any(),
                    (_, e) => refused(e.as_deref().unwrap_or("")),
                },
                Some((a, Err(e))) if of_this(a) => refused(e),
                _ => crate::shell::loading("Looking…").into_any(),
            }))
        })
    }
}

/// What answer `r` to `ask` says of the links the items have: a refused look at a change says
/// nothing of them, and is told where that change is.
fn links_of(ask: &LinksArgs, r: &Result<LinksLook, String>) -> Option<Result<Vec<Linked>, String>> {
    match r {
        Ok(l) => Some(Ok(l.links.clone())),
        Err(e) => ask.ask.is_none().then(|| Err(e.clone())),
    }
}

pub fn refused(why: &str) -> AnyView {
    view! { <p class="error-text">{crate::shell::said(why)}</p> }.into_any()
}

fn read(v: Value) -> Result<LinksLook, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// What would change, in the core's words, as HTML.
fn look_html(l: &Look) -> String {
    use crate::md::escape;
    let mut h = format!("<p><strong>{}</strong></p>", escape(&l.main));
    if !l.rows.is_empty() {
        let rows: String = (l.rows.iter())
            .map(|r| format!("<li>{}</li>", escape(r)))
            .collect();
        h.push_str(&format!("<ul class=\"changes looked\">{rows}</ul>"));
    }
    for n in &l.notes {
        h.push_str(&format!("<p class=\"muted\">{}</p>", escape(n)));
    }
    for w in &l.warns {
        h.push_str(&format!("<p class=\"turns\">{}</p>", escape(w)));
    }
    h
}

/// The operation of a [`Look`], as the writes take it.
pub fn op(l: &Look) -> &'static str {
    match l.op.as_str() {
        "unlink" => "unlink",
        _ => "link",
    }
}

/// The form in the item pane, kept while the app is open.
#[derive(Clone, Copy)]
pub struct Pointing {
    of: RwSignal<Option<Link>>,
    /// The item chosen, as `finder::value` has it.
    to: RwSignal<String>,
    busy: RwSignal<bool>,
    said: RwSignal<String>,
    /// Counts the forms opened and closed: an answer that comes later is not for the next.
    turn: StoredValue<u32>,
}

impl Pointing {
    pub fn new() -> Pointing {
        Pointing {
            of: RwSignal::new(None),
            to: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            said: RwSignal::new(String::new()),
            turn: StoredValue::new(0),
        }
    }

    fn set(self, of: Option<Link>) {
        self.turn.update_value(|t| *t += 1);
        self.to.set(String::new());
        self.busy.set(false);
        self.said.set(String::new());
        self.of.set(of);
    }
}

/// Whether the form of a link of the item `id` is open.
pub fn is_open(id: &str) -> bool {
    (store().pointing.of).with(|l| l.as_ref().is_some_and(|l| l.from == id))
}

/// The item `id` is left: the form of its link is closed.
pub fn leave(id: &str) {
    if untrack(|| is_open(id)) {
        store().pointing.set(None);
    }
}

const BOX: &str = ".point-form .choice-btn";

fn button_of(mark: &str) -> String {
    format!("button{}", crate::keyboard::marked("data-point", mark))
}

/// The button that opens the form for link `l` of the item `this`; none for a link that is
/// written in another item, where it is changed.
pub fn button(this: &Value, l: &Value) -> AnyView {
    if !crate::edit::writable() || l["outgoing"] == false || this["project"].is_string() {
        return ().into_any();
    }
    let link = Link::of_item(this, l);
    let p = store().pointing;
    let (mark, me) = (link.mark(), link.clone());
    let open = crate::effects::memo(move || p.of.with(|o| o.as_ref() == Some(&me)));
    view! {
        <button class="icon sm x at" data-point=mark aria-expanded=move || open.get().to_string()
            title="Point at another item… (tyr link --instead-of)" aria-label="Point at another item"
            on:click=move |ev| {
                ev.stop_propagation();
                match open.get_untracked() {
                    true => close(),
                    false => {
                        p.set(Some(link.clone()));
                        crate::keyboard::to(&[BOX]);
                    }
                }
            }>{icon(Icon::Pencil)}</button>
    }
    .into_any()
}

/// Escape and Cancel, here also while it is written: the answer is told all the same.
fn close() {
    let p = store().pointing;
    let mark = p.of.with_untracked(|l| l.as_ref().map(Link::mark));
    p.set(None);
    let own = mark.map(|m| button_of(&m)).unwrap_or_default();
    crate::keyboard::after(&[&own]);
}

/// The form of the item pane for the item `id`, while it is open. Built once: a change of the
/// item takes nothing away.
pub fn in_pane(id: String, gone: Signal<bool>) -> AnyView {
    let p = store().pointing;
    let of = crate::effects::memo(move || p.of.get().filter(|l| l.from == id));
    part(move || {
        of.get().map(|link| {
            let of = link.clone();
            form(Form {
                link,
                to: p.to,
                busy: p.busy,
                said: p.said,
                gone,
                leave: Callback::new(|()| close()),
                go: Callback::new(move |(look, again): (Look, Callback<()>)| {
                    send(p, &of, look, again);
                }),
            })
        })
    })
}

fn send(p: Pointing, link: &Link, look: Look, again: Callback<()>) {
    let turn = p.turn.get_value();
    p.busy.set(true);
    p.said.set(String::new());
    let (old, new) = (
        link.mark(),
        Link {
            old: p.to.get_untracked(),
            ..link.clone()
        },
    );
    let then = move |r: Result<Value, ApiError>| {
        // Closed meanwhile, or another link's: that stays as it is.
        let here = p.turn.get_value() == turn;
        match r {
            Ok(_) if here => {
                p.set(None);
                let next = [button_of(&new.mark()), button_of(&old)];
                crate::keyboard::after(&next.each_ref().map(String::as_str));
            }
            Ok(_) => {}
            Err(e) if here => {
                p.busy.set(false);
                p.said.set(e.message);
                again.try_run(());
            }
            Err(e) => store().toast(e.message, true),
        }
    };
    crate::edit::write_in_form(op(&look), look.args, "Pointed", then);
}

/// What the form needs of the place it stands in.
pub struct Form {
    pub link: Link,
    pub to: RwSignal<String>,
    pub busy: RwSignal<bool>,
    /// Why nothing was written.
    pub said: RwSignal<String>,
    /// The item that writes the link was deleted.
    pub gone: Signal<bool>,
    pub leave: Callback<()>,
    /// Makes the call that was shown; the second has what would change looked at again.
    pub go: Callback<(Look, Callback<()>)>,
}

pub fn form(f: Form) -> AnyView {
    let Form {
        link,
        to,
        busy,
        said,
        gone,
        leave,
        go,
    } = f;
    let (label, find) = (link.words(), Signal::stored(link.find()));
    let now = format!("{} now {}", link.link_type, link.old_name);
    let ask = crate::effects::memo(move || link.ask(to.get()));
    let looking = Looking::new(ask);
    let ready = crate::effects::memo(move || looking.ready().is_some());
    let submit = NodeRef::<leptos::html::Button>::new();
    let picked = Callback::new(move |(i, _): (tyr_core::api::ItemSummary, String)| {
        said.set(String::new());
        to.set(crate::finder::value(&i));
        // The target chosen, the next Enter points the link.
        crate::keyboard::drawn(move || {
            let b = submit.try_get_untracked().flatten();
            b.inspect(|b| crate::keyboard::give(b)).is_some()
        });
    });
    let again = Callback::new(move |()| looking.again());
    let press = move || {
        if busy.get_untracked() || gone.get_untracked() {
            return;
        }
        let name = to.with_untracked(|t| {
            untrack(|| crate::finder::known(t)).map_or(t.clone(), |i| crate::finder::name(&i))
        });
        match looking.call(&name) {
            None => {}
            Some(Err(why)) => said.set(why),
            Some(Ok(look)) => go.run((look, again)),
        }
    };
    view! {
        <form class="edit-form point-form" data-form="point" aria-label=format!("{label}: point it at another item")
            on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" {
                ev.prevent_default();
                ev.stop_propagation();
                leave.run(());
            } else {
                crate::leave::saves(&ev);
            }
            on:submit=move |ev| { ev.prevent_default(); press(); }>
            <p class="now-at">{now}</p>
            <div class="field-choice">"Point it at"{crate::finder::target_box("Point it at", find, to.into(), picked)}</div>
            <div class="answer" role="status">
                {part(move || Some(said.get()).filter(|e| !e.is_empty()).map(|e| refused(&e)))}
                {looking.view()}
            </div>
            <div class="form-actions">
                <button type="submit" class="primary" data-save node_ref=submit
                    aria-keyshortcuts="Control+Enter" title="Point the link at the item chosen (Ctrl+Enter): tyr link --instead-of"
                    prop:disabled=move || gone.get() || to.with(String::is_empty)
                    aria-disabled=move || (busy.get() || !ready.get()).then_some("true")>"Point"</button>
                <button type="button" on:click=move |_| leave.run(())>"Cancel"</button>
            </div>
        </form>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a31" type="unittest">
    /// The form of a link names where it leads now and asks for exactly that link: by its type
    /// and target, with the project of an item of another one, also for an item that is gone.
    /// The items found leave out that one and the item itself; without one chosen nothing is
    /// asked. Review's link is asked for in the same way.
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_link_asked_about() {
        let this = json!({"id": "t-id", "key": "T-1", "type": "test"});
        let far = json!({"type": "verifies", "target": "r-id", "project": "demo/kit", "outgoing": true,
            "item": {"id": "r-id", "key": "R-1", "project": "demo/kit"}});
        let l = Link::of_item(&this, &far);
        assert_eq!(l.words(), "T-1 verifies demo/kit:R-1");
        assert_eq!(l.old, "demo/kit:r-id");
        assert_eq!(l.ask(String::new()), None);
        let asked = l.ask("s-id".into()).unwrap();
        assert_eq!(
            json!(asked),
            json!({"items": ["t-id"],
                   "ask": {"link_type": "verifies", "old": "demo/kit:r-id", "to": "s-id"}})
        );
        let find = l.find();
        assert_eq!(find.without, ["t-id"]);
        assert_eq!(find.now.as_deref(), Some("demo/kit:r-id"));
        assert_eq!(
            (find.from, find.link),
            (vec!["test".into()], Some("verifies".into()))
        );
        let near =
            json!({"type": "verifies", "target": "r-id", "item": {"id": "r-id", "key": "R-1"}});
        assert_eq!(Link::of_item(&this, &near).old, "r-id");
        let gone = json!({"type": "verifies", "target": "0123456789", "item": {}});
        let gone = Link::of_item(&this, &gone);
        assert_eq!((&*gone.old, &*gone.old_name), ("0123456789", "01234567"));
        // Written with this project's own id, or by its key: as `link --instead-of` finds it.
        let own = json!({"type": "verifies", "target": "0123456789", "project": "demo/app"});
        assert_eq!(Link::of_item(&this, &own).old, "demo/app:0123456789");
        let by_key = json!({"type": "verifies", "target": "R-1", "item": null});
        assert_eq!(Link::of_item(&this, &by_key).old, "R-1");
        let of_review = json!({"type": "verifies", "item": this,
            "target": {"id": "r-id", "key": "R-1", "project": "demo/kit"}});
        assert_eq!(Link::to_review(&of_review), l);
    }

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a32" type="unittest">
    /// What would change is shown in the core's words, escaped. The call shown is the one made,
    /// and an answer to it is told also when the form is gone: neither is dropped nor decided
    /// anew.
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_shown_is_what_is_made() {
        let look = json!({"links": [], "look": {"main": "T-1 verifies <b> → R-2.",
            "warns": ["It will need a review."], "links": 1, "op": "link", "args": {"from": ["t"]}}});
        let look = read(look).unwrap().look.unwrap();
        assert_eq!(
            look_html(&look),
            "<p><strong>T-1 verifies &lt;b&gt; → R-2.</strong></p>\
             <p class=\"turns\">It will need a review.</p>"
        );
        assert_eq!((op(&look), &look.args), ("link", &json!({"from": ["t"]})));
        // Without an answer the links are not said to be none.
        let links = |ask: Option<LinkAsk>, r| {
            let ask = LinksArgs {
                items: vec!["t".into()],
                ask,
            };
            links_of(&ask, &r)
        };
        let failed = || Err("not reached".to_string());
        assert_eq!(links(None, failed()), Some(Err("not reached".into())));
        assert_eq!(links(Some(LinkAsk::default()), failed()), None);
        assert_eq!(links(None, Ok(LinksLook::default())), Some(Ok(vec![])));
        let code = include_str!("pointing.rs");
        let code = &code[..code.find("\n#[cfg(test)]\nmod tests").unwrap()];
        assert!(code.contains("write_in_form(op(&look), look.args, \"Pointed\", then)"));
        assert!(code.contains("Err(e) => store().toast(e.message, true),"));
        // Review goes on to the next link, but does not count this one as judged.
        let no = include_str!("views/review/no.rs");
        let write = &no[no.find("    fn write(self").unwrap()..];
        assert!(write.contains("(true, \"unlink\") => taken_out(&[id]),"));
        assert!(write.contains("leave_list(&[id]);"));
        let review = include_str!("views/review.rs");
        let leave = &review[review.find("\nfn leave_list(").unwrap()..];
        assert!(!leave[..leave.find("\n}\n").unwrap()].contains("review_count"));
    }
}
