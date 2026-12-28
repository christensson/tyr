//! The files of a run that this browser tab shows, named in Results in one line, and its form.
//! They are kept for the tab alone, over a reload too; the server says whether it reads them.

use super::*;
use crate::keyboard;
use crate::latest::{Latest, Question};

/// What the form is to the keyboard: letters typed as it is drawn again go on into it.
const FORM: &str = "run-files";
const INPUT: &str = ".run-files input";

/// The files this tab named, and the line that is typed for others.
#[derive(Clone, Copy)]
pub struct Files {
    /// How many times it named some, and those shown; `None`: those of the start.
    pub line: RwSignal<(u64, Option<String>)>,
    /// What is typed, while the form is open; kept while another view is shown.
    draft: RwSignal<Option<String>>,
    /// The project they are of: the one the server was started in.
    home: StoredValue<String>,
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn key(home: &str) -> String {
    format!("tyr-run-files {home}")
}

impl Default for Files {
    fn default() -> Files {
        Files {
            line: RwSignal::new((0, None)),
            draft: RwSignal::new(None),
            home: StoredValue::new(String::new()),
        }
    }
}

impl Files {
    /// The server said which project it was started in: the files named for that in this tab.
    pub fn of_home(self, home: Option<&str>) {
        let home = home.unwrap_or_default();
        if self.home.with_value(|h| h == home) {
            return;
        }
        self.home.set_value(home.to_string());
        self.draft.set(None);
        let was = storage().and_then(|s| s.get_item(&key(home)).ok()?);
        self.line.update(|(turn, line)| {
            *turn += 1;
            *line = was;
        });
    }

    fn name(self, new: Option<String>) {
        if let Some(s) = storage() {
            let key = self.home.with_value(|h| key(h));
            let _ = match &new {
                Some(l) => s.set_item(&key, l),
                None => s.remove_item(&key),
            };
        }
        self.draft.set(None);
        self.line.update(|(turn, line)| {
            *turn += 1;
            *line = new;
        });
    }

    /// Whether what the server tells the `windows` of (none: those that named no files) is told
    /// to this one, the `window` it opened.
    pub fn are_told(self, windows: &[u64], window: u64) -> bool {
        match windows {
            [] => self.line.with_untracked(|l| l.1.is_none()),
            some => some.contains(&window),
        }
    }
}

/// The files of the start, as one line.
fn of_the_start() -> String {
    let events = |h: &Option<tyr_core::api::wire::Hello>| h.as_ref().map(|h| h.events.clone());
    store().hello.with(events).unwrap_or_default()
}

/// Whether the project shown is the one that result files are named for.
pub fn at_home() -> bool {
    let s = store();
    let p = s.route.with(|r| r.project.clone());
    s.hello.with(|h| {
        let mut all = h.iter().flat_map(|h| &h.projects);
        all.any(|x| x.home && x.id == p)
    })
}

/// Whether this tab shows the files of a run.
pub fn named() -> bool {
    at_home() && (store().run_files.line.with(|l| l.1.is_some()) || !of_the_start().is_empty())
}

/// What a line asks: whether the server reads its files, which it then keeps for this window
/// beside those shown.
fn tried(line: &str) -> Value {
    let mut ask = files_asked();
    if let Some(o) = ask.as_object_mut() {
        o.insert("files".into(), line.into());
        o.insert("try".into(), true.into());
    }
    ask
}

/// The button that opens the form, or the form.
pub(super) fn form() -> AnyView {
    let files = store().run_files;
    let home = memo(at_home);
    let shown = memo(move || match files.line.with(|l| l.1.clone()) {
        Some(l) => l,
        None => of_the_start(),
    });
    // With no files there is nothing else to do here.
    let open = memo(move || home.get() && (files.draft.with(Option::is_some) || !named()));
    let opens = move || {
        files.draft.set(Some(shown.get_untracked()));
        keyboard::to(&[INPUT]);
    };
    part(move || {
        if open.get() {
            return Some(untrack(|| line_form(files)));
        }
        let line = shown.get();
        home.get().then(|| {
            view! {
                <p class="run-named"><span class="muted">"Files"</span><code>{line}</code>
                    <button class="sm" data-opens=FORM on:click=move |_| opens()
                        title="Name other result files for this tab">{icon(Icon::Pencil)}"Change"</button></p>
            }
            .into_any()
        })
    })
}

fn line_form(files: Files) -> AnyView {
    let refused = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let asks = Latest::of_view();
    let stops = {
        let asks = asks.clone();
        move || {
            asks.forget();
            busy.set(false);
        }
    };
    let typed = {
        let stops = stops.clone();
        move |ev| {
            // What comes of the line before is not wanted any more.
            stops();
            refused.set(String::new());
            files.draft.set(Some(event_target_value(&ev)));
        }
    };
    let shows = move || {
        let line = files.draft.get_untracked().unwrap_or_default();
        if line.trim().is_empty() {
            files.name(None);
            keyboard::after(&[LIST]);
            return;
        }
        busy.set(true);
        refused.set(String::new());
        let ask = tried(&line);
        let p = store().project();
        let question = Question::new(async move { api::read(&p, "results", ask).await });
        asks.ask(0, question, move |r| {
            busy.set(false);
            let why = match r.map(|v| Shown::read(&v)) {
                Err(e) => Some(e.message),
                Ok(None) => Some(UNREADABLE.to_string()),
                Ok(Some(shown)) => shown.results.refused.or(shown.none),
            };
            match why {
                Some(why) => refused.set(why),
                None => {
                    files.name(Some(line));
                    keyboard::after(&[LIST]);
                }
            }
        });
    };
    let closes = move || {
        stops();
        refused.set(String::new());
        files.draft.set(None);
        keyboard::after(&[".run-named button", LIST]);
    };
    let closes = Callback::new(move |()| closes());
    let can_close = memo(named);
    view! {
        <form class="edit-form run-files" data-form=FORM on:submit=move |ev| { ev.prevent_default(); shows(); }
            on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" && !ev.is_composing() {
                ev.prevent_default();
                ev.stop_propagation();
                closes.run(());
            }>
            <label>"Files of a run"
                <input type="text" name="files" spellcheck="false" autocomplete="off" autocapitalize="off"
                    placeholder="build/results/*.xml 'my run.log'"
                    prop:value=move || files.draft.get().unwrap_or_default() on:input=typed
                    aria-invalid=move || (!refused.with(String::is_empty)).to_string() aria-describedby="run-files-said"/>
            </label>
            <p id="run-files-said" class:error-text=move || !refused.with(String::is_empty) class="muted" role="status">
                {part(move || refused.with(|r| match r.is_empty() {
                    true => "Names and patterns as in a shell, from where tyr webui was started; for this tab only. Empty: the files it was started with.".into_any(),
                    false => crate::shell::said(r),
                }))}
            </p>
            <div class="form-actions">
                <button type="submit" class="primary" aria-busy=move || busy.get().to_string()>{part(move || busy.get().then(crate::icons::spinner))}"Show"</button>
                {part(move || can_close.get().then(|| view! { <button type="button" on:click=move |_| closes.run(())>"Cancel"</button> }))}
                {part(move || busy.get().then(|| view! { <span class="muted small">"Judging the run…"</span> }))}
            </div>
        </form>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="0c562c12-acb3-4c21-96ca-7bd7e630bfb0" type="unittest">
    /// What the server tells of the files of a run is taken by the window it is told to: with files
    /// of its own a window hears of those alone, and without any of those of the start.
    /// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_window_hears_of_its_own_files() {
        let owner = Owner::new();
        owner.set();
        let files = Files::default();
        assert!(files.are_told(&[], 7));
        assert!(!files.are_told(&[6], 7));
        files.line.set((1, Some("a.log".into())));
        assert!(!files.are_told(&[], 7));
        assert!(files.are_told(&[6, 7], 7) && !files.are_told(&[6], 7));
        // What is asked of is what the window shows, and an answer counts the lines named.
        let code = include_str!("files.rs");
        assert_eq!(
            code.split("#[cfg(test)]")
                .next()
                .unwrap()
                .matches("*turn += 1")
                .count(),
            2
        );
        assert!(!code.contains(&["local", "_storage"].concat()));
    }
}
