//! What the web UI's Review reads beside its list: the groups of links with the same small
//! change (ADR 0057) and what a long list is narrowed to, each in the core's words, which a
//! browser that holds only the JSON can't work out itself.

use std::collections::HashMap;

use serde::Serialize;

use super::narrow::{self, Choice};
use super::{ReviewArgs, ReviewGroup, ReviewLink, run};
use crate::Result;
use crate::api::Workspace;
use crate::api::scope::Scope;

/// A link of the list, by what tells it from every other, as [`ReviewLink`] writes that.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LinkIs {
    pub item: ItemIs,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: ItemIs,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemIs {
    pub id: String,
}

impl LinkIs {
    fn of(l: &ReviewLink) -> LinkIs {
        let is = |id: &String| ItemIs { id: id.clone() };
        LinkIs {
            item: is(&l.item.id),
            link_type: l.link_type.clone(),
            target: is(&l.target.id),
        }
    }
}

/// A group with all that is said of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GroupShown {
    /// What `review` marks it by, as `group`.
    pub group: String,
    pub words: String,
    /// See the methods of [`ReviewGroup`].
    pub counts: String,
    pub explained: String,
    pub asks: String,
    pub marks: String,
    pub reviewed: String,
    pub stays: String,
    /// Every item the change was made to, in the order of the project.
    pub targets: Vec<TargetShown>,
    /// Every link, those to one target together, in the order of `targets`.
    pub links: Vec<LinkIs>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TargetShown {
    pub id: String,
    pub name: String,
    /// The key it had, or the keys, when that changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
}

/// A link in no group, with what changed in its target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedLink {
    #[serde(flatten)]
    pub link: LinkIs,
    pub changed: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub groups: Vec<GroupShown>,
    pub alone: Vec<ChangedLink>,
}

/// The groups of the links to review, of those alone that `query` finds the items of: what
/// `tyr review --list` gives with it, and marks by a group's name.
pub fn groups(ws: &Workspace, query: Option<String>) -> Result<Shown> {
    let args = ReviewArgs {
        list: true,
        query,
        ..ReviewArgs::default()
    };
    let r = run(&mut ws.clone(), &args)?;
    let mut of: HashMap<&str, Vec<&ReviewLink>> = HashMap::new();
    let mut alone = Vec::new();
    for l in &r.links {
        match &l.group {
            Some(g) => of.entry(g).or_default().push(l),
            None if l.changed.is_empty() => {}
            None => alone.push(ChangedLink {
                link: LinkIs::of(l),
                changed: l.changed.clone(),
            }),
        }
    }
    let groups = (r.groups.iter())
        .map(|g| shown(g, of.remove(g.group.as_str()).unwrap_or_default()))
        .collect();
    Ok(Shown { groups, alone })
}

fn shown(g: &ReviewGroup, mut links: Vec<&ReviewLink>) -> GroupShown {
    let place: HashMap<(Option<&str>, &str), usize> = (g.targets.iter().enumerate())
        .map(|(n, t)| ((t.item.0.as_deref(), t.item.1.as_str()), n))
        .collect();
    links.sort_by_key(|l| {
        let t = &l.target;
        place.get(&(t.project.as_deref(), t.id.as_str())).copied()
    });
    GroupShown {
        group: g.group.clone(),
        words: g.words.clone(),
        counts: g.counts(),
        explained: g.explained(),
        asks: g.asks(),
        marks: g.marks(),
        reviewed: g.reviewed(),
        stays: g.stays(),
        targets: (g.targets.iter())
            .map(|t| TargetShown {
                id: t.item.1.clone(),
                name: t.name.clone(),
                was: (!t.was.is_empty()).then(|| t.was.join(" and ")),
            })
            .collect(),
        links: links.into_iter().map(LinkIs::of).collect(),
    }
}

/// What the list can be narrowed to, or, with a query, what it finds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Narrowed {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ChoiceShown>,
    /// The links of the list that the query leaves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<LinkIs>>,
    /// What is shown then, in words: `found by …`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
}

/// A [`Choice`] with its words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ChoiceShown {
    pub by: &'static str,
    pub name: String,
    pub links: usize,
    pub words: String,
    pub query: String,
}

/// The [`narrow::choices`] for the whole list; with `query` the links it leaves, or what is
/// wrong with it.
pub fn narrowed(ws: &Workspace, query: Option<String>) -> Result<Narrowed> {
    let Some(query) = query else {
        let shown = |c: Choice| ChoiceShown {
            by: c.by.word(),
            words: c.words(),
            name: c.name,
            links: c.links,
            query: c.query,
        };
        let all = narrow::choices(ws, &Scope::default());
        return Ok(Narrowed {
            choices: all.into_iter().map(shown).collect(),
            ..Narrowed::default()
        });
    };
    let words = narrow::found_by(&query);
    let args = ReviewArgs {
        list: true,
        query: Some(query),
        reviewed_version: false,
        ..ReviewArgs::default()
    };
    let r = run(&mut ws.clone(), &args)?;
    Ok(Narrowed {
        links: Some(r.links.iter().map(LinkIs::of).collect()),
        words,
        ..Narrowed::default()
    })
}

#[cfg(test)]
mod tests {
    use super::super::same::tests::{all, commit, id, item, model, open, test, write};
    use super::*;
    use crate::vcs::testing::{git, has_git};

    /// <tyr-item id="542c98a3-5702-4243-8b63-7fbf666dff7d" type="unittest">
    /// What the web UI reads of the groups is what `review --list` gives and marks, with the
    /// words both UIs say: each group with its items, the key one had, and its links in the
    /// order of the items; the links in no group with what changed. Narrowed by a query it is
    /// the groups of the links found, by other ids; a mistake in the query is refused.
    /// <tyr-link type="verifies" target="341fe634-bb24-4a69-a1a4-34a2e44e5d09"></tyr-link>
    /// <tyr-link type="verifies" target="52ec8eaa-4bcb-48d7-abab-1a6620db741e"></tyr-link>
    /// <tyr-link type="verifies" target="40b61202-92bd-4e24-a37c-7c5177bd5f03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_browser_reads_the_groups_that_are_marked() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        git(dir, &["init", "-q"]);
        write(dir, "tyr-model.yaml", &model(0));
        let keyed = |n: usize, key: &str, title: &str| item(n, &format!("key=\"{key}\""), title);
        write(
            dir,
            "r.md",
            &(keyed(1, "A-1", "One.") + &keyed(2, "A-2", "Two.") + &keyed(3, "A-3", "Three.")),
        );
        for d in ["a", "b"] {
            std::fs::create_dir(dir.join(d)).unwrap();
        }
        write(dir, "a/t.md", &(test(2, &id(2)) + &test(1, &id(1))));
        write(dir, "b/t.md", &(test(3, &id(3)) + &test(4, &id(1))));
        all(dir);
        commit(dir, "reviewed");
        write(
            dir,
            "r.md",
            &(keyed(1, "B-1", "One.") + &keyed(2, "B-2", "Two.") + &keyed(3, "A-3", "Other.")),
        );
        let ws = open(dir);
        let whole = groups(&ws, None).unwrap();
        let [g] = whole.groups.as_slice() else {
            panic!("{whole:?}")
        };
        let listed = run(
            &mut ws.clone(),
            &ReviewArgs {
                list: true,
                ..ReviewArgs::default()
            },
        )
        .unwrap();
        assert_eq!(g.group, listed.groups[0].group);
        assert_eq!(g.counts, "3 links to 2 items");
        assert_eq!(g.asks, "Mark 3 links to 2 items reviewed?");
        assert_eq!(g.marks, "mark 3 links reviewed");
        assert_eq!(g.stays, format!("3 links stay suspect: {}", g.words));
        let targets: Vec<_> = (g.targets.iter())
            .map(|t| (t.name.as_str(), t.was.as_deref()))
            .collect();
        assert_eq!(targets, [("B-1", Some("A-1")), ("B-2", Some("A-2"))]);
        let to: Vec<&str> = g.links.iter().map(|l| l.target.id.as_str()).collect();
        assert_eq!(to, [id(1), id(1), id(2)]);
        assert_eq!(whole.alone.len(), 1);
        assert_eq!(whole.alone[0].link.target.id, id(3));
        assert_eq!(whole.alone[0].changed, ["text"]);

        let query = "file.startsWith(\"a/\")";
        let some = narrowed(&ws, Some(query.into())).unwrap();
        assert_eq!(some.links.as_ref().unwrap().len(), 2);
        assert_eq!(some.words, format!("found by {query}"));
        let part = groups(&ws, Some(query.into())).unwrap();
        assert_eq!(part.groups[0].counts, "2 links to 2 items");
        assert_ne!(part.groups[0].group, g.group);
        let choices = narrowed(&ws, None).unwrap();
        assert!(choices.links.is_none());
        let folder = (choices.choices.iter()).find(|c| c.name == "a/").unwrap();
        assert_eq!((folder.by, folder.links), ("Folder", 2));
        assert_eq!(
            (folder.words.as_str(), folder.query.as_str()),
            ("in a/", query)
        );
        for refused in [
            narrowed(&ws, Some("type ==".into())).map(|_| ()),
            groups(&ws, Some("type ==".into())).map(|_| ()),
        ] {
            assert_eq!(refused.unwrap_err().kind, crate::ErrorKind::InvalidInput);
        }
    }
}
