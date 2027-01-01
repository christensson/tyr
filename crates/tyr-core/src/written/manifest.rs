//! What a report was made from: versions, digests, options and files.

use super::short;
use super::tree::*;
use crate::api::report::{ExternalVersion, Mode, ReportResult, VersionInfo};
use crate::api::stamp::{ExternalStamp, left_out};
use crate::vcs::Revision;

pub(super) fn facts(r: &ReportResult) -> Vec<(Line, Line)> {
    let m = &r.manifest;
    let mut out: Vec<(Line, Line)> = Vec::new();
    let mut put = |name: &str, value: Line| out.push((say(name), value));
    if let Some(name) = &r.project {
        put("project", data(name));
    }
    put(
        "tyr",
        match &m.build {
            Some(b) => data(&m.tyr).say(" (").code(short(b)).say(")"),
            None => data(&m.tyr),
        },
    );
    let digest = |file: &str, sha256: &str| code(file).say(" sha256 ").code(sha256);
    put("model", digest(&m.model.file, &m.model.sha256));
    if let Some(g) = &m.known_gaps {
        put(
            "known gaps",
            match g.sha256.is_empty() {
                true => code(&g.file).say(" cannot be read"),
                false => digest(&g.file, &g.sha256),
            },
        );
    }
    if let Some(v) = &m.vcs {
        put("commit", at_commit(v, |c| c, Line::default()));
    }
    if let Some(p) = &m.problem {
        put("version control", data(p));
    }
    put(
        "options",
        match r.options.is_empty() {
            true => say("none"),
            false => code(r.options.join(" ")),
        },
    );
    for f in &m.event_files {
        put("events", digest(&f.file, &f.sha256));
    }
    for e in &m.externals {
        let mut about = Vec::new();
        about.extend((e.model.as_ref()).map(|md| say("model sha256 ").code(short(&md.sha256))));
        about.extend((e.vcs.as_ref()).map(|v| at_commit(v, short, say("commit "))));
        about.extend(e.version_words().map(|v| data(&v)));
        about.extend(e.problem.as_deref().map(data));
        out.push((say("external ").code(&e.id), Line::join(about, ", ")));
    }
    if let Some(b) = &r.base {
        let label = match r.mode {
            Mode::Baseline => "since",
            Mode::Change => "base",
        };
        out.push((say(label), version(b, &[])));
    }
    if let Some(h) = &r.head {
        let now = match h.rev == "working tree" {
            true => &m.externals[..],
            false => &[],
        };
        out.push((say("head"), version(h, now)));
    }
    if !r.scope.is_empty() {
        let scope = Line::join(r.scope.iter().map(code), ", ");
        out.push((say("scope"), scope));
    }
    out
}

/// A project's commit, after `before`, and whether its files are those of it.
fn at_commit(r: &Revision, id: fn(&str) -> &str, before: Line) -> Line {
    let Some(c) = &r.commit else {
        return say("no commit yet");
    };
    let state = match r.dirty {
        true => "uncommitted changes",
        false => "clean",
    };
    (before.code(id(c))).say(format!(" ({state}{})", left_out(r)))
}

/// An external project's commit at a version of this one and the version named of it:
/// `0427f7fd` (version v2.0). `now` are the projects as they are here, where that is the
/// version: their files may differ from their commit.
pub(super) fn external_at(e: Option<&ExternalVersion>, now: &[ExternalStamp]) -> Line {
    let named = e.and_then(|e| match now.iter().find(|n| n.id == e.id) {
        Some(n) => n.version_words(),
        None => Some(e.version.as_ref()?.words(e.commit.as_deref())),
    });
    match (e.and_then(|e| e.commit.as_deref()), named) {
        (Some(c), Some(n)) => code(short(c)).say(" (").data(&n).say(")"),
        (Some(c), None) => code(short(c)),
        (None, Some(n)) => say("(as it is now, ").data(&n).say(")"),
        (None, None) => say("(as it is now)"),
    }
}

fn version(v: &VersionInfo, now: &[ExternalStamp]) -> Line {
    let mut parts = vec![data(&v.rev)];
    parts.extend((v.commit.as_ref()).map(|c| say("commit ").code(short(c))));
    parts.extend(v.model.as_ref().map(|m| {
        let sha256 = short(&m.sha256);
        say("model ").code(&m.file).say(" sha256 ").code(sha256)
    }));
    for e in &v.externals {
        parts.push(code(&e.id).say(" at ").and(external_at(Some(e), now)));
    }
    Line::join(parts, ", ")
}
