//! The Summary's item type cards and what follows them (link types, events, external
//! projects, documents, autolinks, layouts) as HTML text, set with `inner_html`: static
//! once read, so no view per element (which would cost the wasm dearly). Every text taken
//! from the model is escaped; links are `href`s that the Summary's one delegated click
//! follows (`#type-…` anchors, `data-q` for Search).

use serde_json::Value;
use tyr_core::model::describe::events::{EventWords, OUT_OF_SCOPE, SourceWords};
use tyr_core::model::split_qualified;

use super::rows::{self, FieldRow, FieldValue, Reach, TypeCard};
use crate::md::escape;

/// Where the HTML gets a Search address for a query.
pub type SearchHref<'a> = &'a dyn Fn(&str) -> String;

fn pill(o: &mut String, word: &str, kind: &str, tip: &str) {
    o.push_str(&format!(
        "<span class=\"mt-pill {kind}\" title=\"{}\">{}</span>",
        escape(tip),
        escape(word)
    ));
}

fn need(o: &mut String, n: Option<&str>) {
    match n {
        Some("required") => pill(
            o,
            "required",
            "req",
            "tyr check reports a missing link as an error",
        ),
        Some(w) => pill(o, w, "warn", "tyr check warns about a missing link"),
        None => {}
    }
}

/// The way to an entry in the Source (address `href`), as `ops/model_lines` tells it apart:
/// its list, its name, and which of that name it is. `what` it is, for who hears the link
/// alone. Not for what is taken from another project, whose file it is in.
struct Entry<'a> {
    href: &'a str,
    section: &'a str,
    name: &'a str,
    nth: usize,
    what: &'a str,
}

fn to_source(o: &mut String, e: &Entry) {
    o.push_str(&format!(
        "<a class=\"mt-src\" href=\"{}\" data-view=\"source\" data-section=\"{}\" data-name=\"{}\" data-nth=\"{}\" title=\"Show it in the Source, at its line\">Source<span class=\"vh\"> of {} {}</span></a>",
        escape(e.href),
        e.section,
        escape(e.name),
        e.nth,
        e.what,
        escape(e.name)
    ));
}

/// A type's name: a link to its card, or another project's type with the project muted.
fn type_name(o: &mut String, t: &str) {
    match split_qualified(t) {
        Some((p, n)) => o.push_str(&format!(
            "<span class=\"mt-type ext\" title=\"{}\"><span class=\"mt-ext\">{}:</span>{}</span>",
            escape(&format!("{t}: an item type of the external project {p}")),
            escape(p),
            escape(n)
        )),
        None => o.push_str(&format!(
            "<a class=\"mt-type\" href=\"#type-{0}\">{0}</a>",
            escape(t)
        )),
    }
}

/// Type names: `a`, `a or b`, `a, b or c`; any type for none.
fn type_list(o: &mut String, ts: &[String]) {
    if ts.is_empty() {
        o.push_str("<span class=\"muted\">any type</span>");
    }
    for (i, t) in ts.iter().enumerate() {
        o.push_str(match i {
            0 => "",
            _ if i + 1 == ts.len() => " or ",
            _ => ", ",
        });
        type_name(o, t);
    }
}

fn code(o: &mut String, class: &str, t: &str) {
    if class.is_empty() {
        o.push_str(&format!("<code>{}</code>", escape(t)));
    } else {
        o.push_str(&format!("<code class=\"{class}\">{}</code>", escape(t)));
    }
}

fn reaches(o: &mut String, rs: &[Reach], to: bool) {
    for (i, r) in rs.iter().enumerate() {
        if i > 0 {
            o.push_str("; ");
        }
        if to {
            code(o, "", &r.link);
            o.push_str(" → ");
            type_list(o, &r.types);
        } else {
            type_list(o, &r.types);
            o.push(' ');
            code(o, "", &r.link);
            o.push_str(" it");
        }
        need(o, r.need);
    }
}

/// The fields of an item type or of the documents: name, values, marks.
fn fields(o: &mut String, fs: &[FieldRow]) {
    o.push_str("<table class=\"mt-fields\"><thead><tr><th scope=\"col\">Field</th><th scope=\"col\">Values</th><th scope=\"col\"><span class=\"vh\">Marks</span></th></tr></thead><tbody>");
    for f in fs {
        o.push_str("<tr><th scope=\"row\">");
        // The name as the model shows it, the written name beside it (ADR 0037).
        if let Some(shown) = &f.shown {
            o.push_str(&format!(
                "<span class=\"mt-shown\">{}</span> ",
                escape(shown)
            ));
        }
        code(o, "", &f.name);
        o.push_str("</th><td>");
        match &f.value {
            FieldValue::Values(v) => {
                o.push_str("<span class=\"mt-values\">");
                for v in v {
                    o.push_str(&format!("<span class=\"mt-val\">{}</span>", escape(v)));
                }
                o.push_str("</span>");
            }
            FieldValue::Pattern(p) => {
                o.push_str("<span class=\"muted\">pattern </span>");
                code(o, "mt-re", p);
            }
            FieldValue::Derived(d) => {
                o.push_str("<span class=\"mt-derive\">= ");
                code(o, "mt-re", d);
                o.push_str("</span>");
            }
            FieldValue::Kind(k) => {
                o.push_str(&format!("<span class=\"mt-ty\">{}</span>", escape(k)));
            }
        }
        o.push_str("</td><td class=\"mt-marks\">");
        for m in &f.marks {
            pill(o, &m.word, m.kind, m.tip);
        }
        o.push_str("</td></tr>");
    }
    o.push_str("</tbody></table>");
}

fn card(o: &mut String, t: &TypeCard, count: Option<u64>, search: SearchHref, source: &str) {
    let name = escape(&t.name);
    o.push_str(&format!(
        "<article class=\"mt-card\" id=\"type-{name}\"><header class=\"mt-card-head\"><h4><code>{name}</code></h4><span class=\"mt-count\">"
    ));
    match count {
        None => {}
        Some(0) => o.push_str("<span class=\"muted\">no items yet</span>"),
        Some(n) => {
            let q = rows::type_query(&t.name);
            o.push_str(&format!(
                "<a href=\"{}\" data-q=\"{}\" title=\"List them in Search\">{n} item{}</a>",
                escape(&search(&q)),
                escape(&q),
                if n == 1 { "" } else { "s" }
            ));
        }
    }
    o.push_str(&format!(
        "</span><span class=\"mt-where\" title=\"Where its items are written\">{}</span>",
        escape(&t.place)
    ));
    if t.taken.is_empty() {
        to_source(
            o,
            &Entry {
                href: source,
                section: "items",
                name: &t.name,
                nth: 0,
                what: "item type",
            },
        );
    }
    o.push_str("</header>");
    let mut facts = String::new();
    let mut fact = |k: &str, body: &dyn Fn(&mut String)| {
        facts.push_str(&format!("<dt>{k}</dt><dd>"));
        body(&mut facts);
        facts.push_str("</dd>");
    };
    if let Some(k) = &t.key {
        fact("Key", &|o| code(o, "mt-re", k));
    }
    if !t.links_to.is_empty() {
        fact("Links to", &|o| reaches(o, &t.links_to, true));
    }
    if !t.linked_from.is_empty() {
        fact("Linked from", &|o| reaches(o, &t.linked_from, false));
    }
    if let Some(p) = &t.template {
        fact("Template", &|o| code(o, "", p));
    }
    if let Some(w) = &t.wording {
        fact("Wording", &|o| {
            o.push_str(&escape(w));
            o.push_str("<span class=\"muted\"> (check --strict)</span>");
        });
    }
    if let Some(a) = &t.autolinks {
        fact("Text", &|o| o.push_str(&escape(a)));
    }
    if t.selection {
        fact("Selection", &|o| {
            o.push_str("the items its lists and tables name")
        });
    }
    if t.test_function {
        fact("Test function", &|o| {
            o.push_str("in source code each stands at one")
        });
    }
    if !t.taken.is_empty() {
        fact("Taken from", &|o| code(o, "", &t.taken));
    }
    if !facts.is_empty() {
        o.push_str(&format!("<dl class=\"mt-facts\">{facts}</dl>"));
    }
    if t.fields.is_empty() {
        o.push_str("<p class=\"muted mt-nofields\">No fields: an item of this type has its text, id and links.</p>");
    } else {
        fields(o, &t.fields);
    }
    o.push_str("</article>");
}

fn table_head(o: &mut String, id: &str, title: &str, cols: &[&str]) {
    o.push_str(&format!(
        "<section id=\"{id}\"><h3>{title}</h3><div class=\"mt-scroll\"><table class=\"grid\"><thead><tr>"
    ));
    for c in cols {
        match c.strip_prefix('#') {
            Some(c) => o.push_str(&format!("<th scope=\"col\" class=\"num\">{c}</th>")),
            None => o.push_str(&format!("<th scope=\"col\">{c}</th>")),
        }
    }
    o.push_str("</tr></thead><tbody>");
}

const TABLE_END: &str = "</tbody></table></div></section>";

fn link_types(o: &mut String, m: &Value, info: Option<&Value>, source: &str) {
    table_head(
        o,
        "links",
        "Link types",
        &["Link", "From", "To", "Coverage", "Review", "#Links"],
    );
    for l in rows::link_rows(m) {
        o.push_str("<tr><th scope=\"row\">");
        code(o, "", &l.name);
        let (dir, tip) = match (l.first, l.up) {
            (false, _) => ("″ same", "another rule of the same link type"),
            (true, true) => ("↑ up", "the target is upstream"),
            (true, false) => ("↓ down", "the target is downstream"),
        };
        o.push_str(&format!(
            " <span class=\"muted mt-dir\" title=\"{tip}\">{dir}</span>"
        ));
        if !l.taken.is_empty() {
            o.push(' ');
            pill(o, "taken", "dim", &format!("taken from {}", l.taken));
        } else {
            o.push(' ');
            to_source(
                o,
                &Entry {
                    href: source,
                    section: "links",
                    name: &l.name,
                    nth: l.nth,
                    what: "link type",
                },
            );
        }
        o.push_str("</th><td>");
        type_list(o, &l.from);
        o.push_str("</td><td>");
        type_list(o, &l.to);
        if l.outside {
            pill(
                o,
                "outside selection",
                "dim",
                "the target is left out of the selections on purpose",
            );
        }
        o.push_str("</td><td>");
        if l.coverage.is_empty() {
            o.push_str("<span class=\"muted\">—</span>");
        }
        for (w, k, tip) in &l.coverage {
            pill(o, w, k, tip);
        }
        o.push_str("</td><td>");
        if l.review {
            pill(
                o,
                "reviewed",
                "rev",
                "a change to the target makes the link suspect",
            );
        }
        o.push_str("</td><td class=\"num mt-num\">");
        if l.first
            && let Some(i) = info
        {
            o.push_str(
                &i["links_by_type"][l.name.as_str()]
                    .as_u64()
                    .unwrap_or(0)
                    .to_string(),
            );
        }
        o.push_str("</td></tr>");
    }
    o.push_str(TABLE_END);
}

/// Type names one after the other: `a, b`.
fn types_in_row(o: &mut String, ts: &[String]) {
    for (i, t) in ts.iter().enumerate() {
        if i > 0 {
            o.push_str(", ");
        }
        type_name(o, t);
    }
}

/// Event sources, each a link to its card.
fn sources_in_row(o: &mut String, names: &[String]) {
    if names.is_empty() {
        o.push_str("<span class=\"muted\">any source</span>");
    }
    for (i, n) in names.iter().enumerate() {
        o.push_str(&format!(
            "{}<a class=\"mt-type\" href=\"#event-source-{1}\">{1}</a>",
            if i > 0 { ", " } else { "" },
            escape(n)
        ));
    }
}

/// Where the results of an event type count: `sw-req, through verifies`.
fn counts_for(o: &mut String, e: &EventWords) {
    for (i, (link, types)) in e.counts_for.iter().enumerate() {
        if i > 0 {
            o.push_str("; ");
        }
        types_in_row(o, types);
        o.push_str(if types.is_empty() {
            "through "
        } else {
            ", through "
        });
        code(o, "", link);
    }
}

/// Under the Matrix, what the diagram's event types say: a row each. Empty without events.
pub fn judged(events: &[EventWords]) -> String {
    let mut o = String::new();
    if events.is_empty() {
        return o;
    }
    o.push_str("<p class=\"muted mt-note\">What each event type is about: the rules, not results.</p><div class=\"mt-scroll\"><table class=\"grid mt-judged\"><thead><tr><th scope=\"col\">Event type</th><th scope=\"col\">Judges</th><th scope=\"col\">Counts for</th><th scope=\"col\">From runs</th></tr></thead><tbody>");
    for e in events {
        o.push_str(&format!(
            "<tr><th scope=\"row\"><a href=\"#event-type-{}\">{}</a></th><td>",
            escape(&e.name),
            escape(&e.label)
        ));
        if e.outcome.is_none() {
            o.push_str("<span class=\"muted\">annotates </span>");
        }
        types_in_row(&mut o, &e.targets);
        o.push_str("</td><td>");
        if e.counts_for.is_empty() {
            o.push_str("<span class=\"muted\">—</span>");
        }
        counts_for(&mut o, e);
        o.push_str("</td><td>");
        sources_in_row(&mut o, &e.sources);
        o.push_str("</td></tr>");
    }
    o.push_str("</tbody></table></div>");
    o
}

/// A card of an event type or source: its head, its facts and its fields.
fn event_card(
    o: &mut String,
    id: &str,
    head: &str,
    entry: Option<Entry>,
    facts: &[(&str, String)],
    fs: &[FieldRow],
) {
    o.push_str(&format!(
        "<article class=\"mt-card\" id=\"{}\"><header class=\"mt-card-head\"><h4>{head}</h4>",
        escape(id)
    ));
    if let Some(e) = &entry {
        to_source(o, e);
    }
    o.push_str("</header>");
    let facts: String = (facts.iter())
        .map(|(k, v)| format!("<dt>{k}</dt><dd>{v}</dd>"))
        .collect();
    if !facts.is_empty() {
        o.push_str(&format!("<dl class=\"mt-facts\">{facts}</dl>"));
    }
    if !fs.is_empty() {
        fields(o, fs);
    }
    o.push_str("</article>");
}

/// The event types and the event sources, in the words of `tyr model`.
fn events(o: &mut String, m: &Value, source: &str) {
    let display = tyr_core::display::ModelDisplay::from_model_json(m).display;
    let html = |f: &dyn Fn(&mut String)| {
        let mut o = String::new();
        f(&mut o);
        o
    };
    let types = EventWords::from_model_json(m);
    if !types.is_empty() {
        o.push_str("<section id=\"events\"><h3>Event types</h3>");
    }
    for (k, e) in types.iter().enumerate() {
        let mut facts = vec![("Targets", html(&|o| types_in_row(o, &e.targets)))];
        facts.push(("From", html(&|o| sources_in_row(o, &e.sources))));
        if let Some(w) = e.outcome_words() {
            facts.push(("Outcome", escape(&w)));
        }
        if !e.counts_for.is_empty() {
            facts.push(("Counts for", html(&|o| counts_for(o, e))));
        }
        if !e.out_of_scope.is_empty() {
            let mut lines = format!("<div class=\"muted\">{}:</div>", escape(OUT_OF_SCOPE));
            for l in e.scope_lines() {
                lines.push_str(&format!("<div>{}</div>", crate::md::code_spans(&l)));
            }
            facts.push(("Out of scope", lines));
        }
        if let Some(t) = &e.taken {
            facts.push(("Taken", escape(t)));
        }
        let head = format!(
            "<code>{}</code> <span class=\"mt-label\">({})</span>",
            escape(&e.name),
            escape(&e.label)
        );
        let fs = rows::field_rows(&m["events"][k]["fields"], &display);
        let entry = e.taken.is_none().then_some(Entry {
            href: source,
            section: "events",
            name: &e.name,
            nth: 0,
            what: "event type",
        });
        let id = format!("event-type-{}", e.name);
        event_card(o, &id, &head, entry, &facts, &fs);
    }
    if !types.is_empty() {
        o.push_str("</section>");
    }
    let sources = SourceWords::from_model_json(m);
    if !sources.is_empty() {
        o.push_str("<section id=\"event-sources\"><h3>Event sources</h3>");
    }
    for (k, e) in sources.iter().enumerate() {
        let mut facts = Vec::new();
        if let Some(d) = &e.default_event {
            facts.push(("Default event", html(&|o| code(o, "", d))));
        }
        if let Some(c) = &e.commit {
            facts.push(("Commit in", html(&|o| code(o, "", c))));
        }
        if let Some(x) = e.expected() {
            facts.push(("Expected", escape(&x)));
        }
        if let Some(t) = &e.taken {
            facts.push(("Taken", escape(t)));
        }
        let fs = rows::field_rows(&m["event_sources"][k]["fields"], &display);
        let head = format!("<code>{}</code>", escape(&e.name));
        let entry = e.taken.is_none().then_some(Entry {
            href: source,
            section: "event_sources",
            name: &e.name,
            nth: 0,
            what: "event source",
        });
        let id = format!("event-source-{}", e.name);
        event_card(o, &id, &head, entry, &facts, &fs);
    }
    if !sources.is_empty() {
        o.push_str("</section>");
    }
}

fn externals(o: &mut String, m: &Value, info: Option<&Value>) {
    let rows = rows::external_rows(m, info);
    if rows.is_empty() {
        return;
    }
    table_head(
        o,
        "externals",
        "External projects",
        &[
            "Project",
            "Path",
            "#Items",
            "#Links from here",
            "<span class=\"vh\">State</span>",
        ],
    );
    let n = |v: Option<u64>| v.map_or("—".to_string(), |n| n.to_string());
    for e in rows {
        o.push_str("<tr><th scope=\"row\">");
        code(o, "", &e.id);
        o.push_str("</th><td>");
        code(o, "", &e.path);
        if !e.url.is_empty() {
            o.push_str(&format!(
                "<div class=\"mt-takes\">from {}</div>",
                escape(&e.url)
            ));
        }
        if !e.version.is_empty() {
            o.push_str(&format!(
                "<div class=\"mt-takes\">at version {}</div>",
                escape(&e.version)
            ));
        }
        if !e.takes.is_empty() {
            o.push_str(&format!(
                "<div class=\"mt-takes\">takes {}</div>",
                escape(&e.takes)
            ));
        }
        for l in &e.left_out {
            o.push_str(&format!("<div class=\"mt-takes\">{}</div>", escape(l)));
        }
        o.push_str(&format!(
            "</td><td class=\"num mt-num\">{}</td><td class=\"num mt-num\">{}</td><td>",
            n(e.items),
            n(e.links)
        ));
        if e.readonly {
            pill(
                o,
                "read-only",
                "dim",
                "readonly: true: not changed from here",
            );
        }
        if !e.available {
            pill(
                o,
                "unavailable",
                "warn",
                "not found or not readable: links into it are not checked",
            );
        }
        o.push_str("</td></tr>");
    }
    o.push_str(TABLE_END);
}

fn documents(o: &mut String, m: &Value) {
    let d = &m["documents"];
    let display = tyr_core::display::ModelDisplay::from_model_json(m).display;
    let fs = rows::field_rows(&d["fields"], &display);
    if fs.is_empty() {
        return;
    }
    o.push_str("<section id=\"documents\"><h3>Documents</h3><p class=\"muted mt-lead\">Fields of a document, written in its <code>&lt;tyr-doc&gt;</code>; built in: ");
    o.push_str(&escape(&super::list(&d["builtin"]).join(", ")));
    let paths = super::list(&d["paths"]);
    if !paths.is_empty() {
        o.push_str(&escape(&format!(
            "; required fields under {}",
            paths.join(", ")
        )));
    }
    o.push_str(".</p><div class=\"mt-card\">");
    fields(o, &fs);
    o.push_str("</div></section>");
}

fn autolinks(o: &mut String, m: &Value) {
    let rows = rows::autolink_rows(m);
    if rows.is_empty() {
        return;
    }
    table_head(
        o,
        "autolinks",
        "Autolinks",
        &["Autolink", "Matches", "Links to", "Shows"],
    );
    for [name, re, url, text] in rows {
        o.push_str("<tr><th scope=\"row\">");
        code(o, "", &name);
        o.push_str("</th><td>");
        code(o, "", &re);
        o.push_str("</td><td>");
        code(o, "", &url);
        o.push_str(&format!("</td><td>{}</td></tr>", escape(&text)));
    }
    o.push_str(TABLE_END);
}

fn layouts(o: &mut String, m: &Value) {
    let rows = rows::layout_rows(m);
    if rows.is_empty() {
        return;
    }
    table_head(
        o,
        "layouts",
        "Layouts <span class=\"muted mt-sub\">in Document</span>",
        &["Layout", "Default under", "Item types"],
    );
    for (name, paths, items) in rows {
        o.push_str("<tr><th scope=\"row\">");
        code(o, "", &name);
        o.push_str("</th><td>");
        code(o, "", &paths);
        o.push_str("</td><td>");
        for i in items {
            o.push_str(&format!("<div class=\"mono\">{}</div>", escape(&i)));
        }
        o.push_str("</td></tr>");
    }
    o.push_str(TABLE_END);
}

/// The item types as cards, then the link types, events, external projects, documents, autolinks
/// and layouts, of model `m` with `info`'s counts (none while it is read); `source` is the
/// Source's address.
pub fn html(m: &Value, info: Option<&Value>, search: SearchHref, source: &str) -> String {
    let mut o = String::with_capacity(8192);
    o.push_str("<section id=\"types\"><h3>Item types</h3>");
    for t in rows::type_cards(m) {
        let count = info.map(|i| i["items_by_type"][t.name.as_str()].as_u64().unwrap_or(0));
        card(&mut o, &t, count, search, source);
    }
    o.push_str("</section>");
    link_types(&mut o, m, info, source);
    events(&mut o, m, source);
    externals(&mut o, m, info);
    documents(&mut o, m);
    autolinks(&mut o, m);
    layouts(&mut o, m);
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// <tyr-item id="6c68118c-883a-4991-90e6-2974988f8531" type="unittest">
    /// The cards' labels for screen readers only (`.vh`, placed absolutely) are placed in
    /// the Model view, which wraps the cards and is positioned, so that they scroll with
    /// its pane and never make the page itself scroll.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hidden_labels_stay_in_the_pane() {
        let m = json!({"items": [{"name": "req", "fields": [{"name": "state"}]}]});
        let h = html(&m, None, &|q: &str| format!("/p/x/search?q={q}"), "/s");
        assert!(h.contains("<span class=\"vh\">"), "{h}");
        let css = include_str!("../../static/tyr.css");
        let rule = (css.lines())
            .find(|l| l.starts_with(".model-view {"))
            .unwrap_or_default();
        assert!(rule.contains("position: relative"), "{rule}");
        assert!(include_str!("../model.rs").contains("<div class=\"pad model-view\">"));
    }

    /// <tyr-item id="6e2f4b9a-3c71-4d08-8a5e-0b9d1c7f2e64" type="unittest">
    /// The item type cards and the tables after them escape every name the model gives,
    /// link each type to its card and its items to Search with their query (with "no
    /// items yet" for none), and show an external project's counts, state and version named, and say once
    /// for a type with `test_function` that its items stand at a test function.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cards_as_html() {
        let m = json!({
            "items": [{"name": "req", "files": ["markdown"], "fields": [
                {"name": "state", "type": "enum", "values": ["<b>", "ok"]}]},
                {"name": "test", "test_function": true}],
            "links": [{"name": "verifies", "from": ["test"], "to": ["req", "tyr/x:cus"], "require_incoming": true, "review": true}],
            "externals": [{"id": "tyr/x", "path": "../x", "readonly": true, "version": "v<2>"}],
            "autolinks": [{"name": "bug", "match": "B-(\\d+)", "url": "https://b.example.com/\"$1"}]
        });
        let info = json!({"items_by_type": {"req": 2}, "links_by_type": {"verifies": 5},
            "externals": [{"id": "tyr/x", "available": true, "items": 4, "links": 1}]});
        let search = |q: &str| format!("/p/x/search?q={q}");
        let h = html(&m, Some(&info), &search, "/s");
        assert!(h.contains("<span class=\"mt-val\">&lt;b&gt;</span>"), "{h}");
        assert!(!h.contains("<b>") && !h.contains("style="));
        assert!(h.contains("https://b.example.com/&quot;$1"));
        assert!(h.contains("<article class=\"mt-card\" id=\"type-req\">"));
        assert!(
            h.contains(
                "data-q=\"type == &quot;req&quot;\" title=\"List them in Search\">2 items</a>"
            ),
            "{h}"
        );
        assert!(h.contains("<span class=\"muted\">no items yet</span>"));
        assert!(
            h.contains(
                "<a class=\"mt-type\" href=\"#type-test\">test</a> <code>verifies</code> it"
            ),
            "{h}"
        );
        assert!(h.contains("<span class=\"mt-ext\">tyr/x:</span>cus"));
        assert_eq!(h.matches("in source code each stands at one").count(), 1);
        assert!(h.contains("<td class=\"num mt-num\">5</td>"));
        assert!(h.contains("<td class=\"num mt-num\">4</td><td class=\"num mt-num\">1</td>"));
        assert!(h.contains(">read-only</span>"));
        assert!(h.contains(">at version v&lt;2&gt;</div>"), "{h}");
        // Before `info` is read: no counts yet.
        let h = html(&m, None, &search, "/s");
        assert!(!h.contains("no items yet") && !h.contains("items</a>"));
    }

    /// <tyr-item id="ab10e51f-4573-47f7-803b-5d13730853c9" type="unittest">
    /// The link table marks the rule whose links leave the selection on purpose, and no other.
    /// <tyr-link type="verifies" target="3add3c17-a60a-458a-97cf-1b7c86f2fbef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_outside_the_selection() {
        let m = json!({"items": [{"name": "order"}], "links": [
            {"name": "needs", "from": ["order"], "to": ["p/x:req"], "outside_selection": false},
            {"name": "replaces", "from": ["order"], "to": ["p/x:req"], "outside_selection": true}]});
        let h = html(&m, None, &|q: &str| q.to_string(), "/s");
        let (first, second) = h.split_once("replaces").unwrap();
        assert!(!first.contains("outside selection"), "{h}");
        assert_eq!(
            second.matches(">outside selection</span>").count(),
            1,
            "{h}"
        );
        // At the target, not among the marks of reviews.
        assert!(second.contains("mt-pill dim"), "{h}");
    }

    /// <tyr-item id="ac1e865f-4621-4614-a996-f0173017d4d4" type="unittest">
    /// The model's event types and sources have a section each, in the contents row too, in
    /// `tyr model`'s words: targets, sources, outcome, where a result counts, what is out of
    /// scope with its reason, the runs a result is expected in, and the fields, marked where
    /// they stand beside the results; the table under the matrix says the same of each event
    /// type, one without an outcome that it annotates.
    /// Every text of the model is escaped, and a model without events has none of it.
    /// <tyr-link type="verifies" target="357ce465-e96d-44fd-a180-384d08801101"></tyr-link>
    /// <tyr-link type="verifies" target="7c851fbb-b225-46c8-8b36-788000df25c9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn events_in_cards_and_table() {
        let m = json!({
            "items": [{"name": "req"}, {"name": "test"}],
            "links": [{"name": "verifies", "from": ["test"], "to": ["req"]}],
            "event_sources": [{"name": "run", "default_event": "result", "commit": "sha",
                "expect_each": ["rig"], "taken_from": ["a/b"],
                "fields": [{"name": "rig", "type": "enum", "values": ["x", "y", "z"]},
                    {"name": "day", "type": "string", "with_results": true}]}],
            "events": [
                {"name": "result", "label": "Test <i>results</i>", "sources": ["run"],
                 "targets": ["test", "a/b:case"], "fields": [{"name": "status", "type": "string"},
                    {"name": "sheet", "type": "string", "with_results": true}],
                 "outcome": {"field": "status", "pass": ["ok"], "fail": ["<bad>"], "through": ["verifies"]},
                 "out_of_scope": [{"items": "type == \"req\"", "sources": null, "reason": "Not <here>."}]},
                {"name": "size", "label": "Sizes", "targets": ["req"]}]
        });
        let h = html(&m, None, &|q: &str| q.to_string(), "/s");
        for want in [
            "<section id=\"events\"><h3>Event types</h3>",
            "id=\"event-type-result\"",
            "<code>result</code> <span class=\"mt-label\">(Test &lt;i&gt;results&lt;/i&gt;)</span>",
            "href=\"#event-source-run\">run</a>",
            "<dt>Outcome</dt><dd>by status: pass ok; fail &lt;bad&gt;; through verifies</dd>",
            "<dt>Counts for</dt><dd><a class=\"mt-type\" href=\"#type-req\">req</a>, through <code>verifies</code></dd>",
            "(a) items <code>type == &quot;req&quot;</code> in every run: Not &lt;here&gt;.",
            "<code>status</code>",
            "<section id=\"event-sources\"><h3>Event sources</h3>",
            "id=\"event-source-run\"",
            "<dt>Commit in</dt><dd><code>sha</code></dd>",
            "a result is expected in each rig (3 runs)",
            "<dt>Taken</dt><dd>taken from a/b</dd>",
        ] {
            assert!(h.contains(want), "{want}\n{h}");
        }
        assert!(!h.contains("<i>") && !h.contains("<bad>") && !h.contains("<here>"));
        // `sheet` of the event type and `day` of the source, and no other field.
        assert_eq!(h.matches("beside results").count(), 2, "{h}");
        let toc: Vec<String> = rows::contents(&m).into_iter().map(|c| c.0).collect();
        let at = |x: &str| toc.iter().position(|t| t == x).unwrap();
        assert!(at("links") < at("events") && at("events") < at("event-sources"));
        let t = judged(&EventWords::from_model_json(&m));
        for want in [
            "<th scope=\"row\"><a href=\"#event-type-result\">Test &lt;i&gt;results&lt;/i&gt;</a></th>",
            "<span class=\"mt-ext\">a/b:</span>case",
            ", through <code>verifies</code></td><td><a class=\"mt-type\" href=\"#event-source-run\">run</a></td>",
            "<td><span class=\"muted\">annotates </span><a class=\"mt-type\" href=\"#type-req\">req</a></td><td><span class=\"muted\">—</span></td><td><span class=\"muted\">any source</span></td>",
            "the rules, not results",
        ] {
            assert!(t.contains(want), "{want}\n{t}");
        }
        assert!(!t.contains("<i>"));
        let mut m = m;
        m.as_object_mut()
            .unwrap()
            .retain(|k, _| !k.starts_with("event"));
        let h = html(&m, None, &|q: &str| q.to_string(), "/s");
        assert!(!h.to_lowercase().contains("event"), "{h}");
        assert!(judged(&EventWords::from_model_json(&m)).is_empty());
        assert!(rows::contents(&m).iter().all(|c| !c.0.starts_with("event")));
    }

    /// <tyr-item id="50968b85-3430-4f60-9c3e-1010469f4037" type="unittest">
    /// Each item type, link rule, event type and event source leads to its own entry in the
    /// Source, also where a link type or an event type has the name of an item type and a link
    /// type has several rules, whose lines are found in the file; what is taken from another
    /// project leads nowhere and is not counted.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cards_lead_to_their_entries() {
        let file = "items:\n  - name: a\n  - {name: base, from: x/y}\nlinks:\n  - {name: a, from: a, to: base}\n  - {name: a, from: a, to: a}\nevents:\n  - name: a\nevent_sources:\n  - name: a\n";
        let m = json!({
            "items": [{"name": "a"}, {"name": "base", "taken_from": ["x/y"]}],
            "links": [
                {"name": "a", "from": ["base"], "to": ["base"], "taken_from": ["x/y"]},
                {"name": "a", "from": ["a"], "to": ["base"]},
                {"name": "a", "from": ["a"], "to": ["a"]}],
            "events": [{"name": "a", "label": "A", "targets": ["a"]},
                {"name": "b", "label": "B", "targets": ["a"], "taken_from": ["x/y"]}],
            "event_sources": [{"name": "a"}]
        });
        let h = html(&m, None, &|q: &str| q.to_string(), "/p/x/model?view=source");
        let entries = tyr_core::model::lines::entries(file);
        let attr = |a: &str, name: &str| {
            let at = a.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
            a[at..at + a[at..].find('"').unwrap()].to_string()
        };
        let lines: Vec<usize> = (h.split("<a class=\"mt-src\" ").skip(1))
            .map(|a| {
                assert_eq!(attr(a, "href"), "/p/x/model?view=source");
                let nth = attr(a, "data-nth").parse().unwrap();
                let (section, name) = (attr(a, "data-section"), attr(a, "data-name"));
                tyr_core::model::lines::of_entry(&entries, &section, &name, nth).unwrap()
            })
            .collect();
        assert_eq!(lines, [2, 5, 6, 8, 10], "{h}");
        assert!(h.contains(">Source<span class=\"vh\"> of link type a</span></a>"));
    }

    /// <tyr-item id="d7b3f9e2-6a4c-4b1d-8e5f-2c9a7d3b6e41" type="unittest">
    /// The web UI's reading views show names and fixed values as the model's `display:`
    /// gives them: a type card names a field as shown with the written name beside it
    /// where they read apart, and a value's label after it.
    /// <tyr-link type="verifies" target="54bc24c9-040d-4004-b714-ebfa9a32a705"></tyr-link>
    /// </tyr-item>
    #[test]
    fn names_shown_in_cards_and_tables() {
        let m = json!({
            "display": {"names": "sentence", "values": "sentence", "words": ["ASIL"]},
            "items": [{"name": "req", "fields": [
                {"name": "status", "type": "enum", "values": ["draft", "in_review"],
                 "labels": {"in_review": "Under <review>"}, "display": "title"},
                {"name": "latencyMs", "type": "float", "label": "Latency (ms)"},
                {"name": "asil", "type": "string"}]}]
        });
        let h = html(&m, None, &|q: &str| q.to_string(), "/s");
        assert!(
            h.contains("<span class=\"mt-shown\">Latency (ms)</span> <code>latencyMs</code>"),
            "{h}"
        );
        assert!(h.contains("<th scope=\"row\"><code>status</code>"), "{h}");
        assert!(h.contains("<th scope=\"row\"><code>asil</code>"), "{h}");
        assert!(
            h.contains("<span class=\"mt-val\">in_review (Under &lt;review&gt;)</span>"),
            "{h}"
        );
        assert!(h.contains(">values title</span>"), "{h}");
        let d = tyr_core::display::ModelDisplay::from_model_json(&m);
        assert_eq!(
            d.value("req", "status", &json!("in_review")).as_deref(),
            Some("Under <review>")
        );
        assert_eq!(
            d.value("req", "status", &json!("draft")).as_deref(),
            Some("Draft")
        );
    }

    /// <tyr-item id="e51147a4-3420-4143-974b-b581bfeeef66" type="unittest">
    /// A card says which project its item type is taken from, marks the field added here
    /// and the key whose type is given here, and a taken link rule and what was left out of
    /// its link type say so in their tables; nothing of it for a model that takes none.
    /// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn taken_types_in_cards() {
        let mut m = json!({
            "items": [{"name": "req", "fields": [{"name": "key", "type": "string"},
                {"name": "bus", "type": "string"}]}],
            "links": [{"name": "verifies", "from": ["req"], "to": ["req"]}],
            "externals": [{"id": "t/p", "path": "../p"}]
        });
        let page = |m: &Value| html(m, None, &|q: &str| q.to_string(), "/s");
        let h = page(&m);
        assert!(
            !h.contains("aken from") && !h.contains("here</span>"),
            "{h}"
        );
        m["items"][0]["taken_from"] = json!(["t/<p>"]);
        m["items"][0]["fields"][0]["type_here"] = json!(true);
        m["items"][0]["fields"][1]["added_here"] = json!(true);
        m["links"][0]["taken_from"] = json!(["t/p"]);
        m["externals"][0]["left_out"] = json!(["left out of verifies: <a>"]);
        let h = page(&m);
        for want in [
            "Taken from",
            "t/&lt;p&gt;",
            ">type set here</span>",
            ">added here</span>",
            "title=\"taken from t/p\"",
            "left out of verifies: &lt;a&gt;",
        ] {
            assert!(h.contains(want), "{want}\n{h}");
        }
    }
}
