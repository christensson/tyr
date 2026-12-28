use tyr_core::api::review::card::Judged;

use super::*;

pub(super) mod card;
pub(super) mod no;

pub use no::press_no;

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

/// The links to review (`list`, as `review --list` answers) without `item`'s link of type
/// `ty` to `target` (ids), the one just marked reviewed; `None` when it is not listed.
pub fn without_link(list: &Value, item: &str, ty: &str, target: &str) -> Option<Value> {
    let links = list["links"].as_array()?;
    let same =
        |l: &Value| l["item"]["id"] == item && l["type"] == ty && l["target"]["id"] == target;
    if !links.iter().any(same) {
        return None;
    }
    let mut left = list.clone();
    left["links"] = links.iter().filter(|l| !same(l)).cloned().collect();
    Some(left)
}

/// The links of the list `v` (as `review --list` answers) in the order they are drawn, and
/// the headings of their groups, each with how many it has: the core's, as the TUI's.
pub fn grouped(v: &Value) -> (Vec<Value>, Vec<(String, usize)>) {
    let links: &[Value] = v["links"].as_array().map_or(&[], Vec::as_slice);
    let names: Vec<String> = links.iter().map(|l| name_of(&l["target"])).collect();
    let listed: Vec<_> = (links.iter().zip(&names))
        .map(|(l, name)| {
            let t = &l["target"];
            tyr_core::api::review::Listed {
                suspect: l["state"] == "suspect",
                target: t["id"].as_str().unwrap_or(""),
                name,
                place: (
                    t["project"].as_str(),
                    t["file"].as_str().unwrap_or(""),
                    t["line"].as_u64().unwrap_or(0),
                ),
                changed: &[],
                grouped: false,
            }
        })
        .collect();
    let groups = tyr_core::api::review::groups(&listed);
    let heads = groups.iter().map(|(h, l)| (h.clone(), l.len())).collect();
    let order = groups.iter().flat_map(|(_, l)| l);
    (order.map(|&k| links[k].clone()).collect(), heads)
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

/// The write that marks link `l` reviewed for its target as it was read, at `hash`.
pub fn to_mark(l: &Value, hash: &str) -> Value {
    json!({"items": [l["item"]["id"]], "to": target_of(l), "link": l["type"], "expected": hash})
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

/// The hash link `l`, as shown, may be marked with: that of its target as it is drawn. `None`
/// while it is not. `drawn` are the arguments of the diff on the screen ([`diff_args`]): one of
/// another link, or of an older text, does not count. Where no change can be shown, the target
/// drawn is the one read with the link's hash.
pub fn hash_to_mark(l: &Value, drawn: Option<&Value>) -> Option<String> {
    let read = l["read"].as_str()?;
    (no_diff_why(l).is_some() || drawn == Some(&diff_args(l, Some(read)))).then(|| read.to_string())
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
                command: e["command"].as_str().unwrap_or("").to_string(),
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
            return chosen.set(None);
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
            return chosen.set(None);
        }
        s.pick.set(None);
        match found {
            Some(l) => {
                s.focus_row(l["item"]["id"].as_str().unwrap_or(""));
                chosen.set(Some(l));
            }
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
    // The row of the focused item, else the one that took the place of the row chosen
    // last (marked reviewed), else the first, chosen (`row_for`). The list is read after
    // the project's items: while they are another project's, so may the list be (Back
    // into another project).
    let last = StoredValue::new(None::<usize>);
    // No row chosen yet as the address's item waits for the project's items.
    let waiting = Signal::derive(move || {
        chosen.with(Option::is_none) && matches!(focus(), Focus::Pending(_))
    });
    crate::effects::effect(move || {
        let Some(Ok(v)) = list.get() else { return };
        // A link pointed at is chosen above, or leads to Browse.
        if matches!(s.pick.get(), Some(Pick::Link { .. }))
            || s.route.with_untracked(|r| r.persp != Persp::Review)
        {
            return;
        }
        let focus = focus();
        if !s.index_here() {
            return;
        }
        let (links, _) = grouped(&v);
        // Nothing left to review: no pair, no button.
        if links.is_empty() {
            return chosen.set(None);
        }
        let ids: Vec<&str> = links
            .iter()
            .map(|l| l["item"]["id"].as_str().unwrap_or(""))
            .collect();
        let at = chosen.with_untracked(|c| place_of(&links, c.as_ref()));
        if let Some((k, take)) = row_for(&ids, at, &focus, last.get_value()) {
            last.set_value(Some(k));
            // The same link, its title or its items' places read again, stays the one chosen.
            if chosen.with_untracked(|c| c.as_ref() != Some(&links[k])) {
                chosen.set(Some(links[k].clone()));
            }
            if take {
                s.follow_row(ids[k]);
            }
        }
    });
    let chosen_id = crate::effects::memo(move || chosen.with(|c| c.as_ref().map(link_id)));
    // The link as the cards draw it: not drawn again as an edit above its items moves them.
    let drawn = crate::effects::memo(move || chosen.with(|c| c.as_ref().map(as_drawn)));
    // Choosing a link focuses the item being reviewed: the item pane shows it.
    let choose = move |l: Value| {
        s.focus_row(l["item"]["id"].as_str().unwrap_or(""));
        chosen.set(Some(l));
    };
    // The next link or the one before, as a click on its row does; whether it is another.
    let step = move |down: bool| {
        // The list may still be another project's, as for `row_for`.
        if !s.index_here() {
            return None;
        }
        let links = list.with_untracked(|v| match v {
            Some(Ok(v)) => grouped(v).0,
            _ => Vec::new(),
        });
        let at = chosen
            .try_with_untracked(|c| place_of(&links, c.as_ref()))
            .flatten();
        let k = stepped(links.len(), at, down)?;
        choose(links[k].clone());
        Some(at != Some(k))
    };
    steps_list(Persp::Review, move |down| step(down).is_some());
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
    // Moves when the target was found changed as its link was to be marked.
    let again = RwSignal::new(0u32);
    let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    // What is shown of the chosen link beside its item and what changed, again with every
    // change of the project (a link to the target reviewed, code edited): its target, whose hash
    // is what is marked reviewed, and all else of the same state. The diff is asked for with
    // that hash, so that a change made before it is read is refused, never missed.
    type Read = (Value, Result<Judged, String>);
    let judged = RwSignal::new(None::<Read>);
    let asked = crate::effects::memo(move || chosen.with(|c| c.as_ref().map(judged_read)));
    let looks = crate::latest::Latest::of_view();
    crate::effects::effect(move || {
        let _ = (project.get(), s.rev.get(), again.get());
        let a = asked.get();
        looks.read(0, "judged", a.clone(), move |r| {
            let r = r.map_err(|e| e.message);
            let r = r.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
            judged.set(a.map(|a| (a, r)));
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
        (move || {
            let l = drawn.get()?;
            judged.with(|j| match j {
                Some((_, Ok(j))) => Some(card::target_whole(&l, j, &d)),
                _ => None,
            })
        })
        .into_any()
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
    let no = no::No::new(
        chosen,
        writing,
        Callback::new(move |()| step(true) == Some(true)),
    );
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
        list_to_chosen();
        now
    });
    let row = move |l: Value| {
        let l2 = l.clone();
        let l3 = l.clone();
        let id = link_id(&l);
        let title = l["item"]["title"].as_str().unwrap_or("").to_string();
        // Its group names a suspect link's target, not an unreviewed one's.
        let to = (l["state"] != "suspect").then(|| {
            view! { "→" {item_chip(name_of(&l["target"]), l["target"]["title"].as_str().unwrap_or("").to_string())} }
        });
        view! {
            <li class:active=move || chosen_id.with(|c| c.as_ref() == Some(&id)) on:click=move |_| choose(l2.clone())>
                // The keys focus their item and choose the link, as the row does.
                <span class="keys" on:click=move |_| choose(l3.clone())>
                    {item_chip(name_of(&l["item"]), title.clone())}
                    {to}
                </span>
                <span class="ltitle" title=title.clone()>{title.clone()}</span>
                <span class="ltype">{l["type"].as_str().unwrap_or("").to_string()}</span>
            </li>
        }
    };
    // Where in the list the chosen link stands, in one of more than one.
    let order = crate::effects::memo(move || {
        list.with(|v| match v {
            Some(Ok(v)) => grouped(v).0.iter().map(link_id).collect::<Vec<_>>(),
            _ => Vec::new(),
        })
    });
    let place = move || {
        let id = chosen_id.get()?;
        order.with(|o| {
            let at = o.iter().position(|x| *x == id).filter(|_| o.len() > 1)?;
            Some(format!("{} of {}", at + 1, o.len()))
        })
    };
    view! {
        <div class="split" style=crate::panes::Share::ReviewList.style()>
            <div class="pad list-pane" id="review-list" tabindex="0" role="region" aria-label="Links to review">
                {move || match list.get() {
                    None => crate::shell::loading_block("Reading links to review…"),
                    Some(Err(e)) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                    Some(Ok(v)) => {
                        let (links, heads) = grouped(&v);
                        let others = elsewhere_view(&v);
                        if links.is_empty() {
                            return view! {
                                {empty_state(Icon::Ok, "No links to review", "A link shows here when the item it points to changes.")}
                                {others}
                            }.into_any();
                        }
                        let n = links.len();
                        let mut links = links.into_iter();
                        let groups = (heads.into_iter())
                            .map(|(head, n)| { let label = head.clone(); view! {
                                <section class="review-group" aria-label=label>
                                    <h3>{head}<span class="count">{n}</span></h3>
                                    <ul class="queue">{links.by_ref().take(n).map(row).collect_view()}</ul>
                                </section>
                            }})
                            .collect_view();
                        view! {
                            <h2>{if n == 1 { "1 link to review".to_string() } else { format!("{n} links to review") }}</h2>
                            <p class="muted">{review_intro(crate::edit::writable())}</p>
                            {others}
                            {groups}
                            <p class="list-place muted">{place}</p>
                        }.into_any()
                    }
                }}
            </div>
            // Outside the list's closure, as the cards' separator: a drag survives a rescan.
            <crate::panes::ShareSplitter which=crate::panes::Share::ReviewList/>
            // The item and its changed target, one card above the other as in the TUI, each
            // scrolling on its own: the list scrolls without them.
            <div class="review-cards">
                {move || drawn.get().map(|l| {
                    let id = l["item"]["id"].as_str().unwrap_or("").to_string();
                    let row = crate::effects::memo(move || s.index.with(|x| x.find(&id).cloned()));
                    view! {
                        <section class="rcard item-card" id="review-item-card" aria-label="The item being reviewed"
                            style=move || format!("--share: {}%", s.panes.review_share.get())>
                            <div class="rcard-head">
                                <span class="muted">"Reviewing"</span>
                                {item_chip(name_of(&l["item"]), l["item"]["title"].as_str().unwrap_or("").to_string())}
                                <span class="ltype">{l["type"].as_str().unwrap_or("").to_string()}</span>
                                {item_chip(name_of(&l["target"]), l["target"]["title"].as_str().unwrap_or("").to_string())}
                            </div>
                            <div class="rcard-body" tabindex="0">
                                {move || match row.get() {
                                    Some(r) => item_body_of(&r, None, true),
                                    None => view! { <p class="muted">"The item is not loaded."</p> }.into_any(),
                                }}
                                {move || {
                                    let file = row.with(|r| r.as_ref().map(|r| r.file.clone()))?;
                                    judged.with(|j| card::code_below(&j.as_ref()?.1.as_ref().ok()?.beside, &file))
                                }}
                            </div>
                        </section>
                    }
                })}
                // Outside the cards' closure: a drag or the keyboard focus survives another
                // row chosen or a rescan.
                {move || has_chosen.get().then(|| view! { <crate::panes::ShareSplitter/> })}
                {move || has_chosen.get().then(|| view! { <section class="rcard changed-card" aria-label="The linked item">
                    {move || drawn.get().map(|l| {
                        let writable = crate::edit::writable();
                        let link = l.clone();
                        let marks = link_id(&l);
                        // The heading's words once the version is known: until then, the target.
                        let target = name_of(&l["target"]);
                        let heading = move || shown.with(|v| v.as_ref().map(review_heading)).unwrap_or_else(|| target.clone());
                        let at = move || shown.with(|v| v.as_ref().and_then(|v| v["reviewed_version"]["summary"].as_str().map(str::to_string)));
                        let holds = tyr_core::api::review::holds(l["state"] == "suspect", false);
                        view! {
                            <div class="rcard-head">
                                <h3 class="rcard-what">{heading}</h3>
                                {move || at().map(|c| view! { <span class="muted rcard-at" title=format!("Reviewed at: {c}")>{format!("Reviewed at: {c}")}</span> })}
                                <div class="answers">
                                {(!writable).then(crate::edit::read_only_badge)}
                                <span class="muted holds">{holds}</span>
                                {no.button()}
                                {writable.then(|| view! { <button class="primary sm" id="mark-reviewed" data-marks=marks aria-disabled=move || busy.get().to_string() aria-busy=move || busy.get().to_string()
                                    on:click=move |_| {
                                        if busy.get_untracked() { return s.toast(no::WRITING, false); }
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
                                        let (l, marked_link) = (link.clone(), link.clone());
                                        crate::edit::mark_reviewed(to_mark(&l, &hash), &l, move |marked| {
                                            no::written(writing, &link_id(&marked_link));
                                            if marked {
                                                taken_out(&marked_link)
                                            } else {
                                                again.try_update(|n| *n += 1);
                                            }
                                        })
                                    }
                                    title="The link still holds: tyr review ITEM --to TARGET (R)">{move || busy.get().then(crate::icons::spinner)}"Mark reviewed (R)"</button> })}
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
                        }
                    })}
                    {no.menu()}
                    <div class="rcard-body" tabindex="0">{move || if finding.get() {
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
                    }}}</div>
                </section> })}
            </div>
        </div>
    }
    .into_any()
}

/// `text` without a first line that is the title alone, as a comment's is.
pub fn after_title(text: &str, title: &str) -> String {
    match text.trim_start().split_once('\n') {
        Some((first, rest)) if first.trim() == title.trim() => rest.to_string(),
        None if text.trim() == title.trim() => String::new(),
        _ => text.to_string(),
    }
}

/// The list scrolled, once drawn, so that the chosen row is in sight over its last line; the
/// page, which holds the cards below the list in a narrow window, stays where it is.
fn list_to_chosen() {
    set_timeout(
        || {
            let list = crate::keyboard::drawn_one("#review-list");
            let row = crate::keyboard::drawn_one("#review-list li.active");
            let foot = crate::keyboard::drawn_one(".list-place");
            let (Some(list), Some(row)) = (list, row) else {
                return;
            };
            let (l, r) = (
                list.get_bounding_client_rect(),
                row.get_bounding_client_rect(),
            );
            let foot = foot.map_or(0.0, |f| f.get_bounding_client_rect().height());
            let (above, below) = (l.top() - r.top(), r.bottom() + foot - l.bottom());
            let by = if above > 0.0 { -above } else { below.max(0.0) };
            if by != 0.0 {
                list.set_scroll_top(list.scroll_top() + by.round() as i32);
            }
        },
        std::time::Duration::ZERO,
    );
}

/// Where link `l` stands among `links`, as itself: what else is read of it may have changed.
pub fn place_of(links: &[Value], l: Option<&Value>) -> Option<usize> {
    let id = link_id(l?);
    links.iter().position(|l| link_id(l) == id)
}

/// Once the write answers that the link is reviewed, or removed, it leaves the list at once: the
/// effect choosing Review's row takes the next one, without waiting for the list to be
/// read again (it follows the change, and corrects this when another write came between).
fn taken_out(link: &Value) {
    let s = store();
    let of = |v: &Value| v.as_str().unwrap_or("").to_string();
    let (item, ty, target) = (
        of(&link["item"]["id"]),
        of(&link["type"]),
        of(&link["target"]["id"]),
    );
    let left = s.review.with_untracked(|l| match l {
        Some(Ok(v)) => without_link(v, &item, &ty, &target),
        _ => None,
    });
    if let Some(v) = left {
        s.review_count
            .set(v["links"].as_array().map_or(0, Vec::len));
        s.review.set(Some(Ok(v)));
    }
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
