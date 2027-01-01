//! The palette: items, documents, pins and commands found by what is typed.

use super::*;

/// Fuzzy score of `needle` in `hay` (both lower case): consecutive and word-start
/// matches count more; `None` when not all characters are found in order.
pub fn fuzzy(needle: &str, hay: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let h: Vec<char> = hay.chars().collect();
    let mut score = 0;
    let mut at = 0;
    let mut prev: Option<usize> = None;
    for c in needle.chars() {
        let found = (at..h.len()).find(|&i| h[i] == c)?;
        score += 1;
        if prev == Some(found.wrapping_sub(1)) {
            score += 5;
        }
        if found == 0 || !h[found - 1].is_alphanumeric() {
            score += 3;
        }
        prev = Some(found);
        at = found + 1;
    }
    if hay.contains(needle) {
        score += 20;
    }
    Some(score - (h.len() as i32 / 20))
}

/// What is added to the score of what is typed whole: more than any [`fuzzy`] gives.
pub const WHOLE: i32 = 1_000_000;

/// How well an item called `name`, with the id `id`, matches `needle` (lower case), and
/// whether it holds the words as typed: one named by its key, its id or the start of it that
/// a short id is comes before everything else, whatever its title.
fn item_score(needle: &str, name: &str, id: &str, title: &str) -> Option<(i32, bool)> {
    let by_id = needle.len() >= 8 && id.starts_with(needle);
    if by_id || tyr_core::fuzzy::is_one_of(needle, &[name]) {
        return Some((WHOLE, true));
    }
    let hay = format!("{name} {title}").to_lowercase();
    Some((fuzzy(needle, &hay)?, typed(needle, &hay)))
}

/// Whether every word of `words` is in `hay` as typed.
fn typed(words: &str, hay: &str) -> bool {
    words.split_whitespace().all(|w| hay.contains(w))
}

#[derive(Clone, PartialEq, Debug)]
pub enum Choice {
    /// An item: its name, title and type.
    Item(String, String, String),
    /// A document: a file that holds items, or with a `<tyr-doc>`.
    File(String),
    Command(&'static str, &'static str),
    /// A pinned item or document.
    Pin(Box<crate::pins::PinRow>),
}

/// What the search offers for `needle`, best first: items by key and title, documents
/// by path (a match in the file name counts most), and commands. With nothing typed:
/// the pinned items in their order, the commands, the documents (fewer than the items),
/// then the items. With `only_pins` (`'`): the pinned items alone, those matching.
/// `unitemized`: Markdown files without items yet (`doc` with `all`), found by path too.
/// An item or pin named whole, by its key or id, comes first ([`item_score`]).
/// What only has the letters typed, scattered, is offered while nothing holds the words.
pub fn choices(
    index: &Index,
    pins: &[crate::pins::PinRow],
    commands: &[(&'static str, &'static str)],
    needle: &str,
    only_pins: bool,
    unitemized: &[String],
) -> Vec<Choice> {
    let needle = needle.trim().to_lowercase();
    let best = |out: &mut Vec<(i32, bool, Choice)>| {
        tyr_core::fuzzy::leave_scattered(out, |r| r.1);
    };
    if only_pins {
        let mut out: Vec<(i32, bool, Choice)> = (pins.iter())
            .filter_map(|p| {
                let (sc, as_typed) = item_score(&needle, &p.name, &p.id, &p.title)?;
                Some((sc, as_typed, Choice::Pin(Box::new(p.clone()))))
            })
            .collect();
        best(&mut out);
        if !needle.is_empty() {
            crate::sort::by_key(&mut out, |a| std::cmp::Reverse(a.0));
        }
        return out.into_iter().map(|(.., c)| c).collect();
    }
    let mut out: Vec<(i32, bool, Choice)> = Vec::new();
    for r in &index.rows {
        if let Some((sc, as_typed)) = item_score(&needle, &r.name(), &r.id, &r.title()) {
            out.push((
                sc + if r.obsolete { -10 } else { 0 },
                as_typed,
                Choice::Item(r.name(), r.title(), r.ty.clone()),
            ));
        }
    }
    // The text typed, read as a path is: "brake.md" and "system/brake" find a document.
    let words: String = needle
        .chars()
        .map(|c| {
            if matches!(c, '/' | '_' | '-' | '.') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut files = index.files();
    files.extend(
        unitemized
            .iter()
            .filter(|f| !files.contains(f))
            .cloned()
            .collect::<Vec<_>>(),
    );
    for f in &files {
        // `/`, `_`, `-` and `.` in a path read as spaces: "long name" finds
        // Long_Name.md, "system brake" system/brake.md.
        let lower = f.to_lowercase();
        let path: String = lower
            .chars()
            .map(|c| {
                if matches!(c, '/' | '_' | '-' | '.') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let base = &path[lower.rfind('/').map_or(0, |i| i + 1)..];
        // A file name that holds the whole text typed is what was looked for.
        let named = !words.is_empty() && base.contains(words.as_str());
        let sc = fuzzy(&words, &path)
            .max(fuzzy(&words, base).map(|b| b + 10))
            .map(|b| b + if named { 30 } else { 0 });
        if let Some(sc) = sc {
            out.push((sc, typed(&words, &path), Choice::File(f.to_string())));
        }
    }
    for &(c, label) in commands {
        let hay = label.to_lowercase();
        if let Some(sc) = fuzzy(&needle, &hay) {
            out.push((sc - 2, typed(&needle, &hay), Choice::Command(c, label)));
        }
    }
    best(&mut out);
    if needle.is_empty() {
        // The pins first, in the user's order (a stable sort keeps it).
        out.splice(
            0..0,
            (pins.iter()).map(|p| (0, true, Choice::Pin(Box::new(p.clone())))),
        );
        let rank = |c: &Choice| match c {
            Choice::Pin(..) => 0,
            Choice::Command(..) => 1,
            Choice::File(..) => 2,
            Choice::Item(..) => 3,
        };
        crate::sort::by(&mut out, |a, b| {
            rank(&a.2)
                .cmp(&rank(&b.2))
                .then_with(|| match (&a.2, &b.2) {
                    (Choice::Item(x, ..), Choice::Item(y, ..)) => natural(x, y),
                    (Choice::File(x), Choice::File(y)) => natural(x, y),
                    _ => std::cmp::Ordering::Equal,
                })
        });
    } else {
        crate::sort::by_key(&mut out, |a| std::cmp::Reverse(a.0));
    }
    out.truncate(60);
    out.into_iter().map(|(.., c)| c).collect()
}

#[component]
pub(super) fn Palette() -> impl IntoView {
    let s = store();
    let q = RwSignal::new(String::new());
    let sel = RwSignal::new(0usize);
    let input = NodeRef::<leptos::html::Input>::new();
    crate::effects::effect(move || {
        if s.palette.get() {
            q.set(String::new());
            sel.set(0);
            if let Some(i) = input.get() {
                crate::keyboard::give(&i);
            }
        }
    });
    const COMMANDS: [(&str, &str); 38] = [
        ("browse", "Browse: the item and its links (1)"),
        ("doc", "Document: the item's file as a document (2)"),
        (
            "search",
            "Search: items by words or a query, several read together (3)",
        ),
        ("check", "Check: problems and coverage (4)"),
        ("review", "Review: links to review (5)"),
        ("impact", "Impact: what changed and what it affects (6)"),
        ("log", "Log: commits and their changes (7)"),
        (
            "model",
            "Model: traceability, coverage rules, item and link types (8)",
        ),
        (
            "model-source",
            "Model: the summary or tyr-model.yaml as written (v)",
        ),
        ("theme", "Theme: light, dark or as the system"),
        ("files", "Tree by files (else by trace)"),
        ("unfold", "Unfold the whole tree"),
        ("fold", "Fold the tree around the focused item"),
        ("current", "Fold or unfold the current trace"),
        (
            "trace-here",
            "Trace from here: the focused item's trace in Current (.)",
        ),
        (
            "activity",
            "Activity: changes by you, agents and on disk (A)",
        ),
        ("find", "Find in this item or document (Ctrl+F)"),
        ("tree", "Open or close the tree (t)"),
        ("item-pane", "Open or close the item pane (i)"),
        ("outline", "Open or close the outline of the document (o)"),
        (
            "show-selected",
            "Show the selected item in the document (L)",
        ),
        ("new-item", "New item in a document…"),
        ("new-like", "New item like the focused one…"),
        ("split", "Split the focused item…"),
        ("move", "Move the focused item…"),
        ("new-chapter", "New chapter in this document…"),
        ("rename-chapter", "Rename a chapter…"),
        ("write-text", "Write text in this document…"),
        ("move-chapter", "Move a chapter…"),
        ("change-chosen", "Change the chosen items…"),
        (
            "save-report",
            "Report: save a baseline or change report as a file",
        ),
        ("reload", "Read the project again (r)"),
        ("pin", "Pin or unpin the focused item (p)"),
        ("pinned", "Pinned items (')"),
        ("pins-search", "Read the pinned items together in Search"),
        ("diff-side", "Diffs inline or side by side (s)"),
        ("diff-text", "Diffs as rich text or as Markdown (v)"),
        ("help", "Keys and help (?)"),
    ];
    // Back to every choice once closed: `'` opens it on the pins alone.
    crate::effects::effect(move || {
        if !s.palette.get() {
            s.palette_pins.set(false);
        }
    });
    let pins = crate::effects::memo(crate::pins::current);
    // The Markdown files without items yet, read when the palette opens: found by path,
    // they open in Document to make items of their text (ADR 0039).
    let unitemized: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    crate::effects::effect(move || {
        if !s.palette.get() {
            return;
        }
        let p = s.project();
        leptos::task::spawn_local(async move {
            if let Some(files) = unitemized_files(&p).await {
                unitemized.try_set(files);
            }
        });
    });
    let results = crate::effects::memo(move || {
        let needle = q.get();
        let only = s.palette_pins.get();
        let extra = unitemized.get();
        pins.with(|p| {
            s.index
                .with(|i| choices(i, p, &COMMANDS, &needle, only, &extra))
        })
    });
    let run = move |c: Choice| {
        if c == Choice::Command("pinned", "Pinned items (')") {
            q.set(String::new());
            sel.set(0);
            s.palette_pins.set(true);
            return;
        }
        s.palette.set(false);
        let goes = |c: &str| c == "pins-search" || Persp::ALL.iter().any(|p| p.slug() == c);
        if !matches!(&c, Choice::Command(c, _) if !goes(c)) {
            crate::keyboard::gone_on();
        }
        match c {
            Choice::Pin(p) => crate::pins::go(&p),
            Choice::Item(n, ..) => {
                s.focus(&n);
                scroll_to_focus();
            }
            Choice::File(f) => s.open_file(f),
            Choice::Command(c, _) => match c {
                "theme" => s.theme.update(|t| {
                    *t = match t.as_str() {
                        "auto" => "light".into(),
                        "light" => "dark".into(),
                        _ => "auto".into(),
                    }
                }),
                "files" => s.nav_files.update(|f| *f = !*f),
                "unfold" => fold_whole_tree(false),
                "fold" => fold_whole_tree(true),
                "current" => crate::current::toggle_open(),
                "trace-here" => crate::current::trace_here(),
                "activity" => s.feed.set(true),
                "reload" => s.reload(),
                "new-item" => crate::itemize::open_file(),
                "new-like" => crate::itemize::like_focused(),
                "split" => crate::splitting::open_focused(),
                "move" => crate::moving::ask_focused(),
                "move-chapter" => crate::chapters::ask(crate::chapters::Kind::Move),
                "rename-chapter" => crate::chapters::ask(crate::chapters::Kind::Rename),
                "write-text" => crate::chapters::ask(crate::chapters::Kind::Text),
                "new-chapter" => crate::chapters::ask(crate::chapters::Kind::New),
                "change-chosen" => crate::change::open_from_anywhere(),
                "pin" => crate::pins::toggle_focused(),
                "model-source" => crate::model::toggle_view(),
                "pins-search" => crate::pins::read_together(),
                "diff-side" => views::set_diff_side(!views::diff_side_now()),
                "diff-text" => views::set_diff_rich(!s.diff_rich.get_untracked()),
                "find" => {
                    if !crate::find::open() {
                        s.toast(
                            "Find works in an item (Browse) and in a document (Document)",
                            false,
                        );
                    }
                }
                "help" => s.help.set(true),
                "save-report" => crate::report::open(),
                "tree" => crate::panes::toggle(Pane::Nav),
                "item-pane" => crate::panes::toggle(Pane::Inspector),
                "outline" => crate::panes::toggle(Pane::Outline),
                "show-selected" => {
                    let here = s.route.with_untracked(|r| r.persp == Persp::Document);
                    if !(here && views::show_selected()) {
                        s.toast(
                            "Show the selected item works in Document, on an item of the document shown",
                            false,
                        );
                    }
                }
                p => {
                    if let Some(p) = Persp::ALL.into_iter().find(|x| x.slug() == p) {
                        if views::available(p, s.served().as_ref()) {
                            s.persp(p);
                        } else {
                            s.toast(views::absent_reason(p), true);
                        }
                    }
                }
            },
        }
    };
    view! {
        <Show when=move || s.palette.get()>
            <div class="overlay" on:click=move |_| s.palette.set(false)>
                <div class="palette" role="dialog" aria-modal="true" aria-label="Go to" on:click=|ev| ev.stop_propagation()>
                    <input node_ref=input type="text"
                        placeholder=move || if s.palette_pins.get() { "Go to a pinned item…" } else { "Go to an item, a document or a command…" }
                        aria-label=move || if s.palette_pins.get() { "Go to pinned" } else { "Go to" }
                        role="combobox" aria-expanded="true" aria-controls="palette-results" aria-autocomplete="list"
                        aria-activedescendant=move || (!results.with(Vec::is_empty)).then(|| format!("palette-{}", sel.get()))
                        prop:value=move || q.get()
                        on:input=move |ev| { q.set(event_target_value(&ev)); sel.set(0); }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            let n = results.with(Vec::len);
                            match ev.key().as_str() {
                                "ArrowDown" => { ev.prevent_default(); sel.update(|x| *x = (*x + 1).min(n.saturating_sub(1))); }
                                "ArrowUp" => { ev.prevent_default(); sel.update(|x| *x = x.saturating_sub(1)); }
                                "Enter" => {
                                    // Before the palette closes and gives the focus back: the
                                    // browser would press the button focused then.
                                    ev.prevent_default();
                                    if let Some(c) = results.with(|r| r.get(sel.get_untracked()).cloned()) { run(c); }
                                }
                                _ => {}
                            }
                        }/>
                    <ul class="results" id="palette-results" role="listbox" aria-label="Items, documents and commands">
                        {part(move || results.get().into_iter().enumerate().map(|(i, c)| {
                            let active = sel.get() == i;
                            let c2 = c.clone();
                            let body = match c {
                                Choice::Item(n, t, ty) => view! { <span class="key">{n}</span><span class="title">{t}</span><span class="type">{ty}</span> }.into_any(),
                                Choice::File(f) => {
                                    let (dir, base) = f.rsplit_once('/').map_or((String::new(), f.clone()), |(d, b)| (format!("{d}/"), b.to_string()));
                                    view! { <span class="cmd">{icon(Icon::File)}</span><span class="title" title=f><span class="dir">{dir}</span>{base}</span><span class="type">"doc"</span> }.into_any()
                                }
                                Choice::Pin(p) => {
                                    let (i, ty) = if matches!(p.at, crate::pins::At::Doc | crate::pins::At::OtherDoc(_)) { (Icon::File, "pinned doc") } else { (Icon::Pin, "pinned") };
                                    let title = match p.at {
                                        crate::pins::At::Gone => "— no longer in the project".to_string(),
                                        crate::pins::At::Unavailable => "— its project is not available".to_string(),
                                        _ => p.title.clone(),
                                    };
                                    view! { <span class="cmd">{icon(i)}</span><span class="key">{p.name.clone()}</span><span class="title">{title}</span><span class="type">{ty}</span> }.into_any()
                                }
                                Choice::Command(slug, l) => {
                                    let i = Persp::ALL.into_iter().find(|p| p.slug() == slug).map_or(Icon::Command, persp_icon);
                                    view! { <span class="cmd">{icon(i)}</span><span class="title">{l}</span><span class="type">"command"</span> }.into_any()
                                }
                            };
                            view! { <li role="option" id=format!("palette-{i}") class:active=active aria-selected=active.to_string() on:mousemove=move |_| sel.set(i) on:click=move |_| run(c2.clone())>{body}</li> }
                        }).collect_view())}
                        {part(move || (s.palette_pins.get() && results.with(Vec::is_empty)).then(|| view! {
                            <li class="muted" role="presentation">{if pins.with(Vec::is_empty) { "No pinned items: p pins the focused item" } else { "No pinned item matches" }}</li>
                        }))}
                    </ul>
                </div>
            </div>
        </Show>
    }
}

/// The Markdown files of the project without items yet, which the index does not hold.
pub async fn unitemized_files(project: &str) -> Option<Vec<String>> {
    let v = crate::api::read(project, "doc", serde_json::json!({"all": true}));
    let v = v.await.ok()?;
    let files = (v["documents"].as_array().into_iter().flatten())
        .filter(|d| d["items"] == 0 && d.get("refs").is_none())
        .filter_map(|d| d["file"].as_str().map(str::to_string));
    Some(files.collect())
}
