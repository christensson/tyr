//! The Report dialog: a baseline or change report of the project shown, made by the server
//! (`ops/save_report`) and saved by the browser as a file. Nothing of the report is shown here: its
//! text goes into a [`web_sys::Blob`] of a type that no browser draws, and into no page (ADR 0041).
//!
//! What stands under the buttons is of the options above it: a change of these ends the
//! request on its way and takes the file named there away.

use std::time::Duration;

use tyr_core::api::flags_in_words;
use tyr_core::api::wire::{SaveReportArgs, SavedReport};
use tyr_core::shell::{WHY_NO_COMMAND, Word};
use tyr_core::written::Form;
use wasm_bindgen::{JsCast, JsValue};

use crate::api;
use crate::effects::{effect, memo};
use crate::icons::{Icon, icon, spinner};
use crate::latest::{Latest, Question};
use crate::prelude::*;
use crate::shell::{copy, loading, said};
use crate::state::{Persp, Route, store};
use crate::views::results::files::{RunShown, run_shown};

/// What the form is to the keyboard. Not the operation's name: nothing of its result is read by name.
const FORM: &str = "save-report";
/// What takes the keyboard by Tab: of the two kinds the chosen one, as the browser has it.
const STOPS: &str =
    "button, a[href], input:not([type=radio]), input[type=radio]:checked, [tabindex='0']";
/// How long a file's address stays after the dialog is done with it (ms): the browser may still
/// read it, or ask the user where to put it.
const KEPT: Duration = Duration::from_secs(60);

/// What the dialog opens with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opening {
    change: bool,
    /// The version a change is compared with, empty for the last commit.
    since: String,
}

impl Opening {
    /// Where the user is: in Impact the change since the version its list compares with, which the
    /// address has (one only typed is not compared yet), elsewhere a baseline.
    fn at(r: &Route) -> Opening {
        let change = r.persp == Persp::Impact;
        let base = r.base.clone().filter(|_| change);
        Opening {
            change,
            since: base.unwrap_or_default(),
        }
    }
}

pub fn open() {
    let s = store();
    s.report.set(Some(s.route.with_untracked(Opening::at)));
}

/// The button that opens the dialog, the same wherever it stands.
pub fn button() -> AnyView {
    view! {
        <button type="button" class="sm" aria-haspopup="dialog" on:click=|_| open()
            title="Save a baseline or change report as a file, to hand on or to post (tyr report)">{icon(Icon::File)}"Report…"</button>
    }
    .into_any()
}

/// What is chosen in the form; each kind keeps its own version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Chosen {
    change: bool,
    since: String,
    of: String,
    run: bool,
    strict: bool,
}

/// The question for what is chosen, as the form shows it: without version control (`vcs`) a
/// baseline of the files as they are, and a run only where the line of its files stands.
fn asked(c: &Chosen, vcs: bool, run: Option<&RunShown>) -> SaveReportArgs {
    let change = c.change && vcs;
    let of = c.of.trim();
    let run = run.filter(|_| c.run && !change);
    SaveReportArgs {
        form: Form::default(),
        base: change.then(|| c.since.trim().to_string()),
        head: (vcs && !change && !of.is_empty()).then(|| of.to_string()),
        strict: c.strict,
        run: run.is_some(),
        files: run.and_then(|r| r.own.then(|| r.line.clone())),
    }
}

/// A report made, its text in the file at `address`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ready {
    address: String,
    name: String,
    size: String,
    says: Option<String>,
    uncommitted: bool,
    command: Word,
}

/// How much `bytes` are: "812 bytes", "412 kB", "3.5 MB".
fn size(bytes: usize) -> String {
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..999_500 => format!("{} kB", (bytes + 500) / 1_000),
        _ => {
            let tenths = (bytes + 50_000) / 100_000;
            format!("{}.{} MB", tenths / 10, tenths % 10)
        }
    }
}

/// The address of a file that holds `text`.
fn file_of(text: &str) -> Option<String> {
    let parts = js_sys::Array::of1(&JsValue::from_str(text));
    let kind = web_sys::BlobPropertyBag::new();
    // Never a type that a browser draws: opened by its address it would be a page of tyr's.
    kind.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &kind).ok()?;
    web_sys::Url::create_object_url_with_blob(&blob).ok()
}

/// As a click on a link to the file at `address`.
fn download(address: &str, name: &str) {
    let link = (web_sys::window().and_then(|w| w.document()))
        .and_then(|d| d.create_element("a").ok())
        .and_then(|a| a.dyn_into::<web_sys::HtmlAnchorElement>().ok());
    if let Some(a) = link {
        a.set_href(address);
        a.set_download(name);
        a.click();
    }
}

/// The report `r` handed to the browser as a file.
fn saved(r: SavedReport) -> Result<Ready, String> {
    let Some(address) = file_of(&r.text) else {
        return Err(tyr_core::hint!(
            "The browser can't make a file of it. The same on the command line: `{}`",
            r.command
        ));
    };
    download(&address, &r.name);
    Ok(Ready {
        address,
        size: size(r.text.len()),
        name: r.name,
        says: r.says,
        uncommitted: r.uncommitted,
        command: r.command,
    })
}

/// The dialog while it is open; a switch to another project closes it.
pub fn dialog() -> AnyView {
    let s = store();
    let project = memo(move || s.route.with(|r| r.project.clone()));
    effect(move || {
        // Read, not only tracked: a memo that nobody read hears of no change.
        project.with(|_| ());
        s.report.set(None);
    });
    part(move || s.report.get().map(|o| untrack(|| form(o))))
}

fn form(from: Opening) -> AnyView {
    let s = store();
    let close = move || s.report.set(None);
    let vcs = memo(move || s.served().is_some_and(|p| p.vcs));
    let run = memo(run_shown);
    let chosen = RwSignal::new(Chosen {
        change: from.change,
        since: from.since,
        // The run is judged in the report at the version it is judged at in Results.
        of: run.with_untracked(|r| r.as_ref().map(|r| r.at.clone()).unwrap_or_default()),
        run: true,
        strict: false,
    });
    let change = memo(move || vcs.get() && chosen.with(|c| c.change));
    let ask = memo(move || chosen.with(|c| run.with(|r| asked(c, vcs.get(), r.as_ref()))));
    // The form that is being made, and what came of the last one.
    let making = RwSignal::new(None::<Form>);
    let made = RwSignal::new(None::<Result<Ready, String>>);
    let drops = move || {
        let was = made.try_update(Option::take).flatten();
        if let Some(Ok(r)) = was {
            set_timeout(
                move || {
                    let _ = web_sys::Url::revoke_object_url(&r.address);
                },
                KEPT,
            );
        }
    };
    let asks = Latest::of_view();
    on_cleanup(drops);
    let saves = {
        let asks = asks.clone();
        move |form: Form| {
            if making.with_untracked(Option::is_some) {
                return;
            }
            drops();
            making.set(Some(form));
            let ask = SaveReportArgs {
                form,
                ..ask.get_untracked()
            };
            let (p, ask) = (s.project(), serde_json::json!(ask));
            let question =
                Question::new(
                    async move { api::op_as::<SavedReport>(&p, "save_report", ask).await },
                );
            asks.ask(0, question, move |r| {
                making.set(None);
                made.set(Some(match r {
                    Err(e) => Err(flags_in_words(&e.message)),
                    Ok((r, _)) => saved(r),
                }));
            });
        }
    };
    let saves = Callback::new(saves);
    // Other options: what was made, or is being made, is not of them.
    Effect::new(move |was: Option<()>| {
        // Read, not only tracked: a memo's first value, made by the first save, is a change to it.
        ask.with(|_| ());
        if was.is_some() {
            asks.forget();
            making.set(None);
            drops();
        }
    });
    // In a low window it comes below the dialog's edge.
    let said_at: NodeRef<leptos::html::Div> = NodeRef::new();
    effect(move || {
        let says = making.with(Option::is_some) || made.with(Option::is_some);
        if let Some(e) = said_at.get().filter(|_| says) {
            crate::keyboard::drawn(move || {
                let o = web_sys::ScrollIntoViewOptions::new();
                o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                e.scroll_into_view_with_scroll_into_view_options(&o);
                true
            });
        }
    });
    crate::keyboard::to(&[
        "[data-form=save-report] input:checked",
        "[data-form=save-report] [data-save]",
    ]);
    let several = memo(move || {
        let many = s
            .hello
            .with(|h| h.as_ref().is_some_and(|h| h.projects.len() > 1));
        s.served().filter(|_| many).map(|p| p.name)
    });
    view! {
        // Pressed, not clicked: words chosen in the dialog with the mouse let go outside it keep it.
        <div class="overlay" on:mousedown=move |ev| { ev.prevent_default(); close(); }>
            <div class="dialog report" role="dialog" aria-modal="true" aria-labelledby="report-title" tabindex="-1"
                on:mousedown=|ev| ev.stop_propagation() on:keydown=stays>
                <h2 id="report-title">"Report"<button type="button" class="icon" title="Close (Esc)" aria-label="Close" on:click=move |_| close()>{icon(Icon::X)}</button></h2>
                {part(move || several.get().map(|p| view! { <p class="of-project muted">"Of "<b>{p}</b></p> }))}
                <form class="edit-form" data-form=FORM on:submit=move |ev| { ev.prevent_default(); saves.run(Form::Html); }
                    on:keydown=|ev| crate::leave::saves(&ev)>
                    {part(move || match vcs.get() {
                        true => kinds(chosen, change),
                        false => view! { <p class="muted">"A baseline: the project as its files are now."</p> }.into_any(),
                    })}
                    {part(move || vcs.get().then(|| version(chosen, change.get())))}
                    {part(move || run.get().filter(|_| !change.get()).map(|r| view! {
                        <label class="check"><input type="checkbox" prop:checked=move || chosen.with(|c| c.run)
                            on:change=move |ev| chosen.update(|c| c.run = event_target_checked(&ev))/><span>"With the test results of "<code>{r.line}</code></span></label>
                    }))}
                    <label class="check"><input type="checkbox" prop:checked=move || chosen.with(|c| c.strict)
                        on:change=move |ev| chosen.update(|c| c.strict = event_target_checked(&ev))/><span>"Judge strictly, as "<code>"tyr check --strict"</code></span></label>
                    <div class="form-actions">
                        {save(Form::Html, making, saves)}
                        {save(Form::Markdown, making, saves)}
                        <button type="button" on:click=move |_| close()>{part(move || if made.with(|m| matches!(m, Some(Ok(_)))) { "Close" } else { "Cancel" })}</button>
                    </div>
                    <p class="muted small">"HTML: one page for any browser, to hand on. Markdown: to post on a code host."</p>
                </form>
                <div class="report-said" role="status" node_ref=said_at>
                    {part(move || making.get().map(|_| loading("Making the report…")))}
                    {part(move || made.get().map(|m| match m {
                        Err(why) => view! { <p class="error-text">{said(&why)}</p> }.into_any(),
                        Ok(r) => ready(r),
                    }))}
                </div>
            </div>
        </div>
    }
    .into_any()
}

/// Tab stays in the dialog, from its last control to its first and back.
fn stays(ev: web_sys::KeyboardEvent) {
    if ev.key() != "Tab" {
        return;
    }
    let Some(dialog) = crate::shell::around(&ev, ".dialog") else {
        return;
    };
    let stops = crate::keyboard::in_it(&dialog, STOPS);
    let at = crate::keyboard::at();
    let at = stops
        .iter()
        .position(|e| at.as_ref().is_some_and(|a| a.is_same_node(Some(e))));
    if let Some(e) = wraps(stops.len(), at, ev.shift_key()).and_then(|k| stops.get(k)) {
        ev.prevent_default();
        crate::keyboard::give(e);
    }
}

/// Which of `n` controls Tab goes to from the one `at` (`None`: the dialog itself) where the
/// browser would leave the dialog.
fn wraps(n: usize, at: Option<usize>, back: bool) -> Option<usize> {
    let last = n.checked_sub(1)?;
    match (at, back) {
        (None | Some(0), true) => Some(last),
        (Some(k), false) if k == last => Some(0),
        _ => None,
    }
}

fn kinds(chosen: RwSignal<Chosen>, change: Memo<bool>) -> AnyView {
    let kind = move |of_change: bool, name: &'static str, what: &'static str| {
        view! {
            <label class="check"><input type="radio" name="kind" prop:checked=move || change.get() == of_change
                on:change=move |_| chosen.update(|c| c.change = of_change)/><span><b>{name}</b>" "<span class="muted">{what}</span></span></label>
        }
        .into_any()
    };
    view! {
        <div class="kinds" role="radiogroup" aria-label="Which report">
            {kind(false, "Baseline", "the project at one version")}
            {kind(true, "Change", "what changed since a version")}
        </div>
    }
    .into_any()
}

/// The field of the version, of a change the one it is compared with.
fn version(chosen: RwSignal<Chosen>, change: bool) -> AnyView {
    let (label, example) = match change {
        true => ("Since version", "HEAD (a branch, tag or commit)"),
        false => (
            "Of version",
            "the files as they are now (or a branch, tag or commit)",
        ),
    };
    let value = move || {
        chosen.with(|c| {
            if change {
                c.since.clone()
            } else {
                c.of.clone()
            }
        })
    };
    view! {
        <label>{label}<input type="text" name="version" spellcheck="false" autocomplete="off" autocapitalize="off" placeholder=example prop:value=value
            on:input=move |ev| chosen.update(|c| *(if change { &mut c.since } else { &mut c.of }) = event_target_value(&ev))/></label>
    }
    .into_any()
}

/// The button that saves the report in `form`. It keeps the keyboard while one is made.
fn save(form: Form, making: RwSignal<Option<Form>>, saves: Callback<Form>) -> AnyView {
    let html = form == Form::Html;
    let (kind, words) = match html {
        true => ("submit", "Save as HTML"),
        false => ("button", "Save as Markdown"),
    };
    view! {
        <button type=kind class:primary=html data-save=html.then_some("") aria-busy=move || making.with(Option::is_some).to_string()
            on:click=move |_| if !html { saves.run(form) }>{part(move || (making.get() == Some(form)).then(spinner))}{words}</button>
    }
    .into_any()
}

/// What is said of a report made. Whether the browser kept it the page can't know, so the link
/// stands by: a click the browser always follows, also where the report took long to make.
fn ready(r: Ready) -> AnyView {
    let same = match r.command.text().map(str::to_string) {
        Some(command) => {
            let shown = command.clone();
            view! {
                <div class="same"><p class="muted">"The same on the command line, where tyr webui was started:"</p>
                    <code>{shown}</code>
                    <button type="button" class="sm" title="Copy the command" on:click=move |_| copy(&command, "the command")>{icon(Icon::Copy)}"Copy"</button></div>
            }
            .into_any()
        }
        None => view! { <p class="muted">{WHY_NO_COMMAND}" The file made here is the same."</p> }
            .into_any(),
    };
    view! {
        <p>"Ready: "<b>{r.name.clone()}</b>{format!(", {}. Your browser puts it with its downloads.", r.size)}</p>
        <p>"Nothing there? "<a href=r.address download=r.name>"Save it again"</a></p>
        {r.says.map(|s| view! { <p>{format!("The report says: {s}")}</p> })}
        {r.uncommitted.then(|| view! { <p>"Made with uncommitted changes: it can't be made again from a commit."</p> })}
        {same}
    }
    .into_any()
}

#[cfg(test)]
mod tests;
