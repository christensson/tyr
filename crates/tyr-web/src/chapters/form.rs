//! The form of **Move…**, **New chapter…**, **Rename…** and **Write text…**: what it shows, follows and asks, and the write.

use super::*;

/// The links a move takes from its headings, in words, `done` or before it; many of them
/// folded. After it each is a way to where it stands (`data-link`).
pub(super) fn link_list(links: &[String], done: bool) -> String {
    if links.is_empty() {
        return String::new();
    }
    let n = crate::shell::counted(links.len(), "link", "links");
    let title = match (done, links.len()) {
        (false, 1) => format!("{n} would no longer lead to its heading; it is not changed:"),
        (false, _) => format!("{n} would no longer lead to their headings; they are not changed:"),
        (true, _) => format!("{n} to change:"),
    };
    let open = if links.len() <= 5 { " open" } else { "" };
    let mut h = format!("<details class=\"lost-links\"{open}><summary>{title}</summary><ul>");
    for (k, words) in links.iter().enumerate() {
        let words = escape(words);
        h.push_str(&match done {
            true => format!(
                "<li><button type=\"button\" class=\"link\" data-link=\"{k}\" title=\"Show it in its document\">{words}</button></li>"
            ),
            false => format!("<li>{words}</li>"),
        });
    }
    h + "</ul></details>"
}

/// What the form keeps, and what it reads again while it is shown.
pub(super) fn follow_project() {
    let s = store();
    let state = st();
    // Kept with each choice, while the form is shown.
    let had = StoredValue::new(false);
    {
        let state = state.clone();
        crate::effects::effect(move || {
            let Some(m) = state.asking.get().filter(|m| m.touched && !m.reading) else {
                return;
            };
            let of = Of::Chapter(state.draft.get_untracked());
            if !GIVEN.replace(false) && drafts::load(&m.project, &of).is_none() {
                return;
            }
            if let Ok(text) = serde_json::to_string(&m.to_keep()) {
                drafts::keep(&m.project, &of, "", &text);
                had.set_value(true);
            }
        });
    }
    {
        let state = state.clone();
        crate::effects::effect(move || {
            drafts::follow();
            let state = state.clone();
            // Once this window's own Move or Cancel has let the form go.
            request_animation_frame(move || {
                let of = Of::Chapter(state.draft.get_untracked());
                let left = state.asking.with_untracked(|m| {
                    (m.as_ref())
                        .is_some_and(|m| m.touched && drafts::load(&m.project, &of).is_none())
                });
                if left && !state.busy.get_untracked() && had.try_get_value() == Some(true) {
                    had.set_value(false);
                    (state.said).set("This was finished or dropped in another window".into());
                }
            });
        });
    }
    // Both files again when the project changes, and once the server is back.
    // At once too: they may have changed while the form was not shown.
    crate::effects::effect(move || {
        let _ = (s.rev.get(), s.live.get());
        let Some(was) = state.asking.get_untracked() else {
            return;
        };
        let asking = state.asking.clone();
        leptos::task::spawn_local(async move {
            let Ok(from) = new_item::places(&was.from.file).await else {
                return;
            };
            let to = match was.to.file == was.from.file {
                true => None,
                false => new_item::places(&was.to.file).await.ok(),
            };
            let same = |m: &Asking| {
                (&m.from.file, &m.to.file) == (&was.from.file, &was.to.file) && !m.reading
            };
            let now = asking.get_untracked().filter(same);
            if let Some(m) = now {
                let next = m.follow(from.outline, to);
                if next != m {
                    asking.set(Some(next));
                }
            }
        });
    });
}

/// Ask what a move or a new name does, whenever what is chosen or the project changes.
pub(super) fn look_ahead() {
    let s = store();
    let asked = StoredValue::new(None::<(Value, u64, bool)>);
    crate::effects::effect(move || {
        let (rev, live) = (s.rev.get(), s.live.get());
        let state = st();
        let a = (state.asking).with(|m| {
            m.as_ref()
                .filter(|m| m.looks() && !m.here())
                .and_then(args_of)
        });
        let Some(a) = a else {
            asked.set_value(None);
            return state.looked.set(None);
        };
        let now = Some((a.clone(), rev, live));
        if asked.with_value(|was| *was == now) {
            return;
        }
        asked.set_value(now.clone());
        let project = s.project();
        leptos::task::spawn_local(async move {
            let sent = serde_json::to_value(&a).unwrap_or_default();
            let r = crate::api::read(&project, "chapter", sent).await;
            // Something else chosen meanwhile, or changed.
            if asked.try_get_value() != Some(now) {
                return;
            }
            let result = r.map(|v| look_of(&v)).map_err(|e| e.message);
            // Enter pressed before the answer: done, unless links lose the heading, which are
            // shown first.
            let go_on = SENT.replace(false)
                && (result.as_ref()).is_ok_and(|l| l.links.is_empty() && !l.unchanged);
            // A new name's is of the whole file, and says nothing of the chapter.
            let moves =
                (state.asking).with_untracked(|m| m.as_ref().is_some_and(|m| m.kind == Kind::Move));
            if let Ok(l) = &result
                && moves
            {
                let was =
                    (state.asking).with_untracked(|m| m.as_ref().and_then(|m| m.seen.clone()));
                if was.is_some() && was != l.expected {
                    let what = "The chapter changed meanwhile: below is what this does now";
                    state.said.set(what.into());
                }
                if was != l.expected {
                    state.asking.update(|m| {
                        if let Some(m) = m {
                            m.seen = l.expected.clone();
                        }
                    });
                }
            }
            state.looked.set(Some(Looked {
                args: a,
                rev,
                result,
            }));
            if go_on {
                go(true);
            }
        });
    });
}

/// The answer `v` of `ops/chapter`, a `ChapterSays`: read by name, which costs 5 kB less wasm.
pub(super) fn look_of(v: &Value) -> Look {
    let says = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let all = |v: &Value| v.as_array().into_iter().flatten().map(says).collect();
    Look {
        expected: v["expected"].as_str().map(str::to_string),
        says: all(&v["says"]),
        links: all(&v["links"]),
        unchanged: v["unchanged"] == true,
    }
}

/// What the form shows, a part each, from what is chosen and known.
#[derive(Default)]
pub(super) struct Shown {
    /// The parts of [`FORM`] by name: what a part says that is only drawn again when it
    /// changes, and its HTML. Not the choice of a list: drawn again as one is chosen, it would
    /// lose the keyboard.
    pub(super) parts: Vec<(&'static str, String, String)>,
    /// The row chosen in each list.
    pub(super) chosen: Vec<(&'static str, Option<usize>)>,
    /// Move can be pressed: what is shown is what is chosen, in the project as it is.
    pub(super) ready: bool,
}

/// Its first half: HTML with a slot for each part, so that the browser app needs no
/// code of its own for each.
pub(super) const FORM: &str = "<h4 data-part=\"head\"></h4><div class=\"asked\" data-part=\"chapter\"></div><div class=\"asked\" data-part=\"file\"></div><div class=\"asked\" data-part=\"path\"></div><div class=\"asked\" data-part=\"place\"></div><div class=\"asked\" data-part=\"heading\"></div><p class=\"muted\" data-part=\"left\"></p>";

/// What stands below the editor of a text.
const REST: &str = "<div class=\"does\" role=\"status\" data-part=\"does\"></div><pre class=\"cmd\" data-part=\"cmd\"></pre><p class=\"error-text\" role=\"alert\" data-part=\"said\"></p><div class=\"form-actions\"><button type=\"button\" class=\"primary\" aria-keyshortcuts=\"Control+Enter\" title=\"Ctrl+Enter\" data-part=\"go\"></button><button type=\"button\" data-cancel>Cancel</button><span class=\"muted\" role=\"status\" data-part=\"status\"></span></div>";

/// What the form shows of `m`: `files` those it may go to, `there` whether the new path named
/// is a file that is there, `args` those of what is chosen.
pub(super) fn shown(
    m: &Asking,
    files: &[String],
    there: bool,
    args: Option<&Value>,
    looked: Option<&Looked>,
    said: &str,
    rev: u64,
) -> Shown {
    let mut out = Shown::default();
    let mut list = |attr: &'static str, label: &str, words: Vec<String>, now: Option<usize>| {
        let html = match words.is_empty() {
            true => String::new(),
            false => select(&format!("data-{attr}"), label, &words, now),
        };
        out.parts.push((attr, words.join("\n"), html));
        out.chosen.push((attr, now));
    };
    let heads = if m.pick {
        chapters_of(&m.from, m.kind == Kind::Rename)
    } else {
        Vec::new()
    };
    let now = heads.iter().position(|(l, _)| *l == m.line);
    list(
        "chapter",
        "Chapter",
        heads.into_iter().map(|(_, w)| w).collect(),
        now,
    );
    let now = match m.making {
        Some(_) => Some(files.len()),
        None => files.iter().position(|f| *f == m.to.file),
    };
    let mut words = files.to_vec();
    words.push(NEW_FILE.into());
    if m.kind != Kind::Move {
        words.clear();
    }
    list("file", "File", words, now);
    let offered = m.places();
    let top = offered.places.iter().map(|p| p.level).min().unwrap_or(1);
    let mut words: Vec<String> = (offered.places.iter())
        .map(|p| {
            let here = if p.here { " (here now)" } else { "" };
            stepped(p.level, top, &format!("{}{here}", p.text))
        })
        .collect();
    let mut now = offered.places.iter().position(|p| Some(p.at) == m.at);
    let spots = m.spots();
    if !spots.is_empty() {
        now = spots.iter().position(|(at, _)| Some(at) == m.spot.as_ref());
        words = spots.into_iter().map(|(_, words)| words).collect();
    }
    list("place", "Place", words, now);
    let looked = looked.filter(|_| args.is_some() && !m.here());
    let look = looked.and_then(|l| l.result.as_ref().ok());
    out.ready = args.is_some() && !m.looks()
        || looked.is_some_and(|l| Some(&l.args) == args && l.rev == rev)
            && look.is_some_and(|l| !l.unchanged);
    let status = match &m.making {
        _ if m.reading => "Reading the file…",
        _ if m.gone => "It is no longer in its document",
        _ if m.here() && m.kind == Kind::Rename => "It has that name already",
        _ if m.here() => "It is there already",
        Some(_) if args.is_none() => "Name a Markdown file the model lets its items be in",
        Some(_) if there => "This file is there: it goes to its end",
        Some(_) => "",
        None if m.text.trim().is_empty() && m.kind == Kind::Text => "Nothing is typed yet",
        None if m.text.trim().is_empty() && m.kind != Kind::Move => "Type its heading, without #",
        None if m.kind == Kind::Text => match m.spot {
            Some(_) => "",
            None => "Choose the place first",
        },
        None if m.kind == Kind::Rename => "",
        None if offered.places.is_empty() => "No place in this file works for it",
        None if m.at.is_none() => "Choose the place first",
        None => "",
    };
    let refused = |e: &str| format!("<p class=\"error-text\">{}</p>", code_spans(e));
    let does = match looked.map(|l| &l.result) {
        None => (m.heading().and_then(Result::err)).map_or_else(String::new, |e| refused(&e)),
        Some(Err(e)) => refused(e),
        Some(Ok(l)) => {
            let says: String = (l.says.iter())
                .map(|t| format!("<li>{}</li>", escape(t)))
                .collect();
            let says = match says.is_empty() {
                true => says,
                false => format!("<ul>{says}</ul>"),
            };
            says + &link_list(&l.links, false)
        }
    };
    let cmd = args.filter(|_| !m.here()).map(|a| {
        let mut a = a.clone();
        if m.kind == Kind::Text {
            a["add"] = json!("TEXT");
        }
        command(&a)
    });
    let cmd = cmd.unwrap_or_default();
    let mut text = |part, html: String| out.parts.push((part, html.clone(), html));
    text("head", escape(&m.title()));
    text(
        "left",
        escape(&offered.left_out_words().unwrap_or_default()),
    );
    text("does", does);
    text("cmd", escape(&cmd));
    text("said", code_spans(said));
    text("status", status.into());
    // Their values are the user's: set once.
    let heading = match m.kind {
        Kind::Move | Kind::Text => String::new(),
        _ => heading_html(&m.text),
    };
    out.parts
        .push(("heading", heading.is_empty().to_string(), heading));
    let path = m.making.as_ref().map(|p| crate::moving::path_html(p));
    out.parts
        .push(("path", path.is_some().to_string(), path.unwrap_or_default()));
    out
}

/// Something is chosen in the form.
pub(super) fn give(f: impl FnOnce(&mut Asking)) {
    let state = st();
    // Sent: what is given now would be lost with the form.
    if state.busy.get_untracked() {
        return;
    }
    SENT.set(false);
    state.said.set(String::new());
    GIVEN.set(true);
    let Some(mut m) = state.asking.get_untracked() else {
        return;
    };
    m.touched = true;
    f(&mut m);
    state.asking.set(Some(m));
}

/// The file `value` is chosen: its places are read.
pub(super) fn choose_file(value: String) {
    let mine = turn();
    // Back to the file before, whose places are known, else to its own.
    let before = st().asking.get_untracked().map(|m| match m.reading {
        true => Asking::open(&m.project, m.kind, m.from, m.line, m.pick),
        false => m,
    });
    give(|m| {
        m.go_into(Places {
            file: value.clone(),
            ..Places::default()
        });
        m.reading = true;
    });
    leptos::task::spawn_local(async move {
        let read = new_item::places(&value).await;
        if TURN.get() != mine {
            return;
        }
        let state = st();
        match read {
            Ok(to) => state.asking.update(|m| {
                if let Some(m) = m {
                    m.go_into(to);
                    m.at = m.start();
                }
            }),
            Err(e) => {
                state.asking.set(before);
                state.said.set(e.message);
            }
        }
    });
}

/// The box for a heading, `text` typed so far.
fn heading_html(text: &str) -> String {
    format!(
        "<label class=\"row\"><span class=\"label\">Heading</span><input type=\"text\" data-heading value=\"{}\"></label>",
        escape(text)
    )
}

/// Do what the form shows.
pub(super) fn go(ready: bool) {
    let (s, state) = (store(), st());
    if state.busy.get_untracked() {
        return;
    }
    if !ready {
        // A new name typed and Enter pressed at once: it is being looked at still.
        let m = state
            .asking
            .get_untracked()
            .filter(|m| m.kind == Kind::Rename);
        let args = m.filter(|m| !m.here()).and_then(|m| args_of(&m));
        let old = |l: &Looked| Some(&l.args) != args.as_ref() || l.rev != s.rev.get_untracked();
        let waits = (state.looked).with_untracked(|l| l.as_ref().is_none_or(old));
        return SENT.set(args.is_some() && waits);
    }
    let Some(m) = state.asking.get_untracked() else {
        return;
    };
    let args = match state.looked.get_untracked() {
        Some(Looked {
            mut args,
            result: Ok(look),
            ..
        }) => {
            args["expected"] = json!(look.expected);
            args
        }
        _ if m.looks() => return,
        _ => match args_of(&m) {
            Some(args) => args,
            None => return,
        },
    };
    // References and lists typed are tags only: their words are written after it.
    let fix = m.kind == Kind::Text && crate::edit::needs_fix("", &m.text);
    let file = m.from.file.clone();
    state.busy.set(true);
    state.said.set(String::new());
    let project = s.project();
    let of = Of::Chapter(state.draft.get_untracked());
    let mine = turn();
    crate::edit::write_in_form("edit_doc", args, m.kind.done(), move |r| {
        state.busy.set(false);
        let ours = TURN.get() == mine;
        // Left meanwhile, for another page or project: nobody is taken back.
        let here = ours && untrack(is_open);
        match r {
            Ok(v) => {
                drafts::discard(&project, &of);
                if fix {
                    let paths = json!({"paths": [file]});
                    crate::edit::write("assign_ids", paths, crate::edit::FILLED, |_| {});
                }
                if ours {
                    leave(true);
                }
                if here {
                    land(&project, &v, &m);
                }
                state.moved.set(moved_of(&project, &v, &m));
            }
            Err(e) => {
                if ours {
                    state.said.set(e.message.clone());
                    show(1);
                }
                if !here {
                    s.toast(e.message, true);
                }
            }
        }
    });
}

const AGAIN: &str = "Press Escape again to drop what you typed";

/// The form, below the chapter's heading.
pub fn form() -> AnyView {
    let s = store();
    follow_project();
    look_ahead();
    let all = crate::moving::all_files();
    let node: NodeRef<leptos::html::Div> = NodeRef::new();
    // The files offered, and what is drawn of each part.
    let files = StoredValue::new(Vec::<String>::new());
    let drawn = StoredValue::new(Vec::<(&'static str, String)>::new());
    let whose = StoredValue::new(String::new());
    let ready = StoredValue::new(false);
    crate::effects::effect(move || {
        let state = st();
        let (Some(node), Some(m)) = (node.get(), state.asking.get()) else {
            return;
        };
        let root: &web_sys::Element = &node;
        // Of another draft, such as another heading's new name, they are other boxes.
        let name = state.draft.get_untracked();
        if whose.with_value(|w| *w != name) {
            whose.set_value(name);
            drawn.set_value(Vec::new());
        }
        let part = |name: &str, sel: &str| {
            let sel = format!("[data-part={name}]{sel}");
            root.query_selector(&sel).ok().flatten()
        };
        let mut list = all.with(|a| fitting(&m, a.iter().map(String::as_str)));
        if !list.contains(&m.from.file) {
            list.push(m.from.file.clone());
            crate::sort::plain(&mut list);
        }
        let new = m.making.as_deref().map(str::trim);
        let there = new.is_some_and(|p| all.with(|a| a.iter().any(|f| f == p)));
        let args = args_of(&m);
        let looked = state.looked.get();
        let said = state.said.get();
        let now = shown(
            &m,
            &list,
            there,
            args.as_ref(),
            looked.as_ref(),
            &said,
            s.rev.get(),
        );
        files.set_value(list);
        let _ = root.set_attribute("aria-label", &m.title());
        let _ = root.set_attribute("data-kind", m.kind.word());
        for (name, key, html) in now.parts {
            let had = |d: &Vec<(&str, String)>| d.iter().any(|(n, k)| *n == name && *k == key);
            if drawn.with_value(had) {
                continue;
            }
            if let Some(e) = part(name, "") {
                e.set_inner_html(&html);
            }
            drawn.update_value(|d| {
                d.retain(|(n, _)| *n != name);
                d.push((name, key));
            });
        }
        for (name, at) in now.chosen {
            let e = part(name, " select");
            let e = e.and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok());
            if let (Some(e), Some(at)) = (e, at)
                && e.value() != at.to_string()
            {
                e.set_value(&at.to_string());
            }
        }
        let busy = state.busy.get();
        let _ = root.set_attribute("aria-busy", if busy { "true" } else { "false" });
        let can = now.ready && !busy;
        ready.set_value(can);
        if let Some(e) = part("go", "") {
            // Not `disabled`: a look at a change would take the keyboard from it.
            let _ = e.set_attribute("aria-disabled", if can { "false" } else { "true" });
            let _ = e.set_attribute("aria-busy", if busy { "true" } else { "false" });
            let word = m.kind.word();
            e.set_inner_html(&match busy {
                true => crate::icons::spinner_html() + word,
                false => word.into(),
            });
        }
    });
    let chosen = move |e: web_sys::HtmlSelectElement| {
        let Ok(k) = e.value().parse::<usize>() else {
            return;
        };
        let Some(m) = st().asking.get_untracked() else {
            return;
        };
        if e.has_attribute("data-file") {
            match files.with_value(|f| f.get(k).cloned()) {
                Some(f) => choose_file(f),
                None => {
                    turn();
                    give(|m| {
                        m.go_into(Places::default());
                        m.making = Some(String::new());
                    });
                    crate::keyboard::to(&[".move-chapter [data-new-file]"]);
                }
            }
        } else if e.has_attribute("data-chapter") {
            let Some((l, _)) = chapters_of(&m.from, m.kind == Kind::Rename)
                .into_iter()
                .nth(k)
            else {
                return;
            };
            // Below the heading chosen now, where it is open again.
            ASKED.set(Some(".move-chapter [data-chapter]"));
            turn();
            let next = match m.kind {
                Kind::Rename => Asking::open(&m.project, m.kind, m.from.clone(), l, true),
                _ => m.of_chapter(l, &fits),
            };
            let now = st().draft.get_untracked();
            let own = (kept().into_iter()).find(|(n, k)| *n != now && k.same(&next));
            if let Some((name, _)) = own {
                // What was chosen for that one before; this one's stays its draft.
                leave(false);
                return go_on(name, true);
            }
            match m.kind {
                // What is typed is this heading's.
                Kind::Rename => {
                    leave(false);
                    put(next, drafts::name());
                }
                _ => give(|m| *m = next),
            }
            stand();
            show(30);
        } else {
            let at = m.places().places.get(k).map(|p| p.at);
            let spot = m.spots().into_iter().nth(k).map(|(at, _)| at);
            give(|m| (m.at, m.spot) = (at, spot));
        }
    };
    // The editor of a text, between the place and the buttons.
    let text = st().asking.with_untracked(|m| {
        let m = m.as_ref().filter(|m| m.kind == Kind::Text)?;
        Some((m.text.clone(), m.from.file.clone()))
    });
    let editor = text.map(|(text, file)| {
        use crate::wysiwyg::{Headings, takes_keys, text_box};
        let (text, wrap) = (RwSignal::new(text), NodeRef::new());
        let rich = crate::state::saved("tyr-editor").as_deref() != Some("plain");
        let rich = RwSignal::new(rich);
        let typed = Callback::new(move |t: String| {
            give(|m| m.text = t.clone());
            text.set(t);
        });
        let save = Callback::new(move |()| go(ready.get_value()));
        takes_keys(rich, wrap);
        view! {
            <div class="prose-edit" data-part="text" node_ref=wrap>
                {text_box(rich, text, "Text".into(), typed, save, Some(file), Headings::Levels, (Signal::stored(false), 5))}
            </div>
        }
    });
    view! {
        <div class="edit-form move-chapter" role="group" node_ref=node data-form=move || Of::Chapter(st().draft.get()).key()
            // Before the editor's own: what is typed while it is written would be lost.
            on:beforeinput:capture=move |ev| if st().busy.get_untracked() { ev.prevent_default(); ev.stop_propagation(); }
            on:keydown:capture=move |ev| {
                if st().busy.get_untracked() && ev.key() != "Escape" && ev.key() != "Tab" {
                    ev.prevent_default();
                    ev.stop_propagation();
                }
            }
            on:change=move |ev| {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok());
                if let Some(e) = e.filter(|e| matches!(e.closest(".asks"), Ok(Some(_)))) {
                    chosen(e);
                }
            }
            on:input=move |ev| {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok());
                // Not those of the text's editor and its lists.
                let own = |e: &web_sys::HtmlInputElement| matches!(e.closest(".asks"), Ok(Some(_)));
                if let Some(e) = e.filter(own) {
                    turn();
                    give(|m| match m.kind {
                        Kind::Move => m.making = Some(e.value()),
                        _ => m.text = e.value(),
                    });
                }
            }
            on:click=move |ev| {
                if crate::itemize::target_with(&ev, "data-cancel").is_some() {
                    close();
                } else if crate::itemize::target_with(&ev, "data-part").is_some_and(|p| p == "go") {
                    go(ready.get_value());
                }
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    let said = st().said;
                    // What is typed is dropped by a second one only.
                    let typed = (st().asking).with_untracked(|m| m.as_ref().is_some_and(Asking::typed));
                    match typed && said.with_untracked(|s| s != AGAIN) {
                        true => said.set(AGAIN.into()),
                        false => close(),
                    }
                }
                // Enter in the box of the heading, which is one line, says it is done.
                let done = || !ev.is_composing() && crate::itemize::target_with(&ev, "data-heading").is_some();
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key() || done()) {
                    ev.prevent_default();
                    go(ready.get_value());
                }
            }>
            <div class="asks" inner_html=FORM></div>
            {editor}
            <div class="asks" inner_html=REST></div>
        </div>
    }
    .into_any()
}

/// The chapters of `o` that can be moved, or with its title renamed, with their lines, stepped
/// in by their level.
pub(super) fn chapters_of(o: &Outline, title: bool) -> Vec<(usize, String)> {
    let heads = || (o.headings()).filter(|h| title || o.chapter(h.line).is_some_and(|c| !c.title));
    let top = heads().map(|h| h.level).min().unwrap_or(1);
    heads()
        .map(|h| (h.line, stepped(h.level, top, &h.label())))
        .collect()
}
