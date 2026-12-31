//! The addresses of the app: perspective, item, file and what a view has chosen, read and
//! written.

use super::*;
use tyr_core::api::wire::ServedProject;

/// The perspectives, in the order of the header and keys 1–8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Persp {
    #[default]
    Browse,
    Document,
    Search,
    Check,
    Review,
    Impact,
    Log,
    Model,
}

impl Persp {
    pub const ALL: [Persp; 8] = [
        Persp::Browse,
        Persp::Document,
        Persp::Search,
        Persp::Check,
        Persp::Review,
        Persp::Impact,
        Persp::Log,
        Persp::Model,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Persp::Browse => "Browse",
            Persp::Document => "Document",
            Persp::Search => "Search",
            Persp::Check => "Check",
            Persp::Review => "Review",
            Persp::Impact => "Impact",
            Persp::Log => "Log",
            Persp::Model => "Model",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Persp::Browse => "browse",
            Persp::Document => "doc",
            Persp::Search => "search",
            Persp::Check => "check",
            Persp::Review => "review",
            Persp::Impact => "impact",
            Persp::Log => "log",
            Persp::Model => "model",
        }
    }
    /// Whether the address says which of its views is shown.
    pub fn has_views(self) -> bool {
        matches!(self, Persp::Model | Persp::Check)
    }
    pub fn from_slug(s: &str) -> Option<Persp> {
        Persp::ALL.into_iter().find(|p| p.slug() == s)
    }
}

/// What a view chooses once it has loaded, for a place an agent pointed at.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// Review: this link, as written in `item`.
    Link {
        item: String,
        link_type: String,
        target: String,
    },
    /// Impact: this item's changes since `base`.
    Change { item: String, base: Option<String> },
    /// Check: only the problems in this item (by id) or file.
    Problems {
        item: Option<String>,
        file: Option<String>,
        label: String,
    },
}

/// The project a place of a request is shown in, and the place as that one names it: the
/// request's `project`, or another one of `served` when the place's item, its changes or
/// its problems are named as that one's (`PROJECT:KEY`).
pub fn in_its_project(place: &Place, project: &str, served: &[String]) -> (String, Place) {
    let mut there = place.clone();
    let item = match &mut there {
        Place::Item { item, .. } | Place::Change { item, .. } => Some(item),
        Place::Problems { item, .. } => item.as_mut(),
        _ => None,
    };
    let other = item.and_then(|item| {
        let (p, name) = (served.iter().filter(|p| *p != project))
            .find_map(|p| Some((p, item.strip_prefix(p.as_str())?.strip_prefix(':')?)))?;
        *item = name.to_string();
        Some(p.clone())
    });
    (other.unwrap_or_else(|| project.to_string()), there)
}

/// Where a place is shown, what the view then picks, and why it is shown elsewhere when
/// this project cannot show it (no version control, no reviewed links).
pub fn place_route(
    place: &Place,
    project: &str,
    index: &Index,
    vcs: bool,
    review: bool,
) -> (Route, Option<Pick>, Option<String>) {
    let mut r = Route {
        project: project.to_string(),
        persp: Persp::Browse,
        item: None,
        file: None,
        q: None,
        view: None,
        sort: None,
        base: None,
    };
    let name = |i: &str| index.find(i).map_or_else(|| i.to_string(), Row::name);
    let in_doc = |r: &mut Route, item: &str| {
        r.persp = Persp::Document;
        r.file = index.find(item).map(|row| row.file.clone());
    };
    match place {
        Place::Item { item, perspective } => {
            r.item = Some(name(item));
            match perspective.as_deref().and_then(Persp::from_slug) {
                Some(Persp::Document) => in_doc(&mut r, item),
                Some(p) => r.persp = p,
                None => {}
            }
            (r, None, None)
        }
        Place::Document { file, line } => {
            r.persp = Persp::Document;
            r.file = Some(file.clone());
            // The item at the line, else the last before it: the document opens there.
            r.item = line.and_then(|l| {
                index
                    .rows
                    .iter()
                    .filter(|x| x.file == *file && x.line <= l)
                    .max_by_key(|x| x.line)
                    .map(Row::name)
            });
            (r, None, None)
        }
        Place::Perspective { perspective } => {
            r.persp = Persp::from_slug(perspective).unwrap_or(Persp::Browse);
            (r, None, None)
        }
        Place::Link {
            item,
            link_type,
            target,
        } => {
            r.item = Some(name(item));
            if !review {
                let why = format!(
                    "{}: this project reviews no links (no link type has `review: true`)",
                    place.label()
                );
                return (r, None, Some(why));
            }
            r.persp = Persp::Review;
            let pick = Pick::Link {
                item: item.clone(),
                link_type: link_type.clone(),
                target: target.clone(),
            };
            (r, Some(pick), None)
        }
        Place::Change { item, base } => {
            r.item = Some(name(item));
            if !vcs {
                let why = format!(
                    "{}: Impact needs version control (`vcs: git` in tyr-model.yaml)",
                    place.label()
                );
                return (r, None, Some(why));
            }
            r.persp = Persp::Impact;
            r.base.clone_from(base);
            let id = index
                .find(item)
                .map_or_else(|| item.clone(), |x| x.id.clone());
            (
                r,
                Some(Pick::Change {
                    item: id,
                    base: base.clone(),
                }),
                None,
            )
        }
        Place::Problems { item, file } => {
            r.persp = Persp::Check;
            r.item = item.as_deref().map(name);
            let id = item.as_deref().map(|i| {
                index
                    .find(i)
                    .map_or_else(|| i.to_string(), |x| x.id.clone())
            });
            let label = match (&r.item, file) {
                (Some(n), _) => n.clone(),
                (None, Some(f)) => f.clone(),
                (None, None) => String::new(),
            };
            let pick = (id.is_some() || file.is_some()).then(|| Pick::Problems {
                item: id,
                file: file.clone(),
                label,
            });
            (r, pick, None)
        }
        Place::Unknown => (
            r,
            None,
            Some("a place this version of tyr cannot show".into()),
        ),
    }
}

/// Check's views other than the problems, as an address names them.
pub const COVERAGE: &str = "coverage";
pub const RESULTS: &str = "results";

/// Where the app is: `/p/{project}/{perspective}[/{file}]?item=KEY`, or
/// `/p/{project}/item/{KEY}` (Browse, focused), as `tyr webui ITEM` opens it; Search
/// adds what was searched, `&q=…`, and the sort, `&sort=-status`; Impact the version it
/// compares with, `?base=v0.9`; Model its Source, `?view=source`, and Check its coverage,
/// `?view=coverage`, or a run's results, `?view=results`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    pub project: String,
    pub persp: Persp,
    pub item: Option<String>,
    pub file: Option<String>,
    /// What Search searches for; in Check's results, the rows a number of the first page counts
    /// (`Counted`), until they are shown.
    pub q: Option<String>,
    /// Model's view other than the Summary: `source`; Check's other than the problems:
    /// [`COVERAGE`] or [`RESULTS`].
    pub view: Option<String>,
    /// What Search's matches are sorted by, `-NAME` descending (only in Search).
    pub sort: Option<String>,
    /// What Impact compares with, if not the last commit (only in Impact).
    pub base: Option<String>,
}

impl Route {
    /// The route after choosing `project` in the project selector. Keeps the perspective and
    /// its view where `target` supports them; clears everything bound to the old project.
    pub fn switched_to(&self, project: &str, target: Option<&ServedProject>) -> Route {
        let keep = target.is_some_and(|t| {
            t.unavailable.is_none() && crate::views::available(self.persp, Some(t))
        });
        let view = if keep {
            match (self.persp, self.view.as_deref()) {
                (Persp::Model, Some("source")) => Some("source".to_string()),
                (Persp::Check, Some(COVERAGE)) => Some(COVERAGE.to_string()),
                (Persp::Check, Some(RESULTS)) if target.is_some_and(|t| t.events) => {
                    Some(RESULTS.to_string())
                }
                _ => None,
            }
        } else {
            None
        };
        Route {
            project: project.to_string(),
            persp: if keep { self.persp } else { Persp::Browse },
            item: None,
            file: None,
            q: None,
            view,
            sort: None,
            base: None,
        }
    }

    /// Whether it holds what is searched, or the rows a number counts.
    fn has_query(&self) -> bool {
        self.persp == Persp::Search
            || (self.persp == Persp::Check && self.view.as_deref() == Some(RESULTS))
    }

    /// Only Model and Check keep a view and only Impact a base: the address drops them
    /// elsewhere, and so does the route.
    pub fn drop_others(&mut self) {
        if !self.persp.has_views() {
            self.view = None;
        }
        if self.persp != Persp::Impact {
            self.base = None;
        }
        if self.persp == Persp::Check && !self.has_query() {
            self.q = None;
        }
    }

    pub fn url(&self) -> String {
        let path = |p: &str| p.split('/').map(encode).collect::<Vec<_>>().join("/");
        let mut u = format!("/p/{}/{}", path(&self.project), self.persp.slug());
        if let Some(f) = &self.file {
            u.push('/');
            u.push_str(&path(f));
        }
        let mut sep = '?';
        if let Some(i) = &self.item {
            u.push(sep);
            u.push_str("item=");
            u.push_str(&encode(i));
            sep = '&';
        }
        if let Some(q) = self.q.as_ref().filter(|_| self.has_query()) {
            u.push(sep);
            u.push_str("q=");
            u.push_str(&encode(q));
            sep = '&';
        }
        if let Some(o) = self.sort.as_ref().filter(|_| self.persp == Persp::Search) {
            u.push(sep);
            u.push_str("sort=");
            u.push_str(&encode(o));
            sep = '&';
        }
        if let Some(b) = self.base.as_ref().filter(|_| self.persp == Persp::Impact) {
            u.push(sep);
            u.push_str("base=");
            u.push_str(&encode(b));
            sep = '&';
        }
        if let Some(v) = self.view.as_ref().filter(|_| self.persp.has_views()) {
            u.push(sep);
            u.push_str("view=");
            u.push_str(&encode(v));
        }
        u
    }

    /// Read the browser's address; `ids` are the served projects' ids (they hold `/`).
    pub fn parse(path: &str, search: &str, ids: &[String], home: &str) -> Route {
        let mut r = Route {
            project: home.to_string(),
            persp: Persp::Browse,
            item: None,
            file: None,
            q: None,
            view: None,
            sort: None,
            base: None,
        };
        let param = |name: &str| {
            search
                .trim_start_matches('?')
                .split('&')
                .find_map(|kv| kv.strip_prefix(name))
                .map(decode)
                .filter(|i| !i.is_empty())
        };
        r.item = param("item=");
        r.q = param("q=");
        r.sort = param("sort=");
        let Some(rest) = path.strip_prefix("/p/") else {
            return r;
        };
        let rest = decode(rest);
        let mut ids: Vec<&String> = ids.iter().collect();
        crate::sort::by_key(&mut ids, |i| std::cmp::Reverse(i.len()));
        let Some(id) = ids
            .into_iter()
            .find(|id| rest == **id || rest.starts_with(&format!("{id}/")))
        else {
            return r;
        };
        r.project = id.clone();
        let tail = rest[id.len()..].trim_start_matches('/');
        let (head, more) = tail.split_once('/').unwrap_or((tail, ""));
        if head == "item" && !more.is_empty() {
            r.item = Some(more.to_string());
        } else if let Some(p) = Persp::from_slug(head) {
            r.persp = p;
            if p.has_views() {
                r.view = param("view=");
            }
            if !r.has_query() {
                r.q = None;
            }
            if p != Persp::Search {
                r.sort = None;
            }
            if p == Persp::Impact {
                r.base = param("base=");
            }
            if !more.is_empty() {
                r.file = Some(more.to_string());
            }
        }
        r
    }
}

/// Percent-decode a part of an address (`+` stays: paths and keys do not use it).
pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode a query value.
pub fn encode(s: &str) -> String {
    let mut o = String::new();
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || b"-_.~".contains(&c) {
            o.push(c as char);
        } else {
            o.push_str(&format!("%{c:02X}"));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="2b7f4d90-6e15-4c3a-8d2f-91a0e5c7b346" type="unittest">
    /// Search's sort has its place in the address (`sort=-status`) beside the query and
    /// reads back the same; another perspective drops it.
    /// <tyr-link type="verifies" target="031db0d1-3758-488a-8f72-c084b1ab4078"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sort_in_the_address() {
        let ids = ["tyr/brake".to_string()];
        let search = Route {
            project: "tyr/brake".into(),
            persp: Persp::Search,
            item: Some("SW-1".into()),
            q: Some("asil == \"D\"".into()),
            sort: Some("-status".into()),
            ..Route::default()
        };
        let url = search.url();
        assert_eq!(
            url,
            "/p/tyr/brake/search?item=SW-1&q=asil%20%3D%3D%20%22D%22&sort=-status"
        );
        let (path, query) = url.split_at(url.find('?').unwrap());
        assert_eq!(Route::parse(path, query, &ids, "x"), search);
        let browse = Route {
            persp: Persp::Browse,
            ..search.clone()
        };
        assert_eq!(browse.url(), "/p/tyr/brake/browse?item=SW-1");
        assert_eq!(
            Route::parse("/p/tyr/brake/browse", "?sort=key", &ids, "x").sort,
            None
        );
    }

    /// <tyr-item id="bfb97e01-ac83-4a0c-b0de-df23683e791e" type="unittest">
    /// The version Impact compares with has its place in the address (`?base=v0.9`) and reads
    /// back the same, also a name with a `/`; without one the address has none, and another
    /// perspective drops it. A place that names a base opens Impact at an address with it.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_base_in_the_address() {
        let ids = ["tyr/brake".to_string()];
        let impact = Route {
            project: "tyr/brake".into(),
            persp: Persp::Impact,
            item: Some("SW-1".into()),
            base: Some("release/0.9".into()),
            ..Route::default()
        };
        let url = impact.url();
        assert_eq!(url, "/p/tyr/brake/impact?item=SW-1&base=release%2F0.9");
        let (path, query) = url.split_at(url.find('?').unwrap());
        assert_eq!(Route::parse(path, query, &ids, "x"), impact);
        let browse = Route {
            persp: Persp::Browse,
            ..impact.clone()
        };
        assert_eq!(browse.url(), "/p/tyr/brake/browse?item=SW-1");
        let parsed = |path: &str| Route::parse(path, "?base=v1", &ids, "x").base;
        assert_eq!(parsed("/p/tyr/brake/browse"), None);
        assert_eq!(parsed("/p/tyr/brake/impact").as_deref(), Some("v1"));

        let place = Place::Change {
            item: "SW-1".into(),
            base: Some("v1".into()),
        };
        let (route, _, _) = place_route(&place, "tyr/brake", &Index::default(), true, true);
        assert_eq!(route.url(), "/p/tyr/brake/impact?item=SW-1&base=v1");
    }

    /// <tyr-item id="7b46153e-1b14-424a-90e0-78bb4ecbc640" type="unittest">
    /// The rows a number counts are in the address of Check's results alone: another view, another
    /// perspective and another project drop them. The results take them once, as soon as they are
    /// judged, and say so where the run has another number of them.
    /// <tyr-link type="verifies" target="cf4f121b-5a57-48ab-ba0a-a46ad6781227"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_rows_a_number_counts_are_in_the_address_once() {
        let ids = ["demo".to_string()];
        let of = |persp, view: Option<&str>| {
            let mut r = Route {
                project: "demo".into(),
                persp,
                q: Some("2|fail||".into()),
                view: view.map(str::to_string),
                ..Route::default()
            };
            r.drop_others();
            r
        };
        let shown = of(Persp::Check, Some(RESULTS));
        assert_eq!(shown.url(), "/p/demo/check?q=2%7Cfail%7C%7C&view=results");
        let read = |url: &str| {
            let (path, search) = url.split_once('?').unwrap_or((url, ""));
            Route::parse(path, search, &ids, "x")
        };
        assert_eq!(read(&shown.url()), shown);
        assert_eq!(of(Persp::Check, Some(COVERAGE)).q, None);
        assert_eq!(of(Persp::Check, None).q, None);
        assert_eq!(read("/p/demo/check?q=2%7Cfail%7C%7C&view=coverage").q, None);
        assert_eq!(read("/p/demo/impact?q=x").q, None);
        assert_eq!(shown.switched_to("other", None).q, None);
        let code = include_str!("../views/results.rs");
        let once = &code[code.find("fn counted()").unwrap()..];
        assert!(once[..200].contains("r.q.take()?;\n    s.go_replace(r);"));
        assert!(code.contains("match (shown.none.is_some() || shown.at > 0)"));
        assert_eq!(code.matches("counted)").count(), 1);
        assert!(code.contains("let (k, said) = r.counted(&c);"));
    }

    /// <tyr-item id="d772d9eb-e5a8-42e5-aa5f-66542e14076e" type="unittest">
    /// Choosing another project keeps the perspective and its compatible view (Model's
    /// Source, Check's Coverage, and Check's Results only when the target model has events),
    /// and clears the old project's item, document file, search query and sort and Impact
    /// base.
    /// <tyr-link type="verifies" target="738e17a1-bcb8-42ce-a40b-a96577cbc1fa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_project_selector_keeps_a_compatible_view() {
        let served = |events: bool| ServedProject {
            id: "a/target".into(),
            name: "Target".into(),
            home: false,
            readonly: false,
            maintained_in: None,
            revision: 1,
            vcs: true,
            review: true,
            events,
            unavailable: None,
            broken: None,
            kept: None,
        };
        let bound = Route {
            project: "a/old".into(),
            persp: Persp::Check,
            item: Some("OLD-1".into()),
            file: Some("old.md".into()),
            q: Some("old".into()),
            view: Some(RESULTS.into()),
            sort: Some("key".into()),
            base: Some("v1".into()),
        };
        let target = served(true);
        let r = bound.switched_to("a/target", Some(&target));
        assert_eq!(r.project, "a/target");
        assert_eq!(r.persp, Persp::Check);
        assert_eq!(r.view.as_deref(), Some(RESULTS));
        assert_eq!(
            (&r.item, &r.file, &r.q, &r.sort, &r.base),
            (&None, &None, &None, &None, &None)
        );
        assert_eq!(r.url(), "/p/a/target/check?view=results");

        let search = Route {
            persp: Persp::Search,
            ..bound.clone()
        };
        let r = search.switched_to("a/target", Some(&target));
        assert_eq!(r.persp, Persp::Search);
        assert_eq!(
            (&r.item, &r.file, &r.q, &r.view, &r.sort, &r.base),
            (&None, &None, &None, &None, &None, &None)
        );
        assert_eq!(r.url(), "/p/a/target/search");

        let doc = Route {
            persp: Persp::Document,
            ..bound.clone()
        };
        let r = doc.switched_to("a/target", Some(&target));
        assert_eq!(r.persp, Persp::Document);
        assert_eq!((&r.item, &r.file, &r.view), (&None, &None, &None));
        assert_eq!(r.url(), "/p/a/target/doc");

        let impact = Route {
            persp: Persp::Impact,
            ..bound.clone()
        };
        let r = impact.switched_to("a/target", Some(&target));
        assert_eq!(r.persp, Persp::Impact);
        assert_eq!((&r.item, &r.base, &r.view), (&None, &None, &None));
        assert_eq!(r.url(), "/p/a/target/impact");

        let source = Route {
            persp: Persp::Model,
            view: Some("source".into()),
            ..bound.clone()
        };
        let r = source.switched_to("a/target", Some(&target));
        assert_eq!(r.persp, Persp::Model);
        assert_eq!(r.view.as_deref(), Some("source"));
        assert_eq!(
            (&r.item, &r.file, &r.q, &r.sort, &r.base),
            (&None, &None, &None, &None, &None)
        );
        assert_eq!(r.url(), "/p/a/target/model?view=source");
        let unknown = Route {
            view: Some("other".into()),
            ..source.clone()
        };
        let r = unknown.switched_to("a/target", Some(&target));
        assert_eq!((r.persp, r.view.as_deref()), (Persp::Model, None));
        assert_eq!(r.url(), "/p/a/target/model");

        let browse = Route {
            persp: Persp::Browse,
            ..bound.clone()
        };
        let r = browse.switched_to("a/target", Some(&target));
        assert_eq!(r.persp, Persp::Browse);
        assert_eq!(
            (&r.item, &r.file, &r.q, &r.view, &r.sort, &r.base),
            (&None, &None, &None, &None, &None, &None)
        );
        assert_eq!(r.url(), "/p/a/target/browse");

        let plain = served(false);
        let coverage = Route {
            view: Some(COVERAGE.into()),
            ..bound.clone()
        };
        let r = coverage.switched_to("a/target", Some(&plain));
        assert_eq!(r.persp, Persp::Check);
        assert_eq!(r.view.as_deref(), Some(COVERAGE));
        assert_eq!(r.url(), "/p/a/target/check?view=coverage");

        let r = bound.switched_to("a/target", Some(&plain));
        assert_eq!(r.persp, Persp::Check);
        assert_eq!(r.view, None);
        assert_eq!(r.url(), "/p/a/target/check");
        let stale = Route {
            view: Some("stale".into()),
            ..bound.clone()
        };
        assert_eq!(stale.switched_to("a/target", Some(&target)).view, None);
    }

    /// <tyr-item id="daa10bb5-3734-457e-92b7-5f6f51d3f25a" type="unittest">
    /// Choosing a project that lacks the perspective, is unavailable, or is gone from the
    /// list falls back to Browse with its fields and view cleared; a broken project with
    /// its flags still keeps an available perspective.
    /// <tyr-link type="verifies" target="738e17a1-bcb8-42ce-a40b-a96577cbc1fa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_project_selector_falls_back_when_the_view_does_not_fit() {
        use tyr_core::api::wire::Broken;
        let target = |vcs: bool, review: bool, events: bool, unavailable: Option<&str>, broken| {
            ServedProject {
                id: "a/target".into(),
                name: "Target".into(),
                home: false,
                readonly: false,
                maintained_in: None,
                revision: 1,
                vcs,
                review,
                events,
                unavailable: unavailable.map(str::to_string),
                broken,
                kept: None,
            }
        };
        let bound = Route {
            project: "a/old".into(),
            persp: Persp::Review,
            item: Some("OLD-1".into()),
            file: Some("old.md".into()),
            q: Some("old".into()),
            view: Some(RESULTS.into()),
            sort: Some("key".into()),
            base: Some("v1".into()),
        };
        let cleared = |r: &Route| {
            assert_eq!(r.project, "a/target");
            assert_eq!(r.persp, Persp::Browse);
            assert_eq!(
                (&r.item, &r.file, &r.q, &r.view, &r.sort, &r.base),
                (&None, &None, &None, &None, &None, &None)
            );
            assert_eq!(r.url(), "/p/a/target/browse");
        };
        let r = bound.switched_to("a/target", Some(&target(true, false, true, None, None)));
        cleared(&r);

        for persp in [Persp::Impact, Persp::Log] {
            let route = Route {
                persp,
                ..bound.clone()
            };
            let r = route.switched_to("a/target", Some(&target(false, true, true, None, None)));
            cleared(&r);
        }
        let check = Route {
            persp: Persp::Check,
            ..bound.clone()
        };
        let r = check.switched_to(
            "a/target",
            Some(&target(true, true, true, Some("missing"), None)),
        );
        cleared(&r);
        let r = check.switched_to("a/target", None);
        cleared(&r);

        let broken = Some(Broken {
            message: "can't be read".into(),
            since: 0,
            gone: None,
        });
        let r = check.switched_to("a/target", Some(&target(true, true, true, None, broken)));
        assert_eq!(r.persp, Persp::Check);
        assert_eq!(r.view.as_deref(), Some(RESULTS));
        assert_eq!(r.item, None);
        let review = bound.switched_to("a/target", Some(&target(true, true, false, None, None)));
        assert_eq!(
            (review.persp, review.view.as_deref()),
            (Persp::Review, None)
        );
    }

    /// <tyr-item id="a44e7ec2-a789-47f3-8500-bfab9fa1a230" type="unittest">
    /// Model's Source has an address of its own (`?view=source`) that reads back the
    /// same; the Summary's address has no view, and another perspective drops it.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn model_view_in_the_address() {
        let ids = ["tyr/brake".to_string()];
        let source = Route {
            project: "tyr/brake".into(),
            persp: Persp::Model,
            item: Some("SW-1".into()),
            view: Some("source".into()),
            ..Route::default()
        };
        let url = source.url();
        assert_eq!(url, "/p/tyr/brake/model?item=SW-1&view=source");
        let (path, query) = url.split_at(url.find('?').unwrap());
        assert_eq!(Route::parse(path, query, &ids, "x"), source);
        let summary = Route {
            view: None,
            ..source.clone()
        };
        assert_eq!(summary.url(), "/p/tyr/brake/model?item=SW-1");
        let browse = Route {
            persp: Persp::Browse,
            ..source.clone()
        };
        assert!(!browse.url().contains("view="), "{}", browse.url());
        assert_eq!(
            Route::parse("/p/tyr/brake/browse", "?view=source", &ids, "x").view,
            None
        );
        assert_eq!(
            Route::parse("/p/tyr/brake/model", "?view=source", &ids, "x")
                .view
                .as_deref(),
            Some("source")
        );
    }
}
