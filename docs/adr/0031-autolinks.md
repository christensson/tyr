# ADR 0031: Autolinks

Status: accepted (2026-12).

## Context

Requirements mention items that other tools keep: a bug `BUG-42` in the issue tracker, a
page of the wiki, a change request. Read in tyr, such a mention is plain text: to follow it
one copies the number into the other tool. Code hosts and issue trackers turn such
mentions into links by a rule per project (GitHub's "autolink references"). tyr's own
mentions of its items are references (ADR 0015), which tyr writes and keeps current; a
mention of another tool's item has nothing tyr could keep current, only an address to
compute.

## Decision

- **Rules in the model.** `autolinks:` in `tyr-model.yaml` holds rules, each a `name`, a
  regular expression `match` (the `regex` crate, in the browser one of its engines with the
  same matches, `tyr-regex`, ADR 0020: linear time; a compiled size limit) and a `url` template, optionally a `text` template for what the link shows (default: the
  match). Templates use the `regex` crate's syntax, `$1`, `${1}`, `$name`, `${name}`,
  `$0` and `$$`; `$1a` names the group `1a`, and is refused with `${1}a` to write instead.
- **Which rules apply.** An item type and a `text` or `markdown` field may name the rules
  that apply to it, `autolinks: [tracker, wiki]`, in order of precedence, or none with
  `[]`. Without a list, every rule applies to an item's text, its `markdown` fields and a
  document's prose, and none to a `text` field (plain text is not rendered, so linking it
  is asked for). A list on a field of one line (`string`, `pattern`, …) is refused: such
  values show in rows and tables, where a link would fight the row's click. The rules of
  the project that holds the text apply, also when an external project's item is shown;
  the web UI reads only its own project's rules, so it shows another project's items and
  document parts as written.
- **Shown, never written.** Autolinks are made where a front end renders text for reading:
  `refs::display_in` and friends (the TUI's text pane, Document, the reader; `tyr show`
  rendered; the items' text in `tyr doc FILE`), and the web UI's reading views from the model's JSON
  (`ModelLinks`). Files, `--plain`, piped output, JSON, MCP, diffs, fingerprints and
  `check` see the text as written. The web UI's editors render without them, so that
  saving unchanged text writes the same bytes.
- **Only in prose.** A match is left as written in code (fenced, indented, spans), math,
  links and their addresses, bare addresses, link reference definitions, footnotes, HTML
  comments and tags, and tyr's reference, query, list and table tags; when it starts or
  ends inside a word (as GitHub's), a hyphen between letters or digits joining one: an
  id like another tool's `12-BUG-345`, `FEAT-12-BUG-345` or `BUG-345-V2` holds no
  `BUG-345`, while `- BUG-1`, `(BUG-1)`, `BUG-1/BUG-2`, `BUG-1.` and `BUG-1 - done` link
  (`.` and `/` never join); when it holds a line break or `|`; and never when it is an
  item's key, unique value or id, or text inside one (the item's own mention wins): a
  value of a unique field, an id or a short id (8 hex digits or more that one id starts
  with, ADR 0010) of the text's project or one its model lists (SW-PROJ-15), asked of the match and of the id-like run of
  letters, digits, `-` and `_` around it (`REF-24` in the key `SW-REF-24`). One function,
  `autolink::names_an_item`, says it for every front end; the web UI feeds it its index
  (keys, the rows' other unique values, ids) and the names of the served projects the model lists, read
  once per revision of each. A longer match that holds a key as a part (`42-AB-12`
  where `AB-12` is a key) is another tool's id and is linked. Of overlapping matches the
  leftmost wins, at the same place the rule listed first; a rule for the longer id
  (`\d+-BUG-\d+`) links it whole.
- **Safe addresses.** The url must start, written out, with `http://` or `https://` and a
  host, before any group; its written parts may hold no blank, control character, quote,
  parenthesis, angle bracket, backtick or backslash. A group's value is percent-encoded
  (every byte but letters, digits and `-._~`), so text cannot change the scheme or host,
  end the address, or carry an escape to a terminal. The web UI escapes the address and
  text and opens links in a new tab with `rel="noreferrer"`; `tyr show` writes no OSC 8
  hyperlink whose address holds a control character.
- **Fast.** The rules are compiled once with the model; one `RegexSet` pass tells which
  rules match a text at all, so a text that mentions nothing costs one scan. 5000 item
  texts with three rules take a few milliseconds in a release build (a unit test).
- **`u` opens them.** The TUI's `u` offers the focused item's autolinks beside its url
  fields and references; the web UI's links are clicked.

Rejected alternatives:

- `{1}` templates: they clash with the `{…}` holes of derived fields (ADR 0026).
- Writing the links into the files (`check --fix`): the text would change for a view, and
  an address that changes (a tracker moved) would rewrite every file.
- A span API per renderer: the TUI, `tyr show` and the web UI render Markdown already;
  turning matches into Markdown links before rendering reuses their links (only plain
  `text` fields take spans).
- The home project's rules on external items: another project's text means what its own
  model says.
- Other schemes (`mailto:`, custom): http and https only, so that opening a link never runs
  anything but a web page.
- A `boundary:` per rule (what may stand before and after a match): new syntax for a
  default that should simply be right; the hyphen rule is that default.
- A named group `link` that limits what is linked of a match (so that a rule may look
  at what stands around it): opt-in and general, deferred until a case needs it.
- The longest match at the same place: it does not help a short id inside a longer one
  starting earlier, and contradicts the rule order deciding at one place.
- Resolved links in JSON or MCP: an agent reads the rule in `tyr model` and the text as
  written; added later if asked for.

## Consequences

- A model with `autolinks:` is refused by older tyr (unknown key).
- A rule that matches a project's own keys is harmless: known keys and ids, and text
  inside them, are skipped, but a specific prefix (`BUG-`) is better than a generic
  `[A-Z]+-\d+`.
- A hyphen-joined suffix or range loses its link: `BUG-7-fix` and `BUG-12-15` are left
  as written.
- Skipping names costs a hash lookup or two and one binary search per match the
  expressions found; the web UI reads one `model` and one `list` per other served
  project and revision, only while the project shown has autolinks.
- Plain-text views show mentions as written; only rendered views link them.
