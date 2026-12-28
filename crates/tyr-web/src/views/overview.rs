use super::*;

pub(super) fn overview() -> AnyView {
    let s = store();
    let info = crate::effects::resource(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = s.rev.get();
        async move { api::read(&p, "info", json!({})).await }
    });
    view! {
        <div class="pad overview">
            <h1>{part(move || s.served().map(|p| p.name).unwrap_or_default())}</h1>
            {crate::itemize::start()}
            <p class="muted lead">"Choose an item in the tree, go to one with Ctrl K, or find several in Search (3). Changes by agents (MCP), on disk or here show up live, and the items changed since you looked are marked."</p>
            {part(move || info.get().and_then(Result::ok).map(|v| {
                let n = |k: &str| v[k].as_u64().unwrap_or(0);
                let types: Vec<(String, u64)> = v["items_by_type"].as_object()
                    .map(|o| o.iter().map(|(k, n)| (k.clone(), n.as_u64().unwrap_or(0))).collect())
                    .unwrap_or_default();
                let totals = [
                    (n("items"), "items"),
                    (n("links"), "links"),
                    (v["documents"]["with_items"].as_u64().unwrap_or(0), "documents with items"),
                ];
                view! {
                    <h3>"Project"</h3>
                    <div class="stats">
                        {totals.into_iter().map(|(n, what)| view! {
                            <div class="stat"><div class="n">{n}</div><div class="muted">{what}</div></div>
                        }).collect_view()}
                    </div>
                    <h3>"Items by type"</h3>
                    // A type's tile filters the tree to it.
                    <div class="stats">
                        {types.into_iter().map(|(t, n)| {
                            let q = format!("type == \"{t}\"");
                            let tip = format!("Show only {t} in the tree");
                            view! {
                                <button class="stat" title=tip on:click=move |_| s.filter.set(q.clone())>
                                    <span class="n">{n}</span><span class="muted mono">{t}</span>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                }
            }))}
        </div>
    }
    .into_any()
}
