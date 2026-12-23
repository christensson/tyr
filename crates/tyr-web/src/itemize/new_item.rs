//! New item under a heading of the document shown, or at its end (ADR 0051): the buttons
//! beside the headings, which places the form offers and how they follow a change on disk.
//! The places and their words are tyr-core's (`places`, [`Outline`]); the form is
//! [`super::form_body`]'s.

use super::*;
pub(super) use tyr_core::api::place::At as Spot;
use tyr_core::api::place::{Heading, Outline, Part as Held, told_apart};
use tyr_core::api::wire::PlacesArgs;

/// A heading of the document drawn, of any level.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DrawnHead {
    /// The part of the document it is in, and the block of it.
    part: usize,
    block: usize,
    pub line: usize,
    text: String,
    /// With what tells it from its equals: `Tests (in Limits)`.
    label: String,
    /// No item stands in its own text.
    empty: bool,
}

/// The headings of a Markdown document's `parts`, as `doc` gives them.
pub(super) fn drawn_heads(parts: &[Value]) -> Vec<DrawnHead> {
    let mut out: Vec<DrawnHead> = Vec::new();
    let mut levels = Vec::new();
    for (k, p) in parts.iter().enumerate() {
        if p.get("item").is_some()
            && p["listed"] != true
            && let Some(h) = out.last_mut()
        {
            h.empty = false;
        }
        let Some(t) = p["text"].as_str().filter(|_| p["listed"] != true) else {
            continue;
        };
        let first = p["line"].as_u64().unwrap_or(1) as usize;
        let blocks = choosable(t);
        for (at, level, text) in tyr_core::markdown::headings(t) {
            let Some(block) = blocks.iter().position(|b| b.lines.start == at) else {
                continue;
            };
            levels.push(level);
            out.push(DrawnHead {
                part: k,
                block,
                line: first + at,
                label: text.clone(),
                text,
                empty: true,
            });
        }
    }
    let all: Vec<(usize, &str, usize)> = (levels.iter().zip(&out))
        .map(|(l, h)| (*l, h.text.as_str(), h.line))
        .collect();
    let apart = told_apart(&all);
    for (h, a) in out.iter_mut().zip(apart) {
        if let Some(a) = a {
            h.label = format!("{} ({a})", h.text);
        }
    }
    out
}

/// Where the form stands in the document: below a part, or below a block within one.
pub(super) type Stand = (usize, Option<usize>);

/// Where the form for a new item under the heading on `line` stands: where the item will
/// be, before the next heading; else (`None`: at the end) below the last of `parts`.
pub(super) fn stand(heads: &[DrawnHead], line: Option<usize>, parts: usize) -> Stand {
    let next = line
        .and_then(|l| heads.iter().position(|h| h.line == l))
        .and_then(|n| heads.get(n + 1));
    match next {
        Some(h) if h.block > 0 => (h.part, Some(h.block - 1)),
        Some(h) => (h.part.saturating_sub(1), None),
        None => (parts.saturating_sub(1), None),
    }
}

/// The button after a heading. Always shown where no item stands under it: there it
/// answers how to add the first.
pub(super) fn button(h: &DrawnHead) -> String {
    let name = escape(&format!("New item under {}", h.label));
    format!(
        "<button type=\"button\" class=\"sm ghost new-item{}\" data-line=\"{}\" aria-label=\"{name}\" title=\"New item under this heading (tyr create --under)\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg>New item</button>",
        if h.empty { " always" } else { "" },
        h.line,
        Icon::Plus.body()
    )
}

/// A new item asked for: the document's places as last read, and the one chosen.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct New {
    pub outline: Outline,
    /// The heading it was asked for under; `None`: at the document's end.
    under: Option<Heading>,
    /// The heading it was asked for under is gone from the file: its label.
    pub gone: Option<String>,
    /// `None` until chosen again, once the one chosen is gone.
    pub at: Option<Spot>,
}

impl New {
    pub fn open(outline: Outline, under: Option<Heading>) -> New {
        let at = Some(match &under {
            Some(h) => under_line(h.line, false),
            None => Spot::End,
        });
        New {
            outline,
            under,
            gone: None,
            at,
        }
    }

    /// The form's title.
    pub fn title(&self) -> String {
        match &self.under {
            Some(h) => format!("New item under {}", h.label()),
            None => "New item".to_string(),
        }
    }

    /// The places offered, with their words: under the heading, first under it above its
    /// text, before its first item; the document's end where no heading was chosen.
    pub fn offered(&self) -> Vec<(Spot, String)> {
        let Some(h) = &self.under else {
            let end = self.outline.place(&Spot::End);
            return end.map(|p| (Spot::End, p.text)).into_iter().collect();
        };
        let mut before = false;
        (self.outline.places().into_iter())
            .filter(|(at, p)| match at {
                Spot::Under { line, .. } => *line == h.line,
                Spot::Before(_) => p.line == Some(h.line) && !std::mem::replace(&mut before, true),
                _ => false,
            })
            .map(|(at, p)| (at, p.text))
            .collect()
    }

    /// The same request in the document as it is `now`: under the same heading wherever it
    /// went, at the place chosen while that is offered; no place once the heading is gone.
    pub fn follow(&self, now: Outline) -> New {
        let under = (self.under.as_ref()).and_then(|h| same_heading(&self.outline, h, &now));
        let gone = match (&self.under, &under) {
            (Some(h), None) => Some(h.label()),
            _ => self.gone.clone(),
        };
        let mut new = New {
            gone: gone.clone(),
            ..New::open(now, under)
        };
        new.at = match (&self.at, &new.under) {
            (Some(Spot::Under { first, .. }), Some(h)) => Some(under_line(h.line, *first)),
            // Still the document's end, chosen since the heading went or from the start.
            (Some(Spot::End), None) => Some(Spot::End),
            (Some(at @ Spot::Before(_)), Some(_)) => Some(at.clone()),
            _ => None,
        };
        let offered = new.offered();
        if !offered.iter().any(|(at, _)| Some(at) == new.at.as_ref()) {
            // What is above the heading's text, or the item it went before, is gone.
            new.at = new.under.as_ref().map(|h| under_line(h.line, false));
        }
        new
    }

    /// The ids of the document's items, nearest first (above, then below), and whether the
    /// first is above.
    pub fn near(&self) -> (Vec<String>, bool) {
        let ids = |held: &[Held]| -> Vec<String> {
            (held.iter())
                .filter_map(|p| match p {
                    Held::Item { id, .. } => Some(id.clone()),
                    Held::Text => None,
                })
                .collect()
        };
        let line = self.under.as_ref().map(|h| h.line);
        let (mut above, mut below) = (Vec::new(), Vec::new());
        for c in &self.outline.chapters {
            let after = line.is_some_and(|l| c.heading.as_ref().is_some_and(|h| h.line > l));
            let to = if after { &mut below } else { &mut above };
            to.extend(ids(&c.parts));
        }
        above.reverse();
        let first = !above.is_empty();
        above.extend(below);
        (above, first)
    }

    /// The heading's line.
    pub fn line(&self) -> Option<usize> {
        self.under.as_ref().map(|h| h.line)
    }

    /// `create`'s arguments for the place chosen. The line only where the heading's text
    /// is there twice: without it a heading moved by a change just now is still found.
    pub fn args(&self) -> Value {
        let mut a = json!({});
        let Some(p) = self.at.as_ref().and_then(|at| self.outline.args(at)) else {
            return a;
        };
        if let Some(id) = p.before {
            a["before"] = json!(id);
            return a;
        }
        a["file"] = json!(self.outline.file);
        if let Some(under) = p.under {
            a["under"] = json!(under);
            if p.first {
                a["first"] = json!(true);
            }
            if self.under.as_ref().is_some_and(|h| h.apart.is_some()) {
                a["line"] = json!(p.line);
            }
        }
        a
    }
}

fn under_line(line: usize, first: bool) -> Spot {
    Spot::Under { line, first }
}

/// The heading `h` of `was` in `now`: the one with its text, of several the one under the
/// same heading, else the one with as many before it; `None` when that cannot be said.
fn same_heading(was: &Outline, h: &Heading, now: &Outline) -> Option<Heading> {
    let equal = |o: &Outline| -> Vec<Heading> {
        (o.headings().filter(|x| x.text == h.text))
            .cloned()
            .collect()
    };
    let (old, new) = (equal(was), equal(now));
    if let [one] = new.as_slice()
        && old.len() == 1
    {
        return Some(one.clone());
    }
    // Not told apart by its line, which moves.
    let by_line = format!("line {}", h.line);
    if let Some(apart) = h.apart.as_ref().filter(|a| !a.ends_with(&by_line))
        && let Some(x) = new.iter().find(|x| x.apart.as_ref() == Some(apart))
    {
        return Some(x.clone());
    }
    let nth = old.iter().position(|x| x.line == h.line)?;
    new.get(nth).filter(|_| new.len() == old.len()).cloned()
}

/// The command `create`'s arguments `a` for one item stand for, a long text shortened to its
/// first line; `name` gives an item's name for its id.
pub(super) fn command(a: &Value, name: &dyn Fn(&str) -> String) -> String {
    let s = |k: &str| a[k].as_str().map(str::to_string);
    let mut cmd = format!("tyr create {}", s("type").unwrap_or_default());
    let mut add = |flag: &str, v: &str| {
        cmd.push_str(&format!(" {flag}{}", shell_word(v)));
    };
    if let Some(f) = s("file") {
        add("", &f);
    }
    if let Some(h) = s("under") {
        add("--under ", &h);
    }
    if a["first"] == true {
        add("", "--first");
    }
    if let Some(p) = s("prose") {
        add("--prose ", &first_line(&p));
    }
    if let Some(l) = a["line"].as_u64() {
        add("--line ", &l.to_string());
    }
    if let Some(id) = s("before") {
        add("--before ", &name(&id));
    }
    if let Some(t) = s("title") {
        add("--title ", &t);
    }
    if let Some(t) = s("text") {
        add("--text ", &first_line(&t));
    }
    let list = |k: &str| -> Vec<String> {
        (a[k].as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    for x in list("fields") {
        add("-f ", &x);
    }
    for x in list("link") {
        let named = x.split_once('=').map(|(l, id)| format!("{l}={}", name(id)));
        add("-l ", &named.unwrap_or(x));
    }
    cmd
}

/// The one heading chosen, when `blocks` of a part are nothing else: its line in the file.
pub(super) fn heading_alone(part_line: u64, blocks: &[Block]) -> Option<usize> {
    match blocks {
        [b] if matches!(b.kind, BlockKind::Heading(_)) => Some(part_line as usize + b.lines.start),
        _ => None,
    }
}

/// Whether a form with typed answers is open: it says so and is shown again, so that another
/// one does not take its place. An untouched one is closed.
pub fn in_the_way() -> bool {
    if !opened_now() {
        return false;
    }
    if !typed() {
        let_go();
        return false;
    }
    let said = "This form is still open with what you typed: finish it or cancel it first";
    st().said.set(said.to_string());
    show_form(false);
    true
}

/// Open the form for a new item under the heading on `line` of the document shown (`None`:
/// at its end), once its places are read.
pub fn open_new(line: Option<usize>) {
    if let Some(why) = blocked() {
        store().toast(why, true);
        return;
    }
    if in_the_way() {
        return;
    }
    let ((project, file), head) = DRAWN.with(|d| {
        let d = d.borrow();
        let head = line.and_then(|l| d.heads.iter().find(|h| h.line == l).cloned());
        ((d.project.clone(), d.file.clone()), head)
    });
    leptos::task::spawn_local(async move {
        let read = places(&file).await;
        // Another document meanwhile, or another form.
        let shown = DRAWN.with(|d| {
            let d = d.borrow();
            d.file == file && d.project == project
        });
        if !shown || opened_now() {
            return;
        }
        let outline = match read {
            Ok(o) => o,
            Err(e) => return store().toast(e.message, true),
        };
        let under = head.as_ref().and_then(|h| {
            let of = |x: &&Heading| x.text == h.text;
            let at_line = outline.headings().filter(of).find(|x| x.line == h.line);
            // Moved by a change not drawn yet.
            let label = |x: &&Heading| x.label() == h.label;
            at_line.or_else(|| outline.headings().find(label)).cloned()
        });
        if line.is_some() && under.is_none() {
            store().toast(
                "The document changed just now: choose the heading again",
                true,
            );
            return;
        }
        let state = st();
        let_go();
        state.made.set(None);
        state.title.set(String::new());
        state.text.set(String::new());
        state.opener.set(line);
        state.new.set(Some(New::open(outline, under)));
        state.stand.set(Some(DRAWN.with(|d| {
            let d = d.borrow();
            stand(&d.heads, line, d.count)
        })));
        // Its place is in a text that is being edited: nothing is drawn there.
        request_animation_frame(|| {
            let has = |sel| doc().is_some_and(|d| d.query_selector(sel).ok().flatten().is_some());
            if opened_now() && has(".doc") && !has(".make-items") {
                let_go();
                store().toast(
                    "The new item goes into the text you are editing: finish that first",
                    true,
                );
            }
        });
    });
}

/// The places of `file` as they are on disk now.
pub(super) async fn places(file: &str) -> Result<Outline, crate::api::ApiError> {
    let args = PlacesArgs {
        file: file.to_string(),
    };
    let args = serde_json::to_value(args).unwrap_or_default();
    (crate::api::op_as(&store().project(), "places", args).await).map(|(o, _)| o)
}

/// Follow the document while the form is open: a change on disk reads its places again.
pub(super) fn follow_changes(file: String) {
    let s = store();
    let key = crate::state::doc_key(&s.project(), &file);
    let version =
        crate::effects::memo(move || s.doc_versions.with(|v| v.get(&key).copied().unwrap_or(0)));
    crate::effects::effect(move || {
        // Read, not only tracked: a memo nothing reads follows nothing.
        // At once too: the file may have changed while the form was not shown.
        let _ = version.get();
        let file = file.clone();
        leptos::task::spawn_local(async move {
            let Ok(now) = places(&file).await else { return };
            let new = st().new;
            let next = new.with_untracked(|n| {
                (n.as_ref().filter(|n| n.outline.file == now.file)).map(|n| n.follow(now))
            });
            if next.is_some() {
                new.set(next);
            }
        });
    });
}

/// The form's slot below part `k` of the document.
pub fn slot(k: usize) -> AnyView {
    let stand = st().stand;
    (move || match stand.get() == Some((k, None)) {
        true => view! { <div class="form-slot">{form_body()}</div> }.into_any(),
        false => ().into_any(),
    })
    .into_any()
}

/// The item just made takes the keyboard once it is drawn, and Cancel gives it back to the
/// button that opened the form.
pub fn settle() {
    let landed = st().landed;
    if !landed.get_untracked() {
        return;
    }
    let Some(e) = doc().and_then(|d| d.query_selector(".doc .doc-item.focused").ok().flatten())
    else {
        return;
    };
    landed.set(false);
    let _ = e.set_attribute("tabindex", "-1");
    if let Some(e) = e.dyn_ref::<web_sys::HtmlElement>() {
        let _ = e.focus();
    }
}

/// Close the form; the button that opened a new item's has the keyboard again.
pub(super) fn close_form() {
    let state = st();
    if state.new.with_untracked(Option::is_none) {
        state.form.set(false);
        forget();
        return;
    }
    let opener = state.opener.get_untracked();
    let_go();
    request_animation_frame(move || {
        let sel = match opener {
            Some(l) => format!(".doc .new-item[data-line=\"{l}\"]"),
            None => ".doc-bar .new-item".to_string(),
        };
        let e = doc().and_then(|d| d.query_selector(&sel).ok().flatten());
        if let Some(e) = e.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = e.focus();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::place::Chapter;

    /// A document of `chapters` (level, text, line, what stands under it: `t` text, else an
    /// item of that name), nothing above its first heading.
    fn outline(chapters: &[(usize, &str, usize, &[&str])]) -> Outline {
        let all: Vec<(usize, &str, usize)> = chapters.iter().map(|c| (c.0, c.1, c.2)).collect();
        let apart = told_apart(&all);
        let held = |names: &[&str]| -> Vec<Held> {
            (names.iter())
                .map(|n| match *n {
                    "t" => Held::Text,
                    n => Held::Item {
                        id: format!("id-{n}"),
                        name: n.to_string(),
                        level: Some(3),
                    },
                })
                .collect()
        };
        let mut out = vec![Chapter {
            heading: None,
            parts: Vec::new(),
        }];
        out.extend(chapters.iter().zip(apart).map(|(c, apart)| Chapter {
            heading: Some(Heading {
                text: c.1.to_string(),
                level: c.0,
                line: c.2,
                whole: format!("{} {}", "#".repeat(c.0), c.1),
                apart,
            }),
            parts: held(c.3),
        }));
        Outline {
            file: "reqs/a.md".into(),
            chapters: out,
        }
    }

    fn under(o: &Outline, line: usize) -> New {
        let h = o.headings().find(|h| h.line == line).cloned();
        New::open(o.clone(), h)
    }

    fn words(n: &New) -> Vec<String> {
        n.offered().into_iter().map(|(_, w)| w).collect()
    }

    /// <tyr-item id="4cf1ac37-2b40-4f7a-b5ad-2caae994cd28" type="unittest">
    /// Every heading of the prose, of any level and underlined too, gets a New item button
    /// named after it (equal headings told apart), always shown where no item stands in its
    /// own text; the form stands where the item will be: before the next heading, within a
    /// text or below an item, else at the document's end. Rows of a list are no items here.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_heading_gets_new_item() {
        let parts = [
            json!({"line": 1, "text": "# Doc\n\nIntro.\n\n## Limits\n\nText.\n"}),
            json!({"line": 9, "item": {"id": "i1", "type": "req"}}),
            json!({"line": 20, "text": "#### Tests\n\nOther\n---\n\n## Limits\n"}),
            json!({"line": 27, "listed": true, "item": {"id": "i2", "type": "req"}}),
            json!({"line": 27, "listed": true, "text": "# no heading: a note"}),
        ];
        let h = drawn_heads(&parts);
        let seen: Vec<(usize, &str, bool)> = h
            .iter()
            .map(|h| (h.line, h.label.as_str(), h.empty))
            .collect();
        assert_eq!(
            seen,
            [
                (1, "Doc", true),
                (5, "Limits (in Doc, line 5)", false),
                (20, "Tests", true),
                (22, "Other", true),
                (25, "Limits (in Doc, line 25)", true)
            ]
        );
        // Below the introduction, the item, the heading alone; the last at the end.
        assert_eq!(stand(&h, Some(1), 5), (0, Some(1)));
        assert_eq!(stand(&h, Some(5), 5), (1, None));
        assert_eq!(stand(&h, Some(20), 5), (2, Some(0)));
        assert_eq!(stand(&h, Some(25), 5), (4, None));
        assert_eq!(stand(&h, None, 5), (4, None));
        assert_eq!(stand(&[], None, 0), (0, None));

        let b = button(&h[1]);
        assert!(
            b.contains("aria-label=\"New item under Limits (in Doc, line 5)\""),
            "{b}"
        );
        assert!(
            b.contains("data-line=\"5\"") && !b.contains("always"),
            "{b}"
        );
        assert!(button(&h[2]).contains("new-item always"));
        // Beside the heading, not in it.
        let read = |t: &str| format!("<h2 class=\"md-h\">{}</h2>", escape(t));
        let drawn = prose_blocks(5, "## Limits\n\nText.\n", &read, &|l| {
            (l == 5).then(|| button(&h[1]))
        });
        assert!(drawn[0].contains("</h2><button"), "{}", drawn[0]);
        assert!(!drawn[1].contains("new-item"));
        // In one column on a narrow window: that rule comes after the wide one's.
        let css = include_str!("../../static/tyr.css");
        let wide = css
            .find("\n.form-slot, .nothing { grid-column: 2;")
            .unwrap();
        let narrow = css
            .find(".form-slot, .nothing { grid-column: 1; }")
            .unwrap();
        assert!(wide < narrow);
        // Reached by the keyboard, it shows; without a pointer that hovers, always.
        assert!(css.contains(".new-item:focus-visible { opacity: 1; }"));
        assert!(
            css.contains("@media (hover: none) { .md[data-part] > .new-item { opacity: 1; } }")
        );
    }

    /// <tyr-item id="094d6a72-f5b5-44de-bbaf-ff20c74ec480" type="unittest">
    /// The form offers, in the core's words, under the heading, first under it above its
    /// text and before its first item, each once; the document's end where no heading was
    /// chosen. What is sent names the heading, its line only for one of equal headings, and
    /// the command shown says the same, items by their keys.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_offered_and_sent() {
        let o = outline(&[
            (1, "Doc", 1, &["t"]),
            (2, "Limits", 5, &["t", "R-1", "t", "R-2"]),
            (2, "Empty", 30, &[]),
            (2, "Items", 34, &["R-3"]),
            (3, "Tests", 40, &[]),
            (3, "Tests", 44, &["t"]),
        ]);
        let n = under(&o, 5);
        assert_eq!(n.title(), "New item under Limits");
        assert_eq!(
            words(&n),
            [
                "under Limits, after R-2",
                "first under Limits, above its text",
                "before R-1"
            ]
        );
        assert_eq!(n.args(), json!({"file": "reqs/a.md", "under": "Limits"}));
        let at = |n: &New, k: usize| New {
            at: n.offered().into_iter().nth(k).map(|(at, _)| at),
            ..n.clone()
        };
        assert_eq!(
            at(&n, 1).args(),
            json!({"file": "reqs/a.md", "under": "Limits", "first": true})
        );
        assert_eq!(at(&n, 2).args(), json!({"before": "id-R-1"}));
        assert_eq!(words(&under(&o, 30)), ["under Empty"]);
        assert_eq!(
            words(&under(&o, 34)),
            ["under Items, after R-3", "before R-3"]
        );
        // One of two: with its line, and what tells it apart.
        let t = under(&o, 44);
        assert_eq!(t.title(), "New item under Tests (in Items, line 44)");
        assert_eq!(t.args()["line"], 44);
        let end = New::open(o.clone(), None);
        assert_eq!(end.title(), "New item");
        assert_eq!(end.args(), json!({"file": "reqs/a.md"}));
        assert!(words(&end)[0].starts_with("at the end of a.md, under Tests"));
        // The items nearest to the place: those above, the last first, then those below.
        assert_eq!(
            under(&o, 30).near(),
            (
                vec!["id-R-2".into(), "id-R-1".into(), "id-R-3".into()],
                true
            )
        );
        assert!(!under(&o, 1).near().1);

        let mut a = at(&t, 1).args();
        a["type"] = json!("req");
        a["title"] = json!("Stay dry");
        a["text"] = json!("One.\nTwo.");
        a["fields"] = json!(["key=R-4"]);
        a["link"] = json!(["refines=id-S-1"]);
        let name = |id: &str| id.trim_start_matches("id-").to_string();
        assert_eq!(
            command(&a, &name),
            "tyr create req reqs/a.md --under Tests --first --line 44 --title 'Stay dry' --text 'One.…' -f key=R-4 -l refines=S-1"
        );
        let p = json!({"type": "req", "file": "a.md", "prose": "One.", "line": 3});
        assert_eq!(
            command(&p, &name),
            "tyr create req a.md --prose One. --line 3"
        );
        // A heading chosen alone is one to put an item under.
        let b = choosable("Text.\n\n## Limits\n");
        assert_eq!(heading_alone(5, &b[1..]), Some(7));
        assert_eq!(heading_alone(5, &b), None);
        assert_eq!(heading_alone(5, &b[..1]), None);
    }

    /// <tyr-item id="1ccb12c6-5d41-4ffc-8ead-253c52f72a45" type="unittest">
    /// A form open while the file changes stays with its heading wherever that went, also
    /// one of equal headings, and with the place chosen while it is offered; once the
    /// heading is gone, no place is chosen and the document's end is offered.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_form_follows_its_heading() {
        let was = outline(&[
            (2, "Limits", 5, &["t", "R-1"]),
            (3, "Tests", 20, &[]),
            (2, "Other", 24, &[]),
            (3, "Tests", 28, &["t"]),
        ]);
        let mut n = under(&was, 5);
        n.at = Some(under_line(5, true));
        // Lines added above; its text still there, then gone.
        let moved = outline(&[(2, "Limits", 9, &["t", "R-1"]), (3, "Tests", 24, &[])]);
        let f = n.follow(moved);
        assert_eq!((f.line(), f.at), (Some(9), Some(under_line(9, true))));
        let bare = outline(&[(2, "Limits", 9, &["R-1"])]);
        assert_eq!(n.follow(bare).at, Some(under_line(9, false)));
        n.at = Some(Spot::Before("id-R-1".into()));
        let without = outline(&[(2, "Limits", 5, &["t"])]);
        assert_eq!(n.follow(without).at, Some(under_line(5, false)));
        assert_eq!(n.follow(was.clone()).at, n.at);
        // Equal headings: as many before it, or told apart alike.
        let tests = under(&was, 28);
        let shifted = outline(&[
            (2, "Limits", 5, &[]),
            (3, "Tests", 7, &[]),
            (2, "Other", 9, &[]),
            (3, "Tests", 11, &[]),
        ]);
        assert_eq!(tests.follow(shifted).line(), Some(11));
        let one_more = outline(&[
            (2, "Limits", 5, &[]),
            (3, "Tests", 7, &[]),
            (2, "New", 8, &[]),
            (3, "Tests", 9, &[]),
            (2, "Other", 10, &[]),
            (3, "Tests", 12, &[]),
        ]);
        assert_eq!(tests.follow(one_more).line(), Some(12));
        // The chapters around them change places: under the same one still.
        let swapped = outline(&[
            (2, "Other", 5, &[]),
            (3, "Tests", 7, &["t"]),
            (2, "Limits", 12, &[]),
            (3, "Tests", 15, &[]),
        ]);
        assert_eq!(tests.follow(swapped).line(), Some(7));
        // Told apart by their lines alone: the one with as many before it.
        let twins = outline(&[(2, "Tests", 5, &[]), (2, "Tests", 9, &[])]);
        let moved = outline(&[(2, "Tests", 9, &[]), (2, "Tests", 13, &[])]);
        assert_eq!(under(&twins, 9).follow(moved).line(), Some(13));
        // One of two left: which one it is cannot be said.
        let lost = tests.follow(outline(&[(3, "Tests", 7, &[])]));
        assert_eq!((lost.line(), lost.at.clone()), (None, None));
        assert_eq!(lost.gone.as_deref(), Some("Tests (in Other)"));
        assert_eq!(lost.args(), json!({}));
        assert_eq!(words(&lost), ["at the end of a.md, under Tests"]);
        // Still said, and nothing chosen for the user, at the next change; the end once
        // chosen stays.
        let next = lost.follow(was.clone());
        assert!(next.gone.is_some() && next.at.is_none());
        let end = New {
            at: Some(Spot::End),
            ..lost
        };
        assert_eq!(end.follow(was).at, Some(Spot::End));
    }
}
