# ADR 0023: Requests to point the user at places

Status: accepted (2026-12). Replaces `tyr navigate` / `tyr_navigate`.

## Context

An assistant working beside a person in the web UI or the terminal UI could point them at
**one** item, file or perspective, with a plain note, and learned nothing afterwards. After
a piece of work it has more to show: the items it changed, the link it made that should be
reviewed, what a change reaches, the problems left in a file, and a message saying what it
did and why. The person may look at once, much later or never; the assistant must not be
held up by that, and should not be left guessing whether the person saw the request.

## Decision

- **One name, `point`.** `tyr point`, MCP `tyr_point`, `POST /api/v1/point`, the wire's
  `PointRequest` and `Event::Point`. "Navigate" named the mechanics and suggested that the
  UI moves on its own, which it never does. The old name is dropped, not kept as an alias.
- **A request is a message and places.** A Markdown message (at most 2000 characters) and
  1–20 places in the order to visit them, each with a note (at most 300). The shorthands
  `item`, `file` + `line` and `perspective` make one place, as before.
- **The kinds of places are one list in the core** (`tyr_core::api::point::KINDS` and the
  `Place` enum): item, document, perspective, link, change, problems. From it come the
  MCP schema (one object whose `kind` says which fields it takes), `tyr point --help`,
  the server's checks and the label every UI shows. **Adding a kind** means: a variant and a
  `KINDS` entry (additive, never a changed meaning), the server's check of it, its label,
  and a `match` arm in each UI, which the compiler demands. A window older than the kind
  reads it as `Unknown` (serde's `other`) and says it cannot show that place, instead of
  dropping the request.
- **The server checks before anyone sees it.** Items exist and are written back by key, a
  link exists on its item, a file exists, a change needs `vcs:`. The command line checks
  the shape first, so that the refusals are the same without a running UI.
- **Nothing waits, nothing is pushed to the agent.** The answer comes at once, with the
  request's id. The agent asks `status` when it comes back to the work; there is no
  callback and no blocking call, because the person may never answer and an agent cannot
  sit in a tool call for hours. The status tells "never shown" (`windows_shown` 0: no UI
  was open) from "not answered", and its text says not to wait or ask again.
- **The server keeps requests, in memory.** The last 50, the answered ones dropped first.
  A window that opens later gets the open ones in `Hello` and counts as one that showed
  them. Requests are not written to disk: they are about the work at hand, and one surviving
  a restart would be noise. A status for a request no longer known says why it may be gone.
- **Requests age honestly.** The server records each place's items with their hashes when
  asked. When the project changes, a place whose item changed is marked "changed since";
  a link no longer waiting for review is settled as "already reviewed" (or "no longer
  there" when it is gone). A request whose every place is settled becomes `stale`: it
  leaves the ⚑ count but stays listed.
- **The person's answers are shared.** A place seen and an answer (`later`, `dismissed`,
  `done`) go to the server, which sends the request to every window again, so that another
  window ticks the same place. The same places from the same sender replace its open
  request; `withdraw` takes one back.
- **No nagging.** A request shows once (a card, or a line in the TUI's status line), then
  only in the ⚑ count and list. Nothing moves without the person's click or key.

## Several UIs

Added 2026-12. The web UI and a terminal UI started with `tyr tui --mcp` may be open for the
same project at once; at first only the first to start was found, through one discovery
file, so a request reached one of them and the other never heard of it.

- **Every serving UI registers itself.** Each process serving a UI writes a file of its own
  in the user's private runtime directory, `ui-<project>-<pid>-<port>.json` (which UI, its
  port on 127.0.0.1, its token, its pid and its server's instance; readable by the user
  only), and removes it when it stops. A reader removes a registration whose process no
  longer runs, whose port refuses the connection, answers its token with 401 or answers
  as another program (a UI that was killed), and keeps one that does not answer in time.
- **A token goes only to the UI registered.** Every answer of the server names its
  instance (the header `tyr-instance`). A reader first asks the port without the token
  and sends the token only when the answer names the registered instance; an answer
  without it is not taken. Another program that took the port of a killed UI never gets
  its token or a request (added 2026-12).
- **A request goes to every registered UI.** `tyr point` reads the registrations on each
  call. The first UI that answers makes the request's id; the others get the same places
  with that id (`request`, 12 hexadecimal digits). A UI already holding the same places
  under an id of its own keeps the given one as an alias. Every UI gets the request, even
  one with no window open: a window opened later gets it through `Hello`.
- **Answers are shared across UIs.** The server knows nothing of the registry: the caller
  gives it a relay, called with each answer given there (marked `relayed: true`, with the
  aliases), which posts it to every other registered UI. A relayed answer is not passed on
  again.
- **One status from all.** `--status` asks every UI and merges: the strongest answer wins
  (done, dismissed, later, open), withdrawn if any UI says so, stale only if every one
  does; a place is seen if any UI saw it; the windows are summed. `--withdraw` goes to
  every UI. The answer to a request names the UIs with a window open ("the web UI
  (1 window) and the terminal UI"), and its JSON lists them in `uis`.
- **Not done:** a UI that starts later does not fetch the requests the others hold; and
  the requests stay in memory, per UI, as before.

## Consequences

- Scripts and agents calling `tyr navigate` or `tyr_navigate` must use `point`.
- Each UI handles every kind: a new kind is a compile error until each does, with a
  fallback (another perspective and a note) where a project cannot show it, such as a
  change without version control or a link in a project that reviews none.
- Requests are lost when the UI server stops; the status says so instead of guessing.
- Pinned items (ADR 0032) follow the same rule: an agent reads them (`tyr_pins`) and
  points at items; only the person pins, from a request card's "Pin these" among others.
