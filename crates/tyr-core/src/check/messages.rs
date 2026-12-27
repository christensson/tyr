//! What `check` says of links, references' targets and copies, and what to do about them:
//! a text per diagnostic, for links within the project and into another alike.

use super::diag;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::scan::{Item, Project};

/// For a link of a reviewed type written in `it` (of `src`) to `target` (of `dst`): a
/// fingerprint tyr cannot read, a suspect link, or one never reviewed. Nothing for other
/// link types, from an obsolete item, or for a link that is not reviewable (an obsolete
/// target, a link the model does not allow): that one is retargeted or removed.
pub(super) fn review_diags(
    out: &mut Vec<Diagnostic>,
    (src, src_graph): (&Project, &crate::graph::Graph),
    it: &Item,
    l: &crate::scan::Link,
    (dst, dst_graph): (&Project, &crate::graph::Graph),
    target: &Item,
) {
    if it.obsolete
        || !src.model.reviewed_type(&l.link_type)
        || crate::review::not_reviewable(src, it, l, target).is_some()
    {
        return;
    }
    let (from, to) = (
        crate::graph::unique_name(src, src_graph, it),
        crate::graph::unique_name(dst, dst_graph, target),
    );
    if let Some(r) = &l.reviewed
        && !crate::review::is_fingerprint(r)
    {
        out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Error,
            Code::MalformedTag,
            format!(
                "reviewed=\"{r}\" is not a fingerprint (v2:sha256: and hex digits): review \
                 the link again (`tyr review {from} --to {to}`)"
            ),
        ));
        return;
    }
    match crate::review::link_review(&src.model, l, target, &dst.model) {
        Some(crate::review::LinkReview::Suspect) => out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Warning,
            Code::SuspectLink,
            format!(
                "'{}' link to {to} is suspect: {to} changed since the link was reviewed \
                 (`tyr review {from} --to {to}`)",
                l.link_type
            ),
        )),
        Some(crate::review::LinkReview::Current)
            if l.reviewed
                .as_deref()
                .is_some_and(crate::review::is_old_form) =>
        {
            out.push(diag(
                it,
                l.line,
                l.col,
                Severity::Warning,
                Code::OldFingerprint,
                format!(
                    "'{}' link to {to} records its fingerprint in an older form; the link \
                     stays reviewed, and `tyr check --fix` writes it in the current form",
                    l.link_type
                ),
            ))
        }
        Some(crate::review::LinkReview::Unreviewed) => out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Warning,
            Code::UnreviewedLink,
            format!(
                "'{}' link to {to} has not been reviewed (`tyr review {from}`)",
                l.link_type
            ),
        )),
        _ => {}
    }
}

/// `dangling-link`: the link `l` of `from` to an item that is not in this project, or not in
/// the project `pid`. An item lost, or a copy of the project that is behind, is likelier
/// than a wrong link, so removing the link comes last and is named as the loss it is.
pub(super) fn dangling_link(l: &crate::scan::Link, from: &str, pid: Option<&str>) -> String {
    let there = match pid {
        Some(pid) => format!(
            "is not in project '{pid}' as found here. Is that copy up to date (`tyr projects` \
             shows where it is)? If it is, link what took the item's place,"
        ),
        None => "no item here has. If the item was lost in an edit or a merge, bring it back; \
                 if another took its place, link that one instead;"
            .to_string(),
    };
    format!(
        "link '{}' points to {}, which {there} or remove the link, which ends this trace \
         (`tyr unlink {from} {} {}`)",
        l.link_type, l.target, l.link_type, l.target
    )
}

/// `link-to-obsolete`: the link `l` of `from` to `shown` (the target as the message names
/// it; `to` as a command does) and its remedy.
pub(super) fn obsolete_message(l: &crate::scan::Link, shown: &str, from: &str, to: &str) -> String {
    format!(
        "'{}' link to {shown}, which is obsolete: link the item that replaced it, then remove \
         this link (`tyr unlink {from} {} {to}`); without a replacement, removing it ends this \
         trace",
        l.link_type, l.link_type
    )
}

/// That `it` has the id of the earlier item `first`, and the ways out: a command for each of
/// the two that `delete` takes (Markdown items), whichever is to go.
pub(super) fn duplicate_id(project: &Project, first: &Item, it: &Item) -> String {
    let deletes: Vec<String> = ([it, first].iter())
        .filter(|x| {
            let ft = project.model.file_type_for(&x.path);
            ft.is_some_and(|ft| ft.is_markdown())
        })
        .map(|x| match x.location() {
            at if at.contains(' ') => format!("`tyr delete \"{at}\"`"),
            at => format!("`tyr delete {at}`"),
        })
        .collect();
    let which = match deletes.is_empty() {
        true => String::new(),
        false => format!(" ({})", deletes.join(" or ")),
    };
    let differ = match first.hash() == it.hash() {
        true => "",
        false => ", and the two differ",
    };
    format!(
        "id {} is also used at {}{differ}: delete one of the two{which}, or give this one an id of its own (remove `id=\"…\"` from its tag, then `tyr check --fix`)",
        it.short_id(),
        first.location()
    )
}
