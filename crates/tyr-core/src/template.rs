//! Item body templates (MiniJinja, Jinja2 syntax).

use std::collections::BTreeMap;

use crate::{Context, Result, err};
use serde::Serialize;

use crate::model::ItemType;

#[derive(Serialize)]
pub struct TemplateContext<'a> {
    pub id: &'a str,
    #[serde(rename = "type")]
    pub item_type: &'a str,
    pub title: &'a str,
    pub fields: &'a BTreeMap<String, String>,
    /// Project-relative path of the file the item goes into.
    pub file: &'a str,
    /// The item's text when given on creation (`tyr create --text`); templates can place it
    /// with `{{ text }}`.
    pub text: Option<&'a str>,
    /// The level (1 to 6) of the heading that started the text given, when the title came
    /// from it (`--text "#### Title\n\n…"`), else undefined. A template that does not use
    /// it gets its title heading set to it; one that does places it, as with
    /// `{{ "#" * (level or 3) }}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
}

/// The title `create` writes when none is given; `check` warns while it is left in.
pub const TITLE_PLACEHOLDER: &str = "TODO: title";

/// Whether `text` holds the built-in template's placeholder line `TODO: describe the …`.
pub fn has_text_placeholder(text: &str) -> bool {
    text.lines()
        .any(|l| l.trim_start().starts_with("TODO: describe the ") && l.trim_end().ends_with('.'))
}

/// What a type's template writes below the title when no text is given, with these
/// `fields`, compared as [`body_without_title`] gives an item's: `tyr shall ...`, say. None
/// when it writes nothing there, or cannot be rendered.
pub fn placeholder_body(
    def: &ItemType,
    markdown: bool,
    fields: &BTreeMap<String, String>,
) -> Option<String> {
    const TITLE: &str = "\u{1}title\u{1}";
    let out = render(
        def,
        markdown,
        &TemplateContext {
            id: "",
            item_type: &def.name,
            title: TITLE,
            fields,
            file: "",
            text: None,
            level: None,
        },
    )
    .ok()?;
    let body = body_without_title(&out, TITLE);
    (!body.is_empty()).then_some(body)
}

/// Whether `body`, an item as `create` writes it with this `title` and these `fields`, still has
/// the template's title or text, which `check` calls a `placeholder`.
pub fn is_placeholder(
    def: &ItemType,
    markdown: bool,
    title: &str,
    fields: &BTreeMap<String, String>,
    body: &str,
) -> bool {
    title.trim() == TITLE_PLACEHOLDER
        || has_text_placeholder(body)
        || def.template.is_some()
            && placeholder_body(def, markdown, fields)
                .is_some_and(|p| p == body_without_title(body, title))
}

/// Whether the type's own template reads the item's fields (`{{ fields.… }}`).
pub fn reads_fields(def: &ItemType) -> bool {
    def.template
        .as_ref()
        .and_then(|p| crate::store::read_string(p).ok())
        .is_some_and(|t| t.contains("fields"))
}

/// An item's text without its title line (the first line holding the title) and blank
/// lines around it, each line's trailing space and CR left out.
pub fn body_without_title(text: &str, title: &str) -> String {
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let title = title.trim();
    if !title.is_empty()
        && let Some(k) = lines.iter().position(|l| !l.trim().is_empty())
        && lines[k].contains(title)
    {
        lines.remove(k);
    }
    lines.join("\n").trim().to_string()
}

const DEFAULT_MARKDOWN: &str = "{{ \"#\" * (level or 3) }} {{ title }}\n\n{% if text %}{{ text }}{% else %}TODO: describe the {{ type }}.{% endif %}\n";
const DEFAULT_CODE: &str = "{{ title }}\n{% if text %}\n{{ text }}\n{% endif %}";

/// Render the body of a new item: the type's template, or a built-in one.
/// `markdown`: the file is Markdown (the built-in template then has a heading).
pub fn render(def: &ItemType, markdown: bool, ctx: &TemplateContext) -> Result<String> {
    let (source, name) = match &def.template {
        Some(path) => (
            crate::store::read_string(path)
                .with_context(|| format!("cannot read template {}", path.display()))?,
            path.display().to_string(),
        ),
        None => (
            if markdown {
                DEFAULT_MARKDOWN
            } else {
                DEFAULT_CODE
            }
            .to_string(),
            "built-in template".to_string(),
        ),
    };
    // The template's own tags; the text given (which may show a tag as `code`) is judged
    // by the read-back after the write.
    if source.contains("</tyr-item>") || source.contains("<tyr-item") {
        return Err(err!(
            Model,
            "{name} must not contain <tyr-item> tags; tyr adds them around the rendered body"
        ));
    }
    let mut env = minijinja::Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Lenient);
    let out = env
        .render_str(&source, minijinja::value::Serde(ctx))
        .map_err(|e| err!(Model, "cannot render {name}: {e}"))?;
    // A template that does not place the text: keep it up to the title, then the text.
    let out = match ctx.text {
        Some(text) if !source.contains("text") => with_text(&out, ctx.title, text),
        _ => out,
    };
    // A template that does not place the level: its title heading takes it.
    let out = match ctx.level {
        Some(level) if !source.contains("level") => with_level(&out, ctx.title, level),
        _ => out,
    };
    Ok(out)
}

/// `rendered` with its first heading line holding `title` (`### Title`) at `level`.
fn with_level(rendered: &str, title: &str, level: u8) -> String {
    let mut done = false;
    let mut out: Vec<String> = Vec::new();
    for line in rendered.split_inclusive('\n') {
        let hashes = line.len() - line.trim_start_matches('#').len();
        if !done
            && (1..=6).contains(&hashes)
            && line[hashes..].starts_with(' ')
            && !title.is_empty()
            && line.contains(title)
        {
            done = true;
            out.push(format!("{}{}", "#".repeat(level.into()), &line[hashes..]));
        } else {
            out.push(line.to_string());
        }
    }
    out.concat()
}

/// `rendered` up to and including its first line holding `title`, then `text`.
fn with_text(rendered: &str, title: &str, text: &str) -> String {
    let lines: Vec<&str> = rendered.lines().collect();
    match lines
        .iter()
        .position(|l| !title.is_empty() && l.contains(title))
    {
        Some(p) => format!("{}\n\n{}\n", lines[..=p].join("\n"), text.trim_end()),
        None => format!("{}\n", text.trim_end()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use std::path::Path;

    /// <tyr-item id="2f4080ed-753c-4583-a9d3-2d64aed158ba" type="unittest">
    /// Templates render with the item context; types without one get the default.
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn renders_template_and_default() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("t.j2"),
            "### {{ title }}\n\nASIL {{ fields.asil | default('?') }} ({{ type }}, {{ file }})\n{% if fields.missing %}no{% endif %}",
        )
        .unwrap();
        let m = Model::from_str(
            "items:\n  - name: a\n    template: t.j2\n  - name: b\n",
            d.path(),
            &d.path().join("tyr-model.yaml"),
        )
        .unwrap();
        let mut f = BTreeMap::new();
        f.insert("asil".to_string(), "B".to_string());
        let ctx = TemplateContext {
            text: None,
            level: None,
            id: "x",
            item_type: "a",
            title: "Brake",
            fields: &f,
            file: "r.md",
        };
        let out = render(m.item_type("a").unwrap(), true, &ctx).unwrap();
        assert_eq!(out.trim_end(), "### Brake\n\nASIL B (a, r.md)");
        let ctx = TemplateContext {
            text: None,
            item_type: "b",
            ..ctx
        };
        let out = render(m.item_type("b").unwrap(), false, &ctx).unwrap();
        assert_eq!(out.trim_end(), "Brake");
        let _ = Path::new("");
    }
}
