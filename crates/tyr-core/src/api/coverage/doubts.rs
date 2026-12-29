//! What stands against the numbers of a coverage although no link is missing: the one list of
//! reasons, for `tyr coverage` and its `--strict`, `tyr info`, `tyr report` and both UIs. A
//! reason more goes here, and each of them says it.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::RuleCoverage;
use crate::api::Workspace;
use crate::not_read::{self, NotRead};

/// Why a coverage may promise more than is known: `coverage --strict` fails on each. Left out of
/// a result when it is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Doubts {
    /// Places that could not be read, where items may stand that no rule counts: in this
    /// project, and in those it links into or has a rule about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_read: Vec<NotRead>,
}

impl Doubts {
    /// Those of `ws` and its coverage `rules`.
    pub(crate) fn of(ws: &Workspace, _rules: &[RuleCoverage]) -> Doubts {
        Doubts {
            not_read: not_read::of(&ws.snapshot().world()),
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
        }
    }

    pub fn is_empty(&self) -> bool {
        self.not_read.is_empty()
    }

    /// Each in words, the same in every front end.
    pub fn lines(&self) -> Vec<String> {
        (self.not_read.iter())
            .map(|n| format!("{} (`tyr check`)", n.text()))
            .collect()
    }
}
