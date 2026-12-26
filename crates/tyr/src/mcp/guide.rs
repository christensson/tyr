//! `tyr_guide`: the guide for assistants (`tyr guide`) as a tool, since many clients let
//! only their user open the prompt that holds it. A section at a time: the whole text costs
//! an assistant about 8,000 tokens. Like `guide` on the command line it is about tyr, not a
//! project, so it is no operation of the core (ADR 0003) and needs no project.

use std::sync::Arc;

use rmcp::model::{Tool, ToolAnnotations};
use serde_json::{Value, json};

pub(super) const GUIDE: &str = "tyr_guide";

/// The `section` that gives the whole guide.
const ALL: &str = "all";

/// The guide's sections in its order, each with what the list says of it (a test compares
/// the titles with the guide's headings).
const SECTIONS: &[(&str, &str)] = &[
    (
        "Order of work",
        "from reading the model to the last check, step by step",
    ),
    (
        "The model",
        "choosing item types, fields, keys and coverage rules; regulations and other separate projects, results of a run, product lines",
    ),
    (
        "Writing a requirement",
        "wording and the model's rules for it, acceptance criteria, sources; changing, retiring and moving items",
    ),
    (
        "Cheap answers",
        "which call answers which question in few words",
    ),
    (
        "The tools in detail",
        "query variables and functions, `select`, field values, references, history, reports, events",
    ),
    (
        "Changes and review",
        "suspect links, impact, pointing the user at your work, the user's pins",
    ),
    (
        "Documents",
        "writing one, placing items (a test's above its code), lists and tables, a document's fields, making items of an existing text",
    ),
    (
        "Editing files by hand",
        "how items, links, references and tables are written in Markdown and source comments",
    ),
];

pub(super) fn tool() -> Tool {
    let Value::Object(schema) = json!({
        "type": "object",
        "properties": {
            "section": {"type": "string", "description": "A section's title, or `all`."}
        }
    }) else {
        unreachable!()
    };
    Tool::new(
        GUIDE,
        "How to model, write and check requirements with tyr. Without `section`, lists the guide's sections.",
        Arc::new(schema),
    )
    .annotate(
        ToolAnnotations::with_title("Read tyr's guide")
            .read_only(true)
            .open_world(false),
    )
}

/// The guide's introduction and the text of each of [`SECTIONS`], from its heading on.
fn parts() -> (&'static str, Vec<&'static str>) {
    let guide = crate::guide();
    let mut starts: Vec<usize> = guide.match_indices("\n## ").map(|(i, _)| i + 1).collect();
    let intro = &guide[..starts.first().copied().unwrap_or(guide.len())];
    starts.push(guide.len());
    let texts = starts.windows(2).map(|w| &guide[w[0]..w[1]]).collect();
    (intro, texts)
}

/// Run `tyr_guide`: (structured result, text). Without `section`, or with an empty one,
/// the introduction and the list of sections.
pub(super) fn call(args: &Value) -> tyr_core::Result<(Value, String)> {
    tyr_core::api::ops::only_known(args, &["section"])?;
    let (intro, texts) = parts();
    let asked = match &args["section"] {
        Value::Null => "",
        Value::String(s) => s.trim().trim_start_matches('#').trim(),
        _ => {
            return Err(tyr_core::err!(
                InvalidInput,
                "`section` is a section's title or `{ALL}`"
            ));
        }
    };
    if asked.is_empty() {
        let kb = |bytes: usize| format!("{:.1} kB", bytes as f64 / 1000.0);
        let mut out = format!("{intro}Sections, each with `{GUIDE} {{section: TITLE}}`:\n\n");
        let mut list = Vec::new();
        for ((title, about), text) in SECTIONS.iter().zip(texts) {
            out.push_str(&format!("- {title} ({}): {about}\n", kb(text.len())));
            list.push(json!({"section": title, "about": about, "bytes": text.len()}));
        }
        let whole = kb(crate::guide().len());
        out.push_str(&format!("\n`{ALL}` gives the whole guide ({whole}).\n"));
        return Ok((json!({"intro": intro, "sections": list}), out));
    }
    let (title, text) = if asked.eq_ignore_ascii_case(ALL) {
        (ALL, crate::guide())
    } else {
        (SECTIONS.iter().zip(texts))
            .find(|((title, _), _)| title.eq_ignore_ascii_case(asked))
            .map(|((title, _), text)| (*title, text))
            .ok_or_else(|| {
                let titles: Vec<String> =
                    SECTIONS.iter().map(|(t, _)| format!("\"{t}\"")).collect();
                tyr_core::err!(
                    NotFound,
                    "the guide has no section \"{asked}\": there are {}, and `{ALL}` for the whole guide",
                    titles.join(", ")
                )
            })?
    };
    Ok((json!({"section": title, "text": text}), text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="883dfb3d-8ff3-4ac0-b63d-1591d6b0a743" type="unittest">
    /// `tyr_guide` lists every section of the guide, by its heading and in its order; the
    /// introduction it gives with the list and the sections together are the whole guide,
    /// and no section is called `all`.
    /// <tyr-link type="verifies" target="19692e7c-7e74-4bb3-925d-ca9c531d7ff0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sections_are_the_guides() {
        let (intro, texts) = parts();
        let headings: Vec<&str> = (texts.iter())
            .map(|t| t.lines().next().unwrap().trim_start_matches("## "))
            .collect();
        let titles: Vec<&str> = SECTIONS.iter().map(|(t, _)| *t).collect();
        assert_eq!(titles, headings);
        assert!(!titles.iter().any(|t| t.eq_ignore_ascii_case(ALL)));
        assert_eq!(format!("{intro}{}", texts.concat()), crate::guide());
    }
}
