//! The project's images in the text a view reads (ADR 0020). What the server knows of an
//! image, its size or why it can't be shown, is asked for with the text that names it, before
//! that is drawn: its place is free from the start, and nothing below it moves when it loads.
//! An image of another website is never asked for, by the server nor by the browser: it stays
//! a label.

use std::collections::HashMap;

use serde_json::Value;
use tyr_core::api::wire::{ImageSays, ImagesArgs, ImagesOf};

use crate::md::{self, Image};
use crate::prelude::*;
use crate::state::{encode, store};

/// The file a text is written in, which the addresses in it are relative to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    pub project: String,
    pub file: String,
}

impl Source {
    pub fn new(project: &str, file: &str) -> Source {
        Source {
            project: project.into(),
            file: file.into(),
        }
    }

    /// The file of the item `id` of the project shown.
    pub fn of_item(id: &str) -> Option<Source> {
        let s = store();
        let file = (s.index).with_untracked(|i| i.find(id).map(|r| r.file.clone()))?;
        Some(Source::new(&s.project(), &file))
    }

    /// The document shown, for its prose.
    pub fn of_document() -> Option<Source> {
        let s = store();
        let file = s.route.with_untracked(|r| r.file.clone())?;
        Some(Source::new(&s.project(), &file))
    }

    /// The file of an item in `doc`'s answer, which may be another project's.
    pub fn of_listed(item: &Value) -> Option<Source> {
        let project = item["project"].as_str().map(str::to_string);
        let project = project.unwrap_or_else(|| store().project());
        Some(Source::new(&project, item["file"].as_str()?))
    }
}

/// What the server said of the images asked for, by file and address.
pub type Known = HashMap<Source, HashMap<String, ImageSays>>;

thread_local! {
    /// Reference-counted, so no owner disposes of it.
    static KNOWN: ArcRwSignal<Known> = ArcRwSignal::new(HashMap::new());
}

/// Whether the text may name an image: the others wait for nothing.
fn may_name(text: &str) -> bool {
    text.contains("![")
}

/// Whether an image's address may be one of the project: a web address and any other scheme
/// is not. A single letter before the `:` is a drive, which the server refuses.
fn may_be_ours(url: &str) -> bool {
    let scheme = url.split(['/', '?', '#']).next().unwrap_or("").find(':');
    !url.is_empty() && !url.starts_with("//") && scheme.is_none_or(|at| at == 1)
}

/// Texts by the file they are written in, and the images named in them.
#[derive(Default)]
pub struct Images(HashMap<Source, Vec<String>>);

impl Images {
    /// The images named in the strings of `v`: a text, or an item's text and fields.
    pub fn add(&mut self, from: Option<Source>, v: &Value) {
        let mut all = Vec::new();
        named(v, &mut all);
        if let Some(from) = from.filter(|_| !all.is_empty()) {
            let of = self.0.entry(from).or_default();
            for url in all {
                if !of.contains(&url) {
                    of.push(url);
                }
            }
        }
    }

    /// Those in a document as `doc` gives it.
    pub fn of_document(project: &str, v: &Value) -> Images {
        let mut asked = Images::default();
        let file = v["file"].as_str().unwrap_or("");
        for p in v["parts"].as_array().into_iter().flatten() {
            asked.add(Some(Source::new(project, file)), &p["text"]);
            if p["item"].is_object() {
                asked.add(Source::of_listed(&p["item"]), &p["item"]);
            }
        }
        asked
    }

    /// Those in an item as `show` gives it.
    pub fn of_show(project: &str, v: &Value) -> Images {
        let mut asked = Images::default();
        // Another project's, where that has them.
        let project = v["project"].as_str().unwrap_or(project);
        let from = v["file"].as_str().map(|f| Source::new(project, f));
        asked.add(from.clone(), &v["data"]);
        asked.add(from, &v["fields"]);
        asked
    }

    /// Ask for them again, also those known: a file may have come, gone or changed. Without an
    /// answer their labels stay.
    pub async fn answered(self) {
        let mut projects: HashMap<String, Vec<(Source, Vec<String>)>> = HashMap::new();
        for (from, addresses) in self.0 {
            let of = projects.entry(from.project.clone()).or_default();
            of.push((from, addresses));
        }
        for (project, of) in projects {
            let args = ImagesArgs {
                of: (of.iter())
                    .map(|(from, addresses)| ImagesOf {
                        file: from.file.clone(),
                        addresses: addresses.clone(),
                    })
                    .collect(),
            };
            let args = serde_json::to_value(args).unwrap_or_default();
            let says = crate::api::op_as::<Vec<ImageSays>>(&project, "images", args).await;
            if let Ok((says, _)) = says {
                learn(of, says);
            }
        }
    }
}

fn learn(of: Vec<(Source, Vec<String>)>, says: Vec<ImageSays>) {
    let mut says = says.into_iter();
    let mut new = Known::new();
    for (from, addresses) in of {
        new.insert(from, addresses.into_iter().zip(&mut says).collect());
    }
    KNOWN.with(|k| {
        // What shows an image is drawn again only when one of them is another now.
        let same = |k: &Known| {
            (new.iter()).all(|(from, of)| {
                let had = k.get(from);
                of.iter()
                    .all(|(url, s)| had.and_then(|h| h.get(url)) == Some(s))
            })
        };
        if !k.with_untracked(same) {
            k.update(|k| {
                for (from, of) in new {
                    k.entry(from).or_default().extend(of);
                }
            });
        }
    });
}

/// The addresses of the project's images in the strings of `v`.
fn named(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(t) if may_name(t) => out.extend(
            (md::image_addresses(t).into_iter())
                .filter(|url| may_be_ours(url))
                .map(|url| url.into_owned()),
        ),
        Value::Array(a) => a.iter().for_each(|v| named(v, out)),
        Value::Object(o) => o.values().for_each(|v| named(v, out)),
        _ => {}
    }
}

/// `draw` with `r`, which then also knows the images of a `text` written in `from`; none
/// without a file, where images stay labels. Tracked: an image that is another now is drawn
/// again.
pub fn with_images(
    text: &str,
    from: Option<&Source>,
    r: &dyn md::Resolve,
    draw: &dyn Fn(&dyn md::Resolve) -> String,
) -> String {
    match from.filter(|_| may_name(text)) {
        None => draw(r),
        Some(from) => KNOWN.with(|k| {
            k.with(|known| {
                let known = known.get(from);
                draw(&Pictured { r, from, known })
            })
        }),
    }
}

/// `r` with the images of a file.
struct Pictured<'a> {
    r: &'a dyn md::Resolve,
    from: &'a Source,
    known: Option<&'a HashMap<String, ImageSays>>,
}

impl md::Resolve for Pictured<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.r.item(target)
    }

    fn read(&self) -> bool {
        self.r.read()
    }

    fn doc(&self, url: &str) -> Option<(String, String, String)> {
        self.r.doc(url)
    }

    fn query_fails(&self, attrs: &str) -> Option<String> {
        self.r.query_fails(attrs)
    }

    fn table(&self, key: &str) -> Option<tyr_core::refs::Caption> {
        self.r.table(key)
    }

    fn reads(&self) -> Option<&str> {
        self.r.reads()
    }

    fn in_link(&self) -> bool {
        self.r.in_link()
    }

    fn notes(&self) -> Option<&md::Noted> {
        self.r.notes()
    }

    fn image(&self, url: &str) -> Option<Image> {
        // Never by the address as written: only what the server found in the project.
        Some(match self.known?.get(url)? {
            ImageSays::Not(why) => Image::Not(why.clone()),
            ImageSays::Shown(p) => Image::Shown {
                src: address(&self.from.project, &p.file, &p.version),
                width: p.width,
                height: p.height,
                opens: true,
            },
        })
    }
}

/// Where the server hands out the image `file` of `project`.
fn address(project: &str, file: &str, version: &str) -> String {
    let file: Vec<String> = file.split('/').map(encode).collect();
    format!(
        "/api/v1/projects/{}/images/{}?v={}",
        encode(project),
        file.join("/"),
        encode(version)
    )
}

/// An image that does not load after all (gone meanwhile, or broken inside) says so, in place
/// of the browser's broken picture.
pub fn start() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let failed = Closure::<dyn FnMut(web_sys::Event)>::new(|ev: web_sys::Event| {
        let img = (ev.target()).and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let Some(img) = img.filter(|i| i.tag_name().eq_ignore_ascii_case("img")) else {
            return;
        };
        if let Ok(Some(p)) = img.closest(".picture") {
            let of = |name: &str| img.get_attribute(name).unwrap_or_default();
            let url = of("data-address");
            let why = format!("image not shown: {url} could not be loaded");
            p.set_outer_html(&md::no_image(&why, &of("alt"), &url));
        }
    });
    if let Some(w) = web_sys::window() {
        // An `error` does not bubble: it is caught on its way down.
        let f = failed.as_ref().unchecked_ref();
        let _ = w.add_event_listener_with_callback_and_bool("error", f, true);
    }
    failed.forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use md::Resolve;
    use serde_json::json;
    use tyr_core::api::wire::Picture;

    /// <tyr-item id="fcc5f4a4-728b-4d7e-ad76-7987915b60c2" type="unittest">
    /// The images of a document are asked for by the file that names each: its own prose, an
    /// item's by the item's file and, of another project, by that project; none of another
    /// website or any other scheme.
    /// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn images_are_asked_for_by_the_file_that_names_them() {
        let doc = json!({"file": "docs/d.md", "parts": [
            {"line": 1, "text": "![a](a.png) ![a](a.png) ![w](https://x.org/w.png) ![p](//x.org/p.png)"},
            {"line": 5, "item": {"file": "reqs/r.md", "project": "p/one", "text": "![b](../b.svg)",
                "placed": {"after": [{"name": "why", "value": "![c](c.png)"}]}}},
            {"line": 9, "item": {"file": "reqs/r.md", "project": "p/two", "text": "![b](../b.svg)"}},
            {"line": 12, "text": "No image! [a](a.md) ![d](data:image/png;base64,AA) ![x](C:/x.png)"},
        ]});
        let asked = Images::of_document("p/one", &doc).0;
        let of = |project: &str, file: &str| {
            let mut all = asked[&Source::new(project, file)].clone();
            all.sort();
            all
        };
        assert_eq!(asked.len(), 3);
        assert_eq!(of("p/one", "docs/d.md"), ["C:/x.png", "a.png"]);
        assert_eq!(of("p/one", "reqs/r.md"), ["../b.svg", "c.png"]);
        assert_eq!(of("p/two", "reqs/r.md"), ["../b.svg"]);
        let item = json!({"file": "a.md", "data": "![a](a.png)", "fields": {"n": "![b](b.png)"}});
        let asked = Images::of_show("p", &item).0;
        assert_eq!(asked[&Source::new("p", "a.md")], ["a.png", "b.png"]);
        let item = json!({"file": "a.md", "project": "q", "data": "![a](a.png)"});
        let asked = Images::of_show("p", &item).0;
        assert_eq!(
            asked.keys().collect::<Vec<_>>(),
            [&Source::new("q", "a.md")]
        );
    }

    /// <tyr-item id="b6ed810b-5314-4c7c-8d3c-95c4cdba1c96" type="unittest">
    /// An image is loaded from the server's address of its file in its project, the same address
    /// in two folders being two images; one not answered for yet, or of a text whose file is not
    /// given, stays a label.
    /// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn images_of_the_right_folder() {
        let shown = |file: &str| {
            ImageSays::Shown(Picture {
                file: file.into(),
                width: 4.0,
                height: 2.0,
                version: "1-a".into(),
            })
        };
        let (a, b) = (Source::new("t/x", "a/t.md"), Source::new("t/y", "b/t.md"));
        let of = |s: &Source| vec![(s.clone(), vec!["i.png".to_string()])];
        learn(of(&a), vec![shown("a/i #1.png")]);
        learn(of(&b), vec![shown("b/i.png")]);
        let draw = |from: Option<&Source>, t: &str| {
            with_images(t, from, &(), &|r| md::render(t, r, false))
        };
        let text = "![I](i.png)";
        assert!(
            draw(Some(&a), text)
                .contains("src=\"/api/v1/projects/t%2Fx/images/a/i%20%231.png?v=1-a\"")
        );
        assert!(
            draw(Some(&b), text).contains("src=\"/api/v1/projects/t%2Fy/images/b/i.png?v=1-a\"")
        );
        assert!(!draw(None, text).contains("<img"));
        assert!(!draw(Some(&a), "![I](other.png)").contains("<img"));
        learn(
            of(&a),
            vec![ImageSays::Not("image not found: i.png".into())],
        );
        assert!(draw(Some(&a), text).contains("image not found: i.png (I)"));
        let known = Known::new();
        let r = Pictured {
            r: &(),
            from: &a,
            known: known.get(&a),
        };
        assert!(r.image("i.png").is_none());
    }

    /// <tyr-item id="69915d33-837f-4641-827f-c5b1e1401c59" type="unittest">
    /// Review, the item pane's fields, a diff and an agent's message show an image's label: they
    /// read texts without the file that would find it; Browse, Document, Search and the item
    /// pane's text give it.
    /// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn labels_stay_outside_the_reading_views() {
        // A call's arguments, to the bracket that closes it.
        let calls = |src: &str, name: &str| -> Vec<String> {
            let src = src.split("#[cfg(test)]").next().unwrap().to_string();
            let mut out = Vec::new();
            for (at, _) in src.match_indices(&format!("{name}(")) {
                let rest = &src[at + name.len()..];
                let mut depth = 0;
                let end = rest.find(|c| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    depth == 0
                });
                out.push(rest[..=end.unwrap()].to_string());
            }
            out
        };
        for (src, name) in [
            (include_str!("views/review/card.rs"), "markdown_read"),
            (include_str!("shell/requests.rs"), "markdown_read"),
            (include_str!("edit.rs"), "value_read"),
        ] {
            let all = calls(src, name);
            assert!(
                !all.is_empty() && all.iter().all(|c| c.ends_with("None)")),
                "{all:?}"
            );
        }
        for (src, name) in [
            (include_str!("itemize.rs"), "markdown_part"),
            (include_str!("views/document.rs"), "markdown_read"),
            (include_str!("search.rs"), "markdown_read"),
            (include_str!("shell/inspector.rs"), "markdown_read"),
        ] {
            let all = calls(src, name);
            assert!(
                !all.is_empty()
                    && all
                        .iter()
                        .all(|c| ["from.as_ref()", "from(&", "Some(&from)"]
                            .iter()
                            .any(|f| c.contains(f))),
                "{all:?}"
            );
        }
        let diff = include_str!("views/diff.rs");
        assert!(!diff.contains("markdown_read") && !diff.contains("pictures"));
    }
}
