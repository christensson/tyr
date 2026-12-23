//! A link requirement's `except`: the items that do not need the link, checked (ADR 0049).

use super::super::raw::RawException;
use super::super::{Exception, ItemType, split_qualified};
use crate::query::Query;
use crate::{Result, bail};

/// What the queries of a requirement's exceptions, or of an event type's `out_of_scope`
/// rules, may read.
pub(super) struct Scope<'a> {
    /// The types they are about; `None` when one is of another project, whose fields are
    /// not known here: `tyr check` looks at them once it is loaded.
    types: Option<Vec<&'a ItemType>>,
    /// The names of all the model's item types, which `type` is compared with.
    known: Vec<&'a str>,
    documents: &'a ItemType,
}

impl<'a> Scope<'a> {
    /// For the requirement of the types `subjects` (empty: every type).
    pub(super) fn new(
        subjects: &[String],
        items: &'a [ItemType],
        documents: &'a ItemType,
    ) -> Scope<'a> {
        let external = subjects.iter().any(|t| split_qualified(t).is_some());
        Scope {
            types: (!external).then(|| {
                (items.iter())
                    .filter(|i| subjects.is_empty() || subjects.contains(&i.name))
                    .collect()
            }),
            known: items.iter().map(|i| i.name.as_str()).collect(),
            documents,
        }
    }

    /// For rules over items of every type; `known`: all of them are types of this model.
    pub(super) fn every(known: bool, items: &'a [ItemType], documents: &'a ItemType) -> Scope<'a> {
        Scope {
            types: known.then(|| items.iter().collect()),
            known: items.iter().map(|i| i.name.as_str()).collect(),
            documents,
        }
    }

    /// What is wrong with the names and values `query` reads: a field of several values
    /// treated as one, a field no type has, a value its enum does not have, an item type the
    /// model does not have.
    pub(super) fn mistake(&self, query: &Query) -> Option<String> {
        query.misread(self.types.as_ref()?, &[self.documents], &self.known)
    }
}

/// The exceptions of the requirement `what`, checked: refused when there are none, without
/// a reason, with a query that does not compile or calls `selected`, and with one that names
/// a field or a value of an enum that `scope` does not have.
pub(super) fn exceptions(
    raw: Vec<RawException>,
    what: &str,
    scope: &Scope,
) -> Result<Vec<Exception>> {
    if raw.is_empty() {
        bail!(
            Model,
            "{what}: except is empty: give the items that do not need the link, or leave it out"
        );
    }
    let mut out = Vec::new();
    for (k, r) in raw.into_iter().enumerate() {
        let what = format!("{what}: except ({})", crate::api::events::letter(k));
        let reason = r.reason.as_deref().map(str::trim).unwrap_or_default();
        if reason.is_empty() {
            bail!(
                Model,
                "{what}: reason: say why these items do not need the link"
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
        let query = match Query::compile(&items) {
            Ok(q) => q,
            Err(e) => bail!(Model, "{what}: items: {e}"),
        };
        if query.calls("selected") {
            bail!(
                Model,
                "{what}: items: selected: what a project selects of a product is for `out_of_scope` rules of an event type; an exception holds wherever the item is used"
            );
        }
        if let Some(m) = scope.mistake(&query) {
            bail!(Model, "{what}: items: {m}");
        }
        out.push(Exception {
            items,
            reason: reason.to_string(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::model::{Exception, Model};

    fn model(require: &str) -> Result<Model, String> {
        let text = concat!(
            "items:\n",
            "  - name: req\n",
            "    fields:\n",
            "      - {name: verified_by, type: {type: enum, values: [test, review]}}\n",
            "      - {name: kinds, type: {type: enum, values: [test, review]}, multiple: true}\n",
            "  - name: test\n",
            "links:\n",
            "  - {name: verifies, from: test, to: req, require_incoming: REQUIRE}\n",
        );
        let root = std::path::Path::new("/proj");
        Model::from_str(
            &text.replace("REQUIRE", require),
            root,
            &root.join("tyr-model.yaml"),
        )
        .map_err(|e| e.to_string())
    }

    /// <tyr-item id="3a2e41ee-26ec-46af-8c11-c038fb168196" type="unittest">
    /// The model refuses exceptions without a query or a reason, a query that cannot work,
    /// an unknown severity and `off` without exceptions, each naming what to write.
    /// <tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"></tyr-link>
    /// </tyr-item>
    #[test]
    fn exceptions_are_checked_with_the_model() {
        for (require, want) in [
            ("{except: []}", "except"),
            ("{except: [{items: 'true'}]}", "reason"),
            ("{except: [{items: 'true', reason: ''}]}", "reason"),
            ("{except: [{reason: Why.}]}", "items"),
            (
                "{except: [{items: 'verified_by ==', reason: Why.}]}",
                "except (a)",
            ),
            (
                "{except: [{items: 'selected(\"x\")', reason: Why.}]}",
                "selected",
            ),
            (
                "{except: [{items: 'kinds == \"test\"', reason: Why.}]}",
                "\"test\" in kinds",
            ),
            (
                "{except: [{items: 'verified_by == \"reveiw\"', reason: Why.}]}",
                "'review'",
            ),
            (
                "{except: [{items: 'true', reason: Why.}], severity: maybe}",
                "error, warn or off",
            ),
            (
                "{except: [{items: 'type != \"rqe\"', reason: Why.}]}",
                "except (a): items: unknown item type 'rqe' (the model defines: req, test); did you mean 'req'?",
            ),
            ("{severity: off}", "`false`"),
            ("{severity: warn}", "any_of"),
        ] {
            let e = model(require)
                .err()
                .unwrap_or_else(|| panic!("{require} was taken"));
            assert!(e.contains(want), "{require}: {e}");
        }
    }

    /// <tyr-item id="ec587206-c6d2-4082-9864-7d352cbe9dfb" type="unittest">
    /// `severity: off`, written bare or quoted, keeps the exceptions and makes no coverage
    /// rule; without a severity the link is required.
    /// <tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"></tyr-link>
    /// </tyr-item>
    #[test]
    fn off_keeps_the_exceptions() {
        let except = |severity: &str| {
            format!(
                "{{except: [{{items: 'verified_by == \"review\"', reason: Reviewed.}}]{severity}}}"
            )
        };
        let want = [Exception {
            items: "verified_by == \"review\"".into(),
            reason: "Reviewed.".into(),
        }];
        for (severity, required) in [
            ("", true),
            (", severity: warn", true),
            (", severity: off", false),
            (", severity: \"off\"", false),
        ] {
            let m = model(&except(severity)).unwrap();
            let l = &m.links[0];
            assert_eq!(l.require_incoming.is_some(), required, "{severity}");
            assert_eq!(l.incoming_except, want, "{severity}");
            assert_eq!(m.obligations().len(), usize::from(required), "{severity}");
        }
    }
}
