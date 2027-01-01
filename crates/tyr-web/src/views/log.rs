//! Log: the commits that changed items, page by page, the diff beside them.

use super::*;

/// Commits listed, and looked at, a page at most: as the TUI reads them.
const LOG_PAGE: usize = 50;
const LOG_DEPTH: usize = 300;

/// The Log's pages read: the commits, newest first, and where the history goes on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogPages {
    /// Whether the first page was read.
    pub read: bool,
    /// The state of the history (`vcs_rev`) the first page was read at.
    pub rev: u64,
    pub commits: Vec<Value>,
    /// The `next` of the last page: the history goes on.
    pub next: Option<String>,
    /// When the oldest commit looked at was made.
    pub read_to: Option<String>,
    /// How many commits looked at are not listed: of the first page, and of the others.
    pub unlisted: (usize, usize),
}

fn unlisted(page: &Value) -> usize {
    page["unlisted"].as_u64().unwrap_or(0) as usize
}

impl LogPages {
    fn ids(commits: &[Value]) -> Vec<&str> {
        commits.iter().filter_map(|c| c["id"].as_str()).collect()
    }

    /// The first page read (again): the pages read stay when they start with its
    /// commits, a change of files that left the history as it was.
    pub fn first(&self, page: &Value) -> LogPages {
        let commits = page["commits"].as_array().cloned().unwrap_or_default();
        if self.read && Self::ids(&self.commits).starts_with(&Self::ids(&commits)) {
            return LogPages {
                unlisted: (unlisted(page), self.unlisted.1),
                ..self.clone()
            };
        }
        LogPages {
            read: true,
            rev: self.rev,
            commits,
            next: page["next"].as_str().map(str::to_string),
            read_to: page["read_to"].as_str().map(str::to_string),
            unlisted: (unlisted(page), 0),
        }
    }

    /// The next page added, when it is the one asked for (`from`, the `next` it was read
    /// with): one read for pages since replaced is dropped.
    pub fn older(&self, from: &str, page: &Value) -> Option<LogPages> {
        if self.next.as_deref() != Some(from) {
            return None;
        }
        let mut p = self.clone();
        p.commits
            .extend(page["commits"].as_array().cloned().unwrap_or_default());
        p.next = page["next"].as_str().map(str::to_string);
        if let Some(d) = page["read_to"].as_str() {
            p.read_to = Some(d.to_string());
        }
        p.unlisted.1 += unlisted(page);
        Some(p)
    }

    /// How many commits the list leaves out, in the words of every front end.
    pub fn left_out(&self) -> Option<String> {
        tyr_core::api::history::unlisted_words(self.unlisted.0 + self.unlisted.1, false)
    }

    /// What the note under the list says: how far back the history was read and how many
    /// items the commits listed changed, or that it was read to its beginning.
    pub fn note(&self) -> String {
        if self.next.is_none() {
            return "The beginning of the history.".to_string();
        }
        let mut items: Vec<&str> = (self.commits.iter())
            .filter_map(|c| c["changed"].as_array())
            .flatten()
            .filter_map(|c| c["item"]["id"].as_str())
            .collect();
        crate::sort::plain(&mut items);
        items.dedup();
        let n = items.len();
        let date = self
            .read_to
            .as_deref()
            .map_or("", |d| &d[..d.len().min(10)]);
        format!(
            "History read back to {date} · {n} changed item{}",
            if n == 1 { "" } else { "s" }
        )
    }
}

/// What a row of the Log says was changed, as the TUI does: `model`, `2 items` or
/// `model, 2 items`; `c` a commit of `log`, or its answer's uncommitted changes under the
/// same names.
pub fn changed_words(c: &Value) -> String {
    let model = c["model"].as_array().is_some_and(|m| !m.is_empty());
    let n = match &c["changed"] {
        Value::Array(a) => a.len(),
        n => n.as_u64().unwrap_or(0) as usize,
    };
    let items = crate::shell::counted(n, "item", "items");
    match (model, n) {
        (true, 0) => "model".to_string(),
        (true, _) => format!("model, {items}"),
        (false, _) => items,
    }
}

/// Whose the commit `c` is when it changed none of the project shown, in the core's words.
fn whose(c: &Value) -> Option<String> {
    let model = c["model"].as_array().is_some_and(|m| !m.is_empty());
    let changed = c["changed"].as_array();
    let items = (changed.into_iter().flatten()).map(|i| i["item"]["project"].as_str());
    tyr_core::api::history::whose(c["project"].as_str(), model, items)
}

/// What the uncommitted changes in a `log`'s answer changed, as [`changed_words`]; `None`
/// when there are none.
pub fn uncommitted_words(log: &Value) -> Option<String> {
    let some = |v: &Value| v.as_array().is_some_and(|a| !a.is_empty());
    (some(&log["working_tree"]) || some(&log["working_tree_model"])).then(|| {
        changed_words(&json!({
            "changed": log["working_tree"],
            "model": log["working_tree_model"],
        }))
    })
}

/// The arguments of the diff of commit `c` of the Log, for [`diff_asks`]: a commit of
/// another project's repository is asked of that project; when it is not `served`, what
/// the log says of the commit is shown, with the command that compares it.
pub fn commit_diff(c: &Value, served: &[String]) -> Value {
    let id = c["id"].as_str().unwrap_or("");
    match c["project"].as_str() {
        None => json!({"commit": id}),
        Some(p) if served.iter().any(|s| s == p) => json!({"commit": id, "project": p}),
        Some(p) => json!({"commit": id, "project": p, "answer": {
            "model": c["model"],
            "notes": [format!(
                "The commit is in the repository of {p}, which is not open here ({} changed). To compare it: `tyr --project {p} diff -c {}`",
                changed_words(c),
                id.chars().take(8).collect::<String>(),
            )],
        }}),
    }
}

pub(super) fn log() -> AnyView {
    let s = store();
    // The uncommitted changes, read again as files change (depth 0: no commit read).
    let wt = crate::effects::resource(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = (s.rev.get(), s.vcs_rev.get());
        async move { api::read(&p, "log", json!({"depth": 0})).await }
    });
    // The history's first page, read again only as the history changes (a commit, a
    // checkout); the pages read stay while it starts with the same commit.
    let res = crate::effects::resource(move || {
        let p = s.route.with(|r| r.project.clone());
        let rev = s.vcs_rev.get();
        async move {
            let r = api::read(&p, "log", json!({"limit": LOG_PAGE, "depth": LOG_DEPTH})).await;
            r.map(|v| (rev, v))
        }
    });
    let pages = RwSignal::new(LogPages::default());
    let reading = RwSignal::new(false);
    let failed = RwSignal::new(None::<String>);
    crate::effects::effect(move || {
        if let Some(Ok((rev, v))) = res.get() {
            pages.update(|p| {
                *p = p.first(&v);
                p.rev = rev;
            });
        }
    });
    let show_older = move |_| {
        let Some(from) = pages.with_untracked(|p| p.next.clone()) else {
            return;
        };
        if reading.get_untracked() {
            return;
        }
        reading.set(true);
        failed.set(None);
        let p = s.route.with_untracked(|r| r.project.clone());
        leptos::task::spawn_local(async move {
            let r = api::read(
                &p,
                "log",
                json!({"limit": LOG_PAGE, "depth": LOG_DEPTH, "next": from}),
            )
            .await;
            // The view may be gone: then nothing waits for the answer.
            let _ = reading.try_set(false);
            match r {
                Ok(v) => {
                    let _ = pages.try_update(|p| {
                        if let Some(n) = p.older(&from, &v) {
                            *p = n;
                        }
                    });
                }
                Err(e) => {
                    let _ = failed.try_set(Some(e.message));
                }
            }
        });
    };
    // None: nothing chosen; Some(None): uncommitted changes; Some(Some(id)): a commit.
    let chosen = RwSignal::new(None::<Option<String>>);
    // The uncommitted changes chosen, then committed: nothing chosen.
    crate::effects::effect(move || {
        if let Some(Ok(v)) = wt.get()
            && uncommitted_words(&v).is_none()
            && chosen.get_untracked() == Some(None)
        {
            chosen.set(None);
        }
    });
    // Nothing chosen: the first row is, as in the TUI (the uncommitted changes when there
    // are any, else the last commit), once both reads are in: after a commit, not from the
    // pages read before it.
    crate::effects::effect(move || {
        let Some(Ok(w)) = wt.get() else { return };
        let (first, rev) = pages.with(|p| {
            let first = p.commits.first();
            let id = first.map(|c| c["id"].as_str().unwrap_or("").to_string());
            (id, p.rev)
        });
        if rev != s.vcs_rev.get_untracked() {
            return;
        }
        if chosen.get_untracked().is_some() || res.with(|r| !matches!(r, Some(Ok(_)))) {
            return;
        }
        if uncommitted_words(&w).is_some() {
            chosen.set(Some(None));
        } else if let Some(id) = first.filter(|i| !i.is_empty()) {
            chosen.set(Some(Some(id)));
        }
    });
    // j k ↑ ↓ choose the next row or the one before, as a click on it does.
    steps_list(Persp::Log, move |down| {
        // The rows drawn: none until the history is read.
        let mut rows: Vec<Option<String>> = Vec::new();
        let listed = res.try_with_untracked(|r| matches!(r, Some(Ok(_)))) == Some(true);
        let uncommitted = listed
            && wt
                .try_with_untracked(|w| matches!(w, Some(Ok(v)) if uncommitted_words(v).is_some()))
                .unwrap_or(false);
        if uncommitted {
            rows.push(None);
        }
        if listed {
            pages.with_untracked(|p| {
                rows.extend(
                    (p.commits.iter()).map(|c| Some(c["id"].as_str().unwrap_or("").to_string())),
                );
            });
        }
        let at = chosen
            .try_get_untracked()
            .flatten()
            .and_then(|c| rows.iter().position(|r| *r == c));
        let Some(k) = stepped(rows.len(), at, down) else {
            return false;
        };
        chosen.set(Some(rows[k].clone()));
        scroll_active("log-list");
        true
    });
    // A memo: a further page changes nothing of the commit chosen.
    let args: Signal<Option<Value>> = crate::effects::memo(move || {
        chosen.get().map(|c| match c {
            Some(id) => pages.with(|p| {
                let c = p.commits.iter().find(|c| c["id"] == id.as_str());
                c.map_or_else(
                    || json!({"commit": id}),
                    |c| commit_diff(c, &s.served_ids()),
                )
            }),
            None => json!({}),
        })
    })
    .into();
    view! {
        <div class="split" style=crate::panes::Share::Log.style()>
            <div class="pad list-pane" id="log-list" tabindex="0" role="region" aria-label="Commits">
                {part(move || match res.get() {
                    None => crate::shell::loading_block("Reading history…"),
                    Some(Err(e)) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                    Some(Ok(_)) => {
                        let commits = pages.with(|p| p.commits.clone());
                        view! {
                            <h2>"Log"</h2>
                            <ul class="queue commits">
                                // On its own: a save redraws this row only.
                                {part(move || {
                                    let wt = wt.get().and_then(Result::ok).and_then(|v| uncommitted_words(&v));
                                    wt.map(|words| view! {
                                        <li class:active=move || chosen.get() == Some(None) on:click=move |_| chosen.set(Some(None))>
                                            <span class="commit-id">{icon(Icon::Changed)}</span><span class="ltitle">{format!("Uncommitted changes ({words})")}</span>
                                        </li>
                                    })
                                })}
                                {commits.into_iter().map(|c| {
                                    let id = c["id"].as_str().unwrap_or("").to_string();
                                    let id2 = id.clone();
                                    view! {
                                        <li class:active=move || chosen.get() == Some(Some(id2.clone())) on:click=move |_| chosen.set(Some(Some(id.clone())))>
                                            <span class="commit-id">{c["id"].as_str().unwrap_or("").chars().take(8).collect::<String>()}</span>
                                            {whose(&c).map(|p| view! { <span class="whose" title=p.clone()>{p.clone()}</span> })}
                                            <span class="ltitle">{c["summary"].as_str().unwrap_or("").to_string()}</span>
                                            <span class="muted">{format!("{} · {} · {}", c["author"].as_str().unwrap_or(""), c["date"].as_str().unwrap_or("").chars().take(10).collect::<String>(), changed_words(&c))}</span>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                            <div class="log-more">
                                {part(move || pages.with(|p| p.next.is_some()).then(|| view! {
                                    <button class="sm" on:click=show_older disabled=move || reading.get() aria-busy=move || reading.get().to_string()>
                                        {part(move || reading.get().then(crate::icons::spinner))}
                                        {part(move || if reading.get() { "Reading older history…" } else { "Show older history" })}
                                    </button>
                                }))}
                                <span class="muted" aria-live="polite">{part(move || pages.with(LogPages::note))}</span>
                                {part(move || pages.with(LogPages::left_out).map(|w| view! { <p class="muted">{w}</p> }))}
                                {part(move || failed.get().map(|m| view! { <p class="error-text">{crate::shell::said(&m)}</p> }))}
                            </div>
                        }.into_any()
                    }
                })}
            </div>
            <crate::panes::ShareSplitter which=crate::panes::Share::Log/>
            <div class="pad diff-pane" tabindex="0" role="region" aria-label="Diff">{diff_panel(args)}</div>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="bf4fa487-ba06-41e4-904a-720a59d98186" type="unittest">
    /// A row of the Log names the project whose commit it is before the subject, from what `log`
    /// answers: one in a repository of its own, or one that changed only its items; none for a
    /// commit that changed this project's items or model too, nor where there is no other.
    /// <tyr-link type="verifies" target="8c828fcf-2e3f-45c9-a006-1f2bf8e7cc82"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_commit_of_another_project_names_it() {
        let of = |project: Option<&str>| json!({"item": {"id": "a", "project": project}});
        let theirs = Some("demo/farm".to_string());
        let own_repository = json!({"project": "demo/farm", "changed": [of(Some("demo/farm"))]});
        assert_eq!(whose(&own_repository), theirs);
        let shared = json!({"changed": [of(Some("demo/farm"))]});
        assert_eq!(whose(&shared), theirs);
        let both = json!({"changed": [of(Some("demo/farm")), {"item": {"id": "b"}}]});
        assert_eq!(whose(&both), None);
        assert_eq!(whose(&json!({"model": ["vcs: (none) → git"]})), None);
        let code = include_str!("log.rs");
        let name = code.find("{whose(&c).map(").unwrap();
        assert!(name < code.find("{c[\"summary\"]").unwrap());
    }
}
