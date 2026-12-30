//! Where the entries of a model file stand: the line of each item type, link rule, event
//! type and the like, for a front end that leads to one, and for a message about one. The
//! messages stay as they are; who shows them asks here for the lines.

use serde::{Deserialize, Serialize};
use serde_saphyr::Spanned;

use crate::api::wire::{ModelLines, ModelLinesArgs};

/// An entry of one of the model's lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// The key it stands under: `items`, `links`, `event_sources`.
    pub section: &'static str,
    /// Its name (an external's id); empty for `documents`, of which there is one.
    pub name: String,
    /// The line it begins on, 1-based.
    pub line: usize,
    /// Its fields, each with its line.
    pub fields: Vec<(String, usize)>,
}

#[derive(Deserialize)]
struct Named {
    name: Option<String>,
    id: Option<String>,
    #[serde(default)]
    fields: Vec<Spanned<FieldName>>,
}

#[derive(Deserialize)]
struct FieldName {
    name: Option<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    externals: Vec<Spanned<Named>>,
    #[serde(default)]
    files: Vec<Spanned<Named>>,
    #[serde(default)]
    field_types: Vec<Spanned<Named>>,
    #[serde(default)]
    items: Vec<Spanned<Named>>,
    #[serde(default)]
    links: Vec<Spanned<Named>>,
    #[serde(default)]
    layouts: Vec<Spanned<Named>>,
    documents: Option<Spanned<Named>>,
    #[serde(default)]
    event_sources: Vec<Spanned<Named>>,
    #[serde(default)]
    events: Vec<Spanned<Named>>,
    #[serde(default)]
    autolinks: Vec<Spanned<Named>>,
}

fn line<T>(s: &Spanned<T>) -> usize {
    s.referenced.line() as usize
}

/// The entries of the model in `text`, those of a section in the order written; none when it
/// isn't YAML of that shape, which has an error with its own line.
pub fn entries(text: &str) -> Vec<Entry> {
    let opts = serde_saphyr::options! { strict_booleans: true };
    let Ok(f) = serde_saphyr::from_str_with_options::<File>(text, opts) else {
        return Vec::new();
    };
    [
        ("externals", f.externals),
        ("files", f.files),
        ("field_types", f.field_types),
        ("items", f.items),
        ("links", f.links),
        ("layouts", f.layouts),
        ("documents", f.documents.into_iter().collect()),
        ("event_sources", f.event_sources),
        ("events", f.events),
        ("autolinks", f.autolinks),
    ]
    .into_iter()
    .flat_map(|(section, list)| {
        list.into_iter().map(move |e| Entry {
            section,
            line: line(&e),
            fields: (e.value.fields.iter())
                .map(|f| (f.value.name.clone().unwrap_or_default(), line(f)))
                .collect(),
            name: e.value.name.or(e.value.id).unwrap_or_default(),
        })
    })
    .collect()
}

/// The line of the entry `name` of `section`, the `nth` (from 0) of that name: a link type
/// may have several rules. `None` when there is no such entry.
pub fn of_entry(entries: &[Entry], section: &str, name: &str, nth: usize) -> Option<usize> {
    (entries.iter())
        .filter(|e| e.section == section && e.name == name)
        .nth(nth)
        .map(|e| e.line)
}

/// For each line of `message`, an error of the model, the lines of the file it is about: the
/// line it says itself (`line 3 column 5: …`), else those of the entry or the field it begins
/// with (`items 'req' field 'asil': …`). Of a name that stands there twice both, never a
/// guess; nothing for what is about no entry, or about another project's file.
pub fn of_message(message: &str, entries: &[Entry]) -> Vec<Vec<usize>> {
    message
        .lines()
        .map(|l| {
            // The model on disk is named first: `invalid model PATH: …`, `PATH:LINE: …`.
            let l = (l.strip_prefix("invalid model "))
                .and_then(|l| l.split_once(": "))
                .map_or(l, |(_, l)| l);
            let l = l.strip_prefix("- ").unwrap_or(l);
            said(l).map_or_else(|| about(l, entries), |n| vec![n])
        })
        .collect()
}

/// What the web UI asks about the text it shows.
pub fn answer(ask: &ModelLinesArgs) -> ModelLines {
    let entries = entries(&ask.text);
    ModelLines {
        said: (ask.message.as_deref()).map_or(Vec::new(), |m| of_message(m, &entries)),
        entry: (ask.entry.as_ref()).and_then(|e| of_entry(&entries, &e.section, &e.name, e.nth)),
    }
}

/// The line an error of the YAML itself says, or that of a merge conflict in it.
fn said(message: &str) -> Option<usize> {
    // `PATH:8: a merge conflict is not resolved …`; behind other words it is another file's.
    let conflict = (crate::scan::yaml_conflict::BEGINS.iter())
        .find_map(|b| message.split_once(&format!(": {b}")));
    if let Some((at, _)) = conflict {
        let (path, line) = at.rsplit_once(':')?;
        return line.parse().ok().filter(|_| !path.contains(": "));
    }
    let rest = message.strip_prefix("error: ").unwrap_or(message);
    let (line, rest) = rest.strip_prefix("line ")?.split_once(' ')?;
    rest.starts_with("column ").then_some(())?;
    line.parse().ok()
}

fn about(message: &str, entries: &[Entry]) -> Vec<usize> {
    let quoted = |t: &str| {
        let (name, rest) = t.strip_prefix('\'')?.split_once('\'')?;
        Some((name.to_string(), rest.to_string()))
    };
    let Some((section, rest)) = message.split_once(' ') else {
        return Vec::new();
    };
    // `items: 'req' is defined twice`, `items 'req': …`; `documents field 'owner': …`.
    let section = section.trim_end_matches(':');
    let (name, rest) = match quoted(rest) {
        Some(n) => n,
        None if section == "documents" => (String::new(), format!(" {rest}")),
        None => return Vec::new(),
    };
    let field = (rest.strip_prefix(" field ").and_then(quoted)).map(|(f, _)| f);
    (entries.iter())
        .filter(|e| e.section == section && e.name == name)
        .flat_map(|e| {
            let of_field: Vec<usize> = (e.fields.iter())
                .filter(|(f, _)| Some(f) == field.as_ref())
                .map(|(_, l)| *l)
                .collect();
            match of_field.is_empty() {
                true => vec![e.line],
                false => of_field,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "# A lamp.
externals:
  - {id: demo/base, path: ../base}

field_types:
  - {name: level, type: enum, values: [low, high]}
items:
  # The requirements.
  - name: verifies
    fields:
      - {name: key, type: string, unique: true}
      - name: owner
        type: string
  -
    files: [markdown]
    name: test
links:
  - {name: verifies, from: test, to: verifies}
  - name: verifies   # a second rule
    from: test
    to: demo/base:req
documents:
  fields:
    - {name: owner, type: string}
events:
  - name: verifies
";

    /// <tyr-item id="43188ae1-7398-4f9b-885d-60d3851258b6" type="unittest">
    /// Each entry of a model has the line it begins on, in block and flow style, after
    /// comments, with CR LF and a byte order mark; a link type's rules each their own, and
    /// what is named the same in another section is another entry. A text that is no YAML has
    /// none.
    /// <tyr-link type="verifies" target="c76a0155-1b82-404f-afb6-ec2ebfb01eea"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_of_entries() {
        for text in [
            MODEL.to_string(),
            MODEL.replace('\n', "\r\n"),
            format!("\u{feff}{MODEL}"),
        ] {
            let e = entries(&text);
            let line = |section: &str, name: &str, nth| of_entry(&e, section, name, nth);
            assert_eq!(line("externals", "demo/base", 0), Some(3));
            assert_eq!(line("field_types", "level", 0), Some(6));
            assert_eq!(line("items", "verifies", 0), Some(9));
            assert_eq!(line("items", "test", 0), Some(15));
            assert_eq!(line("links", "verifies", 0), Some(18));
            assert_eq!(line("links", "verifies", 1), Some(19));
            assert_eq!(line("links", "verifies", 2), None);
            assert_eq!(line("events", "verifies", 0), Some(26));
            assert_eq!(line("event_sources", "verifies", 0), None);
            let item = e.iter().find(|e| e.section == "items").unwrap();
            assert_eq!(item.fields, [("key".to_string(), 11), ("owner".into(), 12)]);
        }
        assert_eq!(entries("items: [\n"), []);
        assert_eq!(entries(""), []);
    }

    /// <tyr-item id="38811986-43b9-4da3-b4e6-a5440c27189e" type="unittest">
    /// An error of a model names the lines it is about: that of the YAML itself, the entry's or
    /// the field's, each problem of several its own, and both of two of one name. What tyr's
    /// validation says of each fault finds its line, as does a merge conflict in the text.
    /// <tyr-link type="verifies" target="c76a0155-1b82-404f-afb6-ec2ebfb01eea"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_of_messages() {
        let load = |text: &str| {
            let (root, path) = ("/proj".as_ref(), "/proj/tyr-model.yaml".as_ref());
            crate::model::Model::from_str(text, root, path)
                .unwrap_err()
                .message
        };
        let found = |text: &str| {
            let said = load(text);
            let lines = of_message(&said, &entries(text));
            assert_eq!(lines.len(), said.lines().count());
            (lines.into_iter().filter(|l| !l.is_empty())).collect::<Vec<_>>()
        };
        for (text, lines) in [
            ("items:\n  - name: a\n    fields: [x\n", vec![vec![3]]),
            ("items:\n  - name: a\n    colour: red\n", vec![vec![3]]),
            (
                "items:\n  - name: a\n  - name: b\n  - name: a\n",
                vec![vec![2, 4]],
            ),
            (
                "items:\n  - name: a\n    fields:\n      - {name: x, type: string}\n      - {name: y, type: shade}\n",
                vec![vec![5]],
            ),
            (
                "items:\n  - name: a\n  - name: c\n    files: [clay]\nlinks:\n  - {name: l, from: a, to: b}\n  - {name: l, from: a, to: a}\n",
                vec![vec![3], vec![6, 7]],
            ),
            (
                "field_types:\n  - {name: string, type: int}\n  - {name: t, type: enum}\nitems:\n  - name: a\n",
                vec![vec![2], vec![3]],
            ),
            (
                "items:\n  - name: a\ndocuments:\n  fields:\n    - {name: why, type: text}\n",
                vec![vec![5]],
            ),
            (
                "items:\n  - name: a\nlayouts:\n  - name: l\n    items: {b: {left: [key]}}\n",
                vec![vec![4]],
            ),
            (
                "items:\n  - name: a\nevents:\n  - {name: run, targets: b}\nevent_sources:\n  - {name: ci, default_event: go}\n",
                vec![vec![4], vec![6]],
            ),
            (
                "id: demo/a\nexternals:\n  - {id: demo/a, path: x}\nitems:\n  - name: a\n",
                vec![vec![3]],
            ),
            (
                "items:\n  - name: a\nfiles:\n  - {name: markdown, tags: loud}\n",
                vec![vec![4]],
            ),
            (
                "items:\n  - name: a\n<<<<<<< HEAD\n  - name: b\n=======\n  - name: c\n>>>>>>> x\n",
                vec![vec![3]],
            ),
        ] {
            assert_eq!(found(text), lines, "{text}{}", load(text));
        }
        // Another project's file, or no entry: no line, rather than a wrong one.
        let e = entries(MODEL);
        for said in [
            "/p/base/tyr-model.yaml is not valid: line 3 column 5: x",
            "line_width 3 is too small (at least 40, or 0 for off)",
            "items 'gone': unknown file type 'x'",
            "",
        ] {
            assert_eq!(of_message(said, &e).concat(), [0; 0], "{said}");
        }
        // The model on disk is named first; another project's in it is not this file.
        for (said, lines) in [
            (
                "invalid model /p a/tyr-model.yaml: items 'test': no",
                vec![vec![15]],
            ),
            (
                "invalid model m.yaml: 2 problems:\n- links 'verifies': a\n- b",
                vec![vec![], vec![18, 19], vec![]],
            ),
            (
                "invalid model m.yaml: error: line 3 column 5: x\n --> <input>:3:5",
                vec![vec![3], vec![]],
            ),
            (
                "invalid model m.yaml: invalid model o.yaml: items 'test': no",
                vec![vec![]],
            ),
            (
                "C:\\p a\\tyr-model.yaml:8: a merge conflict is not resolved (to line 12, and 2 \
                 more below): keep",
                vec![vec![8]],
            ),
            (
                "tyr-model.yaml:3: a marker line of a merge conflict is left: delete it",
                vec![vec![3]],
            ),
            (
                "this project needs the project a/b, which tyr can't read: /p/b/tyr-model.yaml:3: \
                 a merge conflict is not resolved (to line 5): keep",
                vec![vec![]],
            ),
        ] {
            assert_eq!(of_message(said, &e), lines, "{said}");
        }
    }
}
