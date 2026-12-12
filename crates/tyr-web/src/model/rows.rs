//! The Model perspective's Summary as data: the trace schema from the `model` operation's
//! JSON and the coverage rules from `info`'s, through tyr-core's `model::trace`, so that
//! every front end says them alike (ADR 0003). Pure functions, tested natively.

use serde_json::Value;
use tyr_core::diagnostic::Severity;
use tyr_core::model::trace::{Obligation, RuleView, Schema};

use super::list;

/// A link rule as the model's JSON gives it, owned, for [`RuleView`].
struct Rule {
    name: String,
    from: Vec<String>,
    to: Vec<String>,
    up: bool,
    incoming: (Option<Severity>, Vec<String>),
    outgoing: (Option<Severity>, Vec<String>),
    review: bool,
}

/// A rule's `require_incoming` or `require_outgoing` as the JSON writes it (`false`,
/// `true`, `"warn"`, or `{any_of, severity}`): its severity and the other link names that
/// meet it.
fn requirement(v: &Value, own: &str) -> (Option<Severity>, Vec<String>) {
    match v {
        Value::Bool(true) => (Some(Severity::Error), Vec::new()),
        Value::String(s) if s == "warn" => (Some(Severity::Warning), Vec::new()),
        Value::Object(o) => {
            let sev = if o.get("severity").and_then(Value::as_str) == Some("warn") {
                Severity::Warning
            } else {
                Severity::Error
            };
            let others = list(&v["any_of"])
                .into_iter()
                .filter(|n| n != own)
                .collect();
            (Some(sev), others)
        }
        _ => (None, Vec::new()),
    }
}

fn rules(m: &Value) -> Vec<Rule> {
    (m["links"].as_array().into_iter().flatten())
        .map(|l| {
            let name = l["name"].as_str().unwrap_or("?").to_string();
            Rule {
                from: list(&l["from"]),
                to: list(&l["to"]),
                up: l["direction"].as_str() != Some("down"),
                incoming: requirement(&l["require_incoming"], &name),
                outgoing: requirement(&l["require_outgoing"], &name),
                review: l["review"] == true,
                name,
            }
        })
        .collect()
}

/// The model's item types, in its order.
pub fn type_names(m: &Value) -> Vec<String> {
    (m["items"].as_array().into_iter().flatten())
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect()
}

/// The trace schema of the model's JSON: the matrix's rows, columns and cells.
pub fn schema(m: &Value) -> Schema {
    let owned = rules(m);
    let views: Vec<RuleView> = owned
        .iter()
        .map(|r| RuleView {
            name: &r.name,
            from: &r.from,
            to: &r.to,
            up: r.up,
            incoming: r.incoming.0,
            incoming_any_of: &r.incoming.1,
            outgoing: r.outgoing.0,
            outgoing_any_of: &r.outgoing.1,
            review: r.review,
        })
        .collect();
    Schema::new(&type_names(m), &views)
}

/// A link type in a cell of the matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct CellLink {
    pub name: String,
    /// `required` or `wanted` when a coverage rule asks for it, either way.
    pub need: Option<&'static str>,
    pub review: bool,
    /// What it means, in words, for the tooltip.
    pub tip: String,
}

fn word(s: Severity) -> &'static str {
    match s {
        Severity::Error => "required",
        Severity::Warning => "wanted",
    }
}

/// The links of the cell from `from` (row) to `to` (column); empty for no link.
pub fn cell(s: &Schema, from: &str, to: &str) -> Vec<CellLink> {
    let Some(e) = s.edge(from, to) else {
        return Vec::new();
    };
    e.links
        .iter()
        .map(|l| {
            let mut tip = vec![format!("{from} {} {to}", l.name)];
            if let Some(sev) = l.outgoing {
                tip.push(format!("every {from} needs one ({})", word(sev)));
            }
            if let Some(sev) = l.incoming {
                tip.push(format!("every {to} needs one ({})", word(sev)));
            }
            if l.review {
                tip.push("reviewed: a change to the target makes the link suspect".into());
            }
            CellLink {
                name: l.name.clone(),
                need: l.severity().map(word),
                review: l.review,
                tip: tip.join("; "),
            }
        })
        .collect()
}

/// The link rules that name no type on a side, which the matrix cannot show: their name,
/// source and target types (empty: any type), and whether the target is downstream.
pub fn open_rules(m: &Value) -> Vec<(String, Vec<String>, Vec<String>, bool)> {
    rules(m)
        .into_iter()
        .filter(|r| r.from.is_empty() || r.to.is_empty())
        .map(|r| (r.name, r.from, r.to, !r.up))
        .collect()
}

/// A coverage rule of the `coverage` or `info` result as an obligation, to say it in
/// words and to find what it misses.
pub fn obligation(row: &Value) -> Obligation {
    let types = list(&row["item_types"]);
    Obligation {
        subjects: if types == ["any"] { Vec::new() } else { types },
        links: std::iter::once(row["link"].as_str().unwrap_or("?").to_string())
            .chain(list(&row["any_of"]))
            .collect(),
        others: list(&row["other_types"]),
        incoming: row["direction"] != "outgoing",
        severity: if row["severity"] == "warning" {
            Severity::Warning
        } else {
            Severity::Error
        },
    }
}

/// The reviewed link types (each once, in the model's order) and the fields whose changes
/// do not make a link suspect, as `type.field`.
pub fn reviewed(m: &Value) -> (Vec<String>, Vec<String>) {
    let mut links: Vec<String> = Vec::new();
    for l in m["links"].as_array().into_iter().flatten() {
        if l["review"] == true
            && let Some(n) = l["name"].as_str()
            && !links.iter().any(|x| x == n)
        {
            links.push(n.to_string());
        }
    }
    let mut fields = Vec::new();
    for t in m["items"].as_array().into_iter().flatten() {
        for f in t["fields"].as_array().into_iter().flatten() {
            if f["suspect"] == false {
                fields.push(format!(
                    "{}.{}",
                    t["name"].as_str().unwrap_or("?"),
                    f["name"].as_str().unwrap_or("?")
                ));
            }
        }
    }
    (links, fields)
}

/// The Summary's contents: each section's anchor and label, and whether the label is a
/// name (shown in mono). Only sections that exist.
pub fn contents(m: &Value) -> Vec<(String, String, bool)> {
    let mut out = vec![
        ("trace".to_string(), "Traceability".to_string(), false),
        ("coverage".into(), "Coverage and review".into(), false),
        ("types".into(), "Item types".into(), false),
    ];
    out.extend(
        type_names(m)
            .into_iter()
            .map(|t| (format!("type-{t}"), t, true)),
    );
    out.push(("links".into(), "Link types".into(), false));
    if m["autolinks"].as_array().is_some_and(|a| !a.is_empty()) {
        out.push(("autolinks".into(), "Autolinks".into(), false));
    }
    out
}

/// `a`, `a or b`, `a, b or c`.
pub fn or_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn brake() -> Value {
        json!({
            "items": [{"name": "sys_req", "fields": [{"name": "status", "suspect": false}]},
                {"name": "sw_req"}, {"name": "test"}, {"name": "note"}],
            "links": [
                {"name": "satisfies", "from": ["sys_req"], "to": ["tyr/c:customer_req"], "direction": "up", "require_incoming": true, "review": true},
                {"name": "refines", "from": ["sw_req"], "to": ["sys_req"], "direction": "up", "require_outgoing": "warn", "review": true},
                {"name": "verifies", "from": ["test"], "to": ["sw_req", "sys_req"], "direction": "up",
                    "require_incoming": {"any_of": ["verifies", "checks"], "severity": "error"}},
                {"name": "relates", "direction": "down"}
            ],
            "autolinks": [{"name": "tracker"}]
        })
    }

    /// <tyr-item id="012c4e3c-a496-40ed-abc7-62a906ea436e" type="unittest">
    /// The Summary's matrix comes from the model's JSON in trace order: rows are the types
    /// that write links and columns those they link to, the most upstream first; a cell
    /// names its links with required or wanted, reviewed and a tooltip in words; rules
    /// without types on a side are named apart, and so are the types no rule names.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn matrix_in_trace_order() {
        let m = brake();
        let s = schema(&m);
        assert_eq!(s.sources(), ["sys_req", "sw_req", "test"]);
        assert_eq!(s.targets(), ["tyr/c:customer_req", "sys_req", "sw_req"]);
        assert_eq!(s.untraced(), ["note"]);
        assert_eq!(
            cell(&s, "sys_req", "tyr/c:customer_req"),
            [CellLink {
                name: "satisfies".into(),
                need: Some("required"),
                review: true,
                tip: "sys_req satisfies tyr/c:customer_req; every tyr/c:customer_req needs one (required); reviewed: a change to the target makes the link suspect".into(),
            }]
        );
        let refines = &cell(&s, "sw_req", "sys_req")[0];
        assert_eq!((refines.need, refines.review), (Some("wanted"), true));
        assert!(cell(&s, "sw_req", "test").is_empty());
        assert_eq!(
            open_rules(&m),
            [("relates".to_string(), vec![], vec![], true)]
        );
        assert_eq!(
            contents(&m)
                .iter()
                .map(|c| c.0.as_str())
                .collect::<Vec<_>>(),
            [
                "trace",
                "coverage",
                "types",
                "type-sys_req",
                "type-sw_req",
                "type-test",
                "type-note",
                "links",
                "autolinks"
            ]
        );
        assert_eq!(
            reviewed(&m),
            (
                vec!["satisfies".to_string(), "refines".into()],
                vec!["sys_req.status".to_string()]
            )
        );
        assert_eq!(or_list(&["a".into(), "b".into(), "c".into()]), "a, b or c");
    }

    /// <tyr-item id="4927df1b-b65a-4182-a1e5-e6965d59cb7c" type="unittest">
    /// A coverage rule of `info`'s result reads as tyr-core's sentence, required or
    /// wanted, with the query for what it misses: alternatives (`any_of`), outgoing
    /// rules and rules over any type alike.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_rows_read_as_sentences() {
        let row = json!({"link": "verifies", "any_of": ["checks"], "direction": "incoming",
            "item_types": ["sw_req", "sys_req"], "other_types": ["test"], "covered": 1, "total": 3});
        let o = obligation(&row);
        assert_eq!(
            o.sentence(),
            "Every sw_req and every sys_req needs a verifies or checks link from test"
        );
        assert_eq!(o.severity_word(), "required");
        assert_eq!(
            o.uncovered_query().unwrap(),
            r#"(type == "sw_req" || type == "sys_req") && !linked_from("verifies") && !linked_from("checks")"#
        );
        let out = obligation(
            &json!({"link": "relates", "direction": "outgoing", "severity": "warning",
            "item_types": ["any"], "other_types": []}),
        );
        assert_eq!(
            out.sentence(),
            "Every item needs a relates link to any item"
        );
        assert_eq!(out.severity_word(), "wanted");
        assert_eq!(out.uncovered_query().unwrap(), r#"!links_to("relates")"#);
    }

    /// <tyr-item id="0c44be0f-04c6-492b-a3ba-6a8693a8b628" type="unittest">
    /// The matrix keeps its row headers in view as it scrolls sideways, the contents row
    /// stays at the pane's top only from 760 px, and in a pane under 760 px a coverage
    /// rule's counts go below its sentence.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn summary_styles() {
        let css = include_str!("../../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.trim_start().starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".mt-matrix th[scope=row]").contains("position: sticky; left: 0;"));
        assert!(rule(".mt-scroll").contains("overflow-x: auto"));
        assert!(rule(".mt-toc").contains("position: sticky; top: 0;"));
        let narrow = &css[css
            .find(".mt-toc { position: static; }")
            .expect("narrow contents")..];
        let pane = &narrow[narrow
            .find("@container (max-width: 759.98px)")
            .expect("narrow pane")..];
        assert!(pane[..120].contains(".mt-oblig li { grid-template-columns: minmax(0, 1fr); }"));
    }
}
