//! Problems found in a project: what `tyr check` reports.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Diagnostic {
    /// Project-relative path, with `/`.
    pub file: String,
    pub line: usize,
    /// In characters, from 1.
    pub col: usize,
    pub severity: Severity,
    pub code: Code,
    pub message: String,
    /// The item it is about: its key, or its short id; set by `check`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

/// Whether `code` is a missing link: a link a rule requires or wants and an item lacks. The
/// UIs count and list these apart, as gaps, whatever severity the model gives them.
pub fn is_gap(code: &str) -> bool {
    [Code::MissingIncomingLink, Code::MissingOutgoingLink]
        .iter()
        .any(|c| c.as_str() == code)
}

pub fn sort_diagnostics(d: &mut [Diagnostic]) {
    d.sort_by(|a, b| (&a.file, a.line, a.col).cmp(&(&b.file, b.line, b.col)));
}

macro_rules! codes {
    ($($variant:ident = $name:literal : $explain:literal,)*) => {
        /// The kind of a diagnostic, stable across releases: scripts and CI may match on it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, schemars::JsonSchema)]
        pub enum Code {
            $(#[serde(rename = $name)] #[doc = $explain] $variant,)*
        }

        impl Code {
            pub const ALL: &'static [Code] = &[$(Code::$variant,)*];

            pub fn as_str(self) -> &'static str {
                match self { $(Code::$variant => $name,)* }
            }

            /// One sentence on what the code means.
            pub fn explain(self) -> &'static str {
                match self { $(Code::$variant => $explain,)* }
            }
        }
    };
}

codes! {
    // Reading files
    NotUtf8 = "not-utf8": "The file is not valid UTF-8 and was skipped: an error when it holds `<tyr-` (also in UTF-16), whose items are then not read, else a warning. Reported at the first byte that is not UTF-8; save the file as UTF-8. In a file of events (`tyr events`) always an error, also for one that holds a NUL byte, as UTF-16 does: none of its events is read.",
    Unreadable = "unreadable": "A file or directory could not be read: its items are not checked. A warning for a line of an ignore file that is not a pattern, which is not applied.",
    UnscannedTag = "unscanned-tag": "A file the scan does not read holds `<tyr-item`: the item in it is not read. The scan skips a file whose extension no item type's file type has, a symbolic link (to a file or directory outside the project), and a directory with its own model (here one that does not load). Reported only by `tyr check --unscanned`, which leaves out hidden and ignored paths, binary files and all after a file's first MiB. Add the extension to a file type, list the file type in an item type's `files`, or add the file to `.tyrignore`.",
    UnclosedCode = "unclosed-code": "A code fence, or a string literal of several lines, is never closed and runs to the end of the file, hiding the `<tyr-item` after it: those items are not read. Close the fence or the literal.",
    ItemNotRead = "item-not-read": "An item stands where tyr does not read one. A warning at a `<tyr-item` with an id in a Markdown code block that is not a tag block, whose closing tag stands outside that block: tyr takes it for an example, but an example stands in one block, whole. Write ```xml tyr at its blocks; an example that shows half an item is closed in the same block. A warning too at an item in a comment that tyr takes for text of a string, in a language whose strings it reads only roughly (shell, Kotlin, JavaScript, TypeScript, C#, Swift, Lua, SQL): a regular expression with a quote in it, say, opens none. Move the item above that quote or write the quote in another way; text that is no item, such as a file that a script writes, has a placeholder for its id, such as `$ID`. An error for a file whose lines all end as on old Macs (CR alone): tyr sees one line, so nothing in it is read. Save it with LF line ends.",
    ConflictMarker = "conflict-marker": "A merge conflict is not resolved: the lines `<<<<<<<`, `=======` and `>>>>>>>` stand in the file, each at the start of a line, and tyr reads both sides. The message says how to resolve it by what the sides hold: one side or both joined; for two new items, each with a copy of the lines they share, such as the closing tag; for an item in both sides, or one that one branch moved, once with what each side changed; for a conflict inside a tag, the attributes of both, each once. Until then a write to the file is refused unless it takes the conflict away. Reported in files that hold tyr tags. An example of a conflict in a code fence, indented or in a string literal is none, so without `vcs: git` a conflict within a code example is not found; with it, one that no branch had is an error until the merge is committed.",
    NoItems = "no-items": "The project, or the paths given, hold no item: the check passed over nothing. A warning, so that `tyr check --strict` fails; `tyr info` shows what was scanned.",
    // Tag structure
    MalformedTag = "malformed-tag": "A tyr tag is not well formed: an attribute without a quoted value, a missing '>', a node lacking a required attribute, or a table's column that is no field of a project the table asks (ADR 0071; no item is missed by that). In a run's file read as XML (`tyr events`), also a comment that is never closed: what follows it is not read, and no event of the file passes.",
    UnknownTag = "unknown-tag": "A tag whose name starts with `tyr-` is none that tyr knows, so it is read as text: an item, link or field written so is not read. It is misspelt, or written for a newer tyr. So is one of tyr's own names written with `_` or in capitals (`<tyr_item>`, `<TYR-ITEM …>`, `<Tyr-Link …>`): tyr's tags are written in small letters. Any other name that does not start with `tyr-` in small letters, such as `<TYR-HOME>`, is text and is not reported. An example of a tag goes in a code span within a line of text or in a code fence (alone on its line, a code span is read), or is written `&lt;tyr-…>`. In a run's files (`tyr events`), a tag that was meant to be an event or a source, by its name and its `target` or `type`: its result is lost, so no event of the file passes (an error).",
    NestedItem = "nested-item": "An item starts inside another item, usually because the earlier one lacks its closing tag.",
    StrayClose = "stray-close": "A closing tag has no matching opening tag.",
    UnterminatedNode = "unterminated-node": "A <tyr-link>, <tyr-field>, <tyr-ref> or <tyr-list> is neither self-closing nor closed.",
    OutsideItem = "outside-item": "A <tyr-link> or <tyr-field> is not inside an item.",
    UnterminatedItem = "unterminated-item": "An item has no closing tag.",
    ItemInQuote = "item-in-quote": "An item in Markdown is in a blockquote (`>`), where tyr does not read tag blocks: the fence lines and the `>` count as its text, so its title and text may be wrong, and edits of it or next to it are refused. Take its lines out of the quote (a warning).",
    TextInTagBlock = "text-in-tag-block": "An `xml tyr` block in Markdown holds text that is not a tyr tag. It still counts as item text, but rendered Markdown shows it as code; move it out of the block.",
    LongTag = "long-tag": "An opening tag has a line longer than its file type's `line_width`; `tyr check --fix` puts each attribute after id and type on a line of its own.",
    SelfClosingTag = "self-closing-tag": "A tyr tag in a documentation comment (`///`, `//!`, `/**`, `/*!`) is self-closing, which documentation tools warn about (rustdoc: `invalid_html_tags`, an unknown HTML tag); `tyr check --fix` writes it paired, `<tyr-link …></tyr-link>`.",
    MisplacedDocTag = "misplaced-doc-tag": "A <tyr-doc> is inside an item, written twice in a document, or not self-closing.",
    UnknownLayout = "unknown-layout": "A <tyr-doc> names a layout that the model does not define under `layouts`.",
    TagStyle = "tag-style": "An item in Markdown, or a document's `<tyr-doc>`, is not written in the model's `tags` style (fenced or hidden): it uses the other style, the older code spans, or a mix. `tyr check --fix` rewrites it.",
    // Ids and types
    MissingId = "missing-id": "An item has no id; `tyr check --fix` assigns one.",
    InvalidId = "invalid-id": "An item's id is not a UUID.",
    DuplicateId = "duplicate-id": "Two items have the same id, such as after a merge of two branches that both moved the item. The message says in what the two differ, and which links only one of them has: carry over what you need before you delete one. In `tyr events`, of items that the run judges: a result or a link names the id and may mean either, so no pass counts for it, a failure stands, and the later item is in no list (a warning for items of another project).",
    MissingType = "missing-type": "An item has no type attribute.",
    UnknownItemType = "unknown-item-type": "An item's type is not defined in the model.",
    FileTypeNotAllowed = "file-type-not-allowed": "The model does not allow this item type in this kind of file.",
    PathNotAllowed = "path-not-allowed": "The model does not allow this item type at this path.",
    InvalidObsolete = "invalid-obsolete": "An item's obsolete attribute is neither \"true\" nor \"false\".",
    NoTestFunction = "no-test-function": "An item in source code stands at no test function, though its type asks for it (`test_function: true` in the model): neither above one nor first in its body. The test may be gone, and the item still counts as one that verifies its requirement: move the item to its test, or delete it (a warning). Looked for in Rust, C, C++, Python, Java, Kotlin, C#, Swift, Go, JavaScript and TypeScript. A test is told by its attribute (`#[test]`, `@Test`, `[Fact]`), its macro or call (`TEST_F(…)`, `it(…)`) or the word test in its name, so when another function so named moved up to the comment, nothing is said, nor of an obsolete item. Leave the key out for a framework whose tests tyr does not know.",
    // Fields
    DuplicateField = "duplicate-field": "A field is given more than once on an item.",
    UnknownField = "unknown-field": "A field is not defined for the item's type.",
    UnknownAttribute = "unknown-attribute": "A <tyr-link>, <tyr-field>, <tyr-ref>, <tyr-list> or <tyr-table> has an attribute it does not take, such as a misspelt `reviewd`; it is kept as it is but means nothing to tyr (a warning: another tool may have written it).",
    InvalidFieldValue = "invalid-field-value": "A field value does not match its type: not a number, out of range, not one of the enum values, or not matching the pattern.",
    DuplicateUniqueValue = "duplicate-unique-value": "Two items share the value of a field that must be unique.",
    MissingField = "missing-field": "A required field is missing.",
    RepeatedValue = "repeated-value": "A multiple field gives the same value more than once.",
    WrittenDerivedField = "written-derived-field": "A field the model derives from others (`derive:`) is written in the file. Its value is computed, so the written one is ignored; remove it.",
    HeadingInField = "heading-in-field": "A markdown field's value holds a heading (`# …`): rendered, it would read as a heading of the document, between the item's text and its tags. Use bold text instead.",
    DeriveFailed = "derive-failed": "A derived field's template could not be computed for an item or document, such as a division by zero, too many steps or a value that does not fit the field's type (ADR 0026).",
    // Links
    DuplicateLink = "duplicate-link": "The same link is written twice on an item.",
    LinkCycle = "link-cycle": "Links of one type go round in a cycle (`A refines B`, `B refines A`, or a link to the item itself): reported once for each link that closes one, on that link, with the path. Cycles that share links may give one warning together: check again when it is repaired. A trace never ends there, and coverage counts it as met. Not for a link type whose rules name no types (`relates`, any to any), often written both ways.",
    UnknownLinkType = "unknown-link-type": "A link's type is not defined in the model.",
    DanglingLink = "dangling-link": "A link points to an id that no item has (in its project, for a link into another project). The item may have been lost in an edit or a merge, or the copy of the other project found here may be older than the link (`tyr projects` shows which copy that is): bring the item or the copy back first. Else link what took its place; removing the link ends the trace.",
    LinkNotAllowed = "link-not-allowed": "The model does not allow this link type between these item types.",
    MissingIncomingLink = "missing-incoming-link": "A link rule requires the item to have an incoming link of a type that it lacks.",
    MissingOutgoingLink = "missing-outgoing-link": "A link rule requires the item to have an outgoing link of a type that it lacks.",
    LinkByKey = "link-by-key": "A link's target is written as a key, unique field value or short id instead of the id, or as the id of another project's item without `project=\"…\"`; the link counts for nothing until `tyr check --fix` writes the id and project (ADR 0016).",
    StaleLinkText = "stale-link-text": "With `link_text: true` in the model, the text between a link's tags is missing or is not its target's key; `tyr check --fix` writes it (ADR 0016).",
    UnknownProject = "unknown-project": "A link names a project (`project=\"…\"`) that the model does not list under `externals`.",
    ExternalUnavailable = "external-unavailable": "A project listed under `externals` could not be found or read, so links into it were not checked, nor were the table columns that no other project asked has, and links from it do not count: an item here that needs one is reported as without it. `tyr projects` shows where it is looked for; `tyr check --require-externals` makes this an error. `tyr events` warns of one whose items the run is judged by, since those of them without a test, or with a failed one, are in no list.",
    SharedIds = "shared-ids": "Items of two projects have the same ids, as when one project was made by copying the other's folder. tyr keeps reviews, known gaps and results by the item's id, so those of one stand for the other's too, and a link or a name may mean either. Told of this project and those its model lists under `externals`, at the entry of the second of two (a warning); an id that several hold is counted against the first of them. If one is a copy that is no longer needed, take it out of `externals`; if both live on, each needs items of its own.",
    ItemsNotRead = "items-not-read": "Items may be missing from what is counted, since a place where they may stand could not be read: a file that is not UTF-8, a tag that is misspelt or never closed, an item without a type the model has. `tyr check` says it of another project that this one links into or has a rule about, once for each, and `tyr events` also of this one, whose own check names each place (a warning, so that `--strict` never passes over an item nobody read). Repair what `tyr check` names there.",
    ExternalVersionDiffers = "external-version-differs": "The copy found of a project is not the version this project's model names (`version:` under `externals`), as far as can be told: a file with tyr tags or its model differs from that version, or its history has no such version (an older copy, a shallow clone), or the two cannot be compared (no git repository, no `vcs:`, a name that can move, such as a branch). Links and values were judged against the copy that is there. `tyr events` warns the same of each project the run is judged by. `tyr projects` shows where it is and at which commit; `tyr check --require-externals` makes this an error. A project without `version:` gets no such warning.",
    LinkToObsolete = "link-to-obsolete": "An item that is not obsolete links to an obsolete one: point the link at the item that replaced it (`tyr link ITEM NEW --instead-of OLD`); without a replacement, removing it ends the trace. Such a link does not satisfy a required-link rule.",
    LinkOutsideSelection = "link-outside-selection": "A link into an external project that a selection item of this project asks (an item type marked `selection: true`, ADR 0047) names an item that no selection item selects, such as a need allocated to a part of a product the project does not use (a warning). Select the item in a selection item, or link to a selected one. Not checked: links into an external project no selection asks, and to an item of a type that no selection selects or asks for and no `out_of_scope` rule that reads the selection names, such as a test, and links of a rule marked `outside_selection: true`, which are meant to leave the selection.",
    LinkInsideSelection = "link-inside-selection": "A link of a rule marked `outside_selection: true` (ADR 0047), whose target is meant to be left out of this project's selections, such as a requirement that an order replaces, names an item that is still selected: both apply (a warning). Leave the item out of the selection, or remove the link. Of a link written in a selection item, only what that item selects counts, when it selects from that project at all.",
    NoSelection = "no-selection": "An `out_of_scope` rule reads `selected(\"TYPE\")`, and no item of that selection type (ADR 0047) is in force: there is none, or each is obsolete. What this project uses is stated nowhere, so a rule `!selected(\"TYPE\")` leaves everything out of the run (a warning, in `tyr check` and `tyr events`). Write a selection item; a project that uses nothing says so in one.",
    SuspectLink = "suspect-link": "A link of a reviewed type (`review: true`) records a fingerprint of its target that no longer matches: the target's text or fields changed since the link was reviewed. `tyr review --list --to TARGET` leads to what changed; if the link still holds, `tyr review ITEM --to TARGET` confirms it. For a target in another project, look first whether the copy found here is up to date (`tyr projects`).",
    OldFingerprint = "old-fingerprint": "A reviewed link records its target's fingerprint in an older form (`sha256:…`, which did not count the item type) that still matches: the link stays reviewed, and `tyr check --fix` writes the fingerprint in the current form (`v2:sha256:…`). One that no longer matches is a suspect link.",
    UnreviewedLink = "unreviewed-link": "A link of a reviewed type (`review: true`) has no review recorded: it holds no fingerprint of its target. Read both items, then confirm it with `tyr review ITEM --to TARGET`.",
    // Known gaps (ADR 0065)
    StaleKnownGap = "stale-known-gap": "The list of known gaps (`tyr-known-gaps.yaml`, beside the model) names a gap that is none any more: the item has the link or the field now, is obsolete, is excepted, or is gone (a warning, at its line in the list). `tyr check --fix` takes it off the list, so that a link removed later is not forgiven unseen. With paths, `tyr check` reports it only for an item in these files. An entry whose rule the model no longer has (it was removed, or its types changed), and an item the rule is not about, are told too and stay: correct the entry or delete it.",
    InvalidKnownGaps = "invalid-known-gaps": "The list of known gaps (`tyr-known-gaps.yaml`, beside the model) has a mistake: it is not YAML, holds a key it does not take or a merge conflict, or an entry has no reason, no items, an id that is not a full one, or an item listed twice for the same gap. None of its gaps is accepted until it is right.",
    // References
    DanglingRef = "dangling-ref": "A <tyr-ref> names an item that does not exist (in its project, for a reference into another project). As for `dangling-link`, the item may have been lost, or the copy of the other project may be older.",
    StaleRef = "stale-ref": "A <tyr-ref>'s text is empty or no longer what tyr writes for its target (key, title, file, anchor or line changed), or it names its target by key or short id; `tyr check --fix` rewrites it.",
    RefToObsolete = "ref-to-obsolete": "A <tyr-ref> outside an obsolete item names an obsolete item.",
    MisplacedRef = "misplaced-ref": "A <tyr-ref>, <tyr-list> or <tyr-query> is where it does not render: in an `xml tyr` block, over several lines, inside a <tyr-field> or <tyr-link>, or a <tyr-query> outside a list; or a <tyr-list> holds an item or another list.",
    InvalidQuery = "invalid-query": "A <tyr-query>'s query does not compile, fails on an item or takes too many steps (lists inside lists), asks for what its project cannot have (a name that is no field, a value its enum lacks or of a kind the field never holds, an unknown item type or link type), or names a project the model does not list under externals (errors); or a model rule's query over another project's items (`except`, `out_of_scope`) names a field or a value no type there has or an unknown item type, or treats a field of several values as one, or such a query over any project's items takes too many steps, or asks for a link type that no project here has or a value of a kind a field never holds, or the `sources` of an `out_of_scope` rule for a value or a source type that no source of its events can have, and the rule excuses nothing (an error at the model file; for `out_of_scope`, and for a link type, a warning while a project is not available); or, in `tyr events`, a query of a selection item cannot be answered, a tag in it is not read or a table in it has a wrong column, so what the item selects is not known and the rules that read it excuse nothing (an error at the query); or it looks for `<tyr-` in `text`, which holds the text without tyr's tags, where `data` is meant (a warning).",
    UnknownKey = "unknown-key": "A <tyr-query> names an item by a key (`key == \"…\"`, `key in […]`) that no item of its project has, or a file (`doc.key == \"…\"`, `file == \"…\"`) that none is in, so its list lacks what was there: the key was changed, the item deleted, the file renamed, or the name is misspelt. In a selection item (ADR 0047) the rows stay as they are written meanwhile, and `tyr events` warns too when a rule reads the selection. An obsolete item's key counts as there; a key the query only leaves out (`!=`) and a part of one (`key.startsWith(…)`) are not looked at, nor is a project that is not available. Or a model rule (`out_of_scope`, `except`) compares `key` with one that no item of the projects it is about has, also with `!=`, which excuses the item once its key is another (at the model file; the rule holds as it is written).",
    StaleTable = "stale-table": "A <tyr-table>'s text is no longer its rows as tyr writes them (a row was added, changed or removed, or the line width changed); `tyr check --fix` rewrites it. While a query of it cannot be answered (its project is not there, or the query is invalid) or a column is wrong the text stays as it is and is not called stale. With `write_results: false` (in the model or for its file type), its text is to be empty.",
    StaleQuery = "stale-query": "A <tyr-query>'s text is no longer the items its query finds (an item was added, changed or removed); `tyr check --fix` rewrites it. While the query cannot be answered (its project is not there, or the query is invalid) the text stays as it is and is not called stale. With `write_results: false` (in the model or for its file type), its text is to be empty.",
    PlainKey = "plain-key": "With `plain_keys: warn` or `fix` in the model: a key of an item of this project is written as plain text in an item's text or a document's prose, where a <tyr-ref> would keep it current; `tyr ref` writes one, and with `fix` `tyr check --fix` writes them all (ADR 0018).",
    BrokenLink = "broken-link": "With `broken_links: warn` in the model: an ordinary Markdown link or picture in a document that holds items names a file of the project that is not there, a file by other capitals than its name has, or a heading or anchor its file does not have. The message gives the command that changes it; `--fix` changes none. Links in Markdown files without items are not looked at, nor is a link that cannot be told to lead nowhere: to an ignored file, out of the project, one a template completes (ADR 0067).",
    // Events (only `tyr events` and `tyr report --events`, on the files they are given; ADR 0044)
    EventUnknownType = "event-unknown-type": "A <tyr-event>'s type is not under `events` in the model.",
    EventNoSource = "event-no-source": "A <tyr-event> comes before any <tyr-event-source> in its file, or after a wrapping source closed: nothing says which run it is from. It counts as not concluded.",
    EventNoType = "event-no-type": "A <tyr-event> names no type, and its source's type has no `default_event` in the model.",
    EventUnknownSource = "event-unknown-source": "A <tyr-event-source>'s type is not under `event_sources` in the model; its events count as not concluded.",
    EventWrongSource = "event-wrong-source": "A <tyr-event>'s type does not list its source's type in `sources`; it counts as not concluded.",
    EventSourceNested = "event-source-nested": "A <tyr-event-source> is inside a wrapping one (`<tyr-event-source …>…</tyr-event-source>`): a wrapping source holds events only. The events after it count as not concluded.",
    EventSourceUnclosed = "event-source-unclosed": "A wrapping <tyr-event-source …> has no closing tag: the file may be cut short, so its events count as not concluded.",
    EventTargetMissing = "event-target-missing": "A <tyr-event>'s `target` is no item's full id: the item was deleted, the id is mistyped, or it is a short id or key (an event names its target by the full id, which stays the same). When the run's commit is known and has the item, the message names it.",
    EventTargetType = "event-target-type": "A <tyr-event>'s target is of an item type that the event type does not list in `targets`; it counts as not concluded.",
    EventTargetObsolete = "event-target-obsolete": "A <tyr-event>'s target is obsolete (a warning): it is listed, and judges no item through its links.",
    EventsOtherCommit = "events-other-commit": "With `vcs: git`, a <tyr-event-source>'s field with `role: commit` names another commit than the project's last one, or with `--head` than the version judged, or, for another project whose `version` the model names and whose copy has the items of it, than that version's: its events were made on another version (a warning). `tyr events PATH… --head COMMIT` judges them at that version. A commit that only adds the results read is no other version.",
    ExternalVersionUnnamed = "external-version-unnamed": "`tyr events --head`, `tyr report --events --head`: a project under `externals` that the run is judged by (its items, its links, or definitions taken from it) was read as it is now, since what stood for it at that version is not known: it is in a repository of its own and the model there names no `version` of it, or that version is not in the copy found, or cannot be read (a warning). The same evidence may be judged otherwise once that project changes.",
    EventOutOfScope = "event-out-of-scope": "`tyr events`: a run (a <tyr-event-source>) has a result, passed or failed, that an `out_of_scope` rule of the event type with `sources` puts out of scope of that run: of a target the rule matches, or whose every item is out of scope, one of them by it (a warning, one for each source and rule). The result counts as any other. Either a field of the source is wrong, or the rule is. A rule without `sources` leaves items out for the whole project and gives no warning.",
    StaleSelection = "stale-selection": "`tyr events`: a selection item (of an item type marked `selection: true`, ADR 0047) that an `out_of_scope` rule reads with `selected(\"TYPE\")` has lists or tables not written as its queries find them now: the product it selects from changed, and the run is judged by the selection as it is now (a warning). Review the change it names, then `tyr check --fix` writes it.",
    // Wording (only with `tyr check --strict`)
    MissingRequiredWord = "missing-required-word": "With --strict: the item's text contains none of the words its type lists in `required_words` (such as shall, should, must).",
    ForbiddenWord = "forbidden-word": "With --strict: the item's text contains a word or phrase its type lists in `forbidden_words` (such as easily, as appropriate).",
    MissingParagraph = "missing-paragraph": "With --strict: no paragraph or list item of the item's text starts with an entry of its type's `required_paragraphs` (such as `Acceptance:`).",
    SeveralRequirements = "several-requirements": "With --strict, for an item type with `one_requirement: true`: more than one sentence of the item's text holds one of its `required_words`, outside the paragraphs `required_paragraphs` asks for; split the item.",
    MissingTitle = "missing-title": "With --strict: the item has no title (its text is empty, or the model's title source finds nothing).",
    Placeholder = "placeholder": "The item's title or text is still the placeholder of the template `create` writes (`TODO: title`, `TODO: describe the …`, or what the type's own template writes when no text is given). A warning; an error with --strict.",
}

impl Code {
    /// Whether an item's own type, place, fields and text and the model decide it, no other item: such
    /// a finding can be gone because the model changed.
    pub fn of_item_alone(self) -> bool {
        matches!(
            self,
            Code::FileTypeNotAllowed
                | Code::PathNotAllowed
                | Code::UnknownField
                | Code::InvalidFieldValue
                | Code::MissingField
                | Code::RepeatedValue
                | Code::WrittenDerivedField
                | Code::HeadingInField
                | Code::MissingTitle
                | Code::MissingRequiredWord
                | Code::ForbiddenWord
                | Code::MissingParagraph
                | Code::SeveralRequirements
        )
    }
}

/// How a message ends that says why `check --fix` leaves a link: what to do first
/// (`linktext::unsettled`).
pub(crate) const SETTLE_FIRST: &str = "settle that first";
pub(crate) const GIVE_ID_FIRST: &str = "give it one first";

/// Whether `check --fix` leaves a finding of one of the codes it takes away, as its message
/// says: a link to an item whose id is to be settled first, or an entry of the known gaps
/// that no rule asks for.
pub fn left_to_the_user(message: &str) -> bool {
    [SETTLE_FIRST, GIVE_ID_FIRST, "known gaps: no rule asks for"]
        .iter()
        .any(|m| message.contains(m))
}

/// The codes `tyr check --fix` takes away: the cases (`validation/cases`) and
/// `tyr self-test` check that it does, but for those [`left_to_the_user`], and nothing else.
pub const FIXED_BY_CHECK: &[Code] = &[
    Code::MissingId,
    Code::TagStyle,
    Code::LongTag,
    Code::SelfClosingTag,
    Code::StaleRef,
    Code::StaleTable,
    Code::StaleQuery,
    Code::StaleLinkText,
    Code::LinkByKey,
    Code::PlainKey,
    Code::WrittenDerivedField,
    Code::OldFingerprint,
    Code::StaleKnownGap,
];

/// The heading both UIs list the links that lead nowhere under, after the gaps.
pub const BROKEN_LINKS: &str = "Broken links";

/// The codes only `tyr check --strict` reports, beyond what `tyr check` does. The UIs list
/// their findings apart. A placeholder is none of them: `tyr check` warns of it.
pub const ONLY_STRICT: &[Code] = &[
    Code::MissingTitle,
    Code::MissingRequiredWord,
    Code::ForbiddenWord,
    Code::MissingParagraph,
    Code::SeveralRequirements,
];

impl Code {
    /// Whether an error of this code says that an item may stand there that is not read, so that
    /// every count of items may lack it ([`crate::not_read`]). None is `duplicate-id` or
    /// `conflict-marker`: those items are read. As a warning, such as `item-not-read` in a code
    /// block, it may be an example that nothing lacks: `check --strict` alone is red then.
    pub fn hides_items(self) -> bool {
        matches!(
            self,
            Code::NotUtf8
                | Code::Unreadable
                | Code::UnclosedCode
                | Code::ItemNotRead
                | Code::MalformedTag
                | Code::UnknownTag
                | Code::NestedItem
                | Code::UnterminatedItem
                | Code::MissingType
                | Code::UnknownItemType
        )
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How many characters to change, add or drop to make `a` of `b`.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(prev + usize::from(x != *y));
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// `d` as a write says it, which looks with `--strict`: with the severity the plain check
/// gives it (a placeholder is a warning there), and that only `--strict` reports it when the
/// plain check says nothing of it. An agent told to mend errors then finds the same ones.
pub fn after_write(d: &Diagnostic) -> (Severity, String) {
    match d.code {
        Code::Placeholder => (Severity::Warning, d.message.clone()),
        code if ONLY_STRICT.contains(&code) => (
            Severity::Warning,
            format!("{} (only `tyr check --strict` reports it)", d.message),
        ),
        _ => (d.severity, d.message.clone()),
    }
}

/// [`after_write`] as a line: `error[code]: message`.
pub fn line_after_write(d: &Diagnostic) -> String {
    let (severity, message) = after_write(d);
    let severity = match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    format!("{severity}[{}]: {message}", d.code)
}

/// The candidate `word` was probably meant to be: the nearest by edit distance, at most 2
/// edits away and fewer than the word's length (none away: it differs in upper and lower
/// case only), or `None`.
pub fn did_you_mean<'a>(word: &str, candidates: &[&'a str]) -> Option<&'a str> {
    let w = word.to_lowercase();
    candidates
        .iter()
        .filter(|c| **c != word)
        .map(|c| (edit_distance(&w, &c.to_lowercase()), *c))
        .filter(|&(d, _)| d <= 2 && d < w.chars().count())
        .min_by_key(|&(d, _)| d)
        .map(|(_, c)| c)
}

/// `; did you mean 'x'?` for [`did_you_mean`], to end a message; or nothing.
pub fn suggestion(word: &str, candidates: &[&str]) -> String {
    did_you_mean(word, candidates)
        .map(|c| format!("; did you mean '{c}'?"))
        .unwrap_or_default()
}

/// `message` without the [`suggestion`] it ends in.
pub fn without_suggestion(message: &str) -> &str {
    (message.split_once("; did you mean '")).map_or(message, |(m, _)| m)
}

/// The diagnostics reference, `docs/diagnostics.md`, generated from [`Code::ALL`].
pub fn reference_markdown() -> String {
    let mut s = String::from(
        "# Diagnostic codes\n\n\
         Every problem `tyr check` reports has one of these codes, and so has every problem \
         `tyr events` finds in a run's events (`event-…`, `events-other-commit`, \
         `external-version-unnamed`, \
         `stale-selection`). They are shown as `severity[code]` in text and as `code` in JSON. \
         Codes are stable: scripts and CI may match on them.\n\n\
         This file is generated from `crates/tyr-core/src/diagnostic.rs`; to update it, run \
         `TYR_BLESS=1 cargo test -p tyr-core -p tyr --lib diagnostics_reference`.\n\n\
         | Code | Meaning |\n|---|---|\n",
    );
    for c in Code::ALL {
        // Escape `<` outside code spans, where Markdown reads it as HTML; in a code span
        // `&lt;` would show as written.
        let explain: Vec<String> = (c.explain().split('`').enumerate())
            .map(|(i, part)| match i % 2 {
                0 => part.replace('<', "&lt;"),
                _ => part.to_string(),
            })
            .collect();
        let explain = explain.join("`").replace('|', "\\|");
        s.push_str(&format!("| `{}` | {explain} |\n", c.as_str()));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="e4935e94-9899-4e99-8a2d-3777ac0dcd00" type="unittest">
    /// `docs/diagnostics.md` lists every diagnostic code with its explanation.
    /// <tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diagnostics_reference() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/diagnostics.md");
        let want = reference_markdown();
        if std::env::var_os("TYR_BLESS").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            have == want,
            "docs/diagnostics.md is out of date; run with TYR_BLESS=1"
        );
        for c in Code::ALL {
            assert!(have.contains(&format!("`{}`", c.as_str())));
        }
    }

    /// <tyr-item id="decdbd8e-906d-43d7-81ea-e676742eca72" type="unittest">
    /// Every diagnostic code is written in JSON as its documented name and has an
    /// explanation.
    /// <tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn codes_serialize_as_their_names() {
        for &c in Code::ALL {
            assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
            assert!(!c.explain().is_empty());
        }
    }
}
