//! Builders (ADR 0021, M4): a reference, a list, a list kept by a query and a table, each
//! written by one `ref` call; and prose between items, edited with `edit_doc`. The form
//! shows the `tyr ref` command it runs, so the user learns the words an agent uses.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use crate::api;
use crate::edit::write;
use crate::icons::{Icon, icon};
use crate::state::store;

/// What the builder writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A mention in the text becomes a `<tyr-ref>`.
    Reference,
    /// Items added to a `<tyr-list>`.
    List,
    /// Items added to a `<tyr-table>`.
    Table,
}

/// The builder's choices, as the user left them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub to: Vec<String>,
    pub mention: String,
    pub key_title: bool,
    pub query: String,
    pub by_key: bool,
    pub limit: String,
    pub columns: String,
    /// In a document: the heading whose section a new list or table ends (`after`); empty
    /// for the document's end.
    pub after: String,
}

fn words(s: &str) -> Vec<String> {
    s.split([',', ' '])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The `ref` arguments for a builder's choices, or what is missing.
pub fn ref_args(
    kind: Kind,
    from: &str,
    expected: Option<&str>,
    s: &Spec,
) -> Result<Value, &'static str> {
    let q = s.query.trim();
    let mut a = json!({"from": from});
    match kind {
        Kind::Reference => {
            let [to] = s.to.as_slice() else {
                return Err("Choose the item to refer to");
            };
            a["to"] = json!([to]);
            if !s.mention.trim().is_empty() {
                a["mention"] = json!(s.mention.trim());
            }
        }
        Kind::List | Kind::Table => {
            if s.to.is_empty() && q.is_empty() {
                return Err("Choose items, or give a query");
            }
            if !s.to.is_empty() {
                a["to"] = json!(s.to);
            }
            if kind == Kind::List {
                a["list"] = json!(true);
            } else {
                a["table"] = json!(true);
                let c = words(&s.columns);
                if !c.is_empty() {
                    a["columns"] = json!(c);
                }
            }
            if !s.after.trim().is_empty() {
                a["after"] = json!(s.after.trim());
            }
            if !q.is_empty() {
                a["query"] = json!(q);
                if s.by_key {
                    a["sort"] = json!("key");
                }
                match s.limit.trim() {
                    "" => {}
                    n => match n.parse::<usize>() {
                        Ok(n) if n > 0 => a["limit"] = json!(n),
                        _ => return Err("The limit is a number of items"),
                    },
                }
            }
        }
    }
    if s.key_title {
        a["show"] = json!("key-title");
    }
    if let Some(e) = expected {
        a["expected"] = json!(e);
    }
    Ok(a)
}

/// Quote a word for a POSIX shell when it needs it.
fn sh(w: &str) -> String {
    if !w.is_empty()
        && w.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:,".contains(c))
    {
        w.to_string()
    } else {
        format!("'{}'", w.replace('\'', r"'\''"))
    }
}

/// The `tyr ref` command that writes the same as `args` (without `expected`).
pub fn ref_command(args: &Value) -> String {
    let mut c = vec![
        "tyr ref".to_string(),
        sh(args["from"].as_str().unwrap_or("")),
    ];
    for t in args["to"].as_array().into_iter().flatten() {
        c.push(sh(t.as_str().unwrap_or("")));
    }
    for flag in ["list", "table"] {
        if args[flag] == json!(true) && !(flag == "table" && args["columns"].is_array()) {
            c.push(format!("--{flag}"));
        }
    }
    if let Some(cols) = args["columns"].as_array() {
        let cols: Vec<&str> = cols.iter().filter_map(Value::as_str).collect();
        c.push(format!("--columns {}", sh(&cols.join(","))));
    }
    for (flag, key) in [
        ("--mention", "mention"),
        ("-q", "query"),
        ("--sort", "sort"),
        ("--show", "show"),
        ("--after", "after"),
    ] {
        if let Some(v) = args[key].as_str() {
            c.push(format!("{flag} {}", sh(v)));
        }
    }
    if let Some(n) = args["limit"].as_u64() {
        c.push(format!("--limit {n}"));
    }
    c.join(" ")
}

/// The query box's example: a query for the model's first item type, so that it runs as
/// written.
pub fn query_example(model: &Value) -> String {
    let t = model["items"][0]["name"].as_str().unwrap_or("sw_req");
    format!("CEL, as tyr list -q: type == \"{t}\"")
}

/// What the query preview says: how many items the query finds, the first few, and how
/// many of them a limit keeps (the order is the list's own).
pub fn found(keys: &[String], limit: Option<usize>) -> String {
    let n = keys.len();
    let mut t = format!("Finds {n} item{}", if n == 1 { "" } else { "s" });
    if n > 0 {
        let shown: Vec<&str> = keys.iter().take(8).map(String::as_str).collect();
        t.push_str(&format!(
            ": {}{}",
            shown.join(", "),
            if n > shown.len() { ", …" } else { "" }
        ));
    }
    if let Some(l) = limit.filter(|l| *l < n) {
        t.push_str(&format!("; the limit keeps {l}"));
    }
    t
}

/// The builder, writing into `from` (an item, or a Markdown file for its text outside
/// items). `close` is called after a write.
///
/// `headings`: a document's headings, offered as where a new list or table goes (after
/// the section of one); none for an item, where it goes at the end of its text.
pub fn refer_form(
    from: String,
    place: String,
    expected: Option<String>,
    start: Kind,
    headings: Vec<String>,
    close: impl Fn() + Send + Sync + 'static,
) -> AnyView {
    // One form for every caller: a closure type of its own would copy it. Run with
    // `try_run`: a write's answer may come after the form is gone.
    let close = Callback::new(move |()| close());
    refer_form_built(from, place, expected, start, headings, close)
}

fn refer_form_built(
    from: String,
    place: String,
    expected: Option<String>,
    start: Kind,
    headings: Vec<String>,
    close: Callback<()>,
) -> AnyView {
    let s = store();
    let kind = RwSignal::new(start);
    let spec = RwSignal::new(Spec {
        columns: "key, title".into(),
        ..Spec::default()
    });
    let pick = RwSignal::new(String::new());
    let from_c = from.clone();
    let args =
        Memo::new(move |_| spec.with(|sp| ref_args(kind.get(), &from_c, expected.as_deref(), sp)));
    // The query's items now: asked 300 ms after the query (or the kind) last changed,
    // the late answers dropped. The builder may be gone by then.
    let preview = RwSignal::new(None::<Result<Vec<String>, String>>);
    let seq = StoredValue::new(0u64);
    let query = Memo::new(move |_| {
        (kind.get() != Kind::Reference)
            .then(|| spec.with(|sp| sp.query.trim().to_string()))
            .filter(|q| !q.is_empty())
    });
    Effect::new(move |_| {
        let q = query.get();
        seq.update_value(|n| *n += 1);
        let me = seq.get_value();
        let Some(q) = q else {
            preview.set(None);
            return;
        };
        let p = s.project();
        set_timeout(
            move || {
                if seq.try_get_value() != Some(me) {
                    return;
                }
                spawn_local(async move {
                    let r = api::read(&p, "list", json!({"query": q, "select": ["key"]})).await;
                    if seq.try_get_value() != Some(me) {
                        return;
                    }
                    preview.try_set(Some(match r {
                        Ok(v) => Ok(v["rows"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|row| match &row[0] {
                                Value::String(k) => k.clone(),
                                _ => "(no key)".into(),
                            })
                            .collect()),
                        Err(e) => Err(e.message),
                    }));
                });
            },
            std::time::Duration::from_millis(300),
        );
    });
    let busy = RwSignal::new(false);
    let add_pick = move || {
        let name = pick.get_untracked();
        let name = name.split(':').next().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return;
        }
        spec.update(|sp| {
            if kind.get_untracked() == Kind::Reference {
                sp.to.clear();
            }
            if !sp.to.contains(&name) {
                sp.to.push(name);
            }
        });
        pick.set(String::new());
    };
    let tab = move |k: Kind, label: &'static str, hint: &'static str| {
        view! {
            <button type="button" title=hint aria-pressed=move || (kind.get() == k).to_string()
                class:active=move || kind.get() == k on:click=move |_| {
                    kind.set(k);
                    if k == Kind::Reference { spec.update(|sp| sp.to.truncate(1)); }
                }>{label}</button>
        }
    };
    let options = move || {
        s.index.with(|i| {
            i.rows
                .iter()
                .filter(|r| !r.obsolete)
                .map(|r| (r.name(), r.title()))
                .collect::<Vec<_>>()
        })
    };
    let field = move |label: &'static str,
                      get: fn(&Spec) -> String,
                      set: fn(&mut Spec, String),
                      ph: String| {
        view! {
            <label class="field"><span>{label}</span>
                <input type="text" placeholder=ph prop:value=move || spec.with(get)
                    on:input=move |ev| { let v = event_target_value(&ev); spec.update(|sp| set(sp, v)); }/>
            </label>
        }
    };
    view! {
        <form class="edit-form builder" on:submit=move |ev| {
            ev.prevent_default();
            if busy.get_untracked() { return; }
            if let Ok(a) = args.get_untracked() {
                let done = match kind.get_untracked() { Kind::Reference => "Reference written", Kind::List => "List written", Kind::Table => "Table written" };
                busy.set(true);
                write("ref", a, done, move |r| { busy.try_set(false); if r.is_ok() { close.try_run(()); } });
            }
        }>
            <h4>{place}</h4>
            <div class="seg" role="group" aria-label="What to write">
                {tab(Kind::Reference, "Reference", "Turn a mention in the text into a <tyr-ref>")}
                {tab(Kind::List, "List", "Add items to a <tyr-list>, or keep it filled by a query")}
                {tab(Kind::Table, "Table", "Add items to a <tyr-table> with columns")}
            </div>
            <div class="picks">
                {move || spec.with(|sp| sp.to.clone()).into_iter().map(|t| {
                    let t2 = t.clone();
                    let label = format!("Remove {t}");
                    view! { <span class="chip">{t}<button type="button" aria-label=label.clone() title=label on:click=move |_| spec.update(|sp| sp.to.retain(|x| *x != t2))>{icon(Icon::X)}</button></span> }
                }).collect_view()}
                <input type="text" list="ref-targets" aria-label="Item"
                    placeholder=move || if kind.get() == Kind::Reference { "Key of the item to refer to" } else { "Add an item by key (Enter)" }
                    prop:value=move || pick.get() on:input=move |ev| pick.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" && !pick.get_untracked().trim().is_empty() { ev.prevent_default(); add_pick(); }/>
                <button type="button" prop:disabled=move || pick.with(|p| p.trim().is_empty()) on:click=move |_| add_pick()>"Add"</button>
                <datalist id="ref-targets">
                    {move || options().into_iter().map(|(n, t)| view! { <option value=n>{t}</option> }).collect_view()}
                </datalist>
            </div>
            {move || match kind.get() {
                Kind::Reference => field("Mention", |sp| sp.mention.clone(), |sp, v| sp.mention = v,
                    "Text that becomes the reference (default: its key)".into()).into_any(),
                k => view! {
                    {field("Query", |sp| sp.query.clone(), |sp, v| sp.query = v, s.model.with_untracked(query_example))}
                    {move || preview.get().map(|p| match p {
                        Ok(keys) => {
                            let limit = spec.with(|sp| sp.limit.trim().parse::<usize>().ok());
                            view! { <p class="muted small preview" aria-live="polite">{found(&keys, limit)}</p> }.into_any()
                        }
                        Err(e) => view! { <p class="error-text small preview">{e}</p> }.into_any(),
                    })}
                    {move || (!spec.with(|sp| sp.query.trim().is_empty())).then(|| view! {
                        <div class="form-actions">
                            <label class="check"><input type="checkbox" prop:checked=move || spec.with(|sp| sp.by_key)
                                on:change=move |ev| { let c = event_target_checked(&ev); spec.update(|sp| sp.by_key = c); }/>"order by key"</label>
                            {field("Limit", |sp| sp.limit.clone(), |sp, v| sp.limit = v, "all".into())}
                        </div>
                    })}
                    {(k == Kind::Table).then(|| field("Columns", |sp| sp.columns.clone(), |sp, v| sp.columns = v, "key, title, status".into()))}
                    {(!headings.is_empty()).then(|| { let hs = headings.clone(); view! {
                        <label class="field"><span>"Place"</span>
                            <select title="Where a new list or table goes (tyr ref FILE --after HEADING)"
                                on:change=move |ev| { let v = event_target_value(&ev); spec.update(|sp| sp.after = v); }>
                                <option value="" selected=move || spec.with(|sp| sp.after.is_empty())>"At the end of the document"</option>
                                {hs.into_iter().map(|h| { let h2 = h.clone(); view! {
                                    <option value=h.clone() selected=move || spec.with(|sp| sp.after == h2)>{format!("At the end of “{h}”")}</option>
                                } }).collect_view()}
                            </select>
                        </label>
                    } })}
                }.into_any(),
            }}
            <label class="check"><input type="checkbox" prop:checked=move || spec.with(|sp| sp.key_title)
                on:change=move |ev| { let c = event_target_checked(&ev); spec.update(|sp| sp.key_title = c); }/>"show the title too"</label>
            <p class="cmd small"><code>{move || match args.get() { Ok(a) => ref_command(&a), Err(e) => e.to_string() }}</code></p>
            <div class="form-actions">
                <button type="submit" class="primary" prop:disabled=move || busy.get() || args.with(Result::is_err) aria-busy=move || busy.get().to_string()>{move || busy.get().then(crate::icons::spinner)}"Write"</button>
                <button type="button" on:click=move |_| { close.try_run(()); }>"Cancel"</button>
            </div>
        </form>
    }
    .into_any()
}

/// A prose part of a Markdown document, edited in place with `edit_doc`: the part's text
/// as read is `replace` (its `line` chooses among repeats), and its hash as read is
/// `expected`, so a change made to that text meanwhile is refused as a conflict instead
/// of overwritten. `draft` holds what is typed, so that it outlives a redraw.
///
/// As rich text (the item editor's, with its **Rich text | Markdown** choice) or as
/// written. `doc` gives prose without CR and `edit_doc` writes the file's line ends, so a
/// CRLF document needs no Markdown-only rule; blocks left alone keep their bytes (ADR
/// 0021). References inserted get their text after the save, as in items.
pub fn prose_editor(
    file: String,
    line: u64,
    hash: Option<String>,
    text: String,
    draft: RwSignal<String>,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> AnyView {
    let st = store();
    let busy = RwSignal::new(false);
    // Escape with changes asks once more before dropping them.
    let armed = RwSignal::new(false);
    let rows = text.lines().count().clamp(2, 30) + 1;
    let file = StoredValue::new(file);
    let rich = RwSignal::new(crate::state::saved("tyr-editor").as_deref() != Some("plain"));
    // The text and hash the edit is based on; "Keep mine" moves them to theirs.
    let base = RwSignal::new((text, hash, line));
    // After a refused save: the text as it is now (`None` when that part is gone).
    let theirs = RwSignal::new(None::<Option<(String, Option<String>, u64)>>);
    let save = move || {
        if busy.get_untracked() {
            return;
        }
        let now = draft.get_untracked();
        let (text, hash, line) = base.get_untracked();
        if now == text {
            close();
            return;
        }
        // Decided now: the editor may be gone when the answer comes.
        let fix = crate::edit::adds_refs(&text, &now);
        busy.set(true);
        write(
            "edit_doc",
            json!({"file": file.get_value(), "replace": text, "with": now,
                   "line": line, "expected": hash}),
            "Saved",
            move |r| {
                busy.try_set(false);
                match r {
                    Ok(_) => {
                        if fix && let Some(f) = file.try_get_value() {
                            write(
                                "assign_ids",
                                json!({"paths": [f]}),
                                "References written",
                                |_| {},
                            );
                        }
                        close()
                    }
                    Err(e) if e.kind == "conflict" || e.kind == "not_found" => {
                        let p = st.project();
                        spawn_local(async move {
                            let v = api::read(&p, "doc", json!({"file": file.get_value()})).await;
                            theirs.try_set(Some(v.ok().and_then(|v| nearest_prose(&v, line))));
                        });
                    }
                    Err(_) => {}
                }
            },
        );
    };
    let wrap = NodeRef::<leptos::html::Div>::new();
    // The editor shown takes the keys: at first, and after a switch.
    Effect::new(move |_| {
        let _ = rich.get();
        if wrap.get().is_some() {
            set_timeout(
                move || {
                    if let Some(e) = wrap
                        .try_get_untracked()
                        .flatten()
                        .and_then(|w| w.query_selector(".rich, textarea").ok().flatten())
                        .and_then(|e| {
                            wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(e).ok()
                        })
                    {
                        let _ = e.focus();
                    }
                },
                std::time::Duration::from_millis(0),
            );
        }
    });
    let changed = Callback::new(move |md: String| {
        armed.set(false);
        draft.set(md);
    });
    let saving = Callback::new(move |()| save());
    // References work as in items; lists and tables of items come from the bar's builder.
    let builder: crate::wysiwyg::Builder = StoredValue::new_local(Box::new(move |_| {
        st.toast(
            "A list or table of items is written by the bar's Insert reference…",
            false,
        )
    }) as Box<dyn Fn(Kind)>);
    view! {
        <div class="edit-form prose-edit" node_ref=wrap
            on:keydown=move |ev| {
                // Popups of the rich editor stop their Escape: this one is the editor's.
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    if armed.get_untracked() || draft.get_untracked() == base.with_untracked(|b| b.0.clone()) { close(); } else { armed.set(true); }
                }
            }>
            {move || theirs.get().map(|t| match t {
                Some((text, hash, at)) => {
                    let text2 = text.clone();
                    view! {
                        <div class="banner" role="alert">
                            <strong>"This text was changed meanwhile."</strong>
                            " Theirs is below; yours stays in the editor."
                            <pre class="theirs">{text.clone()}</pre>
                            <div class="form-actions">
                                <button class="primary" on:click=move |_| { base.set((text2.clone(), hash.clone(), at)); theirs.set(None); save(); }>"Keep mine"</button>
                                <button on:click=move |_| close()>"Use theirs"</button>
                            </div>
                        </div>
                    }.into_any()
                }
                None => view! {
                    <div class="banner err" role="alert">
                        <strong>"This text is gone: it was changed or removed meanwhile."</strong>
                        " Copy yours from the editor before you close it."
                    </div>
                }.into_any(),
            })}
            <div class="seg mode" role="group" aria-label="Editor">
                <button type="button" aria-pressed=move || rich.get().to_string() class:active=move || rich.get()
                    on:click=move |_| { rich.set(true); crate::state::save("tyr-editor", "rich"); }
                    title="Edit as rendered text; blocks it cannot keep are edited as Markdown">"Rich text"</button>
                <button type="button" aria-pressed=move || (!rich.get()).to_string() class:active=move || !rich.get()
                    on:click=move |_| { rich.set(false); crate::state::save("tyr-editor", "plain"); }
                    title="Edit the Markdown as written in the file">"Markdown"</button>
            </div>
            {move || if rich.get() {
                crate::wysiwyg::rich_editor(draft, "Text between items".into(), changed, saving, Some(builder), true)
            } else {
                view! {
                    <textarea rows=rows aria-label="Text between items" prop:value=move || draft.get()
                        on:input=move |ev| { armed.set(false); draft.set(event_target_value(&ev)); }
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) { ev.prevent_default(); save(); }
                        }></textarea>
                }.into_any()
            }}
            {move || armed.get().then(|| view! { <p class="notice" role="status">"Press Escape again to drop your changes."</p> })}
            <div class="form-actions">
                <button class="primary" prop:disabled=move || busy.get() aria-busy=move || busy.get().to_string() on:click=move |_| save()>{move || busy.get().then(crate::icons::spinner)}"Save (Ctrl+Enter)"</button>
                <button on:click=move |_| close()>"Cancel"</button>
                <span class="muted small">"tyr doc FILE --replace: changes this text where it stands"</span>
            </div>
        </div>
    }
    .into_any()
}

/// The prose part of a `doc` answer nearest to `line`: its text, hash and line.
pub fn nearest_prose(v: &Value, line: u64) -> Option<(String, Option<String>, u64)> {
    v["parts"]
        .as_array()?
        .iter()
        .filter(|p| !p["listed"].as_bool().unwrap_or(false))
        .filter_map(|p| {
            Some((
                p["text"].as_str()?.to_string(),
                p["hash"].as_str().map(str::to_string),
                p["line"].as_u64()?,
            ))
        })
        .min_by_key(|(_, _, at)| at.abs_diff(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="663af2c6-72dd-45d2-9118-77d06e4bfa0f" type="unittest">
    /// In a document, a list or table placed at the end of a heading's section is written
    /// with `after`, and the command shows `--after`; a reference takes no place.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn builder_places_after_a_heading() {
        let mut sp = Spec {
            query: "asil == \"D\"".into(),
            columns: "key, title".into(),
            after: "Safety levels".into(),
            ..Spec::default()
        };
        let a = ref_args(Kind::Table, "doc.md", None, &sp).unwrap();
        assert_eq!(a["after"], "Safety levels");
        assert_eq!(
            ref_command(&a),
            "tyr ref doc.md --columns key,title -q 'asil == \"D\"' --after 'Safety levels'"
        );
        sp.to = vec!["SW-1".into()];
        let r = ref_args(Kind::Reference, "doc.md", None, &sp).unwrap();
        assert!(r.get("after").is_none());
    }

    /// <tyr-item id="cdead0c9-630b-49e2-ac97-9637b351c46d" type="unittest">
    /// The builder's choices become the `ref` arguments and the `tyr ref` command they
    /// stand for; what is missing is said instead; the query's preview says what a limit
    /// keeps, and its example names the model's first item type; a refused prose edit offers
    /// the prose nearest to where it was.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn builders_write_one_ref_call() {
        let sp = |to: &[&str], q: &str| Spec {
            to: to.iter().map(|s| s.to_string()).collect(),
            query: q.into(),
            columns: "key, title status".into(),
            ..Spec::default()
        };
        // A reference: one item, and the mention when given.
        assert_eq!(
            ref_args(Kind::Reference, "SW-1", Some("h"), &sp(&[], "")),
            Err("Choose the item to refer to")
        );
        let mut r = sp(&["SW-2"], "");
        r.mention = " SW 2 ".into();
        let a = ref_args(Kind::Reference, "SW-1", Some("h"), &r).unwrap();
        assert_eq!(
            a,
            json!({"from": "SW-1", "to": ["SW-2"], "mention": "SW 2", "expected": "h"})
        );
        assert_eq!(ref_command(&a), "tyr ref SW-1 SW-2 --mention 'SW 2'");
        // A list kept by a query, ordered by key, with a limit.
        let mut l = sp(&[], "type == \"sw_req\"");
        l.by_key = true;
        l.limit = "5".into();
        let a = ref_args(Kind::List, "doc.md", None, &l).unwrap();
        assert_eq!(
            ref_command(&a),
            "tyr ref doc.md --list -q 'type == \"sw_req\"' --sort key --limit 5"
        );
        l.limit = "five".into();
        assert!(ref_args(Kind::List, "doc.md", None, &l).is_err());
        // The query's example names the model's first item type.
        let m = json!({"items": [{"name": "stk-req"}, {"name": "sw-req"}]});
        assert_eq!(
            query_example(&m),
            "CEL, as tyr list -q: type == \"stk-req\""
        );
        assert_eq!(
            ref_args(Kind::List, "doc.md", None, &sp(&[], " ")),
            Err("Choose items, or give a query")
        );
        // A table with its columns; the query's options stay out without a query.
        let mut t = sp(&["A", "B"], "");
        t.by_key = true;
        t.key_title = true;
        let a = ref_args(Kind::Table, "SW-1", None, &t).unwrap();
        assert_eq!(a["columns"], json!(["key", "title", "status"]));
        assert_eq!(a.get("sort"), None);
        assert_eq!(
            ref_command(&a),
            "tyr ref SW-1 A B --columns key,title,status --show key-title"
        );
        // The query's preview says what a limit keeps.
        let keys: Vec<String> = (1..=10).map(|n| format!("SW-{n}")).collect();
        assert_eq!(
            found(&keys, Some(3)),
            "Finds 10 items: SW-1, SW-2, SW-3, SW-4, SW-5, SW-6, SW-7, SW-8, …; the limit keeps 3"
        );
        assert_eq!(found(&keys[..1], Some(3)), "Finds 1 item: SW-1");
        assert_eq!(found(&[], None), "Finds 0 items");
        // After a refused prose edit: the prose nearest to where it was.
        let doc = json!({"parts": [
            {"line": 1, "text": "# T", "hash": "a"},
            {"line": 4, "item": {"item": "SW-1"}},
            {"line": 9, "text": "## R", "hash": "b"},
            {"line": 11, "text": "listed", "listed": true},
        ]});
        assert_eq!(
            nearest_prose(&doc, 8),
            Some(("## R".into(), Some("b".into()), 9))
        );
        assert_eq!(nearest_prose(&json!({}), 8), None);
    }
}
