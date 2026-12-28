//! What a long list of links to review can be narrowed to, in both UIs: the links written in
//! items of one type, in one folder or in one document. Each choice is a query, as `tyr
//! review --list --query` takes it, so that the list and its groups are those it gives.

use std::collections::BTreeMap;

use crate::api::Workspace;
use crate::api::list::cel_string;
use crate::api::scope::Scope;

/// What a [`Choice`] narrows the list by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    Type,
    Folder,
    Document,
}

impl By {
    pub fn word(self) -> &'static str {
        match self {
            By::Type => "Type",
            By::Folder => "Folder",
            By::Document => "Document",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub by: By,
    /// The type, the folder with a `/` at its end, or the document.
    pub name: String,
    /// How many of the links that wait are written there.
    pub links: usize,
    /// Finds the items they are written in.
    pub query: String,
}

impl Choice {
    /// What is shown then, after a number of links: `in tests/pump/`.
    pub fn words(&self) -> String {
        match self.by {
            By::Type => format!("of type {}", self.name),
            By::Folder | By::Document => format!("in {}", self.name),
        }
    }
}

/// The heading over a narrowed list: `42 of 1287 links to review, in tests/pump/`.
pub fn heading(shown: usize, all: usize, words: &str) -> String {
    format!("{shown} of {all} links to review, {words}")
}

/// What stands in place of a narrowed list with nothing in it.
pub fn empty(all: usize, words: &str) -> String {
    format!("Nothing to review {words}. F shows all {all}.")
}

/// The same for a query somebody wrote.
pub fn found_by(query: &str) -> String {
    format!("found by {query}")
}

/// The choices for the links written in the items of `scope` that wait for review, those that
/// leave some of them out: by type, folder and document, each by name.
pub fn choices(ws: &Workspace, scope: &Scope) -> Vec<Choice> {
    let items = &ws.project().items;
    let here: Vec<usize> = (0..items.len())
        .filter(|&i| scope.contains(&items[i].file))
        .collect();
    let (pending, _) = super::pending(ws, &here, None, None, true);
    let mut by: BTreeMap<(By, String), usize> = BTreeMap::new();
    for p in &pending {
        let it = &items[p.item];
        let mut add = |k, name: &str| *by.entry((k, name.to_string())).or_default() += 1;
        add(By::Type, &it.item_type);
        add(By::Document, &it.file);
        for (at, _) in it.file.match_indices('/') {
            add(By::Folder, &it.file[..=at]);
        }
    }
    (by.into_iter())
        .filter(|(_, links)| *links < pending.len())
        .map(|((by, name), links)| {
            let value = cel_string(&name);
            let query = match by {
                By::Type => format!("type == {value}"),
                By::Folder => format!("file.startsWith({value})"),
                By::Document => format!("file == {value}"),
            };
            Choice {
                by,
                name,
                links,
                query,
            }
        })
        .collect()
}
