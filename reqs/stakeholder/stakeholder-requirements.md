# Stakeholder requirements

What users of tyr need from it. Each is refined into software requirements under
[reqs/sw](../sw/); `tyr trace STK-1 --down` shows how.

```xml tyr
<tyr-item id="8d410291-9ddc-4162-81ee-253e15455d05" type="stakeholder-req" priority="must">
```

### Requirements as plain text

As a developer, I need requirements kept as plain text files in a directory tree next to the code, so that they are reviewed, versioned and branched with it. The tool must not depend on any version control system.

```xml tyr
<tyr-field name="key">STK-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="7c68df1d-fe11-4310-8201-ef50f4e48e35" type="stakeholder-req" priority="must">
```

### Project-defined information model

As a project lead, I need to define which item types, link types, typed fields (holding one value, or several where a requirement applies to more than one market, variant or group, or text of several lines with formatting, such as a rationale) and file types my project uses, so that requirements follow our process rather than the tool's, and how field names and their fixed values read in tyr's views, so that people read plain words while files keep the names tools and scripts use.

```xml tyr
<tyr-field name="key">STK-2</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="909cbe54-5fcc-400a-889b-a514d2688fec" type="stakeholder-req" priority="must">
```

### Items in documents and in code

As a developer, I need to write items in Markdown documents and in source-code comments, so that tests and code can carry their own trace information, placing a new item above the code it is about, and so that rendered Markdown shows the tags of an item together, apart from its text, so that tags stay readable in narrow views and diffs, and so that documentation generated from the comments (rustdoc, Doxygen) neither warns about them nor runs their tables together.

```xml tyr
<tyr-field name="key">STK-3</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1" type="stakeholder-req" priority="must">
```

### Consistency and coverage checks

As a quality engineer, I need the tool to check every item against the model and report missing traces, counting a trace that any of several link types gives when the model says so, so that gaps are found before a release and can be gated in CI, warnings too when I ask for it; to see in the terminal UI and in the browser what such a gate would report beyond the everyday check, and wherever that check reads as ok how many such findings there are, so that a gate that fails is no surprise; to state in the model which items need no such trace and why, such as a requirement verified by a review rather than a test, so that they are counted apart and do not hide the real gaps; to start a new rule or a new required field while old items still lack it, with the gaps of that day listed, each with a reason, counted until they are closed and never taken for covered, while any other gap fails the gate; to be told of mistakes in hand-written tags, such as a misspelt attribute, of template text left in an item, with the likely correction, of links that go round in a cycle, and, where the model asks for it, of a test that is gone from the code while its item still counts as one, and of a link in a document with items whose file or heading is gone; to get advice with each finding that keeps a trace that is right, also when another project's copy is old or a merge is not finished; to be told where a merge may have dropped a text, a value, a link or an item, and how to keep what both sides wrote; and to see at a glance what a project holds, how far each trace reaches and which items lack one. When I ask, I need to be told of item tags in files the tool does not read.

```xml tyr
<tyr-field name="key">STK-4</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="674845e2-4c38-4bb7-931f-958517e1ea45" type="stakeholder-req" priority="must">
```

### Find, query and trace

As an engineer, I need to find items by type, field values, text and relations, to follow traces upstream and downstream, and to read an item's text as it is meant to be read, formatted with working links, or exactly as written, and to search by a few words, wherever in an item they stand, being told where, or by a query, order the matches by any field, pick several of the matches and read them together, so that I can answer impact and coverage questions.

```xml tyr
<tyr-field name="key">STK-5</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="ccc039ea-499d-4a31-930f-4c00d32f008a" type="stakeholder-req" priority="should">
```

### Author items from templates

As a requirements author, I need new items created from per-type templates with ids assigned for me, and no link or value in one that I did not choose, what its neighbour has being offered only, unless I ask for an item like another one, which then says what it took and what not, and I need the item of a new test to start above the test function that has none yet, so that items are consistent, I never hand-write ids, a test and its item stand together, and no trace is there that nobody meant.

```xml tyr
<tyr-field name="key">STK-6</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="d739c7d3-d42f-422d-ad67-923035ecc220" type="stakeholder-req" priority="must">
```

### Safe, minimal edits

As a requirements author, I need every change tyr makes (links added and removed, fields set, items created or retired) to follow the model and to touch only what it changes, keeping every attribute and the rest of the file as written, and a change tyr refuses to leave every file as it was, one it cannot read too, so that a review shows the real change and nothing else, and no file is lost.

```xml tyr
<tyr-field name="key">STK-7</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="af979238-beb2-4673-84dc-cd7b065ad57a" type="stakeholder-req" priority="should">
```

### Interactive browsing

As an engineer, I need an interactive terminal view to see the whole project as a tree, walk traces, search items, read their text, and create and link items, so that I can explore a project without composing queries.

```xml tyr
<tyr-field name="key">STK-8</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="40883d24-fb3c-4280-aba0-78cd400d3a38" type="stakeholder-req" priority="should">
```

### AI assistant access

As a developer using an AI assistant, I need the tool's commands available to the assistant over MCP, with a read-only mode, so that it can analyse and, when allowed, edit requirements.

```xml tyr
<tyr-field name="key">STK-9</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="aed44a15-5f40-4c70-bbe5-7dda0442dee5" type="stakeholder-req" priority="should">
```

### Scriptable and convenient command line

As a developer, I need machine-readable output for scripts and CI, and tab completion of commands, types and items, so that the tool is fast to use by hand and by machine.

```xml tyr
<tyr-field name="key">STK-10</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="109e6501-506e-4302-8bc1-c8d47aaefb21" type="stakeholder-req" priority="must">
```

### Linux, macOS and Windows

As a team member, I need the tool to work the same on Linux, macOS and Windows, so that everyone in a mixed team can use it on the same repository.

```xml tyr
<tyr-field name="key">STK-11</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="395de277-7eab-4559-88c5-5ad8f7e91057" type="stakeholder-req" priority="should">
```

### New frontends without changing the core

As a maintainer, I need the requirements data available to new kinds of clients, such as a REST service or another user interface, through one library interface, so that a new frontend is added without changing how requirements are read, checked or edited.

```xml tyr
<tyr-field name="key">STK-12</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="7b99f779-e7f9-415f-bc23-00e01d848a05" type="stakeholder-req" priority="should">
```

### New file formats without changing the core

As a team member, I need requirements in the file formats my project uses, including languages tyr does not know yet, so that adding a format is a small, local change (a line of model configuration, or one format in the code) rather than a change to how items are read, checked and edited.

```xml tyr
<tyr-field name="key">STK-13</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="acc761f7-21e4-4b98-8df6-4fffcbc03e47" type="stakeholder-req" priority="could">
```

### Visible performance

As a team member with a large repository, I need to see how long the tool takes to read and index the project, so that I can judge whether it is fast enough to run on every save and in CI, and notice when it gets slower.

```xml tyr
<tyr-field name="key">STK-14</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="c3e1e257-7392-40df-9d7b-b79eeb3b70c8" type="stakeholder-req" priority="should">
```

### Requirements worded as obligations

As a quality engineer, I need the tool to flag requirements that are not worded as obligations (no shall, should or must, or no title), with the obligation stated in the requirement's own text, not only in a note or warning beside it, and to flag what our phrasing rules forbid, such as vague words, a missing acceptance criterion or two needs in one item, with the words and rules configurable per item type, so that vague statements are found before review and the check can gate CI.

```xml tyr
<tyr-field name="key">STK-15</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="1c844f94-13c8-4104-8dc8-6e7737e0a6d1" type="stakeholder-req" priority="should">
```

### Work on one part of a project

As an engineer working in one area of a large project, I need to list, count, show and check only the items in a directory or file, from wherever I am in the project, so that I see what concerns my part (and can gate a commit on the files it touches) while links to the rest of the project still count.

```xml tyr
<tyr-field name="key">STK-16</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="d3b1b04c-5c19-47d1-92fd-4309759e8c53" type="stakeholder-req" priority="should">
```

### Edit items in my own editor

As an engineer, I need tyr to open an item in the editor I use, at the line where the item starts, from the command line and from the terminal UI, on Linux, macOS, Windows and WSL, and to be told, back in the terminal UI, what my edit changed and which links and checks it touched, so that writing the text of a requirement happens where I am fastest and I see at once what follows from it.

```xml tyr
<tyr-field name="key">STK-17</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="e7cc73b7-6fb0-4eee-b8bf-de1466866a31" type="stakeholder-req" priority="should">
```

### Know what a change affects

As an engineer changing requirements or tests, I need to see which items a change added, modified or removed and every item that depends on them, which files with items or events changed beside the items (a table between two requirements, a run's results), since none of the items tells, without a word on files that hold neither, such as code, which are no business of tyr's, and the history of one item, so that I know what to review again. Projects that keep their requirements outside version control must still work, and are offered only what needs no history.

```xml tyr
<tyr-field name="key">STK-18</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="71c12c16-0c9c-4ca2-a4a9-cf2666f8a773" type="stakeholder-req" priority="should">
```

### Retire requirements without deleting them

As a requirements engineer, I need to retire an item while keeping its text, key and links, so that its history and references stay valid and its key is never reused, also when somebody would delete a released one by the way, while everyday listings, counts and coverage only show the items that still apply.

```xml tyr
<tyr-field name="key">STK-19</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="39a4b92e-575e-4e48-af35-3b20a51f83aa" type="stakeholder-req" priority="should">
```

### Links across projects

As a requirements engineer, I need items in one tyr project to link to items governed in another tyr project with its own model, in the same repository or in another one cloned wherever each user or agent keeps it, so that a supplier's requirements trace to the customer's without copying them, and several checkouts can be worked on at once. Where I name the version of that project mine needs, I need to be told when the copy at hand is another one. One session, by command line, in the browser or through an assistant (as far as allowed), shall be able to maintain a project and the projects it links into, each against its own model, except those its model marks as maintained elsewhere. A project whose items others satisfy or verify in projects of their own shall see that in its coverage and in what a change reaches, from those it names. A project that is not available must never make a trace look complete.

```xml tyr
<tyr-field name="key">STK-20</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="722dc084-5082-40dd-b33b-673c7996a751" type="stakeholder-req" priority="should">
```

### See what changed in an item

As a reviewer of requirements, I need to see what changed in an item between two versions (which fields got which values, also inside a value of many lines, which links were added or removed, and which words of its text changed) without reading the diff of whole files, for one item or for everything that changed since a baseline, including changes to the information model and to the projects mine links into, so that I review the change itself.

```xml tyr
<tyr-field name="key">STK-21</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="3d28c959-d035-4f38-bca1-cc1893d9ed6b" type="stakeholder-req" priority="should">
```

### Everyday work within reach in the terminal UI

As a requirements engineer, I need the tasks I do every day to be found in the terminal UI without reading the manual, a key to do the same thing in every view and to reach tyr on every platform's terminal, the view of a command to open from that command with its arguments, and the screen to stay readable on a small terminal, so that I work in it instead of beside it.

```xml tyr
<tyr-field name="key">STK-22</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="19551f03-399d-4247-a5e6-be23e42b53fc" type="stakeholder-req" priority="should">
```

### Maintain items without an editor

As a requirements author, I need to change a field such as an item's status, remove a link, point one at another item without a moment in which it is missing, retire an item and move items or a document's sections elsewhere from tyr itself, for one item or for many at once, seeing first what a change of the fields of many would do, and in the terminal UI and the web UI also what pointing or removing their links would, with the model enforced and the rest of the file untouched, so that routine maintenance does not need an editor and cannot break the file.

```xml tyr
<tyr-field name="key">STK-24</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d" type="stakeholder-req" priority="should">
```

### Work by task

As an engineer, reviewer or auditor, I need views for browsing, for reviewing what changed and for auditing problems and coverage gaps, that work the same way, so that I see what my task needs without composing queries, and to review or audit without any risk of changing files.

```xml tyr
<tyr-field name="key">STK-23</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="7becbba7-43b7-4dc4-84ec-7e9ce5177b02" type="stakeholder-req" priority="could">
```

### Refer to documents outside the project

As an engineer, I need an item to point to a document on the web, such as the standard or regulation it follows, with a readable title, and to open that document from where I read the item, on whichever system I work on.

```xml tyr
<tyr-field name="key">STK-25</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="e92bda7f-9c13-4714-8460-6db775b52847" type="stakeholder-req" priority="should">
```

### Learn tyr quickly

As a new user, I need the tool to tell me what it can do and how, in its help, its examples and its documentation, which starts from one page that says what tyr is and does and leads to every other document, and I need that documentation to match the tool, also when I open a project that needs another one I have not got yet, so that I can start without asking someone.

```xml tyr
<tyr-field name="key">STK-26</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="2e60b1cf-22cd-424a-bd6c-6b04215401d7" type="stakeholder-req" priority="should">
```

### Not tied to one version control system

As a team, I need tyr to work without version control and to use ours, which may not be git, through one replaceable part, so that adopting tyr does not dictate our tools.

```xml tyr
<tyr-field name="key">STK-27</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="00d893c4-0eab-4b60-9df2-2e80f6a3dc15" type="stakeholder-req" priority="should">
```

### Responsive on large projects and long histories

As a user of a large repository, I need answers to start at once and to cost little when I only want the first part of them, such as the last commits, and a web UI that opens a large project and its documents at once and follows a change by reading again only what it touched, a web UI or terminal UI left open that costs next to nothing while nothing changes, and one file of tens of thousands of items to be read, checked and written, and one of thousands to be compared with its earlier versions, in seconds, not minutes, and a query that would take minutes to be refused with the reason, and one I no longer wait for not to hold up the next, so that I keep using the tool on every change.

```xml tyr
<tyr-field name="key">STK-28</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="98752fb9-17eb-42cb-908c-897b84769f30" type="stakeholder-req" priority="should">
```

### Work alongside other tools and agents

As an engineer working with an editor, version control and AI agents on the same files, I need tyr to notice changes others make and to show me which items they changed and who changed them until I have looked, in the terminal as in the browser, to work in several checkouts at once, to make edits that merge cleanly, and, when the project's folder goes while tyr runs, to stay with my project, to be told so, and to keep the items tyr still has until I decide, so that people and agents can work in parallel.

```xml tyr
<tyr-field name="key">STK-29</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="fc8860fa-29bc-4b25-a43d-0899e019d18e" type="stakeholder-req" priority="should">
```

### Requirement text reads alike in tyr and on the code host

As a requirements engineer, I need the Markdown that GitHub and GitLab show, such as tables, task lists, alerts, footnotes and links, to read the same in tyr, so that a requirement written once reads alike wherever it is reviewed, and notes and warnings stand apart from the obligation.

```xml tyr
<tyr-field name="key">STK-30</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="30f11145-e2fa-4429-bb94-6d23fd815359" type="stakeholder-req" priority="should">
```

### Read requirements in their document

As a reviewer or author, I need to read a specification as the document it is, its headings, prose and requirements in order, with each requirement marked and its key attributes and links beside it, and the project to say which attributes those are, in the terminal UI, the web UI and also as command-line output, and any other Markdown document of the project (a README, design notes) rendered the same way, following its links to other documents and, in the web UI, with the project's pictures where a text names them, so that I review requirements in context without leaving tyr.

```xml tyr
<tyr-field name="key">STK-31</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="08570bb3-5254-4e0c-87c4-9f7e79aaa403" type="stakeholder-req" priority="should">
```

### Confirm links after their target changes

As a safety engineer, I need each trace link to record that it was reviewed against its target as the target then was, and to be told when the target changes afterwards, also of a link another project writes to an item of mine, with a gate for CI that fails while a link waits for review, so that links are reviewed again as safety standards (ISO 26262, IEC 62304, DO-178C) require; a link the model does not allow, or one to an obsolete item, must be removed or retargeted, so I must not be asked to confirm it, nor be able to. A link brought in from another tool, where it was marked as needing a review, must arrive as needing one. When one mechanical change, such as a renamed value, touches many links, I need to confirm them together after reading it once, without a real change passing among them. When I link many items in one step, or an assistant confirms links for me, no link must read as reviewed whose two items nobody looked at. When an auditor asks when a link was reviewed, I need the commit that recorded it, and to be told where that is not known, rather than a date that may be another review's. When I confirmed a link too soon, I need to take that back, and the link to wait for its review again. When a change takes a review away, I need its diff, its report and its impact to say so. When two branches bring together a review and a text that were never read together, I need to be told. Projects that do not need this must not be affected by it.

```xml tyr
<tyr-field name="key">STK-32</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="21281b2d-e7be-4e1c-919f-98287792a0b9" type="stakeholder-req" priority="should">
```

### An assistant does the whole job in tyr

As a requirements engineer working with an AI assistant, I need the assistant to start a project, write its model, and write, reword and maintain its requirements through tyr's tools alone, without editing files by hand or falling back to the command line, with answers sized to what it asked, with each write saying what tyr's check now finds in what it wrote, so that its work is checked by tyr as it goes and costs no more calls and reading than the job needs. Where the assistant can edit files itself, I need it to be able to do so instead, told exactly where each item is and with tyr settling ids, links and what tyr writes afterwards, so that it uses whichever way costs less.

```xml tyr
<tyr-field name="key">STK-33</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="35e9bdb3-0b99-494d-ae67-cf081e10d5d4" type="stakeholder-req" priority="must">
```

### Refer to items in text

As a requirements author, I need to refer to other items from a requirement's text and from a document's prose, written so that the reference reads as a link on the code host, is checked like a link, and is kept up to date when the item's key, title or place changes; and to be told when a list's query names an item by a key that no item has, since the list then silently lacks that item. A list in the text must also be able to show the items a query finds, and a table chosen fields of the items it names or finds, kept up to date in the file so that the code host shows them, also in a source comment, where only plain ASCII text fits. I need to place a new list or table where it belongs in a document, under a heading, to turn all the keys typed in a text into references at once, without reviewing its links again, and to take a reference, a list's entry or a whole list or table out again without retyping what tyr wrote. A document that only refers to items must be part of the project. Where a project wants it, I need keys written as plain text found, and turned into references, so that a mention typed by hand is kept up to date too.

```xml tyr
<tyr-field name="key">STK-34</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="fb8eb46f-e9e9-42bd-8c9a-34cfbd185dbf" type="stakeholder-req" priority="should">
```

### Links written and read by hand

As an engineer who edits the files, I need to write a link to an item by its key and have tyr turn it into the lasting link, and, if my project wants it, to see in every raw file and diff which item a link points to, so that I need not copy ids to link and can read links without tyr.

```xml tyr
<tyr-field name="key">STK-35</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="64db3fec-cf29-48ca-b5aa-6382905b7048" type="stakeholder-req" priority="must">
```

### Several writers at once

As a requirements engineer whose project is changed by several programs at once (an AI assistant through MCP, a web or terminal UI, the command line and a text editor), I need tyr never to lose or overwrite a change it did not see, of the model as of an item: two writers must never take the same key, a change based on an item as it was must be refused once someone else changed it, a long-running front end must learn what changed and who changed it, and a writer that waits for a person or is stuck must not hold up the others silently or for ever: they must say whom they wait for and give up in time, a write that cannot be kept apart from the others must be refused and say why, never made all the same, writers must take their turns fairly, none waiting while many that came later pass, and I must be able to find out which writers waited for others and how long each held them up, so that I can let an assistant work while I review and edit.

```xml tyr
<tyr-field name="key">STK-36</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="8cf40616-a576-4942-a1fc-5f8ae5cc4a24" type="stakeholder-req" priority="should">
```

### Review and edit in a browser, live

As a reviewer and author of requirements, many of them written or changed by AI assistants, I need to browse, read as documents, review and edit a project's items and documents in a web browser, from the first document of an empty project on, in a narrow window as in a wide one, with the same words, views and checks as the terminal UI and the command line, and to see changes made by an assistant, the command line or an editor as they happen, each listed once however many projects use the one it changed, so that I can follow and review an assistant's work without a terminal. An assistant must be able to reach the same project over the network while I work, only as far as I allow it, and nothing must be reachable by other users or web pages on my computer.

```xml tyr
<tyr-field name="key">STK-37</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="df1875e7-2c9c-4833-bf15-49a1c3ba35a0" type="stakeholder-req" priority="should">
```

### Be shown what an assistant did and points at

As a reviewer working beside an AI assistant, I need the assistant to be able to point me at what it did, in every web UI and terminal UI I have open for the project at once: several places in the order to look at them (items, a document, a link to review, the changes to an item, the problems in a file), each with a note, and a message saying what it did and why ("I reworded SW-12 and linked it to SYS-3; please review the link"). I go through the places, keep them for later or dismiss them, in whichever UI I am using, and my answer there counts in the others: nothing in my window moves on its own, and the assistant does not wait for me. The assistant can ask later what I did with it, and tell a request I never saw from one I have not answered.

```xml tyr
<tyr-field name="key">STK-38</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="0d77b594-c5ba-4935-8d0d-80121334d26e" type="stakeholder-req" priority="should">
```

### Find text in what I read

As a reader of requirements, in the terminal UI or the web UI, I need to find a word in the item or the document I am reading, as I see it: in the items, their titles and the text between them, and not in what the view hides, so that I get to the passage I look for without leaving the page.

```xml tyr
<tyr-field name="key">STK-39</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="d73255a0-15e6-45f2-8813-152b32c31796" type="stakeholder-req" priority="should">
```

### Describe documents with fields

As a requirements engineer, I need to give each document fields of my own (an owner, a status, a version), declared in the model as item fields are, and to find documents and the items in them by those fields, so that documents are managed with the requirements they hold and not in a separate tool.

```xml tyr
<tyr-field name="key">STK-40</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="324e8fac-eb01-4a84-8867-5f94dacf38a1" type="stakeholder-req" priority="should">
```

### Fields computed from others

As a requirements engineer, I need fields whose value the model computes from an item's other fields and its document's fields, such as a key made of the document's domain and the item's sequence number, or a total of two numbers, so that such values are always right without being written or kept up by hand, yet can be found, shown and queried like any other field.

```xml tyr
<tyr-field name="key">STK-41</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="bc10976c-f952-454c-8207-4740ee699972" type="stakeholder-req" priority="should">
```

### Requirements in a sub-directory of the repository

As a developer, I need to run tyr, its terminal and web UIs and its MCP server from the top of my repository while the requirements project lies in a sub-directory of it, so that I and my assistant need not change into that directory or name it with every command, and the repository cannot point tyr at files outside its own tree.

```xml tyr
<tyr-field name="key">STK-42</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="55d703e7-576b-433a-b522-3a2cb8230092" type="stakeholder-req" priority="should">
```

### Mentions of other tools' items open there

As a requirements engineer, I need a mention of an item another tool keeps, such as a bug `BUG-42` in our tracker or a page of our wiki, to open that item from tyr's views, so that I and the people who read the requirements reach what a requirement refers to without copying its number into another tool, while the files keep the mention as I wrote it.

```xml tyr
<tyr-field name="key">STK-43</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="7542a996-90c6-4a43-95a8-9b379d0d7e07" type="stakeholder-req" priority="should">
```

### Keep the items I work on at hand

As a requirements engineer or reviewer, I need to pin the items and documents I work on to a short list of my own, in the order I choose, that every front end of tyr shows, the same list whichever of the projects I opened together I look at, and that outlasts a restart, so that I go back to any of them in one step across documents and projects; the list shall be mine, not part of the project, and an assistant shall only suggest items to it, never change it.

```xml tyr
<tyr-field name="key">STK-44</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="b7ff2d46-23e3-473f-bc2f-b548faed99f3" type="stakeholder-req" priority="must">
```

### Reports I can rely on

As a safety engineer who qualifies the tool for a safety standard (ISO 26262-8 clause 11), I need every check to read every item the project's files hold or tell me which files and directories it could not read, and to give the same report for the same files on every run and system, and never to pass a gate having checked nothing, so that its reports can stand as evidence without a second tool.

```xml tyr
<tyr-field name="key">STK-45</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="4f1d8fb8-dcda-4450-aa4b-1702baf51d16" type="stakeholder-req" priority="should">
```

### Turn an existing document into items

As a requirements engineer bringing an existing specification into tyr (a customer's document converted to Markdown, a design document), I need to turn chosen paragraphs of it into items where they stand, one or many at a time, with their wording unchanged, in the terminal UI, the web UI and through an assistant, and to turn an item made by mistake back into text, so that the document becomes traceable requirements without retyping or reordering it and a reviewer can see that no word changed.

```xml tyr
<tyr-field name="key">STK-46</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="58af8d4e-f7a3-4b22-95a6-1ad932b888ef" type="stakeholder-req" priority="should">
```

### Qualify the tool with little effort

As a safety engineer who qualifies tyr for a project under a functional-safety standard (ISO 26262-8 clause 11), I need each release to name the requirements of the uses I classify, to come with cases and expected results that I can run against the installed binary in my own environment, to give a report naming the version, the binary and a verdict per requirement, to carry the results of tyr's own tests and cases on the release's commit, per requirement, as evidence I can read with tyr, and to list its known malfunctions and what changed per use, so that I can validate the tool without building it or writing my own tests.

```xml tyr
<tyr-field name="key">STK-47</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67" type="stakeholder-req" priority="should">
```

### The evidence of a baseline and of a change in one report

As a safety engineer archiving a baseline, and as the reviewer of a change, I need one report that names its source and how it was made and says what the baseline holds, how its items trace, what is open and what changed since the last baseline, or what a branch changes, affects, opens and closes, and which gaps were accepted rather than closed, and whether a run's results were given to it, and which files with items or events changed outside of them, readable on the code host, as a file to hand to somebody without tyr, and archivable as data, so that the evidence of a baseline or a review is one artifact and not five outputs put together by hand.

```xml tyr
<tyr-field name="key">STK-48</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="b9d4ace7-1ea8-4352-9491-16cd1d197ffb" type="stakeholder-req" priority="should">
```

### The results of a run, per requirement

As a safety engineer, and as the tester who runs the tests, I need the results of a run (tests passed or failed, reviews accepted or rejected, findings of a tool) to stay in the run's own files as small tags that name the item they are about, and tyr to say per item, and per requirement those items verify, whether it passed, failed or was not concluded in that run, on an identified version, also one before the present, and which passes were made before the item or its test read as they do now, or rest on a link that nobody has reviewed though the model asks for it, or on one made only after the run, and, for a run that by design covers part of the project (one system, one variant, one rig), which items it was not meant to judge and why, and, where I name what makes runs different (the machine, the variant), in which of those runs a test has no result, and what a pass says nothing of, such as a variant in which no test of the requirement was expected, and to tell me first, in a few lines, what a run leaves open and why, and to let me look at the part of a run I ask about, such as the requirements of one safety level, without that part ever being taken for the whole, so that the verification status of a release is evidence I can archive and not a table put together by hand.

```xml tyr
<tyr-field name="key">STK-49</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc" type="stakeholder-req" priority="should">
```

### One product, several projects, each judged on its part

As a safety engineer of a project that uses a configurable product, I need my project to state which part of the product it uses (by document and by the product's features), without a link per product requirement, so that the product's own test results are judged against that part only, every requirement of it shown as passed, failed or not verified, and every product requirement left out shown with the reason; a part that cannot be read is never taken for a part that is empty; a product requirement that my project replaces by its own may be left out on purpose, and I am told when it is not left out; and a change in the product that changes my part must not go unnoticed.

```xml tyr
<tyr-field name="key">STK-50</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="3ec3b435-c1b2-49ae-9ed8-da56c434db2e" type="stakeholder-req" priority="should">
```

### Share the model's definitions between projects

As a project lead of a product line, I need my project to take field types, item types, link types, event sources and event types from another tyr project, as that project defines them now, adding only what is my own, while where my items are and how their keys read stays mine, so that projects that share requirements, tests and runs check them the same way and each definition is owned in one place. Projects shall be able to refer to each other, and a project tyr cannot find must be named, with where tyr looked, rather than read as if it gave nothing.

```xml tyr
<tyr-field name="key">STK-51</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5" type="stakeholder-req" priority="should">
```

### Put a requirement under a chapter

As a requirements author, I need to put a new requirement, or one I move, under a chapter's heading, also one that holds no requirement yet, in the terminal UI, the web UI, on the command line and through an assistant, to be told where it goes, and, when I move one, to be offered the places of its own document in their order, others only when I ask for them, so that I can fill a document's structure without an editor and nothing lands in the wrong chapter.

```xml tyr
<tyr-field name="key">STK-52</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="8de2721d-aa41-4816-8442-b7c0489df180" type="stakeholder-req" priority="should">
```

### Restructure a document by its chapters

As a requirements author, I need to move a chapter with everything in it to another place of its document or to another document, to add one and to rename one, in the terminal UI, the web UI, on the command line and through an assistant, and to be told what goes along, which level it gets, which places cannot take it and why, and which links lead nowhere, in the terminal UI and the web UI before I do it, elsewhere in the answer, so that a document can grow and be put in order without an editor, and no requirement ends up under another heading unseen.

```xml tyr
<tyr-field name="key">STK-53</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="fda65c7d-010c-4f20-aba0-6ebfcdc3a8ef" type="stakeholder-req" priority="should">
```

### Look at a project somebody else made

As an engineer who gets a project from a supplier, a customer or the internet, I need to check, read and report on it with tyr without its files starting programs on my computer, so that looking at a project is no more than looking.

```xml tyr
<tyr-field name="key">STK-54</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5" type="stakeholder-req" priority="should">
```

### See what a run leaves open where I read requirements

As a developer or tester with a run's results at hand, I need to see in the terminal UI and in the browser which requirements the run leaves open and why, down to the failing test, its run and its line in the log, and beside a requirement or test that I read what the run says of it, from the files I name, there or as I start, and without mistaking that view for the evidence, so that I can go from a failure to the requirement and its test without another tool.

```xml tyr
<tyr-field name="key">STK-55</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="2a564361-2767-49ec-ad96-3b76362ddd1b" type="stakeholder-req" priority="should">
```

### How far a project is

As a project lead, and as anyone who opens a project, I need one look, in the terminal UI, the browser, on the command line and in a report, to tell how many requirements are decided, how many have what the model asks for, what a run I named says of them, and what is left to review and to repair, each in the same words and leading to its list, so that nobody takes a project without errors for a finished one. When the text of a decided requirement changes, I need to be told at the write, after a merge and in the report of the change, so that an agreement to one wording isn't taken for one to another.

```xml tyr
<tyr-field name="key">STK-56</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="5537e432-a9ec-4d20-9f5c-101cb1e53266" type="stakeholder-req" priority="should">
```

### Split a requirement

As a requirements author, I need to take a part of a requirement out into one of its own, with what holds for both filled in, and to be told which tests and links were meant for the whole and say of each, in the same step, which part it is about, and to take the split back while nothing else changed, so that each requirement says one thing and none counts as tested that no test was written for.

```xml tyr
<tyr-field name="key">STK-57</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="f18049b0-19ee-4c5d-a367-7ef132c1f64d" type="stakeholder-req" priority="should">
```

### What changed for one customer or variant

As a product manager of a product with variants, and as an engineer of a project that uses part of it, I need to see what changed between two versions in the requirements that apply to one variant or project, including those that began or ceased to apply without a change of their own, and to see what was left out, so that release notes and the decision to take a new version rest on the whole change.

```xml tyr
<tyr-field name="key">STK-58</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="8dd9ae27-20f5-49b0-8e63-d6ac2d761d7e" type="stakeholder-req" priority="should">
```

### What a pass is worth, and no names

As a tester, and as the one who reads the results of a run, I need to see beside each count of passes how many of them are of an older wording, and beside each result what the project chose to show there, such as the day and the sheet with the measured values, so that I know what a pass is worth without counting rows. Who tested shall not stand in an output by itself: results are about the product, not about the people, and a report goes to readers the files were not meant for.

```xml tyr
<tyr-field name="key">STK-59</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100" type="stakeholder-req" priority="should">
```

### A report for a reader without tyr

As a project lead who hands evidence to a customer or an assessor, I need a report as one file that opens in any browser, without tyr, a network or other files, can be read, searched and printed, and says the same as the Markdown report, so that they can judge it without learning a tool. I need to make that file in the browser too, where I have neither a command line nor the project's folder.

```xml tyr
<tyr-field name="key">STK-60</tyr-field>
</tyr-item>
```
