//! Finding an item of this project or of another one its model lists. The index holds the
//! items of the project shown, so the server searches (`POST …/ops/find`,
//! `tyr_core::api::find`): [`finder`] asks it, for any picker, and [`target_box`] is the
//! combobox over what it finds.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use tyr_core::api::ItemSummary;
use tyr_core::api::wire::{FindArgs, FindResult};

use crate::choice::{Choice, Combo, combobox};
use crate::state::store;

/// What a [`finder`] has found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// Best first; `project` is set for an item of another project.
    pub items: Vec<ItemSummary>,
    /// How many more match.
    pub more: usize,
    /// The listed projects that are not available, so not looked in.
    pub unavailable: Vec<String>,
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
            out.push(
                if self.busy {
                    "looking…"
                } else {
                    "no item matches"
                }
                .to_string(),
            );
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
/// `None` (the picker is closed). One request at a time: what is typed meanwhile is asked
/// next, and an answer to anything but the last question is dropped. The items found before
/// stay until then (`busy`), unless they are of another kind of question (another link).
pub fn finder(args: Signal<Option<FindArgs>>) -> RwSignal<Found> {
    let found = RwSignal::new(Found::default());
    let asking = StoredValue::new(false);
    let last = StoredValue::new(None::<FindArgs>);
    crate::effects::effect(move || {
        let Some(a) = args.get() else { return };
        let other = |old: &FindArgs| {
            FindArgs {
                words: a.words.clone(),
                ..old.clone()
            } != a
        };
        if last.with_value(|l| l.as_ref().is_some_and(other)) {
            found.set(Found::default());
        }
        last.set_value(Some(a));
        found.update(|f| f.busy = true);
        if asking.get_value() {
            return;
        }
        asking.set_value(true);
        spawn_local(async move {
            while let Some(Some(a)) = last.try_get_value() {
                let r = ask(a.clone()).await;
                if last.try_with_value(|l| l.as_ref() == Some(&a)) == Some(false) {
                    continue;
                }
                let now = match r {
                    Ok(r) => Found {
                        items: r.items,
                        more: r.more,
                        unavailable: r.unavailable,
                        ..Found::default()
                    },
                    Err(e) => Found {
                        failed: Some(e.message),
                        ..Found::default()
                    },
                };
                found.try_set(now);
                break;
            }
            asking.try_set_value(false);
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
fn rows_of(items: &[ItemSummary], first: Option<&(ItemSummary, String)>) -> Vec<Choice> {
    let top = first.map(|(i, said)| {
        let mut r = row(i);
        r.shown.push_str(said);
        r
    });
    let others = items.iter().map(row);
    let others = others.filter(|r| top.as_ref().is_none_or(|t| t.value != r.value));
    top.iter().cloned().chain(others).collect()
}

/// A combobox named `label` for choosing an item to link or refer to, here or in another
/// project: `ask` says which ([`FindArgs::words`] is what is typed), `current` is the
/// [`value`] of the one chosen, empty for none.
pub fn target_box(
    label: &str,
    ask: Signal<FindArgs>,
    current: Signal<String>,
    on_pick: Callback<ItemSummary>,
) -> AnyView {
    target_box_with(label, ask, current, Signal::stored(None), on_pick)
}

/// [`target_box`] with an item offered `first` until something is typed, and what is said
/// after its title.
pub fn target_box_with(
    label: &str,
    ask: Signal<FindArgs>,
    current: Signal<String>,
    first: Signal<Option<(ItemSummary, String)>>,
    on_pick: Callback<ItemSummary>,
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
            let i = found.with_untracked(|f| f.items.iter().find(|i| value(i) == c.value).cloned());
            let first = || first.get_untracked().map(|(i, _)| i);
            if let Some(i) = i.or_else(|| first().filter(|i| value(i) == c.value)) {
                on_pick.run(i);
            }
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="1abca0b7-ee3d-42cc-8487-5025e1acc8a2" type="unittest">
    /// Under the items found stands how many more there are, or that there is none, and the
    /// projects that could not be looked in. An item of another project is named and sent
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
        let near = (far.clone(), " (as R-2)".to_string());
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
        f.items = vec![far];
        f.more = 7;
        f.unavailable.clear();
        assert_eq!(f.notes(), ["7 more: type more of it"]);

        let code = include_str!("finder.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let answer = &code[code.find("let r = ask(a.clone()).await;").unwrap()..];
        assert!(answer.find("continue;").unwrap() < answer.find("found.try_set(now);").unwrap());
        assert!(include_str!("choice.rs").contains("if !waiting.get_untracked() ||"));
    }
}
