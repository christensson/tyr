//! `--out FILE` of `tyr report` and `tyr self-test`: which format a file gets, what may be
//! replaced there, and the text as it is both printed and written (ADR 0041).
//!
//! The dangerous error is a file of the user's replaced by a report. So an older report is known
//! by a digest of what it says ([`sealed`]), and what is not surely one stays.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;
use tyr_core::{err, store};

use crate::cli::Format;
use tyr_core::written::MARKER;
use tyr_core::written::html::START;
use tyr_core::written::no_tags::{TAGS, holds_tag};

/// A file that a report may be written to.
pub(crate) struct OutFile {
    /// As the user typed it.
    shown: String,
    path: PathBuf,
    pub format: Format,
}

impl OutFile {
    /// `out`, relative to `dir`, for the format its ending or `--format` (`given`) says; refused
    /// where it must not be written, before the report is made.
    pub fn new(out: &Path, dir: &Path, given: Option<Format>) -> Result<OutFile> {
        let (shown, path) = (out.display().to_string(), dir.join(out));
        let ending = by_ending(out);
        store::report_place(&path, &shown, is_report)?;
        let format = match (ending, given) {
            (Some(f), Some(g)) if f != g => {
                let is = match f {
                    Format::Text => "Markdown",
                    Format::Json => "JSON",
                    Format::Html => "HTML",
                };
                let (says, other) = match g {
                    Format::Text => ("text", ".md"),
                    Format::Json => ("json", ".json"),
                    Format::Html => ("html", ".html"),
                };
                return Err(err!(
                    InvalidInput,
                    "'{shown}' is {is} by its ending, and --format says {says}: leave out \
                     --format, or name a file that ends in {other}"
                )
                .into());
            }
            (Some(f), _) | (_, Some(f)) => f,
            (_, None) => {
                return Err(err!(
                    InvalidInput,
                    "the ending of '{shown}' says no format: name a file that ends in .md, \
                     .html or .json, or give --format"
                )
                .into());
            }
        };
        Ok(OutFile {
            shown,
            path,
            format,
        })
    }

    /// Write `text`, whole or not at all.
    pub fn write(&self, text: &str) -> Result<()> {
        Ok(store::write_report(
            &self.path,
            &self.shown,
            is_report,
            text,
        )?)
    }

    /// The line that says where the report is.
    pub fn written(&self) -> String {
        format!("written: {}\n", self.shown)
    }
}

/// The format that the ending of `path` says.
pub(crate) fn by_ending(path: &Path) -> Option<Format> {
    let ending = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ending.as_str() {
        "md" | "markdown" => Format::Text,
        "json" => Format::Json,
        "html" | "htm" => Format::Html,
        _ => return None,
    })
}

/// Whether `tyr self-test --out` means a file by `path`, and not a folder for its two; a page
/// is refused, which only `tyr report` writes.
pub(crate) fn names_a_file(path: &Path) -> Result<bool> {
    match by_ending(path) {
        Some(Format::Html) if !store::is_dir(path) => Err(err!(
            InvalidInput,
            "'{}': `tyr self-test` writes no HTML; name a file that ends in .md or .json",
            path.display()
        )
        .into()),
        ending => Ok(ending.is_some() && !store::is_dir(path)),
    }
}

/// `text` as both ways write it: without the escape sequences that standard output leaves out.
pub(crate) fn clean(text: &str) -> String {
    anstream::adapter::strip_str(text).to_string()
}

/// `value` as JSON, a tag of tyr's in a text written so that no reader takes it for one.
pub(crate) fn json(value: &impl Serialize) -> Result<String> {
    // A `<` is only ever in a string.
    let mut text = serde_json::to_string_pretty(value)?;
    for tag in TAGS {
        text = text.replace(tag, &tag.replace('<', "\\u003c"));
    }
    Ok(clean(&text) + "\n")
}

/// What the line below a Markdown report's heading, or the marker of a page, says before the
/// digest and after it: a comment, which no reader sees.
const SEAL: (&str, &str) = (
    "<!-- sha256 ",
    ": with this, --out knows its own report -->",
);

/// A Markdown report or a page with the digest of its text below its head: one that somebody
/// wrote in is then none that may be replaced.
pub(crate) fn sealed(text: &str) -> String {
    let end = match text.strip_prefix(START) {
        Some(_) => START.len(),
        None => text
            .find("\n# ")
            .filter(|_| text.starts_with(MARKER))
            .map_or(0, |k| k + 1),
    };
    let end = end + text[end..].find('\n').map_or(0, |k| k + 1);
    let digest = tyr_core::model::sha256_hex(text.as_bytes());
    format!(
        "{}{}{digest}{}\n{}",
        &text[..end],
        SEAL.0,
        SEAL.1,
        &text[end..]
    )
}

/// Whether `text` is a report that tyr wrote, as it wrote it.
fn is_report(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match text.starts_with('{') {
        true => is_json_report(text),
        // No report holds a tag: a file with one is somebody's requirements or events.
        false => !holds_tag(text) && is_sealed_report(&text.replace("\r\n", "\n")),
    }
}

fn is_sealed_report(text: &str) -> bool {
    let page = text.strip_prefix(START);
    let heading = match page.unwrap_or(text).strip_prefix(MARKER) {
        Some(rest) if page.is_some() => rest.starts_with('\n'),
        Some(rest) => rest.starts_with("\n# tyr report: "),
        None => text.starts_with("# tyr self-test report\n"),
    };
    // Without its line, and with it again: the same, or somebody changed it.
    let seal = (text.lines().take(3)).find(|l| l.starts_with(SEAL.0) && l.ends_with(SEAL.1));
    heading && seal.is_some_and(|l| sealed(&text.replacen(&format!("{l}\n"), "", 1)) == text)
}

fn is_json_report(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let texts = |at: &[&str]| {
        at.iter()
            .all(|p| value.pointer(p).is_some_and(|v| v.is_string()))
    };
    // A field that no report has is somebody's.
    let only = |known: &dyn Fn(&str) -> bool| {
        value
            .as_object()
            .is_some_and(|all| all.keys().all(|k| known(k)))
    };
    if texts(&["/mode", "/manifest/tyr", "/manifest/model/sha256"]) {
        return tyr_core::api::ops::find("report").is_ok_and(|op| {
            let schema = (op.result_schema)();
            only(&|k| schema["properties"].get(k).is_some())
        });
    }
    texts(&["/results/tyr", "/results/binary_sha256", "/results_sha256"])
        && only(&|k| ["results", "results_sha256", "run"].contains(&k))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = concat!(
        "<!-- tyr-report -->\n# tyr report: baseline\n\n**Check:** ok\n\n",
        "<details><summary>Manifest</summary>\n\n| | |\n|---|---|\n| tyr | 0.2.0 |\n",
        "| model | `tyr-model.yaml` sha256 `0` |\n\n</details>\n\n",
        "ok: 0 errors, 0 warnings\n"
    );

    /// <tyr-item id="a5c031fb-c497-45eb-a5f4-c6327c191958" type="unittest">
    /// An earlier report is known, also with a byte order mark, with CRLF and of one section only, and
    /// a page, with CRLF too;
    /// and none of these is one: the marker alone, the marker above requirements, a report with text
    /// above or below it, one cut short, one that holds a tag,
    /// a page without its digest or changed; JSON that wraps a report, has a field
    /// of its own or is cut short, a run's events as JSON.
    /// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_a_whole_report_is_one() {
        let report = &sealed(REPORT);
        assert!(report.starts_with("<!-- tyr-report -->\n# tyr report: baseline\n<!-- sha256 "));
        let plain = format!("{START}{MARKER}\n<html lang=\"en\">\n<p>ok</p>\n</html>\n");
        let page = sealed(&plain);
        let start = "<!DOCTYPE html>\n<!-- tyr-report -->\n<!-- sha256 ";
        assert!(page.starts_with(start), "{page}");
        let is = [
            report.to_string(),
            format!("\u{feff}{report}"),
            report.replace('\n', "\r\n"),
            sealed(&REPORT.replace("ok: 0 errors, 0 warnings\n", "")),
            sealed("# tyr self-test report\n\n- tyr 0.2.0\n"),
            page.clone(),
            format!("\u{feff}{}", page.replace('\n', "\r\n")),
        ];
        for text in &is {
            assert!(is_report(text), "{text}");
        }
        let json = r#"{"mode": "baseline", "manifest": {"tyr": "0", "model": {"file": "m", "sha256": "0"}}}"#;
        assert!(is_report(json));
        let not = [
            String::new(),
            format!("{MARKER}\n"),
            REPORT.to_string(),
            format!("{MARKER}\n# Requirements\n\n{report}"),
            format!("# Review\n\n{report}"),
            format!("{report}\nMy comments on it.\n"),
            format!("{report}note: mine\n"),
            report.replace("**Check:**", "Mine.\n\n**Check:**"),
            report.replace("</details>", "Mine.\n\n</details>"),
            report.split("| model").next().unwrap().to_string(),
            sealed(&REPORT.replace("**Check:**", "<tyr-item id='a'/>")),
            sealed("# My notes\n"),
            plain.clone(),
            page.replace("ok", "OK"),
            format!("{page}<!-- mine -->\n"),
            sealed(&plain.replace("ok", "<tyr-item id='a'/>")),
            sealed(&plain.replace(MARKER, "")),
            format!("[{json}]"),
            format!("{{\"report\": {json}}}"),
            json.replacen('{', "{\"mine\": 1, ", 1),
            json[..json.len() - 1].to_string(),
            r#"{"events": [{"mode": "baseline"}]}"#.to_string(),
            "{}".to_string(),
        ];
        for text in &not {
            assert!(!is_report(text), "{text}");
        }
    }

    /// <tyr-item id="9a0f3af8-b7d6-4301-80ca-7028622e1316" type="unittest">
    /// The ending of the file says the format in any case of letters; `--format` may agree or decide
    /// where the ending says nothing; a contradiction and an ending that says nothing are
    /// refused, naming what to write. For the self-test an ending of a report names a file, one of a
    /// page is refused, and any other path and an existing folder is a directory.
    /// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_ending_says_the_format() {
        let dir = tempfile::tempdir().unwrap();
        let of = |name: &str, given| match OutFile::new(Path::new(name), dir.path(), given) {
            Ok(f) => Ok(f.format),
            Err(e) => Err(e.to_string()),
        };
        let (text, json, html) = (Format::Text, Format::Json, Format::Html);
        for (name, given, is) in [
            ("a.md", None, text),
            ("a.MarkDown", Some(text), text),
            ("a.JSON", None, json),
            ("a.txt", Some(text), text),
            ("a", Some(json), json),
            ("a.html", None, html),
            ("a.HTM", Some(html), html),
            ("page", Some(html), html),
        ] {
            assert_eq!(of(name, given), Ok(is), "{name}");
        }
        for (name, given, why) in [
            ("a.md", Some(json), "--format says json: leave out"),
            ("a.json", Some(text), "ends in .md"),
            (
                "a.html",
                Some(text),
                "'a.html' is HTML by its ending, and --format says text",
            ),
            ("a.md", Some(html), "or name a file that ends in .html"),
            ("a.txt", None, "or give --format"),
            ("a", None, "or give --format"),
        ] {
            let said = of(name, given).unwrap_err();
            assert!(said.contains(why), "{name}: {said}");
        }
        std::fs::create_dir(dir.path().join("d.md")).unwrap();
        assert!(of("d.md", None).unwrap_err().contains("is a folder"));
        assert!(names_a_file(Path::new("r/a.json")).unwrap());
        assert!(!names_a_file(Path::new("reports")).unwrap());
        assert!(!names_a_file(&dir.path().join("d.md")).unwrap());
        let said = names_a_file(Path::new("a.html")).unwrap_err().to_string();
        assert!(said.contains("writes no HTML"), "{said}");
    }
}
