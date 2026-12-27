//! Where an item goes in a file: under a heading, next to an item or above code, for
//! `create` and `move`, and for the front ends that offer the places ([`outline`]).

use std::path::Path;

pub use crate::edit::places::{
    At, Chapter, ChapterArgs, ChapterAt, ChapterOf, ChapterPlace, ChapterPlaces, Code, Heading,
    Outline, Part, Place, PlaceArgs, Stays, is_title, told_apart,
};

use super::Workspace;
use crate::{Error, ErrorKind, Result, bail};

/// The document or source file `file` (as an argument names it) as the places an item can go
/// to: its headings with what stands under each, or its code with the items above it, their
/// words, and [`Outline::places`]. Refused where nothing can go: a file that is not written
/// ([`crate::edit::writable`]).
pub fn outline(ws: &Workspace, file: &str) -> Result<Outline> {
    let (path, _) = super::document::rel_file(ws, file)?;
    crate::edit::writable(&ws.project().model, &path)?;
    outline_now(ws, file)
}

/// [`outline`] to find a place chosen before: also of a file that is not written any more, so
/// that the write says why, not that the place is gone.
pub fn outline_now(ws: &Workspace, file: &str) -> Result<Outline> {
    let (path, rel) = super::document::rel_file(ws, file)?;
    // Refused as `doc` refuses it: a link to a file outside the project.
    super::document::read(ws.project(), &rel)?;
    crate::edit::places::outline(&ws.project().model, &path)
}

/// The arguments that say where, checked together: `under` with `first` and `line`.
pub(super) fn check_args(under: Option<&str>, first: bool, beside: &[(&str, bool)]) -> Result<()> {
    if under.is_none() {
        if first {
            bail!(
                InvalidInput,
                "`first` goes with `under`: right below that heading; to put an item before another, use `before`"
            );
        }
        return Ok(());
    }
    if let Some((n, _)) = beside.iter().find(|(_, given)| *given) {
        bail!(InvalidInput, "give `under` or `{n}`, not both");
    }
    Ok(())
}

/// The heading `under` names in the document at `path`.
pub(super) fn heading(
    ws: &Workspace,
    path: &Path,
    under: &str,
    line: Option<usize>,
) -> Result<Heading> {
    let outline = crate::edit::places::outline(&ws.project().model, path)?;
    outline
        .heading(under, line)
        .cloned()
        .map_err(|e| match (e.kind, ws.resolve_any(under)) {
            (ErrorKind::NotFound, Ok(i)) if line.is_none() => {
                let name = ws.summary_ref(i).name();
                Error::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "{name} is an item, not a heading: put the item `after` or `before` it"
                    ),
                )
            }
            _ => e,
        })
}

/// `e`, that no item is `name`, saying so when `name` is a heading of the document `path`.
pub(super) fn or_heading(ws: &Workspace, e: Error, name: &str, path: Option<&Path>) -> Error {
    if e.kind != ErrorKind::NotFound {
        return e;
    }
    let outline = path.and_then(|p| crate::edit::places::outline(&ws.project().model, p).ok());
    let is_heading =
        |o: &Outline| !matches!(o.heading(name, None), Err(e) if e.kind != ErrorKind::Ambiguous);
    match outline.filter(is_heading) {
        Some(o) => Error::new(
            e.kind,
            format!(
                "{}; it is a heading of {}: `--under` puts an item there",
                e.message, o.file
            ),
        ),
        None => e,
    }
}
