//! The line over Browse and Document that names the texts and fields typed and not saved,
//! wherever they wait and whichever window they were typed in (SW-WEB-6): their own buttons
//! say so only where the item is shown.

use crate::prelude::*;
use serde_json::Value;

use crate::drafts::{self, Of};
use crate::panes::Pane;
use crate::state::{OwnId, Persp, Route, TypeOf, store};

/// How many have a line each; more are a list to open.
const LINES: usize = 3;

/// One of them: what it is of, where it is, in words, and whether that is still there.
#[derive(Clone, PartialEq)]
struct Left {
    of: Of,
    place: String,
    title: String,
    there: bool,
}

/// What names a draft of `of`: `item` is the name of its item or document (`None`: gone),
/// `field` the name of its field as the model shows it. None for what other lines name, or
/// the place itself.
fn title(of: &Of, item: Option<&str>, field: &str) -> Option<String> {
    let name = item.unwrap_or("an item that is gone");
    Some(match of {
        Of::Text(_) => format!("Text of {name}"),
        Of::Field(..) => format!("{field} of {name}"),
        Of::Fields(_) => format!("Fields of {name}"),
        Of::Prose(_, file) => format!("Text in {file}"),
        Of::Split(_) => format!("Split of {name}"),
        Of::Link(_) | Of::Many | Of::Model | Of::New(_) | Of::Chapter(_) => return None,
    })
}

/// The title of a second draft of the same, typed in another window or before.
fn another(title: &str) -> String {
    match title.split_once(' ') {
        Some((first @ ("Text" | "Fields" | "Split"), rest)) => {
            format!("Another {} {rest}", first.to_lowercase())
        }
        _ => format!("Another {title}"),
    }
}

/// What stands for `n` of them, where they are too many for a line each.
fn many(n: usize) -> Option<String> {
    (n > LINES).then(|| format!("{n} texts not saved"))
}

/// Whether what `of` was typed in is on the page, open or with a button that says so.
fn on_page(of: &Of, r: &Route) -> bool {
    let s = store();
    match of {
        Of::Text(id) => {
            s.text_edit.with(|e| e.as_ref() == Some(id)) && crate::edit::shown_here(id, true)
        }
        Of::Field(id, f) => {
            (s.field_edit).with(|e| e.as_ref().is_some_and(|(i, n)| i == id && n == f))
                && (crate::edit::shown_here(id, true) || focused(id, r))
        }
        Of::Fields(_) => crate::edit::form_open(of),
        Of::Split(id) => crate::splitting::on_page(id),
        // The document says it at the text, and of a text that is gone.
        Of::Prose(_, file) => r.persp == Persp::Document && r.file.as_ref() == Some(file),
        _ => true,
    }
}

/// Whether Document has the item `id` in focus: a listed one's field may be edited there.
fn focused(id: &str, r: &Route) -> bool {
    let item = r.item.as_deref().filter(|_| r.persp == Persp::Document);
    item.is_some_and(|n| (store().index).with(|i| i.find(n).is_some_and(|x| x.id == id)))
}

fn left() -> Vec<Left> {
    let s = store();
    drafts::follow();
    let r = s.route.get();
    if !crate::edit::writable() || s.index.with(|i| i.rows.is_empty() && i.docs.is_empty()) {
        return Vec::new();
    }
    // Those named or on the page: a second one of the same is another.
    let mut seen: Vec<Of> = Vec::new();
    (drafts::all(&r.project, "").into_iter())
        .filter_map(|l| {
            let of = Of::of_key(&l.key)?;
            // The form on the page has this window's; a document names each of its own.
            let first = !seen.contains(&of);
            if first {
                seen.push(of.clone());
            }
            if on_page(&of, &r) && (l.mine || matches!(of, Of::Prose(..))) {
                return None;
            }
            let (Of::Text(at)
            | Of::Field(at, _)
            | Of::Fields(at)
            | Of::Prose(_, at)
            | Of::Split(at)) = &of
            else {
                return None;
            };
            let (name, ty) = s.index.with(|i| match i.find(at) {
                Some(row) => (Some(row.name()), row.ty.clone()),
                None => (i.files().contains(at).then(|| at.clone()), String::new()),
            });
            let field = match &of {
                Of::Field(_, f) => crate::words::name_text(&TypeOf::own(&ty), f),
                _ => String::new(),
            };
            let title = title(&of, name.as_deref(), &field)?;
            let second = !first || on_page(&of, &r);
            Some(Left {
                title: if second { another(&title) } else { title },
                there: name.is_some(),
                place: l.place,
                of,
            })
        })
        .collect()
}

/// What Copy it gives of a draft `text` of `of`: of the fields, those typed in with what was
/// typed, a line each.
fn copied(of: &Of, text: String) -> String {
    if let Of::Split(_) = of {
        return crate::splitting::copied(&text).unwrap_or(text);
    }
    let fields = match of {
        Of::Fields(_) => serde_json::from_str::<serde_json::Map<String, Value>>(&text).ok(),
        _ => None,
    };
    let Some(fields) = fields else {
        return text;
    };
    let line = |(n, v): (&String, &Value)| {
        let name = if n.is_empty() { "title" } else { n };
        format!("{name}: {}\n", v[1].as_str().unwrap_or_default())
    };
    fields.iter().map(line).collect()
}

/// The form of `of` again, with what was typed.
fn go_on(of: &Of) {
    let s = store();
    // What is typed is of this project's items.
    let own = |id: &str| (s.index).with_untracked(|i| i.find(id).map(OwnId::of_row));
    match of {
        Of::Text(id) => {
            if let Some(own) = own(id) {
                crate::edit::open_text_editor(&own);
            }
        }
        Of::Field(id, f) => {
            // Elsewhere than in the document shown: Browse has it.
            let r = s.route.get_untracked();
            let name = (s.index).with_untracked(|i| i.find(id).map(|x| x.name()));
            if r.persp == Persp::Document
                && !crate::edit::shown_here(id, true)
                && let Some(to) = name.and_then(|n| crate::edit::editor_route(&r, &n, false))
            {
                s.go(to);
            }
            if let Some(own) = own(id) {
                crate::edit::open_field_editor(&own, f);
            }
        }
        Of::Fields(id) => {
            crate::edit::go_on_fields(id);
            // The item pane, where it was folded away.
            if s.route.with_untracked(|r| r.item.is_some()) {
                request_animation_frame(|| {
                    use crate::panes::{is_drawer, is_open, toggle};
                    if !untrack(|| is_open(Pane::Inspector) || is_drawer(Pane::Inspector)) {
                        toggle(Pane::Inspector);
                        crate::edit::to_fields();
                    }
                });
            }
        }
        Of::Split(id) => crate::splitting::open(id),
        _ => {}
    }
}

/// The form of `of` goes, wherever it is; what is typed in it stays its draft. Whether it was
/// on the page.
fn close(of: &Of) -> bool {
    let s = store();
    let open = on_page(of, &s.route.get_untracked());
    match of {
        Of::Text(id) if s.text_edit.with_untracked(|e| e.as_ref() == Some(id)) => {
            s.text_edit.set(None);
        }
        Of::Field(id, f)
            if (s.field_edit)
                .with_untracked(|e| e.as_ref().is_some_and(|(i, n)| i == id && n == f)) =>
        {
            s.field_edit.set(None);
        }
        Of::Fields(_) => crate::edit::close_fields(of),
        Of::Split(id) => crate::splitting::let_go(id),
        _ => {}
    }
    open
}

/// **Continue**: the form of `of` again, with the draft at `place`; what this window had typed
/// in that form stays another one.
fn resume(of: &Of, place: &str) {
    if let Of::Prose(_, file) = of {
        return crate::views::go_on_prose(place, file);
    }
    let was = untrack(|| close(of));
    drafts::take(place);
    match was {
        // Once it is gone from the page.
        true => {
            let of = of.clone();
            request_animation_frame(move || go_on(&of));
        }
        false => go_on(of),
    }
}

fn line(l: Left) -> AnyView {
    let sure = RwSignal::new(false);
    let Left {
        of,
        place,
        title,
        there,
    } = l;
    let (of2, place2) = (of.clone(), place.clone());
    view! {
        <p class="notice left-form">{format!("{title}: not saved.")}
            <button class="sm" on:click=move |_| match there {
                true => resume(&of, &place),
                // Nothing to go on with it in.
                false => if let Some(d) = drafts::at(&place) {
                    crate::shell::copy(&copied(&of, d.text), "the text");
                }
            }>{if there { "Continue" } else { "Copy it" }}</button>
            <button class="sm ghost" on:click=move |_| match sure.get_untracked() {
                true => {
                    // Also in a form open on it where it isn't shown.
                    if drafts::is_mine(&place2) {
                        untrack(|| close(&of2));
                    }
                    drafts::discard(&place2);
                    crate::itemize::to_next_line();
                }
                false => sure.set(true),
            }>{part(move || if sure.get() { "Really drop it" } else { "Drop it" })}</button>
        </p>
    }
    .into_any()
}

/// The lines, each with **Continue** and **Drop it**.
pub fn lines() -> AnyView {
    let left = crate::effects::memo(left);
    // The list stays open as one of it goes.
    let open = RwSignal::new(false);
    let lines = move || {
        let left = left.get();
        let sum = many(left.len());
        let lines = left.into_iter().map(line).collect_view();
        match sum {
            None => lines.into_any(),
            Some(sum) => view! {
                <details class="left-forms" prop:open=move || open.get_untracked()
                    on:toggle=move |ev| {
                        let d = ev.target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok());
                        open.set(d.is_some_and(|d| d.has_attribute("open")));
                    }>
                    <summary class="notice left-form">{sum}</summary>
                    {lines}
                </details>
            }
            .into_any(),
        }
    };
    lines.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="6c857a07-fe10-4fd2-96bd-36b519a9afc7" type="unittest">
    /// Each text and field not saved is named by what it is of; more than three are one line
    /// with their number. New items, chapters, links, the model and a change of many have
    /// lines or places of their own.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn texts_not_saved_are_named() {
        let id = || "3fe418d2-e53a-45b8-bd80-f78464408c56".to_string();
        let named = |of: Of| title(&of, Some("SW-7"), "Rationale");
        assert_eq!(named(Of::Text(id())).unwrap(), "Text of SW-7");
        let field = Of::Field(id(), "rationale".into());
        assert_eq!(named(field).unwrap(), "Rationale of SW-7");
        assert_eq!(named(Of::Fields(id())).unwrap(), "Fields of SW-7");
        let prose = Of::Prose("1".into(), "docs/a b.md".into());
        assert_eq!(named(prose).unwrap(), "Text in docs/a b.md");
        assert_eq!(named(Of::Split(id())).unwrap(), "Split of SW-7");
        let gone = title(&Of::Text(id()), None, "").unwrap();
        assert_eq!(gone, "Text of an item that is gone");
        for of in [
            Of::Link(id()),
            Of::Many,
            Of::Model,
            Of::New("1".into()),
            Of::Chapter("1".into()),
        ] {
            assert_eq!(named(of), None);
        }
        // A second one of the same, of another window or from before.
        assert_eq!(another("Text of SW-7"), "Another text of SW-7");
        assert_eq!(another("Rationale of SW-7"), "Another Rationale of SW-7");
        assert_eq!((many(0), many(1), many(3)), (None, None, None));
        assert_eq!(many(5).unwrap(), "5 texts not saved");
        // Of an item that is gone, to paste elsewhere: no JSON.
        let fields = r#"{"":["Old","New title"],"note":["","a\nb"]}"#;
        let copy = copied(&Of::Fields(id()), fields.into());
        assert_eq!(copy, "title: New title\nnote: a\nb\n");
        assert_eq!(copied(&Of::Text(id()), "{}".into()), "{}");
    }
}
