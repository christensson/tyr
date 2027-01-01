//! `U` in Review: the last review made in this window is taken back (`tyr review --undo`).

use leptos::task::spawn_local;
use tyr_core::api::review::undo::{self as core, Made};

use super::*;

/// The marks that a review's answer `v` says it made.
pub fn made(v: &Value) -> Vec<Made> {
    let text = |v: &Value| v.as_str().map(str::to_string);
    (v["links"].as_array().into_iter().flatten())
        .filter_map(|l| {
            Some(Made {
                item: text(&l["item"]["id"])?,
                link_type: text(&l["type"])?,
                target: text(&l["target"]["id"])?,
                project: text(&l["target"]["project"]),
                mark: text(&l["mark"])?,
            })
        })
        .collect()
}

/// Links are about to be marked: what is called with the answer, or `None` when there are none.
/// `U` waits for it, as it would take back the review before that one.
pub fn marking() -> impl FnOnce(Option<&Value>) + 'static {
    let (st, p) = (store().in_review, store().project());
    st.sent.update_value(|n| *n += 1);
    st.back.set(None);
    move |v| {
        st.sent.update_value(|n| *n -= 1);
        let made = v.map(made).unwrap_or_default();
        if !made.is_empty() {
            st.made.update(|m| m.entry(p).or_default().push(made));
        }
    }
}

/// What is left to take back in the project shown, followed.
fn last() -> Option<Vec<Made>> {
    let p = store().project();
    (store().in_review.made).with(|m| m.get(&p)?.last().cloned())
}

/// The last review made here is taken back, where the files still hold its marks.
pub fn take_back() {
    let (s, st, p) = (store(), store().in_review, store().project());
    if !s.route.with_untracked(|r| matches!(r.persp, Persp::Review)) {
        return;
    }
    if !untrack(crate::edit::writable) {
        crate::edit::say_read_only(Some("mark-reviewed-note"));
        return;
    }
    if st.sent.get_value() > 0 {
        return s.toast(no::WRITING, false);
    }
    let Some(made) = untrack(last) else {
        return s.toast(sentence(core::NONE_LEFT), false);
    };
    st.sent.update_value(|n| *n += 1);
    st.back.set(Some((Vec::new(), 0)));
    spawn_local(async move {
        let args = json!({"undo": true, "marks": made});
        let r = api::op(&p, "review", args).await;
        st.sent.update_value(|n| *n -= 1);
        s.waited();
        let (v, at) = match r {
            Ok(r) => r,
            Err(e) => {
                st.back.set(None);
                let mut said = e.message;
                if core::for_good(&e.kind) {
                    st.made.update(|m| {
                        said = m.entry(p).or_default().given_up(&made, &said);
                    });
                }
                return s.toast(said, true);
            }
        };
        st.made
            .update(|m| m.entry(p.clone()).or_default().forget(&made));
        st.marked.update(|n| *n = n.saturating_sub(made.len()));
        s.written();
        let links: &[Value] = v["links"].as_array().map_or(&[], Vec::as_slice);
        let ids: Vec<String> = links.iter().map(link_id).collect();
        let mut said = said(links);
        let shown = shows(&p, &ids).await;
        if !shown {
            said = format!("{said}, {}", core::NOT_SHOWN);
        }
        // Not where the user chose another row meanwhile.
        if st.back.with_untracked(Option::is_some) {
            st.back
                .set((shown && s.project() == p).then_some((ids, at)));
        }
        s.toast(sentence(&said), false);
    });
}

/// What was taken back: the one link by its name, else how many.
pub fn said(links: &[Value]) -> String {
    let l = links.first().unwrap_or(&Value::Null);
    let t = name_of(&l["target"]);
    let target = match l["target"]["project"].as_str() {
        Some(p) => format!("{p}:{t}"),
        None => t,
    };
    let (ty, state) = (l["type"].as_str(), l["state"].as_str());
    let link = format!("{} {} → {target}", name_of(&l["item"]), ty.unwrap_or(""));
    core::took_back(&link, state.unwrap_or(""), links.len())
}

/// Whether the list shows one of the links `ids` of project `p`, that wait now: asked of the
/// server where it is narrowed.
async fn shows(p: &str, ids: &[String]) -> bool {
    let Some(query) = narrow::query_now() else {
        return true;
    };
    match api::read(p, "narrow", json!({"query": query})).await {
        Ok(v) => narrow::only_of(query, None, &v)
            .links
            .iter()
            .any(|l| ids.contains(l)),
        Err(_) => true,
    }
}

/// What was taken back is chosen once the list has it; no more when a list read since has not.
pub(super) fn follow(rows: List) {
    let s = store();
    let back = s.in_review.back;
    back.set(None);
    crate::effects::effect(move || {
        let Some((ids, at)) = back.get().filter(|(ids, _)| !ids.is_empty()) else {
            return;
        };
        rows.laid.track();
        s.index.track();
        if !s.index_here() {
            return;
        }
        let gone = || {
            let has = |v: &Value| {
                let mut links = v["links"].as_array().into_iter().flatten();
                links.any(|l| ids.contains(&link_id(l)))
            };
            let read = s.review_rev.get_value() >= at;
            read && !s
                .review
                .with_untracked(|v| matches!(v, Some(Ok(v)) if has(v)))
        };
        if rows.back(&ids) || gone() {
            back.set(None);
        }
    });
}

/// The button that does it, while there is something to take back.
pub(super) fn button() -> AnyView {
    let some = crate::effects::memo(|| last().is_some());
    part(move || {
        some.get().then(|| {
            view! {
                <span><button class="ghost sm" title="Take the last review made in this window back: tyr review ITEM --undo (U)"
                    on:click=move |_| {
                        take_back();
                        crate::keyboard::after(&["#review-list"]);
                    }>"Take back (U)"</button></span>
            }
            .into_any()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="28918e38-bee0-42ce-bac7-78a72a53c4ed" type="unittest">
    /// What `U` gives back to the server are the marks of the answer to `R`, a group's all, each
    /// with its link and project; an answer that marked nothing gives none. What was taken back is
    /// said of one link by its name, with the project of a target elsewhere, and of a group by its
    /// number, in the words of the terminal UI. The notice of a mark ends with the way back.
    /// <tyr-link type="verifies" target="62b86bb6-866e-44f2-9f3b-74310b0a4e30"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_marks_of_an_answer_are_kept() {
        let link = |n: u32, mark: Option<&str>| {
            json!({
                "item": {"id": format!("i{n}"), "key": format!("T-{n}")}, "type": "verifies",
                "target": {"id": "t", "key": "R-1", "project": "plant"}, "state": "suspect",
                "mark": mark,
            })
        };
        let two = json!({"links": [link(1, Some("v2:a")), link(2, Some("v2:b"))]});
        let marks = made(&two);
        assert_eq!(marks.len(), 2);
        assert_eq!(
            serde_json::to_value(&marks[1]).unwrap(),
            json!({"item": "i2", "type": "verifies", "target": "t", "project": "plant",
                "mark": "v2:b"})
        );
        assert!(made(&json!({"links": [link(1, None)]})).is_empty());
        assert!(made(&json!({"links": []})).is_empty());

        let links = two["links"].as_array().unwrap();
        assert_eq!(
            said(&links[..1]),
            "took back T-1 verifies → plant:R-1: it waits again (suspect)"
        );
        assert_eq!(said(links), "took back 2 reviews: the links wait again");
        let (t, _) = crate::edit::told(&json!({"links": &links[..1]}), "Marked reviewed", None);
        assert_eq!(t, "Marked reviewed: T-1 verifies R-1 · U takes it back");
        let (t, _) = crate::edit::told(&json!({"links": [link(1, None)]}), "Linked", None);
        assert!(!t.contains("takes it back"), "{t}");
    }

    /// <tyr-item id="5e55fc50-e39b-4043-8234-3c94788f2c32" type="unittest">
    /// Each way to mark links tells `U` of it before the write is sent and with its answer, and
    /// `U` itself is counted too: while one is on its way the next says so. The marks are kept by
    /// project, so that neither another project nor the event stream's return loses them.
    /// <tyr-link type="verifies" target="62b86bb6-866e-44f2-9f3b-74310b0a4e30"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_mark_on_its_way_is_waited_for() {
        let body = |code: &'static str, f: &str| {
            let f = &code[code.find(f).unwrap_or_else(|| panic!("no {f}"))..];
            &f[..f.find("\n}\n").or_else(|| f.find("\n    }\n")).unwrap()]
        };
        let at = |code: &str, t: &str| code.find(t).unwrap_or_else(|| panic!("no {t}"));
        let one = body(include_str!("../../edit.rs"), "pub fn mark_reviewed(");
        assert!(at(one, "review_marking()") < at(one, "write_in_form("));
        assert!(at(one, "made(r.as_ref().ok())") < at(one, "if let Err(e)"));
        let group = body(include_str!("groups.rs"), "    fn mark(self, id: &str)");
        assert!(at(group, "undo::marking()") < at(group, "write_boxed("));
        assert!(at(group, "made(r.as_ref().ok())") < at(group, "match r {"));
        let back = body(include_str!("undo.rs"), "pub fn take_back()");
        assert!(at(back, "st.sent.get_value() > 0") < at(back, "untrack(last)"));
        assert!(at(back, "*n += 1") < at(back, "spawn_local("));
        assert!(
            at(back, ".await") < at(back, "*n -= 1") && at(back, "*n -= 1") < at(back, "match r")
        );
        let clear = body(include_str!("groups.rs"), "    pub fn clear(self)");
        assert!(!clear.contains("made"));
    }
}
