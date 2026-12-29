//! What stands against the numbers of a coverage although no link is missing: the one list of
//! reasons, for `tyr coverage` and its `--strict`, `tyr info`, `tyr report` and both UIs. A
//! reason more goes here, and each of them says it.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::RuleCoverage;
use crate::api::Workspace;
use crate::api::version::named::CopyIs;
use crate::graph::World;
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
        Doubts {
            not_read: not_read::of(&w),
            other_version: (1..w.ids.len())
                .filter_map(|k| OtherVersion::of(&w, k))
                .filter(|o| counted(o) || defines(o))
                .collect(),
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
        }
    }

    pub fn is_empty(&self) -> bool {
        self.not_read.is_empty() && self.other_version.is_empty()
    }

    /// Each in words, the same in every front end.
    pub fn lines(&self) -> Vec<String> {
        (self.not_read.iter())
            .map(|n| n.text())
            .chain(other_version_line(&self.other_version))
            .map(|line| format!("{line} (`tyr check`)"))
            .collect()
    }
}
