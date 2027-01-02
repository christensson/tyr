# tyr-core: notes for coding agents

The core, without a user interface. The root's `AGENTS.md` comes first: principles, what every
change needs, common pitfalls.

## Map
- `src`: `api/` (Workspace, `ops.rs` registry, one file per operation; named
  otherwise: `downstream.rs` what a new item downstream most likely is, in order, for both
  UIs (`ops/downstream`), and the files it may go in (`ops/files`); `edited.rs` what an edit in the user's editor changed;
  `still_decided.rs` what a write leaves decided though its content changed, for every front end;
  `left.rs` what is left of a write's findings after `check --fix`;
  `history.rs` log and impact (`history/item.rs` an item's commits, `history/whose.rs` the other projects a commit changed, `history/gone.rs` of one that is gone,
  by its id; `history/pair.rs` which of two items with one id is which in the other version; `history/next.rs` where a log stopped; `history/document.rs` documents whose own
  fields changed; `history/reach.rs` what a change
  reaches; `history/then.rs` what an item was called in the versions compared, for the ends of links (`Names::at_head`: the items of a version read whole, nothing of today); `history/outside.rs` the files with items or events that changed in what no item holds (`outside/holds.rs`: which hold any); `history/recorded.rs` the commit that recorded a link's review and what of its item changed since), `document.rs` doc and edit_doc (`document/parts.rs` a long one in parts, `from_line`), `reference.rs` ref, `moving.rs` move, `delete.rs` delete (`look`: what a delete would do, for both UIs'
  question, `ops/deleting`; ADR 0062), `link/pointing.rs` links pointed at
  another item (`link --instead-of`, ADR 0064), `link/asking.rs` which links some items have and
  what pointing or removing them would do, in words and with the call, for both UIs (`ops/links`), `chapter.rs` a chapter's move and the look before it
  (`ops/chapter`; `chapter/links.rs` the ordinary links a changed heading loses, and which of
  them are not mended yet, `ops/still_lost`);
  `create/key.rs` the key a new item is offered, for every front end; `create/prose.rs` items of a document's text,
  `create/prose/plan.rs` what becomes of each chosen block and the numbers of the text (ADR 0039); `create/like.rs` what an
  item like another takes of it, and why not the rest (`taken`, for every front end; ADR 0064; `like/look.rs` what the UIs show
  before it, `ops/like`, and say after; `like/split.rs` a
  piece of its text split off: `find` what may be cut, `edit/cutting.rs` the cut in the file; `like/pieces.rs` a text cut into pieces and
  dealt out, also run by the browser; `split.rs` that and the links written in one, for the UIs, `split/form.rs` the form both UIs
  hold: its answers, words and arguments, `split/own.rs` the item's own links: which part keeps each, and the reviews they lose, `split/undo.rs` a split taken back, kept in the process only); `set/keys.rs` what a
  new key rewrites (ADR 0015);
  `merge.rs` what a merge did not keep of its branches, for `diff --commit`, `check` and both UIs
  (`merge/joined.rs`: what it joined, a yes beside a content it was not given for)
  (`Watching` asks git once for all projects of a repository; ADR 0068);
  `diff/narrow.rs` a diff by a query, asked of both versions read whole, and what it leaves out
  (ADR 0066), `diff/beside.rs` what one limited to parts leaves out, and its words, `diff/stood.rs` in which item a new item's text stood before;
  `scope.rs` paths, `delta.rs` snapshot differences, `activity.rs`
  the activity both UIs keep, `current.rs` Current (the focused item's trace, its rows for
  both UIs), `events.rs` `tyr events` (`events/tables.rs` its tables of counts), `report.rs` `tyr report`
  (`report/columns.rs` the fields of `--field` beside gaps and results,
  `report/weakened.rs` what a change of the model makes weaker, `report/same_finding.rs` which finding of two versions is the same: items by id, never by key, and with what it stands at, since few messages tell two faults at one item apart: a new code whose message does not needs a row in its test `another_fault_of_the_same_words_is_new`, `report/why.rs` why a link was reviewed again: which of its ends changed, and the reviews that stand though their item did, `report/decided.rs` what became of the items decided at the base), `find.rs` the items a
  web picker offers, here and in listed projects (`ops/find`, ranked by `fuzzy.rs`, as the
  TUI's `/`), `review/kept.rs` what a running front end remembers of reviewed versions, `review/narrow.rs` what a
  long list of links can be narrowed to, for both UIs; `from_text.rs` what diffs say of an item made from a
  document's text, `check.rs` `Checked`, a snapshot's check computed once
  (`check/fix.rs` what `--fix` writes, step by step; `check/shown.rs` what the UIs' Check shows: also what only `--strict` finds, `ops/shown`);
  `used.rs` what `obsolete` and `delete` say of those projects' links;
  `projects/opener.rs` what the model of the project that opened this one says of it now, asked before a write (ADR 0013);
  `images.rs` the images a text names: which file, its size, its bytes, and all that is refused
  (`ops/images`, `GET …/images/FILE`; ADR 0020 "Images");
  `src/events.rs` the tags of a run's files (`src/events/misspelt.rs` those meant to be one and not read), `api/events/` parts of `api/events.rs`: `runs.rs` the runs a result is expected in (`expect_each`, ADR
  0055), `scope.rs` `out_of_scope`, `through.rs` items, `outdated.rs` (ADR 0054), `reworded.rs` the items its note about uncommitted changes names, `apart.rs` what differs from the commit of a run (ADR 0055), `unnamed.rs` the other projects a run rests on: not the version, not read, not there, `shared.rs` two items with one id, `open.rs` what a run leaves open, one list for every front end;
  `shared.rs` one copy of each project in a server: `Shared`, `Round` (ADR 0056);
  `still.rs` where a project is opened (`At`: upwards for a command, its own folder for a refresh
  and an external) and whether it is still there (`Error::gone`; ADR 0020): what keeps running or
  runs in an external never looks for its model with `Model::find` or `discover`;
  `kept.rs` the items of a folder that went, held until they are back or let go, and as one file
  (`Held`; ADR 0020);
  `known_gaps.rs` how many gaps are accepted and why, in words for every front end, and `tyr known-gaps`
  (`Operation::by_people`: no MCP tool, no UI writes the list);
  `coverage/doubts.rs` why full numbers may promise too much, one list for `coverage --strict`, `info`,
  `report` and both UIs;
  `how_far.rs` how far a project is, in lines for every front end, each number with the place that
  lists it (ADR 0063; `how_far/counted.rs` the rows of Results that a number of a run counts;
  `how_far/using.rs` a project in one row, for the page of one it uses; `model/done.rs` which values mean done and which fields count);
  `version.rs` a project at a revision (`version/whole.rs` one judged in place of the working
  tree, `--head` of events and report, ADR 0059; `version/listed.rs` the
  other projects a version lists, where its models place them, folder there or not; `version/named.rs` the `version` a model names of
  another project and what the copy is against it, ADR 0058);
  `review/card.rs` what Review shows beside its list, in which order, and its answers, for
  both UIs (`judged`: read at once with the hash that is marked, `ops/judged`), `review/shown.rs` the
  groups and choices of a browser, in the core's words (`ops/groups`, `ops/narrow`),
  `review/when.rs` the reviewed links with the commit of each, for both UIs when asked (`ops/reviewed`),
  `stamp.rs` the `--stamp` of reports, tyr's version from the front end;
  `events/results.rs` a run as a UI shows it, its words above the rows, what stands out, and when to judge it again; `Shown` is how it goes to the browser; `results/by_item.rs` what it says of one item, `results/naming.rs` the line that names files; ADR 0060),
  `model/` (`raw.rs` as written, `validate.rs` checked, `describe.rs` `tyr model`
  (`describe/events.rs` the words about events, from the model or its JSON, for both UIs),
  `changes.rs` for diff/log, `shared.rs` definitions taken from other projects' models
  (`uses:`, `from:`; ADR 0048; `shared/sources.rs` reads their models), `starter.rs` `init`'s model, `lines.rs` the line of
  each entry and those an error is about (`ops/model_lines`), `trace.rs` the trace schema
  and coverage rules in words for every front end; `index`: tyr-index.yaml, ADR
  0029), `formats/` (Markdown, comment lexer (`comment/strings.rs`: strings that hold code or end in ways of their own), `conformance.rs` tests every format passes),
  `error.rs` (Error, ErrorKind, `bail!`/`err!`), `shell.rs` (a word of a command tyr shows,
  quoted for the shells of the computer with the project; ADR 0075: every name, path or text in a hint's
  command goes through `api::command_word`, `option_word` for `--flag value`, `flag_word` for `--flag=value`,
  `query_word` for a query, `name_word` or `name_flag`, and the
  text through `hint!`, a command alone through `words!`: on Windows there may be none),
  `sort.rs` (stable sorts through one copy of std's, for the wasm's size), `lock.rs` (WriteLock: in order, timed,
  names its holder; runtime and state dirs; `TYR_LOCK_TRACE`; ADR 0022;
  `lock/cut_off.rs` the note by which a write cut off by a kill is told, and `edit::written()`
  after a change's last file, which ends it), `pins.rs` and
  `api/pins.rs` (the user's pins, one list for a project and its externals; ADR 0032),
  `review/same.rs` (what changed in a target since its review, and whether that is only a small
  change, proven both ways; `api/review/same.rs` the groups, their ids and `--group`; ADR 0057),
  `stop.rs` (a read that a server ends: `stop::here()` in every long loop of a read, the only
  file that unwinds; never a write),
  `store.rs` (project file I/O: reads, writes, looks, walks; `in_memory`, for
  `Workspace::all_or_nothing`; ADR 0035),
  `markdown.rs` (the Markdown rules the core shares: blocks, headings, front matter, a
  link's file and anchor between documents; `markdown/links.rs` the links a text writes and where,
  `markdown/anchors.rs` the anchors it has by any host's rule or writes itself, one list for the UIs,
  a rename and the check, in doubt there (ADR 0067); `markdown/inline.rs` what a formula, an
  address, a link and code in a line are, with the cases every reader of them runs, looked up
  through `Marks` in linear time; `markdown/footnotes.rs`), `scan.rs` `parse.rs` (files → items;
  `parse/unknown.rs` tags of tyr's form it does not know, ADR 0038;
  `scan::Document`, the built-in `tyr-doc` items, ADR 0024; `scan::Parsed`, a file's parse
  kept, ADR 0030; `scan/broken_links.rs` links between documents that lead nowhere, found with the
  scan where the model has `broken_links:`: what another copy may see otherwise is not judged, ADR
  0067; `scan/conflict.rs` merge conflicts (in code by `api/check/in_code.rs`), `conflict/sides.rs` what to do by what
  their sides hold), `alloc_count.rs` (tests count a scan's allocations),
  `growth.rs` (tests compare the steps and allocations of a small and a large run, never the time), `disk.rs` (what a
  long-running front end watches: known files looked at often, the tree walked rarely;
  racy stamps read again before a write; ADR 0030),
  `display.rs` (names and values in plain words; ADR 0037), `derive.rs` (derived fields, `{CEL}`
  holes, into `fields`, never `raw_fields`; ADR 0026), `graph.rs` (links, up/down, the trace trees' roots),
  `check.rs` (`check/messages.rs` what it says of links and what to do, `check/broken_links.rs` of
  ordinary ones, with the command that changes that one alone), `diagnostic.rs`,
  `not_read.rs` (the places where an item may stand that no read gives, here and in the projects this
  one rests on: whatever counts items asks it),
  `exceptions.rs` (`except`: who needs no link, for every reader; ADR 0049),
  `known_gaps.rs` (the list beside the model of gaps a project accepts for now: read, matched, and
  what of it is none any more, for every reader; `known_gaps/write.rs` lines added and taken out,
  written by `edit::write_known_gaps` alone; ADR 0065),
  `written.rs` (a report as a document, here so that `tyr-server` can call it; ADR 0074:
  `ReportResult::tree` builds it from `written/{verdict,manifest,baseline,change,events}.rs`, types
  and the `Line` builder in `tree.rs`, no Markdown or HTML there; `markdown.rs` a writer and all
  its escaping (`markdown/names.rs` the `*`, `_` and `\` of names, on a whole line), `html.rs`
  with `page.css` (at most 3,000 bytes) the other, one page; `texts.rs` texts compared by words,
  `code.rs` their code blocks by lines, `no_tags.rs` no tag it quotes,
  `file.rs` a file's text with its seal, and its name),
  `users.rs` (links from the projects that use this one: which count; `Listed`: the
  projects the model lists, the only ones to say anything of; `rests_on`: those and the ones its
  definitions come through, which reports and stamps name; `looked_into`: those a query of the
  opened project can reach; ADR 0048),
  `query.rs` (CEL; words or a query; `query/names.rs` what a query reads, and its unknown
  fields and enum values; `query/given.rs` what `has()` and `"x" in fields` ask;
  `query/order.rs` `<` and `>` of an enum by the model's list: a query is rewritten for each type it runs over;
  `query/steps.rs` the limit on a query's steps;
  `query/unset.rs` the items a query leaves out for want of a value, noted for selections;
  `query/selection.rs` `selected()`, ADR 0047; `query/selection/changes.rs` what came into one
  since its rows were written, for `events`, `check` and `--fix`), `query_builder.rs` (Search's builder; ADR 0025),
  `refs.rs` (`<tyr-ref>`, `<tyr-list>`, `<tyr-query>`, `<tyr-table>`; `grid`/`table_cells`
  serve every front end; ADR 0015; `refs/columns.rs` a table's columns and headings, by the projects it asks, ADR 0071; `refs/caption.rs` the line above a table, and the project a new
  query most likely asks),
  `linktext.rs` (links by key; ADR 0016), `autolink.rs` (shown where text is read, never
  written; ADR 0031), `edit.rs` (`Doc`, the parse handoff, pairing) with a part per
  concern in `edit/`: `places.rs` (a document as the places an item can go to, and their
  words, for every front end; `api/place.rs`, `start` where a new test goes, ADR 0051;
  `places/test_code.rs` the code below a test's comment, to compare; `places/at_test.rs` whether an item still stands at a test, for `test_function`, `at_test/off.rs` what `#if 0` leaves out), `io.rs` (`write_atomic`, the write journal), `item.rs` (`Codes`: where the code of a line starts, one rule for every
  place above code), `declaration.rs` (the declarations of C and C++, read by their tokens), `prose.rs`,
  `many.rs` (fields, links and fingerprints of many items in one pass over a file, ADR 0052),
  `moving.rs`, `leaving.rs` (what an item takes with it out of a source file, and the proof, for every
  write (`Doc::may_become`), that
  no code goes; ADR 0019), `chapters.rs` (a chapter's move as a plan; `places/chapters.rs` its places and
  levels, ADR 0053), `links.rs`, `tags.rs` (tag style, long tags), `refs.rs`, `keys.rs` (plain
  keys), `itemize.rs` (a document's text into items), `yaml.rs` (where a comment may stand in a YAML file),
  `fields.rs` (ids, obsolete, reviewed, fields, incl. values of several lines, ADR
  0027); `template.rs`, `review.rs` (fingerprints),
  `decided.rs` (what is decided by `done:`, and what differs between two versions of its content),
  `diff.rs`, `resolver.rs` (externals), `vcs/` (`Reads`: the files looked at past git's word, ADR
  0061; `vcs/once.rs` each question to git once per command, and what ends that, ADR 0007;
  `vcs/watched.rs` what the UIs look at to notice a commit or a moved tag, without git; `vcs/across.rs` which version of
  another project stands for a revision of this one). No clap/ratatui/rmcp/tokio (CI and
  `lib.rs`'s test check).
- More of weight: `api/chosen.rs` (the items one call changes together, ADR 0052), `api/set/many.rs`
  (`set` of many items), `api/set/names.rs` (what names an item by a key that changes),
  `edit/places/source.rs` (the places of a source file), `scan/unscanned.rs` (tags in files the
  scan does not read, ADR 0036), `scan/in_string.rs` (an item that a string hides), `scan/near.rs` (what stands where a tag's problem is, for the comparison), `scan/unread.rs` (where an item is not read that may be a selection,
  ADR 0047; `Selections::unknown` says what is not known by it).

## Pitfalls
- Text tyr writes over several lines (query rows, wrapped tags) takes its line prefix
  from `TextLines::continuation_prefix` at the line's first tag, never `prefix_at`, which
  copies code or a `/*` before the tag onto every line. Compare written text through the
  data view (comment markers and a blockquote's `>` left out), the expected side
  normalised the same way (`refs::compared`), so that `--fix` converges even for a value
  starting with `>`. A value written into a comment that holds `<tyr-` is escaped
  (`&lt;tyr-`): it would be parsed as a tag. Emptied children become self-closing.
- In documentation comments (`///`, `/**`) empty tags are paired (`<tyr-link …></tyr-link>`):
  `Doc::save` pairs the ones an edit wrote and keeps the user's bytes; a writer that skips
  `Doc::save` must call `paired_in_doc_comments`. A read-back counting diagnostics leaves
  out `self-closing-tag`. A table there gets a `text` fence (`RefList::fenced`).
- `doc FILE` reads any Markdown file of the project, not only documents (ADR 0039), and
  refuses a file whose real path leaves the project (a link): a read by name goes
  through `api::document::document`, never `root.join(file)` and a read of its own.
- Documents (`Project::docs`) are not in `project.items`: an operation that offers them
  (list `tyr-doc`, `set PATH`, `show`'s `doc`) does so on purpose. Names starting with
  `tyr-` are tyr's own (types, link types, fields, `<tyr-doc>` attributes).
- What an item is (key, kinds, names and values of its fields, its default layout) is said by its
  own project's model, never by the opened one's (ADR 0070): take an `ItemRef` with the `World`
  and read `w.member(r.project)`, not a model beside an `&Item`. Tests:
  `crates/tyr-core/tests/common/contradicting.rs`, two models that contradict each other.
- `vcs::once()` keeps git's answers for one command or request: hold it on the stack of that, never
  in a value that outlives it, and in a UI only after the state of the history
  (`vcs::Watched`) that its answer is kept by was noted (ADR 0007, "Each question once").
- tyr-core must keep compiling to wasm32.
- In the browser `regex` is `crates/tyr-regex`: a method or option of the crate that the core did not
  call yet goes in there too, and into its comparison with the crate (the wasm32 build names what is
  missing: `cargo build -p tyr-core --target wasm32-unknown-unknown`). `regex`, `regex-automata` and
  `regex-syntax` are bumped together.
- Bumping `cel` (pinned `=` in the workspace `Cargo.toml`): `query::check_syntax`, the
  web UI's syntax check while typing, uses cel's `#[doc(hidden)]`, unfinished
  `PrattParser` (feature `parser_pratt`), which a release may change or remove. Run
  `cargo test -p tyr-core -p tyr --lib syntax_check_agrees_with_compile` (accept/refuse as
  `Query::compile`, its known differences listed) and `cargo xtask verify --web`; if the
  parser is gone or differs, use the fallback named at `check_syntax`. `query/steps.rs`
  uses its `Interrupt` and `ExecutionError::Interrupted`, which are public: polled at each
  element a macro looks at, and never swallowed by `||` (its tests hold both). `query/given.rs`
  runs a changed copy of the parsed expression by `Context::resolve` (its tests too).
