//! The repository's own documentation: its links lead somewhere.

use std::path::{Path, PathBuf};
use tyr_core::markdown::{BlockKind, blocks, link_target};
use tyr_core::refs::heading_anchors;

/// The repository's root.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The repository-relative paths of the Markdown files under `dir`, sorted.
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
    let root = repo();
    let mut out = Vec::new();
    walk(&root, &root.join(dir), &mut out);
    out.sort();
    out
}

/// The documents whose links are checked: README, the changelog, AGENTS.md, the shipped
/// skills and `docs/` (of the agent trials only their README: their findings are notes
/// kept outside the repository).
fn documents() -> Vec<String> {
    let mut out: Vec<String> = ["README.md", "CHANGELOG.md", "AGENTS.md"]
        .map(String::from)
        .into();
    out.extend(markdown_under("skills"));
    out.extend(
        markdown_under("docs")
            .into_iter()
            .filter(|f| !f.starts_with("docs/agent-trials/") || f.ends_with("/README.md")),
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
/// 1-based lines: `[text](address)`, `![alt](address)`, `[label]: address` and
/// `src="address"`.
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
            while let Some(at) = rest.find("src=\"") {
                let after = &rest[at + 5..];
                let end = after.find('"').unwrap_or(after.len());
                out.push((k + 1, after[..end].to_string()));
                rest = &after[end..];
            }
        }
    }
    out
}

/// <tyr-item id="2e641160-225a-4ebc-99db-a729d9d8f34d" type="integrationtest">
/// Every relative link and image in README, the changelog, AGENTS.md, `skills/` and
/// `docs/` leads to a file of the repository, and a link with an anchor to a Markdown
/// file to one of that file's headings, by the core's own link resolution and anchors (a
/// line anchor `#L12` taken as it is). Web addresses are not fetched.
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
