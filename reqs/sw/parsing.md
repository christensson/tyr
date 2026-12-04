# Software requirements: parsing and scanning

`<tyr-item id="8454cb39-8c77-495a-a5b4-a4a71848f773" type="sw-req" status="implemented">`

### Item syntax

tyr shall read items as `<tyr-item id type ...>` nodes whose other attributes and `<tyr-field>` children are fields and whose `<tyr-link type target>` children are links; the remaining text is the item's data and its first line the title.

`<tyr-field name="key">SW-PARSE-1</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`

`<tyr-item id="ce1360d8-608b-4da4-aa45-f3ea7863d740" type="sw-req" status="implemented">`

### Tolerant of other markup

tyr shall recognise only its own tags and treat any other `<` (HTML, generics, comparisons) as text.

`<tyr-field name="key">SW-PARSE-2</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`

`<tyr-item id="7f58930a-86e1-466c-9f5f-d1e028bc3c37" type="sw-req" status="implemented">`

### Structural errors

tyr shall report malformed tags, nested or unterminated items, stray closing tags and links or fields outside an item, with file, line and column, and keep scanning.

`<tyr-field name="key">SW-PARSE-3</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>`

`</tyr-item>`

`<tyr-item id="ad0bc157-46fd-45e4-8864-f08fc43fec0e" type="sw-req" status="implemented">`

### Code in Markdown ignored

Tags inside fenced code blocks and inline code spans shall be ignored, in Markdown files and in source comments.

`<tyr-field name="key">SW-SYN-1</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`

`<tyr-item id="7335ed05-2433-4fea-b261-212490165526" type="sw-req" status="implemented">`

### Items only in comments

In files of comment-based formats, tyr shall read items only from comments, skipping string literals (including raw and template strings) so that comment markers inside them do not start comments.

`<tyr-field name="key">SW-SYN-2</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`

`<tyr-item id="9ef9e776-4cc3-4b73-87d0-95c702affe5d" type="sw-req" status="implemented">`

### Comment markers stripped

Item data read from comments shall have comment markers, continuation stars and common indentation removed.

`<tyr-field name="key">SW-SYN-3</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`

`<tyr-item id="46c6c6e5-a7a6-4bed-9492-d14bd6caa245" type="sw-req" status="implemented">`

### Project scan

tyr shall scan all files below the root whose extension belongs to a file type of the model, skipping hidden files, paths listed in `.gitignore` and `.tyrignore`, and directories containing their own model.

`<tyr-field name="key">SW-SCAN-1</tyr-field>`

`<tyr-link type="refines" target="8d410291-9ddc-4162-81ee-253e15455d05"/>`

`</tyr-item>`

`<tyr-item id="e027db37-cc87-4262-a221-6eab95dd17ce" type="sw-req" status="implemented">`

### Visible tags in rendered Markdown

In Markdown, tyr shall also read a tag written as a code span that is alone on its line, and shall write tags that way by default, so that GitLab and GitHub show them when rendering the file; with `tags: hidden` on the markdown file type it shall write plain tags.

`<tyr-field name="key">SW-PARSE-4</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`

`<tyr-item id="0803e489-969c-45b5-8a62-42f15333469e" type="sw-req" status="implemented">`

### Title of an item

tyr shall give every item a title taken from its text, as the item's format defines it: in Markdown files and in comments (whose text tyr reads as Markdown) the first heading in the item (ATX or setext, not inside a code fence), else the first non-empty line. Emphasis markers and link syntax shall be removed from the title; code spans shall be kept as written.

`<tyr-field name="key">SW-PARSE-5</tyr-field>`

`<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>`

`</tyr-item>`
