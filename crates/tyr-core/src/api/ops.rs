//! The operations registry: every API operation with its name, description, kind, and the
//! JSON Schemas of its arguments and result.
//!
//! Frontends that expose operations generically use this table instead of their own: the
//! MCP server lists and calls tools from it, `tyr schema` prints it, and a REST server would
//! derive its routes from it. Adding an operation here makes it available to all of them;
//! the CLI adds a hand-written subcommand for good command-line ergonomics (a test checks
//! that it does).

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::check::{CheckArgs, CheckResult};
use super::create::{CreateArgs, CreateResult};
use super::diff::{DiffArgs, DiffResult};
use super::history::{ImpactArgs, ImpactResult, LogArgs, LogResult};
use super::link::{LinkArgs, LinkResult};
use super::list::{ListArgs, ListResult, ShowArgs, ShowResult, TraceArgs, TraceResult};
use super::obsolete::{ObsoleteArgs, ObsoleteResult};
use super::projects::{ProjectsArgs, ProjectsResult};
use super::review::{ReviewArgs, ReviewResult};
use super::set::{SetArgs, SetResult};
use super::stats::{StatsArgs, StatsResult};
use super::{API_VERSION, Access, Workspace};
use crate::{Context, ErrorKind, Result, bail};

/// What an operation does to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Reads only.
    Read,
    /// Changes files; repeating it may change them again.
    Write,
    /// Changes files and removes information.
    Destructive,
}

/// Arguments of operations that take none.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
pub struct NoArgs {}

pub struct Operation {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    /// JSON Schema (draft 2020-12) of the arguments object.
    pub args_schema: fn() -> Value,
    /// JSON Schema (draft 2020-12) of the result object.
    pub result_schema: fn() -> Value,
    run: fn(&mut Workspace, Value) -> Result<Output>,
}

impl std::fmt::Debug for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Operation")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Operation {
    /// Run the operation. Write operations fail with [`ErrorKind::ReadOnly`] on a read-only
    /// workspace; arguments that do not match the schema fail with
    /// [`ErrorKind::InvalidInput`].
    pub fn run(&self, ws: &mut Workspace, args: Value) -> Result<Output> {
        if self.kind != Kind::Read && ws.access() == Access::ReadOnly {
            bail!(
                ReadOnly,
                "'{}' changes files, but the workspace is read-only",
                self.name
            );
        }
        (self.run)(ws, args)
    }
}

/// The result of an operation, typed, so that a frontend can also render it as text.
pub enum Output {
    Model { json: Value, text: String },
    Check(CheckResult),
    Stats(StatsResult),
    Projects(ProjectsResult),
    List(ListResult),
    Show(ShowResult),
    Trace(TraceResult),
    Impact(ImpactResult),
    Log(LogResult),
    Diff(DiffResult),
    Set(SetResult),
    Create(CreateResult),
    Link(LinkResult),
    Unlink(LinkResult),
    Obsolete(ObsoleteResult),
    Review(ReviewResult),
}

impl Output {
    pub fn to_json(&self) -> Value {
        let j = |v: &dyn erased::Ser| v.json();
        match self {
            Output::Model { json, .. } => json.clone(),
            Output::Check(r) => j(r),
            Output::Stats(r) => j(r),
            Output::Projects(r) => j(r),
            Output::List(r) => j(r),
            Output::Show(r) => j(r),
            Output::Trace(r) => j(r),
            Output::Impact(r) => j(r),
            Output::Log(r) => j(r),
            Output::Diff(r) => j(r),
            Output::Set(r) => j(r),
            Output::Create(r) => j(r),
            Output::Link(r) | Output::Unlink(r) => j(r),
            Output::Obsolete(r) => j(r),
            Output::Review(r) => j(r),
        }
    }
}

mod erased {
    pub trait Ser {
        fn json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

fn schema<T: schemars::JsonSchema>() -> Value {
    let s = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>();
    serde_json::to_value(s).unwrap_or(Value::Null)
}

fn any_object() -> Value {
    json!({"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object"})
}

fn args<T: DeserializeOwned>(v: Value) -> Result<T> {
    // A missing arguments object means "no arguments".
    let v = if v.is_null() { json!({}) } else { v };
    serde_json::from_value(v)
        .map_err(|e| crate::Error::new(ErrorKind::InvalidInput, e.to_string()))
        .context("invalid arguments")
}

/// All operations, in a stable order.
pub fn operations() -> Vec<Operation> {
    use super::{check, create, history, link, list, obsolete, projects, review, stats};
    vec![
        Operation {
            name: "model",
            title: "Model",
            description: "The project's model: item types with their fields, file types and paths, and link types with the item types they connect. Read this first to know what is valid.",
            kind: Kind::Read,
            args_schema: schema::<NoArgs>,
            result_schema: any_object,
            run: |ws, a| {
                let _: NoArgs = args(a)?;
                let m = &ws.project().model;
                Ok(Output::Model {
                    json: m.to_json(),
                    text: m.describe(),
                })
            },
        },
        Operation {
            name: "check",
            title: "Check",
            description: "Validate every item against the model. Returns diagnostics (file, line, code, message) and counts. With strict, also require a title on every item and, for item types with required_words in the model, one of those words in the text.",
            kind: Kind::Read,
            args_schema: schema::<CheckArgs>,
            result_schema: schema::<CheckResult>,
            run: |ws, a| {
                let a: CheckArgs = args(a)?;
                Ok(Output::Check(check::run(
                    ws,
                    &CheckArgs { fix: false, ..a },
                )?))
            },
        },
        Operation {
            name: "stats",
            title: "Statistics",
            description: "Item and link counts per type, coverage of required links with the uncovered items, and how long loading the project took (per phase, with bytes scanned).",
            kind: Kind::Read,
            args_schema: schema::<StatsArgs>,
            result_schema: schema::<StatsResult>,
            run: |ws, a| Ok(Output::Stats(stats::run(ws, &args(a)?)?)),
        },
        Operation {
            name: "projects",
            title: "Projects",
            description: "The opened project and the external projects its model declares (`externals`), with each one's directory, where that was learnt, and why it is unavailable if it is. `all` adds the projects the location files know that this project does not use.",
            kind: Kind::Read,
            args_schema: schema::<ProjectsArgs>,
            result_schema: schema::<ProjectsResult>,
            run: |ws, a| Ok(Output::Projects(projects::run(ws, &args(a)?)?)),
        },
        Operation {
            name: "list",
            title: "List items",
            description: "List items, filtered by a CEL query and/or type, field and linked_to filters; `full` adds each item's fields, text and outgoing links. Obsolete items are left out unless `obsolete` is true or the query uses the `obsolete` variable. Query variables per item: id, type, file, line, title, data, key, obsolete (bool), fields (map), links (list of {type, target}), and each field name. Functions: reaches(item[, link]), reached_by(item[, link]), related(item), links_to(link), linked_from(link). Example: type == \"sw_req\" && !linked_from(\"verifies\").",
            kind: Kind::Read,
            args_schema: schema::<ListArgs>,
            result_schema: schema::<ListResult>,
            run: |ws, a| Ok(Output::List(list::list(ws, &args(a)?)?)),
        },
        Operation {
            name: "show",
            title: "Show item",
            description: "One item in full: fields, text, and links upstream and downstream (broken ones included). Items are referred to by id, unique id prefix, or unique field value (such as a requirement key).",
            kind: Kind::Read,
            args_schema: schema::<ShowArgs>,
            result_schema: schema::<ShowResult>,
            run: |ws, a| Ok(Output::Show(list::show(ws, &args(a)?)?)),
        },
        Operation {
            name: "trace",
            title: "Trace item",
            description: "Tree of items upstream and/or downstream of an item, following links by their direction in the model.",
            kind: Kind::Read,
            args_schema: schema::<TraceArgs>,
            result_schema: schema::<TraceResult>,
            run: |ws, a| Ok(Output::Trace(list::trace(ws, &args(a)?)?)),
        },
        Operation {
            name: "impact",
            title: "Impact of changes",
            description: "Items added, modified or removed between two versions (default: the last commit and the working tree), and every item downstream of them, nearest first: what to review after a change. Needs version control set in the model (`vcs: git`).",
            kind: Kind::Read,
            args_schema: schema::<ImpactArgs>,
            result_schema: schema::<ImpactResult>,
            run: |ws, a| Ok(Output::Impact(history::impact(ws, &args(a)?)?)),
        },
        Operation {
            name: "log",
            title: "History",
            description: "With `item`: the commits that changed that item, newest first, following it when lines above it move, and whether it has uncommitted changes. Without: the commits, newest first and without merges, that added, modified or removed items in the project or in `paths`, each with those items, after the items changed in the working tree. With `patch` (or any of `only`, `fields`, `context`, `ignore_whitespace`): each commit also carries the diffs of what it changed, as `diff` gives them, and commits that changed nothing in the selected parts are left out. Needs version control set in the model (`vcs: git`).",
            kind: Kind::Read,
            args_schema: schema::<LogArgs>,
            result_schema: schema::<LogResult>,
            run: |ws, a| Ok(Output::Log(history::log(ws, &args(a)?)?)),
        },
        Operation {
            name: "diff",
            title: "Compare versions",
            description: "What changed in items between two versions: fields by name (old and new value), links added and removed, and the text as a line diff with the changed words marked. With `item`: that item, also when it has been removed since. Without: every item that changed in the project or in `paths`. The versions are `base` (default: the last commit) and `head` (default: the working tree), or `commit` for what one commit changed. `only` and `fields` limit what is compared. Needs version control set in the model (`vcs: git`).",
            kind: Kind::Read,
            args_schema: schema::<DiffArgs>,
            result_schema: schema::<DiffResult>,
            run: |ws, a| Ok(Output::Diff(super::diff::diff(ws, &args(a)?)?)),
        },
        Operation {
            name: "create",
            title: "Create item",
            description: "Create a new item from its type's template. Give `file` (relative to the project root; appended, created if missing) or `after` (insert after that item). Required fields must be given as name=value. Returns the new id.",
            kind: Kind::Write,
            args_schema: schema::<CreateArgs>,
            result_schema: schema::<CreateResult>,
            run: |ws, a| Ok(Output::Create(create::run(ws, &args(a)?)?)),
        },
        Operation {
            name: "set",
            title: "Set fields",
            description: "Change fields of an item: `fields` holds name=value pairs, and an empty value removes the field. Each value is checked against the model (enumerated values, patterns, numbers, uniqueness) before anything is written, and a required field cannot be removed. A field written as an attribute stays one, a <tyr-field> stays one, and a new field is written as the model's `show` says; the rest of the file is kept byte for byte. `id`, `type` and `obsolete` are not fields (use `obsolete` to retire an item).",
            kind: Kind::Write,
            args_schema: schema::<SetArgs>,
            result_schema: schema::<SetResult>,
            run: |ws, a| Ok(Output::Set(super::set::run(ws, &args(a)?)?)),
        },
        Operation {
            name: "link",
            title: "Link items",
            description: "Add a link from `from` to `to`, written into `from`. `link_type` may be omitted when the model allows only one link type between the two item types.",
            kind: Kind::Write,
            args_schema: schema::<LinkArgs>,
            result_schema: schema::<LinkResult>,
            run: |ws, a| Ok(Output::Link(link::link(ws, &args(a)?)?)),
        },
        Operation {
            name: "unlink",
            title: "Unlink items",
            description: "Remove the link(s) from `from` to `to`; only of `link_type` when given.",
            kind: Kind::Destructive,
            args_schema: schema::<LinkArgs>,
            result_schema: schema::<LinkResult>,
            run: |ws, a| Ok(Output::Unlink(link::unlink(ws, &args(a)?)?)),
        },
        Operation {
            name: "obsolete",
            title: "Mark obsolete",
            description: "Retire an item without deleting it (`obsolete=\"true\"` on its tag), or make it active again with `undo`. Obsolete items keep their id, key and links, are left out of list, trace, stats and coverage by default, and are still checked. Returns the active items that still link to it.",
            kind: Kind::Write,
            args_schema: schema::<ObsoleteArgs>,
            result_schema: schema::<ObsoleteResult>,
            run: |ws, a| Ok(Output::Obsolete(obsolete::run(ws, &args(a)?)?)),
        },
        Operation {
            name: "review",
            title: "Review links",
            description: "Mark links reviewed after their targets changed: write each target's current fingerprint (`reviewed=\"sha256:…\"`) on the links of `items` (items or paths; `.` for the project) whose type has `review: true` in the model and that are suspect (the target changed since the fingerprint was written) or unreviewed (no fingerprint). `link` and `to` narrow the links. With `list`, only list them (the whole project without `items`). Refused when no link type is reviewed.",
            kind: Kind::Write,
            args_schema: schema::<ReviewArgs>,
            result_schema: schema::<ReviewResult>,
            run: |ws, a| Ok(Output::Review(review::run(ws, &args(a)?)?)),
        },
        Operation {
            name: "assign_ids",
            title: "Assign ids",
            description: "Give a new UUIDv4 to every item that has no id and rewrite Markdown tags in the style the model asks for, then check the project.",
            kind: Kind::Write,
            args_schema: schema::<NoArgs>,
            result_schema: schema::<CheckResult>,
            run: |ws, a| {
                let _: NoArgs = args(a)?;
                Ok(Output::Check(check::run(
                    ws,
                    &CheckArgs {
                        fix: true,
                        ..CheckArgs::default()
                    },
                )?))
            },
        },
    ]
}

/// The operation with this name.
pub fn find(name: &str) -> Result<Operation> {
    operations()
        .into_iter()
        .find(|o| o.name == name)
        .ok_or_else(|| crate::err!(NotFound, "unknown operation '{name}'"))
}

/// Every operation with its schemas, as printed by `tyr schema`.
pub fn describe(only: Option<&str>) -> Result<Value> {
    let ops: Vec<Operation> = match only {
        Some(n) => vec![find(n)?],
        None => operations(),
    };
    Ok(json!({
        "api_version": API_VERSION,
        "operations": ops.iter().map(|o| json!({
            "name": o.name,
            "title": o.title,
            "description": o.description,
            "kind": o.kind,
            "args": (o.args_schema)(),
            "result": (o.result_schema)(),
        })).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{check, create, link};
    use std::path::Path;

    /// A temporary copy of `examples/brake`.
    fn example() -> tempfile::TempDir {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                let t = to.join(e.file_name());
                if e.file_type().unwrap().is_dir() {
                    copy(&e.path(), &t);
                } else {
                    std::fs::copy(e.path(), t).unwrap();
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake"),
            d.path(),
        );
        d
    }

    /// Every file below `dir` with its content, to see that nothing was written.
    fn contents(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        for e in ignore::WalkBuilder::new(dir).hidden(false).build() {
            let e = e.unwrap();
            if e.file_type().is_some_and(|t| t.is_file()) {
                out.push((e.path().to_path_buf(), std::fs::read(e.path()).unwrap()));
            }
        }
        out.sort();
        out
    }

    /// <tyr-item id="3054fdc6-a2a9-4089-ad1f-de6f47d8a82a" type="unittest">
    /// The registry has unique names, a kind per operation, and object schemas for
    /// arguments and results; `describe` carries the API version.
    /// <tyr-link type="verifies" target="0649049f-6c02-47b5-addd-a54162fe25dc"/>
    /// <tyr-link type="verifies" target="89ca6405-c79f-4dd0-8696-cd188ba604cf"/>
    /// </tyr-item>
    #[test]
    fn registry_and_schemas() {
        let ops = operations();
        let mut names: Vec<_> = ops.iter().map(|o| o.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), ops.len(), "duplicate operation names");
        for o in &ops {
            for s in [(o.args_schema)(), (o.result_schema)()] {
                assert_eq!(s["type"], "object", "{}: {s}", o.name);
                assert!(s["$schema"].as_str().unwrap().contains("2020-12"));
            }
            assert!(!o.description.is_empty());
        }
        assert_eq!(find("unlink").unwrap().kind, Kind::Destructive);
        assert_eq!(find("list").unwrap().kind, Kind::Read);
        assert_eq!(find("nope").unwrap_err().kind, ErrorKind::NotFound);
        let d = describe(Some("show")).unwrap();
        assert_eq!(d["api_version"], API_VERSION);
        assert_eq!(d["operations"][0]["args"]["required"][0], "item");
    }

    /// <tyr-item id="e30abc6d-2d76-4dc1-8e2b-bd2758db39a9" type="unittest">
    /// A read-only workspace refuses every write operation of the registry and every
    /// writing library function, and leaves the files untouched.
    /// <tyr-link type="verifies" target="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5"/>
    /// </tyr-item>
    #[test]
    fn read_only_refuses_writes() {
        let d = example();
        let before = contents(d.path());
        let mut ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let args = |name: &str| match name {
            "create" => json!({"type": "test", "file": "tests/test_x.py", "title": "X"}),
            "link" | "unlink" => json!({"from": "SW-BRK-1", "to": "SYS-BRK-2"}),
            "set" => json!({"item": "SW-BRK-1", "fields": ["status=draft"]}),
            "show" | "trace" | "log" | "diff" | "obsolete" => json!({"item": "SW-BRK-1"}),
            _ => json!({}),
        };
        let mut writes = 0;
        for o in operations() {
            let r = o.run(&mut ws, args(o.name));
            if matches!(o.name, "impact" | "log" | "diff") {
                // History needs `vcs:` in the model, which the example does not set.
                assert_eq!(
                    r.err().map(|e| e.kind),
                    Some(ErrorKind::NotAllowed),
                    "{}",
                    o.name
                );
            } else if o.kind == Kind::Read {
                assert!(r.is_ok(), "{}: {:?}", o.name, r.err());
            } else {
                writes += 1;
                assert_eq!(
                    r.err().map(|e| e.kind),
                    Some(ErrorKind::ReadOnly),
                    "{}",
                    o.name
                );
            }
        }
        assert_eq!(writes, 7);
        // The library functions check too, not only the registry.
        let l = link::LinkArgs {
            from: "SW-BRK-1".into(),
            link_type: None,
            to: "SYS-BRK-2".into(),
        };
        assert_eq!(link::link(&ws, &l).unwrap_err().kind, ErrorKind::ReadOnly);
        assert_eq!(link::unlink(&ws, &l).unwrap_err().kind, ErrorKind::ReadOnly);
        let c: create::CreateArgs =
            serde_json::from_value(json!({"type": "test", "file": "tests/test_x.py"})).unwrap();
        assert_eq!(create::run(&ws, &c).unwrap_err().kind, ErrorKind::ReadOnly);
        // Without a file, create only renders the item, which is allowed.
        let c: create::CreateArgs = serde_json::from_value(json!({"type": "test"})).unwrap();
        assert!(create::run(&ws, &c).is_ok());
        let fix = check::run(
            &mut ws,
            &CheckArgs {
                fix: true,
                ..CheckArgs::default()
            },
        );
        assert_eq!(fix.unwrap_err().kind, ErrorKind::ReadOnly);
        assert_eq!(contents(d.path()), before);
    }

    /// <tyr-item id="4351db2b-d874-4462-9ab6-11207fbec434" type="unittest">
    /// Operations report failures with the matching error kind.
    /// <tyr-link type="verifies" target="4e032bad-5c82-4203-a4cc-806ecb70e3fc"/>
    /// </tyr-item>
    #[test]
    fn error_kinds() {
        let d = example();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite)
            .unwrap()
            .at_root();
        let mut kind = |op: &str, a: Value| find(op).unwrap().run(&mut ws, a).err().map(|e| e.kind);
        use ErrorKind::*;
        assert_eq!(kind("show", json!({"item": "REQ-NOPE"})), Some(NotFound));
        assert_eq!(kind("show", json!({})), Some(InvalidInput));
        assert_eq!(kind("show", json!({"item": 3})), Some(InvalidInput));
        assert_eq!(kind("list", json!({"type": ["nope"]})), Some(InvalidInput));
        assert_eq!(
            kind("list", json!({"query": "type =="})),
            Some(InvalidInput)
        );
        assert_eq!(
            kind("create", json!({"type": "test", "file": "../out.py"})),
            Some(NotAllowed)
        );
        assert_eq!(
            kind("create", json!({"type": "test", "file": "docs/x.md"})),
            Some(NotAllowed)
        );
        assert_eq!(
            kind(
                "link",
                json!({"from": "SW-BRK-1", "link_type": "nope", "to": "SYS-BRK-2"})
            ),
            Some(InvalidInput)
        );
        assert_eq!(
            kind("unlink", json!({"from": "SW-BRK-1", "to": "SW-BRK-2"})),
            Some(NotFound)
        );
        assert_eq!(
            kind("model", json!({"x": 1})),
            None,
            "unknown keys are ignored"
        );
        let e = Workspace::open(
            &d.path().parent().unwrap().join("no-such-dir"),
            Access::ReadOnly,
        );
        assert!(e.is_err());
    }
}
