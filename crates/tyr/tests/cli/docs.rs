//! The repository's own documentation: its links lead somewhere.

use std::path::{Path, PathBuf};
use tyr_core::markdown::{BlockKind, blocks, link_target};
use tyr_core::refs::heading_anchors;

/// The repository's root.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The repository-relative paths of the files git tracks, or `None` where git cannot say
/// (no git, a copy without its history).
fn tracked() -> Option<std::collections::HashSet<String>> {
    let out = tyr_core::vcs::command_outside_repository("git")
        .args(["ls-files", "-z"])
        .current_dir(repo())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let files = String::from_utf8(out.stdout).ok()?;
    Some(
        files
            .split('\0')
            .filter(|f| !f.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// The repository-relative paths of the Markdown files under `dir`, sorted: those git
/// tracks, so that a file of notes not added (such as an agent trial's findings) is no
/// document of the repository; every one where git cannot say.
fn markdown_under(dir: &str) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                let rel = p.strip_prefix(root).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    static TRACKED: std::sync::LazyLock<Option<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(tracked);
    let root = repo();
    let mut out = Vec::new();
    walk(&root, &root.join(dir), &mut out);
    if let Some(tracked) = TRACKED.as_ref() {
        out.retain(|f| tracked.contains(f));
    }
    out.sort();
    out
}

/// The documents whose links are checked: README, the changelog, AGENTS.md, the shipped
/// skills, `docs/` and each example's README.
fn documents() -> Vec<String> {
    let mut out: Vec<String> = ["README.md", "CHANGELOG.md", "AGENTS.md"]
        .map(String::from)
        .into();
    out.extend(markdown_under("skills"));
    out.extend(markdown_under("docs"));
    out.extend(
        (markdown_under("examples").into_iter())
            .filter(|f| f.matches('/').count() == 2 && f.ends_with("/README.md")),
    );
    out
}

/// `line` with its code spans blanked out.
fn without_code_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('`') {
        out.push_str(&rest[..at]);
        let ticks = rest[at..].len() - rest[at..].trim_start_matches('`').len();
        let run = &rest[at..at + ticks];
        let after = &rest[at + ticks..];
        match after.find(run) {
            Some(end) => rest = &after[end + ticks..],
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The addresses of the links and images of a Markdown text outside code, with their
/// 1-based lines: `[text](address)`, `![alt](address)`, `[label]: address`,
/// `src="address"` and `srcset="address"` (one address).
fn links(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for b in blocks(text) {
        if b.kind == BlockKind::Code {
            continue;
        }
        let mut in_fence = false;
        for k in b.lines.clone() {
            // A list or quote may hold a fence of its own.
            if tyr_core::markdown::fence(lines[k].trim_start_matches(['>', ' '])).is_some() {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let line = without_code_spans(lines[k]);
            let mut rest = line.as_str();
            while let Some(at) = rest.find("](") {
                let after = &rest[at + 2..];
                let end = after.find([')', ' ']).unwrap_or(after.len());
                out.push((k + 1, after[..end].to_string()));
                rest = &after[end..];
            }
            let t = line.trim_start();
            if t.starts_with('[')
                && let Some((_, def)) = t.split_once("]: ")
            {
                out.push((k + 1, def.split_whitespace().next().unwrap_or("").into()));
            }
            let mut rest = line.as_str();
            let attribute = |r: &str| {
                [r.find("src=\""), r.find("srcset=\"")]
                    .into_iter()
                    .flatten()
                    .min()
            };
            while let Some(at) = attribute(rest) {
                let after = &rest[at..];
                let after = &after[after.find('"').unwrap() + 1..];
                let end = after.find('"').unwrap_or(after.len());
                out.push((k + 1, after[..end].to_string()));
                rest = &after[end..];
            }
        }
    }
    out
}

/// <tyr-item id="2e641160-225a-4ebc-99db-a729d9d8f34d" type="integrationtest">
/// Every relative link and image (`src`, `srcset`) in README, the changelog, AGENTS.md,
/// `skills/` and `docs/` leads to a file of the repository, and a link with an anchor to a
/// Markdown file to one of that file's headings, by the core's own link resolution and
/// anchors (a line anchor `#L12` taken as it is). Web addresses are not fetched.
/// <tyr-link type="verifies" target="faed23c0-f1d3-4930-a789-edc328865630"></tyr-link>
/// </tyr-item>
#[test]
fn documentation_links_resolve() {
    let root = repo();
    let mut broken = Vec::new();
    let mut count = 0;
    for doc in documents() {
        let text = std::fs::read_to_string(root.join(&doc)).unwrap();
        for (line, url) in links(&text) {
            let Some((file, anchor)) = link_target(&doc, &url) else {
                // A web address, another scheme or an absolute path is not checked; a
                // relative path that leaves the repository leads nowhere.
                let path = url.split(['#', '?']).next().unwrap_or_default();
                let scheme = path.find(':').is_some_and(|c| !path[..c].contains('/'));
                if !scheme && !path.starts_with(['/', '\\']) {
                    broken.push(format!("{doc}:{line}: {url}: leaves the repository"));
                }
                continue;
            };
            count += 1;
            let target = root.join(&file);
            if !target.exists() {
                broken.push(format!("{doc}:{line}: {url}: no file {file}"));
                continue;
            }
            let Some(anchor) = anchor else { continue };
            let line_anchor = anchor.strip_prefix('L').is_some_and(|n| {
                let n = n.split_once("-L").map_or(n, |(a, _)| a);
                !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
            });
            if line_anchor || !file.ends_with(".md") {
                continue;
            }
            let theirs = std::fs::read_to_string(&target).unwrap();
            let anchors = heading_anchors(&theirs, Default::default());
            if !anchors.iter().any(|(_, a)| a == anchor) {
                broken.push(format!(
                    "{doc}:{line}: {url}: no heading #{anchor} in {file}"
                ));
            }
        }
    }
    assert!(count > 100, "only {count} relative links found");
    assert!(broken.is_empty(), "broken links:\n{}", broken.join("\n"));
}

/// The repository-relative files the links of `section` of the Markdown file `doc` lead to.
fn linked_from(doc: &str, section: &str) -> std::collections::BTreeSet<String> {
    (links(section).into_iter())
        .filter_map(|(_, url)| link_target(doc, &url).map(|(file, _)| file))
        .collect()
}

/// <tyr-item id="a8ea62a4-779a-4f69-9ec3-1796bab24d5f" type="integrationtest">
/// README's Documentation section links every document in `docs/`, `docs/guide/` and
/// `docs/plans/`, the index of the decisions and the agent trials' README; the user guide's
/// index links every chapter.
/// <tyr-link type="verifies" target="faed23c0-f1d3-4930-a789-edc328865630"></tyr-link>
/// </tyr-item>
#[test]
fn readme_links_every_document() {
    let root = repo();
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let start = readme
        .find("\n## Documentation\n")
        .expect("README: ## Documentation");
    let section = &readme[start + 1..];
    let section = &section[..section.find("\n## ").unwrap_or(section.len())];
    let linked = linked_from("README.md", section);
    let in_dir = |dir: &str| -> Vec<String> {
        (markdown_under(dir).into_iter())
            .filter(|f| f[dir.len() + 1..].matches('/').count() == 0)
            .collect()
    };
    let mut wanted = in_dir("docs");
    wanted.extend(in_dir("docs/guide"));
    wanted.extend(in_dir("docs/plans"));
    wanted.extend(["docs/adr/README.md", "docs/agent-trials/README.md"].map(String::from));
    let missing: Vec<&String> = wanted.iter().filter(|f| !linked.contains(*f)).collect();
    assert!(
        missing.is_empty(),
        "README's Documentation section links no {missing:?}: add a line for each"
    );
    let index = std::fs::read_to_string(root.join("docs/guide/README.md")).unwrap();
    let linked = linked_from("docs/guide/README.md", &index);
    let missing: Vec<String> = (in_dir("docs/guide").into_iter())
        .filter(|f| f != "docs/guide/README.md" && !linked.contains(f))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/guide/README.md links no {missing:?}: add a line for each chapter"
    );
}

/// The markers around the generated list of `docs/adr/README.md`.
const ADR_START: &str =
    "<!-- The list is generated: `TYR_BLESS=1 cargo test -p tyr --test cli adr_index` -->\n";
const ADR_END: &str = "<!-- End of the generated list -->\n";

/// <tyr-item id="9ab31a25-2e5b-464b-a9b8-5d0cdc729719" type="integrationtest">
/// The index of the decisions, `docs/adr/README.md`, lists every decision in `docs/adr/` by
/// number and title, as its first line gives them, in order, and nothing else between its
/// markers (`TYR_BLESS=1` writes the list again).
/// <tyr-link type="verifies" target="faed23c0-f1d3-4930-a789-edc328865630"></tyr-link>
/// </tyr-item>
#[test]
fn adr_index_lists_every_adr() {
    let root = repo();
    let mut list = String::new();
    for file in markdown_under("docs/adr") {
        let name = &file["docs/adr/".len()..];
        if !name.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let text = std::fs::read_to_string(root.join(&file)).unwrap();
        let first = text.lines().next().unwrap_or_default();
        let (number, title) = (first.strip_prefix("# ADR "))
            .and_then(|r| r.split_once(": "))
            .unwrap_or_else(|| panic!("{file}: the first line is not `# ADR NNNN: Title`"));
        list.push_str(&format!("- [{number}: {title}]({name})\n"));
    }
    let path = root.join("docs/adr/README.md");
    let index = std::fs::read_to_string(&path).unwrap();
    let start = index
        .find(ADR_START)
        .expect("docs/adr/README.md: the list's start")
        + ADR_START.len();
    let end = start
        + index[start..]
            .find(ADR_END)
            .expect("docs/adr/README.md: the list's end");
    let written = format!("\n{list}\n");
    if std::env::var_os("TYR_BLESS").is_some() {
        std::fs::write(
            &path,
            format!("{}{written}{}", &index[..start], &index[end..]),
        )
        .unwrap();
        return;
    }
    assert_eq!(
        &index[start..end],
        written,
        "docs/adr/README.md lists other decisions than docs/adr/ holds: \
         TYR_BLESS=1 cargo test -p tyr --test cli adr_index writes the list again"
    );
}

/// <tyr-item id="26ab379c-8b1e-40a4-a0d6-1a7802607cdd" type="integrationtest">
/// The whole-model example of `docs/guide/model.md`, its first YAML block that starts with
/// `name:`, is a valid model: `tyr model` reads it, with the template it names beside it.
/// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
/// </tyr-item>
#[test]
fn guide_model_loads() {
    let guide = std::fs::read_to_string(repo().join("docs/guide/model.md"))
        .unwrap()
        .replace("\r\n", "\n");
    let model = (guide.split("\n```yaml\n").skip(1))
        .filter_map(|b| b.split("\n```").next())
        .find(|b| b.starts_with("name:"))
        .expect("a whole model in the guide");
    let dir = tempfile::tempdir().unwrap();
    let dir = crate::common::real_path(dir.path());
    std::fs::write(dir.join("tyr-model.yaml"), format!("{model}\n")).unwrap();
    std::fs::create_dir(dir.join("templates")).unwrap();
    std::fs::write(dir.join("templates/sw_req.md.j2"), "### {{ title }}\n").unwrap();
    let out = crate::common::tyr(&dir, &["model"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
}
