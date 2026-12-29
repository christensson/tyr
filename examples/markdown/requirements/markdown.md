# How tyr shows Markdown

This specification describes how tyr shows the text of requirements written in Markdown.
Each requirement is written in the syntax it describes. Open it with `tyr tui` to see
every one rendered, and press `v` to compare with the text as written. Press `4` to read it
as a document, with each requirement's key, status and reference beside it.

```xml tyr
<tyr-doc tyr-layout="spec"/>
```

```xml tyr
<tyr-item id="0fd83804-3dd4-490e-8ed1-b7bf01ecb808" type="md_req" status="approved">
```

### Show Markdown readably

The TUI shall show the Markdown text of an item styled for the terminal, with nothing
lost: a feature without a terminal form shall be shown as written, and the text exactly
as written shall always be one key away. It follows CommonMark and the extensions that
GitHub and GitLab both support. The requirements below say how for each feature.

```xml tyr
<tyr-field name="key">MD-0</tyr-field>
<tyr-field name="ref">CommonMark specification <https://spec.commonmark.org/0.31.2/></tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="f6ddef05-4947-4f84-a817-4c922c477d6c" type="md_req" status="approved">
```

### Headings

A requirement's text may contain headings in both styles. The first heading of an item is
its title, as in this one; the TUI shows every heading in bold.

Setext heading
--------------

A line underlined with `===` or `---` is a heading too.

```xml tyr
<tyr-field name="key">MD-1</tyr-field>
<tyr-field name="ref">CommonMark: ATX headings <https://spec.commonmark.org/0.31.2/#atx-headings></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ebcd7343-038f-4e58-ba56-2eb4d6c04a81" type="md_req" status="approved">
```

### Emphasis

The TUI *shall* show *italic*, **bold** and ***bold italic*** text with those styles, and
~~struck-out~~ text struck out. Underscores inside words, as in snake_case_names, are
plain text, and so is a lone * between spaces: 2 * 3 * 4.

```xml tyr
<tyr-field name="key">MD-2</tyr-field>
<tyr-field name="ref">CommonMark: emphasis <https://spec.commonmark.org/0.31.2/#emphasis-and-strong-emphasis></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5daabed5-7d8a-481d-a1bd-c9f7ad969577" type="md_req" status="approved">
```

### Code

Inline code such as `tyr check --strict` shall be shown in a code style, and a fenced code
block exactly as written, with its language name:

```rust
fn main() {
    println!("**not bold** inside code");
}
```

```xml tyr
<tyr-field name="key">MD-3</tyr-field>
<tyr-field name="ref">CommonMark: code spans <https://spec.commonmark.org/0.31.2/#code-spans></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a085f35f-0e1a-42d2-8dd2-8a28c2c7f6e8" type="md_req" status="approved">
```

### Bullet lists

Bullet lists shall be shown with a bullet and a hanging indent:

- a short item
- an item long enough to wrap onto a second line in a narrow pane, where the wrapped
  part lines up under the text and not under the bullet
  - a nested item
  - another nested item
- the last item

```xml tyr
<tyr-field name="key">MD-4</tyr-field>
<tyr-field name="ref">CommonMark: lists <https://spec.commonmark.org/0.31.2/#lists></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9bd6699c-d1f8-43e9-8d8b-1e212505c5fb" type="md_req" status="draft">
```

### Numbered lists and task lists

Numbered lists shall keep their numbers:

1. read the requirement
2. check its links
3. approve it

Task lists shall show which tasks are done:

- [x] write the requirement
- [ ] review it

```xml tyr
<tyr-field name="key">MD-5</tyr-field>
<tyr-field name="ref">GitHub Flavored Markdown: task list items <https://github.github.com/gfm/#task-list-items-extension-></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7e1d9583-11ed-41ad-9894-626ae47636f5" type="md_req" status="approved">
```

### Quotes

Quoted text, such as a customer's words, shall be set apart with a bar:

> The brakes *must* engage the moment the pedal is pressed.

The text after a quote is an ordinary paragraph again.

```xml tyr
<tyr-field name="key">MD-6</tyr-field>
<tyr-field name="ref">CommonMark: block quotes <https://spec.commonmark.org/0.31.2/#block-quotes></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6ea92544-9428-4c8c-9ce9-6e99882a26aa" type="md_req" status="approved">
```

### Tables

Tables shall be drawn with aligned columns, as the separator row asks:

| Signal | Source | Budget (ms) |
|:-------|:------:|------------:|
| pedal | sensor | 2 |
| actuator | controller | 10 |
| brake light | body | 100 |

The first column is aligned left, the second centred and the third right.

```xml tyr
<tyr-field name="key">MD-7</tyr-field>
<tyr-field name="ref">GitHub Flavored Markdown: tables <https://github.github.com/gfm/#tables-extension-></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6fe9a60e-077b-46be-8d55-9f412150b4b0" type="md_req" status="approved">
```

### Links

A link such as [the CommonMark specification](https://spec.commonmark.org/) shall be shown
as its label, underlined, and an autolink such as <https://commonmark.org> as its address.
A field of type `url`, such as `ref` below, opens in the browser with `u`.

```xml tyr
<tyr-field name="key">MD-8</tyr-field>
<tyr-field name="ref">CommonMark: links <https://spec.commonmark.org/0.31.2/#links></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4a5fd77d-a2f1-4868-95c0-ad0c0485d240" type="md_req" status="draft">
```

### Images

The web UI shall show an image of the project where it stands; a click opens it in full
size. A terminal cannot show pictures: there an image shall be shown by its description.

![Block diagram of the brake controller](diagram.svg)

An image that cannot be shown shall say so. The file of the next one is missing on purpose:

![Timing of a brake request](timing.png)

```xml tyr
<tyr-field name="key">MD-9</tyr-field>
<tyr-field name="ref">CommonMark: images <https://spec.commonmark.org/0.31.2/#images></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="88f92e8a-3596-45b4-a8c2-cdd3332412d3" type="md_req" status="approved">
```

### Rules and line breaks

A horizontal rule shall be drawn across the pane:

---

A line that ends in a backslash\
keeps its line break, so that an address or a short verse\
stays on separate lines.

```xml tyr
<tyr-field name="key">MD-10</tyr-field>
<tyr-field name="ref">CommonMark: thematic breaks <https://spec.commonmark.org/0.31.2/#thematic-breaks></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c30ffe8c-c7e2-46f8-b634-5cd5684b52ee" type="md_req" status="approved">
```

### Alerts

A quote that starts with an alert type shall be shown as an alert: the type as a label in
its colour, and the text beside a bar of that colour, as GitHub and GitLab show it.

> [!NOTE]
> Information the reader should notice, even when skimming.

> [!TIP]
> Advice that helps, such as running `tyr check --strict` before review.

> [!IMPORTANT]
> Something the reader needs to know to reach the goal.

> [!WARNING]
> Something that needs attention at once, to avoid trouble.

> [!CAUTION]
> The possible bad outcome of an action.

GitLab also accepts the type in lower case and a title after it:

> [!warning] Safety review
> A change to an ASIL D requirement needs:
>
> - a review by the safety manager;
> - an updated safety case.

Text in an alert informs; it does not oblige. `tyr check --strict` does not count the
required words of an item, such as *shall*, inside its alerts.

```xml tyr
<tyr-field name="key">MD-13</tyr-field>
<tyr-field name="ref">GitLab Flavored Markdown: alerts <https://docs.gitlab.com/user/markdown/#alerts></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7bd556cc-b503-4a73-9331-9e201801d165" type="md_req" status="approved">
```

### Footnotes

A footnote shall keep a source or a rationale out of the sentence that states the
requirement[^why], and still in reach: the reference is shown as a number, and the note
is listed at the end of the text[^order].

A reference to a note that does not exist, such as [^missing], is shown as written.

[^why]: A requirement reads best as one short sentence. Where a figure comes from, such
  as the *20 ms* of a customer contract, belongs beside it, not in it.
[^order]: Notes are numbered in the order they are referenced, wherever they are
  written, as on GitHub and GitLab.

```xml tyr
<tyr-field name="key">MD-14</tyr-field>
<tyr-field name="ref">GitHub Flavored Markdown: footnotes <https://docs.github.com/en/get-started/writing-on-github/getting-started-with-writing-and-formatting-on-github/basic-writing-and-formatting-syntax#footnotes></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6f7fd088-d3e7-452a-ac04-60f6ca27117c" type="md_req" status="approved">
```

### Bare addresses

A web address written as it is, such as https://spec.commonmark.org/0.31.2/, shall be a
link too, as on GitHub and GitLab, and so shall www.commonmark.org. The full stop after
an address, or the parenthesis around one (see https://github.github.com/gfm/), is not
part of it, and an address in code, such as `https://example.com`, stays code.

```xml tyr
<tyr-field name="key">MD-15</tyr-field>
<tyr-field name="ref">GitHub Flavored Markdown: extended autolinks <https://github.github.com/gfm/#autolinks-extension-></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c3f1d73-61fe-498d-b263-3510fe7d1ad8" type="md_req" status="approved">
```

### Math

A formula, such as the stopping distance $d = v^2 / (2a)$ or, in GitLab's form,
$`t_{react} \le 150`$ ms, shall be drawn in the web UI, and shown as its source in the
code colour in the terminal UI, which cannot typeset it. A price such as $5 or $10 is not
a formula. A block of math is drawn on lines of its own, or shown as written and labelled:

$$
t_{total} = t_{sensor} + t_{filter} + t_{actuator}
$$

```math
a_{max} = \mu g
```

A formula with a command that tyr does not know, such as $\SI{5}{ms}$, is never drawn in
part: the web UI shows its source too, and says why.

```xml tyr
<tyr-field name="key">MD-16</tyr-field>
<tyr-field name="ref">GitLab Flavored Markdown: math equations <https://docs.gitlab.com/user/markdown/#math-equations></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="098245c8-ac43-4215-97e7-e60bcfc5e470" type="md_req" status="approved">
```

### Diagrams

A diagram written as Mermaid or PlantUML shall be shown as its source, labelled as a
diagram that GitHub or GitLab draws, so that the reader knows a picture exists:

```mermaid
stateDiagram-v2
    [*] --> Released
    Released --> Pressed: pedal down
    Pressed --> Released: pedal up
```

```xml tyr
<tyr-field name="key">MD-17</tyr-field>
<tyr-field name="ref">GitLab Flavored Markdown: diagrams and flowcharts <https://docs.gitlab.com/user/markdown/#diagrams-and-flowcharts></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="abb98ae7-3e10-4773-9439-ca32b1f7d73c" type="md_req" status="draft">
```

### What is shown as written

Some Markdown has no terminal form and shall be shown as written, so that nothing is lost:
raw HTML, such as <kbd>Ctrl</kbd>+<kbd>C</kbd>, and the extensions only one forge knows,
such as GitLab's `>>>` quotes and `[[_TOC_]]`.

Press `v` in the TUI to see any item exactly as it is written.

```xml tyr
<tyr-field name="key">MD-11</tyr-field>
<tyr-field name="ref">CommonMark: raw HTML <https://spec.commonmark.org/0.31.2/#raw-html></tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2d9e7699-f027-4842-aed8-d612e1cdaf80" type="md_req" status="approved">
```

### Tags in examples are not items

A tyr tag in a code span, such as `<tyr-item type="md_req">`, or in a code block that is
not marked `xml tyr`, is an example and shall not make an item:

```xml
<tyr-item id="00000000-0000-4000-8000-000000000000" type="md_req">
An example item, shown but not read.
</tyr-item>
```

```xml tyr
<tyr-field name="key">MD-12</tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="07f8ca71-ea43-40a7-a05d-1b4e6039d026" type="md_req" status="approved">
```

### References

A `<tyr-ref target="…"/>` tag shall show the item it names as a link: by key, as <tyr-ref target="6fe9a60e-077b-46be-8d55-9f412150b4b0">[MD-8](markdown.md#links)</tyr-ref> does for links, or by key and title, as in <tyr-ref target="2d9e7699-f027-4842-aed8-d612e1cdaf80" show="key-title">[MD-12: Tags in examples are not items](markdown.md#tags-in-examples-are-not-items)</tyr-ref>. A `<tyr-list>` shall show the items its references name as blocks:

<tyr-list>

- <tyr-ref target="f6ddef05-4947-4f84-a817-4c922c477d6c" show="key-title">[MD-1: Headings](markdown.md#headings)</tyr-ref>
- <tyr-ref target="ebcd7343-038f-4e58-ba56-2eb4d6c04a81" show="key-title">[MD-2: Emphasis](markdown.md#emphasis)</tyr-ref>

</tyr-list>

```xml tyr
<tyr-field name="key">MD-18</tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```

```xml tyr
<tyr-item id="299d1c23-970e-4ee1-a65c-bbd084c70cff" type="md_req" status="approved">
```

### Autolinks

A mention of a bug in the issue tracker, such as BUG-42, shall be shown as a link to it, as the model's `autolinks:` says; the file keeps the text as written. A mention in code, such as `BUG-42` here, shall stay text.

```xml tyr
<tyr-field name="key">MD-19</tyr-field>
<tyr-link type="refines" target="0fd83804-3dd4-490e-8ed1-b7bf01ecb808"/>
</tyr-item>
```
