//! The item pane's sections: a heading with a button that folds it, and what it holds below.

use super::*;

/// Where the browser keeps the sections that are not as they are at first, by their names.
const KEY: &str = "tyr-item-folds";
/// Those folded at first.
const FOLDED: &[&str] = &["text-beside"];

thread_local! {
    static TURNED: ArcRwSignal<String> = ArcRwSignal::new(crate::state::saved(KEY).unwrap_or_default());
}

fn has(list: &str, name: &str) -> bool {
    list.split(',').any(|n| n == name)
}

/// `list` with `name` put in, or taken out where it was.
fn turn(list: &str, name: &str) -> String {
    let kept = list.split(',').filter(|n| !n.is_empty() && *n != name);
    let new = (!has(list, name)).then_some(name);
    kept.chain(new).collect::<Vec<_>>().join(",")
}

/// Whether the section `name` is folded, `list` being those turned.
fn is_folded(list: &str, name: &str) -> bool {
    has(list, name) != FOLDED.contains(&name)
}

/// Whether the section `name` is chosen to be folded (followed).
pub fn folded(name: &str) -> bool {
    TURNED.with(|t| t.with(|t| is_folded(t, name)))
}

/// The heading of a section.
pub struct Head {
    /// What the browser keeps the choice by: the same for every item.
    pub name: &'static str,
    pub icon: Option<Icon>,
    pub title: &'static str,
    /// What stands beside the title, in the button; `.only-folded`: while it is folded.
    pub says: AnyView,
    /// Its own buttons, beside the one that folds it.
    pub action: AnyView,
    /// While a form or question in it is open it shows open, whatever was chosen.
    pub held: Option<Memo<bool>>,
}

impl Head {
    pub fn new(name: &'static str, title: &'static str) -> Head {
        Head {
            name,
            icon: None,
            title,
            says: ().into_any(),
            action: ().into_any(),
            held: None,
        }
    }
}

/// The section headed `h` that holds `body`. Folded it is only hidden: what is typed or asked in
/// it stays.
pub fn section(h: Head, body: AnyView) -> AnyView {
    let (name, held) = (h.name, h.held);
    let is_held = move || held.is_some_and(|h| h.get());
    let open = crate::effects::memo(move || !folded(name) || is_held());
    let id = format!("insp-{name}");
    view! {
        <section class:folded=move || !open.get()>
            <h3>
                <button class="fold-head" aria-controls=id.clone() aria-expanded=move || open.get().to_string()
                    aria-disabled=move || is_held().to_string()
                    title=move || match (is_held(), open.get()) {
                        (true, _) => "Open while its form is",
                        (_, true) => "Fold",
                        _ => "Unfold",
                    }
                    on:click=move |_| if !untrack(is_held) {
                        TURNED.with(|t| {
                            t.update(|t| *t = turn(t, name));
                            crate::state::save(KEY, &t.get_untracked());
                        });
                    }>
                    {part(move || icon(if open.get() { Icon::ChevronDown } else { Icon::ChevronRight }))}
                    {h.icon.map(icon)}<span>{h.title}</span>{h.says}
                </button>
                {h.action}
            </h3>
            <div class="fold-body" id=id>{body}</div>
        </section>
    }
    .into_any()
}

/// How high a cut text is, 8 lines of an item's, and how much more a whole one may be: a button
/// takes as much room as what it would show.
const HIGH: i32 = 168;
const SPARE: i32 = 24;

/// Whether a text `high` pixels high is cut.
fn is_cut(high: i32) -> bool {
    high > HIGH + SPARE
}

/// The text `html` in the item pane, cut to its first lines with **Show all** where it is higher:
/// measured, also when the pane opens or gets another width. `all`: shown whole.
pub fn cut(class: &'static str, html: Memo<String>, all: RwSignal<bool>) -> AnyView {
    let at = NodeRef::<leptos::html::Div>::new();
    let more = RwSignal::new(false);
    let cut = move || more.get() && !all.get();
    // It would keep a text taken off the page, and be kept by it.
    let watch = StoredValue::new_local(None::<web_sys::ResizeObserver>);
    on_cleanup(move || {
        watch.try_with_value(|w| w.as_ref().map(web_sys::ResizeObserver::disconnect));
    });
    crate::effects::effect(move || {
        if let Some(e) = at.get() {
            watch.set_value(measured(e.into(), more));
        }
    });
    // The keyboard on a link below the cut: it is to be seen.
    let shows = move |ev: web_sys::FocusEvent| {
        let e = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let cut_at =
            around_target(e.as_ref(), ".cut").map(|c| c.get_bounding_client_rect().bottom());
        if let (Some(e), Some(cut_at)) = (e, cut_at)
            && untrack(cut)
            && e.get_bounding_client_rect().bottom() > cut_at
        {
            all.set(true);
            see(e);
        }
    };
    view! {
        <div class="cut" class:clamped=cut on:focusin=shows>
            <div class=class node_ref=at on:click=follow_refs inner_html=move || html.get()></div>
        </div>
        {part(move || more.get().then(|| view! {
            <button class="sm ghost show-all" aria-expanded=move || all.get().to_string()
                on:click=move |ev| {
                    all.update(|a| *a = !*a);
                    // Cut again, its first lines may be above what the pane shows.
                    let text = around(&ev, ".show-all").and_then(|b| b.previous_element_sibling());
                    if let Some(text) = text.filter(|_| !all.get_untracked()) {
                        see(text);
                    }
                }>
                {part(move || if all.get() { "Show less" } else { "Show all" })}
            </button>
        }))}
    }
    .into_any()
}

fn around_target(e: Option<&web_sys::Element>, sel: &str) -> Option<web_sys::Element> {
    e?.closest(sel).ok()?
}

/// `e` scrolled into view, once what was just changed is drawn.
fn see(e: web_sys::Element) {
    request_animation_frame(move || {
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Nearest);
        e.scroll_into_view_with_scroll_into_view_options(&o);
    });
}

/// Keeps in `more` whether `e` is high enough to be cut: called before it is first painted, and
/// with every other size it gets, by its text, an image, the pane's width or the section folded.
fn measured(e: web_sys::HtmlElement, more: RwSignal<bool>) -> Option<web_sys::ResizeObserver> {
    let seen = e.clone();
    let f =
        wasm_bindgen::closure::Closure::<dyn FnMut(js_sys::Array, web_sys::ResizeObserver)>::new(
            move |_, by: web_sys::ResizeObserver| {
                // Taken off the page it has no size: let go of.
                if !seen.is_connected() {
                    return by.disconnect();
                }
                let now = is_cut(seen.offset_height());
                if more.try_get_untracked().is_some_and(|was| was != now) {
                    more.set(now);
                }
            },
        )
        .into_js_value();
    let o = web_sys::ResizeObserver::new(f.unchecked_ref()).ok()?;
    o.observe(&e);
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Diag;

    /// <tyr-item id="230b86f2-8e67-4964-8188-8f0224b632a7" type="unittest">
    /// A press on a section's button turns that one alone, and a second one turns it back; a name
    /// kept by another version of tyr changes no section.
    /// <tyr-link type="verifies" target="fe7b85cf-854c-403f-8fa7-11850be7b5eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_section_folds_alone() {
        let one = turn("", "fields");
        assert_eq!(one, "fields");
        assert!(is_folded(&one, "fields") && !is_folded(&one, "field") && !is_folded(&one, "up"));
        let two = turn(&one, "up");
        assert!(is_folded(&two, "fields") && is_folded(&two, "up"));
        assert_eq!(turn(&two, "fields"), "up");
        assert_eq!(turn("gone,up", "up"), "gone");
        assert!(!is_folded("gone", "problems"));
    }

    /// <tyr-item id="36b24ce0-f8ba-4179-8801-d760cf99c000" type="unittest">
    /// A section's heading has one button that folds it and says so, with the section's own
    /// buttons beside it, not in it. It does nothing while a form in the section is open, and what
    /// is folded is hidden, not taken away. The keyboard that would go to a button folded away goes
    /// to the section's.
    /// <tyr-link type="verifies" target="fe7b85cf-854c-403f-8fa7-11850be7b5eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_heading_folds_and_offers() {
        let code = include_str!("folds.rs");
        let view = &code[code.find("pub fn section(").unwrap()..code.find("mod tests").unwrap()];
        let at = |w: &str| view.find(w).unwrap_or_else(|| panic!("{w}"));
        assert!(at("<h3>") < at("<button"));
        assert!(at("{h.says}") < at("</button>") && at("</button>") < at("{h.action}"));
        assert!(at("{h.action}") < at("</h3>"));
        assert!(
            at("aria-expanded=move || open.get()") < at("on:click=move |_| if !untrack(is_held)")
        );
        assert!(view.contains("!folded(name) || is_held()"));
        let css = include_str!("../../static/tyr.css");
        assert!(css.contains(".insp section.folded > .fold-body, "));
        let keyboard = include_str!("../keyboard.rs");
        assert!(keyboard.contains("shown(s).or_else(|| head(None, s))"));
        assert!(keyboard.contains("|| head(around, sel).is_some_and(|e| give_still(&e))"));
    }

    /// <tyr-item id="dadef7c2-9542-48a8-a8ae-1d197e6638f0" type="unittest">
    /// What a heading counts: errors apart from warnings, and of the links in one direction all,
    /// those to be reviewed, and those whose item is missing, not those of a project that is not
    /// available.
    /// <tyr-link type="verifies" target="fe7b85cf-854c-403f-8fa7-11850be7b5eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_heading_counts_what_is_wrong() {
        let diag = |severity: &str| Diag {
            severity: severity.into(),
            ..Diag::default()
        };
        let all = [diag("warning"), diag("error"), diag("warning")];
        assert_eq!(inspector::severities(&all), (1, 2));
        assert_eq!(inspector::severities(&[]), (0, 0));
        let v = json!({
            "links_out": [
                {"direction": "up", "item": {"title": "A"}, "review": "suspect"},
                {"direction": "up", "target": "x"},
                {"direction": "up", "target": "y", "project": "p/away"},
                {"direction": "down", "item": {"title": "B"}},
            ],
            "links_in": [
                {"direction": "up", "item": {"title": "C"}, "review": "unreviewed"},
                {"direction": "down", "item": {"title": "D"}, "review": "suspect"},
            ],
        });
        assert_eq!(inspector::links_counted(&v, true), (4, 2, 1));
        assert_eq!(inspector::links_counted(&v, false), (2, 1, 0));
    }

    /// <tyr-item id="4e25a956-59c6-4a45-a981-c55df49ef319" type="unittest">
    /// Each section of the pane folds, by a name of its own, and each with a form or a question
    /// of the actions in it is held open by that: the fields' form and what a new key left, the
    /// forms of a link, and those of the actions.
    /// <tyr-link type="verifies" target="fe7b85cf-854c-403f-8fa7-11850be7b5eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_form_holds_its_section_open() {
        let pane = include_str!("inspector.rs");
        let edit = include_str!("../edit.rs");
        let results = include_str!("../views/results/item.rs");
        assert!(!pane.contains("<h3>") && !results.contains("<h3>"));
        for name in [
            "text",
            "text-beside",
            "problems",
            "only-strict",
            "known",
            "up",
            "down",
            "actions\", \"Actions",
            "refs",
        ] {
            assert!(pane.contains(&format!("\"{name}\"")), "{name}");
        }
        assert!(edit.contains("\"fields\", \"Fields\"") && results.contains("\"results\""));
        for (code, held, by) in [
            (pane, "let linking =", "form_open(&Of::Link("),
            (pane, "let linking =", "pointing::is_open("),
            (pane, "let acting =", "referring.get()"),
            (pane, "let acting =", "asking.any()"),
            (pane, "let acting =", "moving::is_open("),
            (edit, "let held =", "editing.get()"),
            (edit, "let held =", "change_key::has_left("),
        ] {
            let memo = &code[code.find(held).unwrap()..];
            assert!(memo[..memo.find("});").unwrap()].contains(by), "{by}");
        }
        for held in ["held: Some(linking)", "held: Some(acting)"] {
            assert!(pane.contains(held), "{held}");
        }
        assert!(edit.contains("held: Some(held)"));
    }

    /// <tyr-item id="7e8582b7-d045-4eb7-8325-5390bcafc55a" type="unittest">
    /// The item's text starts open in Check, Impact, Log and Model, for an item written in another
    /// file than the document shown and for one of another project, and folded beside the text:
    /// in Browse, the document shown, Search's items read and Review's links. A choice for one of
    /// the two leaves the other.
    /// <tyr-link type="verifies" target="f9f208f2-e981-4e24-8511-edf075482997"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_text_starts_open_where_it_is_not_beside() {
        use crate::state::Route;
        let at = |persp, file: Option<&str>| Route {
            persp,
            file: file.map(String::from),
            ..Default::default()
        };
        let beside =
            |r: &Route, own, listed| inspector::beside(r, own, "a.md", || Some(listed)).unwrap();
        for persp in [Persp::Check, Persp::Impact, Persp::Log, Persp::Model] {
            assert!(!beside(&at(persp, None), true, true), "{persp:?}");
        }
        assert!(beside(&at(Persp::Browse, None), true, false));
        assert!(beside(&at(Persp::Document, Some("a.md")), true, false));
        assert!(!beside(&at(Persp::Document, Some("b.md")), true, false));
        for persp in [Persp::Search, Persp::Review] {
            assert!(beside(&at(persp, None), true, true), "{persp:?}");
            assert!(!beside(&at(persp, None), true, false), "{persp:?}");
        }
        for persp in [Persp::Browse, Persp::Document, Persp::Review] {
            assert!(!beside(&at(persp, None), false, true), "{persp:?}");
        }
        assert!(is_folded("", "text-beside") && !is_folded("", "text"));
        let opened = turn("", "text-beside");
        assert!(!is_folded(&opened, "text-beside") && !is_folded(&opened, "text"));
        assert_eq!(
            inspector::beside(&at(Persp::Review, None), true, "", || None),
            None
        );
        let list = json!({"links": [{"item": {"id": "x"}, "target": {"id": "y"}}]});
        assert!(views::review::has_item(&list, "x") && !views::review::has_item(&list, "y"));
    }

    /// <tyr-item id="f9e1dc70-2c4f-4933-be7e-4de72af100a5" type="unittest">
    /// A text is cut only where that saves more than its button takes, at the height the style
    /// gives it; cut, it is clipped, with no scroll bar of its own, and the keyboard below the cut
    /// shows it whole.
    /// <tyr-link type="verifies" target="f9f208f2-e981-4e24-8511-edf075482997"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_text_is_cut_once() {
        assert!(!is_cut(0) && !is_cut(HIGH) && !is_cut(HIGH + SPARE) && is_cut(HIGH + SPARE + 1));
        let css = include_str!("../../static/tyr.css");
        let rule =
            format!(".cut.clamped {{ max-height: {HIGH}px; overflow: hidden; overflow: clip;");
        assert!(css.contains(&rule));
        let code = include_str!("folds.rs");
        let view = &code[code.find("pub fn cut(").unwrap()..code.find("mod tests").unwrap()];
        assert!(view.contains("on:focusin=shows") && view.contains("class:clamped=cut"));
    }

    /// <tyr-item id="08379f22-6d18-41f3-889b-fdf4547efd93" type="unittest">
    /// While rows are stepped the text's section neither folds nor opens for an item about to
    /// leave the pane: not for the place of the next one, nor as its link, just reviewed, leaves
    /// the list. Until a list is read the text is taken to be beside; another view decides anew.
    /// <tyr-link type="verifies" target="f9f208f2-e981-4e24-8511-edf075482997"></tyr-link>
    /// <tyr-link type="verifies" target="fe7b85cf-854c-403f-8fa7-11850be7b5eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_text_stays_as_rows_are_stepped() {
        use inspector::settle;
        let doc = |f: &str| (Persp::Document, Some(f.to_string()));
        let list = || (Persp::Review, None);
        let here = settle(None, true, doc("a.md"), || Some(true));
        assert!(here.is);
        // The next item is in b.md, which the address says before the item is read.
        assert!(settle(Some(&here), false, doc("b.md"), || Some(false)) == here);
        assert!(!settle(Some(&here), true, doc("b.md"), || Some(false)).is);
        let read = settle(None, true, list(), || Some(true));
        assert!(settle(Some(&read), true, list(), || Some(false)).is);
        let waits = settle(None, true, list(), || None);
        assert!(waits.is);
        assert!(!settle(Some(&waits), true, list(), || Some(false)).is);
        let not = settle(None, true, list(), || Some(false));
        assert!(!settle(Some(&not), true, list(), || None).is);
        assert!(settle(Some(&not), true, list(), || Some(true)).is);
        assert!(!settle(Some(&read), true, (Persp::Check, None), || Some(false)).is);
    }

    /// <tyr-item id="3923b35b-d00f-4011-bff0-843b70417381" type="unittest">
    /// The pane shows the text of the item it is headed by: of the one answer that gave the title,
    /// with the images found from its own file in its own project, and of an item read in the
    /// project that is open. In another project's text a reference is not called missing, nor taken
    /// for an item here of the same key. A copy that may be another version says so.
    /// <tyr-link type="verifies" target="f9f208f2-e981-4e24-8511-edf075482997"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_text_is_the_items_own() {
        use crate::md::Resolve;
        assert!(Elsewhere.item("SW-1").is_none() && !Elsewhere.read());
        let pane = include_str!("inspector.rs");
        let text =
            &pane[pane.find("fn item_text(").unwrap()..pane.find("fn other_version(").unwrap()];
        for has in [
            "Source::new(v[\"project\"].as_str().unwrap_or(&opened), of(\"file\"))",
            "after_title(of(\"data\"), crate::edit::title_written(v))",
            "Read::Elsewhere",
            "Nothing but the title.",
        ] {
            assert!(text.contains(has), "{has}");
        }
        assert!(!text.contains("api::") && !text.contains("s.draft"));
        assert!(pane.contains("read_in.with_value(|p| *p != r.project)"));
        assert!(pane.contains("d.code == \"external-version-differs\""));
    }
}
