//! Turn back into text (`delete` with `keep_text`): the tags, fields and links of items go,
//! their text stays. What goes with them is asked about first, in the core's words, and only
//! the version asked about is turned back.

use super::*;
use crate::edit::write;
use crate::latest::{Latest, Question};
use tyr_core::api::delete::TURN_BACK;

thread_local! {
    /// The items made on this page, with the hash each had right after: turned back while it
    /// is still that, only what making it wrote goes.
    static MADE: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// Their hashes on their way, and what the bar asked.
    static NOTES: Latest = Latest::default();
    static ASKS: Latest = Latest::default();
}

/// What turning items back would drop.
#[derive(Clone, Default)]
struct Look {
    hashes: Vec<Value>,
    says: Vec<String>,
}

/// What `ops/deleting` is asked of the item `id`.
pub fn looked_at(id: &str) -> Value {
    let made = MADE.with_borrow(|m| m.iter().find(|(i, _)| i == id).map(|(_, h)| h.clone()));
    json!({"item": id, "keep_text": true, "made": made})
}

/// The question over what `says` goes.
pub fn question(says: &[String]) -> String {
    const NAMED: usize = 5;
    let mut said = says[..says.len().min(NAMED)].to_vec();
    if says.len() > NAMED {
        let more = crate::shell::counted(says.len() - NAMED, "more item", "more items");
        said.push(format!("Fields or links of {more} go."));
    }
    said.push(TURN_BACK.to_string());
    said.join(" ")
}

/// What an answer of `ops/deleting` says.
pub fn says(v: &Value) -> Vec<String> {
    let says = v["says"].as_array().into_iter().flatten();
    says.filter_map(|s| s["text"].as_str().map(str::to_string))
        .collect()
}

/// Looks at each of `items`, by id and name; of several, what goes is said by name.
fn look(items: Vec<(String, String)>) -> Question<Result<Look, crate::api::ApiError>> {
    let project = store().project();
    Question::new(async move {
        let mut look = Look::default();
        for (id, name) in &items {
            let v = crate::api::read(&project, "deleting", looked_at(id)).await?;
            look.says
                .extend(says(&v).into_iter().map(|s| match items.len() {
                    1 => s,
                    _ => format!("{name}: {s}"),
                }));
            look.hashes.push(v["hash"].clone());
        }
        Ok(look)
    })
}

/// The items `ids` were just made of a text: their hashes are kept. Until they are here, what
/// goes is asked about.
pub(super) fn made(ids: &[String]) {
    let items: Vec<_> = ids.iter().map(|i| (i.clone(), String::new())).collect();
    let ids = ids.to_vec();
    NOTES.with(Clone::clone).ask(0, look(items), move |r| {
        let Ok(look) = r else { return };
        let hashes = look.hashes.iter().filter_map(|h| h.as_str());
        let now = ids.into_iter().zip(hashes.map(str::to_string));
        MADE.with_borrow_mut(|m| m.extend(now));
    });
}

/// The bar's button that turns the items just made back, or its question.
pub(super) fn button(m: Made) -> AnyView {
    let asking = RwSignal::new(false);
    let looked = StoredValue::new(Look::default());
    let several = m.ids.len() > 1;
    let m = StoredValue::new(m);
    let go = Callback::new(move |()| {
        let ids = m.with_value(|m| m.ids.clone());
        turn_back(ids, looked.with_value(|l| l.hashes.clone()));
    });
    let ask = move |ev: web_sys::MouseEvent| {
        let around = crate::shell::around(&ev, ".choose-bar");
        let items = m.with_value(|m| m.ids.iter().cloned().zip(m.names.clone()).collect());
        ASKS.with(Clone::clone)
            .ask(0, look(items), move |r| match r {
                Err(e) => store().toast(e.message, true),
                // The bar went meanwhile.
                Ok(_) if looked.is_disposed() => {}
                Ok(l) => {
                    let nothing = l.says.is_empty();
                    looked.set_value(l);
                    match nothing {
                        true => go.run(()),
                        false => {
                            asking.set(true);
                            crate::keyboard::within(around, "[data-keep]");
                        }
                    }
                }
            });
    };
    crate::effects::part(move || match asking.get() {
        true => {
            let ask = looked.with_value(|l| question(&l.says));
            crate::edit::confirm_view(ask, "Turn back", asking, "[data-ask='back']", go)
        }
        false => view! {
            <button class="sm" data-ask="back" title="Take their tags off again: the text stays as it is (tyr delete --keep-text)"
                on:click=ask>{icon(Icon::Undo)}{if several { "Turn them back into text" } else { "Turn back into text" }}</button>
        }
        .into_any(),
    })
    .into_any()
}

/// `delete` with `keep_text` of the items `ids` as they were at `hashes`.
pub fn turn_back(ids: Vec<String>, hashes: Vec<Value>) {
    let gone = ids.clone();
    write(
        "delete",
        json!({"items": ids, "keep_text": true, "expected": hashes}),
        "Turned back into text",
        move |r| {
            if r.is_ok() {
                // The bar after a make offers only the items still made.
                st().made.try_update(|m| {
                    if let Some(x) = m {
                        let keep: Vec<bool> = x.ids.iter().map(|i| !gone.contains(i)).collect();
                        let mut k = keep.iter();
                        x.ids.retain(|_| *k.next().unwrap_or(&false));
                        let mut k = keep.iter();
                        x.names.retain(|_| *k.next().unwrap_or(&false));
                        if x.ids.is_empty() {
                            *m = None;
                        }
                    }
                });
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="724c79ec-7576-49d8-9109-a55300a658e7" type="unittest">
    /// Turning items back into text asks in the core's words what goes, of many items the first five
    /// and how many more; an item made on this page is looked at with the hash it had then, another
    /// without one.
    /// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_goes_is_asked_about() {
        let v = json!({"hash": "h", "says": [{"text": "Owner and Status go, and 1 link.", "warns": true}]});
        assert_eq!(
            question(&says(&v)),
            "Owner and Status go, and 1 link. Turn back into text?"
        );
        assert!(says(&json!({"hash": "h", "says": []})).is_empty());
        let many: Vec<String> = (1..=7).map(|n| format!("R-{n}: Owner goes.")).collect();
        let q = question(&many);
        assert!(q.contains("R-5: ") && !q.contains("R-6: "), "{q}");
        assert!(
            q.ends_with("Fields or links of 2 more items go. Turn back into text?"),
            "{q}"
        );
        MADE.with_borrow_mut(|m| m.push(("i1".into(), "h1".into())));
        assert_eq!(
            looked_at("i1"),
            json!({"item": "i1", "keep_text": true, "made": "h1"})
        );
        assert_eq!(looked_at("i2")["made"], Value::Null);
    }
}
