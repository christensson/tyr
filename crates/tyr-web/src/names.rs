//! Holds the names this app reads from the server's results to what the core gives.
//!
//! The app reads most results as JSON (`l["reviewed_version"]["id"]`): typed results cost
//! wasm. No compiler sees a name renamed there, so these tests do. They take the names from
//! the app's source, and the types that have them from the core's JSON Schemas (for the
//! model, which has none, from the models of this repository). `names.txt` keeps the pairs,
//! one `Type.field` a line: one that the core no longer has was renamed or removed under the
//! app. Nobody writes that file: `TYR_BLESS=1` does, and keeps what is gone, which goes only
//! with `TYR_BLESS=gone`, once its reads are corrected.
//!
//! Which type a read is of isn't known: a name read somewhere is held in every type that has
//! it. Not seen: a value's words (`"suspect"`), what a field means, names in the open parts
//! of a result (an item's own `fields`), a new read of a name that only another type has, and
//! one of a name in no result that the app itself writes somewhere.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use serde_json::{Value, json};
use tyr_core::api::ItemSummary;
use tyr_core::api::review::card::{Beside, Code, FieldNow, Judged, Other};
use tyr_core::api::review::shown::{
    ChangedLink, ChoiceShown, GroupShown, LinkIs, Narrowed, Shown, TargetShown,
};
use tyr_core::api::review::when::{Reviewed, ReviewedLink};
use tyr_core::api::wire::{ChapterSays, ErrorBody, OpAnswer};
use tyr_core::model::Model;

/// The type of what a schema leaves open: any name may be in it.
const OPEN: &str = "*";

const BLESS: &str = "TYR_BLESS=1 cargo test --manifest-path crates/tyr-web/Cargo.toml names::";

const ACCEPT: &str = "TYR_BLESS=gone cargo test --manifest-path crates/tyr-web/Cargo.toml names::";

/// Objects of the model whose keys are names of the project's own.
const MAPS: [&str; 2] = ["model.items", "model.labels"];

/// A model with what the core's JSON of one can hold and few models of this repository do.
const MODEL: &str = r#"
id: rest
externals:
  - {id: tyr/tyr-product, path: ../.., uses: {items: [unittest], links: [verifies]}}
display: {names: title, values: title, words: [EU]}
link_text: true
plain_keys: warn
files:
  - {name: markdown, tags: hidden, line_width: 90, write_results: false, title: {regex: "(.*)"}}
  - {name: rust, comment: "//"}
autolinks:
  - {name: issue, match: "GH-(\\d+)", url: "https://example.com/$1", text: "issue $1"}
field_types:
  - {name: level, type: enum, values: [low, high], display: title, labels: {low: Small}, done: [high]}
layouts:
  - {name: wide, paths: [a.md], items: {req: {left: [name], right: [level], before: [part], after: [why]}}}
items:
  - name: req
    title: {field: name}
    paths: [a.md]
    autolinks: [issue]
    fields:
      - {name: name, type: string, label: Its name}
      - {name: why, type: text, autolinks: [issue]}
      - {name: level, type: level}
      - {name: levels, type: level, multiple: true}
      - {name: part, type: {type: int, min: 1, max: 9}}
"#;

/// The types in the core's results.
#[derive(Default)]
struct Results {
    /// A type's fields, each with the types it leads to, through lists, maps and "or null".
    types: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// Where a type is met first: "`review`: links[].item".
    at: BTreeMap<String, String>,
    /// The definitions a definition's name stands for (two of one name are told apart), and
    /// the types it leads to.
    defs: BTreeMap<String, (BTreeMap<String, Value>, BTreeSet<String>)>,
}

/// The definition `def` of `root` and those it names, at any depth.
fn with_all_it_names(root: &Value, def: &str, out: &mut BTreeMap<String, Value>) {
    fn names(root: &Value, v: &Value, out: &mut BTreeMap<String, Value>) {
        match v {
            Value::Object(o) => {
                if let Some(r) = o.get("$ref").and_then(Value::as_str) {
                    with_all_it_names(root, r.trim_start_matches("#/$defs/"), out);
                }
                o.values().for_each(|v| names(root, v, out));
            }
            Value::Array(a) => a.iter().for_each(|v| names(root, v, out)),
            _ => {}
        }
    }
    let schema = &root["$defs"][def];
    if out.insert(def.into(), schema.clone()).is_none() {
        names(root, schema, out);
    }
}

impl Results {
    fn add(&mut self, op: &str, schema: &Value) {
        let title = schema["title"].as_str().unwrap_or(op).to_string();
        self.leads(op, schema, schema, title, String::new());
    }

    /// The types `node` leads to; an object written in place is called `name`.
    fn leads(
        &mut self,
        op: &str,
        root: &Value,
        node: &Value,
        name: String,
        at: String,
    ) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        if let Some(r) = node["$ref"].as_str() {
            let def = r.trim_start_matches("#/$defs/");
            let schema = &root["$defs"][def];
            let mut whole = BTreeMap::new();
            with_all_it_names(root, def, &mut whole);
            let mut name = def.to_string();
            if self.defs.get(&name).is_some_and(|(d, _)| *d != whole) {
                name = format!("{def}@{op}");
            }
            if !self.defs.contains_key(&name) {
                // Itself until it is read: a type may hold more of its own.
                let itself = BTreeSet::from([name.clone()]);
                self.defs.insert(name.clone(), (whole.clone(), itself));
                let to = self.leads(op, root, schema, name.clone(), at);
                self.defs.insert(name.clone(), (whole, to));
            }
            return self.defs[&name].1.clone();
        }
        if let Some(fields) = node["properties"].as_object() {
            self.types.entry(name.clone()).or_default();
            self.at.entry(name.clone()).or_insert_with(|| {
                let of = if at.is_empty() { "" } else { ": " };
                format!("`{op}`{of}{at}")
            });
            for (f, s) in fields {
                let to = self.leads(
                    op,
                    root,
                    s,
                    format!("{name}.{f}"),
                    format!("{at}{}{f}", if at.is_empty() { "" } else { "." }),
                );
                let fields = self.types.get_mut(&name).expect("just made");
                fields.entry(f.clone()).or_default().extend(to);
            }
            out.insert(name.clone());
        }
        for k in ["items", "additionalProperties"] {
            if node[k].is_object() {
                out.extend(self.leads(op, root, &node[k], name.clone(), format!("{at}[]")));
            }
        }
        for k in ["anyOf", "oneOf", "allOf", "prefixItems"] {
            for s in node[k].as_array().into_iter().flatten() {
                out.extend(self.leads(op, root, s, name.clone(), at.clone()));
            }
        }
        let open = |s: &Value| {
            *s == Value::Bool(true)
                || s.as_object().is_some_and(|o| {
                    ![
                        "$ref",
                        "properties",
                        "type",
                        "enum",
                        "const",
                        "anyOf",
                        "oneOf",
                        "allOf",
                    ]
                    .iter()
                    .any(|k| o.contains_key(*k))
                })
        };
        if open(node) || node["additionalProperties"] == true || open(&node["items"]) {
            out.insert(OPEN.into());
        }
        out
    }

    /// The model's JSON has no schema: its types are what the models `v` have, each named
    /// after its key, so that every list of `fields` is of one type.
    fn sample(&mut self, v: &Value, name: &str, at: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        match v {
            Value::Object(o) if MAPS.contains(&name) => {
                for v in o.values() {
                    out.extend(self.sample(v, &format!("{name}{{}}"), &format!("{at}{{}}")));
                }
            }
            Value::Object(o) => {
                out.insert(name.to_string());
                self.types.entry(name.into()).or_default();
                self.at.entry(name.into()).or_insert(at.into());
                for (k, v) in o {
                    let dot = if name == "model" { ": " } else { "." };
                    let to = self.sample(v, &format!("model.{k}"), &format!("{at}{dot}{k}"));
                    let fields = self.types.get_mut(name).expect("just made");
                    fields.entry(k.clone()).or_default().extend(to);
                }
            }
            Value::Array(a) => {
                for v in a {
                    out.extend(self.sample(v, &format!("{name}[]"), &format!("{at}[]")));
                }
            }
            _ => {}
        }
        out
    }

    /// Whether some type has `chain`, a name in what the name before it gives.
    fn has(&self, chain: &[String]) -> bool {
        self.types.keys().any(|t| self.follows(t, chain))
    }

    /// Whether a read of `field` through `chain` may be of the type `ty`: the name before it
    /// must lead there. `ty` may have the field no more.
    fn may_be(&self, ty: &str, field: &str, chain: &[String]) -> bool {
        (0..chain.len()).filter(|i| chain[*i] == field).any(|i| {
            i == 0
                || !self.types.contains_key(ty)
                || (self.types.values().filter_map(|f| f.get(&chain[i - 1])))
                    .any(|to| to.contains(ty))
        })
    }

    fn follows(&self, ty: &str, chain: &[String]) -> bool {
        let Some((first, rest)) = chain.split_first() else {
            return true;
        };
        if ty == OPEN {
            return true;
        }
        (self.types.get(ty).and_then(|f| f.get(first)))
            .is_some_and(|to| rest.is_empty() || to.iter().any(|t| self.follows(t, rest)))
    }
}

/// `v["a"]["b"]`, `v.get("a")`, or a field of a type the app reads an answer as.
struct Read {
    file: String,
    line: usize,
    chain: Vec<String>,
}

/// What the app's source says.
#[derive(Default)]
struct Source {
    reads: Vec<Read>,
    /// Every string in the code: a name passed to a function that reads it is one.
    strings: BTreeMap<String, Vec<(String, usize)>>,
    /// The strings that are an argument of a function or a closure, `n("items")`: it may read
    /// that name.
    passed: Vec<(String, String, usize)>,
    /// The names in what the app writes itself: operations' arguments, drafts.
    writes: BTreeSet<String>,
}

fn text(t: &TokenTree) -> Option<String> {
    let TokenTree::Literal(l) = t else {
        return None;
    };
    let s = l.to_string();
    Some(s.strip_prefix('"')?.strip_suffix('"')?.to_string())
}

fn is(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn word(t: Option<&TokenTree>, w: &str) -> bool {
    matches!(t, Some(TokenTree::Ident(i)) if i == w)
}

/// The tokens of a group in `d`.
fn group(t: Option<&TokenTree>, d: Delimiter) -> Option<Vec<TokenTree>> {
    match t {
        Some(TokenTree::Group(g)) if g.delimiter() == d => Some(g.stream().into_iter().collect()),
        _ => None,
    }
}

/// Whether a `[…]` after `t` takes something out of it, and isn't a list.
fn indexes(t: Option<&TokenTree>) -> bool {
    match t {
        Some(TokenTree::Ident(i)) => ![
            "in", "return", "else", "match", "if", "mut", "move", "break",
        ]
        .contains(&i.to_string().as_str()),
        Some(TokenTree::Group(g)) => g.delimiter() != Delimiter::Brace,
        t => is(t, '?'),
    }
}

impl Source {
    fn scan(&mut self, file: &str, code: &str) {
        let code = code.parse().unwrap_or_else(|e| panic!("{file}: {e}"));
        self.within(file, code, false);
    }

    /// The tokens of a file, or of a group in it: what is inserted when `inserts`.
    fn within(&mut self, file: &str, code: TokenStream, inserts: bool) {
        let t: Vec<TokenTree> = code.into_iter().collect();
        let mut i = 0;
        let mut chain: Vec<String> = Vec::new();
        while i < t.len() {
            let line = t[i].span().start().line;
            let mut on = false;
            if is(t.get(i), '#')
                && let Some(a) = group(t.get(i + 1), Delimiter::Bracket)
            {
                let args = group(a.get(1), Delimiter::Parenthesis).unwrap_or_default();
                if word(a.first(), "cfg") && args.len() == 1 && word(args.first(), "test") {
                    // The tests, up to the item's body or `;`.
                    while i < t.len()
                        && !is(t.get(i), ';')
                        && group(t.get(i), Delimiter::Brace).is_none()
                    {
                        i += 1;
                    }
                    i += 1;
                    continue;
                } else if word(a.first(), "derive") {
                    let has = |w: &str| args.iter().any(|t| word(Some(t), w));
                    if has("Deserialize") {
                        self.fields(file, &t[i..], has("Serialize"));
                    }
                }
            } else if let Some(g) = group(t.get(i), Delimiter::Bracket)
                && i > 0
                && indexes(t.get(i - 1))
            {
                if let [one @ TokenTree::Literal(_)] = &g[..] {
                    chain.extend(text(one));
                    on = true;
                }
            } else if (word(t.get(i), "get") || word(t.get(i), "get_mut"))
                && i > 0
                && is(t.get(i - 1), '.')
                && let Some(g) = group(t.get(i + 1), Delimiter::Parenthesis)
                && let [one] = &g[..]
                && let Some(name) = text(one).filter(|n| !n.is_empty())
            {
                self.read(file, line, vec![name]);
            }
            if !on || i + 1 == t.len() {
                let mut chain = std::mem::take(&mut chain);
                // `v["a"] = …`: the app's own name, written.
                if !on
                    && matches!(&t[i], TokenTree::Punct(p) if p.as_char() == '='
                        && p.spacing() == proc_macro2::Spacing::Alone)
                {
                    self.writes.extend(chain.pop());
                }
                if !chain.is_empty() {
                    let line = t[i - usize::from(!on)].span().end().line;
                    self.read(file, line, chain);
                }
            }
            if let Some(s) = t.get(i).and_then(text) {
                // A key of `json!`, or of `insert`.
                if is(t.get(i + 1), ':') || i == 0 && inserts {
                    self.writes.insert(s);
                } else {
                    self.strings.entry(s).or_default().push((file.into(), line));
                }
            }
            if let Some(TokenTree::Group(g)) = t.get(i) {
                let inserts = i > 0 && word(t.get(i - 1), "insert");
                let called = g.delimiter() == Delimiter::Parenthesis
                    && i > 0
                    && matches!(&t[i - 1], TokenTree::Ident(f)
                        if f.to_string().starts_with(|c: char| c.is_ascii_lowercase()))
                    && !(i > 1 && is(t.get(i - 2), '.'));
                if called {
                    for a in g.stream() {
                        let line = a.span().start().line;
                        self.passed
                            .extend(text(&a).map(|n| (n, file.to_string(), line)));
                    }
                }
                self.within(file, g.stream(), inserts);
            }
            i += 1;
        }
    }

    fn read(&mut self, file: &str, line: usize, chain: Vec<String>) {
        let file = file.to_string();
        self.reads.push(Read { file, line, chain });
    }

    /// The fields of the struct that `t` starts with: read from an answer, or the app's own
    /// when it writes them too.
    fn fields(&mut self, file: &str, t: &[TokenTree], own: bool) {
        let Some(at) = t
            .iter()
            .position(|t| group(Some(t), Delimiter::Brace).is_some())
        else {
            return;
        };
        if !t[..at].iter().any(|t| word(Some(t), "struct")) {
            return;
        }
        let body = group(t.get(at), Delimiter::Brace).unwrap_or_default();
        for (i, f) in body.iter().enumerate() {
            let TokenTree::Ident(name) = f else { continue };
            let single = |i: usize| is(body.get(i), ':') && !is(body.get(i + 1), ':');
            let start = i == 0
                || is(body.get(i - 1), ',')
                || word(body.get(i - 1), "pub")
                || matches!(&body[i - 1], TokenTree::Group(_));
            if start && single(i + 1) {
                if own {
                    self.writes.insert(name.to_string());
                } else {
                    self.read(file, name.span().start().line, vec![name.to_string()]);
                }
            }
        }
    }
}

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    all.sort_by_key(|e| e.path());
    for p in all.iter().map(|e| e.path()) {
        if p.is_dir() {
            files(&p, ext, out);
        } else if p.to_string_lossy().ends_with(ext) {
            out.push(p);
        }
    }
}

fn app() -> Source {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    files(&root.join("src"), ".rs", &mut found);
    let mut app = Source::default();
    for p in found.iter().filter(|p| !p.ends_with("names.rs")) {
        let name = p
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        app.scan(&name, &std::fs::read_to_string(p).unwrap());
    }
    app
}

fn core(app: &Source) -> Results {
    let mut core = Results::default();
    for op in tyr_core::api::ops::operations() {
        if app.strings.contains_key(op.name) {
            core.add(op.name, &(op.result_schema)());
        }
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = repo.join("examples/wiper-vehicle");
    let rest = Model::from_str(MODEL, &root, &root.join("tyr-model.yaml")).unwrap();
    core.sample(&rest.to_json(), "model", "`model`");
    let mut models = vec![repo.join("tyr-model.yaml")];
    files(&repo.join("examples"), "tyr-model.yaml", &mut models);
    files(&repo.join("validation"), "tyr-model.yaml", &mut models);
    // A case may hold a broken model.
    for m in models.iter().filter_map(|m| Model::load(m).ok()) {
        core.sample(&m.to_json(), "model", "`model`");
    }
    // The server's own: the envelope of every answer, a look at a chapter, the groups and
    // choices of Review, and what Check shows.
    let answer = OpAnswer {
        result: Some(Value::Null),
        error: Some(ErrorBody {
            kind: String::new(),
            message: String::new(),
        }),
        revision: 1,
    };
    let answer = serde_json::to_value(answer).unwrap();
    core.sample(&answer, "OpAnswer", "an answer");
    let look = ChapterSays {
        expected: Some(String::new()),
        ..ChapterSays::default()
    };
    let look = serde_json::to_value(look).unwrap();
    core.sample(&look, "ChapterSays", "`chapter`");
    let look = tyr_core::api::delete::DeleteLook {
        hash: String::new(),
        says: vec![tyr_core::api::delete::Say {
            text: String::new(),
            warns: false,
        }],
        named: vec![String::new()],
        released: Some(String::new()),
        force: false,
    };
    let look = serde_json::to_value(look).unwrap();
    core.sample(&look, "DeleteLook", "`deleting`");
    let link = LinkIs::default();
    let shown = Shown {
        groups: vec![GroupShown {
            targets: vec![TargetShown {
                was: Some(String::new()),
                ..TargetShown::default()
            }],
            links: vec![link.clone()],
            ..GroupShown::default()
        }],
        alone: vec![ChangedLink {
            link: link.clone(),
            changed: vec![String::new()],
        }],
    };
    let judged = Judged {
        hash: String::new(),
        item_read: String::new(),
        item_type: String::new(),
        title: String::new(),
        text: String::new(),
        fields: vec![FieldNow {
            name: String::new(),
            label: String::new(),
            value: Value::Null,
            text: String::new(),
            shown: String::new(),
            long: false,
            counts: false,
            derived: false,
            markdown: false,
        }],
        beside: Beside {
            types: vec![String::new()],
            others: vec![(
                0,
                Other {
                    link_type: String::new(),
                    id: String::new(),
                    project: Some(String::new()),
                    name: String::new(),
                    title: String::new(),
                    state: String::new(),
                    recorded: Some(String::new()),
                },
            )],
            code: Some(Code {
                line: 1,
                lines: vec![String::new()],
                more: 0,
            }),
        },
    };
    let judged = serde_json::to_value(judged).unwrap();
    core.sample(&judged, "Judged", "`judged`");
    let shown = serde_json::to_value(shown).unwrap();
    core.sample(&shown, "GroupsShown", "`groups`");
    let narrowed = Narrowed {
        choices: vec![ChoiceShown::default()],
        links: Some(vec![link]),
        words: "in a/".into(),
    };
    let narrowed = serde_json::to_value(narrowed).unwrap();
    core.sample(&narrowed, "Narrowed", "`narrow`");
    let reviewed = Reviewed {
        heading: String::new(),
        links: vec![ReviewedLink {
            item: ItemSummary::default(),
            link_type: String::new(),
            target: ItemSummary::default(),
            when: String::new(),
            to_it: false,
        }],
        more: Some(String::new()),
    };
    let reviewed = serde_json::to_value(reviewed).unwrap();
    core.sample(&reviewed, "Reviewed", "`reviewed`");
    // Its diagnostics are `check`'s, which are there already.
    let shown = tyr_core::api::check::shown::Shown {
        diagnostics: Vec::new(),
        only_strict: Vec::new(),
        known_gaps: vec![tyr_core::api::known_gaps::KnownGaps {
            missing: String::new(),
            reason: String::new(),
            count: 1,
            items: Vec::new(),
        }],
        beside: vec![String::new()],
        tables: vec![Default::default()],
        likely_projects: [(String::new(), String::new())].into(),
    };
    let shown = serde_json::to_value(shown).unwrap();
    core.sample(&shown, "Shown", "`shown`");
    core
}

/// The pairs `Type.field` whose field the app names.
fn pairs(app: &Source, core: &Results) -> BTreeSet<String> {
    let read: BTreeSet<&String> = app.reads.iter().flat_map(|r| &r.chain).collect();
    (core.types.iter())
        .flat_map(|(t, f)| f.keys().map(move |f| (t, f)))
        .filter(|(_, f)| read.contains(f) || app.strings.contains_key(*f))
        .map(|(t, f)| format!("{t}.{f}"))
        .collect()
}

/// Where the app may read `field` of the type `ty`: the files, those first that name most of
/// its other fields, each with its lines; a string anywhere when nothing reads it plainly.
fn places(app: &Source, core: &Results, ty: &str, field: &str, others: &[&str]) -> Vec<String> {
    let mut at: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for r in app
        .reads
        .iter()
        .filter(|r| core.may_be(ty, field, &r.chain))
    {
        at.entry(&r.file).or_default().insert(r.line);
    }
    for (_, file, line) in app.passed.iter().filter(|(n, ..)| n == field) {
        at.entry(file).or_default().insert(*line);
    }
    if at.is_empty() {
        for (file, line) in app.strings.get(field).into_iter().flatten() {
            at.entry(file).or_default().insert(*line);
        }
    }
    let near = |file: &str| {
        let read = |f: &&&str| {
            (app.reads.iter()).any(|r| r.file == file && r.chain.iter().any(|c| c == **f))
        };
        others.iter().filter(read).count()
    };
    let mut at: Vec<_> = at.into_iter().map(|(f, l)| (near(f), f, l)).collect();
    at.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    (at.iter())
        .map(|(_, f, l)| {
            let l: Vec<String> = l.iter().map(usize::to_string).collect();
            format!("    {f}:{}", l.join(", "))
        })
        .collect()
}

/// The pairs of `kept` that the core has no more though the app may read them, and what to
/// say of each.
fn gone(app: &Source, core: &Results, kept: &BTreeSet<String>) -> BTreeMap<String, String> {
    let mut types: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (t, f) in kept.iter().filter_map(|p| p.rsplit_once('.')) {
        types.entry(t).or_default().push(f);
    }
    let mut out = BTreeMap::new();
    for (t, fields) in &types {
        let now = core.types.get(*t);
        // Another name of the Rust type alone changes no result.
        let renamed = |f: &BTreeMap<_, _>| fields.iter().all(|n| f.contains_key(*n));
        if now.is_none()
            && (core.types.iter()).any(|(n, f)| !types.contains_key(n.as_str()) && renamed(f))
        {
            continue;
        }
        for f in fields
            .iter()
            .filter(|f| now.is_none_or(|n| !n.contains_key(**f)))
        {
            let others: Vec<&str> = fields.iter().copied().filter(|o| o != f).collect();
            let places = places(app, core, t, f, &others);
            if places.is_empty() {
                continue;
            }
            let has = match now {
                Some(n) => {
                    let n: Vec<&str> = n.keys().map(String::as_str).collect();
                    format!("{}), which has {}", core.at[*t], n.join(", "))
                }
                None => "no longer in the results)".into(),
            };
            let said = format!(
                "`{f}` is gone from {t} ({has}. The app may read it in\n{}",
                places.join("\n")
            );
            out.insert(format!("{t}.{f}"), said);
        }
    }
    out
}

/// The reads of a name, or of one in another, that neither a result has nor the app writes.
fn unknown(app: &Source, core: &Results) -> Vec<String> {
    (app.reads.iter())
        .filter(|r| !core.has(&r.chain) && !r.chain.iter().all(|n| app.writes.contains(n)))
        .map(|r| {
            let read = r.chain.join(".");
            format!("{}:{} reads `{read}`, which no result has", r.file, r.line)
        })
        .collect()
}

/// <tyr-item id="88f0f802-500b-415f-84dd-5d291dcbfaf2" type="unittest">
/// Every result field whose name the app reads is still in the core's results, and every name
/// it reads is in one: renamed or removed in the core, a field fails here with the lines that
/// may read it. `names.txt` holds the fields (`TYR_BLESS=1` writes it,
/// `TYR_BLESS=gone` without those that are gone).
/// <tyr-link type="verifies" target="a67cc003-1e54-4469-b4a4-9bfe0f117d20"></tyr-link>
/// </tyr-item>
#[test]
fn names_read_are_in_the_results() {
    let app = app();
    let core = core(&app);
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/names.txt");
    let was: BTreeSet<String> = (std::fs::read_to_string(&kept).unwrap_or_default().lines())
        .map(str::to_string)
        .collect();
    let now = pairs(&app, &core);
    let gone = gone(&app, &core, &was);
    let mut wrong: Vec<String> = gone.values().cloned().collect();
    if wrong.is_empty() {
        wrong = unknown(&app, &core);
    } else {
        wrong.push(format!(
            "Correct the reads that are of it. When those left are of other types: {ACCEPT}"
        ));
    }
    let bless = std::env::var("TYR_BLESS").ok();
    if let Some(how) = bless {
        // What is gone stays, and fails, until it is said to be looked at.
        let stay = gone.keys().filter(|_| how != "gone");
        let lines: BTreeSet<&String> = now.iter().chain(stay).collect();
        let lines: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&kept, lines).unwrap();
        if how == "gone" {
            wrong = unknown(&app, &core);
        }
    } else {
        let new: Vec<&str> = now.difference(&was).map(String::as_str).collect();
        if !new.is_empty() {
            wrong.push(format!(
                "Not held yet, nothing is wrong with them: {}\nHold them: {BLESS}",
                new.join(", ")
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

/// <tyr-item id="03562e31-4872-4694-8c03-7ebdd614dc39" type="unittest">
/// The models that stand for the model's JSON hold every key that the core writes in one, so
/// that each is held as a result's field is.
/// <tyr-link type="verifies" target="a67cc003-1e54-4469-b4a4-9bfe0f117d20"></tyr-link>
/// </tyr-item>
#[test]
fn the_models_read_have_every_key() {
    let core = core(&app());
    let mut code = Source::default();
    let describe = include_str!("../../tyr-core/src/model/describe.rs");
    code.scan("describe.rs", describe);
    // The keys of the model's file, which its JSON has too, in the types they are in.
    let file = tyr_core::model::file_schema();
    let missing: Vec<String> = [
        ("Autolink", "model.autolinks[]", &[][..]),
        ("ItemType", "model.items[]", &["from"]),
        ("Field", "model.fields[]", &["role"]),
        ("FieldType", "model.fields[]", &["from"]),
        ("FileType", "model.files[]", &["comments"]),
        ("LinkType", "model.links[]", &[]),
        ("EventType", "model.events[]", &["from"]),
        ("EventSource", "model.event_sources[]", &["from"]),
    ]
    .iter()
    .flat_map(|(def, ty, not)| {
        let keys = file["$defs"][def]["properties"].as_object().unwrap().keys();
        let known = &core.types[*ty];
        keys.filter(|k| !known.contains_key(*k) && !not.contains(&k.as_str()))
            .map(move |k| format!("{ty}.{k}"))
    })
    .collect();
    assert!(
        missing.is_empty(),
        "no model read here has {missing:?}: give it to MODEL in names.rs, or, when the \
         model's JSON leaves it out, name it in this test"
    );
    let model = core.types.iter().filter(|(t, _)| t.starts_with("model"));
    let known: BTreeSet<&String> = model.flat_map(|(_, f)| f.keys()).collect();
    let rest: Vec<&String> = code.writes.iter().filter(|n| !known.contains(n)).collect();
    assert!(
        rest.is_empty(),
        "no model read here has {rest:?}: give MODEL in names.rs what makes the core write it"
    );
}

/// <tyr-item id="58dfdf0f-6695-4dc0-b641-54262a7aae31" type="unittest">
/// A field renamed at any depth of a result, inside a list, a map or a type used twice, is
/// said with the lines that read it, or pass its name on, those first whose file reads the type's other fields; a
/// field that nobody reads, a new one and a Rust type's new name are no fault.
/// <tyr-link type="verifies" target="a67cc003-1e54-4469-b4a4-9bfe0f117d20"></tyr-link>
/// </tyr-item>
#[test]
fn a_renamed_field_is_said_with_its_reads() {
    let schema = json!({
        "title": "Seen",
        "properties": {
            "links": {"type": "array", "items": {"$ref": "#/$defs/Link"}},
            "by": {"type": "object", "additionalProperties": {"$ref": "#/$defs/Item"}},
            "unread": {"type": "string"},
        },
        "$defs": {
            "Link": {"properties": {
                "state": {"type": "string"},
                "item": {"anyOf": [{"$ref": "#/$defs/Item"}, {"type": "null"}]},
            }},
            "Item": {"properties": {
                "id": {"type": "string"},
                "title": {"type": "string"},
                "data": {"type": "object", "additionalProperties": true},
            }},
        },
    });
    let mut app = Source::default();
    app.scan(
        "a.rs",
        r#"fn a(v: &Value) {
            for l in v["links"].as_array() {
                view! { <b>{l["state"] == "new"}</b> }
                l["item"]["id"].as_str();
                l["item"]["data"]["of"]["its own"].as_str();
            }
            let text = |k: &str| v["by"][id][k].as_str();
            text("title");
            v["mine"] = json!({"other": 1});
            v["mine"]["other"].as_str();
        }
        #[cfg(test)]
        mod tests { fn t() { v["gone"]; } }"#,
    );
    app.scan(
        "b.rs",
        r#"fn b(s: &Value) { s["state"].is_null(); s.get("state"); n("id"); e.class("id"); }"#,
    );
    let results = |from: &str, to: &str| {
        let text = schema.to_string().replace(from, to);
        let mut core = Results::default();
        core.add("seen", &serde_json::from_str(&text).unwrap());
        core
    };
    let core = results("", "");
    let kept = pairs(&app, &core);
    let all = "Item.data Item.id Item.title Link.item Link.state Seen.by Seen.links";
    assert_eq!(kept.iter().cloned().collect::<Vec<_>>().join(" "), all);
    assert!(unknown(&app, &core).is_empty() && gone(&app, &core, &kept).is_empty());

    let said = |from: &str, to: &str| -> Vec<String> {
        gone(&app, &results(from, to), &kept)
            .into_values()
            .collect()
    };
    assert_eq!(
        said("\"state\":", "\"standing\":"),
        [
            "`state` is gone from Link (`seen`: links[]), which has item, standing. \
          The app may read it in\n    a.rs:3\n    b.rs:1"
        ]
    );
    let id = said("\"id\":", "\"uuid\":");
    assert!(
        id.len() == 1 && id[0].ends_with("read it in\n    a.rs:4\n    b.rs:1"),
        "{id:?}"
    );
    // By a closure that takes the name.
    let title = said("\"title\":{", "\"name\":{");
    assert!(
        title.len() == 1 && title[0].ends_with("read it in\n    a.rs:8"),
        "{title:?}"
    );
    assert_eq!(said("\"links\":", "\"rows\":").len(), 1);
    assert_eq!(
        unknown(&app, &results("\"links\":", "\"rows\":")),
        ["a.rs:2 reads `links`, which no result has"]
    );
    assert!(said("\"unread\":", "\"new\":").is_empty());
    assert!(said("Item\"", "ItemNow\"").is_empty());
}
