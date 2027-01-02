# tyr web UI: design

A tool for reading and judging requirements, often changed by AI agents: dense, calm, and
quick to scan. Text is the content; colour only carries state.

## Colours (CSS custom properties in `static/tyr.css`)

| Token | Light | Dark | Role |
|---|---|---|---|
| `--bg` | #f6f7f9 | #0f1115 | page behind the panes |
| `--panel` | #ffffff | #161a20 | navigator, inspector, cards |
| `--panel-2` | #fbfbfc | #13161b | code, table heads |
| `--hover` | #f0f2f5 | #1d222a | rows and quiet buttons under the pointer |
| `--border` | #dfe3e8 | #2a2f37 | lines between panes and around cards |
| `--control` | #848c96 | #687180 | edges of inputs and buttons (3:1 against every background, WCAG 1.4.11) |
| `--text` | #1b1f24 | #e6e8eb | body text |
| `--muted` | #57606a | #9aa3ae | labels, link types, secondary text |
| `--accent` | #1d4ed8 | #7cacf8 | keys, links, focus, the changed mark |
| `--on-accent` | #ffffff | #0f1115 | text on the accent (primary buttons, badges) |
| `--accent-soft` | #e8efff | #1d2a40 | focused rows, active tabs, chips |
| `--err` / `--err-soft` | #a40e26 / #fde2e1 | #ff8a8a / #3a1d20 | errors, removed, delete |
| `--warn` / `--warn-soft` | #875a00 / #fff1d6 | #f0b429 / #362a10 | warnings, suspect, draft |
| `--ok` / `--ok-soft` | #166b2e / #dcf5e3 | #3fb950 / #15301d | passing check, approved, added |
| `--violet` / `--violet-soft` | #6d28d9 / #f1eaff | #c9a2ff / #2a1f40 | the alert Important, nothing else |
| `--ins` `--del`, `--mark-ins` `--mark-del` | | | diff lines and changed words |

`--shadow` and `--scrim` (behind dialogs) differ per theme too, `--shadow-sm` as well;
`--picture`, the ground of images, is white in both. No colour is written
outside the theme blocks (the test `styles_use_the_theme_and_shipped_fonts` checks it).

The semantic colours are the TUI's: red errors, amber warnings, the accent for keys. The
theme follows `prefers-color-scheme`; the header's theme button (sun, moon, or both for the
system's) overrides it, kept in localStorage and set before the app loads, so there is no
flash.

## Type

- Sans for the interface (IBM Plex Sans, else the system's), 14 px / 1.5.
- Mono for keys, ids, paths, link types and code (IBM Plex Mono, else the system's).
- Serif for titles and document headings (Source Serif 4, else Georgia): the document reads
  as a document.
- Item text reads in the serif at 16 px / 1.6 (Browse, Document, the rich editor); its
  first block starts at the top of its frame, without a margin of its own.
- Scale (`--t-*`): 11 labels and badges, 12 secondary, 13 controls, 14 text; headings
  28, 22 and 18 for levels 1–3, levels 4–6 at the text's size, weight 600: never
  smaller than the text, in every Markdown view and the rich editor. A code block's code
  is 12.5 px, the block's own size.

- Formulas in STIX Two Math at 1.1 of the text around them; words in one (`\text`) in the serif.

The fonts ship with tyr (`static/fonts/`, SIL Open Font License; `fonts.css` from the
official releases: IBM Plex in latin subsets, Source Serif 4 whole) and are served under the
Content-Security-Policy's `font-src 'self'`, cached for a year: a font that changes gets another
file name. STIX Two Math 2.13 b171 (`STIXTwoMath-Regular.woff2` of github.com/stipub/stixfonts) is
cut to what `tex.rs` writes, 39 KB of 552. The same characters are the `unicode-range` in
`fonts.css`, which keeps it off pages without a formula and which `the_font_has_every_sign` checks;
`TEXT` below are the non-ASCII characters of `tex.rs`:

```sh
pyftsubset STIXTwoMath-Regular.woff2 --flavor=woff2 --layout-features=math,kern,dtls,flac \
  --desubroutinize --no-hinting --name-IDs=0,1,2,3,4,5,6,13,14 --text="$TEXT" \
  --unicodes=20-7E,A0-FF,131,210E,221A,1D434-1D467,1D6A4,1D6E2-1D71B,302-304,307,308,20D7,2032,2212 \
  --output-file=STIXTwoMath-Subset.woff2
```

## Icons

Lucide (ISC licence, `static/LICENSE-lucide.txt`), release 1.88.0: only the icons used, as
SVG shapes in `src/icons.rs` (`Icon`, `icon()`), drawn at 16 px (14 in small controls) with
a 1.75 stroke in the colour of the text. An icon is decoration (`aria-hidden`): its control
is named by its text, or by `aria-label` and `title` when the icon stands alone. Glyphs are
not used as icons. To add one: copy its shape from the release's `icons/NAME.svg` into
`icons.rs` with a name for what it means here. The one icon that moves is tyr's own mark
(`spinner()`, below), the loading icon.

## Icon

tyr's own mark, the "trace rune": the rune ᛏ drawn as a trace, one parent item at the apex
and the three items that refine it hanging below. One drawing on a 32-unit grid, stroke 3,
round caps and joins. The arms are short (12.4 units, at 45° from the apex) and the stem
long, near the plain rune's proportions: the parent's node r 3.8 at (16, 6), the
children's r 3 at the arms' ends (7.23 and 24.77, 14.77) and the stem's foot (16, 27).

- Mark (`icons::MARK`, `mark()`): beside the brand in the top bar, 20 px, before "tyr"
  with a 6 px gap, `aria-hidden` (the link is named by a hidden "tyr", `.vh`: the letters
  are spans of their own for the turn below, `aria-hidden`). Strokes and children
  in `currentColor`, the apex in the accent (`.mark-apex`, `var(--accent)`), so it follows
  the theme. On hover only the name takes the accent: the mark keeps its two colours, so the
  apex stays apart from the items below.
- Loading icon (`spinner()`, `svg.spin`): the mark at the text's size (16 px in a button),
  stroke 3 as drawn, turning about its stem (yaw, a coin spun on a table seen from the
  front) in `--spin-time` .7 s, eased in and out, then resting `--spin-pause` .7 s, starting
  with the turn so that a wait just shown moves at once. The mark is symmetric about its
  stem: its back is the same picture.
- The name turning (`.yaw.busy`: the page loader, and the top bar's brand while a request
  is on its way): the mark, then t, y and r, each about its own vertical axis with a
  perspective of `4em` (about 4 times its size), one after another (the mark .7 s, each
  letter .4 s, starting when the one before is 65 % through), then a rest of .7 s:
  `--spin-name` 2.075 s, `tyr-yaw-0`…`3`. The letters show their true, mirrored back for
  a moment, as a coin would. Under reduced motion each part fades to .3 and back in its
  turn (`tyr-calm-0`…`3`). The parts are `aria-hidden`: the words
  beside them say what is read. The brand turns while `api::in_flight` counts a request
  (every `fetch`, from sent to answered, failed or dropped), after the same `--spin-delay`
  (CSS); when the count falls to 0 it turns on to the end of the turn in progress and stops
  at rest, never jumping back (`shell::brand_finish_in`, timed from when it began), at once
  when it has not shown yet or rests. The content is never held back for it.
- Favicon (`static/favicon.svg`): the same shapes in white, scaled by .75 into a 32-unit
  tile with a 7-unit radius, stroke 3.39 (2.54 in the tile's units, heavier than a plain
  scale's 2.25, so that it holds at 16 px). The tile's colour
  is fixed, #1d4ed8, the light `--accent` (a test compares them): a browser shows the
  same icon in light and dark tabs, and a file of its own cannot read the page's tokens.
  Every page tyr serves names it (`<link rel="icon" type="image/svg+xml">`), the
  placeholder page of a build without the app too; the server serves it before sign-in,
  with or without the app, and answers `/favicon.ico` with it, for a browser asking on a
  page that names no icon (a plain-text answer).
- `static/apple-touch-icon.png`: the favicon at 180 px, square (the system rounds it),
  RGB. Rendered from the favicon with the Chrome the web checks use, no tool of its own
  (run in `crates/tyr-web`):
  ```sh
  S=$(mktemp -d); sed 's/ rx="7"//' static/favicon.svg > $S/t.svg
  printf '<style>html,body{margin:0}img{display:block;width:180px;height:180px}</style><img src="t.svg">' > $S/t.html
  google-chrome --headless --hide-scrollbars --force-device-scale-factor=1 \
    --window-size=180,180 --screenshot=static/apple-touch-icon.png file://$S/t.html
  ```
  Change the mark, the favicon and the PNG together.

## Space, radius, shadow

- 4 px grid (`--s1`…`--s6`); panes have 16–24 px padding.
- Radius 4 px (`--r-sm`, chips), 6 px (`--r`, controls), 10 px (`--r-lg`, overlays, the item
  page).
- Shadows only on what lies over the page (palette, help, activity, requests, toasts, drawers,
  menus, popups, the find bar, Search's panels: `--shadow`), and a small one (`--shadow-sm`)
  on hovered cards and Browse's item page.

## Controls

- Buttons: one base, 30 px high (`--h`); `.sm` 26 px (`--h-sm`) in the inspector and
  toolbars; `.icon` square. Kinds: default (bordered), `.primary`, `.danger`,
  `.danger-ghost`, `.ghost` (no border until hovered). An icon leads the text. While a
  button's write is on its way (Save, Create, Write, Mark reviewed, Fix what tyr can, the
  model's Check and Save), it refuses a second click and is `aria-busy`, and the
  loading icon leads its text, in place of its icon if it has one.
- The ways in to a write are not left out silently: in a read-only project (`--readonly`,
  or an external the opened project's model marks `readonly: true`) the place of Browse's Edit text, Check's Fix
  what tyr can and the Model's Edit says Read-only, muted, the reason as its tooltip (`edit::read_only_badge`), or the reason itself where there is room
  (`edit::read_only_note`: the item pane's actions, under Review's card head with the
  `tyr -C DIR review` command in a marked external's own directory); `e` and `R` show the
  same in a notice. An item of another project shown in the item pane has, in place of its
  actions, "KEY is in PROJECT: edit it there" with a chip to it there ("read-only from
  here: view it there" for a marked external), and no Edit (of a field neither), Add link or
  remove (×); a link written in another project has no × either. An editor opens only on a
  `state::OwnId`, which another project's item does not give, also when this project holds one
  of the same id. Its fields, their names and values, its document's fields and its reviewed links
  read by its own project's model (`state::TypeOf`, ADR 0070), as in that project; as written,
  names too, while that model can't be read.
- Point at another item… (`pointing.rs`, ADR 0064): a pencil before the × of each link the item
  writes, shown as the ×. Its form (`.edit-form.point-form`) stands above Add link's, one at a time: "verifies now
  SW-1", the target box (none chosen), what would change with "It will need a review." in `--warn`,
  **Point** (off until an item is chosen) and Cancel. It is kept while the item is shown, not over a reload: a
  choice, nothing typed.
- A write in an external project names it in its notice, after what changed and before
  the check's first line: "Marked reviewed: CUS-1 allocated_to SYS-1 in Customer
  requirements — check: …". The item
  pane's note covers the edits it would offer (fields, links, Edit text); Document's and
  Search's per-item Edit buttons are left out without a note. One helper,
  `edit::read_only_why`, words it everywhere.
- One segmented control, `.seg`, with `.active` (and `aria-pressed` or `aria-selected`).
- Inputs 30 px high; the focus ring is the accent with a soft halo.

## Layout

- Header 48 px, in two groups: at the left the brand (back to the overview), project,
  perspectives (icon, name, count) and, 24 px after them, Go to (Lucide
  `corner-down-right`, the palette: Search has the magnifier). The project selector keeps the
  current perspective and compatible view across a switch (Model's Source, Check's Coverage,
  and Results only when the target model has events; otherwise Browse or Problems) and clears
  project-bound fields, while the brand resets to the current project's overview; at the right end
  (`.top-end`) the check chip, the agents' requests (⚑), Live / Offline with the count of
  unseen changes, theme and help, so that a status that changes never moves Go to or the
  tabs and the settings keep their place at the window's edge. The chip counts errors
  (`--err`), gaps (missing links, the Trace icon) and warnings (both `--warn`) apart, as the
  terminal UI's header does, and Check lists them under Errors, Gaps and Warnings; a gap's
  row and its item's mark take the icon of its severity. Known gaps are no problems and not done
  either: after the counts "10 known gaps" in `--muted`, of which "10 known" stays where the
  bar is short of room, and with them "Checked" has neither its ✓ nor `--ok`; in Check a group "Known gaps"
  before the last, muted, a `h3` per reason; in the item pane a section of that name; a rule's
  `.bar` is filled to 95 % at most and never `.full`. What only the strict check finds is
  no problem: after the counts, or after "Checked", "2 only with --strict" in `--muted`, without
  an icon, and the first to go where the bar is short of room (the tooltip has it); in Check a last group
  "Only with --strict", heading and messages in `--muted`, no icons, and what it is in one
  line; in the item pane a section of that name after its problems and
  known gaps, above its results and fields. What a write cut off left stands above
  Check's views as a `.alert-warning`. Check's third view, Results (a model with events, preserved
  across a project switch only for a target model with events; otherwise the target's Check opens
  Problems), is as high
  as its place: the lines above the rows (`.results-head`, the core's, in its `Tone`s: `--err`,
  `--warn`, `--muted`, 600), the only part that scrolls (`#results-list`, rows of 32 px, those in sight
  drawn, one Tab stop, the place in a log cut at its start), and the selected row whole
  (`.results-foot`) with Copy the place. No green and no ✓: it is not the evidence. What may be out of
  date is drawn at 75 % under the line that says why. Above it stand the files (`.run-named`, mono) with Change,
  which opens the form for their line (`.run-files`, an `.edit-form` with one mono input, what it takes below it in
  `--muted`, or why it is refused in `--err`); with no files named the form stands open. The item pane has the
  same rows of its item (`.run-of`, below its problems), wrapping, first what came of it, then the test's chip, the
  place in the log last as a button that copies it; twelve at first, then Show all N rows. The order on screen is
  the page's, and so the Tab order. The bar measures what it needs (`topbar.rs`, a ResizeObserver) rather than using
  fixed widths: short of room, Go to and the chips lose their words, then the tabs show
  only their icons (named in their tooltip and accessible name), then the project select
  narrows with an ellipsis. The select marks an external with ↗ and says " · read-only"
  only for one the model marks so (" · unavailable" for one not loaded); its tooltip
  (`shell::project_title`) names the chosen project, whose external it is, and that
  changes are written to its files, or why it is read-only. Words come back only when they fit with 24 px to spare, so
  nothing flickers at the edge, and no label is ever clipped. Where even that is too wide
  (three-digit counts, an agents' request), and always under 760 px, the bar wraps
  onto further lines in its own order (`compact-wraps`: the frame's first row grows with it,
  and the project's name has its room again), the status
  and settings staying together at their line's right end, under 760 px the tabs wrapping
  among themselves too; nothing in the bar is hidden or scrolled.
- Body: navigator (280 px, 200–600) | perspective | inspector (340 px, 260–720); the
  Document outline 200 px (120–480). Each width is set by dragging the pane's edge, a
  `Splitter` (`panes.rs`): a separator with its value, ← → move it (Shift: further), Home or
  a double-click reset it (Home resets rather than going to the least width, as the
  ARIA window-splitter pattern would), saved in localStorage. The perspective keeps at
  least 360 px: saved widths are fitted to the window, the inspector giving way first.
- The Log, Impact and Review: the list (`.list-pane`) beside the diff, or Review's cards,
  in a `.split` grid whose first column is `minmax(300px, var(--list-share, 40%))`. Its
  border is a vertical `ShareSplitter` (`.list-split`, placed at `max(300px, the
  share)`): drag, ← → (5 %, Shift 15 %), double-click or Home resets; the list takes
  20–70 % of the width, 40 % at first, never under 300 px (a drag stops there rather than
  moving the share on unseen), kept per perspective in `tyr-w-log`, `tyr-w-impact` and
  `tyr-w-review`. A diff measures again whether it has room for old beside new as the
  share or a pane moves. Stacked below 760 px, the separator is hidden and the share kept.
  The list and the diff (Review: the cards) scroll each on its own, the perspective not at
  all (`.split` is the perspective's height, its parts `overflow: auto` and placed, so
  that the diff's hidden labels stay inside); stacked under 760 px the page scrolls, and only
  Review's list still scrolls on its own, at most 45vh high, so that the cards stay near (in
  Check the rows of Results do, 60vh high).
  Another row chosen shows its diff from the top (`top_on_another_row`, its part's
  `scrollTop` 0); the same row read again keeps the place.
  Each part is focusable (`tabindex="0"`; the list and the diff regions labelled
  Commits, Changes, Links to review and Diff; Review's card bodies are in their labelled
  sections already), so that PgUp/PgDn/Home/End (and Space) scroll the one clicked or
  tabbed into; its ring is inset, on `:focus-visible` only. j/k stay as they are.
  The diff bar (Rich text | Markdown, Inline | Side by side) sticks at the top of its
  part, on the part's background; the list's heading scrolls with the list.
- Each of the three panes opens and closes (`t`, `i`, `o`, a chevron in its header, the
  palette). A closed pane is a 28 px rail with a panel icon and its name written
  vertically, the whole rail a button that opens it. The choice is saved per pane
  (`tyr-open-*`), the tree's in Review, Search, Impact and Log each on its own
  (`tyr-open-nav-review`, `-search`, `-impact`, `-log`), and these start with the tree
  closed: their list and what it shows need the width. Model keeps its own choice of
  both the tree and the item pane (`tyr-open-nav-model`, `tyr-open-insp-model`), both
  closed at first: it needs the width and uses neither. The rails stay, so a click or
  `t`/`i` opens them.
  A window without room for a pane at its default width beside a 360 px perspective closes
  it on its own (the inspector first, then the tree, then the outline), not saved; opened
  from its rail, such a pane is a drawer over the perspective (shadow, Esc or a click
  outside closes it). Focus moves to the rail when a pane closes, also on its own, and to
  its close button when it opens; a pane with a field being typed in stays as a drawer when
  the window narrows.
  In Review and Impact the inspector leaves 720 px (`PAIR_MIN`): beside a 300 px list the
  diff then has some 400 px at least, and about 500 px at 900. The tree, open there only by
  the user's choice, leaves 360 px as everywhere while the inspector is closed. Stacked (under 760 px) the tree is a bar
  until the user opens it: it took the top third of Browse and Check.
- The navigator opens with its head (`.nav-head-row`, 28 px): "Tree" and its close chevron
  at the very top, as the inspector's close is at its top right. Then the pinned items,
  Current, and the tree's own head (`.nav-head`): By trace | By files with the buttons that
  act on the tree alone beside it (Unfold all, Fold all, Show obsolete: each section's
  controls sit with it; under 250 px of width the segment keeps its icons, named in their
  tooltips), the filter with the ready-made filters at its right end (counted toggles, a
  warning and a changed icon, named in their labels and tooltips; no "All": the chip's ×
  and Esc let go); and the tree.
- The pinned items (`pins.rs`, ADR 0032) sit under the navigator's head, above By trace |
  By files, the filter and the tree, absent until the first pin: the same list in every
  served project (the opened project's), another project's pin named PROJECT:KEY or
  PROJECT:path. A 28 px header (a
  chevron, "Pinned", the count) folds them to itself (kept in `tyr-open-pins`), and its ⋯
  opens a menu (Read together in Search; Unpin all…, asking in place). The rows are 28 px, one line: a grip on
  hover (Lucide `grip-vertical`), the key (mono), the title, the tree's marks and × (as a
  link's ×, shown on hover or focus); the focused item's row `.focused`, an obsolete one
  muted, another project's `PROJECT:KEY`, a document a file icon and its path cut at its
  start; no status pills; the tooltip holds the title, type, status and place. A pin no
  longer in the project keeps its last key, muted and italic, "— no longer in the
  project"; one of a project not available says so. The section is as tall as its rows up
  to a share of the navigator's height (`max-height: var(--pins-share)`), set by a
  horizontal `ShareSplitter` under it (`Share::Pins`: drag, ↑ ↓, Shift for more,
  double-click or Home resets; 10–50 %, 30 % at first, `tyr-h-pins`; with Current at most 60 % together, `panes::section_shares`, Current giving way first). A closed
  navigator's rail shows a pin and the count at its foot, a button that opens the
  navigator as a drawer. Under 760 px the rows scroll after two to five and there is no
  separator: the stacked navigator takes up to 70 % of the window's height (480 px at least), the tree keeping
  six rows and its head whole.
- Current (`current.rs`), under the pinned items and above the tree's head: the focused
  item's trace, read in the opened project and again when it or the project shown changes. A 28 px header as the pins' (a chevron, "Current", the traced item's name in
  mono; a Lucide `crosshair` button "Trace from SW-7 (.)" while the focus is elsewhere)
  folds it (kept in `tyr-open-current`). Unfolded, it takes a share of the navigator's
  height whatever its rows (`height: var(--current-share)`, `Share::Current`: 10–40 %, 25 %
  at first, `tyr-h-current`), so that the tree under it never moves with the focus; it
  gives way first in a short navigator (at least 56 px, its shrink weighing 100 to the
  pins' 1). With nothing to trace it is one line (`.current.untraced`): the tree moves once,
  when the first item is chosen. The tree keeps at least 30 % of the navigator and six
  rows (`.tree { min-height: max(156px, 30%) }`). Rows as the tree's (26 px, placed
  absolutely, only those in view built): upstream with the roots at depth 0 and each chain
  down to the item, chains from one root merged (a trie); the item (a `crosshair` before its
  key, its title in weight 600); downstream from depth 1. Each row but a root and the item
  shows the link type to the row it hangs under (`ltype`, mono, muted), then the key, the
  title, "cycle" and the review state where there is one, and the tree's marks (the shown
  project's items); its tooltip has the title and the links that place it, in words ("SW-1
  refines SYS-1"). Another project's item is PROJECT:KEY, PROJECT the last part of its id
  unless another known project ends the same (`current::project_name`, as the TUI; the
  whole id in its tooltip); a broken link's target muted and
  italic, "missing". Downstream two levels are unfolded, deeper ones folded; a group past
  the levels read is read when unfolded ("Reading…" under it), a group of more than 20 shows
  20 and "N more", upstream too, and a first level of more than 20 leaves the second
  folded; an item with more than 20 items directly upstream shows those, nearest it, each
  folded over its own upstream (`current::Build::up_near`). Under 760 px no separator, the rows scroll after two to five (four
  at most), giving way before the pins.
- Document shows a `<tyr-table>` as its rows are now (`doc`'s `table`), in the text
  column behind a dashed bar (`.doc-table`): a heading per column, the key cell a link to
  its item, an obsolete row dimmed, a broken reference's row in the error colour; above it what
  its queries ask and find (`refs::Caption`, in `.tyr-block-label`; in an item's text in place
  of the word "table"); "No item matches the table" when it has neither rows nor queries. Under it, each row a
  reference names (`named`) has **Unlist**, which takes that row out alone; **Remove
  table…** asks a second click that names the written references going with it
  (`written`, `refs::removal`).
- Browse: the item between its Upstream and Downstream lanes. Its first line holds the
  key, type, status and one-line fields, and at its top right **Edit text** (`.item-head`,
  a grid: the line wraps in its own column, in rows as tall as the button, and the button
  keeps the corner; `.edit-text`, `sm`, always shown, `aria-keyshortcuts="e"`; "Edit
  text (unsaved draft)" while a draft is kept), above the title, the text and the fields
  of several lines, so that it stays in view however many fields follow; it stays at the
  corner when the line wraps.
- Document: the margin is a column every item shares (subgrid), as wide as the widest of
  its left values (the key, by default), at most 240 px or 30 % of the document; longer
  ones are cut with their full text in a tooltip, which also names the item's type. An
  item reads as the TUI shows it, by the document's layout (`doc`'s `placed`): its text
  with its own heading at its level, so that it lines up with the prose's headings, no
  type unless the layout names it; the right values float at the first line's right edge
  (`.laid-right`, a status as its pill), the before and after values are a small muted
  line of `name value` (`.laid-line`). An item's Edit sits in the margin (also in Search's
  reading view: `edit::InPlace`, shared), shown on hover, on focus and on the focused item;
  it opens the editor in place of the item's body; the prose's at its text's top right,
  opening the rich editor (Rich text | Markdown, the item editor's choice; `.rich` 6em
  high there, not 220 px), Escape twice to drop the changes.
  The document's own id, `tyr-layout` and fields sit in a strip below the bar
  (`.doc-about`), the fields with an Edit as the inspector's (no title: the file's); the
  tree by files and the list of documents take the documents from `doc` (`Index::docs`),
  so a document without items shows too, its row without a twisty. By files the documents
  sit in their directories (`tree::files_in`, as the TUI's: subdirectories first, then
  files, by name; a directory row a folder, folded as a whole by a click or Enter, its
  path in its tooltip; a file row its name, its path in its tooltip).
- Document's outline lists the headings of levels 1–3 as the core reads them
  (`tyr_core::markdown::headings`: underlined ones too, never a line in code;
  `views::outline_of`), each with its prose part and its place among the part's headings,
  so that a heading after a paragraph is found too. A click scrolls by itself
  (`prevent_default`, `scrollIntoView` start): the heading, else the part, lands
  `--doc-scroll-margin` (the bar's `--doc-bar-h`, 44 px, + 12 px) below the bar's top,
  the margin every target shares (`.doc-item`, `.prose`, `.doc-table`, `.md-h`); instant, as
  everywhere. The selection, the address and the history stay; `href="#lN"` stays for a new
  tab or a copied link, which scrolls to line N once when the page opens there (the route's
  canonical address keeps the fragment; scrolled to again for 2 s while the model and items
  arriving grow what is above it, until the reader scrolls). The heading jumped to is `aria-current` until it
  leaves the view; with Items only a heading goes to the first item or table after it, and
  one with none is dimmed. An address read again that gives the same route sets nothing
  (`main::changed`), so following a fragment re-runs no route effect.
- **Long documents.** The items of a document are rows of one grid, so a change in it, or
  beside it, would lay out every item: at 1,500 items over a quarter of a second for each
  letter. Two rules keep that away. `.main` is `contain: size` on a screen of 760 px or
  more, so that the tree and its filter do not lay out the document (`size`, not `strict`:
  layout containment would place the `position: fixed` menus by `.main`; under 760 px and in
  print its height is its content's). `.rich`, the text editor, is `contain: strict` and
  gets its content's height from `wysiwyg/height.rs`, after each change and each new width.
  Not `content-visibility` on `.doc-item`: a contained element is no subgrid (the keys leave
  the margin), Find lays out each skipped item alone (19 s at 1,500), and a jump lands
  hundreds of pixels off.
- Document's bar ends in "show the selected item" (`.to-focus`, a `sm ghost` button: Lucide
  `locate-fixed`, the item's key in the accent, cut with an ellipsis at 200 px, ↑ or ↓
  muted), shown only while the selected item is in this document and less than a line of
  it (24 px) shows between the bar and the view's bottom (`views::spot_of`, measured once a
  frame while anything scrolls, and when the focus or Items only changes); otherwise
  `visibility: hidden`, so the bar does not move and it is out of the tab order; nothing
  is announced. Its name and tooltip: "Show the selected item SW-12, above (L)". It, `L`
  and the palette's command scroll the item a third down the view (`views::landing`; one
  taller than two thirds of it, its top 12 px below the bar), the selection and the
  address unchanged. Under 760 px it shows the icon and arrow only, and `.app`, `.main`
  are `overflow-x: clip` (not `hidden`, which makes a scroll container that never
  scrolls): the page scrolls and the bar sticks to the window's top, as a diff's bar
  (Log, Impact, Review) does there (`top: 0`).
- Review: the list on the left; on the right two cards one above the other, as in the TUI:
  the item being reviewed (as Browse shows it, then `.code-below`: the code under a test's
  comment) and the changed target: its word diff, then the parts the core gives
  (`review::card::parts`, drawn by `target_whole`: `section.now` under a rule, short fields in a
  wrapping row, the other links as `ul.links` rows that end with the state and, muted, the commit that recorded a review), read with the hash in
  one answer (`ops/judged`). Its header has the version reviewed and `.answers`, which go to a line
  of their own before anything of them is cut: the core's question, **No… (x)** and
  **Mark reviewed (R)**; once marked, the link now in its
  place is chosen (`rows::settle`), as soon as the write answers: the link leaves the
  list then (`without_links`), before the list is read again). It is marked with the hash of
  the target as read before its diff, once that is drawn (`to_mark`, `hash_to_mark`), which the diff's arguments
  hold too (`diff_args`' `read`), so that no older diff stands beside it; a target changed
  since is refused with a notice, and the card reads again. A link pointed at that waits no
  more goes to its item in Browse; no other row is chosen for it. A separator between the cards
  (`ShareSplitter`: drag, ↑ ↓, Shift for more, double-click or Home resets) gives the item
  card 15–85 % of the height, 40 % at first, kept in `tyr-h-review`. The target's card keeps 260 px (at
  most 60 %) whatever the share: its head with both answers and the start of what changed. A diff with no change
  since the review is replaced by the target as it is now under a note. When no change can be shown (never
  reviewed, no version control, the version reviewed not found in the history: the core's
  `no_diff_reason`, `no_diff_why`, from the link's `history` in `review --list`), no diff
  is read: the TUI's reason, as a sentence in
  `--warn`, stands over the target. The
  list and each card scroll on their own, as in the Log and Impact (`.split`); the list's
  sticky last line (`.list-place`) says which link of how many is chosen, how many were marked and
  that groups are looked for: what comes and goes stands there, so that no row moves under the
  mouse. Every row is 32 px high (`rows::ROW_H`), headings too, in one flat `ul.queue`; of more
  than 200 only those in sight are drawn (`in_sight`), which the browser's own find then can't
  see: **Show only…** finds the others. A group of links with the same small change (ADR 0057) is
  one row (`li.small`: fold, words, count) under the core's heading, its links indented below it
  while open (`li.within`, with their target); it has one card (`#review-group`) in place of the
  two, its items as `section.now.of-group`. Its **Mark 300 reviewed (R)** opens a question in the
  place of `.no-menu`; the keyboard goes to the question, not to its button, so that Enter
  answers nothing, and a second click (`detail > 1`) neither. The groups come from
  `ops/groups` after the list is shown; until then, and while one of its links is not in the list,
  a group answers nothing (`waits`). **Show only…** is a `combobox` over the choices of
  `ops/narrow`, its last row what is typed as a query. What went by another's write leaves the
  first answer unanswered (`List::moved`). What is
  news and what the user did here is one rule (`rows::news`). Read again, the list stays where
  the user scrolled it (`rows::scrolls`), and the box keeps what is typed. **No…** opens
  `.no-menu` (`review/no.rs`) between head and body, pushing the body down, so that it covers
  nothing and is never cut: a row per answer with its letter in a `kbd`, one that cannot be
  given `aria-disabled` with its reason; removing asks in its place, and pointing the link at
  another item has its form there (`pointing::form`; the link leaves the list then, uncounted: `leave_list`). It belongs to the link it
  was asked of (`stands`) and closes with it, or once that link is being marked. After the last link no card is left.
  Under the list's intro (or the empty state), `.review-elsewhere` (muted, as the intro, the
  External icon) says per other project "N links from NAME wait for review there." from
  `review --list`'s `elsewhere` (`views::elsewhere`), with **Review there →** to that
  project's Review, the first link picked (`Pick::Link`), its title the CLI command; the
  tab's count stays this project's. In the item pane a link's state (`.state`) is a link
  to its Review row in the project the link is written in (`views::review_place`), a
  plain badge when that project is not served.
- Search: the search box over the matches over the chosen items, as Review the
  perspective does not scroll, each part does. Opened with nothing searched it has the
  keyboard in the box, else the matches have the keys. The box (mono, a Lucide `search` inside, the
  Words / CEL chip at its right end that switches how it is read) is followed by Run (a
  query only), Build and the help; a line under it says how many match and how many are
  chosen, or the query's error, or "Press Enter to run the query"; while some are chosen,
  Clear selection (Lucide `list-x`, as Esc in the grid) follows the count. Build and
  the help open as panels floating over the parts below (`.search-panel`), not pushing
  them down; Esc closes them. The matches are a grid (`.sgrid`): a column of boxes (the
  header's box chooses every match, mixed when some are), Key (130 px at first, mono),
  Title (serif, the rest, at least 160 px), then the added columns (150 px at first, × in
  the header removes one) and a Lucide
  `columns-3` button listing what can be added: a menu (`.sgrid-menu`) fixed to the
  window as the combobox's list is, drawn after the grid rather than in it (the grid
  scrolls and would cut it), under the button with their right edges lined up (above
  when less than 200 px is left below and more above), placed each frame while open,
  within the grid's view; a press outside, Esc (focus back on the button), the palette,
  the help or the feed opening, or the grid scrolled sideways closes it. A heading's name
  (Key, Title, an added column) is a button (`.sgrid-sort`) sorting the matches by it on
  the server (`list`'s `sort`; ascending, descending, the list's order), a 12 px Lucide
  `arrow-up` or `arrow-down` after the sorted one's name, its label saying what the next
  click does; the count line adds "· sorted by Status ↓" and an × back to the list's
  order, also for a column not shown (`&sort=` in the address, as Impact's `&base=`). Links and Linked from
  do not sort: their heading is `aria-disabled`, and the address drops such a sort. Words the index matched
  are put in that order at once for a column it holds (`search::columns::presort`, the
  core's comparator), else when the server answers. An added column moves by dragging its
  heading's name (HTML5 drag; a 2 px accent bar on the side it lands, `pins::drop_at`) or
  by the menu, which lists the shown columns first, in their order, each with Lucide
  `arrow-up` / `arrow-down` buttons (left, right; hidden at the ends, the focus kept),
  then a rule and the rest; a tick adds at the end. Key and each added column have an
  edge (`.sgrid-edge`, 6 px, `role="separator"`, accent on hover and focus, as the panes'
  edges): a drag or ← → (Shift: 64 px) resizes, Home sets the first width, a double-click
  fits the cells drawn and the heading; Key 80–400 px, a column 60–600 px. Order and widths
  are kept per project (`tyr-search-cols:`, `tyr-search-widths:`), never in the address;
  `--cols` and `--grid-min` (`search::columns::grid_template`, `grid_min`) give the header
  and the rows one least width, so a grid wider than its pane scrolls sideways as one.
  The edges' and headings' pointer, key and drag events go to one handler on the window
  (`search::columns::head_event`, capturing), not one per heading: it keeps the wasm
  small.
  Rows are 30 px and only those in view
  (and 20 beyond) are drawn; a chosen row has the accent's soft background, the focused
  item a 3 px accent edge, the keyboard's row a dashed outline. Rows a narrower search
  let go are remembered with it and chosen again when the box returns to it (the same
  words, or parts of them: `query::returns_to`); a single click or Clear selection
  forgets them. A `ShareSplitter` gives
  the grid 15–85 % of the height, 35 % at first (`tyr-h-search`). The chosen items below
  are Document's items (`.doc-item`, the margin, `laid_body`), by each item's own
  document's layout, in the order of the matches; the focused one is marked as in
  Document and scrolled to. Its text and fields are edited in place as in Document; the
  items are kept by id (`For`), so an open editor outlives other items chosen or let go,
  and while it is open the item's reading is not followed. The tree is closed at first, its choice kept apart
  (`tyr-open-nav-search`).
- Change N items… (`change.rs`, ADR 0052; Lucide `pencil`, after Pin chosen, from two chosen
  items on): an `.edit-form` between the search box and the matches, at most half the height,
  scrolling within under its buttons, which stay in view; under 760 px as tall as it is. Top down: the items (five names, all in a
  `details`), a line when others are chosen now, the `.seg` Set a field / Links / Move
  (Move is `moving.rs`'s form in this one, its buttons in place of these), Field / Do / the value in one wrapping row
  of up to 220 px each, the preview (`set` with `check`, 200 ms after typing rests; half as
  strong while a newer one is awaited; its counts before its list), the fields not offered,
  the command, the buttons. Links has a Do of its own (Add a link / Point at another item / Remove);
  the last two ask which links ("3 of 5 items  verifies → SW-1 …", none chosen) and preview what
  `ops/links` says (`pointing::Looking`), whose call is the one made. The
  main button counts the items that change ("Set 9 items") and is enabled only by a preview
  of just what is given; after the write the preview's place lists old → new and Cancel reads
  Close. It keeps its ids apart from Search's choice, for as long as the app is open.
- The builder (`builder.rs`, ADR 0028): a head (Build a query, ×), notes (written by
  hand: starts over; or "Applying rewrites it as: …" for a query it reads but would write
  otherwise), the root group, the query in plain words ("Finds items where …", parentheses
  where CEL's precedence puts them), and the foot (the CEL, Cancel, Apply). A group is its
  quantifier select (All of, Any of, None of, Not all of; Match or Don't match shown only
  for a group mixing and with or) and "the following", its rows, and a foot with
  + Condition and + Group (disabled at the fourth level, "Four levels at most"). A nested
  group is indented with a 2 px `--border` guide line on the left over `--panel-2`. A row
  is a grid: the precedence bracket (4 px), a grip (Lucide `grip-vertical`, drag only),
  the joiner ("where" on the first row, else an and/or select), the body, and ⋯ (Lucide
  `ellipsis`) opening a menu of the moves it can make (up, down, into the group above or
  below, out of the group, wrap in a new group, remove); ↑ ↓ move in the menu, Esc closes
  it and gives the keys back to ⋯, not closing the panel. The menu opens below ⋯, or
  above it (`.qb-menu.up`) when the builder's visible part has no room for it below but
  has above; when it fits neither way it opens below, scrolled into view. A condition is a `not` chip
  (mono, `aria-pressed`; on: accent soft, the condition's controls dashed), the field
  (`<optgroup>`s This item, Counts, Its document, Other items (links)), the link type
  where a count needs one, the comparison (left out where a field has one), the value,
  and "along …" for reaching. Rows of one and-run in a group mixing and with or share a
  2 px accent bracket on the left. Dragging shows a 2 px accent line where the row
  lands, before or after the row under the pointer or at a group's foot; a drop that
  cannot be made (into itself, past four levels) shows none. The tree is drawn again only
  when its shape changes, and the control that had the keys (`data-k`) gets them back,
  after a move the moved row's ⋯. Under 760 px the joiner column narrows, the indent
  halves and the controls wrap.
- Under 760 px everything stacks and nothing resizes; a closed pane is then a one-line bar.

## Components

- **ChoiceBox** (`choice.rs`, `choice_box`): choosing one field or fixed value where it
  reads in plain words (an enum or bool field in the edit and new item forms, the
  builder's field and value). Closed, a button styled as an input (`--control` border, a
  chevron) with the choice's text and the written text faint beside it, named "Field:
  choice", `aria-haspopup=listbox`. A click, ↓ ↑, Enter or Space opens it, a letter opens
  it with the letter typed (no page shortcut fires). Open, fixed to the window beside the
  button (below, or above when there is more room there; placed each frame while open, so
  that a pane that scrolls never cuts it): a filter input, the `combobox`
  (`aria-activedescendant`, `aria-autocomplete=list`) over a `listbox` of `option`s,
  section headings (`role=presentation`) while nothing is typed; ↑ ↓ Home End PgUp PgDn
  move, Enter picks, Esc closes it alone and gives the button the keys back, Tab or a
  click outside closes it unchanged. Typing filters on the text shown and as written
  (the palette's `fuzzy`). One non-generic function taking a `Callback`; native selects
  stay where nothing reads otherwise (item types, link types, comparisons, the
  quantifier). Several values of a field are ticked checkboxes with the faint text.
- **TargetBox** (`finder.rs`, `target_box`): the same box for choosing an item to link or
  refer to, in this project or another its model lists. The server finds the items
  (`ops/find`); the index holds one project's. A row is the key and title, with another
  project's id faint after them (read out: it tells two keys apart). One request at a
  time, for what is typed last; the rows before stay until its answer, and Enter waits
  for it, so that it never takes an item found for other words. Lines under the list
  (`role=status`), which can't be chosen: "12 more: type more of it", "no item matches",
  "not available, so not looked in: demo/cust-b". Any other picker uses `finder` with
  the same three lines.

Rows (tree), cards (Browse lanes), chips (keys that focus their item), status pills
(`s-approved`, `s-draft`, `s-review`), segment buttons, diffs (lines with the changed words
marked, the marks inline in one text span `.dt` beside the sign, wrapping with it; inline,
or side by side in a two-column grid, `.hunk.side`, an unchanged line on both sides and a
removed run beside the added run after it, `.dl.none` filling the shorter side; side by side
at first when the diff is at least 900 px wide, chosen with the Inline | Side by side
segment or `s` and kept in `tyr-diff-side`, always inline under 760 px, where only that
segment hides; the text as Rich text or Markdown, the segment left of it or `v`, kept in
`tyr-diff-text`, Rich text at first: as rich text the blocks that hold no other block
(`md::leaves`: a heading, a paragraph, a list item's text, a table row, a line of code)
compared as the TUI's rendered diff (`rdiff.rs`), in the reading serif, headings scaled
down, list items indented with their own version's numbers, quotes with their bar, a
table's rows of equal columns; the changed words `ins` and `del` inside the HTML, a block
tinted with `+` or `−` and a hidden "added:" or "removed:", its inline code without
the code's own background, framed in the mark's colour, so that the tint and the marks
show through it; a block whose Markdown alone
changed untinted with `≈` in the accent, its title saying so; when only the Markdown
changed a note with a Markdown button; an item made from the document's text, or turned
back into it, says so in the core's words in its head, muted, as "formatting only" is, and
its text is compared with that prose; a long field (the core's `diff::is_long`) below the text
under its name, `.diff-name`, whole, as the text is, one that is not Markdown as written in the
interface's font, `.diff-text.value`; then the short fields in a table and the links; Impact's row adds "(made from the text)" or
"(turned back into text)", muted),
framed blocks for
`<tyr-list>`, `<tyr-query>` and `<tyr-table>`, empty states (`empty_state`: an icon, what is
empty, what to do), and loading (`loading`, `loading_block`: the loading icon at the text's
size, then what is read, a `role="status"`; `--spin-*` tokens: shown after `--spin-delay`
200 ms, a turn in `--spin-time` .7 s with `--spin-ease` `cubic-bezier(.65, 0, .35, 1)`, a
rest of `--spin-pause` .7 s, the name's cycle `--spin-name` 2.075 s, `--spin-lg` 40 px for
the page loader).
The keys help (`?`) draws a `kbd` chip for each alternative (a key, a combination such as
`Ctrl+K`, or a pair such as `↑ ↓` or `Alt+← →`), the `, ` and ` or ` between them as muted
text and a row's context (`Tree:`) as a label above them; its key column is only as wide as
the keys need, at most 11em, wrapping between chips, never inside one; under 760 px the
key stands above its text.

**Report** (`report.rs`): a `.dialog` over the page, opened by **Report…** (`button.sm`, the same
function at each of its three places) and from the palette. Under the heading with its ×: of several projects the one
shown, then Baseline | Change as radio buttons with what each is in muted words, the version's field (mono, its
label and placeholder by the kind), the checkboxes, and two buttons in place of a choice of format: **Save as
HTML** (`.primary`, Enter) and **Save as Markdown**, then **Cancel** (**Close** once there is a file). What can't be had is absent, never disabled.
Under a rule, in a `role="status"`: the loading line; or the file's name and size, **Save it again** (a real link to the same
bytes), the report's verdict line, uncommitted changes, and the command in a wrapping code box with **Copy**; or the refusal in `.error-text`.
These stand only beside the options they are of. Both buttons are `aria-busy` while one is made and keep
the keyboard. The dialog has every key while it is open: Esc closes it, Tab goes round in it, no
command of the page runs; a press beside it closes it. Its width gives way to the window.

**Model perspective.** A head with **Summary | Source** (a `.seg`, `v`; the Source has its
own address, `?view=source`, the Summary none), then **Edit** or Read-only; an edit not
saved shows a `--warn` dot on Source while the Summary is shown, and its text, check and
conflict stay. The view is positioned (`.model-view`), so that the cards' hidden labels
(`.vh`, absolute) scroll with the pane, never the page. The Summary: name, id and version
control muted; a contents row (`.mt-toc`, a `<nav>`, sticky at the pane's top from 760 px, static below; type names in
mono) whose anchors and the type names in the sections scroll the pane, not the window,
through one delegated click (`summary::follow`), the target below the row; then
**Traceability**, **Coverage and review**, the item and link types and autolinks. The
matrix (`.mt-matrix` in `.mt-scroll`, which scrolls sideways; the row headers sticky at its
left): rows are the types that write links, columns those they link to, both in trace order
from tyr-core (`model::trace`), another project's types as `project:` muted and the type;
a cell names each link in mono with pills, `required` (accent on `--accent-soft`), `wanted`
(`--warn` on `--warn-soft`), `reviewed` (`--ok` on `--ok-soft`), its words in a tooltip; an
empty cell is hatched with `aria-label` "no link". Rules with an open side and the types no
rule traces are lines under it. **Diagram | Matrix** (a `.seg` beside the heading, kept in
`tyr-model-trace`; the Diagram at first from a 760 px window, else the Matrix; only the one
chosen is in the page): the diagram (`model/diagram.rs`) is SVG text set with `inner_html`,
every name escaped, classes only (no `style=`), so the theme colours it. A box per type
(`.n`: name in the accent's 12 px mono, "N items" or "no items yet" in 11 px muted; another
project's dashed on `--panel-2` with its project as caption; the untraced in a last row at
.6 opacity), 7.3 px per character + 24 wide, 44 high, 28 apart, layers 72 apart,
upstream at the top (`trace::layers`: a cycle broken where few links turn, a type as
near its neighbours as that allows). The layout (`model/diagram/layout.rs`, the Sugiyama
steps) puts boxes on even ranks and, on the odd ranks between, each line's label and the
points where lines pass: a line that skips layers passes each between the boxes (12 px from
them, straight past a box layer), so no line crosses a box or another's label. Ranks are
ordered by barycentre sweeps with transposition (the best of up to 24, the swaps counted
only on the two nodes' arcs), then each rank's x is solved exactly towards its neighbours
(isotonic regression; long lines weighted to run straight). One line per pair of types
(`.e`), both directions in one with an arrow at each target: a path from the lower box's top
through its points to the upper's bottom, vertical at each point, so it never leaves the gap
it is in; ports spread in the order of the next point; `req` solid accent, `warn` dashed
`--warn`, `plain` `--control`; a self link a loop at the box's right, the box keeping room
for it and its label before the next one. Its label (link names, 11 px mono on a `--panel`
rectangle, an `--ok` dot before it when reviewed) sits on the odd rank nearest its middle;
lines into one box with the same label and look join under it, where their label is, and
go on as one trunk with one arrow (`data-j`). Arrows are in user units, so a wider line
keeps them. A legend (`.mt-legend`) and a note with a
link to the Matrix follow. **The model's event types** (`describe::events`, the core's words) stand
in a last row of their own, joined to every type they are about: `.n.ev`, corners of 22 px, the
label in the sans, under it the links its results follow ("through verifies"), "annotates" without
an outcome, no number; lines `.e.judge`, 1.25 px dotted in `--muted`, with neither arrow nor label
(the tooltip says "unittest: judged by Test results"), laid out as the others, so that none passes a
box or a label; the untraced types then have a rank too. A type only an event type names gets its
box in that row. The box leads to its card, its tooltip and name say the rule; under the pointer or
focused it also lights the lines its results follow (`data-way`, the `data-l` of each) and
their boxes. No colour of a verdict, no count, and the legend says "the rule, not a result": the
drawing must never read as "tested". Under the Matrix `.mt-judged` says the same (Event type |
Judges | Counts for | From runs). The svg is a `role="group"` named by its `<title>` and described
by a `<desc>` listing every edge in words; this project's boxes are `<a href="#type-NAME">`
(Tab, a focus ring on the box, the Summary's delegated click), another project's are not
links; each box's name adds its lines ("sw_req, 12 items: refines sys_req; verifies from
test; its card"). Each line is a `<g class="ed">` with its sentences as `<title>` (the
tooltip), a transparent 14 px `.hit` path that takes the pointer, the line and its label;
`data-a`/`data-b` name its boxes (`data-t`), `data-j` its junction, whose trunk is an
`.ed.trunk` of its own. Hover by CSS alone (where the device hovers): the line 3 px, its label on `--accent-soft`
with an `--accent` border, the rest at .3 opacity (`:has`). The delegated handler
(`diagram::light`, on `.mt-diagram`) lights more (`.on`, the svg `.lit`, the rest at .3):
a line, its two boxes and its trunk; a box under the pointer or focused (Tab), its lines
and the boxes at their other ends; a tap on a line keeps it lit until the next tap
(`data-pin`, the line `.pin`), a tap on a box follows its link. Opacity eases in 120 ms, not under reduced
motion. Lines are no tab stops: a box's focus says them. It keeps its size and scrolls sideways in `.mt-scroll`. Coverage rules (`.mt-oblig`): tyr-core's sentence, its
type names as links in the accent and link names in `code`, then the pill, `covered/total`
in mono and Check's `.bar`, "none written yet" for none, and "N not linked" linking to
Search with the rule's query; under 760 px the counts go below the sentence. What a rule's
exceptions excuse follows over the full width (`.mt-except`, muted, `--t-sm`), in `tyr
coverage`'s lines, also in Check's coverage table (the number first with its bar below, then the
sentence, which breaks after each `_`, then what is not linked); `no item needs it` stands for the numbers
when that is all. A rule that
could check nothing says "not checked" once, with the project not available. Then a card
per item type in the model's order (`.mt-card`, `id="type-NAME"`, the anchor the type names
lead to): the name in the accent's mono, "N items" linking to Search (`type == "NAME"`,
"no items yet" muted), where its items are written in small muted mono at the right; facts
(`.mt-facts`, a `<dl>`): Key, Links to (`link → types`), Linked from (`types link it`), each
with its `required` or `wanted` pill, Template, Wording, Text (its autolinks); then its
fields (`.mt-fields`: name | values | marks): enum values as mono chips (`.mt-val`), a
pattern or a derive template (`= …`) as code, another type in mono with a number's range;
the marks as pills in tyr-core's order and the terminal UI's words (`describe::FieldMark`),
`required` (accent), `unique` (outlined on `--panel-2`), `shown` and `several` (tooltip
"multiple: true") plain, `not in review fingerprints` outlined, then `derived` (outlined on
`--panel-2`) and `autolinks: …` outlined. In a pane under 760 px a field's name, values and
marks stack and the column heads hide. Then tables: link types (direction `↑ up` / `↓
down`, a repeated name "″ same", coverage pills, `reviewed`, the number of links), then the event
types and sources as cards (`#event-type-NAME`, `#event-source-NAME`; facts Targets, From, Outcome,
Counts for, Out of scope; Default event, Commit in, Expected), then tables again: external
projects (path, items, links from here, `read-only`, `unavailable` in `--warn`), the
documents' fields (a card's field table), autolinks and layouts. The cards and these tables
are HTML text set at once (`model/cards.rs`, every name escaped), not a view per element,
which would cost the wasm dearly. A model that does not load
shows its error and a link to the Source.

**Two people change the model** (`model/both.rs`, SW-WEB-71). `Edit` is the text being edited and
the one place that decides: `follow` takes the file as it is now, as `edit::on_change` decides for
an item's text (Take, Rebase, Merged, Ask), whoever brought it: the project's change or a refused
Save. The words and the buttons are the item's: a `.notice.both` over the text for what was merged
("Save writes both") and one for what Keep mine undoes, which stands until the text is saved or
dropped, each with its number of lines; a `.banner` with Compare, Keep mine and Use theirs
while the user has to choose, Save off meanwhile. **Compare** is of lines, not of words as for an item
(`wdiff` gives up on a text of a model's length): two columns of hunks as the Log draws them, They
changed and You changed, in `.lines` of at most 300 px, stacked in a pane under 760 px. The draft
keeps where it started, what was merged and what is undone, beside the hash. A text box knows only
LF: `Edit::text` always has the file's own line ends (`diff::with_line_ends_of`). When the text is
changed under the user, `caret.rs` keeps the caret, the selection and the lines in sight at the same text.

**A place in the Source** (`model/place.rs`, SW-MODEL-32). Read and edited, the file stands in
`.numbered`: a `pre.nums`, hidden from readers, beside the text, both 12.5 px on lines of 20 px, neither
wrapped; the text box takes its numbers along when it scrolls and is as high as the window leaves, so
that the check's words and the buttons stay in sight. Lines come from the server (`ops/model_lines`),
about the very text shown. An error has a `button.link` "line N" after each of its lines for each line of the file
it is about, two where a name stands twice. **Source** (`.mt-src`, muted, at a card's right; behind a link type's name) on what is
written in this file, none on what is taken from another project: reading, a bar of `--accent-soft`
marks the line, in the middle of the pane, as long as the text is the one it was found in; editing, the
caret goes there and nothing is chosen, which a letter typed would replace. The address stays `?view=source`: a
line in it would be another tomorrow.

- **Making items of text** (`itemize.rs`, ADR 0039): Document draws an editable part's
  prose block by block (`prose_blocks`, `part`), each block's first element `data-b` and a
  handle before it (`.blk-h`, Lucide square-dashed-text, "choose this text": the click
  chooses, it makes nothing yet, unlike an editor's `+` that inserts a block; 16 px,
  `--muted`, in the margin 32 px left of the text, so that it and its focus ring stay
  clear of the chosen blocks' bar, the document's left padding (16 px; 8 px and a 24 px
  gutter in one column) leaving room for it; shown on hover, focus and while chosen,
  always under `hover: none`). A table's stands before the box the table scrolls in, which
  would cut it off.
  Chosen blocks (`.chosen`) are tinted `--accent-soft` with a 3 px `--accent` bar on the
  left, set on the drawn elements, not by redrawing. The bar under the document bar
  (`.choose-bar`, sticky, `--accent-soft`) says what is chosen ("2 paragraphs, 1 heading
  chosen") with **Make items…** (primary), **Let go** and the keys; after a make it names
  the items and offers **Turn them back into text** while the document drawn still has
  them (an item removed in any way goes from the bar once a drawing no longer shows it;
  another document drops them all). The form (`.make-items`) stands right after the last
  chosen block, the part drawn as two `.md[data-part]` around it while it is open; it is
  rows of label | control: the split as a segmented control with counts (`.seg`), the
  type, a title for one item without a heading, the key once, each required choice as a
  select starting on a disabled "Choose…" (`.unchosen`: `--warn` border), the required
  links alike, the target the nearest item of the type in the document has first and named
  so ("N-1 Show the time (as R-2)"), never chosen: a wrong trace is worse than a question;
  then the preview (`.items-preview`: #, title with its mark in `--warn`, first
  line faint, an input per value each item needs) and the command (`pre.cmd`). **Make** is
  disabled, its tooltip and a note naming what is still to give, until every choice,
  value and link is there; Ctrl+Enter makes, Esc closes. Its state lives in reference-counted
  signals of its own (no view owns them). While it is open the document waits with
  changes, as for an editor. With something given in it, Esc and Cancel say "Escape or
  Cancel again drops what you typed" (`.notice`) first, beside the buttons, which stay
  where they are, and another New item, a block's
  handle or a text's Edit shows this form, saying it is in the way, instead of its own.
  Why a write was refused is said in the form (`write_in_form`), not in a toast, which
  would lie over its buttons; the keyboard goes to the field it is about.
- **New item** (`itemize/new_item.rs`, ADR 0051) stands beside a heading's words, not in the
  corner, where the text's Edit is, and not in the heading, whose name it would change: a
  `sm ghost` button after it (`.md-h.beside` is `inline-block`), below a long heading. It is
  always shown (`.always`, muted) where no item stands in the heading's own text, since that
  is where people look for a way to add the first; else on hover and focus, and always under
  `hover: none`. Its accessible name is `New item under Limits`. The document bar has New
  item (`sm`), and an empty document "Nothing here yet." with the button.
  New after and New downstream (the item pane) open the same form. The form is the one
  above with its title, the file (downstream or without a document: a text field with the files the type may be in, in the
  core's order, `ops/files`, asked for once for each type and never while typing), the
  place (a select of the core's words; plain text when there is one; in a source file every
  place, opened on the one the core says, `Outline::start`), type (when there is a
  choice), title and text, which are set once, so that another type keeps them, then the key,
  the required fields in the model's order and the links, and last **More fields (3)**, a
  `details` with the optional ones in the same rows (`field_row`): a select starting on
  "None", boxes for several values, an area for several lines, else a line whose placeholder
  says what it takes. Folded or not is kept (`tyr-more-fields`); a value in one of them, or a
  refusal about one, unfolds it. A value held that the model has no longer is an option of
  its own, chosen ("ccc: no longer in the model", `.unchosen`), or a ticked box in `--warn`:
  the browser would show the first option in its place. It counts as missing ("Give another
  Part first").
  New like this… (`itemize/like.rs`) is the same form with what `ops/like` says filled in. Two
  muted small lines stay under the title: what is filled in and not, and who links to the item
  (New after has the button Fill in as SW-1 there). At the end of a row whose value is still the
  original's stands `as SW-1` (`.as`, muted, `data-as`), of a link `as SW-1 · to review`; it is
  hidden, not redrawn, when another value is given, so that the row keeps the keyboard. Several
  links of one type are one option. Start from the text of SW-1 (`sm`) stands beside the editor's
  switch while there is no text; `The text is still that of SW-1` (`--warn`) beside Create.
  Where no document is shown (`start`: Browse without an item, Document's page without a
  document, the empty tree; in Go to), New item (`sm`) opens it on that page (`Ask::File`,
  `or_page`), asking for the file as downstream does. In an empty project "No documents yet."
  (`--muted`) stands before the button, or the reason nothing can be written in its place.
  Under the file a line says what is wrong with it (`file_note`): muted while it has no
  ending yet, in red once it names a file the type may not be in. For a new Markdown file
  **Document title** follows, required.
  The model changed on disk draws the form again, alone (`form_body`'s own closure), and a
  toast says so where it asks for something else. Whoever draws a form's controls again
  calls `keyboard::keep` before it: the control that has the keyboard has it again at the
  same letter, found by its tag, `data-*` and label (`keyboard/keep.rs`), else the field in its
  place, never a button. Only a form that opens gives its title the keyboard; back from another
  perspective it is where it was left.
  It stands where the item will be (`stand`: below a part, `slot`, or within a
  text) and does not move when another place is chosen; when that document is not the one
  shown, on the item's page in Browse, below its text (`on_page`; built once). One left
  with something typed, or found after a reload, has a line over Browse and Document
  (`unfinished`, `.left-form`: "New item after SW-1: not finished, what you typed is kept.")
  with **Continue** and **Drop it**, one line per draft; it does not open by itself. Of
  items made of chosen text the line lasts while the page does. The keyboard goes to Title, Tab from
  there into the text, after Create to the item, after closing back to the button.
  The text (`text_row`) is the item editor (`mode_switch`, `rich_editor`), its headings off on
  the first line (`Headings::Below`): that is the title, which a pasted heading fills when it
  is empty. While empty a muted line below says that the template's text is written.
- **Split…** (`splitting.rs`, ADR 0064) takes the place of the item on its page in Browse, as the
  text's editor does (`page`), in three numbered parts: the pieces, the two texts beside each
  other from 680 px of the form, and the links. Every row (`.deal`) has its three answers at its
  right end, below it under 560 px: native radio buttons drawn as `.seg` (`.dealt`), so that
  Tab goes from row to row and the arrows through the answers. They are set, never drawn anew
  (`parts` holds no answer): the row keeps the keyboard. The state is the core's `split::form::Form`,
  which is the draft too; each part of the page is a slot (`data-part`) that one effect fills when
  its HTML changed, and only the two editors and Edit are views, for the wasm's size. The foot
  sticks to the page's end with Split, Cancel and what it waits for, so that the count of reviews
  is seen while answering. Split waits as `aria-disabled`. Text selected in Document is offered in
  the bar chosen text has (`part_bar`); its letters are counted in what is shown, and the core
  finds the pieces by them. **One per piece** (`data-each` on the form) puts a row for each new item
  (`ones_html`: number, title, the text unfolded in a plain box) in the place of the title and the
  editor, and boxes in the place of a link's three answers. After it a line (`.split-done`) with the core's words stands where the
  lines of what is not finished do, until it is closed: a toast would go while it is read. It is
  kept in the tab (sessionStorage), so that a page loaded again still offers **Undo the split**; the
  server says after each change whether that is possible, and the button goes when it is not.
- **A form's command** (`effects::command_view`, `.command`; a chapter's form has the same in HTML) is a
  `pre.cmd` with **Copy** at its right, both gone while there is nothing to do; **Copy** alone
  while a new item still lacks an answer. It is whole (ADR 0075),
  wraps at any character and scrolls from 10em on, so that the buttons below it stay; it keeps its place while the
  form is typed in. Where there is no command, why stands in the box, without **Copy**.
- **Move…** (`moving.rs`, ADR 0051) is a form in the item pane under the actions, as wide as
  it: File, Chapter and Place, each a select under its label (`.move-item`), since a tree of
  headings and a list of places are too much for one; the headings are stepped in by three
  no-break spaces a level. It opens on where the item stands, the keyboard in Chapter, **Move**
  disabled and "SW-1 is there already" beside it; a chapter chosen starts on its last place.
  The last file is "a new file…", which shows a box for its path in place of Chapter and
  Place. The places come in the document's order, the title of the item each names behind it
  (`after SW-1 · Too hot`); a source file has no Chapter. The command shows once there is something to move;
  the form then scrolls so that its buttons stay in view.
  Document has **Move…** in the item's margin beside **Edit** (`.margin-tools`), shown and
  hidden as that is: only the ↕ icon, its name in the tooltip and for screen readers, since a
  second line of buttons would stretch every short item; in words under 760 px, where the margin
  is a line of its own. It and Go to's command (`ask_from`) focus the item and open the item
  pane, as a drawer where it has no room; closing the form gives the keyboard back to the
  button and closes that drawer. Its state is kept outside the pane,
  which every change draws again. After the move the item is shown where it is now, with the
  keyboard (`land`).
- **A chapter's menu and its form** (`chapters.rs`, ADR 0053). Every heading of a document that
  can be edited has a ⋯ (`.chapter-more`, `icon sm ghost`, "More for the
  chapter Limits") after New item, shown as that is on hover and focus, always under `hover:
  none`, and while its menu is open; the document's own stands in its bar. The title's **Move…** is
  `aria-disabled` with the reason. It is HTML in the part's string, one handler for all
  (`itemize::click`). The menu (`.chapter-menu`, a `role="menu"`, the
  look of the query builder's; one in the text, one in the bar) lies over the text from where the ⋯ stands, to the left or
  upwards where there is no room; it takes the keyboard, ↑ ↓ go round, Escape gives it back.
  The form (`.move-chapter`) stands below the heading as New item's does, one form open at a
  time, in the look of an item's Move… with its File and new path: Place in one select,
  stepped in by level, "(here now)" at its own, the core's sentence on the places left out below
  it; then what the move does as `ops/chapter` says it (`.does`), the links it breaks in a
  `details` (open up to five), and the command. **Move** is `aria-disabled` until what is shown is a
  look at what is chosen in the project as it is now, and sends that look's `expected`. The
  form is one string of HTML with a slot per part (`FORM`, `shown`), each written again only
  when it changes: views cost the wasm about 20 kB gzipped more.
  **New chapter…**, **Rename…** and **Write text…** are kinds (`Kind`) of the same form, with its
  draft, its lines of what is not finished and its write. New chapter… shows Place and one box,
  Heading; Rename… the box in place of the heading, which is hidden (`:has`), and the links as
  Move… does; the name is selected, Enter in the box writes. While a form is written it takes
  no more typing and keeps the keyboard. Write text… has the text editor (`text_box`, shared with an
  item's text and **Edit**) between Place and the buttons, as wide as the text. Opened from the
  document's bar the form stands at its end.
  Cancel and Escape close at once, as an item's Move… does, but for what is typed (a new
  chapter's heading, other words for one, a text), which the second one drops; left in another way, what was
  chosen has its line (`unfinished`) and its draft (`chapter/`). After the move the ⋯ of the chapter has
  the keyboard, its heading in the middle, clear of the bar (`.choose-bar`) that says what was done, with the links
  to change as buttons (`open_at`); without links it goes with the next document or the next write,
  which with links takes only its words; a link goes when it is mended.

## Behaviour

- **Names and values in plain words** (ADR 0037). Reading views (cards, the item pane's
  fields, Document's lines, margins and pills, Search's headings and cells, tables, the
  Model's type cards) show field names, and enum and bool values where the model asks,
  through `words.rs` (`name_view`, `value_view`, `status_pill`, `column_text`), which reads
  the model's `display` (`Store::display`, tracked: a view drawn before the model comes
  draws again). Where the text shown differs, the text as written is its tooltip; a type
  card puts the written name in code beside a name that reads apart. A status pill keeps
  its colour class by the value as written (`s-review`). Forms (the edit and new item
  forms), Search's columns menu and the query builder show them so too, with the text as
  written faint beside one that reads apart (`.written`: `--muted`, mono, `--t-xs`,
  `aria-hidden`, not for a change of case); what they write and the queries they make keep
  the written value. Diffs show names and values as written: the change made to the file.
- **Click to select.** A row or card that stands for an item selects it when clicked
  anywhere: tree rows, document items, the inspector's links, check, coverage and impact
  rows, activity rows. Its own controls (chips, links, ×, buttons) stop the click. A click
  that ends a text selection does not select (`selecting()`). A file row opens its document;
  a check row without an item opens its file. A `suspect-link` or `unreviewed-link` row
  has a `button.mini` **Review** (`Icon::Review`) between its message and its place: it
  opens Review at the row's item (`review_at`; by id while the index lacks it), titled
  "Open KEY in Review (5)"; under 760 px the row's place goes to a line of its own.
- **The tree is folded around the focus.** Groups start folded; the focused item's path is
  unfolded for it alone (`Folds::shown`, folded again when the focus moves on from outside the tree unless the
  user unfolded it; a group the user folds or unfolds becomes the user's) on every focus
  move, layout, filter or obsolete change, and scrolled to the
  middle when out of view, at once (`tree.rs`). Only the navigator scrolls the tree
  (`scroll_to_focus` leaves it and the pins alone); its rows are placed absolutely in a
  box as tall as all of them, and `overflow-anchor: none`, so the browser never moves it
  to follow a row. A row clicked or stepped to is kept by its place (`KEPT`,
  `tree::path_of_row`): an item under several parents stays where it was chosen, nothing
  unfolds or scrolls for it, and ↑ ↓ step from that row, as in the TUI. Fold all keeps
  only the path to the row kept, each group's other rows behind an "N more" row (by
  files every directory and file stays listed, folded: only the focus's file is cut to
  its row);
  Unfold all opens every group (a mode, `tree::Mode`, not a list of every group). Folds
  are kept by place (`NavRow::place`, the ids from the root down), as in the TUI: an item
  under several parents folds and unfolds in each place alone, so a row unfolded never
  pushes the one clicked away. Obsolete items hidden are not in the tree (`tree::roots`,
  `path_to`): an item whose upstream items are all obsolete is a root, and so is the first
  item of a circle of links that no root reaches, by the rule both UIs share
  (`tyr_core::graph::tree_roots`); the key's tooltip says why (`tree::root_note`).
  The tree ends at `tree::MAX_DEPTH`; a row "More below: show its trace"
  (`NavKind::Deeper`) says so, focuses the item above it and traces it in Current. Nothing is saved. The tree is one tab stop, as Current
  (`aria-activedescendant`, a dashed outline on the keyboard's row; twisties and file
  links `tabindex=-1`): `tree::key_step` maps ↑ ↓ (j k), Home, End, PgUp, PgDn, ← →,
  Enter and Space to a row to go to, fold or choose; an item row reached focuses its
  item (as j k elsewhere), a file or "N more" row is kept by its place (`cursor`).
- **Ready-made filters are sets.** Problems and New since you looked (as the TUI's quick filters;
  its "Changed since …" is another, since a version) keep the
  ids of their items when chosen (`Store::tree_set`, `tree::quick_set`), matched as the
  tree is built: no query is written or run. Problems follows the check as it changes;
  New since you looked keeps its items until let go (looking at one would take it out of the tree). Each button shows how many items it keeps
  and is pressed while chosen (`aria-pressed`, again to let go); the filter box shows a
  chip "Problems · N" with ×, Esc or Backspace in the empty box removing it, typing
  replacing it. A query typed in the box says "Reading…" until it is answered, never
  "Nothing matches the filter" before.
- **The item pane follows the chosen row.** It shows the focused item, the one the
  address names. Choosing a row about an item focuses it (Review: the link's source; Impact,
  Check: the row's item); a row about no item (a commit, a file's problem) does not.
  Another project's item is focused in the project shown, as `PROJECT:ID` (or `PROJECT:KEY`)
  in the address, since both may hold one id; what the index, the check and the pins say by an
  id is not said of it, and its place leads into its own project.
  Entering Review or Impact chooses the focused item's row, else the first row, focusing
  its item (`row_for`); the Log chooses its first row (the uncommitted changes, else the
  last commit). A row is chosen once the project's items are read: an address naming the
  item by key waits for them (the diff says "Comparing…"), and the first row is
  chosen only when the address names no item, or one the list does not hold, or the
  items could not be read (`row_for`, `Focus::Pending`). A row chosen replaces the
  browser's history entry; a chip clicked adds one. Chips and references carry the
  address they go to, for hovering and a new tab.
- **The item pane's sections fold** (`shell/folds.rs`, `folds::section`; SW-WEB-78). The `h3` holds
  a button (`.fold-head`: Pinned's chevrons, the name, what it says; 26 px high, folded headings
  32 px apart) and beside it, never in it, the section's own (**Edit**, **Add link**). Always said:
  Problems' errors and warnings, each with its mark in `--err` and `--warn`, and the lists' counts;
  only folded (`.only-folded`): links "to review" and "missing", and the item's outcome in a run. The
  choice is kept per section, for all items (`tyr-item-folds`: the names of those not as at first);
  nothing opens by itself, also not Problems for an item with an error, or the pane would jump
  while rows are stepped. `held`: a section with a form open, or a question of the actions, is open and its button
  `aria-disabled`; a new form in the pane goes into the memo of its section. What is folded is
  `display: none`, not taken away; `keyboard::head` gives the section's button the keyboard that would go
  to one folded away. The heading is drawn once, so that a change of the item leaves the keyboard on it.
- **The item's text is in the item pane** (`item_text`, SW-WEB-79), the first section, so that Check,
  Impact and Log need no other view for it. Where the text stands beside the pane anyway
  (`inspector::beside`) it starts folded; that is a section of its own to the browser
  (`text-beside`), so opening it in Browse changes nothing in Check. It is what `show` gave for the
  item, asked for once, and never the one before it. In the body's serif, headings 1.1 em; a table,
  code or formula too wide scrolls alone, the pane has the one vertical bar. Higher than 8 lines
  (`folds::HIGH`, 168 px, measured: an image or a table has no lines to count) it is cut with a fade
  (`.cut.clamped`) and Show all / Show less, afresh for the next item; the keyboard or a footnote
  below the cut opens it. An item of another project names no items as missing
  (`Read::Elsewhere`), and in the header `.insp-copy` says, in `--warn`, that the copy read may not be
  the version the model names.
- **The text is edited where the item is.** The item pane's actions row is Key, Id and
  **Edit text** (ghost, Lucide `pencil`, `aria-keyshortcuts="e"`; an item of this
  project, not a document, in a writable project), in every perspective. It and `e` call `edit::open_text_editor` on the
  item (`e`: the focused one, as the TUI's `e`; no element is clicked by its id): the
  editor opens in place in Browse, Document (an item written in the document shown) and
  Search (an item read below the matches), else in Browse on the item
  (`edit::editor_route`). Opening the text closes the same item's field editor.
- **↑ ↓ (j k) step the list shown.** In Log, Impact and Review they choose the list's next
  row or the one before, in the order drawn (Impact's groups), as a click on it does
  (focusing its item), and scroll it into view; elsewhere they step the tree's item rows
  from the row kept (`views::ORDER`), in Search the matches. The view drawn registers its list
  (`views::steps_list`); `stepped` is the step, shared with the tree's.
- **Autolinks are for reading.** A mention the model's `autolinks:` matches (ADR 0031)
  is a link, `target="_blank" rel="noreferrer"`, wherever text is read (`markdown_read`,
  `plain_read`: item pane, Document, Search, prose, fields of several lines), by the
  rules of the item's type or field; a mention that names an item of this project or one its
  model lists stays as written (`state::names_an_item`: the index's keys, its rows' other unique
  values and ids, and `Store::others`, those projects' read once per revision).
  Editors (rich text, prose, forms) and agents' messages render with `markdown`, which
  never adds one: saving unchanged text writes the same bytes. The Model perspective
  lists the rules.
- **Images of the project stand in the text** (`![alt](x)`; `md::image`, `pictures.rs`) in Browse,
  Document, Search's reading view and the item pane's text: `.picture img`, at most as wide as the column and the image
  (`--width`) and 66 % of the window high, on `--picture`, white in both themes, since many are black
  lines on nothing. Its box has the image's proportions (`--ratio`) before it is loaded: the sizes are
  asked for (`ops/images`) with the text, before that is drawn, so nothing moves below it. The tip is
  its description; a click opens it alone in a new tab. One that can't be shown is a chip in
  `--warn`, "image not found: x (alt)"; one that fails while it loads becomes that too
  (`pictures::start`), never the browser's broken picture. Everywhere else, in headings,
  tables and lists, and for another website's image (never loaded; a link to it) it is a muted
  chip, `image: alt`, its address as the tip. A view that shows images passes the file its text
  is written in (`markdown_read`'s `from`); the others pass none.
- **A formula is drawn where a text is read** (`tex::mathml`, ADR 0020 "Formulas"), as pieces between
  which its line may break (before `=`, `+`, `−`), a block centred; a piece still too wide
  (`.math-wide`) scrolls by itself. Its source stands before it unseen (`.math-src`,
  `aria-hidden`, `.no-find`): that is what is copied, since the drawing can't be selected. One
  that isn't known is its source as code with a dashed line below and the reason as its tip, a
  block with the reason in its label. Editors and diffs show the source with its dollars.
- **A code block's label** (`.code-label`, `--t-xs` mono, muted) is its language and title, as in the
  terminal UI (`markdown::fence_words`). Editors show none.
- **Footnotes** (`md/notes.rs`): the number leads to the note and `↩` back, by
  `keyboard::to_note`, with no step in the history; both take the keyboard and show it by
  `--accent-soft`. In a document drawn block by block a note stays where it is written.
- **No link in a link**: inside a link's or reference's text (`Resolve::in_link`) an address, a
  reference or a link is its text.
- **Nothing else of the project is served as a file.** A document's front matter is a muted
  `pre.front`, as written (`md::front_matter`). In a document's prose a relative link to a Markdown file of the
  project is an in-app link (`a.doc-link`, `shell::InDoc`): Document opens that file and
  scrolls to the heading its anchor names; any other relative link stays an inert span.
- **An alert's kind shows three ways** (`> [!NOTE]`, by the core's `markdown::alert`): its
  label, a 14 px icon before it (`md::alert_icon`: Lucide `info`, `lightbulb`,
  `message-square-exclamation-point`, `triangle-exclamation-point`,
  `octagon-exclamation-point`) and the colour of label, bar and pale ground: Note
  `--accent`, Tip `--ok`, Important `--violet`, Warning `--warn`, Caution `--err`; never by
  the colour alone. A title follows the label ("Warning: Safety review"). The text stays
  `--text`. In a diff only the bar has the colour (its kind as the tip): a ground would read
  as added or removed.
- **One line stays one line.** Rows meant as one line (tree, links, queues, activity, the
  path in the document bar, the outline) never wrap: long text ends in an ellipsis and the
  whole text is in its tooltip. A path is cut at its start, so the file name stays.
  A field of several lines (`text`, `markdown`, ADR 0027) is the exception: below its name
  across the item pane (`dt.long`, `dd.long` span both columns), cut as the item's text
  there is, with Show all / Show less; below the item's text in Browse and
  where the layout places it in Document and Search, as a block under its name in small
  capitals (`field_blocks`), Markdown in the text's serif. Its Edit opens the text editor
  for the field (`text_editor` with `field`), in place in Document and Search, else in
  Browse (`Store::field_edit`, `edit::edits_in_place`); the rich editor then offers no references.
- **The rich editor's toolbar** has three groups: inline marks (Bold, Italic, Inline code) |
  blocks (Paragraph, Heading, lists, Quote, Code block) | Reference, then the hint. Editing
  a document's prose, Heading is four buttons, Lucide heading-1 to heading-4
  (`wysiwyg::LEVELS`; tooltip and name "Heading n (## at a line's start); again: a
  paragraph", level 4 "not in the outline", which lists 1–3), the caret's level
  `aria-pressed` (accent-soft); pressed again it makes a paragraph. They are the toolbar's
  `tool` buttons, not a view of their own: each view or attribute more in the editor
  copies its view in the wasm. An item's text keeps one Heading (h2): its heading is the
  item's. Its
  buttons never shrink: the toolbar wraps, the hint moving to a row of its own (an ellipsis
  only when that is too narrow). Code block (`wysiwyg/code.rs`, also `/`, and ```` ``` ````
  alone in a top-level paragraph then Enter or a space) makes an atom
  with its source open, the caret at the end of the opening fence (after a typed language,
  on Enter, at the code).
- **Quotes and line breaks.** A quote holds paragraphs (`wysiwyg/quote.rs`): Quote puts
  the chosen blocks in one, pressed in a quote it takes them out, Enter on an empty line
  leaves it, as in a list. Shift+Enter is a `<br>`, written as a backslash at the line's end
  (`rich::Inline::Break`), drawn so in every view; in a heading, one line, it starts a
  paragraph.
- **Typed marks** (`wysiwyg/mark.rs`): the closing mark of `**x**` or `` `x` `` makes the
  element, the caret after it in a text of its own (a zero-width space, which Backspace steps
  over). `*x*` stays: it would close on the first `*` of `**x**`'s last two.
- **A paragraph selected whole is changed alone** (`wysiwyg/select.rs`): a triple click's
  selection ends at the start of the next block, so before anything replaces it (`trim`, in
  every key, paste, cut and tool) its end goes back to the end of the last line it holds text
  of. The break between two lines selected alone stays, and so does Ctrl+A.
- **Undo is the editor's own** (`wysiwyg/history.rs`): a step is the content after a change
  and the caret before it, 100 of them, a pause's (1 s) typing in one block joined; a rule
  (`- `, `# `, `**x**`) is a step after its marker. A block's source keeps its text area's undo.
- **Paste goes through Markdown** (`wysiwyg/paste.rs`): HTML, parsed apart from the page,
  is read as the editor's own content is, written as Markdown, read as blocks, and those are
  put in, never the HTML. After a block kept as source the caret goes to the line after it, a
  new one if need be: beside the block it would type at the text's start.
- **A formula in the editor is one piece** (`Inline::AsWritten`, `.as-written`): its source with the
  dollars in the style of code on `--panel-2`, without the accent of a reference, its tip saying
  that Markdown changes it. A `\$` shows as `$` in the same style. Written back byte for byte;
  `$$` blocks are atoms, shown as written. `rich/lines.rs` writes an edited block like the text
  it came from: line breaks, spaces, and the escapes the user wrote; `rich/marks.rs` keeps a list's
  markers, held by a test of thousands of lists. `wysiwyg/chip.rs` does End, Enter,
  Backspace and Delete beside such a piece or a reference, where the browser goes wrong.
- **What rich text can't keep is Markdown** (`rich/kept.rs`, `edit::EditorMode`): the
  reason stands under Rich text | Markdown in the warning colour (`.mode-why`, a status),
  the kept choice stays, and Rich text pressed again tries again. The keyboard goes along
  from an editor that turns.
- **Lists and tables at the caret.** `/` List of items… and Table of items… open the
  builder below the editor in insert mode (`build::insert_form`: List | Table, no
  Reference tab or Place, **Insert**, the Markdown it inserts in a `pre.cmd.source` and
  "rows filled when you save (tyr check --fix FILE; none with write_results: false)"; Escape closes it); Insert hands the tags
  (`block_source`, tyr-core's `refs::new_block`) to the editor, which puts them as an atom
  in place of the empty paragraph the `/` was typed in, else after the top-level block at
  the caret. A block not filled yet is a
  `.tyr-block.unfilled` frame (accent border on accent-soft): "Table of items · query `…`
  · tyr check --fix fills it when you save" (`md::unfilled`), below the atom's Edit source.
  The save then runs `assign_ids` on the file (`edit::needs_fix`).
- **Derived values are marked, never edited.** A derived field (ADR 0026) carries Lucide
  `sigma` after its name, its template as the tooltip on name and value; the field form
  leaves it out and names the derived fields under the inputs. Without a value it shows
  "—" and the item's fields it needs (`edit::needs`).
- **A form takes the keyboard it opens with.** Whoever opens it (`keyboard::to`, `within`): an
  item's text (caret below the title, no scrolling), its fields (the title first), a link
  (the target), the query builder and the model's text; a one-shot flag (`edit::OPENED`)
  keeps an editor drawn again from taking it. While the focus is in a form (`shell::FORMS`),
  on its buttons too, letters are no shortcuts; Escape, Ctrl+K and Ctrl+F stay.
- **A key on the bare page goes to the open form.** A form used last (`data-form`, the key of
  its draft) gets what is typed once the keyboard is on nothing, on `#main` or on what holds
  the form (its heading clicked, a control drawn again): at the caret of the text last
  written in, Escape and Ctrl+Enter as from there (`keyboard::stray`). Tab, PgUp, PgDn, F-keys
  and the other Ctrl keys stay the page's. A mouse press outside every form (not on a toast or
  the find bar), Go to and another place shown end that.
- **A typed word is no command** (`keyboard/letters.rs`). A letter within 200 ms of another,
  different one is dropped, and what follows at that pace; `e` and `R`, which edit and write,
  wait 150 ms for a next letter and act only on the item or link shown when pressed. The first
  `R` or click after another changed a text of that link marks nothing
  (`views/review/reworded.rs`). `j`,
  `k`, digits, arrows and the same key again never wait (`jje`, `3f`, `5R`). A toast says it
  once per page. Both rules hear a key before any list's own keys do.
- **An open editor outlives changes.** Document builds its body untracked: only a document
  read again builds it again (Search's reading view: only the item let go; an editor on
  an item no longer read there, or in Browse no longer focused, closes, its draft kept,
  so it never opens again on its own), so a change elsewhere (the project's revision in `hello`)
  leaves an open editor and its unsaved text alone. A restored draft is never replaced by
  the item's text: it differs from what is on disk, and the banner asks.
- **A form follows its item, it is not drawn again.** The item pane's body is built once per
  item, type and model (`Shows`); its head, lists and actions are drawn again with each
  answer, the forms get it as a signal. The field form follows field by field
  (`follow_field`): an untouched one takes the new value, one changed on both sides gets a
  row below it (`.field-clash`: `--warn-soft`, a 2 px `--warn` edge; "Changed meanwhile to
  *X*." **Keep mine** **Use theirs**) and Save waits, saying why beside it. When the body has
  to be built again (another model), the field with the keyboard gets it back at the same
  letter. An item deleted meanwhile leaves its open form, with an alert and Save off.
- **A changed key.** The field form starts with the key (`.key-field`: the input, **Next
  free** beside it), but the keyboard starts in the next field. Below it `.key-says`, a
  status, says what the key typed affects once typing has rested for 250 ms (`change_key.rs`,
  `set` with `check`), or in `--err` why it is refused; Save is never off for that, the
  server decides. What stays to be done by hand is a box below the fields after the save
  (`.key-left`: `--warn-soft`, a 2 px `--warn` edge) until **Done**, also after other items
  were shown. The index remembers the
  keys items had since the page was opened (`Index::find`): the address takes the new key in
  place, no entry added, and the history finds the item; rendered text does not
  (`Index::named`), as such a reference is broken.
- **The keyboard goes back.** One rule (`keyboard::after`), for everything that closes, saves
  or is drawn again: the keyboard is on, in this order, what the user has gone on to; the
  control that opened it, if it is shown; the item or chapter it was about; the perspective.
  It lands again when the project's change draws that anew, for 5 s or until the mouse is
  pressed. Nothing scrolls. A new button that opens a form carries `data-opens`, by which its
  form finds it; no other module calls `.focus()` (a test).

  | What closes | The keyboard is then on |
  |---|---|
  | The text editor of an item (Save, Cancel) | the item |
  | Fields, Add link, Insert reference…, the model's text, Search's builder and help | the button that opened it |
  | Text between items | its Edit button, else the text |
  | A chapter's form, and the bar after a chapter's change | the ⋯ of its heading |
  | New item, Make items: made; cancelled | the new item; the button |
  | Move…; Change N items… | the item, else the button; **Change N items…**, else the matches |
  | Point at another item…: done; cancelled | the pencil of that link |
  | A link removed | the next link's ×, else the one before, else Add link |
  | An item deleted | the tree, on the row of the item now focused |
  | A list or table removed | the block after it |
  | Mark reviewed, No…: answered | the list, never the next link's button, which the same key would press |
  | Go to, the pins: something chosen | the item or document gone to |
  | Go to, help, activity, find closed without a choice | where it was, a text at its caret |
  | The emptied search box, by Escape | the matches |

  A question in place of its button (`confirm_view`: Mark obsolete… while active items link to
  the item, Delete…; Turn back into text, where more than its key goes; Unlink?; Remove list…) starts on **Keep** or **No**, which like Escape
  gives the button the keyboard back.
  A question open (`Asking`) stays when the item is read again.
- **A refused save** is said where it is: at the field the message names, until its value is
  another one, else above the buttons; no toast.
- **Escape and Cancel are one way out** (`leave.rs`, `Leave`): at once when nothing was typed,
  else the first one asks ("Escape or Cancel again drops what you typed", `.notice.leave-asks`,
  after the buttons, which stay under the pointer; in place of the hint there, scrolled into
  view) and the second drops it with its draft; typing on takes the question back. A list, a
  menu or a popup of the form takes its Escape first, a builder open in it its Cancel too, and
  over an item's text the find bar and a drawer. While a save is on its way they close the form
  and keep the draft, should it be refused; the model and a change of many items wait. What is only
  chosen (Add link, Move…) and **Use theirs** ask nothing.
- **Ctrl+Enter saves every form** and its button's tooltip says so (`leave::saves` presses the
  form's `data-save` button, from its other buttons too; what disables that holds for the key). Enter
  in a box of one line saves as well where the form has no text to write: the fields, Rename…,
  Move…'s new path. In New item it goes from the title on to the text, as Tab does.
- **Texts not saved are named** over Browse and Document (`unsaved.rs`, with the lines of what
  is not finished, `.left-form`): "Text of SW-7: not saved.", "Rationale of SW-7", "Fields of
  SW-7", "Text in FILE", each with **Continue**, which opens that form where it belongs, and
  **Drop it**. More than three are a `details`, "5 texts not saved". Not named: what is open on
  the page, and a text of the document shown, which says so at the text. An item that is gone
  has **Copy it** in place of Continue.
- **What is typed is kept.** Every form writes its draft at every change (`drafts.rs`: one
  key per item, field, form, text of a document or model, in the browser's storage, with a name after it that only one
  window writes to, `KEY~NAME`) and drops it
  when it is saved, cancelled or as it was at the start. Opened again it is filled with it
  and says "Your unsaved text from before is back." (`.notice`), with the form's own choice
  when what it started from changed. **Each window has its own** (`drafts/window.rs`): the
  session's storage remembers which, also over a reload. What another window typed is read where it stands (`open`) and taken over by the
  first letter; the window it was typed in writes it again when its form is still on the page (`data-form`, which every
  form with a draft carries), and both say once "Another window has this open too: each keeps what is typed in it".
  Cancel drops this window's (`drafts::drop`), a save the one it sent (`drafts::saved`): what is typed while it
  is on its way stays, and the form goes on. A line's Continue and Drop it are about the draft at its place (`take`, `discard`);
  a second one of the same is "Another text of SW-7". **Drop it**, for a draft not shown, asks once
  more in its own words ("Really drop it"). Where it waits, its button says so: "Edit text (unsaved
  draft)", "Edit (unsaved)" (also in a document's margin, `.edit-item.unsaved`; shown without hovering), "Add link (unfinished)", a dot (`.mt-dot`) on the Model tab. A
  draft goes 30 days after it was last typed in; a full or blocked storage is said once,
  and the draft then lives as long as the page. Escape with something typed asks once more.
- **Old content is never shown as current.** While the project can't be read any more (a model
  left invalid: `ServedProject::broken`), a bar in the frame, under the header and over
  every perspective (`OldBar`, `--err-soft` with an `--err` edge), says that what is shown
  is from before HH:MM, with the error (scrolling past about five lines) and **Open the
  model**, once it has been so for 2 s (a model being edited is often invalid for a
  moment); the check chip says "Check is old" in `--warn` at once. The same bar says
  "Signed out." when the server was started again and no longer knows the window, with
  what to do. Only its first sentence is an alert. A window that was away, or whose
  server was started again, reads everything again (`Store::read_anew`), and the same model
  read again draws nothing again.
- **The last copy is offered, not dropped.** Under that bar a second one (`kept_bar`,
  `--warn-soft` with a `--warn` edge) says what tyr still has of a folder that went
  (`ServedProject::kept`), in the core's words: all items while it is gone, at the moment the
  bar above says so; those that are not back afterwards, until they are or the user lets them go. It
  says "items only" each time, and never sounds as if the folder could be given back. **Save…** is a
  link with a button's look, so that the browser saves the file and says so.
- **The first page starts with how far the project is** (`views/overview.rs`, ADR 0063): a
  `<dl>`, the names of the lines at the left, their rows at the right, under 760 px the name
  above its rows. Words, numbers and tones are the core's (`HowFar`); the page breaks a row
  only between two parts and gives each number the address its `Open` names. Nothing is
  green, as in Results. A link there is text underlined in `--control`, so that a block of numbers
  is no block of accent. Asked again on a revision and on the `results` event of this window, the older lines
  stay meanwhile, with the doubt that Results has (`results::doubt`). It never waits: neither for a judgement
  (`judging…`) nor for the projects below it (`overview/using.rs`), which are asked for ten
  at a time once its own numbers are there, and change their order only when all are counted.
- **A change read does not move the view.** Document scrolls to the focused item when
  another file or item is shown (`views::should_scroll` on the `DocPlace` scrolled to
  last), never when the same document is read again after a change on disk, by an agent or
  in another window: the reader stays where they are.
- **Find marks, it does not change the page.** Ctrl+F in Browse and Document opens a bar
  over the view's top right (`find.rs`); matches are painted with the CSS Custom
  Highlight API (`::highlight(tyr-find)` in `--warn-soft`, the current one in the accent),
  so the editors and views are untouched, and what the view hides is not searched.
- **Read little, read again what changed.** The index (`state/index.rs`) holds what the tree,
  lists and cards show, read with `list --select` (`INDEX_COLUMNS`); an item's text and
  fields come with `show` when it is shown (`Store::detail`, kept by hash; the item pane's
  answer fills it). A `changed` event that follows the index's revision reads again only
  the files it names (`Index::apply`), and with them the check and the links to review
  (`read_check`; reading the whole project reads them after its items, so that a first
  list never names an item the index lacks); a missed revision reads the whole project.
  Reads queue, never overlap. A document read is kept (eight) and read again only when a
  change concerns it (`concerns`). Review's diff is read again only when its target
  changed (`diff_key`: its hash and file) or after a commit, not for every revision (a
  target in another project, with every one); Log's and Impact's follow the revision. The
  tree's children and roots are computed once per index: nothing walks every item per
  item. `?perf` (or local storage `tyr-perf`) logs timings.
- **A wait says what it waits for.** While a view reads what it will show, the loading icon
  and its words stand in its place, the TUI's words where it has them ("Comparing…",
  "Reading links to review…", "Reading history…"), else "Loading…". A diff panel shows
  an answer only when it was read for the row now chosen (`diff_shown`): after another
  row is chosen it says "Comparing…" until that row's diff is read, never the diff of the
  row before. Nothing shows for
  the first 200 ms, so a quick read does not flash; the mark turns and rests, or pulses
  under `prefers-reduced-motion`. The page itself (`index.html`, `#boot`) shows the mark
  and the name turning at `--spin-lg` 40 px above "Loading tyr…" from the first paint,
  before the app's code has come;
  the app draws nothing until the server has answered `hello`, then removes it, so it is
  one loader throughout; when the code cannot be loaded, `boot.js` puts why in its place.
  While anything is read or written, the top bar's mark and name turn the same way (Icon,
  above), so a wait shows even where its view is closed.
  Nothing is said to be absent before it is read: the empty tree says "Reading items…"
  while the project is read (`Store::reading`), and Check and the check chip say
  "Checking" until the check is read for the project (`Store::checked`), not "No
  problems" or "Checked"; a read or check that failed says why instead (`Wait`,
  `tree_note`, `check_note`). Search's words say "· reading…" with the icon until the
  server has answered which items' text or fields hold them; meanwhile, when no title or key
  matches, the matches say "Searching…" rather than "No items match". In-memory work
  (the palette, Ctrl+F, the tree filter, word matching) shows none.
- **Search reads only what it shows.** Words are matched in the index as typed (a few ms
  for 5000 items: no request); a query runs on Enter, as `list` with `select: ["id"]`,
  200 at a time, the next page read as the rows in view near the end. The added columns
  are read for the rows in view, after they stop moving (100 ms), cached by hash, and again
  when an item or the columns changed while they were read (`Asked`); the
  chosen items' text and placed values in one `list` (`select: [id, hash, laid, text]`),
  not a `show` each. A later search, a choice or a view closed drops what was asked
  before (`latest::Latest`) and ends its request (`AbortController`), so that the server
  stops working on it; the item pane, Document, Impact and a diff do the same when something
  else is chosen (`effects::resource_for`), but read what only changed again after its
  answer. A write is never ended. A match found only by its fields says so at the right of
  its title, muted (`in Acceptance`, `.found-in`), and the count says how many are. The chosen items no longer matched
  are let go only when typing rests (700 ms), so that typing a query word by word does
  not lose them; for words only after the server's answer for the text, and never when
  that request fails (the status then says the matches are of titles and keys only); under 760 px the parts stack in 85vh,
  the matches keeping their share.
- **Pins go where the tree goes.** A pinned row's click is its tree row's (Browse shows the
  item, Document opens its file and scrolls to it, Review and Impact choose its row by
  `row_for`); a document opens in Document, another project's item in its project, another
  project's document in Document there; the item pane's toggle is pressed for another
  project's pinned item too (matched by id); the rows are links (`href`), so a new tab
  works. They keep the user's order: dragging the grip (a 2 px accent line where it lands)
  or `J` `K` on a row moves it at once, then through `pin` with `at`. The rows are one tab
  stop (the focused item's, else the first): ↑ ↓ (j k), Home and End move between them,
  Enter goes, Delete or `p` unpins (as in the terminal UI's list); drawn again, they keep
  the keys on the tab stop. A pin no longer there cannot move. `p` pins or unpins the
  focused item (in Document without one, the document), the notice saying "Pinned SW-BRK-3
  (4 pinned)" and the core's note (more than 100, say); `'` opens the palette on the pins
  alone ("Go to pinned"), and the palette lists them first while nothing is typed. The list
  is the core's: read after hello and on a switch of projects, replaced by the server's
  `pins` event (another window, the terminal UI, `tyr pin`); this project's rows take their
  key and title from the index, and one the index no longer holds is shown gone. Pinning
  from elsewhere: the item pane's header has a toggle (Lucide `pin`, `pin-off` while pinned,
  `aria-pressed`, named "Pinned", its tooltip "Pin (p)" / "Unpin (p)"; a document's pins its
  path); Search has **Pin chosen** beside Clear selection (the chosen items in the order of
  the matches); an agent's request card has **Pin these** (every place naming an item or a
  document, `Place::pin_ref`) and a pin on each such place. **Read together in Search** (the
  Pinned ⋯ menu, the palette) searches `id in [...]` for this project's pins with every one
  chosen, so that they read one under the other. The notice names up to three pinned, else
  how many, and those already pinned.
- **Current follows the focus from outside, keeps its root for a choice inside.** A focus
  move from the tree, a link, the palette, Document or a request traces from the new item;
  a row chosen in Current (click, Enter) focuses its item where the tree's row would (this
  project's in the perspective, another project's in Browse there) and the section stays
  as it is (`inside`: the route it goes to is its own). `.`, the header's crosshair and
  the palette's Trace from here trace from the focused item; `.` on a row, from that row.
  The list is one tab stop (`aria-activedescendant`, a dashed outline on the keyboard's
  row, kept by its place, so a change read again leaves it on its row; "Reading…" and "No
  links" are disabled tree items): ↑ ↓ (j k), Home, End, ← → fold, unfold or go to the row
  above, Enter. The trace is
  read with `trace` (all of upstream, two levels down, both at once), one read at a time,
  the latest root winning when it ends, so that stepping through the tree sends no pile of
  reads; kept per root and revision (24 kept), so a step back shows at once. A new root
  keeps the rows before for 200 ms, then "Reading the trace…" with the icon at once
  (`.waited`: no second delay); a revision re-reads and keeps
  the rows meanwhile, as do groups read below. Folds are the section's own, reset for a new
  root; nothing scrolls the tree for it, and Current scrolls itself, its item a third down.
  Folded or with the navigator closed, nothing is read.
- **Removing asks.** The × of a link asks "Unlink?" in place; deleting an item asks too. A deleted
  item gives the focus to the item before it in its file that is not obsolete, else to the one
  after, else to none (`Index::beside`), never to an address that names nothing; a new item is
  focused by the key the answer gives.
- **A change by others is told in numbers past three.** "added SW-3; changed 12 items": keys up to
  three of a kind, then how many, the model first; an added item without a key counts too. The
  row's `title` names all. The notice waits until the items are read, which gives the added ones
  their names.
- **Activity says what is new.** A row of a change by an agent or on disk is new until it
  is opened (a click: it focuses its first item) or "Mark all seen", and while one of its
  items is still marked ● (a row naming no item stays new until opened, and its cursor
  says it can be clicked; a row no longer new stays seen when a later change marks its
  items again): its summary is in weight 600 after a leading ●, and screen readers hear
  "New: …"; a seen row keeps the ●'s cell empty, so that the columns line up. The user's
  own rows and another project's are never new; that one's row names its project and files
  ("Pump: changed a.md"), as the app holds the names of the project shown only, and leads to
  its first item there. An event with no items and no files makes no row: a project used here
  changed, which has its own; a warning notice says how much more check finds, if it does.
  The header counts the new ones ("N new"); "Mark
  all seen" clears the rows and the items' marks, and is disabled with nothing to mark. A
  removed item loses its mark, and so do the items of the project shown before. Rows are
  keyed by their number (`For`): opening one or a new change leaves the others, and the
  focus, in place. Clear (Lucide `list-x`, "Empty the list (the ● marks stay)") empties
  the list and keeps the marks, so that the badge and the filter New since you looked stay true; then
  "Cleared" says how many items are still marked, and the focus moves to Close. The feed
  takes the focus when it opens; Esc closes it. A foot line says what it keeps: the last
  100 changes since the page opened (nothing is saved). Under 760 px the header wraps.
  A row says how long ago it came, as `ago` words it ("now", "12 s", "3 min", "2 h",
  "4 d"), counted again when the feed opens or changes and every 30 s while it is open.
  An agent's request card says its age in the same words, as the TUI does.
  The rules (new, settled, marked, kept) are `tyr_core::api::activity`'s: the store keeps
  one `Feed`, its rows and marks, as the terminal UI does. `A` opens and closes it, as in the terminal UI (`a` too).
- **A write tells what it did.** A notice names the item (or the link reviewed) by key; when
  the check finds something about it, the notice is a warning (`--warn-soft`, the warning
  icon), not an error: the write went through. Errors stay for writes refused. A save whose
  references tyr then fills in (`write_text`) is one notice, told after both writes; a second
  write refused is an error beside it.
- **Notices stay out of the way.** They stand in `.corner`: the page's top right corner
  under the top bar and its banner, in one column 400 px wide with the agents' requests and
  the activity, below those, so that a notice that comes or goes moves no button of theirs.
  Under 760 px they stand at the window's top, as wide as it is. They lie over drawers and
  dialogs, the requests and the activity below them. `state/notices.rs` holds the rules: the
  oldest first, a new one below, three at once, or, where the one that the mouse or the
  keyboard is on is the last of them, one more below it. The oldest plain one gives way,
  never the newest; an error or a warning waits instead (`later`) until there is room, its
  time standing, and a line under the notices counts those ("1 more to read"). The same
  words again take the place of the first. The one the mouse or the keyboard is on and those
  above it neither move nor go, and show 2 s more when left. Close (`x`) stands at each
  one's right end; a click on it leaves the keyboard where it was, a key moves on to the
  next notice's Close, else to the item shown.
- **What was made stands a third down** the document (`views::show_selected`, as `L`): the item
  created, the first of the items made, one moved.
- **A list or table whose query fails says why** in its frame, below the rows written before
  or in their place: `(query: …)` in `--muted`, the words of the item pane's Problems
  (`md::query_fails`). Only where a text is read: an editor's text is saved.
- **Commands in a message are code.** Errors, notices and problems are drawn by
  `shell::said`: what stands between two backticks is `<code>` (`md::code_spans`), the rest
  escaped text, no other Markdown. In a notice the code has no ground of its own, only an
  edge in the notice's text colour.
- **Stacked means one column no wider than the window.** Under 760 px a stacked grid is
  `minmax(0, 1fr)`: a `1fr` column grows to its widest nowrap row and pushes past the
  edge. The frame (`.app`) is `minmax(0, 1fr)` too, at every width, so that a long
  title in the tree or the item pane cannot stretch the top bar.

Text colours keep 4.5:1 against the backgrounds they are shown on, in both themes; the test
`colours_have_contrast` (`src/shell.rs`) checks it.
