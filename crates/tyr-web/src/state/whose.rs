//! Whose an item is: of the project shown, whose items alone are edited here, or of another; and
//! whose model says what it is (ADR 0070).

use std::collections::HashMap;
use std::sync::Arc;
use std::task::{Poll, Waker};

use crate::prelude::*;
use serde_json::{Value, json};
use tyr_core::api::wire::ServedProject;
use tyr_core::display::ModelDisplay;

use super::{Row, Store};
use crate::edit::DOC_TYPE;

/// An item type, or that of documents, with the project whose model defines it: a type of the
/// same name may be another thing in each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypeOf {
    /// `None`: the project shown.
    project: Option<String>,
    name: String,
}

impl TypeOf {
    /// Of the project shown: a row of the index, a form.
    pub fn own(name: &str) -> TypeOf {
        TypeOf {
            project: None,
            name: name.to_string(),
        }
    }

    /// Of the item `v` of an answer, which names the project of another one's.
    pub fn of_item(v: &Value) -> TypeOf {
        TypeOf {
            project: v["project"].as_str().map(str::to_string),
            name: v["type"].as_str().unwrap_or("").to_string(),
        }
    }

    /// Of the document that the item `v` of an answer is written in.
    pub fn document_of(v: &Value) -> TypeOf {
        TypeOf {
            name: DOC_TYPE.to_string(),
            ..TypeOf::of_item(v)
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }
}

/// What the views need of another project's model.
#[derive(Debug, PartialEq)]
struct Defs {
    model: Value,
    display: Arc<ModelDisplay>,
}

/// The models of other projects that something shown is of, each read once.
#[derive(Default)]
pub struct Kept {
    /// `None`: it can't be read.
    known: HashMap<String, Option<Arc<Defs>>>,
    /// The number of the read of each that is on its way: no other's answer is taken.
    reading: HashMap<String, u64>,
    last: u64,
    /// Those who wait for one.
    woken: Vec<Waker>,
}

impl Kept {
    /// The number of the read of `project` to start: none when it is known or on its way.
    fn ask(&mut self, project: &str) -> Option<u64> {
        let have = self.known.contains_key(project) || self.reading.contains_key(project);
        (!have).then(|| self.read(project))
    }

    fn read(&mut self, project: &str) -> u64 {
        self.last += 1;
        self.reading.insert(project.to_string(), self.last);
        self.last
    }

    /// The answer of read `n`, `None` when it failed: whether what is known is another now, and
    /// whether it stood in the place of what was.
    fn answer(&mut self, project: &str, n: u64, m: Option<Value>) -> (bool, bool) {
        if self.reading.get(project) != Some(&n) {
            return (false, false);
        }
        self.reading.remove(project);
        let m = m.map(|model| {
            let display = Arc::new(ModelDisplay::from_model_json(&model));
            Arc::new(Defs { model, display })
        });
        let same = self.known.get(project) == Some(&m);
        let was = self.known.insert(project.to_string(), m).is_some();
        (!same, !same && was)
    }

    /// The number of the read to start now that `project`'s model may be another. What is known
    /// stands until the answer; none when nothing asked for it. `changed`: else only one that
    /// could not be read is asked for.
    fn again(&mut self, project: &str, changed: bool) -> Option<u64> {
        let known = self.known.get(project).map(Option::is_some);
        let on_its_way = self.reading.contains_key(project);
        match (known, changed) {
            (Some(true) | None, false) => None,
            (None, true) if !on_its_way => None,
            _ => Some(self.read(project)),
        }
    }

    /// Forget those of projects that are served otherwise in `now` than in `was`: from another
    /// folder, which moves the revision past any told of, or no more. Whether any was forgotten,
    /// also one still being read, which has to be asked for again; and whether any was known.
    fn follow(&mut self, was: &[ServedProject], now: &[ServedProject]) -> (bool, bool) {
        fn at<'a>(all: &'a [ServedProject], p: &str) -> Option<(u64, &'a Option<String>)> {
            let p = all.iter().find(|x| x.id == p)?;
            Some((p.revision, &p.unavailable))
        }
        let same = |p: &str| at(was, p).is_some() && at(was, p) == at(now, p);
        let (known, reading) = (self.known.len(), self.reading.len());
        self.reading.retain(|p, _| same(p));
        self.known.retain(|p, m| m.is_some() && same(p));
        let gone = self.known.len() != known;
        (gone || self.reading.len() != reading, gone)
    }

    fn wake(&mut self) {
        self.woken.drain(..).for_each(Waker::wake);
    }
}

/// The names and values of a model that is not known: as they are written.
fn as_written() -> Arc<ModelDisplay> {
    let off = json!({"display": {"names": "off"}});
    Arc::new(ModelDisplay::from_model_json(&off))
}

impl Store {
    /// `project`, when it is another than the one shown.
    fn another<'a>(&self, project: Option<&'a str>) -> Option<&'a str> {
        project.filter(|p| self.route.with_untracked(|r| r.project != *p))
    }

    /// What `f` finds in the model of `project` (none: the one shown), `Null` while that is not
    /// known. Tracked; another project's is asked for here, once.
    pub fn with_model<T>(&self, project: Option<&str>, f: impl FnOnce(&Value) -> T) -> T {
        match self.another(project) {
            None => self.model.with(f),
            Some(p) => match self.defs_of(p) {
                Some(d) => f(&d.model),
                None => f(&Value::Null),
            },
        }
    }

    /// How the model of `project` (none: the one shown) shows names and values: as written while
    /// it is not known, never as the model of the project shown does. Tracked.
    pub fn display_of(&self, project: Option<&str>) -> Arc<ModelDisplay> {
        match self.another(project) {
            None => self.display.get(),
            Some(p) => self
                .defs_of(p)
                .map_or_else(as_written, |d| d.display.clone()),
        }
    }

    fn defs_of(&self, project: &str) -> Option<Arc<Defs>> {
        self.defs_told.track();
        self.ask_defs(project);
        (self.defs).with_value(|k| k.known.get(project).cloned().flatten())
    }

    /// Ask for the model of `project`; whether it is known already, or can't be read.
    fn ask_defs(&self, project: &str) -> bool {
        if let Some(n) = self.defs.try_update_value(|k| k.ask(project)).flatten() {
            self.read_defs(project, n);
        }
        (self.defs).with_value(|k| k.known.contains_key(project))
    }

    fn read_defs(&self, project: &str, n: u64) {
        let (s, p) = (*self, project.to_string());
        leptos::task::spawn_local(async move {
            let m = crate::api::read(&p, "model", json!({})).await.ok();
            let told = s.defs.try_update_value(|k| k.answer(&p, n, m));
            s.tell_defs(told.unwrap_or_default());
        });
    }

    /// What is known of the other projects' models is another now; `instead`: of one that a view
    /// was drawn by.
    fn tell_defs(&self, (another, instead): (bool, bool)) {
        if another {
            (self.defs_told).update(|t| *t = (t.0 + 1, t.1 + u64::from(instead)));
        }
        self.defs.update_value(Kept::wake);
    }

    /// Wait until the model of each project that `items` are of is known, or can't be read, so
    /// that nothing is drawn as written first and then again.
    pub async fn defs_for(&self, items: impl Iterator<Item = &Value>) {
        let mut all: Vec<String> = Vec::new();
        for p in items.filter_map(|i| self.another(i["project"].as_str())) {
            if !all.iter().any(|x| x == p) {
                all.push(p.to_string());
            }
        }
        let s = *self;
        std::future::poll_fn(move |cx| {
            // Each asked for at once, not one after the other.
            if all.iter().filter(|p| !s.ask_defs(p)).count() == 0 {
                return Poll::Ready(());
            }
            s.defs.update_value(|k| k.woken.push(cx.waker().clone()));
            Poll::Pending
        })
        .await
    }

    /// The model of `project` may be another (`changed`), or can perhaps be read again.
    pub(super) fn defs_again(&self, project: &str, changed: bool) {
        if let Some(n) = (self.defs)
            .try_update_value(|k| k.again(project, changed))
            .flatten()
        {
            self.read_defs(project, n);
        }
    }

    /// Any of them may have changed unseen.
    pub(super) fn defs_anew(&self) {
        let all: Vec<String> = self.defs.with_value(|k| k.known.keys().cloned().collect());
        for p in all {
            self.defs_again(&p, true);
        }
    }

    /// The projects served are `now`: a model is kept no longer than the project it came from.
    pub(super) fn defs_follow(&self, now: &[ServedProject]) {
        let gone = self.hello.with_untracked(|h| {
            let was = h.as_ref().map_or(&[][..], |h| &h.projects);
            self.defs.try_update_value(|k| k.follow(was, now))
        });
        self.tell_defs(gone.unwrap_or_default());
    }

    /// Another project is shown: until its model is read there is none, not the one before.
    pub fn model_left(&self) {
        self.model_for.set_value(String::new());
        self.model_asked.update_value(|n| *n += 1);
        self.autolinks.set_value(None);
        if self.model.with_untracked(|m| !m.is_null()) {
            self.model.set(Value::Null);
        }
    }
}

/// The id of an item of the project shown: what an editor may be opened on. Another project's
/// item gives none, whatever the project shown holds: that may have an item of the same id (a
/// copy), which would be opened and saved in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnId(String);

impl OwnId {
    /// Of the item `v` of an answer, which names the project of another one's.
    pub fn of_item(v: &Value) -> Option<OwnId> {
        let id = v["id"].as_str().filter(|_| v["project"].is_null())?;
        Some(OwnId(id.to_string()))
    }

    /// Of a row of the index, which holds the items of the project shown alone.
    pub fn of_row(row: &Row) -> OwnId {
        OwnId(row.id.clone())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The id of `own`, empty for none.
    pub fn or_empty(own: Option<&OwnId>) -> &str {
        own.map_or("", OwnId::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contradicting;
    use tyr_core::api::{Access, Workspace, ops};

    /// What the operation `op` answers in `dir`.
    fn run(dir: &std::path::Path, op: &str, args: Value) -> Value {
        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let op = ops::find(op).unwrap();
        op.run(&mut ws, args).unwrap().to_json()
    }

    /// Read and answered: project `p` with the model `m`.
    fn know(k: &mut Kept, p: &str, m: Option<Value>) {
        let n = k.ask(p).unwrap();
        assert_eq!(k.answer(p, n, m), (true, false));
    }

    fn served(id: &str, revision: u64) -> ServedProject {
        serde_json::from_value(json!({
            "id": id, "name": id, "home": false, "readonly": false, "revision": revision,
            "vcs": false, "review": false, "events": false,
        }))
        .unwrap()
    }

    /// <tyr-item id="1587a180-29c7-4d20-921e-c0a0ef807343" type="unittest">
    /// Of two projects whose models contradict each other, the names, the values and the kinds of
    /// the fields of an item are those of the project it belongs to, seen from either; while
    /// that model is not known they are as written, also a field that the project shown has too.
    /// <tyr-link type="verifies" target="d51555a6-6a1f-4b35-a20d-04cd2c6d5622"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_reads_by_its_own_projects_model() {
        let top = std::env::temp_dir().join(format!("tyr-web-defs-{}", std::process::id()));
        contradicting::contradicting(&top);
        let own = [
            ("vehicle", "t/vehicle", contradicting::BAY),
            ("platform", "t/platform", contradicting::PRD),
        ];
        // The kind of each long field, as the pane and a comparison ask it.
        let long = |m: &Value, ty: &TypeOf| -> Vec<(String, String)> {
            (crate::edit::type_fields_in(m, ty.name()).into_iter())
                .filter(|f| f.long())
                .map(|f| (f.name, f.ty))
                .collect()
        };
        let pair = |n: &str, k: &str| (n.to_string(), k.to_string());
        for (here, there) in [(own[0], own[1]), (own[1], own[0])] {
            let dir = top.join(here.0);
            let item = run(
                &dir,
                "show",
                json!({"item": format!("{}:{}", there.1, there.2)}),
            );
            let mine = run(&dir, "show", json!({"item": here.2}));
            let (ty, my) = (TypeOf::of_item(&item), TypeOf::of_item(&mine));
            assert_eq!((ty.name(), ty.project()), ("prd_req", Some(there.1)));
            assert_eq!(my, TypeOf::own("prd_req"));
            assert_eq!(TypeOf::document_of(&item).project(), Some(there.1));

            let mut kept = Kept::default();
            know(
                &mut kept,
                there.1,
                Some(run(&top.join(there.0), "model", json!({}))),
            );
            let theirs = kept.known[there.1].clone().unwrap();
            let ours = run(&dir, "model", json!({}));
            let ours_shown = ModelDisplay::from_model_json(&ours);
            let reads = |d: &ModelDisplay, v: &Value| -> (String, String, String) {
                let value = |f: &str| d.value("prd_req", f, &v["fields"][f]).unwrap();
                let name = d.name("prd_req", "grade").into_owned();
                (name, value("grade"), value("status"))
            };
            let words = |a: &str, b: &str, c: &str| (a.into(), b.into(), c.into());
            let vehicle = (
                words("Paint grade", "Bee", "Waiting for customer"),
                vec![pair("notes", "markdown")],
            );
            let platform = (
                words("Safety grade", "ASIL B", "Under review"),
                vec![pair("notes", "text"), pair("test_field", "markdown")],
            );
            let (us, them) = match here.0 {
                "vehicle" => (vehicle, platform),
                _ => (platform, vehicle),
            };
            assert_eq!(reads(&theirs.display, &item), them.0);
            assert_eq!(long(&theirs.model, &ty), them.1);
            assert_eq!(reads(&ours_shown, &mine), us.0);
            assert_eq!(long(&ours, &my), us.1);

            let raw = as_written();
            for (f, v) in item["fields"].as_object().unwrap() {
                assert_eq!(raw.name("prd_req", f), f.as_str());
                assert_eq!(raw.value("prd_req", f, v), None);
            }
            assert!(long(&Value::Null, &ty).is_empty());
        }
        std::fs::remove_dir_all(&top).ok();
    }

    /// <tyr-item id="d164e5ad-a0e0-4e3f-aaaa-09556334c34d" type="unittest">
    /// Another project's model is read once for a thousand of its items, also when the read
    /// fails, and by one read at a time; read again when it changed, the answer of the read
    /// before is not taken. It is kept no longer than the project it came from: not when that is
    /// served from another folder, is not served any more or can't be read.
    /// <tyr-link type="verifies" target="d51555a6-6a1f-4b35-a20d-04cd2c6d5622"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_model_is_kept_as_long_as_it_stands() {
        let m = |n: &str| Some(json!({"items": [{"name": n}]}));
        let name = |k: &Kept| k.known["p"].as_ref().unwrap().model["items"][0]["name"].clone();
        let mut k = Kept::default();
        let asked: Vec<u64> = (0..1000).filter_map(|_| k.ask("p")).collect();
        assert_eq!(asked.len(), 1);
        assert_eq!(k.answer("p", asked[0], m("a")), (true, false));
        assert_eq!((0..1000).filter_map(|_| k.ask("p")).count(), 0);

        // Changed twice: only the later read counts, and what was known stands until then.
        assert_eq!(k.again("p", false), None);
        let first = k.again("p", true).unwrap();
        let second = k.again("p", true).unwrap();
        assert_eq!(k.answer("p", first, m("late")), (false, false));
        assert_eq!(name(&k), "a");
        assert_eq!(k.answer("p", second, m("b")), (true, true));
        assert_eq!(name(&k), "b");
        // The same model again draws nothing again.
        let n = k.again("p", true).unwrap();
        assert_eq!(k.answer("p", n, m("b")), (false, false));
        // One that nothing shown is of is not read for its change, one being read is.
        assert_eq!(k.again("q", true), None);
        let n = k.ask("q").unwrap();
        assert_ne!(k.again("q", true).unwrap(), n);
        assert_eq!(k.answer("q", n, m("old")), (false, false));

        // One that can't be read is not asked for by each item, but at the next change.
        let n = k.again("p", true).unwrap();
        assert_eq!(k.answer("p", n, None), (true, true));
        assert_eq!((k.ask("p"), k.known["p"].is_none()), (None, true));
        let n = k.again("p", false).unwrap();
        assert_eq!(k.answer("p", n, m("c")), (true, true));

        // The projects served.
        let was = [served("p", 4), served("q", 1)];
        assert_eq!(k.follow(&was, &was), (false, false));
        assert_eq!(k.ask("p"), None);
        let n = k.again("p", true).unwrap();
        let moved = [served("p", 5), served("q", 1)];
        assert_eq!(k.follow(&was, &moved), (true, true));
        assert!(!k.known.contains_key("p"));
        // Asked of the folder before.
        assert_eq!(k.answer("p", n, m("before")), (false, false));
        // Only being read: told of too, or what waits for the answer never asks again.
        let n = k.ask("p").unwrap();
        assert_eq!(k.follow(&was, &moved), (true, false));
        assert_eq!(k.answer("p", n, m("before")), (false, false));
        know(&mut k, "p", m("d"));
        let mut broken = served("p", 4);
        broken.unavailable = Some("gone".into());
        assert_eq!(k.follow(&was, &[broken]), (true, true));
        know(&mut k, "p", m("d"));
        assert_eq!(k.follow(&was, &was[1..]), (true, true));
        assert!(k.known.is_empty());

        // An own item in a document is drawn again once the model shown is read.
        let document = include_str!("../views/document.rs");
        assert!(document.contains("s.model.with(|m| !m.is_null())"));
        let body = document.find("let may = May {").unwrap();
        assert!(document[..body].contains("modelled.track();"));

        // The store hears of each.
        let state = include_str!("../state.rs");
        let part = |from: &str, to: &str| {
            let s = &state[state.find(from).unwrap()..];
            &s[..s.find(to).unwrap()]
        };
        let hello = part("            Event::Hello(h) =>", "Event::Changed {");
        let follow = hello.find("self.defs_follow(&h.projects);").unwrap();
        assert!(follow < hello.find("self.hello.set(Some(h))").unwrap());
        let changed = part("            Event::Changed {", "Event::Projects {");
        assert!(changed.contains("self.defs_again(&project, model);"));
        let projects = part("            Event::Projects { projects } =>", "Event::Vcs");
        let follow = projects.find("self.defs_follow(&projects);").unwrap();
        assert!(follow < projects.find("self.hello.update").unwrap());
        assert!(part("pub fn read_anew(", "\n    }").contains("self.defs_anew();"));
        // Another project chosen: the model of the one before goes before anything is read.
        let app = include_str!("../shell.rs");
        let left = app.find("s.model_left();").unwrap();
        assert!(left < left + app[left..].find("s.reload();").unwrap());
    }

    /// The files that read the model of the project shown, and what for: that is what they are
    /// about. All else asks by the project of what it shows.
    const OF_THE_PROJECT_SHOWN: [(&str, &str); 15] = [
        ("build.rs", "its externals, and the text it writes"),
        ("builder.rs", "the query it builds"),
        ("change.rs", "what its items have in common"),
        ("change_key.rs", "a new key of one of its items"),
        (
            "edit.rs",
            "the links and the key that its items may be given",
        ),
        ("itemize.rs", "the items it may be given"),
        ("itemize/form.rs", "the same"),
        ("itemize/like.rs", "the same"),
        ("itemize/new_item.rs", "the same"),
        ("moving.rs", "where its items may go"),
        ("search.rs", "its items' columns"),
        ("splitting.rs", "one of its items"),
        ("state.rs", "its items, checks and what it turns on"),
        ("views/document.rs", "its documents' fields"),
        ("words.rs", "the headings of columns"),
    ];

    /// <tyr-item id="59c6324e-3059-4552-a641-715c397d7126" type="unittest">
    /// Only the parts of the app that are about the project shown read its model by themselves; a
    /// view of an item asks for the names, values, fields and link types with the project of the
    /// item.
    /// <tyr-link type="verifies" target="d51555a6-6a1f-4b35-a20d-04cd2c6d5622"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_type_is_looked_up_without_its_project() {
        /// Whether `code` names the store's `model` or `display`.
        fn reads(code: &str) -> bool {
            let bare = code.replace(['(', ')'], "");
            let bare: Vec<&str> = bare.split_whitespace().collect();
            let bare = bare.join(" ").replace(" .", ".");
            let part = |c: char| c.is_alphanumeric() || c == '_';
            ["s", "self", "store"].iter().any(|of| {
                ["model", "display"].iter().any(|what| {
                    let name = format!("{of}.{what}");
                    bare.match_indices(&name).any(|(at, _)| {
                        !bare[..at].ends_with(part) && !bare[at + name.len()..].starts_with(part)
                    })
                })
            })
        }
        assert!(reads("(store().model)\n    .with(f)") && reads("let m = s.model;"));
        assert!(!reads("s.model_sent()") && !reads("rows.model.get()"));

        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                match p.is_dir() {
                    true => walk(&p, out),
                    false => out.push(p),
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&src, &mut files);
        let mut found: Vec<String> = (files.iter())
            .filter(|p| p.extension().is_some_and(|x| x == "rs"))
            .map(|p| {
                let name = p.strip_prefix(&src).unwrap().components();
                let name: Vec<_> = name.map(|c| c.as_os_str().to_string_lossy()).collect();
                (p, name.join("/"))
            })
            .filter(|(_, name)| name != "state/whose.rs")
            .filter(|(p, _)| {
                let code = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
                reads(code.split("#[cfg(test)]\nmod tests").next().unwrap())
            })
            .map(|(_, name)| name)
            .collect();
        found.sort();
        let known: Vec<&str> = OF_THE_PROJECT_SHOWN.iter().map(|(f, _)| *f).collect();
        assert_eq!(
            found, known,
            "what is shown of an item asks with a `TypeOf`, which names its project (ADR 0070)"
        );
    }

    /// <tyr-item id="3b1d35d1-6383-4242-84fc-b208454bcbcd" type="unittest">
    /// Of two projects that hold an item of the same id, with a type and a Markdown field of the
    /// same names, only the item of the project shown gives an id to edit, by whichever name it
    /// is read, also when the model lets the other project be written. The editors of a text and
    /// of a Markdown field take nothing but such an id, and the item pane and the perspectives
    /// give it to each Markdown field's Edit.
    /// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_own_items_are_edited() {
        let top = std::env::temp_dir().join(format!("tyr-web-whose-{}", std::process::id()));
        let id = "1aaaaaaa-0000-4000-8000-000000000000";
        for (dir, more) in [
            ("product", ""),
            (
                "vehicle",
                "externals:\n  - {id: demo/product, path: ../product, readonly: false}\n",
            ),
        ] {
            let to = top.join(dir);
            std::fs::create_dir_all(&to).unwrap();
            let model = format!(
                concat!(
                    "id: demo/{}\n{}items:\n  - name: req\n    fields:\n",
                    "      - {{name: key, type: string, unique: true}}\n",
                    "      - {{name: why, type: markdown}}\n",
                ),
                dir, more
            );
            std::fs::write(to.join("tyr-model.yaml"), model).unwrap();
            let item = format!(
                concat!(
                    "<tyr-item id=\"{}\" type=\"req\" key=\"R-1\">\n\n# Lamp of the {}\n\n",
                    "<tyr-field name=\"why\">\n\n**Seen** from afar.\n\n</tyr-field>\n",
                    "</tyr-item>\n",
                ),
                id, dir
            );
            std::fs::write(to.join("a.md"), item).unwrap();
        }
        let mut ws = Workspace::open(&top.join("vehicle"), Access::ReadOnly).unwrap();
        let mut show = |name: &str| {
            (ops::find("show").unwrap())
                .run(&mut ws, json!({"item": name}))
                .unwrap()
                .to_json()
        };
        for name in ["R-1", id] {
            let (own, other) = (show(name), show(&format!("demo/product:{name}")));
            assert_eq!(own["title"], "Lamp of the vehicle");
            assert_eq!(other["title"], "Lamp of the product");
            for of in ["id", "type", "key"] {
                assert_eq!(own[of], other[of], "{of}");
            }
            assert!(own["fields"]["why"].is_string() && other["fields"]["why"].is_string());
            assert_eq!(OwnId::of_item(&own), Some(OwnId(id.into())));
            assert_eq!(OwnId::of_item(&other), None);
        }
        std::fs::remove_dir_all(&top).ok();

        // The compiler holds the callers to it.
        let edit = include_str!("../edit.rs");
        for f in [
            "pub fn open_field_editor(own: &OwnId, ",
            "pub fn open_text_editor(own: &OwnId)",
            "pub fn edit_field_button(own: Option<&OwnId>, ",
            "OwnId::of_item(v).filter(|_| ty.name() != DOC_TYPE)",
            // Nor does the form of an own item of the same id open on another's.
            "move || ours && of.with_value(|(_, of)| form_open(of))",
        ] {
            assert!(edit.contains(f), "{f}");
        }
        assert!(edit.contains(".then(|| edit_field_button(own, name))"));
        let blocks = include_str!("../views.rs");
        assert!(blocks.contains(".then(|| crate::edit::edit_field_button(own, n))"));
        // The pane leaves another's item: a form open on the own one of that id stays.
        let pane = include_str!("../shell/inspector.rs");
        assert!(
            pane.contains("if before.1.is_none() {\n                crate::edit::leave_forms(")
        );
    }
}
