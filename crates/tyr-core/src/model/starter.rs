//! The model written by `tyr init`.

/// Starter model written by `tyr init`.
pub const STARTER_MODEL: &str = r#"# tyr model: defines which items, fields and links this project may contain.
# Everything below this directory is scanned. See `tyr --help`.
name: My project
version: 1

# File types. Built-in defaults exist for markdown (.md), cpp, py, js, ts and rust;
# list an entry here only to change one or to add a new one.
# files:
#   - name: cpp
#     syntax: cpp            # markdown | cpp | py | js | ts | rust
#     extensions: [.cpp, .cc, .h]
#   - name: markdown
#     tags: hidden           # write plain tags instead of `code spans` that GitLab and
#                            # GitHub show when rendering (default: visible)

# Reusable field types: string, int, float, bool, enum, pattern.
field_types:
  - name: status
    type: enum
    values: [draft, approved, obsolete]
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
    fields:
      - name: key
        type: req_key
        unique: true         # no two items may share a value; usable wherever an id is
        show: true           # written as a visible <tyr-field> line by `tyr create`
      - name: status
        type: status
  - name: sw_req
    files: [markdown]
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
