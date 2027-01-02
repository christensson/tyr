//! A product and the projects that use it, served together: one copy of each project (ADR
//! 0056), and the answers of a fresh load.

use super::*;
use crate::hub::{Scan, check_counts};
use serde_json::{Value, json};
use std::sync::Weak;
use tyr_core::api::how_far::{Row, Using, short};
use tyr_core::api::shared::Counts;
use tyr_core::api::{Access, Workspace, ops};

mod turns;

/// The id of item `n` of project `p`, the same on every run.
fn id(p: usize, n: usize) -> String {
    format!("{p:04x}{n:04x}-0000-4000-8000-{p:04x}{n:08x}")
}

fn item(p: usize, n: usize, status: &str, link: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"REQ-{n}\" status=\"{status}\">\n\n### Item {n}\n\n\
         The pump of project {p} shall start.\n\n{link}</tyr-item>\n\n",
        id(p, n)
    )
}

const STATUS: &str = "  - {name: status, type: enum, values: [draft, review, approved]}\n";

fn model(id: &str, status: &str, links: &str, externals: &str) -> String {
    format!(
        "id: {id}\nvcs: git\nfield_types:\n  - {{name: req_key, type: pattern, regex: 'REQ-\\d+'}}\n\
         {status}items:\n  - name: req\n    files: [markdown]\n    fields:\n      \
         - {{name: key, type: req_key, required: true, unique: true}}\n      \
         - {{name: status, type: status, required: true}}\nlinks:\n  \
         - {{name: refines, from: req, to: req, direction: up, review: true}}\n{links}{externals}"
    )
}

/// A product that lists `n` variants of itself, five items each. Every variant links to the
/// product's items; `x/v3` and `x/v4` also use `x/common`, which takes its field type from
/// the product; `x/v3` takes it from there in turn. `x/v2` uses an older copy of the product
/// in a directory of its own.
struct Family {
    _d: tempfile::TempDir,
    top: PathBuf,
    n: usize,
}

impl Family {
    fn new(n: usize) -> Family {
        let d = tempfile::tempdir().unwrap();
        let top = d.path().canonicalize().unwrap();
        let f = Family { _d: d, top, n };
        let up = "  - {name: uses, from: req, to: 'x/product:req', direction: up, review: true}\n";
        let five = |p: usize, link: &dyn Fn(usize) -> String| -> String {
            (1..=5).map(|k| item(p, k, "draft", &link(k))).collect()
        };
        let listed: String = (1..=n)
            .map(|k| format!("  - {{id: x/v{k}, path: ../v{k}}}\n"))
            .collect();
        let old = model("x/product", STATUS, "", "");
        f.write(
            "product/tyr-model.yaml",
            &model("x/product", STATUS, "", &format!("externals:\n{listed}")),
        );
        f.write("product/reqs/a.md", &five(0, &|_| String::new()));
        let to_product = |k: usize| {
            format!(
                "<tyr-link type=\"uses\" target=\"{}\" project=\"x/product\"/>\n",
                id(0, k)
            )
        };
        for v in 1..=n {
            let common = "  - {id: x/common, path: ../common";
            let (status, more) = match v {
                3 => ("", format!("{common}, uses: {{field_types: [status]}}}}\n")),
                4 => (STATUS, format!("{common}}}\n")),
                _ => (STATUS, String::new()),
            };
            let externals = format!("externals:\n  - {{id: x/product, path: ../product}}\n{more}");
            f.write(
                &format!("v{v}/tyr-model.yaml"),
                &model(&format!("x/v{v}"), status, up, &externals),
            );
            f.write(&format!("v{v}/a.md"), &five(v, &to_product));
        }
        if n >= 3 {
            let externals = "externals:\n  - {id: x/product, path: ../product, uses: {field_types: [status]}}\n";
            f.write(
                "common/tyr-model.yaml",
                &model("x/common", "", "", externals),
            );
            f.write("common/a.md", &five(90, &|_| String::new()));
        }
        f.write("old/tyr-model.yaml", &old);
        let older = five(0, &|_| String::new()).replace("shall start", "shall stop");
        f.write("old/a.md", &older);
        f.write(
            "v2/tyr-projects.yml",
            "projects:\n  x/product: \"../old\"\n",
        );
        f.git(&["init", "-q"]);
        f.git(&["add", "-A"]);
        f.git(&["commit", "-qm", "base"]);
        f
    }

    fn git(&self, args: &[&str]) {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(&self.top)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.top.join(".no-global-gitconfig"))
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {o:?}");
    }

    fn path(&self, file: &str) -> PathBuf {
        file.split('/').fold(self.top.clone(), |p, c| p.join(c))
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.path(file)).unwrap()
    }

    fn write(&self, file: &str, text: &str) {
        let p = self.path(file);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// `file` with `from` replaced once by `to`.
    fn edit(&self, file: &str, from: &str, to: &str) {
        let text = self.read(file);
        assert!(text.contains(from), "{file} has no {from}: {text}");
        self.write(file, &text.replacen(from, to, 1));
    }

    async fn serve(&self) -> Arc<Hub> {
        self.serve_from("product").await
    }

    async fn serve_from(&self, dir: &str) -> Arc<Hub> {
        let dir = self.path(dir);
        blocking(move || {
            let hub = Hub::open(&dir, false, true, Locations::default()).unwrap();
            hub.settle();
            Arc::new(hub)
        })
        .await
    }
}

/// What `ws` answers to every reading operation a verdict comes from, for each of the
/// projects `ids`; the review and the impact, which ask git, only with `git`.
fn answers(ws: &Workspace, ids: &[String], git: bool) -> Vec<(String, String)> {
    let mut asked: Vec<(&str, Value)> = vec![
        ("check", json!({"strict": true})),
        ("coverage", json!({})),
        ("model", json!({})),
        ("list", json!({"full": true, "obsolete": true})),
    ];
    if git {
        asked.push(("review", json!({"list": true})));
        asked.push(("impact", json!({"base": "HEAD"})));
    }
    // Who links into an item depends on who asks: a variant sees its own links and those of the
    // projects it lists, the product every variant's.
    let queries = [
        "linked_from(\"uses\")".to_string(),
        format!("reached_by(\"{}\") || related(\"{}\")", id(1, 1), id(3, 2)),
        "status == \"review\" || doc.key.contains(\"a.md\") && links_to(\"uses\")".to_string(),
    ];
    for i in ids {
        asked.push(("list", json!({"full": true, "project": i})));
        for q in &queries {
            asked.push(("list", json!({"query": q, "project": i, "obsolete": true})));
        }
    }
    for it in ws.project().items.iter().step_by(3) {
        asked.push(("show", json!({"item": it.id})));
    }
    (asked.into_iter())
        .map(|(name, args)| {
            let words = format!("{name} {args}");
            let mut ws = ws.clone();
            let out = match ops::find(name).unwrap().run(&mut ws, args) {
                Ok(o) => o.to_json().to_string(),
                Err(e) => format!("error: {e}"),
            };
            (words, out)
        })
        .collect()
}

/// Every project in `of` answers through the hub as a load of its files answers now; one
/// whose model can't be read is told as broken.
fn same_as_fresh(hub: &Hub, of: &[Arc<crate::hub::Project>], when: &str) {
    let ids: Vec<String> = hub.projects().iter().map(|p| p.id.clone()).collect();
    for (n, p) in of.iter().enumerate() {
        let fresh = Workspace::open_with(&p.dir, Access::ReadOnly, Locations::default());
        let served = p.served();
        match fresh {
            Err(e) => assert!(
                served.broken.is_some() || served.unavailable.is_some(),
                "{when}: {} can't be read, and nobody says so: {e}",
                p.id
            ),
            Ok(fresh) => {
                assert!(
                    served.broken.is_none() && served.unavailable.is_none(),
                    "{when}: {}: {served:?}",
                    p.id
                );
                let (ws, _) = p.workspace().unwrap();
                // Of one or two of them each time: git takes most of the time.
                let git = of.len() == 1 || (n + when.len()).is_multiple_of(4);
                let a = answers(&ws, &ids, git);
                let row = own(&fresh);
                // Opened by the same project: a command in an answer names `--project` for it.
                let fresh = fresh.opened_as(&ws.as_opened());
                let b = answers(&fresh, &ids, git);
                assert_eq!(a.len(), b.len(), "{when}: {}", p.id);
                for ((asked, a), (_, b)) in a.iter().zip(&b) {
                    assert_eq!(a, b, "{when}: {}: {asked}", p.id);
                }
                // Its row on the page of a project it uses is not one of before.
                assert_eq!(hub.counted(p), Ok(row), "{when}: {}", p.id);
            }
        }
    }
}

/// The projects of the family served by `hub` are each one copy, in every workspace that
/// reaches it.
fn one_copy_each(hub: &Hub, when: &str) {
    let mut copies = std::collections::HashMap::new();
    // One that can't be read holds what it read last.
    for p in (hub.projects().iter()).filter(|p| p.served().broken.is_none()) {
        let (ws, _) = p.workspace().unwrap();
        let snap = ws.snapshot().clone();
        let all = (snap.externals.iter()).filter_map(|e| Some(&e.loaded()?.project));
        for held in std::iter::once(&snap.project).chain(all) {
            let one = (copies.entry(held.model.model_path.clone())).or_insert_with(|| held.clone());
            assert!(
                Arc::ptr_eq(one, held),
                "{when}: {} holds a copy of its own of {}",
                p.id,
                held.model.model_path.display()
            );
        }
    }
}

/// <tyr-item id="ca767b35-0bc8-4ada-a033-dc30439139b6" type="unittest">
/// A server reads each project once however many of its projects use it, when it opens and
/// when a model changed, and holds one copy of each; a changed file is read once, a copy
/// nobody holds is freed, also after every project asked it a query, and after a write in the
/// product all hold the copy it left.
/// Counted with three and with six projects that the product lists.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn linked_projects_are_loaded_once_each() {
    for n in [3, 6] {
        let f = Family::new(n);
        // The product, its variants, `x/common`, and the older copy that `x/v2` uses.
        let projects = n + 3;
        let hub = f.serve().await;
        let last = || hub.rounds.lock().unwrap().pop().unwrap();
        // Of a round: the times read by a look are counted where they are asked for.
        let read = |loads, rescans, walks| Counts {
            loads,
            rescans,
            walks,
            stats: 0,
        };
        assert_eq!(last(), read(projects, 0, 0), "{n}: opened");
        one_copy_each(&hub, "opened");

        // Changed outside: read once, the copy before it freed.
        let old: Weak<_> = {
            let (ws, _) = hub.home().workspace().unwrap();
            Arc::downgrade(&ws.snapshot().project)
        };
        f.edit("product/reqs/a.md", "shall start", "shall start at once");
        hub.rescan(Source::Disk).await;
        assert_eq!(last(), read(0, 1, projects), "{n}: a file changed");
        one_copy_each(&hub, "a file changed");
        assert!(old.upgrade().is_none(), "{n}: the copy before is held");

        // The same bytes at another time: the copy read again is the one all hold, and what
        // the queries of every project found in the one before does not keep that.
        let ask = |when: &str| {
            let mut users = Vec::new();
            for p in hub.projects() {
                let (ws, _) = p.workspace().unwrap();
                let w = ws.snapshot().world();
                let Some(k) = w.index_of("x/product") else {
                    continue;
                };
                let m = w.member(k).unwrap();
                let q = tyr_core::query::Query::compile("linked_from(\"uses\")").unwrap();
                let all: Vec<usize> = (0..m.project.items.len()).collect();
                let found = q.filter(&w, k, m.graph, &all).unwrap();
                users.push((p.id.clone(), found.len()));
            }
            assert!(
                users.contains(&("x/product".into(), 5)) && users.contains(&("x/v1".into(), 5)),
                "{when}: {users:?}"
            );
            // `x/common` lists the product alone, so no variant's link counts there.
            assert!(users.contains(&("x/common".into(), 0)), "{when}: {users:?}");
        };
        ask("changed");
        let old = Arc::downgrade(&hub.home().workspace().unwrap().0.snapshot().project);
        let (file, text) = (f.path("product/reqs/a.md"), f.read("product/reqs/a.md"));
        f.write("product/reqs/a.md", &text);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let touched = std::fs::File::options().write(true).open(&file).unwrap();
        touched.set_modified(later).unwrap();
        drop(touched);
        hub.rescan(Source::Disk).await;
        assert_eq!(last(), read(0, 1, projects), "{n}: the same bytes");
        one_copy_each(&hub, "the same bytes");
        assert!(old.upgrade().is_none(), "{n}: held by what queries found");
        ask("the same bytes");

        // Written through the server: the others take the copy the write left.
        let args = json!({"items": [id(0, 1)], "fields": ["status=review"]});
        let who = Principal::local();
        let (r, _) = hub.run("_", "set", args, Source::Web, &who).await;
        r.unwrap();
        let written = hub.home().workspace().unwrap().0.snapshot().project.clone();
        hub.rescan(Source::Disk).await;
        assert_eq!(last(), read(0, 1, projects), "{n}: a write");
        one_copy_each(&hub, "a write");
        let now = hub.home().workspace().unwrap().0.snapshot().project.clone();
        assert!(Arc::ptr_eq(&written, &now));

        // A model changed: every project is read again, once.
        f.edit(
            "product/tyr-model.yaml",
            "review, approved]",
            "review, approved, done]",
        );
        hub.rescan(Source::Disk).await;
        // The older product but not: nothing it is read from changed.
        assert_eq!(
            last(),
            read(projects - 1, 0, projects),
            "{n}: a model changed"
        );
        one_copy_each(&hub, "a model changed");

        // Nothing changed: nothing is read, and every project walked once; a look reads the
        // time of each project's model, directory and file with tags once.
        hub.rescan(Source::Disk).await;
        assert_eq!(last(), read(0, 0, projects), "{n}: nothing changed");
        look(&hub).await;
        let stats = 3 * projects + 1; // The product's file is in a directory of its own.
        assert_eq!(
            last(),
            Counts {
                stats,
                ..read(0, 0, 0)
            },
            "{n}: a look"
        );
        let of = hub.projects();
        let hub = hub.clone();
        blocking(move || same_as_fresh(&hub, &of, "at the end")).await;
    }
}

/// The look the server takes every 2 s, with nothing a watcher named.
async fn look(hub: &Arc<Hub>) {
    let look = crate::hub::Scan::Look(Default::default());
    hub.rescan_by(Source::Disk, "", look).await;
}

/// Numbers that look random and are the same on every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// One change of the family, by tyr or from outside, in words; the project it wrote in
/// through the server, if it did.
async fn change(
    f: &Family,
    hub: &Arc<Hub>,
    dice: &mut Dice,
    step: usize,
) -> (String, Option<String>) {
    let v = 1 + dice.below(f.n);
    let k = 1 + dice.below(5);
    // Where a file is changed: the product, a variant, the shared one, the older product.
    let (dir, file, p) = match dice.below(6) {
        0 | 1 => ("product".to_string(), "product/reqs/a.md".to_string(), 0),
        2 => ("common".into(), "common/a.md".into(), 90),
        3 => ("old".into(), "old/a.md".into(), 0),
        _ => (format!("v{v}"), format!("v{v}/a.md"), v),
    };
    let served = |dir: &str| format!("x/{dir}");
    let run = |project: String, op: &'static str, args: Value| async move {
        let who = Principal::local();
        let (r, _) = hub.run(&project, op, args.clone(), Source::Web, &who).await;
        // A write may be refused (an item gone, a model that is broken): then nothing changed.
        (
            format!("{op} {args} in {project}: {:?}", r.err()),
            Some(project),
        )
    };
    let outside = |what: String| (what, None);
    // Nothing much can be asked while a model is broken: soon repaired.
    let mut dirs = vec!["product".to_string(), "common".into(), "old".into()];
    dirs.extend((1..=f.n).flat_map(|v| [format!("v{v}"), format!("away{v}")]));
    for d in dirs.iter().filter(|d| f.path(d).exists()) {
        let model = format!("{d}/tyr-model.yaml");
        if let Some(right) = f.read(&model).strip_prefix("items: [\n")
            && dice.below(2) == 0
        {
            f.write(&model, right);
            return outside(format!("{model} repaired"));
        }
    }
    // Every few steps the product's field type, which others take, loses the value most
    // items have, or has it back.
    let (dir, what) = match step % 6 {
        5 => ("product".to_string(), 9),
        _ => (dir, dice.below(14)),
    };
    let model = format!("{dir}/tyr-model.yaml");
    if !f.path(&dir).exists() {
        std::fs::rename(f.path(&format!("away{v}")), f.path(&dir)).unwrap();
        return outside(format!("{dir} came back"));
    }
    match what {
        0..=2 if dir != "old" => {
            let status = ["draft", "review", "approved"][dice.below(3)];
            let args = json!({"items": [id(p, k)], "fields": [format!("status={status}")]});
            run(served(&dir), "set", args).await
        }
        3 if dir != "old" => {
            let args = json!({"items": [id(p, k)], "text": format!("Written in step {step}.")});
            run(served(&dir), "set", args).await
        }
        4 if dir != "old" => {
            let args = json!({
                "type": "req", "file": format!("made{step}.md"), "title": format!("Made {step}"),
                "fields": [format!("key=REQ-{}", 100 + step), "status=draft"],
            });
            run(served(&dir), "create", args).await
        }
        5 if dir != "old" => {
            let args = json!({"items": [id(p, k)]});
            run(served(&dir), "delete", args).await
        }
        6 => {
            let (from, to) = (id(v, k), id(0, 1 + dice.below(5)));
            let args =
                json!({"from": [from], "link_type": "uses", "to": [format!("x/product:{to}")]});
            run(format!("x/v{v}"), "link", args).await
        }
        // The values of a field type others take: in the product, or in one that has its own.
        7 | 8 => {
            let (from, to) = match f.read(&model).contains(", more]}") {
                true => (", more]}", "]}"),
                false => ("approved]}", "approved, more]}"),
            };
            if f.read(&model).contains(from) {
                f.edit(&model, from, to);
            }
            outside(format!("{model}: {from} to {to}"))
        }
        9 => {
            // Items may have a value the field no longer has.
            let (from, to) = match f.read(&model).contains("[draft, review") {
                true => ("[draft, review", "[review"),
                false => ("[review", "[draft, review"),
            };
            if f.read(&model).contains(from) {
                f.edit(&model, from, to);
            }
            outside(format!("{model}: {from} to {to}"))
        }
        10 => {
            // Left invalid, or put right.
            let text = f.read(&model);
            match text.strip_prefix("items: [\n") {
                Some(right) => f.write(&model, right),
                None => f.write(&model, &format!("items: [\n{text}")),
            }
            outside(format!("{model} broken or repaired"))
        }
        11 => {
            // A file without a tag gains one in place, or the file goes, or gets another name.
            let plain = format!("{dir}/plain{v}.md");
            let moved = f.path(&format!("{dir}/moved{v}.md"));
            match f.path(&plain).exists() {
                true if dice.below(3) == 0 => std::fs::remove_file(f.path(&plain)).unwrap(),
                true if dice.below(3) == 0 => std::fs::rename(f.path(&plain), moved).unwrap(),
                true => f.write(&plain, &item(p, 1000 + step, "review", "")),
                false => f.write(&plain, "No tag here.\n"),
            }
            outside(plain)
        }
        12 => {
            // A project comes or goes, with its directory.
            let (here, away) = (f.path(&format!("v{v}")), f.path(&format!("away{v}")));
            match here.exists() {
                true => std::fs::rename(&here, &away).unwrap(),
                false => std::fs::rename(&away, &here).unwrap(),
            }
            outside(format!("v{v} went or came back"))
        }
        _ => {
            let text = f.read(&file);
            f.write(
                &file,
                &format!("{text}Step {step}.\n").replacen(
                    "The pump",
                    "The new pump",
                    dice.below(2),
                ),
            );
            outside(file)
        }
    }
}

/// <tyr-item id="a57a34e1-2df3-4294-a6e4-d0c230a0d5fc" type="unittest">
/// A served family answers as a load of its files answers now, after every one of a series of
/// changes: items set, created, linked and deleted by tyr, files and models changed outside,
/// a model left invalid and repaired, one whose definition others take, a variant that
/// goes and comes back, and an older copy of the product changed. A write is seen at once in
/// the project it was made in. Writes that wait while the projects are looked at go in between:
/// each project looked at after one is as new as its files are then. The check, the coverage, the
/// impact, the review, the model, the lists and the items shown are compared, for every project.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_family_answers_as_a_fresh_load() {
    // More, or others, by hand: TYR_FAMILY_FIRST=1 TYR_FAMILY_SEEDS=40 TYR_FAMILY_STEPS=60.
    let number =
        |name: &str, or: usize| (std::env::var(name).ok()).map_or(or, |v| v.parse().unwrap());
    let (first, seeds) = (number("TYR_FAMILY_FIRST", 1), number("TYR_FAMILY_SEEDS", 2));
    // Side by side: each has a family and a server of its own.
    let mut runs = tokio::task::JoinSet::new();
    for seed in first..first + seeds {
        runs.spawn(family_changes(seed, number("TYR_FAMILY_STEPS", 12)));
    }
    while let Some(run) = runs.join_next().await {
        if let Err(e) = run {
            std::panic::resume_unwind(e.into_panic());
        }
    }
}

/// A served family after each of `steps` changes, chosen by `seed`, against a fresh load.
async fn family_changes(seed: usize, steps: usize) {
    let f = Family::new(4);
    // Opened from the product, or from a variant that takes a definition.
    let hub = f.serve_from(["product", "v3"][seed % 2]).await;
    let mut dice = Dice(seed as u64);
    let mut paused = 0;
    for step in 1..=steps {
        let (what, wrote) = change(&f, &hub, &mut dice, step).await;
        let when = format!("seed {seed}, step {step}, {what}");
        if let Some(p) = wrote.and_then(|id| hub.project(&id).ok())
            && p.served().broken.is_none()
            && when.ends_with("None")
        {
            let (hub, when) = (hub.clone(), format!("{when}, at once"));
            blocking(move || same_as_fresh(&hub, &[p], &when)).await;
        }
        // Up to three writes wait while the projects are looked at.
        let count = hub.projects().len();
        let queue: Vec<turns::Queue> = (0..dice.below(4))
            .map(|n| {
                let p = [0, 1 + dice.below(f.n)][dice.below(2)];
                let text = format!("Written while looked at, {step}.{n}.");
                let args = json!({"items": [id(p, 1 + dice.below(5))], "text": text});
                let project = ["x/product".to_string(), format!("x/v{p}")][p.min(1)].clone();
                (dice.below(count), project, args)
            })
            .collect();
        let more = !queue.is_empty();
        let turns = hub.rounds.lock().unwrap().len();
        let writes = turns::queue_while_looked_at(&hub, queue, &when);
        // The look finds every change but a first tag written in place, which is for the
        // walk; now and then the walk finds the others too.
        match what.contains("plain") || dice.below(3) == 0 {
            true => hub.rescan(Source::Disk).await,
            false => look(&hub).await,
        }
        writes.done(&hub).await;
        paused += hub.rounds.lock().unwrap().len() - turns - 1;
        // The projects looked at before a write see it now.
        if more {
            look(&hub).await;
        }
        let of = hub.projects();
        let hub = hub.clone();
        blocking(move || same_as_fresh(&hub, &of, &when)).await;
    }
    assert!(paused > 0 || steps < 12, "seed {seed}: no look was paused");
}

/// <tyr-item id="e00f6397-dfe0-4151-b6dc-a14907cad76b" type="unittest">
/// A file or a model changed while the server looks at its projects, after one of them read
/// it, is read on the next look by every project, whichever of them had taken the copy read
/// before the change.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_change_while_the_projects_are_looked_at_is_read_later() {
    // Changed before the look, and while it runs, after the first project was read: a file
    // of the product, and its model, from which others take a definition their items need.
    let (file, model) = ("product/reqs/a.md", "product/tyr-model.yaml");
    let later = [
        [
            (file, "shall start", "shall now start"),
            (file, "shall start", "shall soon start"),
        ],
        [
            (file, "shall start", "shall now start"),
            (model, "[draft, ", "[first, "),
        ],
        [
            (model, "[draft, ", "[first, "),
            (file, "shall start", "shall now start"),
        ],
        [
            (model, "[draft, ", "[first, "),
            (model, "[first, ", "[draft, second, "),
        ],
    ];
    for [before, during] in later {
        let f = Arc::new(Family::new(4));
        let hub = f.serve().await;
        f.edit(before.0, before.1, before.2);
        let (h, g) = (hub.clone(), f.clone());
        blocking(move || {
            let round = Round::new(&h.shared);
            for (i, p) in h.projects().iter().enumerate() {
                let changes = || {
                    if i == 0 {
                        g.edit(during.0, during.1, during.2);
                    }
                };
                h.rescan_one_by(
                    p,
                    Source::Disk,
                    "",
                    &crate::hub::Scan::Walk,
                    &round,
                    &changes,
                );
            }
        })
        .await;
        hub.rescan(Source::Disk).await;
        let (h, of) = (hub.clone(), hub.projects());
        let when = format!("{} during {}", during.0, before.0);
        let w = when.clone();
        blocking(move || same_as_fresh(&h, &of, &w)).await;
        one_copy_each(&hub, &when);
    }
}

/// <tyr-item id="2a0ddf9c-d9cd-48ae-8b7b-213509026fa5" type="unittest">
/// Two directories that hold a project of one id stay two copies: a variant that uses the
/// older one is answered from it, the others from the product opened, and a change in
/// either is seen only by those that use it.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn two_copies_of_one_id_stay_apart() {
    let f = Family::new(3);
    let hub = f.serve().await;
    let texts = |variant: &str| {
        let (ws, _) = hub.project(variant).unwrap().workspace().unwrap();
        let snap = ws.snapshot().clone();
        let product = snap.external("x/product").unwrap().loaded().unwrap();
        product.project.items[0].data.clone()
    };
    assert!(texts("x/v1").contains("shall start") && texts("x/v2").contains("shall stop"));
    f.edit("old/a.md", "shall stop", "shall halt");
    hub.rescan(Source::Disk).await;
    assert!(texts("x/v1").contains("shall start") && texts("x/v2").contains("shall halt"));
    f.edit("product/reqs/a.md", "shall start", "shall run");
    hub.rescan(Source::Disk).await;
    assert!(texts("x/v1").contains("shall run") && texts("x/v2").contains("shall halt"));
    let of = hub.projects();
    let hub = hub.clone();
    blocking(move || same_as_fresh(&hub, &of, "two copies")).await;
}

/// <tyr-item id="6f9309a1-a9fa-47b2-8e05-f3db4f50c9c7" type="unittest">
/// A file removed, or it or the model replaced by an older one, while a project is being opened is read as it
/// is then: at the start of the server, and for a project that comes back after another one
/// read it in the same look.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_file_replaced_while_a_project_opens_is_read() {
    /// `v1/a.md` removed, or `file` with another text and a time long before.
    fn replace(f: &Family, file: &str) {
        let path = f.path(file);
        match file {
            "v1/a.md" => f.edit(file, "shall start", "shall start as it did"),
            "v1/tyr-model.yaml" => f.edit(file, "[draft, ", "[first, "),
            _ => return std::fs::remove_file(f.path("v1/a.md")).unwrap(),
        }
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(9000);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(old).unwrap();
    }
    for file in ["removed", "v1/a.md", "v1/tyr-model.yaml"] {
        // Between the opening and the first look at the files, written long before (a model
        // just written is read again in any case).
        let f = Arc::new(Family::new(3));
        for p in ["product", "v1", "v2", "v3", "common", "old"] {
            let model = f.path(&format!("{p}/tyr-model.yaml"));
            let file = std::fs::File::options().write(true).open(model).unwrap();
            let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
            file.set_modified(old).unwrap();
        }
        let g = f.clone();
        blocking(move || {
            let hub = Hub::open(&g.path("product"), false, true, Locations::default()).unwrap();
            replace(&g, file);
            hub.settle();
            same_as_fresh(&hub, &hub.projects(), &format!("at the start: {file}"));
        })
        .await;

        // Back again, read by the product first, replaced before its own turn.
        let f = Arc::new(Family::new(3));
        std::fs::rename(f.path("v1"), f.path("away1")).unwrap();
        let hub = f.serve().await;
        assert!(hub.project("x/v1").unwrap().served().unavailable.is_some());
        std::fs::rename(f.path("away1"), f.path("v1")).unwrap();
        let (h, g) = (hub.clone(), f.clone());
        blocking(move || {
            let round = Round::new(&h.shared);
            for (i, p) in h.projects().iter().enumerate() {
                let changes = || {
                    if i == 0 {
                        replace(&g, file);
                    }
                };
                h.rescan_one_by(
                    p,
                    Source::Disk,
                    "",
                    &crate::hub::Scan::Walk,
                    &round,
                    &changes,
                );
            }
        })
        .await;
        hub.rescan(Source::Disk).await;
        let of = vec![hub.home(), hub.project("x/v1").unwrap()];
        let when = format!("back again: {file}");
        blocking(move || same_as_fresh(&hub, &of, &when)).await;
    }
}

/// <tyr-item id="baa0d99a-8ad9-4778-8c88-57894ca3db4b" type="unittest">
/// A project that others use and that could not be loaded is joined by all of them on the
/// next look once it can be, with no other file changed, and only it is read: a directory
/// moved away and back, a model left invalid and repaired. While it is missing, a look
/// reads nothing, and a change elsewhere is read alone. An
/// assistant's read looks for it too.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_project_that_comes_back_is_joined() {
    let f = Family::new(4);
    let hub = f.serve().await;
    let last = || hub.rounds.lock().unwrap().pop().unwrap();
    let same = async |when: &'static str| {
        let (h, of) = (hub.clone(), hub.projects());
        blocking(move || same_as_fresh(&h, &of, when)).await;
        one_copy_each(&hub, when);
    };
    let (dir, away) = (f.path("v1"), f.path("away1"));
    for moved in [true, false] {
        let model = f.read("v1/tyr-model.yaml");
        match moved {
            true => std::fs::rename(&dir, &away).unwrap(),
            false => f.write("v1/tyr-model.yaml", "items: ["),
        }
        look(&hub).await;
        same("gone").await;
        last();
        look(&hub).await;
        let c = last();
        assert_eq!((c.loads, c.rescans, c.walks), (0, 0, 0), "{moved}: {c:?}");
        f.edit("v3/a.md", "shall", "shall not");
        look(&hub).await;
        let c = last();
        assert_eq!((c.loads, c.rescans), (0, 1), "moved {moved}: {c:?}");
        same("a change while it is gone").await;
        match moved {
            true => std::fs::rename(&away, &dir).unwrap(),
            false => f.write("v1/tyr-model.yaml", &model),
        }
        look(&hub).await;
        let c = last();
        // Read when it is joined, and as the walk after found its files; it reads the file
        // changed meanwhile itself, as the others did before.
        assert_eq!((c.loads, c.rescans), (1, 2), "moved {moved}: {c:?}");
        same("back").await;
        // Known to every project's look from now on.
        f.edit("v1/a.md", "shall", "should");
        look(&hub).await;
        same("changed after it came back").await;
    }
    let model = f.read("v1/tyr-model.yaml");
    f.write("v1/tyr-model.yaml", "items: [");
    look(&hub).await;
    f.write("v1/tyr-model.yaml", &model);
    let by = crate::By {
        source: Source::Mcp,
        who: &Principal::local(),
        look: true,
        form: false,
        access: None,
        saw: Default::default(),
    };
    let args = json!({"project": "x/v1", "full": true});
    let (read, _) = hub
        .run_then("_", "list", args, &by, |o| o.to_json().to_string())
        .await;
    assert!(read.unwrap().contains("pump of project 1 should start"));
}

/// <tyr-item id="149d1aa4-f190-4834-8c7d-14f9508c5b88" type="integrationtest">
/// A change in a linked project that no event told of is found all the same by every project:
/// a file with tags by the look, and a file without tags that gains its first one in place
/// by the walk, as often as `watch.walk_every` says.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_missed_event_is_found_in_every_project() {
    const NEVER: std::time::Duration = std::time::Duration::from_secs(3600);
    const SOON: std::time::Duration = std::time::Duration::from_millis(50);
    let f = Family::new(3);
    f.write("v1/plain.md", "No tag here.\n");
    let hub = f.serve().await;
    f.write("v1/plain.md", &item(1, 77, "draft", ""));
    look(&hub).await;
    let there = |hub: &Hub, n: usize| {
        (hub.projects().iter()).all(|p| {
            let (ws, _) = p.workspace().unwrap();
            let snap = ws.snapshot();
            let mut all = std::iter::once(&*snap.project).chain(
                snap.externals
                    .iter()
                    .filter_map(|e| Some(&*e.loaded()?.project)),
            );
            // `x/v2` uses the older product, which lists no variant.
            p.id == "x/v2" || all.any(|p| p.items.iter().any(|i| i.id == id(1, n)))
        })
    };
    assert!(!there(&hub, 77), "a look does not read a file without tags");
    crate::watch::start_polling_every(hub.clone(), NEVER, SOON, false);
    let found = async |hub: &Arc<Hub>, n: usize| {
        for _ in 0..600 {
            if there(hub, n) {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        false
    };
    assert!(found(&hub, 77).await, "the walk finds the first tag");

    let hub = f.serve().await;
    crate::watch::start_polling_every(hub.clone(), SOON, NEVER, false);
    // Added at the end, in one write: a look between emptying and writing a file would find it
    // without a tag, and leave it to the walk, which does not come here.
    let mut file = (std::fs::File::options().append(true))
        .open(f.path("v1/plain.md"))
        .unwrap();
    std::io::Write::write_all(&mut file, item(1, 78, "draft", "").as_bytes()).unwrap();
    drop(file);
    assert!(found(&hub, 78).await, "the look finds a file with tags");
}

/// <tyr-item id="ee89c7bd-1a4a-4ee4-b4ea-2c3c15db9736" type="unittest">
/// A directory whose files belonged to the project around it becomes a project of its own
/// between two projects' looks in one round: its items are read as its own, and no longer as
/// the outer project's, by every project, at the latest by the next walk.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_project_made_inside_another_while_they_are_looked_at_is_read() {
    let f = Arc::new(Family::new(3));
    f.edit(
        "product/tyr-model.yaml",
        "externals:\n",
        "externals:\n  - {id: x/nest, path: nest}\n",
    );
    f.write("product/nest/a.md", &item(70, 7, "draft", ""));
    let hub = f.serve().await;
    f.edit("product/reqs/a.md", "shall start", "shall now start");
    let (h, g) = (hub.clone(), f.clone());
    blocking(move || {
        let round = Round::new(&h.shared);
        for (i, p) in h.projects().iter().enumerate() {
            let changes = || {
                if i == 0 {
                    g.write(
                        "product/nest/tyr-model.yaml",
                        &model("x/nest", STATUS, "", ""),
                    );
                }
            };
            let walk = crate::hub::Scan::Walk;
            h.rescan_one_by(p, Source::Disk, "", &walk, &round, &changes);
        }
    })
    .await;
    hub.rescan(Source::Disk).await;
    let of = hub.projects();
    let h = hub.clone();
    blocking(move || same_as_fresh(&h, &of, "nested")).await;
}

/// <tyr-item id="7e3e933b-77ff-42d6-82b9-02789572cd3f" type="unittest">
/// When the reason a linked project is missing changes, the projects using it say so on the
/// next look, as a change. While the file that says where projects are can't be read, a look
/// walks nothing and says once why; once it is put right, all is as a fresh load has it.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn why_a_project_is_missing_is_kept_up_to_date() {
    let f = Family::new(3);
    let hub = f.serve().await;
    std::fs::rename(f.path("v1"), f.path("away1")).unwrap();
    look(&hub).await;
    let was = hub.home().revision();
    f.write("v1/tyr-model.yaml", "items: [");
    look(&hub).await;
    assert!(hub.home().revision() > was, "another reason");
    let served = |hub: &Arc<Hub>| (hub.clone(), hub.projects());
    let (h, of) = served(&hub);
    blocking(move || same_as_fresh(&h, &of, "another reason")).await;

    f.write("product/tyr-projects.yml", "projects: [");
    for n in 0..3 {
        look(&hub).await;
        let c = hub.rounds.lock().unwrap().pop().unwrap();
        assert!(n == 0 || c.walks == 0, "{n}: {c:?}");
        assert!(hub.home().served().broken.is_some());
    }
    std::fs::remove_file(f.path("product/tyr-projects.yml")).unwrap();
    look(&hub).await;
    let (h, of) = served(&hub);
    blocking(move || same_as_fresh(&h, &of, "put right")).await;
}

/// What one round told, by project: the events in order, each project at most once.
fn told(rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Vec<Told> {
    let mut all: Vec<Told> = Vec::new();
    while let Ok(e) = rx.try_recv() {
        let Event::Changed {
            project,
            source,
            files,
            items,
            externals,
            model,
            check,
            ..
        } = e
        else {
            continue;
        };
        assert!(
            all.iter().all(|t| t.project != project),
            "{project} is told twice"
        );
        all.push(Told {
            project,
            source,
            files,
            items,
            externals,
            model,
            check,
        });
    }
    all
}

struct Told {
    project: String,
    source: Source,
    files: Vec<String>,
    items: tyr_core::api::delta::Delta,
    externals: Vec<String>,
    model: bool,
    check: tyr_core::api::wire::CheckCounts,
}

/// The projects a window's Activity lists a row of after these events.
fn rows(told: &[Told]) -> Vec<&str> {
    let mut feed = tyr_core::api::activity::Feed::default();
    for t in told {
        let by = t.source.into();
        let row = tyr_core::api::activity::Activity::from_delta(
            0,
            by,
            "",
            &t.project,
            &t.items,
            &t.files,
            |id| id.to_string(),
        );
        feed.record(row, "x/v1");
    }
    (told.iter())
        .map(|t| t.project.as_str())
        .filter(|p| feed.rows.iter().any(|a| a.project == *p))
        .collect()
}

/// <tyr-item id="6ec608bc-0de9-4e0d-8db5-3f04ff3d9fd1" type="unittest">
/// A change in a product is told once: every project that uses it has its event, with the
/// product named, no files and no items, so that Activity lists the product's alone; its
/// files are named in the product's event only. With one project and with twenty that the
/// product lists, for a change outside, one through the server, a branch switched and one in
/// both projects at once. The check of a project whose links became suspect counts them.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_told_once_however_many_projects_use_it() {
    for n in [1, 20] {
        let f = Family::new(n);
        let hub = f.serve().await;
        let who = Principal::local();
        let mut rx = hub.subscribe(&who);
        let args = json!({"items": ["."]});
        let (r, _) = hub.run("x/v1", "review", args, Source::Web, &who).await;
        r.unwrap();
        let reviewed = told(&mut rx).remove(0).check;
        hub.rescan(Source::Disk).await;
        told(&mut rx);
        let users: Vec<String> = (1..=n).map(|v| format!("x/v{v}")).collect();
        // Every project that uses the product served here is told; `x/v2` has a copy of its own.
        let all_told = |told: &[Told], what: &str| {
            for u in users.iter().filter(|u| *u != "x/v2") {
                let t = (told.iter().find(|t| t.project == *u))
                    .unwrap_or_else(|| panic!("{n}: {what}: {u} is not told"));
                assert!(
                    t.externals.contains(&"x/product".to_string()),
                    "{n}: {what}: {u}: {:?}",
                    t.externals
                );
            }
        };
        let own = |told: &[Told], p: &str| {
            let t = told.iter().find(|t| t.project == p).unwrap();
            t.files.clone()
        };

        f.edit("product/reqs/a.md", "shall start", "shall start at once");
        hub.rescan(Source::Disk).await;
        let outside = told(&mut rx);
        all_told(&outside, "outside");
        assert_eq!(rows(&outside), ["x/product"], "{n}: outside");
        assert_eq!(own(&outside, "x/product"), ["reqs/a.md"]);
        let v1 = outside.iter().find(|t| t.project == "x/v1").unwrap();
        // The link made suspect.
        assert_eq!(
            v1.check.more_than(&reviewed).as_deref(),
            Some("1 more warning")
        );
        assert!(!v1.model);

        // The writer's event comes with its answer, the others with the next look.
        let args = json!({"items": [id(0, 2)], "fields": ["status=review"]});
        let (r, _) = hub.run("_", "set", args, Source::Web, &who).await;
        r.unwrap();
        let written = told(&mut rx);
        assert_eq!(rows(&written), ["x/product"], "{n}: written");
        look(&hub).await;
        let after = told(&mut rx);
        all_told(&after, "written");
        assert_eq!(rows(&after), [""; 0], "{n}: after the write");

        f.git(&["add", "-A"]);
        f.git(&["commit", "-qm", "one"]);
        f.git(&["switch", "-qc", "other"]);
        f.edit("product/reqs/a.md", "at once", "slowly");
        f.git(&["commit", "-qam", "two"]);
        hub.rescan(Source::Disk).await;
        told(&mut rx);
        f.git(&["switch", "-q", "-"]);
        hub.rescan(Source::Disk).await;
        let switched = told(&mut rx);
        all_told(&switched, "switched");
        assert_eq!(rows(&switched), ["x/product"], "{n}: switched");

        f.edit("product/reqs/a.md", "at once", "now");
        f.edit("v1/a.md", "shall start", "shall run");
        hub.rescan(Source::Disk).await;
        let both = told(&mut rx);
        all_told(&both, "both");
        assert_eq!(rows(&both), ["x/product", "x/v1"], "{n}: both");
        assert_eq!(own(&both, "x/v1"), ["a.md"]);

        // Nothing changed: nobody is told.
        hub.rescan(Source::Disk).await;
        assert!(told(&mut rx).is_empty(), "{n}: an echo");
    }
}

/// <tyr-item id="30f4ac6d-6092-4c4d-9f10-e8219e8fb421" type="unittest">
/// A project that takes a definition from another one is told that its model says something
/// else when the other's model changed, though no file of its own did; one that only links
/// to that project is not.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_taken_definition_changed_is_told_as_a_changed_model() {
    let f = Family::new(4);
    let hub = f.serve().await;
    let mut rx = hub.subscribe(&Principal::local());
    f.edit(
        "product/tyr-model.yaml",
        "review, approved]",
        "review, approved, done]",
    );
    hub.rescan(Source::Disk).await;
    let told = told(&mut rx);
    let mut models: Vec<&str> = (told.iter().filter(|t| t.model))
        .map(|t| t.project.as_str())
        .collect();
    models.sort();
    assert_eq!(models, ["x/common", "x/product", "x/v3"]);
    assert_eq!(rows(&told), ["x/product"]);
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c07" type="unittest">
/// Projects that name different versions of the product share its one copy, each told about
/// its own version, as a fresh load tells it. A tag moved while no file changes is seen by
/// the next look: the windows of the project that names it are told, those of another are
/// not. A commit of the product that changes only code is told apart from the version.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn each_project_is_told_about_its_version() {
    let f = Family::new(4);
    f.git(&["tag", "r1"]);
    f.edit("product/reqs/a.md", "shall start", "shall run");
    f.git(&["commit", "-qam", "Reword"]);
    f.git(&["tag", "r2"]);
    for (v, version) in [("v1", "r1"), ("v4", "r2")] {
        let to = format!("path: ../product, version: {version}}}");
        f.edit(&format!("{v}/tyr-model.yaml"), "path: ../product}", &to);
    }
    let hub = f.serve().await;
    let differs = |id: &str| {
        let (ws, _) = hub.project(id).unwrap().workspace().unwrap();
        let all = tyr_core::check::check(&ws.snapshot().world());
        (all.iter()).any(|d| d.code.as_str() == "external-version-differs")
    };
    let fresh = |when: &'static str| {
        let (hub, of) = (hub.clone(), hub.projects());
        blocking(move || {
            same_as_fresh(&hub, &of, when);
            one_copy_each(&hub, when);
        })
    };
    assert_eq!((differs("x/v1"), differs("x/v4")), (true, false));
    fresh("opened").await;

    let opened = check_counts(&hub.project("x/v4").unwrap().workspace().unwrap().0);
    let mut events = hub.subscribe(&Principal::local());
    look(&hub).await;
    f.git(&["tag", "-f", "r2", "r1"]);
    look(&hub).await;
    assert_eq!((differs("x/v1"), differs("x/v4")), (true, true));
    fresh("the tag moved").await;
    let moved = told(&mut events);
    let [t] = &moved[..] else {
        panic!("{:?}", moved.iter().map(|t| &t.project).collect::<Vec<_>>());
    };
    assert_eq!(t.project, "x/v4");
    assert_eq!(
        (&t.files[..], &t.externals[..]),
        (&[][..], &["x/product".to_string()][..])
    );
    assert_eq!(
        t.check.more_than(&opened).as_deref(),
        Some("1 more warning")
    );
    assert_eq!(rows(&moved), [""; 0]);

    // Back at the older text: the copy is now what both name.
    f.edit("product/reqs/a.md", "shall run", "shall start");
    look(&hub).await;
    assert_eq!((differs("x/v1"), differs("x/v4")), (false, false));
    fresh("the older text").await;
    told(&mut events);

    // A tag and a file at once are one change; `told` allows one event for each project.
    f.git(&["tag", "-f", "r2", "HEAD"]);
    f.edit("product/reqs/a.md", "shall start", "shall stop");
    look(&hub).await;
    let both = told(&mut events);
    assert!(both.iter().any(|t| t.project == "x/v4"));
    assert_eq!(rows(&both), ["x/product"]);
    assert_eq!((differs("x/v1"), differs("x/v4")), (true, true));
    fresh("a tag and a file").await;

    // A commit that changes only code moves the copy off the version, and reads no file of the
    // project again: a report made here tells the two apart all the same.
    let called = || {
        let (ws, _) = hub.project("x/v4").unwrap().workspace().unwrap();
        let stamp = tyr_core::api::stamp::stamp(&ws).unwrap();
        let product = stamp.externals.iter().find(|e| e.id == "x/product");
        product.and_then(|e| e.version_words()).unwrap()
    };
    f.git(&["commit", "-qam", "Stop"]);
    f.git(&["tag", "-f", "r2", "HEAD"]);
    look(&hub).await;
    assert_eq!(called(), "version r2");
    f.write("product/pump.c", "int limit = 5;\n");
    f.git(&["add", "-A"]);
    f.git(&["commit", "-qm", "Code"]);
    look(&hub).await;
    let said = called();
    assert!(
        said.starts_with("with the items and model of version r2 ("),
        "{said}"
    );
}

/// The projects that use `project`, from row `from` on, as a browser reads them.
async fn using(hub: &Arc<Hub>, project: &str, from: usize) -> Using {
    let ask = crate::using::AskUsing { from };
    let (v, _) = hub.using(project, ask).await;
    Using::read(&v.unwrap()).unwrap()
}

fn ids(u: &Using) -> Vec<&str> {
    u.rows.iter().map(|r| r.id.as_str()).collect()
}

/// What a project's own page would say in one row.
fn own(ws: &Workspace) -> Row {
    let info = tyr_core::api::info::run(ws, &Default::default()).unwrap();
    short(ws, &info)
}

/// The same of the project `id`, loaded anew.
fn fresh_row(hub: &Hub, id: &str) -> Row {
    let dir = hub.project(id).unwrap().dir.clone();
    own(&Workspace::open(&dir, Access::ReadOnly).unwrap())
}

/// <tyr-item id="c608f46c-be7b-4136-a103-051e285ab65d" type="unittest">
/// A product's first page lists the projects that use it, ten at a time, each with the numbers a
/// load of that project gives; a project that uses it only by a taken type is among them, one it
/// only lists is not, and a variant does not list its product. They are counted once: after a
/// change of one project that one alone is counted again, with its new numbers. An item that
/// another variant gets changes no number of one whose query names its key; one that the
/// product gets does.
/// <tyr-link type="verifies" target="f06a8896-306a-471e-86b4-f2b4ebff6a90"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_product_lists_the_projects_that_use_it() {
    let f = Family::new(12);
    f.write("lone/tyr-model.yaml", &model("x/lone", STATUS, "", ""));
    f.write("lone/a.md", &item(77, 1, "draft", ""));
    f.edit(
        "product/tyr-model.yaml",
        "externals:\n",
        "externals:\n  - {id: x/lone, path: ../lone}\n  - {id: x/common, path: ../common}\n",
    );
    let hub = f.serve().await;
    let first = using(&hub, "x/product", 0).await;
    assert_eq!(
        (first.total, first.next, first.rows.len()),
        (13, Some(10), 10)
    );
    let rest = using(&hub, "x/product", 10).await;
    assert_eq!((rest.total, rest.next), (13, None));
    let mut want: Vec<String> = (1..=12).map(|n| format!("x/v{n}")).collect();
    want.push("x/common".into());
    want.sort();
    assert_eq!([ids(&first), ids(&rest)].concat(), want);
    for r in first.rows.iter().chain(&rest.rows) {
        assert_eq!(r.said, Ok(fresh_row(&hub, &r.id)), "{}", r.id);
    }
    assert_eq!(using(&hub, "x/product", 99).await.next, None);
    let counted = |hub: &Hub| std::mem::take(&mut *hub.counts.lock().unwrap());
    let mut all = counted(&hub);
    all.sort();
    assert_eq!(all, want, "each once");
    using(&hub, "x/product", 0).await;
    assert!(counted(&hub).is_empty());

    f.edit("v5/a.md", "status=\"draft\"", "status=\"wrong\"");
    look(&hub).await;
    let now = using(&hub, "x/product", 0).await;
    using(&hub, "x/product", 10).await;
    assert_eq!(counted(&hub), ["x/v5"]);
    let v5 = |u: &Using| u.rows.iter().find(|r| r.id == "x/v5").unwrap().clone();
    assert_eq!(v5(&now).said, Ok(fresh_row(&hub, "x/v5")));
    assert_ne!(v5(&now), v5(&first));

    // Its query names a key that only other variants have, which it does not list: they change
    // no number of it (SW-PROJ-15). The product, which it lists, does.
    let asks = "<tyr-list>\n<tyr-query q='reaches(\"REQ-9\")'/>\n</tyr-list>\n";
    f.write("v1/b.md", asks);
    f.write("v4/b.md", &item(4, 9, "draft", ""));
    look(&hub).await;
    let one = |u: &Using| u.rows.iter().find(|r| r.id == "x/v1").unwrap().clone();
    let alone = using(&hub, "x/product", 0).await;
    assert_eq!(one(&alone).said, Ok(fresh_row(&hub, "x/v1")));
    f.write("v5/b.md", &item(5, 9, "draft", ""));
    look(&hub).await;
    let twice = using(&hub, "x/product", 0).await;
    assert_eq!(one(&twice).said, Ok(fresh_row(&hub, "x/v1")));
    assert_eq!(one(&twice), one(&alone));
    f.write("product/reqs/b.md", &item(0, 9, "draft", ""));
    look(&hub).await;
    let found = using(&hub, "x/product", 0).await;
    assert_eq!(one(&found).said, Ok(fresh_row(&hub, "x/v1")));
    assert_ne!(one(&found), one(&alone));

    let variant = using(&hub, "x/v1", 0).await;
    assert_eq!((variant.total, variant.rows.len()), (0, 0), "{variant:?}");
}

/// <tyr-item id="5a1e1868-4945-426a-b5ab-75eeb1d894fa" type="unittest">
/// A listed project that is not available stands among those that use this one, with why and no
/// number, since nobody can tell; so does one whose files can't be read any more, though its
/// older numbers were counted; put right, both have their numbers. The same rows are there in a
/// server started in one of them.
/// <tyr-link type="verifies" target="f06a8896-306a-471e-86b4-f2b4ebff6a90"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_project_that_is_not_known_has_no_numbers() {
    let f = Family::new(3);
    let hub = f.serve().await;
    assert!(
        using(&hub, "_", 0)
            .await
            .rows
            .iter()
            .all(|r| r.said.is_ok())
    );
    std::fs::rename(f.path("v1"), f.path("away1")).unwrap();
    let good = f.read("v3/tyr-model.yaml");
    f.write("v3/tyr-model.yaml", "items: [");
    look(&hub).await;
    let u = using(&hub, "_", 0).await;
    assert_eq!(ids(&u), ["x/v1", "x/v2", "x/v3"]);
    let why = |k: usize| u.rows[k].said.clone().unwrap_err();
    assert!(why(0).starts_with("not available: "), "{}", why(0));
    assert!(why(0).ends_with("; it may use this project"), "{}", why(0));
    assert!(u.rows[1].said.is_ok());
    assert!(u.rows[2].said.is_err(), "{u:?}");

    std::fs::rename(f.path("away1"), f.path("v1")).unwrap();
    f.write("v3/tyr-model.yaml", &good);
    look(&hub).await;
    look(&hub).await;
    let u = using(&hub, "_", 0).await;
    for r in &u.rows {
        assert_eq!(r.said, Ok(fresh_row(&hub, &r.id)), "{}", r.id);
    }

    // The server of a variant counts the others for the product's page too.
    let hub = f.serve_from("v3").await;
    let u = using(&hub, "x/product", 0).await;
    assert_eq!(ids(&u), ["x/v1", "x/v2", "x/v3"]);
    assert!(u.rows.iter().all(|r| r.said == Ok(fresh_row(&hub, &r.id))));
}

/// How often git was asked where the histories of the projects of `hub` are.
fn asked(hub: &Hub) -> usize {
    let of = |p: &Arc<crate::hub::Project>| p.history.lock().unwrap().asked();
    hub.projects().iter().map(of).sum()
}

/// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a09" type="unittest">
/// A server that serves few projects or many, idle over five looks and a walk, asks git nothing and
/// tells the windows nothing. Each of a commit, a switched branch, a fetch and a moved tag, also in
/// a further work tree, is still told for every project at the next look, and git is not asked
/// again where the repository is.
/// <tyr-link type="verifies" target="54fe6f2f-6a55-4bef-a6f7-04de25662adb"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_server_asks_git_nothing() {
    for (n, further) in [(1, false), (5, false), (1, true)] {
        let mut f = Family::new(n);
        f.git(&["tag", "v1"]);
        f.git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        f.git(&["clone", "-q", ".", "origin"]);
        // As seen from the work tree the fetch runs in.
        let from = if further { "../origin" } else { "./origin" };
        f.git(&["remote", "add", "origin", from]);
        if further {
            f.git(&["worktree", "add", "-q", "-b", "side", "further"]);
            f.top = f.top.join("further");
        }
        let hub = f.serve().await;
        let served = hub.projects().len();
        assert!(served > n && asked(&hub) == served);
        let mut rx = hub.subscribe(&Principal::local());
        let look = || hub.rescan_by(Source::Disk, "", Scan::Look(Default::default()));
        for _ in 0..5 {
            look().await;
        }
        hub.rescan(Source::Disk).await;
        assert!(rx.try_recv().is_err(), "nothing changed");
        assert_eq!(asked(&hub), served);
        for (what, args) in [
            (
                "a commit",
                &["commit", "-q", "--allow-empty", "-m", "three"][..],
            ),
            ("a branch", &["checkout", "-q", "-b", "next"]),
            ("a fetch", &["fetch", "-q", "origin"]),
            ("a tag moved", &["tag", "-f", "v1"]),
        ] {
            std::thread::sleep(std::time::Duration::from_millis(20));
            f.git(args);
            look().await;
            let mut told = 0;
            while let Ok(e) = rx.try_recv() {
                told += usize::from(matches!(e, Event::Vcs { .. }));
            }
            assert_eq!(told, served, "{what}, further work tree: {further}");
        }
        assert_eq!(asked(&hub), served);
    }
}

/// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a10" type="unittest">
/// Of two requests to a server the second sees what happened to the history between them, though
/// no file changed: a commit, a moved tag and a switched branch.
/// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_next_request_sees_the_history() {
    let f = Family::new(1);
    f.git(&["tag", "v1"]);
    f.edit("product/reqs/a.md", "shall start", "shall stop");
    let hub = f.serve().await;
    let home = hub.home().id.clone();
    let changed = |base: Option<&'static str>| {
        let (hub, home) = (hub.clone(), home.clone());
        async move {
            let args = json!({ "base": base });
            let who = Principal::local();
            let (r, _) = hub.run(&home, "impact", args, Source::Web, &who).await;
            r.unwrap()["changed"].as_array().unwrap().len()
        }
    };
    assert_eq!((changed(None).await, changed(Some("v1")).await), (1, 1));
    f.git(&["commit", "-qam", "two"]);
    assert_eq!((changed(None).await, changed(Some("v1")).await), (0, 1));
    f.git(&["tag", "-f", "v1"]);
    assert_eq!(changed(Some("v1")).await, 0);
    f.git(&["tag", "-f", "v1", "HEAD~1"]);
    f.git(&["checkout", "-q", "--orphan", "other"]);
    f.git(&["commit", "-qm", "alone"]);
    assert_eq!((changed(None).await, changed(Some("v1")).await), (0, 1));
}

/// <tyr-item id="f7a3b8c4-2d60-4e19-9c75-81be5f0d3a26" type="unittest">
/// A product and the 20 projects using it in one repository: after a merge that drops a change
/// of the product, the windows are told that the history changed, and what Check shows names
/// the item for the product alone; one commit later for none.
/// <tyr-link type="verifies" target="6e498ef3-8136-4006-b290-28d1878a9c36"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn check_shows_what_a_merge_did_not_keep() {
    let f = Family::new(20);
    f.git(&["switch", "-qc", "side"]);
    f.edit("product/reqs/a.md", "shall start", "shall start at once");
    f.git(&["commit", "-qam", "side"]);
    f.git(&["switch", "-q", "-"]);
    f.git(&["commit", "-q", "--allow-empty", "-m", "main"]);
    let hub = f.serve().await;
    let shown = || {
        let hub = hub.clone();
        blocking(move || {
            let projects = hub.projects();
            let of = projects.iter().map(|p| {
                let (ws, _) = p.workspace().unwrap();
                (p.id.clone(), hub.beside_check(p, &ws))
            });
            of.filter(|(_, l)| !l.is_empty()).collect::<Vec<_>>()
        })
    };
    assert_eq!(shown().await, []);
    let mut rx = hub.subscribe(&Principal::local());
    f.git(&["merge", "-q", "-s", "ours", "-m", "Merge", "side"]);
    hub.rescan(Source::Disk).await;
    let mut told = false;
    while let Ok(e) = rx.try_recv() {
        told |= matches!(e, Event::Vcs { project } if project == "x/product");
    }
    assert!(told);
    let now = shown().await;
    assert_eq!(now.len(), 1, "{now:?}");
    let (project, lines) = &now[0];
    assert_eq!((project.as_str(), lines), ("x/product", &hub.not_kept()));
    assert!(
        lines[0].contains("does not keep what a branch changed: REQ-1; "),
        "{lines:?}"
    );
    f.git(&["commit", "-q", "--allow-empty", "-m", "next"]);
    assert_eq!(shown().await, []);
}

/// <tyr-item id="ff5040a1-e331-4cd8-a259-2cbd99c2763c" type="integrationtest">
/// A served project's table follows the model of the product whose items it lists, with no file
/// of its own changed: a column is wrong until the product has the field, its heading is the
/// label the product gives it now, and the column is wrong again when the field is gone.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_tables_columns_follow_the_products_model() {
    let f = Family::new(1);
    f.write(
        "v1/t.md",
        "<tyr-table columns=\"key, owner\">\n<tyr-query project=\"x/product\" q='true'/>\n</tyr-table>\n",
    );
    let hub = f.serve().await;
    let known = || {
        let v1 = hub.projects().into_iter().find(|p| p.id == "x/v1").unwrap();
        let (ws, _) = v1.workspace().unwrap();
        let r = tyr_core::api::check::run(&mut ws.clone(), &Default::default()).unwrap();
        let said: Vec<String> = (r.diagnostics.iter().flatten())
            .filter(|d| d.file == "t.md")
            .map(|d| d.code.to_string())
            .collect();
        let snap = ws.snapshot();
        let w = snap.world();
        let headings = tyr_core::refs::columns(&w, 0, 0).headings;
        (said, headings)
    };
    let wrong = (vec!["malformed-tag".to_string()], Vec::<String>::new());
    let right = |heading: &str| {
        let headings = vec!["Key".to_string(), heading.to_string()];
        (vec!["stale-table".to_string()], headings)
    };
    assert_eq!(known(), wrong);
    let (status, model) = (
        "      - {name: status, type: status, required: true}\n",
        "product/tyr-model.yaml",
    );
    let with = |label: &str| format!("{status}      - {{name: owner{label}, type: string}}\n");
    f.edit(model, status, &with(""));
    hub.rescan(Source::Disk).await;
    assert_eq!(known(), right("Owner"));
    f.edit(model, &with(""), &with(", label: Kept by"));
    hub.rescan(Source::Disk).await;
    assert_eq!(known(), right("Kept by"));
    f.edit(model, &with(", label: Kept by"), status);
    hub.rescan(Source::Disk).await;
    assert_eq!(known(), wrong);
}

/// <tyr-item id="068160c1-9f02-45b2-99f6-b629373c70c0" type="unittest">
/// A save in a project that the opened one uses names the opened project's links as its files
/// hold them then, not as the server last read them: a link another program wrote a moment
/// before is named, and one it took out is not.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_save_names_the_links_written_a_moment_before() {
    let f = Family::new(1);
    // Opened in the variant, whose items link to the product's.
    let hub = f.serve_from("v1").await;
    let who = Principal::local();
    let retire = async |undo: bool| {
        let args = json!({"item": id(0, 1), "undo": undo});
        let (out, _) = hub
            .run("x/product", "obsolete", args, Source::Web, &who)
            .await;
        out.unwrap()["findings"].to_string()
    };
    let named = |out: &str| out.matches("[link-to-obsolete]: in project 'x/v1'").count();
    let link = format!(
        "<tyr-link type=\"uses\" target=\"{}\" project=\"x/product\"/>\n",
        id(0, 1)
    );
    let before = f.read("v1/a.md");
    assert_eq!(named(&retire(false).await), 1);
    retire(true).await;
    f.write("v1/a.md", &before.replace(&link, ""));
    assert_eq!(named(&retire(false).await), 0);
    retire(true).await;
    // Two of them, none of which the server has read.
    let two = before.replace(&id(0, 2), &id(0, 1));
    f.write("v1/a.md", &two);
    assert_eq!(named(&retire(false).await), 2);
}
