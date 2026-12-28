//! What a model says of its events (`event_sources:`, `events:`; ADR 0044) in words: once for
//! `tyr model` and both UIs. The terminal reads them from a [`Model`], the web UI from the
//! model's JSON; both give the same.

use serde_json::Value;

use super::super::shared::Kind;
use super::super::{Model, Outcome, ScopeRule};

/// Above the `out_of_scope` rules of an event type.
pub const OUT_OF_SCOPE: &str = "out of scope in a run when a rule holds for every source; a rule matching tests also excuses the items only they verify";

/// What an event type says, its fields apart.
#[derive(Debug, Clone, PartialEq)]
pub struct EventWords {
    pub name: String,
    pub label: String,
    /// The item types its events annotate, `project:type` for another project's.
    pub targets: Vec<String>,
    /// The event sources they come from; empty: any.
    pub sources: Vec<String>,
    /// `None`: its events annotate, they judge nothing.
    pub outcome: Option<Outcome>,
    pub out_of_scope: Vec<ScopeRule>,
    /// `taken from PROJECT` (ADR 0048).
    pub taken: Option<String>,
    /// Each link a result follows, with the types it counts for there; no types where the
    /// model does not say which: a rule to any type, another project's links. A link that no
    /// rule lets a target write is not here: no result counts through it.
    pub counts_for: Vec<(String, Vec<String>)>,
}

/// What an event source says, its fields apart.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceWords {
    pub name: String,
    pub default_event: Option<String>,
    /// The field that holds the commit.
    pub commit: Option<String>,
    /// The fields that make runs different, and how many runs that is.
    pub expect_each: Vec<String>,
    pub runs: usize,
    pub taken: Option<String>,
}

/// A link rule: its name, and the types it goes from and to (empty: any).
type Rule<'a> = (&'a str, &'a [String], &'a [String]);

fn counts_for(
    targets: &[String],
    through: &[String],
    rules: &[Rule],
) -> Vec<(String, Vec<String>)> {
    (through.iter())
        .filter_map(|name| {
            let mut types: Vec<String> = Vec::new();
            let mut starts = !rules.iter().any(|r| r.0 == name);
            for (_, from, to) in rules.iter().filter(|r| r.0 == name) {
                if !targets.iter().any(|t| super::super::trace::names(from, t)) {
                    continue;
                }
                starts = true;
                if to.is_empty() {
                    return Some((name.clone(), Vec::new()));
                }
                for t in *to {
                    if !types.contains(t) {
                        types.push(t.clone());
                    }
                }
            }
            starts.then(|| (name.clone(), types))
        })
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    (v.as_array().into_iter().flatten())
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

fn string(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn taken_json(v: &Value) -> Option<String> {
    let from = strings(&v["taken_from"]);
    (!from.is_empty()).then(|| format!("taken from {}", from.join(", ")))
}

impl EventWords {
    /// The event types of `m`, in its order.
    pub fn of(m: &Model) -> Vec<EventWords> {
        let rules: Vec<Rule> = (m.links.iter())
            .map(|l| (l.name.as_str(), &l.from[..], &l.to[..]))
            .collect();
        (m.events.iter())
            .map(|e| EventWords {
                name: e.name.clone(),
                label: e.label.clone(),
                targets: e.targets.clone(),
                sources: e.sources.clone(),
                outcome: e.outcome.clone(),
                out_of_scope: e.out_of_scope.clone(),
                taken: m.taken_words(Kind::Event, &e.name),
                counts_for: (e.outcome.as_ref())
                    .map(|o| counts_for(&e.targets, &o.through, &rules))
                    .unwrap_or_default(),
            })
            .collect()
    }

    /// The same from the model's JSON (`tyr model --format json`).
    pub fn from_model_json(m: &Value) -> Vec<EventWords> {
        let links: Vec<(&str, Vec<String>, Vec<String>)> = (m["links"].as_array().into_iter())
            .flatten()
            .map(|l| {
                let name = l["name"].as_str().unwrap_or("?");
                (name, strings(&l["from"]), strings(&l["to"]))
            })
            .collect();
        let rules: Vec<Rule> = links.iter().map(|l| (l.0, &l.1[..], &l.2[..])).collect();
        (m["events"].as_array().into_iter().flatten())
            .map(|e| {
                let o = &e["outcome"];
                let outcome = o.is_object().then(|| Outcome {
                    field: string(&o["field"]).unwrap_or_default(),
                    pass: strings(&o["pass"]),
                    fail: strings(&o["fail"]),
                    through: strings(&o["through"]),
                });
                let targets = strings(&e["targets"]);
                EventWords {
                    counts_for: (outcome.as_ref())
                        .map(|o| counts_for(&targets, &o.through, &rules))
                        .unwrap_or_default(),
                    name: string(&e["name"]).unwrap_or_default(),
                    label: string(&e["label"]).unwrap_or_default(),
                    targets,
                    sources: strings(&e["sources"]),
                    outcome,
                    out_of_scope: (e["out_of_scope"].as_array().into_iter().flatten())
                        .map(|r| ScopeRule {
                            items: string(&r["items"]).unwrap_or_default(),
                            sources: string(&r["sources"]),
                            reason: string(&r["reason"]).unwrap_or_default(),
                        })
                        .collect(),
                    taken: taken_json(e),
                }
            })
            .collect()
    }

    /// `test-result (Test results): targets unittest, case  from test-run`.
    pub fn head(&self) -> String {
        let mut s = format!(
            "{} ({}): targets {}",
            self.name,
            self.label,
            self.targets.join(", ")
        );
        if !self.sources.is_empty() {
            s.push_str(&format!("  from {}", self.sources.join(", ")));
        }
        if let Some(t) = &self.taken {
            s.push_str(&format!("  {t}"));
        }
        s
    }

    /// `by status: pass passed; fail failed; through verifies`.
    pub fn outcome_words(&self) -> Option<String> {
        let o = self.outcome.as_ref()?;
        let mut s = format!(
            "by {}: pass {}; fail {}",
            o.field,
            o.pass.join(", "),
            if o.fail.is_empty() {
                "none".to_string()
            } else {
                o.fail.join(", ")
            }
        );
        if !o.through.is_empty() {
            s.push_str(&format!("; through {}", o.through.join(", ")));
        }
        Some(s)
    }

    /// The `out_of_scope` rules, a line each, by letter.
    pub fn scope_lines(&self) -> Vec<String> {
        (self.out_of_scope.iter().enumerate())
            .map(|(k, r)| {
                format!(
                    "({}) {}: {}",
                    crate::api::events::letter(k),
                    crate::api::events::rule_words(&r.items, r.sources.as_deref()),
                    r.reason
                )
            })
            .collect()
    }

    /// `judges`, or `annotates` without an outcome.
    pub fn verb(&self) -> &'static str {
        match self.outcome {
            Some(_) => "judges",
            None => "annotates",
        }
    }

    /// Where its results count besides the targets: `counts for sw-req, through verifies`;
    /// `None` where they count for the targets alone.
    pub fn counts(&self) -> Option<String> {
        let parts: Vec<String> = (self.counts_for.iter())
            .map(|(link, types)| match types.is_empty() {
                true => format!("counts through {link}"),
                false => format!("counts for {}, through {link}", types.join(", ")),
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join("; "))
    }

    /// `judges unittest, case; counts for sw-req, through verifies`: the rule, never a result.
    pub fn sentence(&self) -> String {
        let said = format!("{} {}", self.verb(), self.targets.join(", "));
        match self.counts() {
            Some(c) => format!("{said}; {c}"),
            None => said,
        }
    }
}

/// `judged by Test results; annotated by Coverage`: the event types of `events` whose events
/// are about items of type `item_type`; `None` for none.
pub fn judged_by(events: &[EventWords], item_type: &str) -> Option<String> {
    let by = |verb: &str, judges: bool| {
        let labels: Vec<&str> = (events.iter())
            .filter(|e| e.outcome.is_some() == judges && e.targets.iter().any(|t| t == item_type))
            .map(|e| e.label.as_str())
            .collect();
        (!labels.is_empty()).then(|| format!("{verb} by {}", labels.join(", ")))
    };
    let parts: Vec<String> = [by("judged", true), by("annotated", false)]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

impl SourceWords {
    /// The event sources of `m`, in its order.
    pub fn of(m: &Model) -> Vec<SourceWords> {
        (m.event_sources.iter())
            .map(|e| SourceWords {
                name: e.name.clone(),
                default_event: e.default_event.clone(),
                commit: e.commit.clone(),
                expect_each: e.expect_each.clone(),
                runs: e.expected_runs().len(),
                taken: m.taken_words(Kind::EventSource, &e.name),
            })
            .collect()
    }

    /// The same from the model's JSON.
    pub fn from_model_json(m: &Value) -> Vec<SourceWords> {
        (m["event_sources"].as_array().into_iter().flatten())
            .map(|e| {
                let expect_each = strings(&e["expect_each"]);
                // Each an enum or a bool: the model refuses others.
                let values = |name: &String| {
                    (e["fields"].as_array().into_iter().flatten())
                        .find(|f| f["name"] == name.as_str())
                        .and_then(|f| f["values"].as_array())
                        .map_or(2, Vec::len)
                };
                SourceWords {
                    name: string(&e["name"]).unwrap_or_default(),
                    default_event: string(&e["default_event"]),
                    commit: string(&e["commit"]),
                    runs: match expect_each.is_empty() {
                        true => 0,
                        false => expect_each.iter().map(values).product(),
                    },
                    expect_each,
                    taken: taken_json(e),
                }
            })
            .collect()
    }

    /// `test-run  default event test-result  commit in commit`.
    pub fn head(&self) -> String {
        let mut s = self.name.clone();
        if let Some(d) = &self.default_event {
            s.push_str(&format!("  default event {d}"));
        }
        if let Some(c) = &self.commit {
            s.push_str(&format!("  commit in {c}"));
        }
        if let Some(t) = &self.taken {
            s.push_str(&format!("  {t}"));
        }
        s
    }

    /// The runs a result is expected in (`expect_each`; ADR 0055); `None` for one, whichever.
    pub fn expected(&self) -> Option<String> {
        (!self.expect_each.is_empty()).then(|| {
            format!(
                "a result is expected in each {} ({} runs), but for what an out_of_scope rule excuses",
                self.expect_each.join(", "),
                self.runs
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model in the repository that loads: tyr's own, the examples', the cases'.
    fn models() -> Vec<(String, Model)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = vec![root.join("tyr-model.yaml")];
        for dir in ["examples", "validation/cases"] {
            for e in std::fs::read_dir(root.join(dir)).unwrap() {
                let at = e.unwrap().path();
                found.extend([at.join("tyr-model.yaml"), at.join("product/tyr-model.yaml")]);
            }
        }
        (found.into_iter().filter(|p| p.is_file()))
            .filter_map(|p| Some((p.display().to_string(), Model::load(&p).ok()?)))
            .collect()
    }

    /// <tyr-item id="59cd5f86-2d10-483d-bd36-60da7b9e5819" type="unittest">
    /// Of every model in the repository, the words about its event types and sources read from
    /// its JSON, as the web UI reads them, are those read from the model, and `tyr model` says
    /// each of them.
    /// <tyr-link type="verifies" target="357ce465-e96d-44fd-a180-384d08801101"></tyr-link>
    /// <tyr-link type="verifies" target="1e87b40a-60f2-4a1a-9483-8471748af07c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn json_gives_the_same_words() {
        let (mut events, mut runs) = (0, 0);
        for (at, m) in models() {
            let json = m.to_json();
            let (e, s) = (EventWords::of(&m), SourceWords::of(&m));
            assert_eq!(e, EventWords::from_model_json(&json), "{at}");
            assert_eq!(s, SourceWords::from_model_json(&json), "{at}");
            let text = m.describe();
            for e in &e {
                assert!(text.contains(&format!("  {}\n", e.head())), "{at}: {text}");
                let judged = e.outcome_words().map(|o| format!("    outcome {o}\n"));
                assert!(judged.is_none_or(|o| text.contains(&o)), "{at}: {text}");
                for l in e.scope_lines() {
                    assert!(text.contains(&format!("      {l}\n")), "{at}: {text}");
                }
            }
            for s in &s {
                assert!(text.contains(&format!("  {}\n", s.head())), "{at}: {text}");
                let each = s.expected().map(|x| format!("    {x}\n"));
                runs += each.iter().len();
                assert!(each.is_none_or(|x| text.contains(&x)), "{at}: {text}");
            }
            events += e.len();
        }
        assert!(events > 20 && runs > 0, "{events} {runs}");
    }

    /// <tyr-item id="32ae9503-32bc-4b46-a81d-916ea8fb0fcf" type="unittest">
    /// `tyr model` says of event types and sources, byte for byte, what it said before its
    /// words were shared with the UIs: labels, targets, sources, the outcome with and without a
    /// failing value and links, the rules for what is out of scope, and expected runs.
    /// <tyr-link type="verifies" target="357ce465-e96d-44fd-a180-384d08801101"></tyr-link>
    /// <tyr-link type="verifies" target="1e87b40a-60f2-4a1a-9483-8471748af07c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tyr_model_reads_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("tyr-model.yaml");
        let yaml = concat!(
            "field_types:\n  - {name: rig, type: enum, values: [a, b, c]}\n",
            "  - {name: verdict, type: enum, values: [ok, bad]}\n",
            "items:\n  - name: req\n  - name: test\n  - name: memo\n",
            "links:\n  - {name: verifies, from: test, to: req, direction: up}\n",
            "event_sources:\n  - name: run\n    default_event: result\n    expect_each: [rig, night]\n",
            "    fields:\n      - {name: sha, type: string, required: true, role: commit}\n",
            "      - {name: rig, type: rig, required: true}\n      - {name: night, type: bool, required: true}\n",
            "  - name: hand\n",
            "events:\n  - name: result\n    label: Test <results>\n    sources: [run, hand]\n    targets: [test]\n",
            "    fields:\n      - {name: status, type: verdict, required: true}\n",
            "    outcome: {field: status, pass: [ok], fail: [bad], through: [verifies]}\n",
            "    out_of_scope:\n      - {items: 'type == \"req\"', sources: 'rig == \"a\"', reason: Not here.}\n",
            "      - {items: 'type == \"test\"', reason: Never.}\n",
            "  - name: check\n    targets: [req, memo]\n",
            "    fields:\n      - {name: status, type: verdict}\n",
            "    outcome: {field: status, pass: [ok]}\n",
            "  - name: size\n    targets: [test]\n",
        );
        std::fs::write(&at, yaml).unwrap();
        let m = Model::load(&at).unwrap();
        let text = m.describe();
        let from = text.find("event sources:").unwrap();
        let said = &text[from..text.find("Version control:").unwrap()];
        let want = concat!(
            "event sources:\n",
            "  run  default event result  commit in sha\n",
            "    sha: string (required)\n",
            "    rig: enum [a, b, c] (required)\n",
            "    night: bool (required)\n",
            "    a result is expected in each rig, night (6 runs), but for what an out_of_scope rule excuses\n",
            "  hand\n",
            "events:\n",
            "  result (Test <results>): targets test  from run, hand\n",
            "    status: enum [ok, bad] (required)\n",
            "    outcome by status: pass ok; fail bad; through verifies\n",
            "    out of scope in a run when a rule holds for every source; a rule matching tests also excuses the items only they verify:\n",
            "      (a) items `type == \"req\"` in runs where `rig == \"a\"`: Not here.\n",
            "      (b) items `type == \"test\"` in every run: Never.\n",
            "  check (Check): targets req, memo\n",
            "    status: enum [ok, bad]\n",
            "    outcome by status: pass ok; fail none\n",
            "  size (Size): targets test\n",
        );
        assert_eq!(said, want);
        let words = EventWords::of(&m);
        let said: Vec<String> = words.iter().map(EventWords::sentence).collect();
        assert_eq!(
            said,
            [
                "judges test; counts for req, through verifies",
                "judges req, memo",
                "annotates test"
            ]
        );
        assert_eq!(
            judged_by(&words, "test").as_deref(),
            Some("judged by Test <results>; annotated by Size")
        );
        assert_eq!(judged_by(&words, "other"), None);
    }

    /// <tyr-item id="5fc640ce-76db-4fda-b445-02bc8d3af2b7" type="unittest">
    /// Where a result counts is said as far as the model says it: the types a link goes to from
    /// a judged type, also by a rule from any type, no types where a rule goes to any type or the
    /// link is another project's, and nothing of a rule that starts at other types, nor of a
    /// link that no judged type may write.
    /// <tyr-link type="verifies" target="357ce465-e96d-44fd-a180-384d08801101"></tyr-link>
    /// <tyr-link type="verifies" target="1e87b40a-60f2-4a1a-9483-8471748af07c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn counts_for_what_the_model_names() {
        let v = |t: &[&str]| t.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (test, note, req, sys) = (v(&["test"]), v(&["note"]), v(&["req"]), v(&["sys"]));
        let through = v(&["verifies"]);
        let count = |rules: &[Rule]| counts_for(&test, &through, rules)[0].1.clone();
        assert_eq!(
            count(&[("verifies", &test, &req), ("verifies", &note, &sys)]),
            req
        );
        assert_eq!(
            count(&[("verifies", &[], &req), ("verifies", &test, &sys)]),
            v(&["req", "sys"])
        );
        assert!(count(&[("verifies", &test, &req), ("verifies", &test, &[])]).is_empty());
        assert!(counts_for(&test, &through, &[("verifies", &note, &sys)]).is_empty());
        let mut e = EventWords {
            name: "r".into(),
            label: "R".into(),
            targets: v(&["a/b:test"]),
            sources: Vec::new(),
            outcome: Some(Outcome {
                field: "s".into(),
                pass: Vec::new(),
                fail: Vec::new(),
                through: v(&["a/b:verifies"]),
            }),
            out_of_scope: Vec::new(),
            taken: None,
            counts_for: counts_for(&v(&["a/b:test"]), &v(&["a/b:verifies"]), &[]),
        };
        assert_eq!(e.sentence(), "judges a/b:test; counts through a/b:verifies");
        e.outcome = None;
        e.counts_for.clear();
        assert_eq!(e.sentence(), "annotates a/b:test");
    }
}
