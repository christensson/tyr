//! A place in the model's Source: its line numbers, the line one was led to, and the lines
//! an error is about (`ops/model_lines`: they are read on the server, whose YAML reader
//! would cost the wasm dearly).

use serde_json::{Value, json};
use tyr_core::api::wire::{ModelEntry, ModelLines};
use wasm_bindgen::JsCast;

use crate::latest::Latest;
use crate::prelude::*;

/// Line `line` (from 1) of the file as it read then. Shown only in that very text: in
/// another one the line may be another entry's.
#[derive(Clone, PartialEq)]
pub struct Mark {
    pub line: usize,
    pub text: String,
}

/// The number of lines a text box shows of `text`: also the empty one after the last end.
fn count(text: &str) -> usize {
    tyr_core::diff::in_text_box(text).matches('\n').count() + 1
}

/// `1` to `n`, a line each.
fn numbers(n: usize) -> String {
    let mut o = String::with_capacity(n * 5);
    for i in 1..=n {
        o.push_str(&i.to_string());
        o.push('\n');
    }
    o
}

/// The numbers of the lines `text` has, beside it: drawn anew only when there are more or
/// fewer. A reader hears the text alone.
pub fn gutter(text: impl Fn() -> String + Send + Sync + 'static) -> AnyView {
    let n = crate::effects::memo(move || count(&text()));
    view! { <pre class="nums" aria-hidden="true">{part(move || numbers(n.get()).into_any())}</pre> }
        .into_any()
}

/// The numbers follow the text box that was scrolled.
pub fn follow_scroll(ev: &web_sys::Event) {
    let Some(t) = (ev.target()).and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return;
    };
    if let Some(g) = t.previous_element_sibling() {
        g.set_scroll_top(t.scroll_top());
    }
}

/// The file as written, with its lines numbered and `mark` on the line one was led to.
pub fn reading(text: String, mark: RwSignal<Option<Mark>>) -> AnyView {
    let shown = tyr_core::diff::in_text_box(&text);
    let numbered = text.clone();
    let at = move || mark.with(|m| m.as_ref().filter(|m| m.text == text).map(|m| m.line));
    view! {
        <div class="numbered">
            {gutter(move || numbered.trim_end_matches(['\r', '\n']).to_string())}
            <div class="lines-of">
                {part(move || at().map(|l| view! {
                    <div class="mt-mark" style:--line=(l - 1).to_string()></div>
                }))}
                <pre class="source">{shown}</pre>
            </div>
        </div>
    }
    .into_any()
}

/// Bring the marked line into sight, once it is drawn.
pub fn show_mark() {
    crate::keyboard::drawn(|| {
        let Some(m) = crate::keyboard::drawn_one(".mt-mark") else {
            return false;
        };
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Center);
        m.scroll_into_view_with_scroll_into_view_options(&o);
        true
    });
}

/// Ask where `entry` begins in `text`; `then` gets the line, unless there is none.
pub fn of_entry(
    latest: &Latest,
    text: &str,
    entry: &ModelEntry,
    then: impl FnOnce(usize) + 'static,
) {
    let args = json!({"text": text, "entry": entry});
    latest.read(0, "model_lines", Some(args), move |r| {
        if let Some(line) = lines(r.ok()).entry {
            then(line);
        }
    });
}

fn lines(v: Option<Value>) -> ModelLines {
    v.and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// An error about the model `text`, each of its lines with buttons to the lines of the file
/// it is about.
pub fn error(message: String, text: Option<String>, go: Callback<usize>) -> AnyView {
    let found = RwSignal::new(ModelLines::default());
    let args = text.map(|t| json!({"text": t, "message": message}));
    Latest::of_view().read(0, "model_lines", args, move |r| {
        let _ = found.try_set(lines(r.ok()));
    });
    let rows = (message.lines().enumerate())
        .map(|(k, l)| {
            let buttons = move || {
                let of = found.with(|f| f.said.get(k).cloned().unwrap_or_default());
                of.into_iter()
                    .map(|n| {
                        view! {
                            <button class="link mt-line" title="Go to this line of the file"
                                on:click=move |_| go.run(n)>{format!("line {n}")}</button>
                        }
                    })
                    .collect_view()
            };
            view! { {crate::shell::said(l)}{part(buttons)}"\n" }
        })
        .collect_view();
    view! { <pre class="verdict error-text">{rows}</pre> }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="930d94fb-ac7d-4c3c-90f7-c46d30ffba4f" type="unittest">
    /// The Source numbers the lines as an editor does: one for each line end, CR LF, CR or LF,
    /// and one more, so that an empty last line has its number while it is typed in; tabs and
    /// a byte order mark make none. Text and numbers have the same lines in the style sheet,
    /// neither wraps, and the text box takes its numbers along when it scrolls.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_are_numbered_as_an_editor_does() {
        for (text, n) in [
            ("", 1),
            ("a: 1", 1),
            ("a: 1\n", 2),
            ("a: 1\r\n\tb: 2\r\n", 3),
            ("a: 1\rb: 2", 2),
            ("\u{feff}a: 1\n\nb: 2", 3),
        ] {
            assert_eq!(count(text), n, "{text:?}");
        }
        assert_eq!(numbers(3), "1\n2\n3\n");
        let css = include_str!("../../static/tyr.css");
        let rule = |s: &str| {
            let at = css
                .find(&format!("\n{s} {{"))
                .unwrap_or_else(|| panic!("{s}"));
            css[at..].lines().nth(1).unwrap()
        };
        // Both by the one rule.
        let both = rule(".numbered .nums, .numbered .source");
        assert!(both.contains("font: 12.5px/20px var(--mono)"), "{both}");
        assert!(both.contains("white-space: pre;"), "{both}");
        assert!(rule(".mt-mark").contains("* 20px"));
        let model = include_str!("../model.rs");
        assert!(model.contains("wrap=\"off\"") && model.contains("place::follow_scroll(&ev)"));
    }
}
