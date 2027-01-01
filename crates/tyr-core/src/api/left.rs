//! What is left of a write's findings once `check --fix` wrote the text tyr keeps (references,
//! lists, tables) after it: a front end that does both, as the web UI's editors do, tells them
//! as one write.

use super::{stale_count, stale_line};
use crate::diagnostic::Diagnostic;

/// What the check reports, as far as it matters here.
#[derive(Debug, Clone, Copy)]
pub struct Reported<'a> {
    pub file: &'a str,
    pub code: &'a str,
    pub message: &'a str,
}

impl<'a> From<&'a Diagnostic> for Reported<'a> {
    fn from(d: &'a Diagnostic) -> Reported<'a> {
        Reported {
            file: &d.file,
            code: d.code.as_str(),
            message: &d.message,
        }
    }
}

/// The lines of `said`, a write's findings, that still hold when the check reports `now`,
/// after a fix of `file`; before the write it reported `was`. A line that names `tyr check
/// --fix` is looked for among those of the file; one counting the texts out of date anywhere
/// counts them anew, and goes when there are no more than there were in other files before
/// the write; one of a selection that changed stays while it is reported in any file. What a
/// fix does not mend stays.
pub fn left(said: &[String], file: &str, was: &[Reported], now: &[Reported]) -> Vec<String> {
    // A selection that changed has a line of its own.
    let counts = |d: &&Reported, code: &str| {
        d.code == code && !crate::refs::says_selection_changed(d.message)
    };
    let count = |all: &[Reported], code: &str| all.iter().filter(|d| counts(d, code)).count();
    (said.iter())
        .filter_map(|line| {
            if let Some((code, _)) = stale_count(line) {
                let n = count(now, code);
                // What the fix mended in the file is no part of what was there elsewhere.
                let before = was.iter().filter(|d| counts(d, code) && d.file != file);
                return (n > before.count()).then(|| stale_line(code, n))?;
            }
            if !line.contains("`tyr check --fix`") {
                return Some(line.clone());
            }
            let (head, message) = line.split_once("]: ")?;
            let code = head.split_once('[')?.1;
            // A selection that changed is told wherever it stands, named before the message.
            let still = |d: &Reported| {
                d.code == code
                    && match crate::refs::says_selection_changed(message) {
                        true => message.ends_with(d.message),
                        false => d.file == file && message.starts_with(d.message),
                    }
            };
            now.iter().any(still).then(|| line.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::scope::Scope;
    use crate::api::{Access, Workspace, ops};
    use serde_json::json;

    /// <tyr-item id="f29161c5-6c74-47bc-a2b7-133a5736e369" type="unittest">
    /// Once the references of a text saved are written, its findings no longer ask for `tyr
    /// check --fix`, and what the save caused stays: a link that is suspect now, and a list
    /// elsewhere that lacks the item, and a selection elsewhere that changed. What could not be
    /// written stays too, and texts out of date from before the save are no news.
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_save_leaves_once_its_references_are_written() {
        let d = tempfile::tempdir().unwrap();
        let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
        write(
            "tyr-model.yaml",
            "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: refines, from: [req], to: [req], review: true}\n",
        );
        let (a, b) = (
            "11111111-1111-4111-8111-111111111111",
            "22222222-2222-4222-8222-222222222222",
        );
        write(
            "a.md",
            &format!(
                "# A\n\n<tyr-item id=\"{a}\" type=\"req\">\n\n## One\n\nText.\n\n<tyr-field name=\"key\">R-1</tyr-field>\n</tyr-item>\n"
            ),
        );
        write(
            "b.md",
            &format!(
                "# B\n\n<tyr-item id=\"{b}\" type=\"req\">\n\n## Two\n\nText.\n\n<tyr-field name=\"key\">R-2</tyr-field>\n<tyr-link type=\"refines\" target=\"{a}\"/>\n</tyr-item>\n"
            ),
        );
        write(
            "list.md",
            "# List\n\n<tyr-list>\n<tyr-query q='type == \"req\"'/>\n</tyr-list>\n",
        );
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        fn run(ws: &mut Workspace, op: &str, args: serde_json::Value) -> serde_json::Value {
            let out = ops::find(op).unwrap().run(ws, args).unwrap();
            out.to_json()
        }
        let check = |ws: &Workspace| {
            let scope = Scope::resolve(ws, &[]).unwrap();
            crate::api::check::diagnostics(ws, &scope, true, false)
        };
        // A save, then the fix of its file: what it said, and what is left of it.
        let save = |ws: &mut Workspace, args: serde_json::Value, fix: bool| {
            let was = check(ws);
            let v = run(ws, "set", args);
            let said: Vec<String> = serde_json::from_value(v["findings"].clone()).unwrap();
            if fix {
                run(ws, "assign_ids", json!({"paths": ["a.md"]}));
            }
            let now = check(ws);
            let was: Vec<Reported> = was.iter().map(Reported::from).collect();
            let now: Vec<Reported> = now.iter().map(Reported::from).collect();
            (said.clone(), left(&said, "a.md", &was, &now))
        };
        run(&mut ws, "assign_ids", json!({}));
        run(&mut ws, "review", json!({"items": ["R-2"], "to": "R-1"}));
        let text = format!("See <tyr-ref target=\"{b}\"/>.");
        let args = json!({"item": "R-1", "title": "Uno", "text": text});
        let (said, left) = save(&mut ws, args.clone(), true);
        assert!(said.iter().any(|l| l.contains("has no text")), "{said:#?}");
        let [suspect, list] = left.as_slice() else {
            panic!("{left:#?}");
        };
        assert!(suspect.starts_with("warning[suspect-link]: the link from R-2"));
        assert_eq!(
            list,
            "warning[stale-query]: 1 list is out of date (`tyr check --fix`)"
        );
        // A text of the file that was out of date before, and is mended, makes up for none
        // elsewhere.
        let stale = |file| Reported {
            file,
            code: "stale-query",
            message: "",
        };
        let two = ["warning[stale-query]: 2 lists are out of date (`tyr check --fix`)".to_string()];
        let one = super::left(&two, "a.md", &[stale("a.md")], &[stale("list.md")]);
        assert_eq!(one, std::slice::from_ref(list));
        let old = [stale("list.md")];
        assert!(super::left(&two, "a.md", &old, &old).is_empty());
        let stale_table = |file| Reported {
            file,
            code: "stale-table",
            message: "",
        };
        // A selection that changed stays until its own rows are written, wherever they are.
        let changed =
            "its selection changed since it was written (−R-1); review it, then `tyr check --fix`";
        let line = [format!("warning[stale-table]: SCOPE-1: {changed}")];
        let scope = |code| Reported {
            file: "scope.md",
            code,
            message: changed,
        };
        assert_eq!(
            super::left(&line, "a.md", &[], &[scope("stale-table")]),
            line
        );
        assert!(super::left(&line, "a.md", &[], &[scope("stale-query")]).is_empty());
        // Beside a table out of date, which is counted without it, and mended alone.
        let both = [
            line[0].clone(),
            "warning[stale-table]: 1 table is out of date (`tyr check --fix`)".to_string(),
        ];
        let now = [scope("stale-table"), stale_table("b.md")];
        assert_eq!(super::left(&both, "a.md", &[], &now), both);
        assert_eq!(super::left(&both, "a.md", &[], &now[..1]), line);
        // Nothing fixed: all of it holds. The list was out of date before.
        let text = format!("Again, see <tyr-ref target=\"{b}\"/>.");
        let args = json!({"item": "R-1", "title": "One again", "text": text});
        let (said, kept) = save(&mut ws, args, false);
        assert_eq!(kept, said);
        assert!(said.iter().any(|l| l.contains("has no text")), "{said:#?}");
        assert!(!said.iter().any(|l| l.contains("list is")), "{said:#?}");
    }
}
