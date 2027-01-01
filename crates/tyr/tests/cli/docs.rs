//! The repository's own documentation: its links lead somewhere.

use std::path::{Path, PathBuf};
use tyr_core::markdown::{link_target, links};
use tyr_core::refs::heading_anchors;

/// The repository's root.
pub(crate) fn repo() -> PathBuf {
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
                // A build beside the tests adds and removes folders there.
                if p.file_name().is_some_and(|n| n == "target") {
                    continue;
                }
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

/// The notes for coding agents beside a crate: those under `crates`, and xtask's.
fn crate_notes() -> Vec<String> {
    (["crates", "xtask"].into_iter().flat_map(markdown_under))
        .filter(|f| f.ends_with("/AGENTS.md"))
        .collect()
}

/// The documents whose links are checked: README, the changelog, AGENTS.md (the root's,
/// each crate's and xtask's), the shipped skills, `docs/` and each example's README.
fn documents() -> Vec<String> {
    let mut out: Vec<String> = ["README.md", "CHANGELOG.md", "AGENTS.md"]
        .map(String::from)
        .into();
    out.extend(crate_notes());
    out.extend(markdown_under("skills"));
    out.extend(markdown_under("docs"));
    out.extend(
        (markdown_under("examples").into_iter())
            .filter(|f| f.matches('/').count() == 2 && f.ends_with("/README.md")),
    );
    out
}

/// <tyr-item id="2e641160-225a-4ebc-99db-a729d9d8f34d" type="integrationtest">
/// Every relative link and image (`src`, `srcset`) in README, the changelog, each AGENTS.md,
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

/// <tyr-item id="0b7de227-f237-4756-a169-2d43dc6674af" type="integrationtest">
/// The root's AGENTS.md says in its first lines that a crate's is read before that crate is
/// changed, and names each there is, xtask's among them; beside each stands a
/// CLAUDE.md that takes it in.
/// <tyr-link type="verifies" target="faed23c0-f1d3-4930-a789-edc328865630"></tyr-link>
/// </tyr-item>
#[test]
fn the_notes_of_each_crate_are_named_first() {
    let read = |f: &str| std::fs::read_to_string(repo().join(f)).unwrap_or_default();
    let crates = crate_notes();
    assert_eq!(crates.len(), 5, "{crates:?}");
    let root = read("AGENTS.md");
    let first = root.split("\n\n").nth(1).unwrap();
    assert!(first.starts_with("**Before you change a crate, read its `AGENTS.md`:**"));
    for f in &crates {
        assert!(first.contains(&format!("`{f}`")), "{f}: {first}");
    }
    for dir in crates
        .iter()
        .map(|f| f.trim_end_matches("AGENTS.md"))
        .chain([""])
    {
        assert_eq!(read(&format!("{dir}CLAUDE.md")), "@AGENTS.md\n", "{dir}");
    }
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

/// <tyr-item id="938979f0-845f-4d7d-8951-432edccc1c6d" type="integrationtest">
/// The table "Known limits of tyr" in `docs/compliance-guide.md` answers each known issue that
/// is open, once and in the order of `docs/known-issues.md`, and none that is fixed or gone.
/// <tyr-link type="verifies" target="5a329f26-be7f-4500-bfe6-656ca9917729"></tyr-link>
/// </tyr-item>
#[test]
fn compliance_guide_answers_each_open_known_issue() {
    let root = repo();
    let index = std::fs::read_to_string(root.join("validation/index.json")).unwrap();
    let index: serde_json::Value = serde_json::from_str(&index).unwrap();
    let open: Vec<&str> = (index["known_issues"].as_array().unwrap().iter())
        .filter(|k| k.get("fixed_in").is_none())
        .map(|k| k["key"].as_str().unwrap())
        .collect();
    assert!(!open.is_empty());
    let guide = std::fs::read_to_string(root.join("docs/compliance-guide.md")).unwrap();
    let answered: Vec<&str> = (guide.lines())
        .filter_map(|l| l.strip_prefix("| KI-"))
        .map(|l| l.split(':').next().unwrap())
        .collect();
    let open: Vec<&str> = open.iter().map(|k| &k["KI-".len()..]).collect();
    assert_eq!(
        answered, open,
        "docs/compliance-guide.md, Known limits of tyr"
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

/// A sample of the documentation: the example it was taken from, its command and the lines
/// it shows, `…` alone on a line for any number of lines left out.
struct Sample {
    at: String,
    example: String,
    command: String,
    shows: Vec<String>,
}

/// The samples of the Markdown file `doc` marked `<!-- sample: EXAMPLE -->` above their
/// block, a blank line between, whose lines `$ COMMAND` each start one; a part of an output has its command in
/// the mark (`<!-- sample: EXAMPLE: COMMAND -->`).
fn samples(doc: &str, text: &str) -> Vec<Sample> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(mark) = (line.trim().strip_prefix("<!-- sample: "))
            .map(|m| m.strip_suffix(" -->").expect("a mark on one line"))
        else {
            continue;
        };
        let at = format!("{doc}:{}", i + 1);
        let fence = lines.get(i + 2).copied().unwrap_or_default();
        let indent = fence.len() - fence.trim_start().len();
        assert!(
            fence.trim().starts_with("```"),
            "{at}: no block after a blank line"
        );
        let (example, command) = match mark.split_once(": ") {
            Some((example, command)) => (example, Some(command)),
            None => (mark, None),
        };
        let sample = |command: &str| Sample {
            at: at.clone(),
            example: example.into(),
            command: command.into(),
            shows: Vec::new(),
        };
        let mut found: Vec<Sample> = command.map(sample).into_iter().collect();
        for l in lines[i + 3..].iter().take_while(|l| l.trim() != "```") {
            let l = l.get(indent..).unwrap_or_default().trim_end();
            match l.strip_prefix("$ ") {
                Some(c) => found.push(sample(c)),
                None => (found.last_mut())
                    .unwrap_or_else(|| panic!("{at}: no command"))
                    .shows
                    .push(l.into()),
            }
        }
        out.extend(found);
    }
    out
}

/// Whether the sample's line `shown` is `printed`, each `…` in it standing for any text.
fn is_line(shown: &str, printed: &str) -> bool {
    let mut parts = shown.split('…');
    let Some(mut rest) = printed.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(end) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(end)
}

/// The first line of `shows` that `printed` does not have where the sample says it stands.
fn not_printed<'a>(shows: &'a [String], printed: &[&str]) -> Option<&'a str> {
    let mut at = 0;
    let mut anywhere = false;
    for part in shows.split_inclusive(|l| l.trim() == "…") {
        let (lines, cut) = match part.split_last() {
            Some((last, rest)) if last.trim() == "…" => (rest, true),
            _ => (part, false),
        };
        let fits = |from: usize| {
            let theirs = printed.get(from..).unwrap_or_default();
            lines.len() <= theirs.len()
                && (lines.iter().zip(theirs)).all(|(a, b)| is_line(a, b))
                && (cut || lines.len() == theirs.len())
        };
        let last = if anywhere { printed.len() } else { at };
        let Some(from) = (at..=last).find(|from| fits(*from)) else {
            let missing = lines
                .iter()
                .find(|l| !printed.iter().any(|p| is_line(l, p)));
            return missing.or(lines.first()).map(String::as_str);
        };
        at = from + lines.len();
        anywhere = cut;
    }
    None
}

/// <tyr-item id="613c054f-d6e9-4c32-8400-255d193531ca" type="integrationtest">
/// Every sample of README and the user guide that is marked with one of the examples shows what
/// its command prints there, line for line, with a `…` where lines or a part of one are left
/// out; a line left out without one, or that the command does not print, is found.
/// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
/// </tyr-item>
#[test]
fn guide_samples_are_what_the_commands_print() {
    let own = |l: &[&str]| l.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    let printed = ["a", "b", "c", "d"];
    assert!(is_line("a … c … e", "a b c d e") && !is_line("a … c", "a b c d"));
    for good in [
        &["a", "b", "c", "d"][..],
        &["a", "…", "d"],
        &["…", "c", "…"],
    ] {
        assert_eq!(not_printed(&own(good), &printed), None, "{good:?}");
    }
    for bad in [
        &["a", "c", "d"][..],
        &["a", "b", "c"],
        &["b", "…"],
        &["…", "x"],
    ] {
        assert!(not_printed(&own(bad), &printed).is_some(), "{bad:?}");
    }

    let mut wrong = Vec::new();
    let mut count = 0;
    let mut docs = markdown_under("docs/guide");
    docs.push("README.md".into());
    for doc in docs {
        let text = std::fs::read_to_string(repo().join(&doc)).unwrap();
        for s in samples(&doc, &text) {
            count += 1;
            let ex = match s.example.as_str() {
                "brake" => crate::common::examples(&["brake", "brake-customer-reqs"]),
                name => crate::common::examples(&[name]),
            };
            // As in a clone: in a repository, whose commit is not the one the runs name.
            if !(crate::git(ex.path(), &["init", "-q"])
                && crate::git(ex.path(), &["add", "-A"])
                && crate::git(ex.path(), &["commit", "-qm", "base"]))
            {
                eprintln!("skipped: git cannot make a repository here");
                return;
            }
            let words: Vec<String> = (s.command.split('\''))
                .enumerate()
                .flat_map(|(i, part)| match i % 2 {
                    0 => part.split_whitespace().map(String::from).collect(),
                    _ => vec![part.to_string()],
                })
                .collect();
            let args: Vec<&str> = words.iter().map(String::as_str).collect();
            assert_eq!(args[0], "tyr", "{}: {}", s.at, s.command);
            let out = crate::common::tyr(ex.path(), &args[1..]);
            let printed: Vec<&str> = out.stdout.trim_end().lines().map(str::trim_end).collect();
            let end = s
                .shows
                .iter()
                .rposition(|l| !l.is_empty())
                .map_or(0, |n| n + 1);
            if let Some(line) = not_printed(&s.shows[..end], &printed) {
                wrong.push(format!(
                    "{}: `{}` in examples/{} does not print this, or not there: {line}\n{}{}",
                    s.at, s.command, s.example, out.stdout, out.stderr
                ));
            }
        }
    }
    assert!(count >= 5, "only {count} marked samples found");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
