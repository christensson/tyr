//! `tyr self-test --events FILE`: the run as events (ADR 0044), for `tyr events` with
//! tyr's own model: a `self-test` source naming the binary and where it ran, then a
//! `test-result` event per case of tyr's that is an item. The control and a team's cases
//! have no item, and no event.

use std::collections::BTreeMap;

use super::{Index, Report};

/// The events of a run, in the log form: the source line, then one line per case.
pub(super) fn text(report: &Report, index: &Index) -> String {
    let ids: BTreeMap<&str, &str> = (index.cases.iter())
        .map(|c| (c.case.as_str(), c.id.as_str()))
        .collect();
    let r = &report.results;
    let system = match &report.run.system_version {
        Some(v) => format!("{}, {v}", report.run.system),
        None => report.run.system.clone(),
    };
    let mut fields = vec![("tyr", r.tyr.as_str())];
    if let Some(build) = &r.build {
        fields.push(("build", build));
    }
    fields.extend([
        ("target", r.target.as_str()),
        ("binary_sha256", &r.binary_sha256),
        ("system", &system),
        ("date", &report.run.date),
    ]);
    let mut out = format!(
        "<tyr-event-source type=\"self-test\"{}/>\n",
        attributes(&fields)
    );
    for case in &r.cases {
        let Some(id) = ids.get(case.case.as_str()) else {
            continue;
        };
        let status = match case.verdict.as_str() {
            "pass" => "passed",
            "fail" => "failed",
            _ => "skipped",
        };
        let mut fields = vec![("target", *id), ("status", status), ("test", &case.case)];
        if let Some(reason) = &case.reason {
            fields.push(("note", reason));
        }
        out += &format!("<tyr-event{}/>\n", attributes(&fields));
    }
    out
}

/// ` name="value"` for each field, the value escaped as XML wants it in an attribute.
fn attributes(fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (name, value) in fields {
        let value = (value.replace('&', "&amp;"))
            .replace('<', "&lt;")
            .replace('"', "&quot;")
            .replace(['\r', '\n'], " ");
        out += &format!(" {name}=\"{value}\"");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{CaseResult, Control, IndexCase, Results, Run};
    use super::*;

    fn case(name: &str, verdict: &str, reason: Option<&str>) -> CaseResult {
        CaseResult {
            case: name.into(),
            title: String::new(),
            verifies: Vec::new(),
            verdict: verdict.into(),
            reason: reason.map(String::from),
            differences: Vec::new(),
            expects_error: false,
        }
    }

    fn report(build: Option<&str>) -> Report {
        Report {
            results: Results {
                tyr: "0.2.0".into(),
                build: build.map(String::from),
                target: "x86_64-unknown-linux-gnu".into(),
                binary_sha256: "ab12".into(),
                cases_sha256: String::new(),
                index_sha256: String::new(),
                verdict: "fail".into(),
                not_tested: Vec::new(),
                partly_tested: Vec::new(),
                control: Control {
                    noticed: true,
                    differences: Vec::new(),
                },
                passed: 2,
                failed: 1,
                not_run: 1,
                uses: Vec::new(),
                cases: vec![
                    case("*", "pass", None),
                    case("dangling-link", "pass", None),
                    case("missing-field", "fail", None),
                    case(
                        "run-time/unreadable",
                        "not run",
                        Some("root reads <any> & \"all\""),
                    ),
                    case("control", "pass", None),
                ],
                team_cases: vec![case("our-case", "pass", None)],
                known_issues: Vec::new(),
                known_issues_list: String::new(),
            },
            results_sha256: String::new(),
            run: Run {
                date: "2026-12-15T20:54:03Z".into(),
                seconds: 3.0,
                binary: "/usr/bin/tyr".into(),
                work: "/tmp/w".into(),
                system: "linux x86_64".into(),
                system_version: Some("Debian 13, kernel 6.1".into()),
                processes: 10,
                team_cases: None,
            },
        }
    }

    /// <tyr-item id="c29734f5-bdfb-4c13-9f42-772c9b46b5e9" type="unittest">
    /// A run's events: the `self-test` source with tyr's version, the commit only when the
    /// binary has one, the target, the binary's hash, the system and the date; an event
    /// per case of tyr's with the case item's id, `passed`, `failed`, or `skipped` with the
    /// reason escaped as an attribute; none for the control and a team's case.
    /// <tyr-link type="verifies" target="b699eaa4-62e5-4561-99c1-5bb49cb91f03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn results_become_events() {
        let index = Index {
            uses: Vec::new(),
            requirements: Vec::new(),
            cases: ["*", "dangling-link", "missing-field", "run-time/unreadable"]
                .iter()
                .enumerate()
                .map(|(i, c)| IndexCase {
                    case: c.to_string(),
                    id: format!("id-{i}"),
                    title: String::new(),
                    verifies: Vec::new(),
                })
                .collect(),
            known_issues: Vec::new(),
        };
        let text = super::text(&report(Some("fa770be")), &index);
        assert_eq!(
            text,
            concat!(
                "<tyr-event-source type=\"self-test\" tyr=\"0.2.0\" build=\"fa770be\" ",
                "target=\"x86_64-unknown-linux-gnu\" binary_sha256=\"ab12\" ",
                "system=\"linux x86_64, Debian 13, kernel 6.1\" date=\"2026-12-15T20:54:03Z\"/>\n",
                "<tyr-event target=\"id-0\" status=\"passed\" test=\"*\"/>\n",
                "<tyr-event target=\"id-1\" status=\"passed\" test=\"dangling-link\"/>\n",
                "<tyr-event target=\"id-2\" status=\"failed\" test=\"missing-field\"/>\n",
                "<tyr-event target=\"id-3\" status=\"skipped\" test=\"run-time/unreadable\" ",
                "note=\"root reads &lt;any> &amp; &quot;all&quot;\"/>\n",
            )
        );
        let text = super::text(&report(None), &index);
        assert!(
            text.starts_with("<tyr-event-source type=\"self-test\" tyr=\"0.2.0\" target="),
            "{text}"
        );
    }
}
