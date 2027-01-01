//! `--out FILE` of `tyr report` and `tyr self-test`: which format a file gets, what may be
//! replaced there, and the text as it is both printed and written (ADR 0041).
//!
//! The dangerous error is a file of the user's replaced by a report. So an older report is known
//! by its start, its manifest and its end, and what is not surely one stays.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;
use tyr_core::{err, store};

use crate::cli::Format;
use crate::render::report::MARKER;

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
        if let Some(Ending::Html) = ending {
            return Err(err!(
                InvalidInput,
                "'{shown}': tyr writes no HTML report; name a file that ends in .md or .json"
            )
            .into());
        }
        store::report_place(&path, &shown, is_report)?;
        let format = match (ending, given) {
            (Some(Ending::Is(f)), Some(g)) if f != g => {
                let (is, says, other) = match f {
                    Format::Text => ("Markdown", "json", ".json"),
                    Format::Json => ("JSON", "text", ".md"),
                };
                return Err(err!(
                    InvalidInput,
                    "'{shown}' is {is} by its ending, and --format says {says}: leave out \
                     --format, or name a file that ends in {other}"
                )
                .into());
            }
            (Some(Ending::Is(f)), _) | (_, Some(f)) => f,
            (_, None) => {
                return Err(err!(
                    InvalidInput,
                    "the ending of '{shown}' says no format: name a file that ends in .md or \
                     .json, or give --format"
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

enum Ending {
    Is(Format),
    Html,
}

fn by_ending(path: &Path) -> Option<Ending> {
    let ending = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ending.as_str() {
        "md" | "markdown" => Ending::Is(Format::Text),
        "json" => Ending::Is(Format::Json),
        "html" | "htm" => Ending::Html,
        _ => return None,
    })
}

/// Whether `tyr self-test --out` means a file by `path`, and not a folder for its two.
pub(crate) fn names_a_file(path: &Path) -> bool {
    by_ending(path).is_some() && !store::is_dir(path)
}

/// `text` as both ways write it: without the escape sequences that standard output leaves out.
pub(crate) fn clean(text: &str) -> String {
    anstream::adapter::strip_str(text).to_string()
}

/// `value` as JSON, a tag of tyr's in a text written so that no reader takes it for one.
pub(crate) fn json(value: &impl Serialize) -> Result<String> {
    // A `<` is only ever in a string.
    let text = serde_json::to_string_pretty(value)?.replace("<tyr-", "\\u003ctyr-");
    Ok(clean(&text) + "\n")
}

/// Whether `text` is a report that tyr wrote, and nothing else.
fn is_report(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match text.starts_with('{') {
        true => is_json_report(text),
        // No report holds a tag: a file with one is somebody's requirements or events.
        false => !text.contains("<tyr-") && is_markdown_report(text),
    }
}

fn is_markdown_report(text: &str) -> bool {
    let has = |start: &str| text.lines().any(|l| l.starts_with(start));
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    let last = (text.lines().rev())
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    // Text below a report is somebody's.
    if first == MARKER {
        let verdict = last.split_once(": ").is_some_and(|(word, rest)| {
            ["ok", "failed", "no events", "not all pass"].contains(&word)
                && (rest.starts_with(|c: char| c.is_ascii_digit()) || rest.starts_with("check"))
        });
        return (lines.next()).is_some_and(|l| l.starts_with("# tyr report: "))
            && has("<details><summary>Manifest</summary>")
            && has("| tyr | ")
            && has("| model | `")
            && (verdict || last == "</details>" || last.starts_with("note: "));
    }
    first == "# tyr self-test report"
        && has("- binary `")
        && has("- cases sha256 `")
        && has("Results sha256: `")
        && ["### `", "**", "Verifies ", "```", "</pre>"]
            .iter()
            .any(|s| last.starts_with(s))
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
    /// An earlier report is known, also with a byte order mark, with CRLF and of one section only;
    /// and none of these is one: the marker alone, the marker above requirements, a report with text
    /// above or below it, one cut short, one that holds a tag; JSON that wraps a report, has a field
    /// of its own or is cut short, a run's events as JSON.
    /// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_a_whole_report_is_one() {
        let is = [
            REPORT.to_string(),
            format!("\u{feff}{REPORT}"),
            REPORT.replace('\n', "\r\n"),
            REPORT.replace("ok: 0 errors, 0 warnings\n", ""),
            REPORT.replace("ok: 0 errors", "not all pass: check ok; 1 error"),
        ];
        for text in &is {
            assert!(is_report(text), "{text}");
        }
        let json = r#"{"mode": "baseline", "manifest": {"tyr": "0", "model": {"file": "m", "sha256": "0"}}}"#;
        assert!(is_report(json));
        let not = [
            String::new(),
            format!("{MARKER}\n"),
            format!("{MARKER}\n# Requirements\n\n{REPORT}"),
            format!("# Review\n\n{REPORT}"),
            format!("{REPORT}\nMy comments on it.\n"),
            REPORT.split("| model").next().unwrap().to_string(),
            REPORT.replace("**Check:**", "<tyr-item id='a'/>"),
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
    /// where the ending says nothing; a contradiction, HTML and an ending that says nothing are
    /// refused, naming what to write. For the self-test an ending of a report names a file, and any
    /// other path and an existing folder a directory.
    /// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_ending_says_the_format() {
        let dir = tempfile::tempdir().unwrap();
        let of = |name: &str, given| match OutFile::new(Path::new(name), dir.path(), given) {
            Ok(f) => Ok(f.format),
            Err(e) => Err(e.to_string()),
        };
        let (text, json) = (Format::Text, Format::Json);
        for (name, given, is) in [
            ("a.md", None, text),
            ("a.MarkDown", Some(text), text),
            ("a.JSON", None, json),
            ("a.txt", Some(text), text),
            ("a", Some(json), json),
        ] {
            assert_eq!(of(name, given), Ok(is), "{name}");
        }
        for (name, given, why) in [
            ("a.md", Some(json), "--format says json: leave out"),
            ("a.json", Some(text), "ends in .md"),
            ("a.html", None, "writes no HTML report"),
            ("a.HTM", Some(text), "writes no HTML report"),
            ("a.txt", None, "or give --format"),
            ("a", None, "or give --format"),
        ] {
            let said = of(name, given).unwrap_err();
            assert!(said.contains(why), "{name}: {said}");
        }
        std::fs::create_dir(dir.path().join("d.md")).unwrap();
        assert!(of("d.md", None).unwrap_err().contains("is a folder"));
        assert!(names_a_file(Path::new("r/a.json")) && names_a_file(Path::new("a.html")));
        assert!(!names_a_file(Path::new("reports")) && !names_a_file(&dir.path().join("d.md")));
    }
}
