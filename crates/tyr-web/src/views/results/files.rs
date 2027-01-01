//! The files of a run that this browser tab shows, named in Results in one line, the version they
//! are judged at, and the form for both. They are kept for the tab alone, over a reload too; the server says whether it reads them.

use super::*;
use crate::keyboard;
use crate::latest::{Latest, Question};

/// What the form is to the keyboard: letters typed as it is drawn again go on into it.
const FORM: &str = "run-files";
const INPUT: &str = ".run-files input";

/// Files in one line, empty for those of the start, and the version to judge them at, empty for
/// the project as it is now.
type Named = (String, String);

/// The files this tab named, and what is typed for others.
#[derive(Clone, Copy)]
pub struct Files {
    /// How many times it named some, and those shown; `None`: those of the start, at its version.
    pub line: RwSignal<(u64, Option<Named>)>,
    /// What is typed, while the form is open; kept while another view is shown.
    draft: RwSignal<Option<Named>>,
    /// The draft is to be shown at once, without the user's Show.
    submit: RwSignal<bool>,
    /// The project they are of: the one the server was started in.
    home: StoredValue<String>,
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn key(home: &str) -> String {
    format!("tyr-run-files {home}")
}

/// As the tab keeps them: neither holds a line break. Without one they are files alone, as an
/// earlier tyr kept them.
fn stored((line, at): &Named) -> String {
    format!("{line}\n{at}")
}

fn of_stored(s: &str) -> Named {
    let (line, at) = s.split_once('\n').unwrap_or((s, ""));
    (line.to_string(), at.to_string())
}

impl Default for Files {
    fn default() -> Files {
        Files {
            line: RwSignal::new((0, None)),
            draft: RwSignal::new(None),
            submit: RwSignal::new(false),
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
            *line = was.as_deref().map(of_stored);
        });
    }

    fn name(self, new: Option<Named>) {
        if let Some(s) = storage() {
            let key = self.home.with_value(|h| key(h));
            let _ = match &new {
                Some(l) => s.set_item(&key, &stored(l)),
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

/// The files of the start, as one line, and its version.
fn of_the_start() -> Named {
    (store().hello)
        .with(|h| Some((h.as_ref()?.events.clone(), h.as_ref()?.events_head.clone())))
        .unwrap_or_default()
}

/// What the tab names by the line and version `typed`; `None` where they are those of the `start`,
/// which it then follows and no second time has judged.
fn to_name(typed: Named, start: &Named) -> Option<Named> {
    let (line, at) = (typed.0.trim(), typed.1.trim());
    let line = if line == start.0 { "" } else { line };
    (!line.is_empty() || at != start.1).then(|| (line.to_string(), at.to_string()))
}

/// What is shown: the files `named` in this tab, else those of the `start`.
fn shown_of(named: Option<Named>, start: Named) -> Named {
    match named {
        Some((line, at)) if line.trim().is_empty() => (start.0, at),
        Some(own) => own,
        None => start,
    }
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
    at_home() && (store().run_files.line.with(|l| l.1.is_some()) || !of_the_start().0.is_empty())
}

/// The run that this tab shows, for a report with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunShown {
    /// Its files, in one line as a shell reads them.
    pub line: String,
    /// The version they are judged at, empty for the project as it is now.
    pub at: String,
    /// Other files than those of the start, named in this tab.
    pub own: bool,
}

fn run_of(named: Option<Named>, start: Named) -> Option<RunShown> {
    let of_start = start.0.clone();
    let (line, at) = shown_of(named, start);
    let own = line != of_start;
    (!line.trim().is_empty()).then_some(RunShown { line, at, own })
}

/// The run shown in the project it is of; `None` where there is none, or its model has no events.
pub fn run_shown() -> Option<RunShown> {
    let s = store();
    let here = s.served().is_some_and(|p| p.home && p.events);
    let named = s.run_files.line.with(|l| l.1.clone());
    here.then(|| run_of(named, of_the_start())).flatten()
}

/// What a line asks: whether the server reads its files and has the version, which it then keeps
/// for this window beside those shown.
fn tried((line, at): &Named) -> Value {
    let mut ask = files_asked();
    if let Some(o) = ask.as_object_mut() {
        o.insert("files".into(), line.as_str().into());
        o.insert("head".into(), at.as_str().into());
        o.insert("try".into(), true.into());
    }
    ask
}

/// The button that opens the form, or the form.
pub(super) fn form() -> AnyView {
    let files = store().run_files;
    let home = memo(at_home);
    let shown = memo(move || shown_of(files.line.with(|l| l.1.clone()), of_the_start()));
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
        let (line, at) = shown.get();
        let at = (!at.is_empty()).then(|| {
            view! { <span class="muted">"at version"</span><code>{at}</code> }
        });
        home.get().then(|| {
            view! {
                <p class="run-named"><span class="muted">"Files"</span><code>{line}</code>{at}
                    <button class="sm" data-opens=FORM on:click=move |_| opens()
                        title="Name other result files for this tab, or the version to judge them at">{icon(Icon::Pencil)}"Change"</button>
                    {crate::report::button()}</p>
            }
            .into_any()
        })
    })
}

/// Judges the files shown at the commit `at` they were made on, as if the user typed it: refused,
/// they stay as they are and the form says why.
pub(super) fn judge_at(at: String) {
    let files = store().run_files;
    let shown = shown_of(files.line.with_untracked(|l| l.1.clone()), of_the_start());
    files.draft.set(Some((shown.0, at)));
    files.submit.set(true);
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
        Callback::new(move |(is_at, value): (bool, String)| {
            // What comes of the line before is not wanted any more.
            stops();
            refused.set(String::new());
            files.draft.update(|d| {
                let d = d.get_or_insert_with(|| ("".into(), of_the_start().1));
                *(if is_at { &mut d.1 } else { &mut d.0 }) = value;
            });
        })
    };
    let shows = move || {
        let draft = files.draft.get_untracked().unwrap_or_default();
        let named = to_name(draft, &of_the_start());
        let Some(named) = named else {
            files.name(None);
            keyboard::after(&[LIST]);
            return;
        };
        busy.set(true);
        refused.set(String::new());
        let ask = tried(&named);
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
                    files.name(Some(named));
                    keyboard::after(&[LIST]);
                }
            }
        });
    };
    let shows = StoredValue::new(shows);
    crate::effects::effect(move || {
        if files.submit.get() {
            files.submit.set(false);
            untrack(|| shows.with_value(|s| s()));
        }
    });
    let closes = move || {
        stops();
        refused.set(String::new());
        files.draft.set(None);
        keyboard::after(&[".run-named button", LIST]);
    };
    let closes = Callback::new(move |()| closes());
    let can_close = memo(named);
    // Without version control there is no other version than that of now.
    let at_field = memo(move || {
        store().served().is_some_and(|p| p.vcs)
            || files
                .draft
                .with(|d| d.as_ref().is_some_and(|d| !d.1.is_empty()))
    });
    let field = move |is_at: bool, label: &'static str, example: &'static str| {
        let value = move || {
            let draft = files.draft.get().unwrap_or_default();
            if is_at { draft.1 } else { draft.0 }
        };
        view! {
            <label>{label}
                <input type="text" name=if is_at { "head" } else { "files" } spellcheck="false" autocomplete="off" autocapitalize="off"
                    placeholder=example prop:value=value on:input=move |ev| typed.run((is_at, event_target_value(&ev)))
                    aria-invalid=move || (!refused.with(String::is_empty)).to_string() aria-describedby="run-files-said"/>
            </label>
        }
        .into_any()
    };
    view! {
        <form class="edit-form run-files" data-form=FORM on:submit=move |ev| { ev.prevent_default(); shows.with_value(|s| s()); }
            on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" && !ev.is_composing() {
                ev.prevent_default();
                ev.stop_propagation();
                closes.run(());
            }>
            {field(false, "Files of a run", "build/results/*.xml 'my run.log'")}
            {part(move || at_field.get().then(|| field(true, "At version", "a tag or commit; empty: the project as it is now")))}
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
        files.line.set((1, Some(("a.log".into(), String::new()))));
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

    /// <tyr-item id="1f10873e-c324-46ef-85d0-d1acdd2a0181" type="unittest">
    /// A report is offered with the run this tab shows, in the line and at the version shown: that of
    /// the start, or the tab's own, also where only the version is; and with none where no files are named.
    /// <tyr-link type="verifies" target="975a186b-f584-4a74-9884-aacaa81e8fa0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_report_takes_the_run_shown() {
        let of = |line: &str, at: &str| (line.to_string(), at.to_string());
        let run = |line: &str, at: &str, own| {
            Some(RunShown {
                line: line.into(),
                at: at.into(),
                own,
            })
        };
        let start = of("s.log", "v1");
        assert_eq!(run_of(None, start.clone()), run("s.log", "v1", false));
        let named = Some(of("", "v2"));
        assert_eq!(run_of(named, start.clone()), run("s.log", "v2", false));
        let named = Some(of("a.log", ""));
        assert_eq!(run_of(named, start), run("a.log", "", true));
        assert_eq!(run_of(None, of("", "")), None);
        assert_eq!(run_of(Some(of(" ", "v2")), of("", "")), None);
    }

    /// <tyr-item id="f29abc45-e9d7-42b0-805e-5260b66a2750" type="unittest">
    /// The files and the version a tab named are kept and read back as they are, and what an
    /// earlier tyr kept as files alone is judged by the project as it is now. Shown is the
    /// version named, also over that of the start and with its files; nothing named shows both of
    /// the start. A question names the version typed, and the line above the results shows it.
    /// <tyr-link type="verifies" target="ca6c8fd3-2164-4dfd-8c69-266f73219473"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_tab_keeps_files_and_their_version() {
        let of = |line: &str, at: &str| (line.to_string(), at.to_string());
        for named in [
            of("'a b.log' c.log", "v1"),
            of("a.log", ""),
            of("", "v1"),
            of("", ""),
        ] {
            assert_eq!(of_stored(&stored(&named)), named);
        }
        assert_eq!(of_stored("a.log"), of("a.log", ""));
        let start = of("s.log", "v1");
        for (named, shown) in [
            (None, of("s.log", "v1")),
            (Some(of("", "")), of("s.log", "")),
            (Some(of(" ", "v2")), of("s.log", "v2")),
            (Some(of("a.log", "")), of("a.log", "")),
            (Some(of("a.log", "v2")), of("a.log", "v2")),
        ] {
            assert_eq!(shown_of(named, start.clone()), shown);
        }
        // Back at what the server was started with, the tab names nothing of its own.
        for typed in [of("s.log", "v1"), of(" ", " v1 ")] {
            assert_eq!(to_name(typed, &start), None);
        }
        assert_eq!(to_name(of("s.log", ""), &start), Some(of("", "")));
        assert_eq!(
            to_name(of(" a.log ", "v1"), &start),
            Some(of("a.log", "v1"))
        );
        let code = include_str!("files.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        for part in [
            r#"o.insert("head".into(), at.as_str().into())"#,
            r#""at version"</span><code>{at}</code>"#,
            "let ask = tried(&named);",
            "files.name(Some(named));",
        ] {
            assert!(code.contains(part), "{part}");
        }
    }
}
