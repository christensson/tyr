//! The model written by `tyr init`.

/// The starter model for a project at `dir`: `vcs: git` when `dir` is in a git repository.
pub fn starter_model(dir: &std::path::Path) -> String {
    match crate::vcs::detect(dir) {
        Some(kind) => {
            STARTER_MODEL.replacen("\nvcs: none\n", &format!("\nvcs: {}\n", kind.name()), 1)
        }
        None => STARTER_MODEL.to_string(),
    }
}

/// Starter model written by `tyr init`.
pub const STARTER_MODEL: &str = r#"# tyr model: defines which items, fields and links this project may contain.
# Everything below this directory is scanned. See `tyr --help`.
name: My project
version: 1

# Version control holding the project, used by `tyr impact` and `tyr log`: git or none.
# tyr itself only reads and writes files; it never commits.
vcs: none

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
#     line_width: 100        # wrap opening tags longer than this, one attribute per line
#                            # (any file type; default: never wrap)

# Reusable field types: string, int, float, bool, enum, pattern.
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
    fields:
      - name: key
        type: req_key
        unique: true         # no two items may share a value; usable wherever an id is
        show: true           # written as a visible <tyr-field> line by `tyr create`
      - name: status
        type: status
  - name: sw_req
    files: [markdown]
    required_words: [shall, should, must]
    fields:
      - name: key
        type: req_key
        unique: true
        show: true
      - name: status
        type: status
      - name: priority
        type: priority
  - name: test
    files: [cpp, py, js, ts, rust]

links:
  - name: refines
    from: [sw_req]
    to: [sys_req]
    direction: up            # up: the target is upstream of the source (default) | down
  - name: verifies
    from: [test]
    to: [sw_req]
    direction: up
    require_incoming: true   # every sw_req needs at least one incoming `verifies` link
"#;
