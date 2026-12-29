//! The model written by `tyr init`.

/// The starter model for a project at `dir`: `vcs: git` when `dir` is in a git repository.
pub fn starter_model(dir: &std::path::Path, id: Option<&str>) -> String {
    let mut text = match crate::vcs::detect(dir) {
        Some(kind) => {
            STARTER_MODEL.replacen("\nvcs: none\n", &format!("\nvcs: {}\n", kind.name()), 1)
        }
        None => STARTER_MODEL.to_string(),
    };
    // Propose the directory's name as the project id.
    let name = std::path::absolute(dir)
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()));
    if let Some(id) = id
        .map(str::to_string)
        .or_else(|| name.as_deref().and_then(super::project_id_from))
    {
        text = text.replacen("\nid: my-project\n", &format!("\nid: {id}\n"), 1);
    }
    text
}

/// Starter model written by `tyr init`.
pub const STARTER_MODEL: &str = r#"# tyr model: defines which items, fields and links this project may contain.
# Everything below this directory is scanned. See `tyr --help`.
name: My project
version: 1

# The id other tyr projects use to refer to this one (parts joined by '/', e.g.
# my-org/my-project). List the projects this one links into under `externals`; `path` is
# for a project in the same repository, otherwise see `tyr projects --help`.
id: my-project
# externals:
#   - id: my-org/customer-reqs
#     path: ../customer-reqs

# Version control holding the project: git or none. `tyr log`, `diff`, `impact` and
# `report` with --base or --since need git.
# tyr itself only reads and writes files; it never commits.
vcs: none

# `tyr check` warns about links and pictures that lead nowhere: those written in Markdown
# files that hold items, not in other files. Leave the line out to not look for them.
broken_links: warn

# File types. Built-in defaults exist for markdown (.md) and many languages (cpp, c, py,
# js, ts, rust, java, go, csharp, kotlin, swift, shell, yaml, toml, sql, lua); list an
# entry here only to change one or to add a new one (see `tyr model`).
# files:
#   - name: cpp
#     syntax: cpp
#     extensions: [.cpp, .cc, .h]
#     comment: "///"         # comment style of new items (default: as in the file, else //)
#   - name: markdown
#     tags: hidden           # write plain tags, hidden when GitLab and GitHub render the
#                            # file (default: fenced, in ```xml tyr blocks they show)
#     line_width: 100        # wrap opening tags longer than this, one attribute per line,
#                            # and fit tables in comments (any file type; default: the
#                            # model's line_width, else never wrap)

# Reusable field types: string, int, float, bool, enum, pattern; url is a web address with
# a title; text and markdown hold several lines.
field_types:
  - name: status
    type: enum
    values: [draft, approved]   # retire items with `tyr obsolete`, not with a status
  - name: priority
    type: int
    min: 1
    max: 5
  - name: req_key
    type: pattern
    regex: 'REQ-[A-Z]+-\d+'

items:
  - name: sys_req
    files: [markdown]
    # paths: [requirements/system/**]      # optional: where this item type may live
    # template: templates/sys_req.md.j2    # optional: MiniJinja template for `tyr create`
    required_words: [shall, should, must]  # `tyr check --strict` wants one in the text
    forbidden_words: [easily, quickly, user-friendly, as appropriate, etc]  # and none of these
    # required_paragraphs: ["Acceptance:"]  # a paragraph starting so: the acceptance criterion
    # one_requirement: true                 # one sentence with a required word: one need per item
    fields:
      - name: key
        type: req_key
        required: true       # false: an item may go without, and is then named by its id
        unique: true         # no two items may share a value; usable wherever an id is
        show: true           # written as a visible <tyr-field> line by `tyr create`
      - name: status
        type: status
        # suspect: false     # with reviewed links: a change here does not make them suspect
      # - name: rationale
      #   type: markdown     # several lines, formatted; written below the item's text
  - name: sw_req
    files: [markdown]
    required_words: [shall, should, must]
    fields:
      - name: key
        type: req_key
        required: true
        unique: true
        show: true
      - name: status
        type: status
      - name: priority
        type: priority
      # - name: label        # computed from the item's other fields, never written; a
      #   derive: '{key} P{priority}'  # document's fields are doc.NAME (see `tyr model --schema`)
  - name: test
    files: [cpp, py, js, ts, rust]
    # test_function: true    # `tyr check` warns of one that stands at no test function any more

links:
  - name: refines
    from: [sw_req]
    to: [sys_req]
    direction: up            # up: the target is upstream of the source (default) | down
    # review: true           # opt-in: each link records what its target was when reviewed;
                             # `tyr check` flags it once the target changes (`tyr review`)
  - name: verifies
    from: [test]
    to: [sw_req]
    direction: up
    require_incoming: true   # every sw_req needs at least one incoming `verifies` link

# How the Document perspective (`2`) shows items: which fields, and where. A document picks
# a layout with `<tyr-doc tyr-layout="…"/>`; otherwise the first whose paths match it applies,
# else the key on the left and the status on the right.
# layouts:
#   - name: spec
#     paths: [requirements/**]   # optional: the default for documents here
#     items:                     # by item type; "*" for any other
#       sw_req:
#         left: [key]            # left margin, first line
#         right: [status]        # right edge, first line
#         before: [id]           # a line above the text; besides fields: key, id, type, file, line
#         after: [priority]      # a line below the text
#       "*": {left: [key]}

# Fields of documents (built-in type tyr-doc, with name, key and dir built in), written in
# the document's tag: <tyr-doc owner="ana"/>, set with `tyr set FILE owner=ana`.
# documents:
#   fields:
#     - {name: owner, type: string}
#   paths: [requirements/**]     # optional: where required fields are checked

# How tyr's views show field names and the values of enum and bool fields: `latency_ms`,
# `latencyMs` and `latency-ms` read "Latency ms". Files, JSON and queries keep them as
# written. Styles: sentence, title, lower, off. A field's `label: "Latency (ms)"` and a
# field type's `display: title` and `labels: {in_review: Under review}` win.
# display:
#   names: sentence          # the default
#   values: sentence         # default off: values as written
#   words: [ASIL, EU]        # spelled so wherever they appear (ID and URL built in)

# Mentions of another tool's items shown as links where tyr renders text (item texts,
# markdown fields, documents); the files keep the text as written. $1 is the match's
# first group. An item type or a text or markdown field picks rules with `autolinks: [bug]`
# (`[]` for none); by default every rule applies to texts and markdown fields.
# autolinks:
#   - name: bug
#     match: 'BUG-(\d+)'
#     url: https://issues.example.com/browse/BUG-$1
"#;
