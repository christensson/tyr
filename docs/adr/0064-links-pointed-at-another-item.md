# ADR 0064: Links pointed at another item, and an item like another

Status: accepted (2026-12). Extends ADR 0006 (review) and ADR 0052 (many items in one change);
ADR 0051 (items under a heading) says where the new item goes.

## Context

When a requirement is replaced or split, the links to it have to lead to another one. That took two
commands, `tyr link` and `tyr unlink`, with a moment in which the check failed or both links stood
there. The new link was born reviewed (ADR 0006), since somebody who writes a link has its target in
mind. Pointing 40 tests at another requirement is no such reading, and a link that looks reviewed
and is not is the one nobody finds.

## Decision

- **An argument of `link`, not an operation:** `tyr link FROM… [LINKTYPE] TO --instead-of OLD`. The
  result is a link, and people look for it there.
- **With it every word before the link type and TO is a source.** There is one TO, since a link leads
  to one item. Plain `link` and `unlink` keep their order, in which several words after FROM are
  targets: turning it round would change what calls do today.
- **In place:** one tag for another in one write, so no link is missing for a moment, and the others
  keep their order.
- **Never reviewed**, whatever the old link had, also when both targets read the same, and without a
  flag that says otherwise. The answer asks for the review. Where the type is not reviewed, the
  check has nothing to ask with later, so the answer says to read both items.
- **All or nothing.** A source named without the link is an error, as for `unlink`; one that a query
  finds is counted, since a query describes and does not name. A target no found item links to is an
  error too.
- **The UIs send every chosen item**, with the hashes of all of them, though only some have the link:
  "3 of 5 items" was shown, and an item that got or lost the link since refuses the write. So these
  calls count the items without it, as a query does (`count_without`, which no tool offers). The
  hash of the new target goes with them (`expected_to`): the user chose it by what it said.
- **A link that is there already stays byte for byte**, with its own review, and only the old one
  goes. There are never two of one type to one item.
- **Only what surely leads to OLD is moved:** a link into a project that is not available may be to
  another item of the same id. An id that is gone and written with several projects is refused, with
  each `PROJECT:ID`, and so is a word that is both a link type and an item.
- **Attributes tyr does not know belong to the old link**, such as who reviewed it: they are not taken
  over, and the answer names them.
- **The message of a link to an obsolete item gives this one step.** For a link whose target is gone
  the first advice stays to bring the item back: there it was most often lost by mistake.

### An item like another

Beside a requirement often comes another with the same parent, component and priority. Written
anew, each is typed again; copied as text, the copy keeps the status, the review and the reason
that no test is needed, and claims the tests.

- **`create` with `like`**, not a command `copy`: the result is a new item, with its own id, key,
  title and text, and all that `create` takes stands beside it and wins.
- **Taken is what the next item has in common**: the type, short values, and the links upstream.
  Nobody chose these one by one, so each link is written without a fingerprint: the review asks
  for the look that the copying skipped.
- **Left out is what somebody decided for the original alone:** its state (fields left out of
  reviews, or with values that mean decided), whatever an exception reads that excuses it from a
  link, and links to its tests. A new item starts undecided and untested. So `coverage` lists it
  as missing its test, which is the truth until somebody says which test covers it.
- **Nothing silently:** the answer names what was taken, what was not and why, who links to the
  original, and an exception that excuses the new item all the same. A copied value that nobody
  noticed is the danger here, and so is a missing one.
- **One rule in the core** (`api::create::like::taken`) with the reasons as data and in words, so
  that a form shows what the command would do.
- **What the form showed is what is taken:** it sends the hash of the original (`expected_like`,
  which no tool offers), since `expected` is the code on the line in a source file.

### A piece of a text, split off

A requirement that says two things becomes two: the piece in an item like the original, and the
original without it. `create` with `like` and `prose` does both in one write.

- **The piece is given as its text**, not as a line or a number: who splits has read it, and a
  text that changed meanwhile is not found.
- **Whole things only.** A piece ends where words end, and holds all or nothing of a list entry,
  table, formula, code, link or reference; one that stands twice is refused, not guessed. The
  original must keep something to say besides its title.
- **The original keeps its id, key, links and status.** Its text changed, so every reviewed link to it is
  suspect; what is not reviewed is named to be read again. No test is pointed anywhere: which test
  covers which part is the question the split asks, and somebody has to answer it for each test
  (`link … --instead-of`).
- **The original's own links.** Its text changed, so what was judged is no longer what stands there:
  its reviewed links lose the fingerprint. One that is suspect already stays as it is, and so do all
  where the split leaves the text as it was. One whose target can't be compared now, since its
  project is not available, loses it too: it would count again later. A fingerprint of the source in
  every link was rejected: each edited sentence would ask for a review of links nobody doubts.
- **Which part keeps which of its own links** the UIs' form asks, with the three answers of the
  tests, where there are two or more upstream; of a single one there is almost never anything to
  choose. Nobody has to answer: both keep it, which loses nothing, and Review asks about each later.
  Where nothing would, the split waits. The answer is where a link goes, not that the shorter text
  still fits: every one waits for a review all the same. With one item per piece all have them, since
  a question for each piece and link would be answered by habit.
- **Checked by reading the result:** the new item holds every word of the piece, the original every
  other word, and each tag and item beside them is as it was; otherwise nothing is written.

### A split in the UIs: dealt, in one write

Two commands leave the hardest part to later: which test covers which part. A person who reads the
requirement and sees that it says two things can answer that at once.

- **Splitting is dealing.** Each piece of the text and each link to the item gets one of the same
  three answers: it stays, it goes to the new one, or both have it. "Both" is for a limit two
  requirements share, the words that lead a list, and a test of both parts.
- **The core cuts the pieces** (sentences, list entries, whole blocks), and the browser runs that
  same code. A cut in the wrong place costs an answer more, never a word: every word of the text is
  in at least one of the two. Once a text is edited, words in neither are named, not refused:
  putting it another way is the point.
- **One write** (`api::split`): two commands would leave tests at the wrong part between them. It is
  made in memory (`Workspace::all_or_nothing_back`, as a new key is) and each file written once, so
  that a refusal halfway has touched nothing and a write cut off names every file of it.
- **An answer is no review.** "Stays" leaves the link as it is, to be reviewed, since the text it
  was reviewed against changed: only Review reviews. A link without an answer may stay where the
  review asks about it, and has to be answered where nothing would.
- **The form is the core's** (`split::form::Form`): the answers, both texts, what is still to say, how
  many reviews come and the arguments of the write. Two UIs that each worked that out would differ
  in the one place where a wrong word costs a test. The browser runs it too, so an answer needs no
  question to the server.
- **One item per piece** is the same write with several new items (`SplitArgs::each`), for a list
  whose entries are requirements of their own. A link is asked about by a box for each part, since
  "new one" says no longer which; one said to be about an item that is none any more is open again.
- **A split can be taken back** (`split::undo`), by hand five steps and the reviews gone. What each
  file held stays in the memory of the process; it is written back only where every file still is,
  byte for byte, what the split left, and nothing else leads to the new item. So no older state goes
  over what somebody wrote since, and a restart ends the offer. In its place stands why, since who
  comes back to it cannot tell a file saved by another program from a fault of tyr; where the new
  items are gone too, as after `git checkout`, nothing does. It is no undo of other writes.
- **These are the first writes outside the registry** (ADR 0003), for the UIs only. An agent and the
  command line do the same with `create --like --prose` and `link --instead-of`, in three writes; a
  tool or arguments of their own would be read by every session and have no room in `tools/list`.

## Alternatives turned down

- **Giving the tests to the parts in Review, after the split:** one test at a time without a view of
  the new item, no answer for both, and nothing at all where links are not reviewed.
- **Suggesting an answer by similar words:** right often enough that nobody would check it.

- **`link` and `unlink`, better explained:** two writes, a moment with both or neither, and the new
  link reviewed by nobody.
- **An operation `relink`:** a new word, the same arguments again, and another tool that every MCP
  session reads.
- **`unlink … --and-link NEW`:** what results is a link.
- **A flag that marks the links reviewed:** `tyr review` does that, after the reading.
- **Copying the status, or asking for each field:** the first makes approved requirements that
  nobody approved, the second is the typing again.
- **Links to the tests of the original for the new item too:** it would count as tested by tests
  that were not written for it.
