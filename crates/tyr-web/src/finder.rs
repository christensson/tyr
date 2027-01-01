//! Finding an item of this project or of another one its model lists. The index holds the
//! items of the project shown, so the server searches (`POST …/ops/find`,
//! `tyr_core::api::find`): [`finder`] asks it, for any picker, and [`target_box`] is the
//! combobox over what it finds.

use crate::prelude::*;
use serde_json::json;
use tyr_core::api::ItemSummary;
use tyr_core::api::wire::{FindArgs, FindResult};

use crate::choice::{Choice, Combo, combobox};
use crate::latest::{Latest, Question};
use crate::state::store;

/// What a [`finder`] has found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// Best first; `project` is set for an item of another project.
    pub items: Vec<ItemSummary>,
    /// The hash of each as it was found.
    pub hashes: Vec<String>,
    /// How many more match.
    pub more: usize,
    /// The listed projects that are not available, so not looked in.
    pub unavailable: Vec<String>,
    /// Why there is none: what is typed names an item that can't be chosen.
    pub why: Option<String>,
    /// These are not yet the ones asked for last.
    pub busy: bool,
    /// Why nothing could be asked.
    pub failed: Option<String>,
}

impl Found {
    /// The lines under the items: how many more there are, that there is none, and where
    /// was not looked.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(e) = &self.failed {
            out.push(e.clone());
        } else if self.items.is_empty() {
            out.push(match &self.why {
                _ if self.busy => "looking…".to_string(),
                Some(why) => why.clone(),
                None => "no item matches".to_string(),
            });
        } else if self.more > 0 {
            out.push(format!("{} more: type more of it", self.more));
        }
        if !self.unavailable.is_empty() {
            out.push(format!(
                "not available, so not looked in: {}",
                self.unavailable.join(", ")
            ));
        }
        out
    }
}

/// The items `args` asks for, asked again when it changes; nothing is asked while it is
/// `None` (the picker is closed). What is typed meanwhile is asked at once and ends the
/// question before it. The items found before stay until the answer (`busy`), unless they
/// are of another kind of question (another link).
pub fn finder(args: Signal<Option<FindArgs>>) -> RwSignal<Found> {
    let found = RwSignal::new(Found::default());
    let asks = Latest::of_view();
    let last = StoredValue::new(None::<FindArgs>);
    crate::effects::effect(move || {
        let Some(a) = args.get() else {
            return asks.forget();
        };
        let other = |old: &FindArgs| {
            FindArgs {
                words: a.words.clone(),
                ..old.clone()
            } != a
        };
        if last.with_value(|l| l.as_ref().is_some_and(other)) {
            found.set(Found::default());
        }
        last.set_value(Some(a.clone()));
        found.update(|f| f.busy = true);
        asks.ask(0, Question::new(ask(a)), move |r| {
            found.try_set(match r {
                Ok(r) => Found {
                    items: r.items,
                    hashes: r.hashes,
                    more: r.more,
                    unavailable: r.unavailable,
                    why: r.why,
                    ..Found::default()
                },
                Err(e) => Found {
                    failed: Some(e.message),
                    ..Found::default()
                },
            });
        });
    });
    found
}

/// One question to the server, about the project shown; its items are remembered
/// ([`known`]).
pub async fn ask(a: FindArgs) -> Result<FindResult, crate::api::ApiError> {
    let project = store().project();
    let (r, _) = crate::api::op_as::<FindResult>(&project, "find", json!(a)).await?;
    remember(&r.items);
    Ok(r)
}

thread_local! {
    /// The items of other projects found so far: their keys, which the index lacks.
    static KNOWN: ArcRwSignal<Vec<ItemSummary>> = ArcRwSignal::new(Vec::new());
}

/// Keep what `items` of other projects are called.
pub fn remember(items: &[ItemSummary]) {
    let far: Vec<&ItemSummary> = items.iter().filter(|i| i.project.is_some()).collect();
    if far.is_empty() {
        return;
    }
    KNOWN.with(|k| {
        k.update(|k| {
            for i in far {
                match k
                    .iter_mut()
                    .find(|x| x.id == i.id && x.project == i.project)
                {
                    Some(x) => *x = i.clone(),
                    None => k.push(i.clone()),
                }
            }
        })
    });
}

/// An item as `link`, `create` and `ref` take it: its id, `PROJECT:ID` in another project.
pub fn value(i: &ItemSummary) -> String {
    match &i.project {
        Some(p) => format!("{p}:{}", i.id),
        None => i.id.clone(),
    }
}

/// Which version of each item chosen in a form the person chose: its [`value`] and its hash
/// then. The first one stays, whatever is chosen after it and however often a write is refused,
/// so that a link is recorded as reviewed only of the text it was chosen for (SW-EDIT-6).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Seen(Vec<(String, String)>);

impl Seen {
    pub fn chosen(&mut self, value: &str, hash: &str) {
        if !self.0.iter().any(|(v, _)| v == value) {
            self.0.push((value.to_string(), hash.to_string()));
        }
    }

    /// As `link` and `create` take it; empty where it is not known, such as in a draft of an
    /// earlier tyr: the link then waits for a review.
    pub fn of(&self, value: &str) -> String {
        let hash = self.0.iter().find(|(v, _)| v == value);
        hash.map_or_else(String::new, |(_, h)| h.clone())
    }
}

/// The hash of the item `id` of this project as it is now.
pub fn hash_now(id: &str) -> String {
    let hash = |i: &crate::state::Index| i.find(id).map(|r| r.hash.clone());
    store().index.with_untracked(hash).unwrap_or_default()
}

/// An item as it is named: its key, else its short id, `PROJECT:KEY` in another project.
pub fn name(i: &ItemSummary) -> String {
    let own = i.key.as_ref().unwrap_or(&i.short_id);
    match &i.project {
        Some(p) => format!("{p}:{own}"),
        None => own.clone(),
    }
}

/// The item whose [`value`] or [`name`] is `v`, if it is in this project or was found in
/// another (tracked).
pub fn known(v: &str) -> Option<ItemSummary> {
    if !v.contains(':') {
        return store().index.with(|i| {
            i.find(v).map(|r| ItemSummary {
                id: r.id.clone(),
                short_id: r.id.chars().take(8).collect(),
                key: r.key.clone(),
                item_type: r.ty.clone(),
                title: r.title.clone().unwrap_or_default(),
                file: r.file.clone(),
                line: r.line,
                end_line: 0,
                obsolete: r.obsolete,
                project: None,
            })
        });
    }
    KNOWN.with(|k| k.with(|k| k.iter().find(|i| value(i) == v || name(i) == v).cloned()))
}

/// An item as a row of the list.
fn row(i: &ItemSummary) -> Choice {
    let own = i.key.as_ref().unwrap_or(&i.short_id);
    Choice {
        value: value(i),
        shown: format!("{own} {}", i.title),
        written: None,
        group: None,
        project: i.project.clone(),
    }
}

/// The rows for `items`, the one offered `first` on top, once, with what is said of it.
fn rows_of(items: &[ItemSummary], first: Option<&First>) -> Vec<Choice> {
    let top = first.map(|f| {
        let mut r = row(&f.item);
        r.shown.push_str(&f.said);
        r
    });
    let others = items.iter().map(row);
    let others = others.filter(|r| top.as_ref().is_none_or(|t| t.value != r.value));
    top.iter().cloned().chain(others).collect()
}

/// An item offered before any that is found: what is said after its title, and its hash.
#[derive(Clone, Debug, PartialEq)]
pub struct First {
    pub item: ItemSummary,
    pub said: String,
    pub hash: String,
}

/// A combobox named `label` for choosing an item to link or refer to, here or in another
/// project: `ask` says which ([`FindArgs::words`] is what is typed), `current` is the
/// [`value`] of the one chosen, empty for none. `on_pick` gets the item with the hash it was
/// shown at.
pub fn target_box(
    label: &str,
    ask: Signal<FindArgs>,
    current: Signal<String>,
    on_pick: Callback<(ItemSummary, String)>,
) -> AnyView {
    target_box_with(label, ask, current, Signal::stored(None), on_pick)
}

/// [`target_box`] with an item offered `first` until something is typed.
pub fn target_box_with(
    label: &str,
    ask: Signal<FindArgs>,
    current: Signal<String>,
    first: Signal<Option<First>>,
    on_pick: Callback<(ItemSummary, String)>,
) -> AnyView {
    let needle = RwSignal::new(String::new());
    let open = RwSignal::new(false);
    let args = crate::effects::memo(move || {
        open.get().then(|| FindArgs {
            words: needle.get(),
            ..ask.get()
        })
    });
    let found = finder(args.into());
    let rows = crate::effects::memo(move || {
        let first = first.get().filter(|_| needle.with(|n| n.trim().is_empty()));
        found.with(|f| rows_of(&f.items, first.as_ref()))
    });
    let face = crate::effects::memo(move || known(&current.get()).as_ref().map(row));
    let notes = crate::effects::memo(move || found.with(Found::notes));
    combobox(Combo {
        label: label.to_string(),
        rows: rows.into(),
        current,
        face: face.into(),
        empty: Some("Choose an item…"),
        data_k: Some(format!("target-{label}")),
        needle,
        open,
        notes: notes.into(),
        waiting: Signal::derive(move || found.with(|f| f.busy)),
        placeholder: "Key or words",
        on_pick: Callback::new(move |c: Choice| {
            let i = found.with_untracked(|f| {
                let k = f.items.iter().position(|i| value(i) == c.value)?;
                Some((f.items[k].clone(), f.hashes.get(k)?.clone()))
            });
            // Offered first and not found by the same question: as it was when it was looked up.
            let first = || first.get_untracked().filter(|f| value(&f.item) == c.value);
            if let Some(i) = i.or_else(|| first().map(|f| (f.item, f.hash))) {
                on_pick.run(i);
            }
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="1abca0b7-ee3d-42cc-8487-5025e1acc8a2" type="unittest">
    /// Under the items found stands how many more there are, or that there is none, or why
    /// the one named is not offered, and the projects that could not be looked in. An item of another project is named and sent
    /// with its project, its row says it, and an answer to anything but the last question is
    /// dropped, while Enter waits for that one. One offered first stands on top once.
    /// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_was_found_is_said() {
        let item = |project: Option<&str>| ItemSummary {
            id: "1111aaaa-0000".into(),
            short_id: "1111aaaa".into(),
            key: Some("PRD-1".into()),
            item_type: "prd".into(),
            title: "Flow".into(),
            file: "p.md".into(),
            line: 1,
            end_line: 2,
            obsolete: false,
            project: project.map(str::to_string),
        };
        let far = item(Some("demo/pump"));
        assert_eq!(value(&far), "demo/pump:1111aaaa-0000");
        assert_eq!(name(&far), "demo/pump:PRD-1");
        assert_eq!(
            (value(&item(None)), name(&item(None))),
            ("1111aaaa-0000".into(), "PRD-1".into())
        );
        let r = row(&far);
        assert_eq!(
            (r.shown.as_str(), r.project.as_deref()),
            ("PRD-1 Flow", Some("demo/pump"))
        );

        // What the neighbour links to comes first, once, saying so.
        let near = First {
            item: far.clone(),
            said: " (as R-2)".to_string(),
            hash: "h".to_string(),
        };
        let shown = |first| -> Vec<String> {
            let rows = rows_of(&[item(None), far.clone()], first);
            rows.into_iter().map(|r| r.shown).collect()
        };
        assert_eq!(shown(Some(&near)), ["PRD-1 Flow (as R-2)", "PRD-1 Flow"]);
        assert_eq!(shown(None).len(), 2);

        let mut f = Found {
            busy: true,
            ..Found::default()
        };
        assert_eq!(f.notes(), ["looking…"]);
        f.busy = false;
        f.unavailable = vec!["demo/b".into()];
        assert_eq!(
            f.notes(),
            ["no item matches", "not available, so not looked in: demo/b"]
        );
        f.why = Some("N-2 is obsolete".into());
        assert_eq!(f.notes()[0], "N-2 is obsolete");
        f.items = vec![far];
        f.more = 7;
        f.unavailable.clear();
        assert_eq!(f.notes(), ["7 more: type more of it"]);

        let code = include_str!("finder.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        assert!(code.contains("asks.ask(0, Question::new(ask(a)), move |r| {"));
        assert!(include_str!("choice.rs").contains("if !waiting.get_untracked() ||"));
    }

    /// <tyr-item id="7088a319-a82d-4b71-86af-efb09b2c2eee" type="unittest">
    /// A form keeps the version of an item as it was when it was first chosen in it, also when it is
    /// chosen again after a change or after another item, and also over a draft; an item not chosen,
    /// or chosen in a draft of an earlier tyr, has none.
    /// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_version_chosen_first_stays() {
        let mut s = Seen::default();
        s.chosen("a", "h1");
        s.chosen("b", "k1");
        s.chosen("a", "h2");
        assert_eq!(
            (s.of("a"), s.of("b"), s.of("c")),
            ("h1".into(), "k1".into(), String::new())
        );
        let kept = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Seen>(&kept).unwrap(), s);
        // Of an earlier draft: not known, and not learned later.
        let mut old = Seen::default();
        old.chosen("a", "");
        old.chosen("a", "h2");
        assert_eq!(old.of("a"), "");
    }
}
