//! The item pane's sections: a heading with a button that folds it, and what it holds below.

use super::*;

/// Where the browser keeps the sections that are not as they are at first, by their names.
const KEY: &str = "tyr-item-folds";
/// Those folded at first.
const FOLDED: &[&str] = &[];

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
}
