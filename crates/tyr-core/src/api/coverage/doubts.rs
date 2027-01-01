//! What stands against the numbers of a coverage although no link is missing: the one list of
//! reasons, for `tyr coverage` and its `--strict`, `tyr info`, `tyr report` and both UIs. A
//! reason more goes here, and each of them says it.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::RuleCoverage;
use crate::api::Workspace;
use crate::api::version::named::CopyIs;
use crate::graph::{ItemRef, World};
use crate::not_read::{self, NotRead};

/// Another project whose copy here is not the version the model names, or not known to be: what
/// was counted by it may be otherwise in that version (ADR 0058).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OtherVersion {
    pub project: String,
    /// The version, as the model writes it.
    pub version: String,
    pub copy: CopyIs,
}

impl OtherVersion {
    /// Project `k` of `w`; `None` when nothing is named of it or it is that version.
    pub(crate) fn of(w: &World, k: usize) -> Option<OtherVersion> {
        let v = w.versions[k].filter(|_| w.version_in_doubt(k))?;
        Some(OtherVersion {
            project: w.ids[k]?.to_string(),
            version: v.name.clone(),
            copy: v.copy,
        })
    }

    fn read(v: &Value) -> Option<OtherVersion> {
        Some(OtherVersion {
            project: v["project"].as_str()?.to_string(),
            version: v["version"].as_str()?.to_string(),
            copy: match v["copy"].as_str()? {
                "differs" => CopyIs::Differs,
                "lacks" => CopyIs::Lacks,
                _ => CopyIs::NotCompared,
            },
        })
    }
}

/// That the copies of `projects` are not the versions named, in words, the same below a rule and
/// in the verdict: `the copy of acme/lib here is not version v2.0, which the model names`; `None`
/// without any.
pub fn other_version_line(projects: &[OtherVersion]) -> Option<String> {
    Some(match projects {
        [] => return None,
        [p] => format!(
            "the copy of {} here is {}",
            p.project,
            p.copy.words(&p.version)
        ),
        many => {
            let ids: Vec<&str> = many.iter().map(|p| p.project.as_str()).collect();
            format!(
                "the copies of {} here are not the versions the model names, or not known to be",
                crate::users::some_of(&ids, "and")
            )
        }
    })
}

/// That `count` of a rule's covered items have no test behind their link, in words, the same in
/// every front end: `1 of these counts only through a test that isn't there: R-4`, the first of
/// `names`, where they are told; `None` for none.
pub fn test_gone_line(count: usize, names: &[String]) -> Option<String> {
    let what = match count {
        0 => return None,
        1 => "1 of these counts only through a test that isn't there".to_string(),
        n => format!("{n} of these count only through tests that aren't there"),
    };
    Some(match names {
        [] => what,
        _ => format!("{what}: {}", crate::users::some_of(names, "and")),
    })
}

/// That `count` items are not counted, since each has the id of an earlier one, in words, the same
/// in every front end: `not counted: R-2, its id is that of another item`, the first of `names`,
/// where they are told; `None` for none.
pub fn copies_line(count: usize, names: &[String]) -> Option<String> {
    Some(match (names, count) {
        (_, 0) => return None,
        ([], 1) => "1 item is not counted: its id is another item's".to_string(),
        ([], n) => format!("{n} items are not counted: their ids are other items'"),
        ([name], _) => format!("not counted: {name}, its id is that of another item"),
        _ => format!(
            "not counted: {}, their ids are those of other items",
            crate::users::some_of(names, "and")
        ),
    })
}

/// The `other_version` of a result, by hand as [`Doubts::read`].
pub fn read_other_version(v: &Value) -> Vec<OtherVersion> {
    (v.as_array().into_iter().flatten())
        .filter_map(OtherVersion::read)
        .collect()
}

/// Why a coverage may promise more than is known: `coverage --strict` fails on each. Left out of
/// a result when it is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Doubts {
    /// Places that could not be read, where items may stand that no rule counts: in this
    /// project, and in those it links into or has a rule about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_read: Vec<NotRead>,
    /// The projects by which something here was counted, or from which the model takes
    /// definitions, whose copy is not the version the model names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_version: Vec<OtherVersion>,
    /// How many covered items have only a link from a test that is gone or switched off; one that
    /// two rules count so counts twice, as a missing link does.
    #[serde(skip_serializing_if = "is_zero")]
    pub test_gone: usize,
    /// How many items a rule is about and none counts, since an earlier item has their id, each
    /// once: neither covered nor missing a link.
    #[serde(skip_serializing_if = "is_zero")]
    pub copies: usize,
    /// The other projects that some of these items are in, whose own check names them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copies_in: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Doubts {
    /// Those of `ws` and its coverage `rules`.
    pub(crate) fn of(ws: &Workspace, rules: &[RuleCoverage]) -> Doubts {
        let w = ws.snapshot().world();
        let taken = &w.own().project.model.taken;
        let counted = |o: &OtherVersion| rules.iter().any(|r| r.other_version.contains(o));
        // Without a rule nothing is counted, by whatever definitions.
        let defines = |o: &OtherVersion| {
            !rules.is_empty() && taken.iter().any(|t| t.through().contains(&&*o.project))
        };
        let copies: HashSet<ItemRef> = (rules.iter().flat_map(|r| &r.copies_at).copied()).collect();
        Doubts {
            not_read: not_read::of(&w),
            other_version: (1..w.ids.len())
                .filter_map(|k| OtherVersion::of(&w, k))
                .filter(|o| counted(o) || defines(o))
                .collect(),
            test_gone: rules.iter().map(|r| r.test_gone).sum(),
            copies_in: (1..w.ids.len())
                .filter(|&k| copies.iter().any(|r| r.project == k))
                .filter_map(|k| Some(w.ids[k]?.to_string()))
                .collect(),
            copies: copies.len(),
        }
    }

    /// What a result's `doubts` says, by hand: serde would make the browser's code larger.
    pub fn read(v: &Value) -> Doubts {
        let list = |k: &str| v[k].as_array().into_iter().flatten();
        Doubts {
            not_read: (list("not_read"))
                .map(|n| NotRead {
                    project: n["project"].as_str().map(str::to_string),
                    places: n["places"].as_u64().unwrap_or(0) as usize,
                })
                .collect(),
            other_version: read_other_version(&v["other_version"]),
            test_gone: v["test_gone"].as_u64().unwrap_or(0) as usize,
            copies: v["copies"].as_u64().unwrap_or(0) as usize,
            copies_in: (list("copies_in"))
                .filter_map(|p| Some(p.as_str()?.to_string()))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.not_read.is_empty()
            && self.other_version.is_empty()
            && self.test_gone + self.copies == 0
    }

    /// Each in words, the same in every front end.
    pub fn lines(&self) -> Vec<String> {
        (self.not_read.iter())
            .map(|n| n.text())
            .chain(match self.test_gone {
                0 => None,
                1 => Some("1 item is covered only through a test that isn't there".to_string()),
                n => Some(format!(
                    "{n} items are covered only through tests that aren't there"
                )),
            })
            .chain(other_version_line(&self.other_version))
            .map(|line| format!("{line} (`tyr check`)"))
            .chain(
                copies_line(self.copies, &[]).map(|line| match self.copies_in.is_empty() {
                    true => format!("{line} (`tyr check`)"),
                    false => {
                        let there = crate::users::some_of(&self.copies_in, "and");
                        format!("{line} (`tyr check`, also in {there})")
                    }
                }),
            )
            .collect()
    }
}
