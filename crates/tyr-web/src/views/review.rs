//! Review: the links whose target changed since they were reviewed, and what marks them.

use tyr_core::api::review::card::Judged;

use super::*;
use crate::effects::{part, words};
use crate::latest::Question;

pub(super) mod card;
pub(super) mod groups;
pub(super) mod narrow;
pub(super) mod no;
mod reworded;
pub(super) mod rows;
pub(super) mod undo;
pub mod when;

pub use groups::InReview;
pub use narrow::{open as show_only, show_all};
pub use no::press_no;
use rows::{List, Rows};
pub use undo::{marking as review_marking, take_back};

/// What tells link `l` of the list from every other: its item, type and target.
pub fn link_id(l: &Value) -> String {
    format!("{} {} {}", l["item"]["id"], l["type"], l["target"]["id"])
}

/// What the cards show of link `l` itself: not where its items stand, which other edits of
/// their files move.
pub fn as_drawn(l: &Value) -> Value {
    let mut l = l.clone();
    for side in ["item", "target"] {
        if let Some(o) = l[side].as_object_mut() {
            o.retain(|k, _| !matches!(k.as_str(), "file" | "line" | "end_line"));
        }
    }
    l
}

/// The links to review (`list`, as `review --list` answers) without those called `marked`
/// ([`link_id`]), just marked reviewed or removed; `None` when none of them is listed.
pub fn without_links(list: &Value, marked: &[String]) -> Option<Value> {
    let links = list["links"].as_array()?;
    let gone: std::collections::HashMap<&str, ()> =
        marked.iter().map(|m| (m.as_str(), ())).collect();
    let left: Vec<Value> = (links.iter())
        .filter(|l| !gone.contains_key(link_id(l).as_str()))
        .cloned()
        .collect();
    if left.len() == links.len() {
        return None;
    }
    let mut out = list.clone();
    out["links"] = left.into();
    Some(out)
}

/// The target of link `l` as `tyr review --to` takes it: its id, with its project for one
/// of another project.
pub fn target_of(l: &Value) -> String {
    let id = l["target"]["id"].as_str().unwrap_or("");
    match l["target"]["project"].as_str() {
        Some(p) => format!("{p}:{id}"),
        None => id.to_string(),
    }
}

/// The write that marks link `l` reviewed for its target as it was read, at `hash`, and its own
/// item as it was read with that (`item_read`).
pub fn to_mark(l: &Value, (hash, item_read): &(String, String)) -> Value {
    json!({"items": [l["item"]["id"]], "to": target_of(l), "link": l["type"], "expected": hash,
        "expected_item": item_read, "reviewed_version": false})
}

/// The diff of link `l`'s target since its review, whose target was read at `hash` before:
/// an answer is shown only for the hash it was asked after, so what is shown is never older
/// than what is marked.
pub fn diff_args(l: &Value, hash: Option<&str>) -> Value {
    let mut a = json!({"item": l["target"]["id"].as_str().unwrap_or("")});
    if let Some(c) = l["reviewed_version"]["id"].as_str() {
        a["base"] = json!(c);
    }
    if let Some(h) = hash {
        a["read"] = json!(h);
    }
    a
}

/// What is asked of link `l` with its target: what is shown beside the item and the change
/// ([`Judged`]), read at once, with the hash that is marked.
pub fn judged_read(l: &Value) -> Value {
    json!({"item": l["item"]["id"], "link": l["type"], "target": target_of(l)})
}

/// What link `l`, as shown, may be marked with: the hash of its target as it is drawn, and what
/// was read of its own item with that. `None` while it is not. `drawn` are the arguments of the diff on the screen ([`diff_args`]): one of
/// another link, or of an older text, does not count. Where no change can be shown, the target
/// drawn is the one read with the link's hash.
pub fn hash_to_mark(l: &Value, drawn: Option<&Value>) -> Option<(String, String)> {
    let (read, item) = (l["read"].as_str()?, l["item_read"].as_str()?);
    (no_diff_why(l).is_some() || drawn == Some(&diff_args(l, Some(read))))
        .then(|| (read.to_string(), item.to_string()))
}

/// Link `l` as its `judged` answer, at `revision`, has its target and its own item.
fn read_as(l: &Value, hash: &str, item_read: &str, revision: u64) -> reworded::Read {
    let id = |v: &Value| v["id"].as_str().unwrap_or_default().to_string();
    let own = l["target"]["project"].is_null();
    reworded::Read {
        link: link_id(l),
        target: if own { id(&l["target"]) } else { String::new() },
        item: id(&l["item"]),
        hash: hash.to_string(),
        item_read: item_read.to_string(),
        revision,
    }
}

/// The read that looks up the version link `l` (as `review --list` gives it, without
/// versions) was reviewed against: the link alone, with its version. `None` for a link
/// that is not suspect, or whose target's history cannot be read.
pub fn version_read(l: &Value) -> Option<Value> {
    if l["state"] != "suspect" || l["history"] != true {
        return None;
    }
    l["target"]["id"].as_str()?;
    Some(json!({"list": true, "items": [l["item"]["id"]], "to": target_of(l), "link": l["type"]}))
}

/// Link `l` with the `reviewed_version` and `history` that `answer` (to its
/// [`version_read`]) gives the same link; `l` as it is when the answer does not list it.
pub fn with_version(l: &Value, answer: &Value) -> Value {
    let same = |a: &Value| {
        a["item"]["id"] == l["item"]["id"]
            && a["type"] == l["type"]
            && a["target"]["id"] == l["target"]["id"]
    };
    let Some(a) = (answer["links"].as_array().into_iter().flatten()).find(|a| same(a)) else {
        return l.clone();
    };
    let mut out = l.clone();
    out["reviewed_version"] = a["reviewed_version"].clone();
    out["history"] = a["history"].clone();
    out
}

/// What waits for review in another project, as `review --list` gives it in `elsewhere`:
/// the line the Review list shows, the command that lists it there (the link's title), and
/// where the link goes, to that project's Review with the first link chosen; none when the
/// project is not served.
#[derive(Debug, Clone, PartialEq)]
pub struct Elsewhere {
    pub text: String,
    pub command: String,
    pub to: Option<(crate::state::Route, Pick)>,
}

/// The lines for `elsewhere` of the list `v`, in its order, each project by its name.
pub fn elsewhere(v: &Value, served: &[ServedProject]) -> Vec<Elsewhere> {
    let entries = v["elsewhere"].as_array().cloned().unwrap_or_default();
    entries
        .iter()
        .map(|e| {
            let id = e["project"].as_str().unwrap_or("");
            let name = e["name"].as_str().unwrap_or(id);
            let n = e["links"].as_array().map_or(0, Vec::len);
            let text = format!("{}.", tyr_core::api::review::waiting(n, name));
            let first = &e["links"][0];
            let to = served
                .iter()
                .any(|p| p.id == id && p.unavailable.is_none())
                .then(|| {
                    let pick = Pick::Link {
                        item: first["item"]["id"].as_str().unwrap_or("").to_string(),
                        link_type: first["type"].as_str().unwrap_or("").to_string(),
                        target: first["target"]["id"].as_str().unwrap_or("").to_string(),
                    };
                    (review_at(id, name_of(&first["item"])), pick)
                });
            Elsewhere {
                text,
                command: (e["command"].as_str())
                    .unwrap_or(tyr_core::shell::NO_COMMAND)
                    .to_string(),
                to,
            }
        })
        .collect()
}

/// Whether `name` (`PROJECT:KEY`) names `item`, one of another project.
fn named_there(item: &Value, name: &str) -> bool {
    item["project"]
        .as_str()
        .is_some_and(|p| name == format!("{p}:{}", name_of(item)))
}

/// Whether the item of `row` still has a link of type `ty` to `to`: an item's id, or
/// `PROJECT:NAME` for one of another project, whose name the row does not hold.
pub fn has_link(row: &Row, ty: &str, to: &str) -> bool {
    (row.links.iter()).any(|l| {
        let there = l.project.as_deref();
        l.ty == ty
            && (l.target == to
                || there.is_some_and(|p| to.strip_prefix(p).is_some_and(|k| k.starts_with(':'))))
    })
}

/// Review in `project` with `item` focused.
pub(crate) fn review_at(project: &str, item: String) -> crate::state::Route {
    crate::state::Route {
        project: project.to_string(),
        persp: Persp::Review,
        item: Some(item),
        file: None,
        q: None,
        view: None,
        sort: None,
        base: None,
    }
}

/// Where link `l` of item `this` (both as `show` gives them, the item shown in project
/// `here`) is reviewed, when it has a review state: Review in the project the link is
/// written in, the item it is written in focused and the link chosen. None without a
/// state, or when that project is not served or not available (`served`: the ids of those that are).
pub fn review_place(
    this: &Value,
    l: &Value,
    served: &[String],
    here: &str,
) -> Option<(crate::state::Route, Pick)> {
    l["review"].as_str()?;
    let (project, item, target) = if l["outgoing"] != false {
        (this["project"].as_str(), this, &l["item"])
    } else {
        (l["item"]["project"].as_str(), &l["item"], this)
    };
    let project = project.unwrap_or(here);
    if project != here && !served.iter().any(|p| p == project) {
        return None;
    }
    let pick = Pick::Link {
        item: item["id"].as_str().unwrap_or("").to_string(),
        link_type: l["type"].as_str().unwrap_or("").to_string(),
        target: target["id"].as_str().unwrap_or("").to_string(),
    };
    Some((review_at(project, name_of(item)), pick))
}

/// The Review list's lines for what waits for review in other projects, each with a link
/// to that project's Review.
fn elsewhere_view(v: &Value) -> AnyView {
    let s = store();
    let served = s
        .hello
        .with_untracked(|h| h.as_ref().map(|h| h.projects.clone()).unwrap_or_default());
    elsewhere(v, &served)
        .into_iter()
        .map(|e| {
            let go = e.to.map(|(to, pick)| {
                let href = to.url();
                view! {
                    <a href=href title=e.command.clone() on:click=move |ev| {
                        if crate::shell::opens_elsewhere(&ev) { return; }
                        ev.prevent_default();
                        s.pick.set(Some(pick.clone()));
                        s.go(to.clone());
                    }>"Review there →"</a>
                }
            });
            view! { <p class="review-elsewhere muted">{icon(Icon::External)}<span>{e.text}</span>{go}</p> }
        })
        .collect_view()
        .into_any()
}

/// The Review list's intro: how to mark a link reviewed, with its key only where it can
/// be (a read-only project says why in the card instead).
pub(crate) fn review_intro(writable: bool) -> &'static str {
    if writable {
        "A link becomes suspect when its target changes. Read both items and the change, then mark it reviewed (R). Agents' changes to requirements show up here first."
    } else {
        "A link becomes suspect when its target changes. Read both items and the change, then mark it reviewed. Agents' changes to requirements show up here first."
    }
}

pub(super) fn review() -> AnyView {
    let s = store();
    // Read with the project, also for the count in the top bar: not again here.
    let list = s.review;
    let chosen = RwSignal::new(None::<Value>);
    // Moves when what is shown of the chosen link was found changed as it was to be marked.
    let again = RwSignal::new(0u32);
    let found = groups::Found::new(again);
    let kept = s.in_review;
    narrow::follow();
    // The list in its rows, once for all that follows it; `None` while there is none.
    let laid = crate::effects::memo(move || {
        list.with(|v| match v {
            Some(Ok(v)) => Some(std::sync::Arc::new(found.groups.with(|f| {
                kept.open.with(|open| {
                    (kept.only).with(|only| {
                        Rows::of(v, f.as_ref(), open, only.as_ref().map(|o| &o.links[..]))
                    })
                })
            }))),
            _ => None,
        })
    });
    let rows = List::new(laid, chosen);
    // Neither a link nor a group, ready to be marked.
    let none = move || {
        kept.small.set(None);
        chosen.set(None);
    };
    // A link an agent pointed at: chosen once the list is read.
    crate::effects::effect(move || {
        let Some(Pick::Link {
            item,
            link_type,
            target,
        }) = s.pick.get()
        else {
            return;
        };
        // Another project's items and list, just after a switch: wait for this one's.
        s.index.track();
        if !s.index_here() {
            return none();
        }
        let v = match list.get() {
            Some(Ok(v)) => v,
            // Not to be chosen the next time Review opens.
            Some(Err(_)) => return s.pick.set(None),
            None => return,
        };
        // Read tracked: the list of a change may come before its items, which may hold
        // the names pointed at.
        let id = |n: &str| {
            s.index
                .with(|i| i.find(n).map_or_else(|| n.to_string(), |r| r.id.clone()))
        };
        let (from, to) = (id(&item), id(&target));
        let found = v["links"].as_array().and_then(|ls| {
            ls.iter()
                .find(|l| {
                    l["item"]["id"] == from.as_str()
                        && l["type"] == link_type.as_str()
                        && (l["target"]["id"] == to.as_str() || named_there(&l["target"], &target))
                })
                .cloned()
        });
        // Not found while the items are behind the project, or the list behind the items:
        // wait for them.
        let at = s.index.with(|i| i.revision);
        let behind = s.served().is_some_and(|p| at < p.revision) || s.review_rev.get_value() < at;
        if found.is_none() && behind {
            // No other link meanwhile, ready to be marked.
            return none();
        }
        // One that the list leaves out: all are shown.
        if let Some(l) = &found
            && laid.with_untracked(|r| r.as_ref().is_some_and(|r| r.place(&link_id(l)).is_none()))
            && kept.only.with_untracked(Option::is_some)
        {
            kept.narrow(None);
        }
        s.pick.set(None);
        match found {
            // Its group is opened for it, now or once it is found.
            Some(l) => rows.reveal(&link_id(&l)),
            // The item in Browse, not another link ready to be marked.
            None => {
                let there = s.index.with_untracked(|i| {
                    (i.find(&item)).is_some_and(|r| has_link(r, &link_type, &to))
                });
                let name = |n: &String| {
                    (s.index).with_untracked(|i| i.find(n).map_or_else(|| n.clone(), Row::name))
                };
                let mut r = review_at(&s.project(), name(&item));
                r.persp = Persp::Browse;
                s.go_replace(r);
                let link = format!("{} {link_type} → {}", name(&item), name(&target));
                s.toast(tyr_core::api::review::not_waiting(&link, there), false);
            }
        }
    });
    // No row chosen yet as the address's item waits for the project's items.
    let waiting = Signal::derive(move || {
        chosen.with(Option::is_none)
            && kept.small.with(Option::is_none)
            && matches!(focus(), Focus::Pending(_))
    });
    rows.settle();
    undo::follow(rows);
    let chosen_id = crate::effects::memo(move || chosen.with(|c| c.as_ref().map(link_id)));
    // The link as the cards draw it: not drawn again as an edit above its items moves them.
    let drawn = crate::effects::memo(move || chosen.with(|c| c.as_ref().map(as_drawn)));
    steps_list(Persp::Review, move |down| rows.step(down).is_some());
    ROWS.set(Some(rows));
    on_cleanup(|| ROWS.set(None));
    // Moves when the target changed (its hash, or its file), not for every change to the
    // project, such as the write marking a link. A target the project's items do not hold
    // follows every change.
    let keyed = crate::effects::memo(move || {
        let Some(t) = chosen.with(|c| {
            c.as_ref()
                .and_then(|l| l["target"]["id"].as_str().map(str::to_string))
        }) else {
            return String::new();
        };
        s.index.with(|i| diff_key(i.find(&t), s.rev.get()))
    });
    let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    // What is shown of the chosen link beside its item and what changed, again with every
    // change of the project (a link to the target reviewed, code edited): its target, whose hash
    // is what is marked reviewed, and all else of the same state. The diff is asked for with
    // that hash, so that a change made before it is read is refused, never missed.
    type Read = (Value, Result<Judged, String>);
    let judged = RwSignal::new(None::<Read>);
    let asked = crate::effects::memo(move || chosen.with(|c| c.as_ref().map(judged_read)));
    let looks = crate::latest::Latest::of_view();
    // Whether another changed it since it was chosen: the next `R` says so.
    let watch = StoredValue::new(reworded::Watch::default());
    crate::effects::effect(move || {
        let (of, ..) = (project.get(), s.rev.get(), again.get());
        let Some(a) = asked.get() else {
            looks.forget();
            return judged.set(None);
        };
        let args = a.clone();
        let question = Question::new(async move { api::op(&of, "judged", args).await });
        looks.ask(0, question, move |r| {
            let r = r.map_err(|e| e.message);
            let not = || "The server's answer cannot be read: load the page again".to_string();
            let r = r.and_then(|(v, at)| Ok((card::judged_of(&v).ok_or_else(not)?, at)));
            if let (Ok((j, at)), Some(l)) = (&r, chosen.get_untracked()) {
                let now = read_as(&l, &j.hash, &j.item_read, *at);
                let shown = s.rev.get_untracked();
                if watch.try_update_value(|w| w.read(now, shown)) != Some(true) {
                    // What is on the screen stays what `R` marks, which the server refuses.
                    return s.unheard();
                }
            }
            judged.set(Some((a, r.map(|(j, _)| j))));
        });
    });
    let judged = crate::effects::memo(move || {
        let a = asked.get();
        judged.with(|j| j.as_ref().filter(|(of, _)| Some(of) == a.as_ref()).cloned())
    });
    // The version the chosen link was reviewed against, which the list leaves out, looked up
    // again when its target changed or a commit was made. Not a resource, which would read the
    // link chosen next only once this one is answered.
    let version = crate::effects::memo(move || chosen.with(|c| c.as_ref().and_then(version_read)));
    let looked = RwSignal::new(None::<(Value, Result<Value, api::ApiError>)>);
    let versions = crate::latest::Latest::of_view();
    crate::effects::effect(move || {
        let _ = (project.get(), keyed.get(), s.vcs_rev.get(), again.get());
        let v = version.get();
        versions.read(0, "review", v.clone(), move |r| {
            looked.set(v.map(|v| (v, r)))
        });
    });
    // The chosen link with its version once looked up, and its target's hash (`read`):
    // `None` until both are read. A lookup that failed leaves it without a version.
    let shown = crate::effects::memo(move || {
        let mut l = chosen.get()?;
        if let Some(v) = version.get() {
            looked.with(|a| {
                let (_, r) = a.as_ref().filter(|(of, _)| *of == v)?;
                match r {
                    Ok(v) => l = with_version(&l, v),
                    Err(e) => l["lookup_error"] = json!(e.message),
                }
                Some(())
            })?;
        }
        judged.with(|j| match j.as_ref()? {
            (_, Ok(j)) => {
                l["read"] = json!(j.hash);
                l["item_read"] = json!(j.item_read);
                Some(())
            }
            (_, Err(e)) => {
                l["read_error"] = json!(e);
                Some(())
            }
        })?;
        Some(l)
    });
    let has_chosen = crate::effects::memo(move || chosen.with(Option::is_some));
    let finding = crate::effects::memo(move || has_chosen.get() && shown.with(Option::is_none));
    let error = move |name: &'static str| {
        crate::effects::memo(move || {
            shown.with(|v| (v.as_ref()).and_then(|v| v[name].as_str().map(str::to_string)))
        })
    };
    // Why the version could not be looked up, said in place of a reason; why the target could
    // not be read: nothing of it is shown, or marked.
    let (failed, unread) = (error("lookup_error"), error("read_error"));
    // The target below its diff `d`, or whole without one: as it was read with the hash.
    let target = move |d: Value| {
        part(move || {
            let l = drawn.get()?;
            judged.with(|j| match j {
                Some((_, Ok(j))) => Some(card::target_whole(&l, j, &d)),
                _ => None,
            })
        })
    };
    // The diff on the screen, by the arguments it was read with.
    let compared = RwSignal::new(None::<Value>);
    let below = move |a: &Value, d: &Value| {
        // Drawn now: what `R` may mark.
        compared.set(Some(a.clone()));
        let same = !d.is_null() && no_change(d);
        let said = same.then(|| view! { <p class="muted">"No change since the review."</p> });
        let rest = target(d.clone());
        Some(view! { {said}{rest} }.into_any())
    };
    // Why no change can be shown, with the target then shown as it is now: the TUI's words
    // (`no_diff_reason`), not a diff's error.
    let why = crate::effects::memo(move || shown.with(|l| l.as_ref().and_then(no_diff_why)));
    // A memo: the same link read again from the list is not compared again.
    // Compared again when the target's hash moved: the arguments hold it.
    let args = crate::effects::memo(move || {
        shown.with(|l| l.as_ref().map(|l| diff_args(l, l["read"].as_str())))
    });
    let hash_shown = move || {
        untrack(|| {
            let l = shown.get()?;
            compared.with(|c| hash_to_mark(&l, c.as_ref()))
        })
    };
    // The link that a write is on its way about; another one may be answered meanwhile.
    let writing = RwSignal::new(None::<String>);
    let busy =
        crate::effects::memo(move || writing.with(|w| w.is_some() && chosen_id.with(|c| c == w)));
    // Read again after a failure, whether or not anything changed: `r`, a stream back.
    crate::effects::effect(move || {
        s.index.track();
        if untrack(|| unread.with(Option::is_some)) {
            again.update(|n| *n += 1);
        }
    });
    let no = no::No::new(chosen, writing, rows);
    let group = groups::Card::new(rows, found, writing, again);
    // Each card starts at its top for another link.
    Effect::new(move |was: Option<Option<String>>| {
        let now = chosen_id.get();
        if was.is_some_and(|w| w != now) {
            for b in crate::keyboard::all_drawn(".rcard-body") {
                if b.scroll_top() != 0 {
                    b.set_scroll_top(0);
                }
            }
        }
        now
    });
    rows.follow();
    // Where in the list what is chosen stands.
    let place = move || {
        let at = rows.at();
        let said = laid.with(|l| l.as_ref()?.stands(at.as_ref()?))?;
        Some(view! { <span>{said}</span> }.into_any())
    };
    let heading = move || {
        let (n, all) = laid.with(|l| l.as_ref().map_or((0, 0), |l| (l.links.len(), l.all)));
        kept.only.with(|o| match (o, all) {
            (Some(o), _) => tyr_core::api::review::narrow::heading(n, all, &o.words),
            (None, 1) => "1 link to review".to_string(),
            _ => format!("{n} links to review"),
        })
    };
    let marked = move || {
        let n = kept.marked.get();
        (n > 0).then(|| view! { <span>{format!("{n} marked since you started")}</span> }.into_any())
    };
    let some = |v: &Value| v["links"].as_array().map_or(0, Vec::len);
    let links = crate::effects::memo(move || {
        list.with(|v| Some(some(v.as_ref()?.as_ref().ok()?)))
            .unwrap_or(0)
    });
    let listed = crate::effects::memo(move || links.get() > 0);
    let many = crate::effects::memo(move || links.get() > 1);
    let none_waits =
        crate::effects::memo(move || list.with(|v| matches!(v, Some(Ok(v)) if some(v) == 0)));
    // A narrowed list with nothing in it.
    let nothing = move || {
        let all = laid.with(|l| l.as_ref().filter(|l| l.links.is_empty()).map(|l| l.all))?;
        kept.only.with(|o| {
            let said = tyr_core::api::review::narrow::empty(all, &o.as_ref()?.words);
            Some(view! { <p class="muted">{said}</p> }.into_any())
        })
    };
    view! {
        <div class="split" style=crate::panes::Share::ReviewList.style()>
            <div class="pad list-pane" id="review-list" tabindex="0" role="region" aria-label="Links to review" on:scroll=move |_| rows.scrolled()>
                {part(move || match list.get() {
                    None => crate::shell::loading_block("Reading links to review…"),
                    Some(Err(e)) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                    Some(Ok(v)) if some(&v) == 0 => view! {
                        {empty_state(Icon::Ok, "No links to review", "A link shows here when the item it points to changes.")}
                        {elsewhere_view(&v)}
                    }.into_any(),
                    Some(Ok(_)) => view! { <h2>{words(heading)}</h2> }.into_any(),
                })}
                {part(move || none_waits.get().then(|| {
                    let when = untrack(|| when::reviewed_links(None, tyr_core::api::review::when::SHOW));
                    view! { <p>{undo::button()}</p>{when} }.into_any()
                }))}
                // Outside the list's closure: what is typed stays as the list is read again.
                {part(move || many.get().then(narrow::view))}
                {part(move || {
                    let v = list.get()?.ok().filter(|v| some(v) > 0)?;
                    Some(view! {
                        <p class="muted">{review_intro(crate::edit::writable())}</p>
                        {elsewhere_view(&v)}
                    }.into_any())
                })}
                {part(move || listed.get().then(|| view! {
                    {rows.view()}
                    {part(nothing)}
                    // Below the rows, all that comes and goes: nothing moves a row under the mouse.
                    <p class="list-place muted">{part(place)}{part(marked)}{undo::button()}{found.said()}</p>
                }.into_any()))}
            </div>
            // Outside the list's closure, as the cards' separator: a drag survives a rescan.
            <crate::panes::ShareSplitter which=crate::panes::Share::ReviewList/>
            // The item and its changed target, one card above the other as in the TUI, each
            // scrolling on its own: the list scrolls without them.
            <div class="review-cards">
                {group.view()}
                {part(move || drawn.get().map(|l| {
                    let id = l["item"]["id"].as_str().unwrap_or("").to_string();
                    let row = crate::effects::memo(move || s.index.with(|x| x.find(&id).cloned()));
                    view! {
                        <section class="rcard item-card" id="review-item-card" aria-label="The item being reviewed"
                            style=move || format!("--share: {}%", s.panes.review_share.get())>
                            <div class="rcard-head">
                                <span class="muted">"Reviewing"</span>
                                {item_chip(name_of(&l["item"]), l["item"]["title"].as_str().unwrap_or("").to_string())}
                                <span class="ltype">{l["type"].as_str().unwrap_or("").to_string()}</span>
                                // Of another project: it leads there, not to no item of this one.
                                {groups::target_chip(&l["target"], name_of(&l["target"]))}
                            </div>
                            <div class="rcard-body" tabindex="0">
                                {part(move || match row.get() {
                                    Some(r) => item_body_of(&r, None, true),
                                    None => view! { <p class="muted">"The item is not loaded."</p> }.into_any(),
                                })}
                                {part(move || {
                                    let file = row.with(|r| r.as_ref().map(|r| r.file.clone()))?;
                                    judged.with(|j| card::code_below(&j.as_ref()?.1.as_ref().ok()?.beside, &file))
                                })}
                            </div>
                        </section>
                    }.into_any()
                }))}
                // Outside the cards' closure: a drag or the keyboard focus survives another
                // row chosen or a rescan.
                {part(move || has_chosen.get().then(|| view! { <crate::panes::ShareSplitter/> }.into_any()))}
                {part(move || has_chosen.get().then(|| view! { <section class="rcard changed-card" aria-label="The linked item">
                    {part(move || drawn.get().map(|l| {
                        let writable = crate::edit::writable();
                        let link = l.clone();
                        let marks = link_id(&l);
                        // The heading's words once the version is known: until then, the target.
                        let target = name_of(&l["target"]);
                        let heading = move || shown.with(|v| v.as_ref().map(review_heading)).unwrap_or_else(|| target.clone());
                        let at = move || shown.with(|v| v.as_ref().and_then(|v| v["reviewed_version"]["summary"].as_str().map(str::to_string)));
                        let first = l["first"].as_str().map(str::to_string);
                        let holds = tyr_core::api::review::holds(first.is_some(), l["state"] == "suspect", false);
                        view! {
                            <div class="rcard-head">
                                <h3 class="rcard-what">{words(heading)}</h3>
                                {part(move || at().map(|c| view! { <span class="muted rcard-at" title=format!("Reviewed at: {c}")>{format!("Reviewed at: {c}")}</span> }.into_any()))}
                                <div class="answers">
                                {(!writable).then(crate::edit::read_only_badge)}
                                <span class="muted holds" title=first>{holds}</span>
                                {no.button()}
                                {writable.then(|| groups::mark_button(marks, busy, "The link still holds: tyr review ITEM --to TARGET (R)", "Mark reviewed (R)".into_any(), Callback::new(move |()| {
                                        if rows.another("R") { return; }
                                        if busy.get_untracked() { return s.toast(no::WRITING, false); }
                                        let told = s.wrote.with_value(|own| {
                                            watch.try_update_value(|w| w.reworded(&link_id(&link), own)).flatten()
                                        });
                                        if let Some(which) = told {
                                            let of = match which {
                                                reworded::Which::Target => &link["target"],
                                                reworded::Which::Item => &link["item"],
                                            };
                                            return s.toast_warn(tyr_core::api::review::changed_shown(&name_of(of)));
                                        }
                                        let Some(hash) = hash_shown() else {
                                            // Nothing of the target could be read, or not yet.
                                            return match unread.get_untracked() {
                                                Some(e) => {
                                                    again.update(|n| *n += 1);
                                                    s.toast(e, true)
                                                }
                                                None => s.toast(sentence(tyr_core::api::review::STILL_READING), false),
                                            };
                                        };
                                        writing.set(Some(link_id(&link)));
                                        rows.wrote.set_value(Some(link_id(&link)));
                                        let (l, marked_link) = (link.clone(), link.clone());
                                        crate::edit::mark_reviewed(to_mark(&l, &hash), &l, move |marked, changed| {
                                            no::written(writing, &link_id(&marked_link));
                                            if marked {
                                                s.in_review.marked.update(|n| *n += 1);
                                                taken_out(&[link_id(&marked_link)])
                                            } else {
                                                rows.refused(&link_id(&marked_link));
                                                if changed {
                                                    watch.try_update_value(reworded::Watch::refused);
                                                }
                                                again.try_update(|n| *n += 1);
                                            }
                                        })
                                    })))}
                                </div>
                            </div>
                            // Read-only: why, and the command that marks it, in place of the
                            // button; `R` says the same.
                            {(!writable).then(|| {
                                let name = |x: &serde_json::Value| x["key"].as_str().or(x["short_id"].as_str()).unwrap_or("").to_string();
                                // The target with its project, as `review` there names an item
                                // of its externals (a key there may name one of its own).
                                let target = match l["target"]["project"].as_str() {
                                    Some(p) => format!("{p}:{}", name(&l["target"])),
                                    None => name(&l["target"]),
                                };
                                let item = name(&l["item"]);
                                crate::edit::read_only_why(Some((&item, &target))).map(|why| crate::edit::read_only_note(why, "mark-reviewed-note"))
                            })}
                        }.into_any()
                    }))}
                    {no.menu()}
                    <div class="rcard-body" tabindex="0">{part(move || if finding.get() {
                        crate::shell::loading_block(match version.with(Option::is_some) {
                            true => "Finding the version reviewed…",
                            false => "Loading…",
                        })
                    } else if let Some(e) = unread.get() {
                        view! { <p class="error-text">{crate::shell::said(&e)}</p> }.into_any()
                    } else if let Some(e) = failed.get() {
                        view! {
                            <p class="error-text">{crate::shell::said(&format!("Cannot find the version reviewed: {e}"))}</p>
                            {target(Value::Null)}
                        }.into_any()
                    } else { match why.get() {
                        Some(w) => view! {
                            <p class="warn why">{sentence(w)}</p>
                            {target(Value::Null)}
                        }.into_any(),
                        None => diff_panel_with(args.into(), Signal::stored(String::new()), waiting, below),
                    }})}</div>
                </section> }.into_any()))}
            </div>
        </div>
    }
    .into_any()
}

/// Whether `list` has a link written in the item `id`, whose text its card shows.
pub fn has_item(list: &Value, id: &str) -> bool {
    let mut links = list["links"].as_array().into_iter().flatten();
    links.any(|l| l["item"]["id"] == id)
}

/// `text` without its first lines where they are the title alone, as a comment's are; `None` where
/// they are not, and a heading that starts it is the title.
pub fn after_title<'a>(text: &'a str, title: &str) -> Option<&'a str> {
    let mut words = title.split_whitespace().peekable();
    words.peek()?;
    let mut rest = text.trim_start();
    while words.peek().is_some() {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let mut said = line.split_whitespace().peekable();
        if said.peek().is_none() || !said.all(|w| words.next() == Some(w)) {
            return None;
        }
        rest = after;
    }
    Some(rest)
}

/// Once the write answers that the links called `marked` ([`link_id`]) are reviewed, or removed,
/// they leave the list at once: the next is chosen without waiting for the list to be read
/// again (it follows the change, and corrects this when another write came between).
fn taken_out(marked: &[String]) {
    let left = leave_list(marked);
    if let Some(n) = left {
        store().review_count.set(n);
    }
}

/// The links called `gone` leave the list at once, as [`taken_out`]'s; how many are left. One
/// pointed at another item is still to be reviewed, there: it is not counted out.
fn leave_list(marked: &[String]) -> Option<usize> {
    let s = store();
    let left = s.review.with_untracked(|l| match l {
        Some(Ok(v)) => without_links(v, marked),
        _ => None,
    });
    let v = left?;
    let n = v["links"].as_array().map_or(0, Vec::len);
    s.in_review.awaited.set_value(true);
    s.review.set(Some(Ok(v)));
    Some(n)
}

thread_local! {
    /// The list drawn, for its keys.
    static ROWS: std::cell::Cell<Option<List>> = const { std::cell::Cell::new(None) };
}

/// `→`, `←` and Enter in Review's list, with the keyboard on it or on nothing; whether they
/// did anything.
pub fn list_key(key: &str) -> bool {
    let on = crate::keyboard::at().filter(|_| !crate::keyboard::nowhere());
    let in_list = match &on {
        None => true,
        // Enter on a key of a row follows it.
        Some(e) if key == "Enter" => e.id() == "review-list",
        Some(_) => crate::keyboard::is_in("#review-list"),
    };
    in_list && ROWS.get().is_some_and(|r| r.key(key))
}

/// Why the target of link `l` (as `review --list` gives it) is shown as it is now, and
/// not as a change since its review: the core's words, as the TUI says them, from whether
/// the target's history can be read (`history`).
pub fn no_diff_why(l: &Value) -> Option<&'static str> {
    tyr_core::api::review::no_diff_reason(
        l["state"].as_str().unwrap_or(""),
        !l["reviewed_version"].is_null(),
        l["history"].as_bool().unwrap_or(false),
    )
}

/// A phrase as a sentence: its first letter in capitals, a full stop after it.
pub fn sentence(phrase: &str) -> String {
    let mut c = phrase.chars();
    c.next().map_or_else(String::new, |f| {
        format!("{}{}.", f.to_uppercase(), c.as_str())
    })
}

/// The Review card's heading for link `l`, from its state: an unreviewed link's target is
/// not reviewed yet; a suspect one's changed since the review.
pub fn review_heading(l: &Value) -> String {
    let target = name_of(&l["target"]);
    if l["state"] == "unreviewed" {
        format!("{target}, not reviewed yet")
    } else if l["reviewed_version"].is_null() {
        format!("{target}, changed since the review")
    } else {
        format!("{target} since the review")
    }
}
