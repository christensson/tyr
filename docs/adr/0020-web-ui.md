# ADR 0020: A web UI, and a server for it and for MCP over HTTP

Status: accepted (2026-12). Amended 2026-12: the principal is threaded through every request
("Who asks, as built"). Amended by ADR 0056 (the workspaces share one copy of each project).
Extended by ADR 0051 and 0053 (what forms ask). Amended 2026-12-29: the project's images are
served ("Images"), and formulas are drawn ("Formulas"). Amended 2026-12-31: what is held of a
folder that went ("Items of a folder that went"), and what `--readonly` covers ("Read-only
covers the assistant").

## Context

tyr has three front ends: the CLI, the MCP server (stdio) and the TUI. People who review
and maintain requirements, often written or changed by an AI assistant, want to read a
specification as a document, see what changed while an assistant works, review suspect
links and edit text without a terminal. Assistants that are not started by the client
(a shared agent, a second editor) want to reach the same project over the network.
The plan is in `docs/plans/web-ui.md`.

## Decision

- **`tyr webui`** serves a browser front end from the same binary (cargo feature `webui`,
  on by default). The browser app is written in Rust with **Leptos (client-side
  rendering)**, compiled to WebAssembly and embedded in the binary. It is a front end like
  the TUI: the same operations, words, rows and opt-in absence (ADR 0003, `tyr-ux`).
- **`tyr mcp --port N`** serves MCP over Streamable HTTP (feature `mcp-http`, on by
  default). `tyr webui --mcp` and `tyr tui --mcp` serve the same endpoint beside the UI.
  Its tools run in the server's hub, as the web API's operations do (added 2026-12): a
  read on the published snapshot, after a look at the known files and those the watcher
  named since its last rescan, so that it sees an edit made a moment before (the
  agent's own, in file mode; where no watcher works, a file's first tag shows at the
  next walk, as in ADR 0030); a write under the hub's
  gate (`Hub::run_then`), published once with the source MCP and the actor "the agent
  (MCP)". A call the hub cannot run (a project it does not serve or could not load, a
  write in an external the model marks `readonly: true`) runs on its own as on stdio, and the hub walks after it.
  Before, every call scanned the project as on stdio and every write was followed by a
  walk of the hub: a write held the lock about twice as long as a web write, the web's
  writes queued behind those walks, and a walk that came first credited the agent's
  write to the disk. MCP over stdio still scans per call (ADR 0005).
- **Crates, dependencies pointing down:**

  | Crate | Role |
  |---|---|
  | `tyr-core` | Domain and operations, unchanged in role. Compiles to `wasm32` as well, so the web app shares the wire types (`api::wire`: answers, events) and can reuse the core's types and pure functions. The app reads operation results as JSON values first and adopts typed results where it pays, since each costs wasm: a test holds the names it reads to the core's schemas (`names.rs`); it renders Markdown with its own escaping renderer. |
  | `tyr-server` (lib) | The hub of workspaces, authentication, Host and Origin checks, the HTTP API, events, the file watcher, the embedded assets, and the mount of the MCP endpoint behind its token check; the endpoint itself is `tyr`'s (`mcp.rs`). No UI knowledge, no Leptos. |
  | `tyr-regex` (lib) | What `tyr-core` calls of the `regex` crate, over one engine, for the wasm build only ("One regex engine"). |
  | `tyr-web` (wasm) | The Leptos app: all UI knowledge. Not a default workspace member; built by `cargo xtask web`. |
  | `tyr` | Subcommands and the MCP server, on stdio and HTTP; `webui` and `mcp-http` are features that pull in `tyr-server`. |

- **One HTTP route per operation:** `POST /api/v1/projects/{project}/ops/{name}` with the
  JSON arguments of the registry. The kind gates writes, status codes come from the error
  kinds. What the web needs beyond today's operations becomes a registry read operation
  (with a CLI command and an MCP tool), not a private endpoint. Three exceptions answer
  the question of a form, which has no use on a command line: `ops/places`
  ([ADR 0051](0051-items-under-a-heading.md)), `ops/chapter`, what a change of a chapter
  would do ([ADR 0053](0053-chapters-move-with-their-level.md)), and `ops/find`, the items
  to choose one from in the project and those its model lists. The browser holds the
  items of one project; reading whole externals into it would cost megabytes and need a second
  ranking, while the server has them loaded and ranks as the terminal UI does.
  (Amended 2026-12: there are more by now, such as `ops/results`, `ops/how_far`, `ops/judged`
  and `ops/links`; `docs/architecture.md` lists them. The rule is unchanged: each answers what
  only a UI shows.)
- **Live updates** over a WebSocket (`/api/v1/events`): `changed` (with the source: web,
  MCP or disk, the project's own files, the projects it uses that changed (ADR 0056), and the items added, changed and removed, with the check's counts, taken
  from the check the published snapshot keeps: a write's own findings computed it
  already), `vcs`, `waiting` when a write waits for another writer's lock (ADR
  0022), `projects` (the served projects again, when one can't be read any more, or can
  again: `broken` holds the error and since when, and the last snapshot is served on),
  `point` (a request to point the user at places, ADR 0023) and `pins` (the
  user's pinned items, ADR 0032). `changed` and every response carry the project's
  revision; the client drops anything older than what it has. A project's revisions start
  at the time the server started (milliseconds), so that a window left open over a
  restart takes the new server's answers as newer.
- **The answer to the latest question counts** (added 2026-12). A place of the app that asks
  the server again before it is answered asks through one type, `Latest`: the tree's filter,
  the builder's preview, the link chosen in Review, the pins, the forms that place or change
  items and (amended 2026-12) Search's results. A form has one question for its files: a
  file chosen and a change of the project ask the same one, and a pure function says what
  its answer means (`Moving::read`, `Asking::read`). With `Latest` an answer is handed over
  only while no later question was asked, the place still waits and its project is shown, so
  no form has to judge an answer, or can forget to. A view reads through
  `effects::resource`, one read at a time, by a loop of its own: Leptos's resource can miss
  a choice when a view that reads it follows that choice too. The answer to a write is never
  dropped: the user must hear of what was written. Whether an answer still fits what the
  form shows stays the form's own rule.
- **A read ends with its client** (added 2026-12). A read, and only a read
  (`Operation::stoppable`), runs for as long as someone waits for it
  (`Hub::reading`): the request of a client that left is dropped, an MCP client cancels its
  call, and the server, told to stop, ends the reads that still run after 2 s, answered
  as `busy`. How a read stops is ADR 0005. A write goes on, also one that
  still waits for its turn, is published and is told to the other windows, whoever left. The browser app drops no request it made: closing or
  reloading the page ends its reads, a newer question doesn't.
- **Local security:** loopback only by default, an exact `Host` check, a same-origin
  `Origin` and a JSON content type on every write, a one-time code exchanged for an
  HttpOnly, SameSite=Strict session cookie; API clients use a bearer token. An
  `Authenticator` trait gives a `Principal` with access per project, so a multi-user
  service can come later without a new API ("Who asks, as built").
- **Build without new tools beyond the wasm target:** `cargo xtask web` runs `cargo build
  --target wasm32-unknown-unknown` and `wasm-bindgen` (the version in `Cargo.lock`), and
  writes the files into `crates/tyr-server/assets/`. A build without them serves a page
  that says how to build them; `TYR_REQUIRE_WEB=1` fails such a build instead (release CI).
  The release build also runs `wasm-opt -Oz` when binaryen is on `PATH` (8 % smaller; the
  size budgets assume the version CI pins), which orders the functions by name before it drops
  the names: gzip finds a copy only in the 32 kB before it, so like functions stand together
  (5 % less to send, the same code). Before that wasm-opt's input is searched for the names of
  libraries that only the program needs, and the build refused when it holds one; `--quick` builds
  without LTO in seconds for checks, with flags that don't name the checkout, so that libraries built in one serve
  another (the release build hides that path). `build.rs` embeds the text files and the wasm gzipped (`src/gz.rs`),
  served as they are to a client that takes gzip.
- **Nothing of the project is served as a file, but its images** ("Images"). A relative link
  between Markdown files opens the linked file in Document, through the `doc` operation.
  Reading fetches nothing from third parties: a remote image is named, never loaded.
- **A report is a file to save, not an address** (2027-01, ADR 0041). The dialog gets its text in JSON and hands it
  to the browser as a download (a `Blob` of a type no browser draws). Rejected: a new tab with the page, which would
  have the text of others run at tyr's own origin, where the session's cookie works; a `GET` with
  `Content-Disposition`, where a refusal comes as a file or a bare page and nothing says that it is being
  made; and a file in the project, on the server's machine, which may not be the reader's.
- **No git writes**: the web UI reads history through `tyr_core::vcs` only (ADR 0007).

## Images

Added 2026-12-29. Until then an image was only named, and a requirement whose point is a
diagram could not be read in the web UI. Now the project's own images show where they are
written.

- **Two routes.** `POST …/ops/images`, a read for the web UI alone, takes addresses by the file
  whose text names them and answers with each one's file, size and version, or why it can't be
  shown, in the words that stand in its place. `GET …/images/{file}` hands one out. Both are
  `tyr_core::api::images`, so that what is refused is refused in one place.
- **What is refused.** A path that is more than names (`..`, a root, a backslash; on Windows a
  drive, a stream, a device), a file whose real path is not inside the project named in the
  address, one whose name and content don't say the same of PNG, JPEG, GIF, WebP and SVG, and
  one over 20 MB. The routes are behind the guard as every one of the API: the session cookie
  is SameSite=Strict, and `Cross-Origin-Resource-Policy` says the same to a browser.
- **An SVG is a program when it is opened.** In an `<img>` no browser runs its scripts or loads
  what it names. By itself it would run as the app, so every image is answered with
  `default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; sandbox` and
  `nosniff`: no script runs and nothing is fetched, and the pictures and fonts written into the
  file show, as they do in the page. The page's own policy is as before (`img-src 'self' data:`).
- **Sizes first.** The app asks for the sizes of a text's images before it draws the text, and
  each has a box of its proportions from the start; otherwise a heading that was gone to would
  move away while the images above it load. The sizes are read from the files' first bytes by
  tyr's own few lines, without a library for images.
- **The address holds the file's version** (its time and length), so that a changed picture is
  loaded again with the next read of the text. No event tells of one: the watcher reads files
  with tags.
- **Not done:** a changed picture makes no link suspect, since a fingerprint covers the text
  (ADR 0006); images of other websites; pictures in diffs, where today's would stand beside a
  text of before.

## Formulas

Added 2026-12-29. Code hosts draw `$v^2$`, and a requirement is read here as there. The web UI
draws it as MathML, which every browser knows, where a text is read.

- **All of a formula or none.** `tyr-web/src/tex.rs` converts a stated part of LaTeX. What it does
  not know, and what people write meaning something else than LaTeX reads (`10^-3`, `t_max`), shows
  the source and the reason. Someone implements what is drawn: a sign too few is worse than no
  drawing.
- **No crate.** Those looked at (`math-core`, `pulldown-latex`) draw nearly all of LaTeX, but some
  faulty formulas as something else, and are larger than the part requirements need. The price: a
  rare command shows as source until it is added.
- **A font comes with it.** Without a math font on the computer letters became boxes. STIX Two
  Math (SIL Open Font License), cut to the characters the converter writes, is loaded only by a
  page with a formula (`unicode-range`; DESIGN.md has the command).
- **What a formula is** is the core's rule for both UIs (`markdown/inline.rs`), so that a price or
  `$HOME` is text in both.
- **The source is never lost**: it is what is copied, and what the editor, a diff, files and
  agents have.

## One regex engine

Added 2026-12-31, with the app 8 kB below its limit of 2.4 MB compressed. The `regex` crate holds
five engines and picks one for each search, for speed on large inputs. In the app, which reads texts
of a few hundred bytes, they were 0.27 MB, 0.10 MB of it compressed.

- **`tyr-regex` stands in for the crate in the browser.** It has the part of its interface that the
  core calls, over the plainest of the five (`regex-automata`'s PikeVM). `tyr-core` takes it under the
  same name for wasm32 only, so no line of the core differs; a method the core starts to use and
  `tyr-regex` lacks fails the wasm32 build. The program keeps the `regex` crate.
- **The same language.** The parser and the compiler are the same code (`regex-syntax`,
  `regex-automata`, at the versions `regex` itself brings), so syntax, Unicode, leftmost-first
  matches and messages are the same. A test compares both, for every expression in the core's sources
  and the repository's models and for awkward ones: matches, groups, replacements and messages.
- **What an expression may weigh is the program's to say.** The `regex` crate also refuses an
  expression whose backward form alone is over the limit. The browser compiles only what the
  program accepted, so that is not copied.
- **Linear too, but 4 to 10 times slower**: on texts of that size 0.3 ms of the 50 that the next link
  in Review takes.
- **Rejected:** `regex-lite` (no Unicode classes, so other matches), the browser's `RegExp` (another
  syntax), and asking the server (a request for each text drawn).

Two other ways to a smaller app were measured and left. *Loading parts later* (the editor, the Model
view, formulas) could give 0.2 MB compressed at most; it needs a tool of its own between the linker and
`wasm-opt` and several files whose names change, and a first press of Edit would wait. *brotli* sends a
quarter less than gzip, but took longer here, Firefox takes it over HTTPS only, and it is one more
dependency. On one's own machine fetching and compiling the app takes 0.04 to 0.1 s of the 0.3 s
until the tree shows: size is kept down so that waste is noticed, not for the wait.

## Who asks, as built

Amended 2026-12. The `Authenticator` seam was in place, but nothing used the principal
it gave: handlers wrote the actor as a literal and the hub guessed the agent from the
source. Now every request carries its principal, so that a service with several users
can be added without changing the operations or the HTTP API (SW-ARCH-11). Nothing
changes for the local user.

- **A principal in every request.** The guard puts the `Principal` it authenticated into
  the request; the API's handlers (operations, hello, events, point) take it. The hub
  runs an operation for a principal (`By { source, who, look, access }`) and publishes
  the change under its name: `changed.actor` and `hello.user` keep their texts ("you",
  "the agent (MCP)"), now taken from `Principal::local()` and `Principal::agent()`. The
  server's own reads for the windows (checking and marking the places of a request) run
  as the local user.
- **Access per principal.** `Authenticator::access(who, project)` says what a principal
  may do in a served project; by default what the project is served for, so nothing
  changes for the local session. The handler asks it and passes it in `By.access`; the hub
  refuses a write when it is read-only though the project is served for writing ("'set'
  changes files, but NAME may only read this project", kind `read-only`). The hub needs
  no authenticator. MCP passes none: its one principal, the agent, has the default
  access, and the MCP endpoint's own `--mcp-readonly` and `--write-externals` still apply; a
  server of several agents asks their authenticator as the web API does.
- **MCP authenticated as the agent.** The MCP token is an authenticator of its own
  (`AgentToken`), checked in the same guard (Host, then token, then a foreign `Origin`,
  with the texts as before). MCP's tools read the principal from the request's HTTP
  parts and run and publish as it, the rescan after a write the hub could not run
  included; the rescan no longer guesses who made a change from its source. The two
  tokens stay apart: the API refuses the MCP token and the MCP endpoint the UI's.
- **Events through the hub's methods.** Every event is sent through `Hub::emit` and
  received through `Hub::subscribe(who)`; the channel is the crate's own. Every
  subscriber gets every event today.
- **"Mine" stays by source.** Both UIs take every web write as the user's
  (`From<Source> for activity::By`). With several users it becomes
  `By::of(source, actor, hello.user)`, with a word, icon and toast for another person's
  change; there is one user now, and it would pull the browser app in.
- **Logins to come.** Each authenticator owns its login routes: `/auth` and the code
  exchange are `LocalSession`'s. Logins such as Keycloak and Microsoft Entra ID come
  through one OIDC authenticator that brings its own redirect and callback pages;
  several authenticators can be tried in turn. Its dependencies (an HTTP client, checks
  of the token's signature) are accepted, without a build option of their own.

What holds for several users: reads run on a clone of the published workspace, whose
snapshot is shared (`Arc`), so readers never block each other or a write; every item
write can carry `expected` (ADR 0022), so two people editing one item get a conflict,
not a lost edit; revisions are per project.

What a step to several users must change:

- **One write gate for all projects** (`Hub.gate`): writes to different projects queue
  behind each other. A gate per project (or per lock root), once the order of publishing
  across projects does not matter. A look at all projects lets the writes that wait go first
  (ADR 0056).
- **One pins watch per server**, of the server owner's state directory (ADR 0032). Per
  user: a state directory per principal, and `pins` sent to that principal only.
- **Point requests are global** (`Hub.points`; a new window gets them all): a filter by
  principal in `subscribe` and `Points::for_new_window`.
- **The terminal UI's link** subscribes as the local user.

What would close the door: an actor literal in a handler; per-user state in the process
without a principal; authorisation only in `Operation::allowed` (the TUI bypasses it); a
route that skips the guard; a send outside `emit`.

## A front end stays with its project

Amended 2026-12-29. A refresh found the model as a start does, upwards from the folder. When the
folder of a project inside another went, by a delete or a `git switch` to a branch without it,
the web UI and the terminal UI went over to the project above, under the first one's address, and
wrote there; MCP over stdio, which looks anew at each call, did the same.

- **The folder is found once.** A refresh, and each call over stdio, looks for the model in the
  root of the project opened and nowhere else (`At::Again`); an external project is opened only
  where it lies (`At::In`). A command still looks upwards (`At::From`).
- **What stands there must be that project.** Another id alone is not enough to refuse: a
  project's id may be changed while it is shown. With another id and none of the items read before, it
  is another project, also when its model can't be read (the items' files are looked through); one
  that had no items may get another id until it has some. Two projects without an id aren't told
  apart: give each one.
- **Gone is an error with a reason** (`Error::gone`: the folder, the model file, or another
  project there), told as a model that can't be read is (`Broken::gone`), without **Open the
  model** and without naming `init`, which would write an empty project over the lost one.
- **git takes a file away for a moment** when it replaces it, so a model file that is missing is
  waited for, 200 ms, once: not again while it is known to be gone.
- **MCP over stdio** keeps which project it opened, its id and the ids of its items; nothing else.

A project that moved to a folder above is found by a restart.

### Items of a folder that went

Decided 2026-12-31. A folder deleted with items nobody had committed left them in the server's
memory alone, and the new clone replaced them without a word. The server now holds them until they
are back or the user lets them go, and hands them out as a file (`api/kept.rs`).

- **What there is.** The items: text, fields, links, review marks and ids. Not the text between
  them, nor the model's text, code or pictures: the server never keeps those, so the words say
  "items only" and never that the folder can be given back.
- **What is held.** While the folder is gone, the project as last read, which is served anyway. Once
  it is back, the items that differ, and nothing else of the project, so that many such events cost
  no more than the items lost. Never a snapshot, which keeps every other project and the answers.
- **The richest state.** A slow delete is seen halfway, so items removed on disk are remembered
  until 30 s after the last removal and count as held when the folder goes. A folder that goes again half back adds to what is
  held; an item with two versions is held twice.
- **Gone, not edited.** The folder is gone, another project stands there, the model and every file
  that held an item are missing, or the folder was made anew between two looks (its time of
  creation, where the file system has one). Everything else is an edit, a checkout of another branch
  in a folder that stays too: git has those items.
- **Said late.** A clone writes its files one after another, so what is missing is told once nothing
  has come for 4 s. From then on the list only gets shorter.
- **The file is proven.** Each item is written as `tyr create` writes one, read again and compared
  by its hash; one that Markdown would read otherwise stands there as text.
- **Handed out as an image is**, to a request that is signed in, and refused when another site or
  port's page asks. The browser saves it; the server writes nothing.

What can't be known: an item written and deleted between two looks, one deleted more than 30 s before
anything else was, or before the folder was seen gone, and whether git or somebody else has the items too. A restart forgets all.

### Read-only covers the assistant

Decided 2026-12-31, reversing what was built: `--readonly` was the browser's only. `tyr webui
--readonly --mcp` served the project read-only to the user and ran an assistant's writes on their
own, past the hub; `tyr webui --readonly` opened a web UI of the project that ran already, writing;
and `e` of a read-only terminal UI opened the file in an editor. Whoever starts tyr with
`--readonly` means that the project stays as it is, and learned otherwise from the files.

- **What a command started read-only serves or opens writes nothing**: the browser, the assistant
  beside it, whatever its other flags, and the terminal UI's `e`. The rule stands in one place,
  where the MCP endpoint is made: read-only when it is asked to be or its hub is. Only an external
  the opened model marks is still tried on its own, for the refusal that names the command to run
  in its directory. `--mcp-readonly` stays the other half: the user writes, the assistant does not.
- **A running server is not taken for another.** The server tells a second `tyr webui`, with the
  login code, the flags it was started with. Where the second asked for something else it ends with
  exit status 2 and names the difference and the flags to start again with; it changes nothing of the
  running one, which windows and assistants use. What was not asked for is no difference, so plain
  `tyr webui` opens whatever runs, and says `(read-only)` where it is.
- **Starting a model over is a person's.** `init` with `force` replaces the model with a starter one,
  the only operation that throws away what it does not show. Over MCP and the web API it is refused in
  every mode, and no tool lists it; `tyr init --force` stays.

A read-only server guards against a write by mistake. It is no protection from a program that may write
the files itself, as an assistant with a shell may.

## Alternatives considered

- **`--readonly` for the browser alone, `--mcp-readonly` for the assistant.** As it was; two flags
  for one intent, the dangerous half of it silent.
- **Changing the running server's access** to what the second `tyr webui` asks. Rejected: it would
  take the writes from under a window with a form open, or give them to one started without.

- **A JavaScript front end (TypeScript, React).** Rejected: a second toolchain and a
  second copy of every result type; the maintainers work in Rust.
- **Dioxus.** Its desktop mode runs Rust outside the WebView, so the editor's selection
  handling would cross a process boundary.
- **A separate wire-types crate (`tyr-types`)** with the types the web needs moved out of
  the core. Measured in the M0 spike: the core compiles to `wasm32` once uuid gets its
  `js` randomness on that target, and link-time optimisation leaves only what the web
  uses. Moving 120 types would have churned every operation for no gain in size. The
  CI checks that the core keeps compiling to wasm32.
- **Trunk** as the bundler. Rejected: one more tool to pin; two commands do the job.

## Consequences

- Four front ends share one registry; a new operation reaches the web without a route.
- The binary grows by the embedded app (budgeted in CI).
- Long-running servers need the write lock, hashes and revisions of ADR 0022.
- The web UI writes the external projects chosen in the top bar too; MCP keeps
  `--write-externals` (ADR 0013's addendum).
