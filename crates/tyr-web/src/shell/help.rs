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
        "Browse, Document, Search, Check, Review, Impact, Log, Model",
    ),
    (
        "↑ ↓, j k",
        "the previous or next item in the tree; the list's row in Search, Log, Impact, Review",
    ),
    (
        "f",
        "filter the tree (text, or a query as in tyr list); in Search, the search box",
    ),
    (
        "Search: ↑ ↓, Space or m, Ctrl+A or *, Esc, b",
        "the next row alone (Shift: more rows), add or take away a row, every match, let every chosen row go, build a query",
    ),
    ("s", "a diff inline or side by side (Log, Impact, Review)"),
    (
        "v",
        "a diff's text as rich text or as Markdown (Log, Impact, Review)",
    ),
    (
        "t, i, o",
        "open or close the tree, the item pane, the outline (Document)",
    ),
    (
        "L",
        "show the selected item again (Document): scrolled back into view, a third down, when you read elsewhere",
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
        "edit the focused item's text (in place in Browse, Document and Search, else in Browse); Ctrl+Enter saves",
    ),
    ("R", "mark the link reviewed (Review)"),
    ("r", "read the project again"),
    ("Alt+← →", "back and forward (the browser's)"),
    ("Esc", "close"),
    ("?", "this help"),
];

#[component]
pub(super) fn Help() -> impl IntoView {
    let s = store();
    // The dialog takes the focus, so that the keys and screen readers are in it.
    let help_box: NodeRef<leptos::html::Div> = NodeRef::new();
    Effect::new(move |_| {
        if let Some(d) = help_box.get() {
            let _ = d.focus();
        }
    });
    view! {
        <Show when=move || s.help.get()>
            <div class="overlay" on:click=move |_| s.help.set(false)>
                <div class="dialog" role="dialog" aria-modal="true" aria-label="Keys" tabindex="-1" node_ref=help_box on:click=|ev| ev.stop_propagation()>
                    <h2>"Keys"</h2>
                    <dl class="keys">{KEYS.iter().chain(crate::wysiwyg::EDITOR_KEYS).map(|(k, d)| view! { <dt><kbd>{*k}</kbd></dt><dd>{*d}</dd> }).collect_view()}</dl>
                    <h3>"Marks"</h3>
                    <ul class="legend">
                        <li><span class="mark err">{icon(Icon::Error)}</span>"an error"</li>
                        <li><span class="mark warn">{icon(Icon::Warning)}</span>"a warning or a missing link"</li>
                        <li><span class="mark fresh">{icon(Icon::Changed)}</span>"changed by an agent or on disk since you looked"</li>
                        <li><span class="mark fresh">{icon(Icon::Changed)}</span><b>"Bold"</b>" in Activity: a change by an agent or on disk not opened yet"</li>
                    </ul>
                    <p class="muted">"Every view has its own address: copy it to share or bookmark it."</p>
                </div>
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::KEYS;
    use std::collections::BTreeSet;

    /// <tyr-item id="b5c9ce4b-995d-4f21-a490-bb31944e4ed1" type="unittest">
    /// README's web UI keys table names the keys of the help's `KEYS` and no other, and
    /// README's Web UI section names every key of the editor's (`EDITOR_KEYS`), apart from
    /// listed exceptions with their reason.
    /// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn readme_web_keys() {
        // (key, why README or the help leaves it out)
        const EXCEPTIONS: &[(&str, &str)] = &[];
        // A cell or a key's tokens: `(or X)` read as X, split on `,`, ` or ` and spaces.
        fn tokens(text: &str) -> Vec<String> {
            let text = text.replace('`', "").replace("(or ", "").replace(')', "");
            (text.split(',').flat_map(|p| p.split(" or ")))
                .flat_map(|p| p.split_whitespace())
                // `Ctrl+K` is `ctrl+k`, but `A` is not `a`.
                .map(|t| {
                    if t.chars().count() == 1 {
                        t.to_string()
                    } else {
                        t.to_lowercase()
                    }
                })
                .collect()
        }
        let excepted = |k: &str| EXCEPTIONS.iter().any(|(e, _)| e.eq_ignore_ascii_case(k));
        let readme =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md"))
                .unwrap();
        let start = readme
            .find("\n| Key | Does |\n")
            .expect("README: the web UI's keys table");
        let table = &readme[start + 1..];
        let table = &table[..table.find("\n\n").unwrap_or(table.len())];
        let in_readme: BTreeSet<String> = (table.lines().skip(2))
            .flat_map(|row| tokens(row.trim_start_matches('|').split(" | ").next().unwrap()))
            .collect();
        let in_help: BTreeSet<String> = (KEYS.iter())
            .flat_map(|(k, _)| {
                let k = ["Search:", "Tree:", "Current:", "Pinned:"]
                    .iter()
                    .find_map(|p| k.strip_prefix(p))
                    .unwrap_or(k);
                tokens(k)
            })
            .collect();
        // The rules still find the keys: a change of form would leave nothing to compare.
        assert!(in_help.len() > 30, "{in_help:?}");
        let mut misses = Vec::new();
        for k in in_help.difference(&in_readme).filter(|k| !excepted(k)) {
            misses.push(format!(
                "the help (shell/help.rs KEYS) has `{k}`, README's web keys table \
                 (| Key | Does |) does not: add it to its row in README, or to EXCEPTIONS in \
                 readme_web_keys with why"
            ));
        }
        for k in in_readme.difference(&in_help).filter(|k| !excepted(k)) {
            misses.push(format!(
                "README's web keys table (| Key | Does |) has `{k}`, the help (shell/help.rs \
                 KEYS) does not: add it to KEYS, or to EXCEPTIONS in readme_web_keys with why"
            ));
        }
        // The editor's keys are told in README's prose, not in the table.
        let web = &readme[readme.find("\n## Web UI\n").expect("README: ## Web UI")..];
        let web = &web[..web[1..].find("\n## ").map_or(web.len(), |n| n + 1)];
        let web = web.to_lowercase();
        for (k, _) in crate::wysiwyg::EDITOR_KEYS {
            for t in tokens(k).into_iter().filter(|t| !excepted(t)) {
                if !web.contains(&t.to_lowercase()) {
                    misses.push(format!(
                        "the editor's keys (wysiwyg.rs EDITOR_KEYS) have `{t}`, README's \
                         ## Web UI section does not: tell it there, or add it to EXCEPTIONS \
                         in readme_web_keys with why"
                    ));
                }
            }
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
    }
}
