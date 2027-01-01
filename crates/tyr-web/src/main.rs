//! tyr's web UI: a Leptos app served by `tyr webui` (ADR 0020). It reads and writes only
//! through the server's operations, the same ones as the CLI and MCP, and follows the
//! project live over the event WebSocket.

mod api;
mod asked;
mod build;
mod builder;
mod change;
mod change_key;
mod chapters;
mod choice;
mod current;
mod drafts;
mod edit;
mod effects;
mod find;
mod finder;
mod icons;
mod itemize;
mod keyboard;
mod latest;
mod leave;
mod md;
mod model;
mod moving;
mod panes;
mod pictures;
mod pins;
mod pointing;
mod prelude;
mod rdiff;
mod report;
mod rich;
mod search;
mod shell;
mod splitting;
mod state;
mod tex;
mod topbar;
mod tree;
mod unsaved;
mod views;
mod wdiff;
mod words;
mod wysiwyg;

use std::rc::Rc;

use crate::prelude::*;
use leptos::task::spawn_local;
use tyr_core::sort;

use crate::state::{Route, Store};

fn main() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&info.to_string().into());
    }));
    leptos::mount::mount_to_body(|| {
        let s = Store::new();
        provide_context(s);
        crate::state::set_store(s);
        drafts::start();
        pictures::start();
        start(s);
        view! { <shell::App/> }
    });
}

fn location() -> (String, String) {
    let loc = web_sys::window().map(|w| w.location());
    (
        loc.as_ref()
            .and_then(|l| l.pathname().ok())
            .unwrap_or_default(),
        loc.as_ref()
            .and_then(|l| l.search().ok())
            .unwrap_or_default(),
    )
}

fn route_from_location(s: Store) {
    let ids: Vec<String> = s
        .hello
        .with_untracked(|h| {
            h.as_ref()
                .map(|h| h.projects.iter().map(|p| p.id.clone()).collect())
        })
        .unwrap_or_default();
    let home = s
        .hello
        .with_untracked(|h| {
            h.as_ref()
                .and_then(|h| h.projects.iter().find(|p| p.home).map(|p| p.id.clone()))
        })
        .unwrap_or_else(|| "_".into());
    let (path, search) = location();
    let mut r = Route::parse(&path, &search, &ids, &home);
    // Back to an item by a key it had before.
    if let Some(k) = (r.item.as_ref()).and_then(|n| s.renamed_item(&r.project, n)) {
        r.item = Some(k);
    }
    // Show the canonical address (an item's address becomes Browse's), keeping a line it
    // names (`#l12`, the Document outline's).
    if r.url() != format!("{path}{search}")
        && let Some(h) = web_sys::window().and_then(|w| w.history().ok())
    {
        let hash = (web_sys::window().and_then(|w| w.location().hash().ok())).unwrap_or_default();
        let _ = h.replace_state_with_url(
            &wasm_bindgen::JsValue::NULL,
            "",
            Some(&format!("{}{hash}", r.url())),
        );
    }
    if changed(&s.route.get_untracked(), &r) {
        s.route.set(r);
    }
}

/// Whether the address read gives another route than the one shown. The same one (a
/// fragment followed, Back to the same view) sets nothing, so that what follows the
/// route (scrolling to the focus, reading again) does not run for it.
fn changed(shown: &Route, read: &Route) -> bool {
    shown != read
}

fn start(s: Store) {
    spawn_local(async move {
        match api::hello().await {
            Ok(h) => {
                // The revision the project is at: views read once, not again when the
                // items come at that revision (the app loads them, `shell::App`).
                let rev = h.projects.iter().find(|p| p.home).map_or(0, |p| p.revision);
                s.run_files.of_home(state::home(&h));
                tyr_core::shell::set_windows(h.windows);
                s.hello.set(Some(h));
                route_from_location(s);
                let project = s.project();
                let rev = s.hello.with_untracked(|h| {
                    (h.as_ref().and_then(|h| h.projects.iter().find(|p| p.id == project)))
                        .map_or(rev, |p| p.revision)
                });
                s.rev.set(rev);
            }
            Err(e) if e.kind == "unauthorized" => s.fatal.set(Some(
                "This window is not signed in. Open the address `tyr webui` printed, or run `tyr webui` again for a new one."
                    .into(),
            )),
            Err(e) => s.fatal.set(Some(e.message)),
        }
        // Connected before: a connection that comes up again may have missed changes.
        let ever = std::cell::Cell::new(false);
        // A first connection that failed: the one that comes up later may have missed
        // changes too.
        let failed = std::cell::Cell::new(false);
        api::connect(
            Rc::new(move |e| s.on_event(e)),
            Rc::new(move |up| {
                let was = s.live.get_untracked();
                if up && s.results_told.with_untracked(|t| t.0 > 0) {
                    // Before it counts as heard again: the results shown are from before.
                    s.results_may_differ(None);
                }
                s.live.set(up);
                if !up {
                    failed.set(true);
                    // Not known to the server any more: the user is told, once.
                    if !s.signed_out.get_untracked() {
                        spawn_local(async move {
                            if api::hello().await.is_err_and(|e| e.kind == "unauthorized") {
                                s.signed_out.set(true);
                            }
                        });
                    }
                } else if s.signed_out.get_untracked() {
                    s.signed_out.set(false);
                }
                if up
                    && !was
                    && (ever.replace(true) || failed.get())
                    && s.hello.with_untracked(Option::is_some)
                {
                    s.read_anew();
                }
            }),
        );
    });
    let h = window_event_listener(leptos::ev::popstate, move |_| route_from_location(s));
    std::mem::forget(h);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="46cb0595-d32e-4476-916a-9a5508d1aef1" type="unittest">
    /// An address read again that gives the route shown (an outline link's `#l12`
    /// followed, Back to the same view) sets no route, so that the Document does not
    /// scroll back to the selected item; another item or file does.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn route_from_location_skips_same_route() {
        let ids = vec!["x".to_string()];
        let shown = Route::parse("/p/x/doc/requirements/long.md", "?item=MD-1", &ids, "x");
        let same = Route::parse("/p/x/doc/requirements/long.md", "?item=MD-1", &ids, "x");
        assert!(!changed(&shown, &same));
        let other = Route::parse("/p/x/doc/requirements/long.md", "?item=MD-2", &ids, "x");
        assert!(changed(&shown, &other));
        // In the code, not this test.
        let main = include_str!("main.rs");
        let main = &main[..main.find("#[cfg(test)]").expect("the tests")];
        assert!(
            main.contains("if changed(&s.route.get_untracked(), &r) {\n        s.route.set(r);")
        );
        assert!(main.contains("Some(&format!(\"{}{hash}\", r.url()))"));
    }
}

#[cfg(test)]
mod names;
#[cfg(test)]
mod sources;
#[cfg(test)]
mod writes;

#[cfg(test)]
#[path = "../../tyr-core/tests/common/contradicting.rs"]
mod contradicting;
