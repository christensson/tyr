# tyr web UI: design

A tool for reading and judging requirements, often changed by AI agents: dense, calm, and
quick to scan. Text is the content; colour only carries state.

## Colours (CSS custom properties in `static/tyr.css`)

| Token | Light | Dark | Role |
|---|---|---|---|
| `--bg` | #f6f7f9 | #0f1115 | page behind the panes |
| `--panel` | #ffffff | #161a20 | navigator, inspector, cards |
| `--panel-2` | #fbfbfc | #13161b | code, table heads, hover |
| `--border` | #dfe3e8 | #2a2f37 | lines between panes and around cards |
| `--control` | #848c96 | #687180 | edges of inputs and buttons (3:1 against every background, WCAG 1.4.11) |
| `--text` | #1b1f24 | #e6e8eb | body text |
| `--muted` | #57606a | #9aa3ae | labels, link types, secondary text |
| `--accent` | #1d4ed8 | #7cacf8 | keys, links, focus, the ● mark |
| `--accent-soft` | #e8efff | #1d2a40 | focused rows, active tabs, chips |
| `--err` / `--err-soft` | #a40e26 / #fde2e1 | #ff8a8a / #3a1d20 | ✗ errors, removed |
| `--warn` / `--warn-soft` | #875a00 / #fff1d6 | #f0b429 / #362a10 | ! warnings, suspect, draft |
| `--ok` / `--ok-soft` | #166b2e / #dcf5e3 | #3fb950 / #15301d | passing check, approved, added |
| `--ins` `--del`, `--mark-ins` `--mark-del` | | | diff lines and changed words |

The semantic colours are the TUI's: ✗ red, ! amber, the accent for keys. The theme follows
`prefers-color-scheme`; the header's Auto / Light / Dark button overrides it (kept in
localStorage, set before the app loads, so there is no flash).

## Type

- Sans for the interface (IBM Plex Sans, else the system's), 14 px / 1.5.
- Mono for keys, ids, paths, link types and code (IBM Plex Mono, else the system's).
- Serif for titles and document headings (Source Serif 4, else Georgia): the document reads
  as a document.
- Scale: 11 (labels), 12–12.5 (secondary), 14 (body), 17 (item titles in lists), 24–26
  (the page's title).

No fonts are embedded yet: the stacks name the fonts and fall back to the system's.

## Space, radius, shadow

- 4 px grid; panes have 16–20 px padding, rows 2–6 px.
- Radius 6 px (`--r`), 10 px for overlays.
- Shadows only on overlays (palette, help, activity, toasts).

## Layout

- Header 48 px: project, perspectives with their keys and counts, search, the check chip,
  Live / Offline with the count of unseen changes, theme, help.
- Body: navigator (240–300 px) | perspective | inspector (300–360 px).
- Under 1100 px the inspector moves below the perspective; under 760 px everything stacks.

## Components

Rows (tree), cards (Browse lanes), chips (keys that focus their item), status pills
(`s-approved`, `s-draft`, `s-review`), segment buttons, diffs (lines with the changed words
marked), framed blocks for `<tyr-list>`, `<tyr-query>` and `<tyr-table>`.

Text colours keep 4.5:1 against the backgrounds they are shown on, in both themes; the test
`colours_have_contrast` (`src/shell.rs`) checks it.
