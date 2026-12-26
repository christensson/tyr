//! Changing an item's key in its field form: **Next free**, what the new key affects before
//! it is saved, and the save, which writes the new key where tyr writes keys. The core's
//! `set` with `check` says all of it (`KeyNames`).

use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::create::key::number_prefix;
use tyr_core::api::create::pattern_prefix;

use crate::api::{self, ApiError};
use crate::asked::{self, Asked, At};
use crate::state::store;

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
        let p = store().project();
        let args = self
            .item
            .with_value(|(id, _, f)| looked_at(id, &f.name, &value));
        spawn_local(async move {
            let r = api::read(&p, "set", args).await;
            if self.turn.try_get_value() == Some(turn) {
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
            .with_value(|(_, ty, f)| crate::words::name_label(ty, &f.name));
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
            <div class="key-says" id="key-says" role="status">{move || match self.says.get() {
                Says::Nothing => ().into_any(),
                Says::Refused(why) => view! { <p class="error-text">{crate::shell::said(&why)}</p> }.into_any(),
                Says::Affects(lines) => lines_view(&lines),
            }}</div>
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
    let by_key = places(n, "target");
    if !by_key.is_empty() {
        out.push(format!(
            "Written by key, these get the item's id instead: {}.",
            by_key.join(", ")
        ));
    }
    out.extend(by_hand(v, false));
    out.push("Reports and commits made before keep the old key.".into());
    out
}

/// What keeps the old key and is the user's to change: words, queries and the model, and
/// what other projects show; with `written`, also what was written by key and could not be
/// given the id.
fn by_hand(v: &Value, written: bool) -> Vec<String> {
    let n = &v["names"];
    let old = (n["places"].as_array().and_then(|p| p.first()))
        .and_then(|p| p["key"].as_str())
        .unwrap_or("");
    let mut out = Vec::new();
    let lost = places(n, "target");
    if written && !lost.is_empty() {
        out.push(format!(
            "Written by key ({old}), these lead nowhere now: {}.",
            lost.join(", ")
        ));
    }
    for (kind, keep) in [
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
        out.push(format!(
            "{} has {} to it: run `{}`.",
            p["project"].as_str().unwrap_or(""),
            count(shown, "reference"),
            p["command"].as_str().unwrap_or("")
        ));
    }
    out
}

/// The files of links and references written by key: they get the id before the key goes.
fn by_key_files(names: &Value) -> Vec<String> {
    let mut f: Vec<String> = (names["places"].as_array().into_iter().flatten())
        .filter(|p| p["kind"] == "target")
        .filter_map(|p| p["file"].as_str().map(str::to_string))
        .collect();
    f.dedup();
    f
}

/// What a save tells: the old key and the new one, what was written with it and what the
/// check finds now, or that the references wait for `tyr check --fix`.
fn saved(
    v: &Value,
    field: &str,
    rewritten: Option<Result<(), String>>,
    project: Option<&str>,
) -> (String, bool) {
    let c = (v["changed"].as_array().into_iter().flatten()).find(|c| c["name"] == field);
    let key = |k: &str| c.and_then(|c| c[k].as_str()).filter(|k| !k.is_empty());
    let mut t = match (key("old"), key("new")) {
        (Some(a), Some(b)) => format!("{a} is now {b}"),
        (Some(a), None) => format!("{a} has no key now"),
        (None, Some(b)) => format!("Saved: {b}"),
        (None, None) => "Saved".into(),
    };
    let shown = v["names"]["shown"].as_u64().unwrap_or(0);
    let mut findings = v["findings"].clone();
    match &rewritten {
        // What the second write put right is no finding any more.
        Some(Ok(())) => {
            if shown > 0 {
                t.push_str(&format!(", also in {}", count(shown, "reference")));
            }
            if let Some(f) = findings.as_array_mut() {
                f.retain(|f| !f.as_str().is_some_and(|f| f.contains("[stale")));
            }
        }
        Some(Err(why)) => {
            t.push_str(&format!(
                ". Its references still show the old key: run `tyr check --fix` ({why})"
            ));
            return (t, true);
        }
        None => {}
    }
    crate::edit::told(&json!({"findings": findings}), &t, project)
}

/// What the item is, besides its text and hash: `show`'s answer, compared.
fn same_item(a: &Value, b: &Value) -> bool {
    a["title"] == b["title"] && a["fields"] == b["fields"]
}

/// Links and references written by key get the item's id, which they would lose with the
/// key: a round at a time, as `set` names only so many. `args` then has the item's hash
/// after it, when nothing else of the item (`was`, as `show` gave it) has changed. Whether
/// anything was written.
async fn ids_first(p: &str, args: &mut Value, was: &Value) -> (Vec<String>, Result<(), ApiError>) {
    let mut look = args.clone();
    look["check"] = json!(true);
    // `check` looks at fields only.
    if let Some(o) = look.as_object_mut() {
        o.remove("title");
    }
    let mut fixed: Vec<String> = Vec::new();
    loop {
        let v = match api::read(p, "set", look.clone()).await {
            Ok(v) => v,
            Err(e) => return (fixed, Err(e)),
        };
        // One that stays written by key after its file was fixed is told with the answer.
        let mut files = by_key_files(&v["names"]);
        files.retain(|f| !fixed.contains(f));
        if files.is_empty() {
            return (fixed, Ok(()));
        }
        if let Err(e) = api::read(p, "assign_ids", json!({"paths": files})).await {
            return (fixed, Err(e));
        }
        fixed.extend(files);
        match api::read(p, "show", json!({"item": args["item"]})).await {
            Ok(now) if same_item(&now, was) => {
                args["expected"] = now["hash"].clone();
                look["expected"] = now["hash"].clone();
            }
            // The hash from before stays: `set` says that it changed.
            Ok(_) => {}
            Err(e) => return (fixed, Err(e)),
        }
    }
}

/// Run `set` with `args`, which give the item (`was`, as `show` gave it) another key: links
/// and references written by key get the id before, and what tyr writes from the key is
/// written after. Tells how it went, except a refusal: `then` gets that. What stays to be
/// changed by hand is kept ([`left_view`]).
pub fn save(key: Key, mut args: Value, was: Value, then: Box<dyn FnOnce(Result<Value, ApiError>)>) {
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
        let (mut files, ready) = ids_first(&p, &mut args, &was).await;
        let wrote = match ready {
            Ok(()) => api::read(&p, "set", args).await,
            Err(e) => Err(e),
        };
        s.waited();
        let v = match wrote {
            Ok(v) => v,
            Err(e) => {
                s.renaming.update_value(|r| {
                    r.remove(&id);
                });
                if !files.is_empty() {
                    let n = count(files.len() as u64, "file");
                    s.toast(
                        format!(
                            "Not saved, but the links and references by key in {n} name the id now"
                        ),
                        true,
                    );
                    s.written();
                }
                return then(Err(e));
            }
        };
        files.extend(texts(&v["names"]["files"]).into_iter().map(str::to_string));
        let fixed = match files.is_empty() {
            true => None,
            false => Some(
                (api::read(&p, "assign_ids", json!({"paths": files})).await)
                    .map(|_| ())
                    .map_err(|e| e.message),
            ),
        };
        s.waited();
        let (t, warn) = saved(&v, &field, fixed, elsewhere.as_deref());
        match warn {
            true => s.toast_warn(t),
            false => s.toast(t, false),
        }
        s.written();
        leave(&p, &id, by_hand(&v, true));
        then(Ok(v));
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

/// What the item's key changes left to be changed by hand, until **Done**.
pub fn left_view(project: String, id: String) -> AnyView {
    let at = StoredValue::new((project, id));
    let lines = crate::effects::memo(move || {
        at.with_value(|at| LEFT.with(|l| l.with(|l| l.get(at).cloned())))
    });
    (move || {
        lines.get().map(|l| {
            view! {
                <div class="key-left" role="status">
                    <p>"The old key stays here, for you to change:"</p>
                    {lines_view(&l)}
                    <button type="button" class="sm" on:click=move |ev| {
                        crate::shell::focus_in(crate::shell::around(&ev, "section"), ".head-action");
                        at.with_value(|at| LEFT.with(|l| l.update(|l| { l.remove(at); })));
                    }>"Done"</button>
                </div>
            }
        })
    })
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::{Access, Workspace, ops};

    /// <tyr-item id="0afabcd0-db23-4fa7-93ee-61f9f8e942ca" type="unittest">
    /// What a new key affects is said from what `set` with `check` answers: the references
    /// counted with their files, those written by key, the reviewed links that turn suspect,
    /// and what keeps the old key, which a save leaves behind to be read. A key like the one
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
            "Links stay. 1 reference in 1 file gets the new key: b.md."
        );
        assert_eq!(
            said[1..3],
            [
                "Written by key, these get the item's id instead: b.md:4.",
                "Plain words keep LMP-1: b.md:1."
            ]
        );
        assert_eq!(by_key_files(&v["names"]), ["b.md"]);
        assert!(affects(&look("LMP-1").unwrap()).is_empty());
        assert!(affects(&look("").unwrap())[0].contains("gets its short id"));
        assert!(look("lamp").is_err());

        let v = json!({"changed": [{"name": "ref", "old": "A-1", "new": "A-2"}], "suspect": 2,
            "names": {"shown": 0, "more": 3,
                "places": [{"file": "m.yaml", "line": 3, "key": "A-1", "kind": "model"},
                    {"file": "q.md", "line": 5, "key": "A-1", "kind": "query"}],
                "projects": [{"project": "demo/app", "shown": 1, "command": "tyr x"}]}});
        assert_eq!(affects(&v)[0], "Links stay. 2 reviewed links turn suspect.");
        assert_eq!(
            by_hand(&v, true),
            [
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
    /// project's pattern fixes the prefix, from that alone, whatever the item had. When the
    /// references could not be written after the key, the save says so with the command, and
    /// what it wrote is no finding.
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
            "names": {"shown": 2}, "findings": ["warning[stale-ref]: it reads A-1"]});
        let (t, warn) = saved(&v, "key", Some(Err("no access".into())), None);
        assert!(warn && t.starts_with("A-1 is now A-2.") && t.contains("`tyr check --fix`"));
        let done = saved(&v, "key", Some(Ok(())), None);
        assert_eq!(done, ("A-1 is now A-2, also in 2 references".into(), false));
    }
}
