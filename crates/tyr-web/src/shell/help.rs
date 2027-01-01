//! The help: the keys of the app (`KEYS`, which the user guide is held to) and how they are
//! drawn.

use super::*;

/// The app's keys, as the help lists them.
pub const KEYS: &[(&str, &str)] = &[
    ("Ctrl+K, /", "go to an item, a document or a command"),
    (
        "Ctrl+F",
        "find in the item or document shown: Enter next, Shift+Enter previous, Esc closes",
    ),
    (
        "1 – 8",
        "Browse, Document, Search (in its box when nothing is searched), Check, Review, Impact, Log, Model",
    ),
    (
        "↑ ↓, j k",
        "the previous or next item in the tree; the list's row in Search, Log, Impact, Review and Check's Results",
    ),
    (
        "f",
        "filter the tree (text, or a query as in tyr list); in Search, the search box; in Review, show only some links (F all)",
    ),
    (
        "Search: ↑ ↓, Space or m, Ctrl+A or *, Esc, b",
        "the next row alone (Shift: more rows), add or take away a row, every match, let every chosen row go, build a query",
    ),
    ("s", "a diff inline or side by side (Log, Impact, Review)"),
    (
        "v",
        "a diff's text as rich text or as Markdown (Log, Impact, Review); the model's summary or its source (Model)",
    ),
    (
        "t, i, o",
        "open or close the tree, the item pane, the outline (Document)",
    ),
    (
        "L",
        "show the selected item again (Document): scrolled back into view, a third down, when you read elsewhere",
    ),
    (
        "V",
        "choose a block of a document's text to make items of (Document; or its handle in the margin, or select text): ↑ ↓ or j k the next block alone, Shift+↑ ↓ more, c or Enter make items (on a heading alone: a new item under it, as its New item button), m moves a heading's chapter (as its ⋯ menu), Esc let go",
    ),
    ("y, Y", "copy the item's key, its id"),
    (
        "p",
        "pin the focused item (in Document without one, the document), or unpin it: your pinned items, above the tree",
    ),
    ("'", "go to a pinned item"),
    (
        ".",
        "trace from the focused item: Current, above the tree, shows its trace (it follows the focus, but not a row chosen in it)",
    ),
    (
        "Tree: ↑ ↓ or j k, Home, End, PgUp PgDn, ← →, Enter, Space",
        "on the tree: the next or previous row (an item focused), the first or last, a page on, fold or unfold (or the row below, the row above), choose the row, fold or unfold",
    ),
    (
        "Current: ↑ ↓ or j k, Home, End, ← →, Enter, .",
        "on the trace: the next or previous row, the first or last, fold or unfold (or the row above), focus its item, trace from it",
    ),
    (
        "Pinned: ↑ ↓ or j k, Home, End, Enter, Delete or p, J K",
        "on a pinned row: the next or previous row, the first or last, go to it, unpin it, move it down or up",
    ),
    (
        "A, a",
        "activity: the last 100 changes by you, agents and on disk since the page opened, with how long ago (as in the terminal UI); those by an agent or on disk in bold until opened or marked seen; Clear empties it",
    ),
    (
        "e",
        "edit the focused item's text (in place in Browse, Document and Search, else in Browse); Ctrl+Enter saves, Escape leaves it; not within a typed word",
    ),
    (
        "R",
        "mark the link reviewed (Review), a group of links after a question; not within a typed word",
    ),
    (
        "U",
        "take the last review made in this window back (Review), a group's whole; again: the one before it; not within a typed word",
    ),
    (
        "→ ←, Enter",
        "in Review, show or hide the links of the group",
    ),
    (
        "x",
        "what to do when the link does not hold (Review): T e change its item's title or text, C change the linked item, i point the link at another item, x remove the link, g leave it and go on, Esc close; of a group: o judge its links one by one, g leave them and go on",
    ),
    ("r", "read the project again"),
    ("Alt+← →", "back and forward (the browser's)"),
    ("Esc", "close"),
    ("?", "this help"),
];

/// A part of a help row's keys: what is pressed for one alternative (a key, a combination
/// or a pair such as `↑ ↓`), or the words between two of them.
#[derive(Debug, PartialEq)]
pub(super) enum KeyPart<'a> {
    Key(&'a str),
    Sep(&'a str),
}

/// A help row's keys as its context (`Tree` of `Tree: ↑ ↓ …`) and its parts, split at `, `
/// and ` or `: each part is drawn as a key of its own, the separators as text between them.
pub(super) fn key_parts(keys: &str) -> (Option<&str>, Vec<KeyPart<'_>>) {
    let (ctx, mut rest) = match keys.split_once(": ") {
        Some((word, rest)) if !word.is_empty() && word.chars().all(char::is_alphabetic) => {
            (Some(word), rest)
        }
        _ => (None, keys),
    };
    let mut parts = Vec::new();
    loop {
        let next = [", ", " or "]
            .iter()
            .filter_map(|sep| rest.find(sep).map(|at| (at, sep.len())))
            .min();
        let Some((at, len)) = next else { break };
        parts.push(KeyPart::Key(&rest[..at]));
        parts.push(KeyPart::Sep(&rest[at..at + len]));
        rest = &rest[at + len..];
    }
    parts.push(KeyPart::Key(rest));
    (ctx, parts)
}

/// A help row's keys: the context as a label, a `kbd` for each alternative.
fn key_cell(keys: &'static str) -> AnyView {
    let (ctx, parts) = key_parts(keys);
    view! {
        <dt>
            {ctx.map(|c| view! { <span class="key-ctx">{c}":"</span> })}
            {parts
                .into_iter()
                .map(|p| match p {
                    KeyPart::Key(k) => view! { <kbd>{k}</kbd> }.into_any(),
                    KeyPart::Sep(s) => view! { <span class="key-sep">{s}</span> }.into_any(),
                })
                .collect_view()}
        </dt>
    }
    .into_any()
}

#[component]
pub(super) fn Help() -> impl IntoView {
    let s = store();
    // The dialog takes the focus, so that the keys and screen readers are in it.
    let help_box: NodeRef<leptos::html::Div> = NodeRef::new();
    crate::effects::effect(move || {
        if let Some(d) = help_box.get() {
            crate::keyboard::give(&d);
        }
    });
    view! {
        <Show when=move || s.help.get()>
            <div class="overlay" on:click=move |_| s.help.set(false)>
                <div class="dialog" role="dialog" aria-modal="true" aria-label="Keys" tabindex="-1" node_ref=help_box on:click=|ev| ev.stop_propagation()>
                    <h2>"Keys"</h2>
                    <dl class="keys">{KEYS.iter().chain(crate::wysiwyg::EDITOR_KEYS).map(|(k, d)| view! { {key_cell(k)}<dd>{*d}</dd> }).collect_view()}</dl>
                    <h3>"Marks"</h3>
                    <ul class="legend">
                        <li><span class="mark err">{icon(Icon::Error)}</span>"an error, or a missing link the model requires"</li>
                        <li><span class="mark warn">{icon(Icon::Warning)}</span>"a warning, or a missing link the model only wants"</li>
                        <li><span class="mark fresh">{icon(Icon::Changed)}</span>"changed by an agent or on disk since you looked"</li>
                        <li><span class="mark fresh">{icon(Icon::Changed)}</span><b>"Bold"</b>" in Activity: a change by an agent or on disk not opened yet"</li>
                    </ul>
                    <p class="muted">"Every view has its own address: copy it to share or bookmark it."</p>
                </div>
            </div>
        </Show>
    }
}
