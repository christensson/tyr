use super::*;

/// Commits listed, and looked at, a page at most: as the TUI reads them.
const LOG_PAGE: usize = 50;
const LOG_DEPTH: usize = 300;

/// The Log's pages read: the commits, newest first, and where the history goes on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogPages {
    /// Whether the first page was read.
    pub read: bool,
    pub commits: Vec<Value>,
    /// The `next` of the last page: the history goes on.
    pub next: Option<String>,
    /// When the oldest commit looked at was made.
    pub read_to: Option<String>,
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
            return self.clone();
        }
        LogPages {
            read: true,
            commits,
            next: page["next"].as_str().map(str::to_string),
            read_to: page["read_to"].as_str().map(str::to_string),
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
        Some(p)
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
        items.sort_unstable();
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
        let _ = s.vcs_rev.get();
        async move { api::read(&p, "log", json!({"limit": LOG_PAGE, "depth": LOG_DEPTH})).await }
    });
    let pages = RwSignal::new(LogPages::default());
    let reading = RwSignal::new(false);
    let failed = RwSignal::new(None::<String>);
    crate::effects::effect(move || {
        if let Some(Ok(v)) = res.get() {
            pages.update(|p| *p = p.first(&v));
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
            && v["working_tree"].as_array().is_none_or(Vec::is_empty)
            && chosen.get_untracked() == Some(None)
        {
            chosen.set(None);
        }
    });
    // Nothing chosen: the first row is, as in the TUI (the uncommitted changes when there
    // are any, else the last commit), once both reads are in.
    crate::effects::effect(move || {
        let Some(Ok(w)) = wt.get() else { return };
        let first = pages.with(|p| {
            p.commits
                .first()
                .map(|c| c["id"].as_str().unwrap_or("").to_string())
        });
        if chosen.get_untracked().is_some() || res.with(|r| !matches!(r, Some(Ok(_)))) {
            return;
        }
        if w["working_tree"].as_array().is_some_and(|a| !a.is_empty()) {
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
            .try_with_untracked(|w| {
                matches!(w, Some(Ok(v)) if v["working_tree"].as_array().is_some_and(|a| !a.is_empty()))
            })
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
    let args = Signal::derive(move || {
        chosen.get().map(|c| match c {
            Some(id) => json!({"commit": id}),
            None => json!({}),
        })
    });
    view! {
        <div class="split" style=crate::panes::Share::Log.style()>
            <div class="pad list-pane" id="log-list" tabindex="0" role="region" aria-label="Commits">
                {move || match res.get() {
                    None => crate::shell::loading_block("Reading history…"),
                    Some(Err(e)) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                    Some(Ok(_)) => {
                        let commits = pages.with(|p| p.commits.clone());
                        view! {
                            <h2>"Log"</h2>
                            <ul class="queue commits">
                                // On its own: a save redraws this row only.
                                {move || {
                                    let wt = wt.get().and_then(Result::ok).map_or(0, |v| {
                                        v["working_tree"].as_array().map_or(0, Vec::len)
                                    });
                                    (wt > 0).then(|| view! {
                                        <li class:active=move || chosen.get() == Some(None) on:click=move |_| chosen.set(Some(None))>
                                            <span class="commit-id">{icon(Icon::Changed)}</span><span class="ltitle">{format!("Uncommitted changes ({})", crate::shell::counted(wt, "item", "items"))}</span>
                                        </li>
                                    })
                                }}
                                {commits.into_iter().map(|c| {
                                    let id = c["id"].as_str().unwrap_or("").to_string();
                                    let id2 = id.clone();
                                    let n = c["changed"].as_array().map_or_else(|| c["changed"].as_u64().unwrap_or(0) as usize, Vec::len);
                                    view! {
                                        <li class:active=move || chosen.get() == Some(Some(id2.clone())) on:click=move |_| chosen.set(Some(Some(id.clone())))>
                                            <span class="commit-id">{c["id"].as_str().unwrap_or("").chars().take(8).collect::<String>()}</span>
                                            <span class="ltitle">{c["summary"].as_str().unwrap_or("").to_string()}</span>
                                            <span class="muted">{format!("{} · {} · {}", c["author"].as_str().unwrap_or(""), c["date"].as_str().unwrap_or("").chars().take(10).collect::<String>(), crate::shell::counted(n, "item", "items"))}</span>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                            <div class="log-more">
                                {move || pages.with(|p| p.next.is_some()).then(|| view! {
                                    <button class="sm" on:click=show_older disabled=move || reading.get() aria-busy=move || reading.get().to_string()>
                                        {move || reading.get().then(crate::icons::spinner)}
                                        {move || if reading.get() { "Reading older history…" } else { "Show older history" }}
                                    </button>
                                })}
                                <span class="muted" aria-live="polite">{move || pages.with(LogPages::note)}</span>
                                {move || failed.get().map(|m| view! { <p class="error-text">{m}</p> })}
                            </div>
                        }.into_any()
                    }
                }}
            </div>
            <crate::panes::ShareSplitter which=crate::panes::Share::Log/>
            <div class="pad diff-pane" tabindex="0" role="region" aria-label="Diff">{diff_panel(args)}</div>
        </div>
    }
    .into_any()
}
