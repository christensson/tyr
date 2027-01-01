//! Whether a changed file holds an item or an event in one of the two versions compared: no
//! other file's change is told (ADR 0041).
//!
//! What an item is, the scan says: a tag in backticks, in a fence of another language or in a
//! string is none. What an event is, the reading of results says, wherever it stands. Where
//! neither can tell, the file counts: one that cannot be read, a repository nested as a folder,
//! a text that is not UTF-8, and `<tyr-item` in a file of no type of the model.

use memchr::memmem::find;

use super::super::At;
use super::Asked;
use crate::diagnostic::Severity;
use crate::model::Model;
use crate::store::{self, Stands};
use crate::vcs::{FileChange, FileStatus, Vcs};

/// `tyr-` in UTF-16, either way round.
const WIDE: &str = "t\0y\0r\0-";

/// Whether the file of `c` holds one in the older version or in the newer one.
pub(super) fn either(model: &Model, vcs: &dyn Vcs, asked: &Asked, c: &FileChange) -> bool {
    let read = asked.versions.files.get(&c.path);
    let side = |there: bool, new: bool| {
        if !there {
            return false;
        }
        let scanned = read.and_then(|f| if new { f.new.as_ref() } else { f.old.as_ref() });
        if let Some(v) = scanned {
            return !v.items.is_empty() || in_text(model, &c.path, &v.text);
        }
        let (handle, at) = match new {
            true => (&c.new, asked.head),
            false => (&c.old, asked.base),
        };
        let text = text(model, vcs, handle.as_deref(), at, &c.path);
        text.is_none_or(|t| in_text(model, &c.path, &t))
    };
    side(c.status != FileStatus::Deleted, true) || side(c.status != FileStatus::Added, false)
}

/// Whether the file at `path` holds one in the version `at`, for one that is the same in both.
pub(super) fn now(model: &Model, vcs: &dyn Vcs, at: At, path: &str) -> bool {
    text(model, vcs, None, at, path).is_none_or(|t| in_text(model, path, &t))
}

/// The text of a version of `path`, bytes that are no text replaced, or an empty one where no
/// tag stands in it; `None` where it cannot be read.
fn text(model: &Model, vcs: &dyn Vcs, handle: Option<&str>, at: At, path: &str) -> Option<String> {
    crate::stop::here();
    match (handle, at) {
        (Some(h), _) => vcs.read_content(h).ok()?,
        (None, At::Rev(rev)) => vcs.read_at(Some(rev), path).ok()?,
        (None, At::WorkingTree) => {
            let file = model.root.join(path);
            // Git keeps a link as the path it leads to, and the scan follows none.
            if matches!(store::stands(&file), Some(Stands::Link)) {
                return Some(String::new());
            }
            // A build's output can be of any size: most files have no tag to look at.
            if !store::holds_any(&file, &[b"tyr-", WIDE.as_bytes()]).ok()? {
                return Some(String::new());
            }
            let bytes = store::read(&file).ok()?;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        (None, At::Nowhere | At::Made(_)) => None,
    }
}

/// Whether `text`, the file at `path`, holds an item or an event.
fn in_text(model: &Model, path: &str, text: &str) -> bool {
    let has = |text: &str, tag: &str| find(text.as_bytes(), tag.as_bytes()).is_some();
    // UTF-16: the scan reads none of it, and says so (`not-utf8`).
    if has(text, WIDE) {
        let plain = text.replace('\0', "");
        return has_item(&plain) || has(&plain, "tyr-event");
    }
    has_item(text) && item(model, path, text) || has(text, "tyr-event") && event(path, text)
}

/// Whether the opening tag of an item stands in `text`, and not one that only starts so.
fn has_item(text: &str) -> bool {
    const TAG: &[u8] = b"<tyr-item";
    memchr::memmem::find_iter(text.as_bytes(), TAG).any(|at| {
        let after = text.as_bytes().get(at + TAG.len());
        after.is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'/' | b'>'))
    })
}

/// Whether `text`, which has the tag of an item, holds one as the scan reads it, or one that it
/// reports as not read.
fn item(model: &Model, path: &str, text: &str) -> bool {
    // Not UTF-8, or a file with this character: then one too many may be named.
    if text.contains(char::REPLACEMENT_CHARACTER) {
        return true;
    }
    let scan = crate::scan::scan_text(model, &model.root.join(path), path, text);
    scan.is_none_or(|s| {
        !s.items.is_empty() || (s.diagnostics.iter()).any(|d| d.severity == Severity::Error)
    })
}

/// Whether `text` holds a tag of an event or a source, or one that does not parse.
fn event(path: &str, text: &str) -> bool {
    let xml = crate::events::is_xml(std::path::Path::new(path), text);
    let read = crate::events::read(text, xml);
    !read.events.is_empty() || !read.sources.is_empty() || !read.issues.is_empty()
}
