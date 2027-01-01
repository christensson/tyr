//! What a tool answers with: an operation's result held to a size an assistant can read, a
//! long document in parts, or a refusal naming what that very tool has to ask for less.

use serde_json::Value;

use super::{for_tools, tools_in_json, with_ranges};
use crate::render::{Styles, doc_part};
use tyr_core::api::document::in_parts;
use tyr_core::api::ops::{self, Kind, Operation, Output};
use tyr_core::api::{Access, command_word};
use tyr_core::shell::Word;

/// The largest result a read tool returns, in bytes, since a client would cut a larger one
/// off or fill its context with it.
pub(super) const MAX_RESULT: usize = 40_000;

/// What makes the answer of the tool of an operation smaller, in its own arguments (a test
/// holds them to its schema): for every operation whose answer is held to [`MAX_RESULT`].
const NARROWER: &[(&str, &str)] = &[
    (
        "list",
        "give `select` (only some fields), `count`, `group_by`, or `limit` with `offset`; or fewer items with `query`, `type` or `paths`",
    ),
    ("check", "give `errors: true`, or `paths`"),
    ("coverage", "give `rules`, `types` or `paths`"),
    ("events", "give `types`, `query` or `paths`"),
    (
        "report",
        "give `sections`, `limit`, `diff_limit` or `paths`",
    ),
    ("diff", "give `item`, `paths` or `query`"),
    (
        "log",
        "give a smaller `limit` and go on with `next`, or `item`, `paths` or `since`; leave out `patch`",
    ),
    ("impact", "give `paths`"),
    (
        "trace",
        "give a smaller `depth`, `link`, or only one of `up` and `down`",
    ),
    (
        "review",
        "give a smaller `limit`, or `items`, `query` or `link`",
    ),
    ("info", "give `paths`"),
    ("doc", "give `file` for one document; leave out `all`"),
    ("projects", "leave out `all`"),
    (
        "set",
        "look at fewer `items`, or at a piece of the text with `edits`",
    ),
    ("create", "look at fewer `items`"),
    ("ref", "give one item as `from`, not its file"),
    ("edit_model", "change a piece with `edits`"),
    (
        "model",
        "`raw: true` gives the file as written, which may be shorter; where that is too large as well, read tyr-model.yaml itself",
    ),
    (
        "pins",
        "nothing narrows it: ask the user which item they mean",
    ),
];

/// The operations whose `summary` makes the answer shorter: named first, unless given.
const SUMMARY: &[&str] = &["check", "coverage", "events", "report", "diff"];

/// What a call asked, for its answer.
pub(super) struct Asked {
    op: &'static str,
    /// The project it named, if any.
    project: Option<String>,
    writes: bool,
    /// It asked for the summary already.
    summary: bool,
    /// It asked for the items with their text and fields, which only the data holds.
    full: bool,
    /// In file mode, the text gives each item's lines.
    files: bool,
}

impl Asked {
    pub(super) fn of(op: &Operation, args: &Value, files: bool) -> Asked {
        let given = |name: &str| args.get(name) == Some(&Value::Bool(true));
        Asked {
            op: op.name,
            project: (args.get("project").and_then(Value::as_str)).map(str::to_string),
            writes: op.writes(args),
            summary: given("summary"),
            full: given("full"),
            files,
        }
    }

    /// The answer from the operation's result: the structured result with tyr's messages
    /// naming tools, and the text. Where a read's is larger than an answer should hold, a
    /// document is given in parts; of another the text alone, saying so, if that fits, and
    /// no structured result (null), unless what was asked for is in the data only; else it is refused with what narrows it.
    pub(super) fn answer(&self, out: Output) -> tyr_core::Result<(Value, String)> {
        let (mut value, mut text) = self.both(&out);
        let mut out = out;
        let size = |value: &Value, text: &str| value.to_string().len().max(text.len());
        if size(&value, &text) > MAX_RESULT
            && let Output::Doc(r) = out
        {
            out = Output::Doc(match r.file {
                Some(_) => in_parts(r, MAX_RESULT, &|p| doc_part(p, &Styles::TOOLS).len()),
                None => r,
            });
            (value, text) = self.both(&out);
        }
        let size = size(&value, &text);
        // A write's answer is whole whatever its size: what was made is told by ids and hashes.
        if size <= MAX_RESULT || self.writes {
            return Ok((value, text));
        }
        let kb = |bytes: usize| bytes.div_ceil(1000);
        let (max, less) = (kb(MAX_RESULT), self.narrower(&out));
        let alone = format!(
            "The text alone: the data of this answer ({} kB) is more than an answer should hold ({max} kB) and was left out, with what only it has, such as fields, links and hashes. For the data, ask for less: {}.\n\n{text}",
            kb(size),
            for_tools(&less)
        );
        if alone.len() <= MAX_RESULT && !self.full {
            return Ok((Value::Null, alone));
        }
        Err(tyr_core::err!(
            InvalidInput,
            "the result is {} kB, more than an answer should hold ({max} kB): {less}",
            kb(size)
        ))
    }

    /// A result as JSON, and as text in the server's mode.
    fn both(&self, out: &Output) -> (Value, String) {
        let (mut value, text) = (out.to_json(), super::text(out));
        tools_in_json(&mut value);
        // A result's own `note` is tyr's; one further in may be the user's (a pin's, a
        // place's).
        for name in ["note", "model_changed"] {
            if let Some(Value::String(note)) = value.get_mut(name) {
                *note = for_tools(note);
            }
        }
        match self.files {
            true => {
                let text = with_ranges(&text, &value);
                (value, text)
            }
            false => (value, text),
        }
    }

    /// How to ask the tool for less than `out`.
    fn narrower(&self, out: &Output) -> String {
        if let Output::Show(r) = out {
            let it = &r.summary;
            let project = match it.project.as_ref().or(self.project.as_ref()) {
                Some(p) => tyr_core::words!("--project {} ", command_word(p)),
                None => Word::default(),
            };
            let size = |v: Value| v.to_string().len();
            let links = size(serde_json::json!([r.links_out, r.links_in]));
            let rest = size(serde_json::json!([
                r.fields,
                r.refs,
                r.referenced_by,
                r.listed_by
            ]));
            // No argument makes one item shorter: what is long in it is read elsewhere.
            return if r.data.len() >= links.max(rest) {
                tyr_core::hint!(
                    "read its text in parts with `tyr {}doc {} --item-text --from-line {}`",
                    project,
                    command_word(&it.file),
                    it.line
                )
            } else if links >= rest {
                let name = it.key.as_ref().unwrap_or(&it.id);
                tyr_core::hint!(
                    "its links are what is long; list the items at their other end in pieces with `tyr {}list --linked-to {} --limit 100`",
                    project,
                    command_word(name)
                )
            } else {
                format!(
                    "its fields and references are what is long, and only the file has them whole: {}:{}",
                    it.file, it.line
                )
            };
        }
        let how = (NARROWER.iter().find(|(name, _)| *name == self.op))
            .map_or("ask for less", |(_, how)| how);
        if self.full {
            return format!("leave out `full`, or {how}");
        }
        match how.strip_prefix("give ") {
            Some(rest) if SUMMARY.contains(&self.op) && !self.summary => {
                format!("give `summary: true`, or {rest}")
            }
            _ => how.to_string(),
        }
    }
}

/// The two operations that are one command and two tools: what reads, and what writes.
const PAIRS: &[(&str, &str)] = &[("doc", "edit_doc"), ("model", "edit_model")];

/// Refuses an argument that the tool of `op` does not take and its pair does, naming that
/// tool. Any other is refused by the operation, with those there are.
pub(super) fn only_its_own(op: &Operation, args: &Value, access: Access) -> tyr_core::Result<()> {
    let Some((_, other)) = PAIRS.iter().find(|(name, _)| *name == op.name) else {
        return Ok(());
    };
    let other = ops::find(other)?;
    let (own, theirs) = ((op.args_schema)(), (other.args_schema)());
    let has = |schema: &Value, name: &str| schema["properties"].get(name).is_some();
    let misplaced = (args.as_object().into_iter().flatten())
        .map(|(name, _)| name)
        .find(|name| *name != "project" && !has(&own, name) && has(&theirs, name));
    let Some(name) = misplaced else {
        return Ok(());
    };
    let offered = match access == Access::ReadOnly && other.kind != Kind::Read {
        true => ", which this read-only server does not offer",
        false => "",
    };
    Err(tyr_core::err!(
        InvalidInput,
        "invalid arguments: unknown argument '{name}'; `{}{}` has it{offered}",
        super::PREFIX,
        other.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="0a59c646-4af6-4758-afa7-b0038d66fb24" type="unittest">
    /// Every operation whose answer is held to a size says how to ask for less, and names only
    /// arguments its own tool has.
    /// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn advice_names_the_tools_own_arguments() {
        for op in ops::operations()
            .iter()
            .filter(|o| super::super::offered(o))
        {
            // One that only reads, with some arguments or with any.
            let reads = !op.writes(&serde_json::json!({"check": true, "list": true}));
            let how = NARROWER.iter().find(|(name, _)| *name == op.name);
            if op.name == "show" || !reads {
                assert!(how.is_none(), "{}", op.name);
                continue;
            }
            let (_, how) = how.unwrap_or_else(|| panic!("{}: how to ask for less?", op.name));
            let schema = (op.args_schema)();
            if SUMMARY.contains(&op.name) {
                assert!(how.starts_with("give "), "{}", op.name);
                assert!(schema["properties"]["summary"].is_object(), "{}", op.name);
            }
            for named in how.split('`').skip(1).step_by(2) {
                let name = named.split(':').next().unwrap();
                assert!(
                    schema["properties"][name].is_object(),
                    "{}: {named}",
                    op.name
                );
            }
        }
    }
}
