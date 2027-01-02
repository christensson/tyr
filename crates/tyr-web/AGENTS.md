# tyr-web: notes for coding agents

The browser app (Leptos, wasm32). The root's `AGENTS.md` comes first: principles, what every
change needs, common pitfalls. How the app is built into tyr (`cargo xtask web`) and when to
build it again: `xtask/AGENTS.md`, Pitfalls. `DESIGN.md` says how it looks and behaves.

## Map
- `src` (a workspace of its own): the Leptos app (`main.rs`); `api.rs` (ops, events), `state.rs`
  (store, events; `state/route.rs` routes, `state/index.rs` the index, `state/notices.rs` which notices show and for how long, `state/whose.rs` `OwnId`: an item of the project shown, the only one an editor opens on; `TypeOf`: a type with its project, and the other projects' models), `shell.rs` (frame,
  helpers, keys, focus; in `shell/`: `top_bar.rs`, `navigator.rs`, `inspector.rs`, `folds.rs` (the item pane's sections and what folds them),
  `palette.rs`, `help.rs` (`KEYS`), `feed.rs`, `requests.rs` with the toasts), `views.rs`
  (perspective switch, shared cards; one file per perspective in `views/`: `browse.rs`
  `overview.rs` (the first page: how far the project is; `overview/using.rs` the projects that use it) `document.rs` `check.rs` `results.rs` (Check's Results of a run: draws what the core's `Shown` says; `results/files.rs` the files this tab named, `results/item.rs` the item pane's part) `diff.rs` (the diff panel) `impact.rs`
  `review.rs` (`review/card.rs` its cards, `review/rows.rs` the list's rows, what is chosen, only those in sight drawn,
  `review/groups.rs` links with the same small change, `review/narrow.rs` Show only…,
  `review/no.rs` No…, `review/undo.rs` `U`, `review/reworded.rs` whether another changed the texts shown, `review/when.rs` the reviewed links with their commits, in the item pane too) `log.rs`; tests that read this code use `shell::SOURCE`, `views::SOURCE`),
  `model.rs` (Model: Summary | Source; `model/rows.rs` its data, `model/summary.rs` the
  Summary, `model/diagram.rs` its diagram, `model/both.rs` the text being edited when the file changes too,
  `model/caret.rs` its text box, `model/place.rs` line numbers and the way to a line), `wdiff.rs` (three-way word diffs), `rdiff.rs` (a diff's text as rich
  text, `v`), `icons.rs` (Lucide), `search.rs` (Search: paged grid, choosing, reading
  view), `builder.rs` (its query builder), `change.rs` (Change N items…: the chosen items
  together, looked at first; ADR 0052), `asked.rs` (what a new item is asked for),
  `panes.rs` (pane widths, rails, drawers),
  `keyboard.rs` (where the keyboard goes; only it calls `.focus()`; in `keyboard/`: `stray.rs`
  a key on the bare page goes to the open form, `letters.rs` a typed word is no command,
  `keep.rs` a form drawn again leaves the keyboard and the caret),
  `tree.rs` (the navigator's rows and folds), `current.rs` (Current), `choice.rs` (the
  combobox of fields and values), `drafts.rs` (what is typed and not saved; `drafts/window.rs` which draft is this window's, of all in the browser), `finder.rs` (items the server finds, also in other
  projects; `target_box` over them), `words.rs` (plain words), `effects.rs` (one copy
  of effects and changing parts, for the wasm's size; of sorts: `tyr_core::sort`), `prelude.rs` (Leptos's, with
  `part` and `collect_view` of `effects.rs`), `pins.rs` (Pinned, `p`),
  `pointing.rs` (Point at another item…, in the item pane and in Review; `Looking`, what links
  would become, also for `change.rs`),
  `pictures.rs` (the images in a text: their sizes asked for before it is drawn), `find.rs` (Ctrl+F),
  `report.rs` (the Report dialog: a report saved as a file, ADR 0041),
  `topbar.rs` (the bar giving way), `edit.rs` `build.rs` (forms), `itemize.rs` (items of a
  document's chosen text; `itemize/form.rs` the one form for these and every new item,
  `itemize/new_item.rs` New item, New after, New downstream and their places, from the
  server's `ops/places`, ADR 0051; `itemize/like.rs` the form filled in from another item, `itemize/back.rs` Turn back into text), `moving.rs` (Move…), `splitting.rs` (Split…, over the core's form; ADR 0064), `chapters.rs` (a heading's ⋯ menu: New
  chapter, Rename, Write text and Move, one form, ADR 0053; in `chapters/`: `menu.rs`, `asking.rs` what is chosen, `form.rs`,
  `after.rs`), `rich.rs` `wysiwyg.rs`
  (the text editor, `rich/lines.rs` an edited block written like the text it came from, `rich/marks.rs` the markers of an edited list,
  `wysiwyg/chip.rs` the caret beside a formula or reference, `wysiwyg/height.rs` its height; a list is nested `rich::Item`s, an edited paragraph keeps its line
  breaks), `md.rs` (escaping Markdown renderer, through a `Sink`; `Resolve::reads`:
  only where a text is read are formulas drawn; `md/notes.rs` footnotes), `tex.rs` (formulas as
  MathML: all of one understood, or refused with the reason; a new character goes into the font
  too, `DESIGN.md`), `static/` (page, CSS);
  `latest.rs` (`Latest`: of the questions one place asks, only the last one's answer counts; the one before ends its request),
  `sources.rs` (tests only: the app's own source, for the tests that read all of it);
  `names.rs` (tests only: the result fields the app reads by name, held to the core's);
  `writes.rs` (tests only: every call that writes names the hash of what was seen, or stands in its list with the reason);
  `DESIGN.md` holds the tokens, layout and behaviour. Native tests: `cd crates/tyr-web &&
  cargo test`.
- More of weight: `drafts.rs` (what is typed and not saved, kept in the browser), `unsaved.rs` (the
  line that names it), `leave.rs` (the way out of a form), `change_key.rs` (an item's new key),
  `rich/kept.rs` (whether rich text keeps a text), `model/cards.rs` (the Summary's cards),
  `search/columns.rs` (Search's columns), and of the rich editor `wysiwyg/read.rs` (read back from
  the page), `wysiwyg/paste.rs`, `wysiwyg/history.rs` (undo) and `wysiwyg/code.rs` (code blocks).

## Pitfalls
- Web: a component called from several places with different closures (`close`, `on_save`)
  takes a `Callback`, or wraps the closure in one and calls a non-generic body
  (`edit::text_editor_read`, `build::refer_form`): each closure type copies the whole
  view into the wasm (those two: 174 KB). Run it with `try_run` where it may come after
  its owner is gone (a write's answer): `run` panics then.
- Web: Leptos copies 2 to 4 KB of drawing code for every closure and every type of view.
  So a part that changes is `{part(move || …)}`, never `{move || …}` (a test refuses it),
  every file takes `crate::prelude` (`part`, `collect_view` over one type), and a small view
  used in many places returns `AnyView`, not `impl IntoView`. A closure with a name goes
  through it too (`{part(title)}`). Attributes stay closures.
- The web app reads results by name (`v["links"]`), which no compiler checks: after a field
  of a result or of the model's JSON is added, renamed or removed, run the web tests
  (`verify --web`). `names.rs` fails with the lines that may read it, and with the command
  that writes `names.txt`. Never edit that file by hand; a merge keeps the lines of both
  sides (`.gitattributes`), or a field renamed on one of them would go unseen.
- A test that reads all of the app's source takes it from `sources::app()`, never by a walk of
  its own: that would take the tests in `x/tests.rs` for the app's code.
- Web: a new form or box that asks the server again before it is answered asks through
  `latest::Latest` (what does not is counted in `OTHER_CALLS`), a view reads through `effects::resource`, or `resource_for` where another choice ends the read before (never `LocalResource::new`,
  which loses a choice made while the view opens, or one that wakes a view reading it too). The answer to a write is never dropped.
- Web: a write names the hash of what the person saw: read when it was shown or chosen, never
  just before the write, which would always match. For a link's target `finder::Seen` keeps
  the first one; it goes with the draft (SW-WEB-6, SW-EDIT-6; test `writes.rs`).
- Web: the items (`Store::index`) mostly come after what a view reads. What is drawn by them
  untracked calls `Store::track_names` and is set by a closure (`inner_html=move || …`), or it
  stays as drawn without them. A form that opens takes the keyboard by `keyboard::to`, `within` or
  `drawn`, never from a timer or the next frame: a letter typed before that is lost.
- Web: a type's name says nothing without its project (ADR 0070): names, values and fields are
  asked for with a `TypeOf`, `TypeOf::of_item` for anything an answer gives and `TypeOf::own` only
  for the index's rows and forms. A view that reads items of other projects waits for
  `Store::defs_for` with them. `Store::model` is for what is about the project shown (a test in
  `state/whose.rs` lists who reads it), and `Null` from a switch until the new one is read.
- Web: a signal read in the body of a view (`edit::writable()`), not in a `part` or a memo, has
  the whole perspective made anew at each change of it: what is chosen and scrolled to is lost.
- Web checks: a restarted `tyr webui` invalidates the cookie: open its new `auth?code=` address
  first. tmux joins Esc and a following key into Alt+key: send them apart. A one-column
  grid under 760 px is `minmax(0, 1fr)`, never `1fr` (a nowrap row widens it). An item
  just created is not in the web index yet: focus it by the result's `key`.
- Web: project switches go through `Route::switched_to` (`state/route.rs`) and `s.go`,
  clearing project-bound fields; never build a fresh Browse route or call `Store::persp` on a
  switch (it restores old `left_results` or Search state). Target feature checks use
  `ServedProject` (`review`, `vcs`, `events`, `unavailable`); Check's Results button reads the
  served `events`, not `Store::model`, which is not read yet right after a switch, and sends an
  eventless `?view=results` address back to Problems.
- The wasm budgets are for CI's build: on CI's Rust, after `wasm-opt -Oz` of the binaryen
  CI pins. Without it the file is 8 % larger, and another Rust or wasm-opt differs by tens
  of kB, so `verify --web --full` builds on CI's Rust (`crates/tyr-web/target/pinned`), the
  `merge` build (16 units, about 1 % larger; with `--all` the release build, as CI), and
  refuses to measure without both (a newer Rust passed here what failed in CI). Install it as
  ci.yml's "binaryen (wasm-opt), pinned" step does (download, check its sha256, `bin/` on
  PATH; for another platform, that release's file and `.sha256`). Its "wasm size" also tells by how
  much the app grew since `main`, by the sizes earlier such runs left in `tyr-web-size-merge.tsv` of git's
  common folder: from 20 kB gzip on, say in the commit message what for. A release build that holds
  a library only the program needs (`NOT_IN_THE_APP` in `xtask/src/main.rs`) is refused. Under 60 kB
  free, the known next steps are Leptos's erased views, 0.24 MB, if they can be made as fast (they
  took 1.2 to 2 times as long per step), or a higher budget.
