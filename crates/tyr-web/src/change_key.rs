//! Changing an item's key in its field form: **Next free**, what the new key affects before
//! it is saved, and what a save tells and leaves to be changed by hand. The core's `set`
//! writes the new key in the references too, and says all of it (`KeyNames`), with `check`
//! before.

use std::time::Duration;

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::create::key::number_prefix;
use tyr_core::api::create::pattern_prefix;
use tyr_core::shell::Word;

use crate::api::{self, ApiError};
use crate::asked::{self, Asked, At};
use crate::state::{TypeOf, store};

/// How long typing rests before what the key affects is asked (ms).
const REST: u64 = 250;

/// What is known of the key typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Says {
    /// It is the item's key.
    #[default]
    Nothing,
    /// What it affects, a sentence each.
    Affects(Vec<String>),
    /// Why it cannot be the item's key.
    Refused(String),
}

/// The key in an open field form.
#[derive(Clone, Copy)]
pub struct Key {
    /// The item's id, its type and the field its type keeps the key in.
    pub item: StoredValue<(String, String, Asked)>,
    /// As written, and as typed.
    pub start: RwSignal<String>,
    pub mine: RwSignal<String>,
    pub says: RwSignal<Says>,
    /// How many times it was asked: only the last answer counts.
    turn: StoredValue<u64>,
    /// One is asked now: the server finishes each, so the next waits.
    asking: StoredValue<bool>,
}

/// The arguments that look at `value` as the key of item `id`, writing nothing.
fn looked_at(id: &str, field: &str, value: &str) -> Value {
    json!({"item": id, "fields": [format!("{field}={value}")], "check": true})
}

impl Key {
    pub fn new(
        id: &str,
        ty: &str,
        field: Asked,
        start: RwSignal<String>,
        mine: RwSignal<String>,
    ) -> Key {
        Key {
            item: StoredValue::new((id.to_string(), ty.to_string(), field)),
            start,
            mine,
            says: RwSignal::new(Says::Nothing),
            turn: StoredValue::new(0),
            asking: StoredValue::new(false),
        }
    }

    /// Ask what the key typed affects once typing rests, while `on`: again when the project
    /// changes, since the key may be taken by then.
    pub fn follow(self, on: impl Fn() -> bool + 'static) {
        let s = store();
        crate::effects::effect(move || {
            let on = on();
            let (start, mine) = (self.start.get(), self.mine.get());
            s.rev.track();
            let turn = self.turn.get_value() + 1;
            self.turn.set_value(turn);
            if !on || mine == start {
                self.says.set(Says::Nothing);
                return;
            }
            set_timeout(
                move || {
                    if self.turn.try_get_value() == Some(turn) {
                        self.ask(turn, mine);
                    }
                },
                Duration::from_millis(REST),
            );
        });
    }

    fn ask(self, turn: u64, value: String) {
        if self.asking.get_value() {
            return;
        }
        self.asking.set_value(true);
        let p = store().project();
        let args = self
            .item
            .with_value(|(id, _, f)| looked_at(id, &f.name, &value));
        spawn_local(async move {
            let r = api::read(&p, "set", args).await;
            self.asking.try_set_value(false);
            let now = self.turn.try_get_value();
            if let (Some(now), Some(mine)) = (now, self.mine.try_get_untracked())
                && now != turn
                && Some(&mine) != self.start.try_get_untracked().as_ref()
            {
                // Typed on meanwhile.
                self.ask(now, mine);
            }
            if now == Some(turn) {
                self.says.set(match r {
                    Ok(v) => Says::Affects(affects(&v)),
                    Err(e) => Says::Refused(e.message),
                });
            }
        });
    }

    /// Type the next free key: with the prefix typed, else with the item's, else the one a
    /// new item here is offered. The first that the model takes.
    fn next_free(self) {
        let s = store();
        let p = s.project();
        let turn = self.turn.get_value();
        let before = self.mine.get_untracked();
        let (id, field, tries) = self.item.with_value(|(id, ty, f)| {
            let offered = || {
                let row = s.index.with_untracked(|i| i.by_id.get(id).copied());
                s.index.with_untracked(|i| {
                    let r = &i.rows[row?];
                    let at = At {
                        beside: Some(id),
                        file: &r.file,
                        line: Some(r.line),
                        ..Default::default()
                    };
                    let none = Default::default();
                    let k = s
                        .model
                        .with_untracked(|m| asked::offered(i, m, ty, f, at, &none));
                    Some(k).filter(|k| !k.is_empty())
                })
            };
            let start = self.start.get_untracked();
            let mut t = tries(&f.hint, &before, &start);
            t.extend(offered());
            (id.clone(), f.name.clone(), t)
        });
        spawn_local(async move {
            let mut why = String::new();
            for t in tries {
                match api::read(&p, "set", looked_at(&id, &field, &t)).await {
                    Ok(v) => {
                        let to = new_key(&v, &field).unwrap_or(t);
                        // Typed on meanwhile: that stands.
                        if self.mine.try_get_untracked() == Some(before) {
                            self.mine.set(to);
                        }
                        return;
                    }
                    Err(e) => why = e.message,
                }
            }
            if why.is_empty() {
                why = "No free key can be worked out: type one.".into();
            }
            // Of what stands in the field now, as asked last, or of nothing.
            if self.turn.try_get_value() == Some(turn) {
                self.says.set(Says::Refused(why));
            }
        });
    }

    /// The key's input and **Next free** beside it.
    pub fn input(self) -> AnyView {
        let label = self
            .item
            .with_value(|(_, ty, f)| crate::words::name_label(&TypeOf::own(ty), &f.name));
        let refused = move || {
            self.says
                .with(|s| matches!(s, Says::Refused(_)))
                .to_string()
        };
        view! {
            <label>{label}<input type="text" spellcheck="false" autocomplete="off" aria-describedby="key-says" aria-invalid=refused
                prop:value=move || self.mine.get() on:input=move |ev| self.mine.set(event_target_value(&ev))/></label>
            <button type="button" class="next-free" title="The next free number: of the prefix typed, else of the item's key"
                on:click=move |_| self.next_free()>"Next free"</button>
        }
        .into_any()
    }

    /// Below it: what the key typed affects, or why it is refused.
    pub fn view(self) -> AnyView {
        view! {
            <div class="key-says" id="key-says" role="status">{part(move || match self.says.get() {
                Says::Nothing => ().into_any(),
                Says::Refused(why) => view! { <p class="error-text">{crate::shell::said(&why)}</p> }.into_any(),
                Says::Affects(lines) => lines_view(&lines),
            })}</div>
        }
        .into_any()
    }
}

/// Sentences, one below another, their commands as code.
pub fn lines_view(lines: &[String]) -> AnyView {
    let html: String = (lines.iter())
        .map(|l| format!("<p>{}</p>", crate::md::code_spans(l)))
        .collect();
    view! { <div class="small" inner_html=html></div> }.into_any()
}

/// The keys to look at in turn for the next free one (`PREFIX#` counts up): the prefix a
/// pattern (`hint`) fixes is the only one there is; else that of the key typed, then that of
/// the key written.
fn tries(hint: &str, typed: &str, written: &str) -> Vec<String> {
    let prefix = |k: &str| match k.trim() {
        k if k.ends_with(['-', '_', '.', '/']) => Some(k.to_string()),
        k => number_prefix(k).map(str::to_string),
    };
    let mut out: Vec<String> = match pattern_prefix(hint) {
        Some(p) => vec![p],
        None => prefix(typed).into_iter().chain(prefix(written)).collect(),
    };
    out.dedup();
    out.iter_mut().for_each(|p| p.push('#'));
    out
}

/// The key that `set` answered with, looked at or written.
fn new_key(v: &Value, field: &str) -> Option<String> {
    let c = (v["changed"].as_array()?.iter()).find(|c| c["name"] == field)?;
    c["new"].as_str().map(str::to_string)
}

fn count(n: u64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn texts(v: &Value) -> Vec<&str> {
    (v.as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect()
}

/// The places of `names` of a `kind`, as `file:line`.
fn places(names: &Value, kind: &str) -> Vec<String> {
    (names["places"].as_array().into_iter().flatten())
        .filter(|p| p["kind"] == kind)
        .map(|p| format!("{}:{}", p["file"].as_str().unwrap_or(""), p["line"]))
        .collect()
}

/// What `set` with `check` says a new key affects.
fn affects(v: &Value) -> Vec<String> {
    let n = &v["names"];
    let suspect = v["suspect"].as_u64().filter(|n| *n > 0).map(|k| {
        let turn = if k == 1 { "turns" } else { "turn" };
        format!("{} {turn} suspect.", count(k, "reviewed link"))
    });
    // It had no key before.
    if n.is_null() {
        return suspect.into_iter().collect();
    }
    // Emptied: nothing names it but its id.
    let to = match (v["changed"].as_array().into_iter().flatten()).any(|c| c["new"].is_string()) {
        true => "the new key",
        false => "its short id",
    };
    let mut first = "Links stay.".to_string();
    let files = texts(&n["files"]);
    if let Some(shown) = n["shown"].as_u64().filter(|n| *n > 0) {
        let get = if shown == 1 { "gets" } else { "get" };
        first.push_str(&format!(
            " {} in {} {get} {to}: {}.",
            count(shown, "reference"),
            count(files.len() as u64, "file"),
            files.join(", ")
        ));
    }
    if let Some(s) = suspect {
        first.push_str(&format!(" {s}"));
    }
    let mut out = vec![first];
    out.extend(by_hand(v));
    out.push("Reports and commits made before keep the old key.".into());
    out
}

/// What keeps the old key and is the user's to change: words, queries and the model, what
/// was wrong before, and what other projects show.
fn by_hand(v: &Value) -> Vec<String> {
    let n = &v["names"];
    let old = (n["places"].as_array().and_then(|p| p.first()))
        .and_then(|p| p["key"].as_str())
        .unwrap_or("");
    let mut out = Vec::new();
    for (kind, keep) in [
        ("target", "Links by key that the model does not allow keep"),
        (
            "stale",
            "References out of date before (`tyr check --fix`) keep",
        ),
        (
            "dropped",
            "Lists lose the item: write the new key where their queries keep",
        ),
        ("text", "Plain words keep"),
        ("query", "Queries keep"),
        ("model", "The model keeps"),
    ] {
        let at = places(n, kind);
        if !at.is_empty() {
            out.push(format!("{keep} {old}: {}.", at.join(", ")));
        }
    }
    if let Some(more) = n["more"].as_u64().filter(|n| *n > 0) {
        out.push(format!(
            "And {} more: search for {old}.",
            count(more, "place")
        ));
    }
    for p in n["projects"].as_array().into_iter().flatten() {
        let shown = p["shown"].as_u64().unwrap_or(0);
        let command: Word = serde_json::from_value(p["command"].clone()).unwrap_or_default();
        out.push(tyr_core::hint!(
            "{} has {} to it: run `{}`.",
            p["project"].as_str().unwrap_or(""),
            count(shown, "reference"),
            command
        ));
    }
    out
}

/// What a save tells: the old key and the new one, how many references were written with
/// it, and what the check finds now.
fn saved(v: &Value, field: &str, project: Option<&str>) -> (String, bool) {
    let c = (v["changed"].as_array().into_iter().flatten()).find(|c| c["name"] == field);
    let key = |k: &str| c.and_then(|c| c[k].as_str()).filter(|k| !k.is_empty());
    let mut t = match (key("old"), key("new")) {
        (Some(a), Some(b)) => format!("{a} is now {b}"),
        (Some(a), None) => format!("{a} has no key now"),
        (None, Some(b)) => format!("Saved: {b}"),
        (None, None) => "Saved".into(),
    };
    if let Some(shown) = v["names"]["shown"].as_u64().filter(|n| *n > 0) {
        t.push_str(&format!(", also in {}", count(shown, "reference")));
    }
    crate::edit::told(
        &json!({"findings": v["findings"], "still": v["still"]}),
        &t,
        project,
    )
}

/// Run `set` with `args`, which give the item another key. Tells how it went, except a
/// refusal: `then` gets that. What stays to be changed by hand is kept ([`left_view`]).
pub fn save(key: Key, args: Value, then: Box<dyn FnOnce(Result<Value, ApiError>)>) {
    let s = store();
    let p = s.project();
    let elsewhere = crate::edit::elsewhere();
    let (id, field) = key
        .item
        .with_value(|(id, _, f)| (id.clone(), f.name.clone()));
    s.renaming.update_value(|r| {
        r.insert(id.clone());
    });
    spawn_local(async move {
        let wrote = api::op(&p, "set", args).await.map(|(v, at)| {
            s.wrote_at(at, std::slice::from_ref(&id));
            v
        });
        s.waited();
        match &wrote {
            Ok(v) => {
                let (t, warn) = saved(v, &field, elsewhere.as_deref());
                match warn {
                    true => s.toast_warn(t),
                    false => s.toast(t, false),
                }
                s.written();
                leave(&p, &id, by_hand(v));
            }
            Err(_) => s.renaming.update_value(|r| {
                r.remove(&id);
            }),
        }
        then(wrote);
    });
}

/// What key changes left to be changed by hand, by project and item.
type Left = std::collections::HashMap<(String, String), Vec<String>>;

thread_local! {
    /// Kept while the page is open: the user goes to the places and comes back.
    static LEFT: ArcRwSignal<Left> = ArcRwSignal::new(Left::new());
}

/// Keep `lines` for the item, after those of a key it had before.
fn leave(project: &str, id: &str, lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    let at = (project.to_string(), id.to_string());
    LEFT.with(|l| l.update(|l| l.entry(at).or_default().extend(lines)));
}

/// Whether [`left_view`] has something to say (followed).
pub fn has_left(project: &str, id: &str) -> bool {
    LEFT.with(|l| l.with(|l| l.keys().any(|(p, i)| p == project && i == id)))
}

/// What the item's key changes left to be changed by hand, until **Done**.
pub fn left_view(project: String, id: String) -> AnyView {
    let at = StoredValue::new((project, id));
    let lines = crate::effects::memo(move || {
        at.with_value(|at| LEFT.with(|l| l.with(|l| l.get(at).cloned())))
    });
    part(move || {
        lines.get().map(|l| {
            view! {
                <div class="key-left" role="status">
                    <p>"The old key stays here:"</p>
                    {lines_view(&l)}
                    <button type="button" class="sm" on:click=move |ev| {
                        crate::keyboard::within(crate::shell::around(&ev, "section"), ".head-action");
                        at.with_value(|at| LEFT.with(|l| l.update(|l| { l.remove(at); })));
                    }>"Done"</button>
                </div>
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::{Access, Workspace, ops};

    /// <tyr-item id="0afabcd0-db23-4fa7-93ee-61f9f8e942ca" type="unittest">
    /// What a new key affects is said from what `set` with `check` answers: the references
    /// counted with their files, those written by key among them, the reviewed links that turn suspect,
    /// and what keeps the old key, which a save leaves behind to be read, lists that lose the
    /// item apart. A key like the one
    /// the item has says nothing.
    /// <tyr-link type="verifies" target="4fbc1aad-ac08-4b9d-b31b-002678b3fe08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_new_key_affects() {
        let dir = std::env::temp_dir().join(format!("tyr-web-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        let id = "1aaaaaaa-0000-4000-8000-000000000000";
        write(
            "tyr-model.yaml",
            concat!(
                "items:\n  - name: req\n    fields:\n",
                "      - {name: ref, type: {type: pattern, regex: '[A-Z]+-\\d+'}, unique: true}\n",
            ),
        );
        write(
            "a.md",
            &format!(
                "<tyr-item id=\"{id}\" type=\"req\" ref=\"LMP-1\">\n\n# Lamp\n\n</tyr-item>\n"
            ),
        );
        write(
            "b.md",
            &format!(
                concat!(
                    "Plain LMP-1.\n\n<tyr-ref target=\"{}\">[LMP-1](a.md#lamp)</tyr-ref>\n",
                    "<tyr-ref target=\"LMP-1\">x</tyr-ref>\n",
                ),
                id
            ),
        );
        let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let model = (ops::find("model").unwrap().run(&mut ws, json!({})))
            .unwrap()
            .to_json();
        let field = asked::key_field(&model, "req").unwrap().name;
        assert_eq!(field, "ref");
        let mut look = |value: &str| {
            (ops::find("set").unwrap())
                .run(&mut ws, looked_at(id, &field, value))
                .map(|o| o.to_json())
        };
        let v = look("LMP-#").unwrap();
        assert_eq!(new_key(&v, &field).as_deref(), Some("LMP-2"));
        let said = affects(&v);
        assert_eq!(
            said[0],
            "Links stay. 2 references in 1 file get the new key: b.md."
        );
        assert_eq!(said[1], "Plain words keep LMP-1: b.md:1.");
        assert!(affects(&look("LMP-1").unwrap()).is_empty());
        assert!(affects(&look("").unwrap())[0].contains("get its short id"));
        assert!(look("lamp").is_err());

        let v = json!({"changed": [{"name": "ref", "old": "A-1", "new": "A-2"}], "suspect": 2,
            "names": {"shown": 0, "more": 3,
                "places": [{"file": "m.yaml", "line": 3, "key": "A-1", "kind": "model"},
                    {"file": "q.md", "line": 5, "key": "A-1", "kind": "query"},
                    {"file": "q.md", "line": 9, "key": "A-1", "kind": "dropped"},
                    {"file": "r.md", "line": 7, "key": "A-1", "kind": "stale"}],
                "projects": [{"project": "demo/app", "shown": 1, "command": "tyr x"}]}});
        assert_eq!(affects(&v)[0], "Links stay. 2 reviewed links turn suspect.");
        assert_eq!(
            by_hand(&v),
            [
                "References out of date before (`tyr check --fix`) keep A-1: r.md:7.",
                "Lists lose the item: write the new key where their queries keep A-1: q.md:9.",
                "Queries keep A-1: q.md:5.",
                "The model keeps A-1: m.yaml:3.",
                "And 3 places more: search for A-1.",
                "demo/app has 1 reference to it: run `tyr x`."
            ]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// <tyr-item id="7ed49bfe-607c-4e8e-b6f6-e05a6fd1f3c4" type="unittest">
    /// Next free counts up from the prefix typed, else from the item's key; where the
    /// project's pattern fixes the prefix, from that alone, whatever the item had. The save
    /// says both keys and how many references were written with the new one.
    /// <tyr-link type="verifies" target="4fbc1aad-ac08-4b9d-b31b-002678b3fe08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn next_free_and_the_save_said() {
        let any = "[A-Z]+(-[A-Z]+)*-\\d+";
        assert_eq!(
            tries(any, "SYS-PAN-", "SYS-BRK-1"),
            ["SYS-PAN-#", "SYS-BRK-#"]
        );
        assert_eq!(tries(any, "SYS-BRK-1", "SYS-BRK-1"), ["SYS-BRK-#"]);
        assert_eq!(tries(any, "", "SYS-BRK-1"), ["SYS-BRK-#"]);
        assert_eq!(tries("OWN-\\d+", "CUS-1", "CUS-1"), ["OWN-#"]);
        assert!(tries(any, "", "").is_empty());

        let v = json!({"changed": [{"name": "key", "old": "A-1", "new": "A-2"}],
            "names": {"shown": 2}, "findings": []});
        let done = saved(&v, "key", None);
        assert_eq!(done, ("A-1 is now A-2, also in 2 references".into(), false));
    }
}
