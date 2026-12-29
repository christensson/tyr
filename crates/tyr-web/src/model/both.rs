//! The model's text while it is edited, and what somebody else did to the file meanwhile:
//! their change is merged into the typed text where the two don't touch, else the user
//! chooses (as of an item's text, [`crate::edit::on_change`]). What was merged, or is undone by
//! Keep mine, is said until the text is saved or dropped, with the lines to compare.

use crate::prelude::*;
use serde_json::{Value, json};

use crate::edit::{Follow, dropped, on_change};

/// A change of theirs, from one text of the file to the next.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    /// Not known where nobody knows what my text started from.
    from: Option<String>,
    to: String,
    /// How many lines it changed.
    lines: usize,
}

/// Put a change after the ones before it: two in a row are one, and one taken back is none.
fn put(steps: &mut Vec<Step>, from: Option<String>, to: &str, mine: &str) {
    let mut step = Step {
        from,
        to: to.to_string(),
        lines: 0,
    };
    if let Some(last) = steps.pop_if(|s| Some(&s.to) == step.from.as_ref()) {
        step.from = last.from;
    }
    step.lines = dropped(step.from.as_deref(), mine, to);
    if step.lines > 0 {
        steps.push(step);
    }
}

fn lines(steps: &[Step]) -> usize {
    steps.iter().map(|s| s.lines).sum()
}

/// The text being edited.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    /// As it is to stand in the file: with the file's line ends, which a text box has not.
    pub text: String,
    /// The hash of the file it is to replace.
    pub base: String,
    /// The text of that file, from which the typing went on; not known of a draft that an
    /// older tyr kept.
    pub from: Option<String>,
    /// The file as it is now (its text and hash), while the user has to choose.
    pub theirs: Option<(String, String)>,
    merged: Vec<Step>,
    undone: Vec<Step>,
}

impl Edit {
    /// Begun on the file as it is.
    pub fn start(text: String, hash: String) -> Edit {
        Edit {
            from: Some(text.clone()),
            text,
            base: hash,
            ..Edit::default()
        }
    }

    /// Nothing is typed that the file has not.
    pub fn untouched(&self) -> bool {
        self.from.as_ref() == Some(&self.text)
    }

    /// The text box holds `typed` now.
    pub fn typed(&mut self, typed: &str) {
        let from = self.from.as_ref().unwrap_or(&self.text);
        self.text = tyr_core::diff::with_line_ends_of(from, typed);
    }

    /// The file holds `now`, with this `hash`.
    pub fn follow(&mut self, now: String, hash: String) {
        if hash == self.base {
            self.theirs = None;
            if self.from.is_none() {
                self.from = Some(now);
                self.typed(&tyr_core::diff::in_text_box(&self.text.clone()));
            }
            return;
        }
        let from = self.from.as_deref();
        match on_change(&self.text, from.unwrap_or(&now), from, &now, false) {
            Follow::Take => *self = Edit::start(now, hash),
            Follow::Rebase => {
                self.base = hash;
                self.theirs = None;
            }
            Follow::Merged(m) => {
                put(&mut self.merged, self.from.take(), &now, "");
                self.text = m.text;
                self.from = Some(now);
                self.base = hash;
                self.theirs = None;
            }
            Follow::Ask => self.theirs = Some((now, hash)),
        }
    }

    /// Mine over theirs.
    pub fn keep_mine(&mut self) {
        if let Some((now, hash)) = self.theirs.take() {
            put(&mut self.undone, self.from.take(), &now, &self.text);
            self.from = Some(now);
            self.base = hash;
        }
    }

    pub fn use_theirs(&mut self) {
        if let Some((now, hash)) = self.theirs.take() {
            *self = Edit::start(now, hash);
        }
    }

    /// `written` is in the file, and more was typed since.
    pub fn saved(&mut self, written: String) {
        // The file as it is now: put back by somebody else as it was, it is another one.
        self.base = tyr_core::scan::text_hash(&written);
        self.from = Some(written);
        self.theirs = None;
        self.merged.clear();
        self.undone.clear();
    }

    /// What a draft keeps beside the text: the hash, and what else is known of it, a line
    /// each.
    pub fn kept(&self) -> String {
        let steps = |s: &[Step]| -> Vec<Value> {
            (s.iter()).map(|s| json!([s.from, s.to, s.lines])).collect()
        };
        let more = json!({"from": self.from, "merged": steps(&self.merged), "undone": steps(&self.undone)});
        format!("{}\n{more}", self.base)
    }

    /// Of a draft; an older tyr's has the hash alone.
    pub fn of_draft(d: crate::drafts::Draft) -> Edit {
        let (base, more) = d.base.split_once('\n').unwrap_or((&d.base, ""));
        let more: Value = serde_json::from_str(more).unwrap_or_default();
        let text = |v: &Value| v.as_str().map(str::to_string);
        let steps = |v: &Value| {
            (v.as_array().into_iter().flatten())
                .filter_map(|s| {
                    Some(Step {
                        from: text(&s[0]),
                        to: text(&s[1])?,
                        lines: s[2].as_u64()? as usize,
                    })
                })
                .collect()
        };
        Edit {
            text: d.text,
            base: base.to_string(),
            from: text(&more["from"]),
            theirs: None,
            merged: steps(&more["merged"]),
            undone: steps(&more["undone"]),
        }
    }

    fn told(&self) -> Told {
        Told {
            asks: (self.theirs.as_ref())
                .map(|(now, _)| dropped(self.from.as_deref(), &self.text, now)),
            merged: lines(&self.merged),
            undone: lines(&self.undone),
        }
    }

    /// Their lines, by heading, as pairs of texts; a pair without the first: not known.
    fn they_changed(&self) -> Vec<(&'static str, Vec<Pair<'_>>)> {
        if let Some((now, _)) = &self.theirs {
            return vec![("They changed", vec![(self.from.as_deref(), now)])];
        }
        let both = !self.merged.is_empty() && !self.undone.is_empty();
        [
            (&self.merged, "They changed: merged"),
            (&self.undone, "They changed: Save undoes it"),
        ]
        .into_iter()
        .filter(|(s, _)| !s.is_empty())
        .map(|(s, head)| {
            let steps = s.iter().map(|s| (s.from.as_deref(), s.to.as_str()));
            (if both { head } else { "They changed" }, steps.collect())
        })
        .collect()
    }
}

/// A text before and after, the first where it is known.
type Pair<'a> = (Option<&'a str>, &'a str);

/// What is said of their changes, each with its number of lines.
#[derive(Clone, Copy, Default, PartialEq)]
struct Told {
    asks: Option<usize>,
    merged: usize,
    undone: usize,
}

fn n_lines(n: usize) -> String {
    format!("{n} line{}", if n == 1 { "" } else { "s" })
}

fn merged_says(n: usize) -> String {
    let n = n_lines(n);
    format!("Merged their change ({n}) into your text: Save writes both. ")
}

fn undone_says(n: usize) -> String {
    format!("Save undoes their change of {}. ", n_lines(n))
}

/// What the editor says of their changes, over the text: a notice for those merged or undone,
/// a banner while the user has to choose; `chosen` with whether it is mine.
pub fn notices(edit: RwSignal<Option<Edit>>, chosen: Callback<bool>) -> AnyView {
    let compare = RwSignal::new(false);
    let told =
        crate::effects::memo(move || edit.with(|e| e.as_ref().map(Edit::told).unwrap_or_default()));
    crate::effects::effect(move || {
        if told.get() == Told::default() {
            compare.set(false);
        }
    });
    let button = move || {
        view! {
            <button type="button" class="sm" aria-expanded=move || compare.get().to_string()
                on:click=move |_| compare.update(|c| *c = !*c)
                title="The lines each of you changed">{part(move || if compare.get() { "Hide compare" } else { "Compare" })}</button>
        }
        .into_any()
    };
    let said = move || {
        let t = told.get();
        if let Some(n) = t.asks {
            let drops = format!("Keep mine drops their change of {}.", n_lines(n));
            return view! {
                <div class="banner">
                    <strong>"tyr-model.yaml changed outside this window."</strong>
                    " Compare your text with theirs, then keep one. " {drops.clone()}
                    <div class="form-actions">
                        {button()}
                        <button type="button" class="sm" on:click=move |_| { chosen.run(true); } title=format!("Go on with your text over theirs; Save writes it. {drops}")>"Keep mine"</button>
                        <button type="button" class="sm" on:click=move |_| { chosen.run(false); } title="Drop yours and take theirs">"Use theirs"</button>
                    </div>
                </div>
            }
            .into_any();
        }
        // One Compare for both notices: it shows the two apart.
        let notice = |text: String, last: bool, warn: bool| {
            view! { <p class="notice both" class:warn=warn>{text}{last.then(button)}</p> }
                .into_any()
        };
        let merged = (t.merged > 0).then(|| notice(merged_says(t.merged), t.undone == 0, false));
        let undone = (t.undone > 0).then(|| notice(undone_says(t.undone), true, true));
        view! { {merged}{undone} }.into_any()
    };
    view! {
        <div role="status">{part(said)}</div>
        {part(move || compare.get().then(|| edit.with(|e| e.as_ref().map(columns))))}
    }
    .into_any()
}

/// What each side changed, in lines, side by side. Where the start isn't known one column:
/// mine compared with theirs.
fn columns(e: &Edit) -> AnyView {
    let they = e.they_changed();
    let theirs = e.theirs.as_ref().map(|(now, _)| now.as_str());
    let column = |head: &'static str, pairs: Vec<(&str, &str)>| {
        let hunks = (pairs.into_iter())
            .map(|(a, b)| crate::views::hunks_view(a, b))
            .collect_view();
        view! { <div><h4>{head}</h4><div class="lines" tabindex="0">{hunks}</div></div> }.into_any()
    };
    let unknown = they
        .iter()
        .any(|(_, s)| s.iter().any(|(from, _)| from.is_none()));
    if unknown {
        let now = theirs.or(e.from.as_deref()).unwrap_or_default();
        let one = column("Yours, compared with theirs", vec![(now, &e.text)]);
        return view! { <div class="compare one">{one}</div> }.into_any();
    }
    let they = (they.into_iter())
        .map(|(head, steps)| {
            let pairs = (steps.into_iter()).filter_map(|(a, b)| Some((a?, b)));
            column(head, pairs.collect())
        })
        .collect_view();
    // What Save writes into the file as they left it; while asked, into the one both began with.
    let mine = column(
        "You changed",
        vec![(e.from.as_deref().unwrap_or_default(), &e.text)],
    );
    view! { <div class="compare"><div>{they}</div>{mine}</div> }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafts::Draft;

    const FILE: &str = "items:\n  - name: req\n  - name: test\n    files: [rust]\n  - name: note\n";

    fn edit(mine: &str) -> Edit {
        let mut e = Edit::start(FILE.into(), "h0".into());
        e.typed(mine);
        e
    }

    fn follow(e: &mut Edit, now: &str, hash: &str) {
        e.follow(now.into(), hash.into());
    }

    /// <tyr-item id="26e1f986-4c5b-4d18-acda-4d0301478a33" type="unittest">
    /// A change of the model file while it is edited: taken in where nothing was typed, or the
    /// same; merged where the two don't touch, also a second one, said with the lines of both;
    /// asked where they touch, and Keep mine says what Save undoes until it is saved, a later
    /// change merged on top. The file put back as it was asks nothing more.
    /// <tyr-link type="verifies" target="e7e9e35f-4f97-4b39-9ea1-54efe54e0585"></tyr-link>
    /// </tyr-item>
    #[test]
    fn follows_the_file() {
        let mine = FILE.replace("req", "requirement");
        let theirs = format!("{FILE}  - name: risk\n");
        // Nothing typed, and the same typed.
        for mut e in [edit(FILE), edit(&theirs)] {
            follow(&mut e, &theirs, "h1");
            assert_eq!(e, Edit::start(theirs.clone(), "h1".into()));
            assert!(e.untouched());
        }
        // Apart: both, twice, and one of theirs taken back is no longer said.
        let mut e = edit(&mine);
        follow(&mut e, &theirs, "h1");
        assert_eq!(e.text, format!("{mine}  - name: risk\n"));
        assert_eq!((e.base.as_str(), &e.theirs), ("h1", &None));
        assert_eq!(e.told().merged, 1);
        let more = format!("{theirs}  - name: hazard\n");
        follow(&mut e, &more, "h2");
        assert_eq!(e.text, format!("{mine}  - name: risk\n  - name: hazard\n"));
        assert_eq!(e.told().merged, 2);
        let mut back = e.clone();
        follow(&mut back, FILE, "h0");
        assert_eq!((back.text.as_str(), back.told().merged), (mine.as_str(), 0));
        // The same line: nothing of mine moves, and nothing is merged while it is asked.
        let other = FILE.replace("req", "need");
        let mut e = edit(&mine);
        follow(&mut e, &other, "h1");
        assert_eq!((e.text.as_str(), e.base.as_str()), (mine.as_str(), "h0"));
        assert_eq!(e.told().asks, Some(1));
        let asked = e.clone();
        // Theirs put back.
        follow(&mut e, FILE, "h0");
        assert_eq!(e, edit(&mine));
        // Another change of theirs meanwhile: the newest is asked.
        let mut e = asked.clone();
        follow(&mut e, &format!("{other}  - name: risk\n"), "h2");
        assert_eq!(e.told().asks, Some(2));
        e.use_theirs();
        assert!(e.untouched() && e.text.ends_with("risk\n"));
        // Mine kept: what it undoes stays said, over a merge and a second choice.
        let mut e = asked;
        e.keep_mine();
        assert_eq!((e.text.as_str(), e.base.as_str()), (mine.as_str(), "h1"));
        assert!(
            e.told()
                == Told {
                    undone: 1,
                    ..Told::default()
                }
                && !e.untouched()
        );
        follow(&mut e, &format!("{other}  - name: risk\n"), "h2");
        assert_eq!(e.text, format!("{mine}  - name: risk\n"));
        assert_eq!((e.told().merged, e.told().undone), (1, 1));
        // Saved while more was typed: from the text just written, nothing left to say.
        let written = e.text.clone();
        e.typed(&format!("{written}  - name: later\n"));
        let before = e.base.clone();
        e.saved(written.clone());
        // The file put back as it was is a change of theirs, not the one already known.
        let mut back = e.clone();
        back.typed(&format!("{written}  - name: more\n"));
        back.follow(FILE.into(), before);
        assert!(
            back.told() != Told::default() && back.text != written,
            "{back:?}"
        );
        follow(&mut e, &written, "h3");
        assert!(e.told() == Told::default() && e.base == "h3" && e.text.ends_with("later\n"));
    }

    /// <tyr-item id="778fed36-1d59-4a49-a803-5432cf60084a" type="unittest">
    /// A draft of the model knows what it started from, what was merged and what Save undoes;
    /// one of an older tyr knows the hash alone, and asks when the file is another one.
    /// <tyr-link type="verifies" target="e7e9e35f-4f97-4b39-9ea1-54efe54e0585"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_draft_knows_its_start() {
        let again = |e: &Edit| {
            Edit::of_draft(Draft {
                base: e.kept(),
                text: e.text.clone(),
            })
        };
        let mine = FILE.replace("req", "requirement");
        let mut e = edit(&mine);
        assert_eq!(again(&e), e);
        follow(&mut e, &FILE.replace("req", "need"), "h1");
        // Asked anew from the same start.
        let mut asked = again(&e);
        follow(&mut asked, &FILE.replace("req", "need"), "h1");
        assert_eq!(asked, e);
        e.keep_mine();
        follow(
            &mut e,
            &format!("{}  - name: x\n", FILE.replace("req", "need")),
            "h2",
        );
        assert_eq!((e.told().merged, e.told().undone), (1, 1));
        assert_eq!(again(&e), e);
        // An older tyr's.
        let old = || {
            Edit::of_draft(Draft {
                base: "h0".into(),
                text: mine.clone(),
            })
        };
        let mut e = old();
        follow(&mut e, FILE, "h0");
        assert_eq!(e, edit(&mine));
        let mut e = old();
        follow(&mut e, &format!("{FILE}  - name: x\n"), "h1");
        assert!(e.theirs.is_some());
        e.keep_mine();
        assert_eq!(e.text, mine);
        assert!(e.told().undone > 0);
        let mut e = old();
        follow(&mut e, &mine, "h1");
        assert!(e.untouched());
    }

    /// <tyr-item id="bdc21b9a-8113-484d-9fc5-8cd5a6e7a541" type="unittest">
    /// The model keeps its line ends through the text box, which knows only LF: untouched it is
    /// what it was, typed in it differs in that line alone, and a change of theirs is merged.
    /// <tyr-link type="verifies" target="e7e9e35f-4f97-4b39-9ea1-54efe54e0585"></tyr-link>
    /// </tyr-item>
    #[test]
    fn line_ends_of_the_file_are_kept() {
        let crlf = |t: &str| t.replace('\n', "\r\n");
        let mut e = Edit::start(crlf(FILE), "h0".into());
        e.typed(FILE);
        assert!(e.untouched());
        e.typed(&FILE.replace("req", "requirement"));
        assert_eq!(e.text, crlf(&FILE.replace("req", "requirement")));
        follow(&mut e, &crlf(&format!("{FILE}  - name: risk\n")), "h1");
        let both = format!("{}  - name: risk\n", FILE.replace("req", "requirement"));
        assert_eq!(e.text, crlf(&both));
    }
}
