//! `POST …/ops/save_report`: a report of the project shown as the text of a file, for the web
//! UI's Report dialog (ADR 0041). The browser saves it: no address of this server's serves it, so it
//! can never open as a page of tyr's own. The text is the core's, the same as `tyr report --out`
//! writes, and the answer names the command that does.
//!
//! The dangerous error is a report of files that are others by now. So the files are looked at
//! before, as for an assistant, and again after: one made while they changed is made once more, and
//! then refused.

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderValue, header};
use axum::response::Response;
use tyr_core::api::report::{ReportArgs, report};
use tyr_core::api::wire::{SaveReportArgs, SavedReport};
use tyr_core::api::{Home, Workspace, events::results};
use tyr_core::err;
use tyr_core::vcs::{Watched, once};
use tyr_core::written::verdict_line;

use crate::hub::{Hub, Project};
use crate::{App, answer, asked};

/// The options the server was started with that say where the project is, and where that was.
#[derive(Debug, Clone, Default)]
pub struct Started {
    /// `-C` and each `--project-path`, with what was given.
    pub global: Vec<(&'static str, String)>,
    /// `--project`.
    pub project: Option<String>,
    /// The project that opened this one as its external, through whose version control the
    /// command reads the history of one that names none.
    pub home: Option<Home>,
    /// The folder it was started in.
    pub dir: PathBuf,
}

pub(crate) async fn save_report(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let mut r = match asked("save_report", &body) {
        Ok(ask) => {
            let (out, revision) = app.hub.saved_report(&project, ask).await;
            answer(out, revision)
        }
        Err(refused) => *refused,
    };
    for (k, v) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        r.headers_mut().insert(k, HeaderValue::from_static(v));
    }
    r
}

impl Hub {
    /// The report `ask` is for, of `project` as its files are, and its revision.
    async fn saved_report(
        self: &Arc<Self>,
        project: &str,
        ask: SaveReportArgs,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        for _ in 0..2 {
            let p = match self.project(project) {
                Ok(p) => p,
                Err(e) => return (Err(e), 0),
            };
            self.look_before_read(&p).await;
            // Served from another folder since.
            let p = self.project(project).unwrap_or(p);
            let (hub, ask) = (self.clone(), ask.clone());
            let work = move || (hub.made_once(&p, &ask), p.revision());
            match self.reading(work).await {
                Ok((Ok(None), _)) => {}
                Ok((Ok(Some(saved)), revision)) => {
                    let saved = serde_json::to_value(saved);
                    return (saved.map_err(|e| err!(Internal, "{e}")), revision);
                }
                Ok((Err(e), revision)) => return (Err(e), revision),
                Err(e) => return (Err(e), 0),
            }
        }
        let why = err!(
            Busy,
            "files of the project changed while the report was made, twice: make it again when \
             nothing writes"
        );
        (Err(why), 0)
    }

    /// The report of `p` as it is published; `None` when its files or the history changed
    /// meanwhile, and the report may hold something of both states.
    fn made_once(
        &self,
        p: &Project,
        ask: &SaveReportArgs,
    ) -> tyr_core::Result<Option<SavedReport>> {
        // Never the state before in silence.
        if let Some(b) = p.served().broken {
            return Err(err!(Model, "{}", b.message));
        }
        let named = self.named();
        let Some((read, disk)) = p.as_read() else {
            return Err(p
                .workspace()
                .err()
                .unwrap_or_else(|| err!(Busy, "not read yet")));
        };
        let mut ws = self.seen_from_home(p, read.clone());
        if let (true, Some(home)) = (p.home, &self.started.home) {
            ws = ws.with_home(Some(home.clone()));
        }
        let args = self.report_args(p, &mut ws, ask)?;
        // Each project loaded, and the one that an external's history is read through.
        let home = self.home().workspace().ok().map(|(h, _)| h);
        let world = ws.snapshot().world();
        let models = || {
            let members = world.members.iter().flatten();
            (members.map(|m| &m.project.model)).chain(home.iter().map(|h| &h.project().model))
        };
        // A project whose model names no version control is read through that of the one it is
        // opened from: its history is looked at too.
        let opener = self.started.home.as_ref().and_then(|h| h.vcs);
        let through = models().find_map(|m| m.vcs).or(opener);
        let read_as = || models().map(|m| (m, m.vcs.or(through)));
        let mut history = Watched::default();
        let before = history.look_as(read_as(), true);
        let made = {
            let _once = once();
            report(&ws, &args).map(|r| {
                let name = r.file_name(ask.form);
                SavedReport {
                    text: r.file(ask.form),
                    says: verdict_line(&r).map(|l| l.trim_end().to_string()),
                    uncommitted: r.manifest.vcs.as_ref().is_some_and(|v| v.dirty),
                    command: self.report_command(p, &args, ws.locations().skip, &name),
                    name,
                }
            })
        };
        #[cfg(test)]
        if let Some(hook) = self.made.lock().unwrap().clone() {
            hook();
        }
        // A refusal may come of the change too.
        match self.differs(&read, &disk, &named) || history.look_as(read_as(), true) != before {
            true => Ok(None),
            false => made.map(Some),
        }
    }

    /// The arguments of `tyr report` that `ask` is, and `ws` as the command finds a run's files.
    fn report_args(
        &self,
        p: &Project,
        ws: &mut Workspace,
        ask: &SaveReportArgs,
    ) -> tyr_core::Result<ReportArgs> {
        // Each field: a new one is not forgotten here.
        let SaveReportArgs {
            form: _,
            base,
            head,
            strict,
            run,
            files,
        } = ask;
        let given = |v: &Option<String>| {
            let v = v.as_deref().map(str::trim);
            v.filter(|v| !v.is_empty()).map(str::to_string)
        };
        let events = match run {
            false => Vec::new(),
            true if !p.home => {
                return Err(err!(
                    InvalidInput,
                    "{}",
                    results::named_elsewhere(&self.home().name())
                ));
            }
            true => {
                if let Some(opened) = self.runs.opened() {
                    *ws = ws.clone().opened_as(opened);
                }
                self.runs.named_by(files.as_deref())?
            }
        };
        Ok(ReportArgs {
            // As Impact: blank is the last commit, never a baseline in place of a change.
            base: (base.as_ref()).map(|_| given(base).unwrap_or_else(|| "HEAD".into())),
            head: given(head),
            strict: *strict,
            events,
            ..ReportArgs::default()
        })
    }

    /// The command that writes the report `args` of `p` into `name`, run where the server was
    /// started.
    fn report_command(
        &self,
        p: &Project,
        args: &ReportArgs,
        skip: bool,
        name: &str,
    ) -> tyr_core::shell::Word {
        let Started {
            global,
            project,
            home: _,
            dir,
        } = &self.started;
        let home = self.home().dir.display().to_string();
        let mut all: Vec<(&str, &str)> = global.iter().map(|(n, v)| (*n, v.as_str())).collect();
        match (p.home, project) {
            (true, None) => {}
            (true, Some(opened)) => all.push(("--project", opened)),
            (false, opened) => {
                // One that the project opened with `--project` uses: that one's folder.
                if opened.is_some() {
                    all.retain(|(n, _)| *n != "-C");
                    all.insert(0, ("-C", &home));
                }
                all.push(("--project", &p.id));
            }
        }
        // `--out` counts from the folder of `-C`, which may be a project nobody named.
        let whole = dir.join(name).display().to_string();
        let out = match all.iter().any(|(n, _)| *n == "-C") {
            true => whole.as_str(),
            false => name,
        };
        args.command(&all, skip, out)
    }
}
