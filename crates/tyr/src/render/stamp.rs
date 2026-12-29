//! The last line of a report with `--stamp`: tyr's version, the model and the commit.

use super::*;
use tyr_core::api::stamp::{ModelStamp, Stamp};
use tyr_core::vcs::Revision;

/// The hashes in the stamp's line: as many hex digits as name them in practice; the JSON
/// has them whole.
const SHORT: usize = 12;

fn short(h: &str) -> &str {
    h.char_indices().nth(SHORT).map_or(h, |(i, _)| &h[..i])
}

fn model_words(m: &ModelStamp) -> String {
    format!("model {} sha256 {}", m.file, short(&m.sha256))
}

fn revision_words(r: &Revision) -> String {
    let state = if r.dirty {
        "uncommitted changes"
    } else {
        "clean"
    };
    let left_out = left_out(r);
    match &r.commit {
        Some(c) => format!("commit {} ({state}{left_out})", short(c)),
        None => "no commit yet".to_string(),
    }
}

/// `, 3 files left out`, by a sparse checkout; nothing where the project has all its files.
pub(super) fn left_out(r: &Revision) -> String {
    match r.left_out {
        0 => String::new(),
        n => format!(", {} left out", count_of(n, "file")),
    }
}

/// The last line of a report with `--stamp`, nothing without it: `stamp: tyr 0.3.0
/// (4f2c9a1e07b3), model tyr-model.yaml sha256 3c1f…, commit 9b0d7e2a1c3f (clean)`, then
/// each external project after `;`.
pub(crate) fn stamp_line(s: &Styles, stamp: Option<&Stamp>) -> String {
    let Some(st) = stamp else {
        return String::new();
    };
    let mut parts = vec![match &st.build {
        Some(b) => format!("tyr {} ({})", st.tyr, short(b)),
        None => format!("tyr {}", st.tyr),
    }];
    parts.push(model_words(&st.model));
    parts.extend((st.known_gaps.as_ref()).map(|g| match g.sha256.is_empty() {
        true => format!("known gaps {} cannot be read", g.file),
        false => format!("known gaps {} sha256 {}", g.file, short(&g.sha256)),
    }));
    parts.extend(st.vcs.as_ref().map(revision_words));
    parts.extend(st.problem.clone());
    let mut line = parts.join(", ");
    for e in &st.externals {
        let mut about: Vec<String> = Vec::new();
        about.extend(e.model.as_ref().map(model_words));
        about.extend(e.vcs.as_ref().map(revision_words));
        about.extend(e.version.as_ref().map(|v| v.words()));
        about.extend(e.problem.clone());
        line.push_str(&format!("; external {}: {}", e.id, about.join(", ")));
    }
    format!("{}\n", s.dim(&format!("stamp: {line}")))
}
