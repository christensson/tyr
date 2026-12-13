//! The known issues the self-test reports: those of `validation/index.json` (from
//! `docs/known-issues.md`, as known when this tyr was built) that affect its version.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// Where the current list is: issues found after a build are added there.
pub(crate) const CURRENT_LIST: &str =
    "https://github.com/christensson/tyr/blob/main/docs/known-issues.md";

/// A known issue, as the index lists it and the report gives it.
#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct KnownIssue {
    pub key: String,
    pub title: String,
    pub text: String,
    /// `malfunction` or `limit`.
    pub kind: String,
    pub uses: Vec<String>,
    /// The first version it affects.
    pub found_in: String,
    /// The version that fixed it; none while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_in: Option<String>,
    /// Its issue in the tracker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// The requirements whose behaviour it is about, by key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affects: Vec<String>,
}

impl KnownIssue {
    /// Whether it affects `version`: found in it or before, and not fixed by it.
    pub(crate) fn affects_version(&self, version: &str) -> bool {
        compare(&self.found_in, version) != Ordering::Greater
            && (self.fixed_in.as_deref()).is_none_or(|f| compare(version, f) == Ordering::Less)
    }
}

/// The issues of `list` that affect `version`, in the list's order.
pub(crate) fn of_version(list: &[KnownIssue], version: &str) -> Vec<KnownIssue> {
    (list.iter())
        .filter(|k| k.affects_version(version))
        .cloned()
        .collect()
}

/// Two versions compared as dotted numbers (`0.10.0` after `0.9.2`); a part that is no
/// number (a pre-release's `-rc.1`) counts as 0, a missing part too.
fn compare(a: &str, b: &str) -> Ordering {
    let parts = |v: &str| -> Vec<u64> {
        let core = v.split(['-', '+']).next().unwrap_or_default();
        core.split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x.cmp(&y);
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(found_in: &str, fixed_in: Option<&str>) -> KnownIssue {
        KnownIssue {
            key: "KI-1".into(),
            title: "t".into(),
            text: String::new(),
            kind: "malfunction".into(),
            uses: vec!["U2".into()],
            found_in: found_in.into(),
            fixed_in: fixed_in.map(str::to_string),
            issue: None,
            affects: Vec::new(),
        }
    }

    /// <tyr-item id="2f620519-69a8-4a46-9f69-39b107dc0deb" type="unittest">
    /// A known issue affects the versions from its `found_in` up to, not including, its
    /// `fixed_in`, compared as dotted numbers (0.10.0 after 0.9.2); an open one every
    /// version from its `found_in` on; the self-test lists only those of its version.
    /// <tyr-link type="verifies" target="5a329f26-be7f-4500-bfe6-656ca9917729"></tyr-link>
    /// </tyr-item>
    #[test]
    fn known_issues_by_version() {
        let fixed = issue("0.3.0", Some("0.10.0"));
        for (v, affected) in [
            ("0.2.9", false),
            ("0.3.0", true),
            ("0.9.2", true),
            ("0.10.0", false),
            ("1.0.0", false),
        ] {
            assert_eq!(fixed.affects_version(v), affected, "{v}");
        }
        let open = issue("0.3.0", None);
        assert!(!open.affects_version("0.2.0"));
        assert!(open.affects_version("0.3.0"));
        assert!(open.affects_version("12.0.1"));
        assert_eq!(compare("0.3", "0.3.0"), Ordering::Equal);
        assert_eq!(compare("1.0.0-rc.1", "1.0.0"), Ordering::Equal);
        let list = [issue("0.2.0", Some("0.3.0")), issue("0.3.0", None)];
        let listed: Vec<String> = (of_version(&list, "0.3.0").iter())
            .map(|k| k.found_in.clone())
            .collect();
        assert_eq!(listed, ["0.3.0"]);
    }
}
