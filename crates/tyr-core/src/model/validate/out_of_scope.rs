//! An event type's `out_of_scope` rules, checked (ADR 0046).

use super::super::raw::RawScopeRule;
use super::super::{EventSourceType, EventType, ScopeRule};
use super::except::Scope;
use crate::{Result, bail};

/// The rules of the event type `def` (`what` in messages), checked: refused on a type
/// without an outcome, without a reason, with an `items` or `sources` that does not
/// compile, with an `items` that names a field or a value of an enum that `scope` does not
/// have, or in `selected("TYPE")` a type that is none of `selection_types` of `project`, and
/// with a `sources` that reads a name that is no field of a source type the type accepts
/// nor `type`.
pub(super) fn rules(
    raw: Vec<RawScopeRule>,
    what: &str,
    def: &EventType,
    scope: &Scope,
    (sources, all_read): (&[EventSourceType], bool),
    (project, selection_types): (&str, &[&str]),
) -> Result<Vec<ScopeRule>> {
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    if def.outcome.is_none() {
        bail!(
            Model,
            "{what}: out_of_scope: needs an `outcome`: without one the events judge nothing"
        );
    }
    let types: Vec<&EventSourceType> = (sources.iter())
        .filter(|s| def.from_source(&s.name))
        .collect();
    let mut out = Vec::new();
    for (k, r) in raw.into_iter().enumerate() {
        let what = format!("{what}: out_of_scope ({})", crate::api::events::letter(k));
        let reason = r.reason.as_deref().map(str::trim).unwrap_or_default();
        if reason.is_empty() {
            bail!(
                Model,
                "{what}: reason: say why a run is not meant to judge these items"
            );
        }
        if reason.contains('\n') {
            bail!(Model, "{what}: reason: one line");
        }
        let items = r.items.trim().to_string();
        if items.is_empty() {
            bail!(
                Model,
                "{what}: items: give a query, as `tyr list --query` takes"
            );
        }
        let query = match crate::query::Query::compile(&items) {
            Ok(q) => q,
            Err(e) => bail!(Model, "{what}: items: {e}"),
        };
        // A typo in `selected("TYPE")` would put every item out of scope (ADR 0047).
        for ty in query.selected_names() {
            let Some(ty) = ty else {
                bail!(
                    Model,
                    "{what}: items: selected: name the selection type in quotes, as `selected(\"TYPE\")`, so that it is checked when the model is read"
                );
            };
            if !selection_types.contains(&ty.as_str()) {
                bail!(
                    Model,
                    "{what}: items: selected: {}",
                    crate::query::unknown_type(&ty, project, selection_types)
                );
            }
        }
        // A typo would excuse nothing, or with `!` everything, without a word.
        if let Some(m) = scope.mistake(&query) {
            bail!(Model, "{what}: items: {m}");
        }
        let sources = match r.sources.as_deref().map(str::trim) {
            None => None,
            Some("") => bail!(
                Model,
                "{what}: sources: give an expression over a source's fields, or leave it out (every source)"
            ),
            Some(x) => {
                let expr = crate::query::ValueExpr::compile(x, false)
                    .map_err(|e| crate::err!(Model, "{what}: sources: invalid expression: {e}"))?;
                for v in &expr.vars {
                    let known =
                        !all_read || v == "type" || types.iter().any(|t| t.field(v).is_some());
                    if !known {
                        let mut names: Vec<&str> = vec!["type"];
                        for t in &types {
                            names.extend(t.fields.iter().map(|f| f.name.as_str()));
                        }
                        names.sort();
                        names.dedup();
                        bail!(
                            Model,
                            "{what}: sources: '{v}' is no field of event source {} (known: {}){}",
                            (types.iter())
                                .map(|t| t.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" or "),
                            names.join(", "),
                            crate::diagnostic::suggestion(v, &names)
                        );
                    }
                }
                Some(x.to_string())
            }
        };
        out.push(ScopeRule {
            items,
            sources,
            reason: reason.to_string(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::model::Model;
    use std::path::Path;

    const BASE: &str = concat!(
        "items:\n  - name: test\n  - name: req\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
        "field_types:\n  - {name: verdict, type: enum, values: [passed, failed]}\n",
        "event_sources:\n",
        "  - {name: run, fields: [{name: lane, type: string}]}\n",
        "  - {name: rig, fields: [{name: bench, type: string}]}\n",
        "  - {name: other, fields: [{name: elsewhere, type: string}]}\n",
        "events:\n  - name: result\n    sources: [run, rig]\n    targets: test\n",
        "    fields: [{name: status, type: verdict}]\n",
    );
    const OUTCOME: &str = "    outcome: {field: status, pass: [passed], through: verifies}\n";

    fn load(text: &str) -> crate::Result<Model> {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
    }

    /// <tyr-item id="5c2e8a41-7d3f-4b96-a1e5-3f8c0d6b9e27" type="unittest">
    /// An event type's `out_of_scope` rules are refused without a reason, on a type
    /// without an outcome, with an `items` or `sources` that does not compile, and with
    /// a `sources` that reads a name that is no field of a source type the type accepts
    /// (a field of a type it does not accept included); `type` and a field of only one
    /// of two accepted source types are accepted, and `tyr model` lists the rules,
    /// lettered, with their reasons and what a rule matching tests excuses.
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn out_of_scope_rules_are_checked() {
        let rules = |r: &str| format!("{BASE}{OUTCOME}    out_of_scope:\n{r}");
        let ok = load(&rules(concat!(
            "      - {items: 'key == \"T-1\"', sources: 'type == \"rig\" || lane != \"web\"', reason: Runs on the rig.}\n",
            "      - {items: 'true', sources: 'bench == \"b2\"', reason: Not on bench 2.}\n",
            "      - {items: 'type == \"req\"', reason: Every run.}\n",
        )))
        .unwrap();
        let e = ok.event_type("result").unwrap();
        assert_eq!(e.out_of_scope.len(), 3);
        assert_eq!(e.out_of_scope[2].sources, None);
        let text = ok.describe();
        assert!(
            text.contains("      (a) items `key == \"T-1\"` in runs where `type == \"rig\" || lane != \"web\"`: Runs on the rig.\n"),
            "{text}"
        );
        assert!(text.contains("      (c) items `type == \"req\"` in every run: Every run.\n"));
        assert!(text.contains("a rule matching tests also excuses the items only they verify"));
        assert_eq!(
            ok.to_json()["events"][0]["out_of_scope"][1]["reason"],
            "Not on bench 2."
        );
        let refused = |text: String| load(&text).unwrap_err().to_string();
        for (text, want) in [
            (
                rules("      - {items: 'true'}\n"),
                "out_of_scope (a): reason: say why",
            ),
            (
                rules("      - {items: 'true', reason: ' '}\n"),
                "reason: say why",
            ),
            (
                format!("{BASE}    out_of_scope: [{{items: 'true', reason: x}}]\n"),
                "out_of_scope: needs an `outcome`",
            ),
            (
                rules("      - {items: 'true', reason: x}\n      - {items: 'key ==', reason: y}\n"),
                "out_of_scope (b): items: invalid query",
            ),
            (
                rules("      - {items: 'true', sources: 'lane ==', reason: x}\n"),
                "sources: invalid expression",
            ),
            (
                rules("      - {items: 'true', sources: 'lnae != \"web\"', reason: x}\n"),
                "'lnae' is no field of event source run or rig (known: bench, lane, type); did you mean 'lane'?",
            ),
            (
                rules("      - {items: 'true', sources: 'elsewhere == \"x\"', reason: x}\n"),
                "'elsewhere' is no field of event source run or rig",
            ),
        ] {
            let e = refused(text.clone());
            assert!(e.contains(want), "{text}: {e}");
        }
    }

    /// <tyr-item id="2f7c9e1a-5b3d-4a86-b0e4-6d1a8c3f5e92" type="unittest">
    /// An `out_of_scope` rule's `items` that calls `selected("TYPE")` with a type that is
    /// no selection type of the model is refused when the model is read, naming the
    /// selection types, and so is a type not given in quotes (it could not be checked); a
    /// selection type is accepted.
    /// <tyr-link type="verifies" target="a1b83ea4-db0f-47f9-afb2-e1032b3038c9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn selected_in_a_rule_names_a_selection_type() {
        let model = |q: &str| {
            format!(
                "id: demo/v\n{}  - {{name: scope, selection: true}}\n{}{OUTCOME}    out_of_scope:\n      - {{items: '{q}', reason: Not ours.}}\n",
                "items:\n  - name: test\n  - name: req\n",
                BASE.trim_start_matches("items:\n  - name: test\n  - name: req\n")
            )
        };
        assert!(load(&model("type == \"req\" && !selected(\"scope\")")).is_ok());
        for (q, want) in [
            (
                "type == \"req\" && !selected(\"scop\")",
                "out_of_scope (a): items: selected: 'scop' is no selection type of demo/v; selection types: scope; did you mean 'scope'?",
            ),
            ("!selected(\"req\")", "'req' is no selection type"),
            ("!selected(type)", "name the selection type in quotes"),
            ("!\"scope\".selected()", "name the selection type in quotes"),
        ] {
            let e = load(&model(q)).unwrap_err().to_string();
            assert!(e.contains(want), "{q}: {e}");
        }
        let none = BASE.to_string()
            + OUTCOME
            + "    out_of_scope: [{items: '!selected(\"x\")', reason: y}]\n";
        let e = load(&none).unwrap_err().to_string();
        assert!(
            e.contains("'x' is no selection type of this project; the model marks no item type `selection: true`"),
            "{e}"
        );
    }

    /// <tyr-item id="805630f0-8f8c-4b4d-9d88-e3cf0c6b6ac5" type="unittest">
    /// An `out_of_scope` rule's `items` is refused when the model is read when it names a
    /// field no item type has (or documents, for `doc`), a value its enum does not have, an
    /// item type the model does not have, or treats a field of several values as one, each once and with what to write; a field of
    /// any item type is accepted, the names of another project's items are left to `check`,
    /// and beside an item type that failed only that is told.
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn names_in_items_are_checked() {
        let base = BASE.replace(
            "  - name: test\n",
            "  - name: test\n    fields: [{name: runs_on, type: {type: enum, values: [linux, windows]}, multiple: true}]\n",
        );
        let base = base.replace(
            "event_sources:\n",
            "documents: {fields: [{name: state, type: string}]}\nevent_sources:\n",
        );
        // The source type's default event names the type whose rule is refused.
        let base = base.replace("{name: run, ", "{name: run, default_event: result, ");
        let model = |base: &str, q: &str| {
            format!("{base}{OUTCOME}    out_of_scope: [{{items: '{q}', reason: x}}]\n")
        };
        for (q, want) in [
            (
                "!(\"winodws\" in runs_on)",
                "events 'result': out_of_scope (a): items: 'winodws' is no value of runs_on (linux, windows); did you mean 'windows'?",
            ),
            (
                "\"linux\" in run_on",
                "out_of_scope (a): items: 'run_on' is no field of test or req (fields: runs_on); did you mean 'runs_on'?",
            ),
            ("doc.stat == \"x\"", "'stat' is no field of documents"),
            ("runs_on == \"linux\"", "\"linux\" in runs_on"),
            (
                "type != \"tets\"",
                "unknown item type 'tets' (the model defines: test, req); did you mean 'test'?",
            ),
        ] {
            let e = load(&model(&base, q)).unwrap_err().to_string();
            assert!(e.contains(want), "{q}: {e}");
            assert!(!e.contains("problems"), "told once: {e}");
        }
        for q in [
            "size(runs_on) > 0 && !(\"windows\" in runs_on)",
            "!has(fields.runs_on) && doc.state == \"x\"",
        ] {
            load(&model(&base, q)).unwrap();
        }
        let other = "id: demo/main\nexternals: [{id: demo/ext, path: ../ext}]\n".to_string()
            + &base.replace("targets: test", "targets: [test, \"demo/ext:test\"]");
        load(&model(&other, "sold_in == \"eu\"")).unwrap();
        let broken = base.replace("type: enum, values: [linux, windows]", "type: nonsense");
        let e = load(&model(&broken, "\"linux\" in runs_on"))
            .unwrap_err()
            .to_string();
        assert!(!e.contains("out_of_scope"), "{e}");
    }
}
