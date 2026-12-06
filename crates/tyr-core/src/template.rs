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
}

/// The title `create` writes when none is given; `check` warns while it is left in.
pub const TITLE_PLACEHOLDER: &str = "TODO: title";

/// Whether `text` holds the built-in template's placeholder line `TODO: describe the …`.
pub fn has_text_placeholder(text: &str) -> bool {
    text.lines()
        .any(|l| l.trim_start().starts_with("TODO: describe the ") && l.trim_end().ends_with('.'))
}

const DEFAULT_MARKDOWN: &str = "### {{ title }}\n\n{% if text %}{{ text }}{% else %}TODO: describe the {{ type }}.{% endif %}\n";
const DEFAULT_CODE: &str = "{{ title }}\n{% if text %}\n{{ text }}\n{% endif %}";

/// Render the body of a new item: the type's template, or a built-in one.
/// `markdown`: the file is Markdown (the built-in template then has a heading).
pub fn render(def: &ItemType, markdown: bool, ctx: &TemplateContext) -> Result<String> {
    let (source, name) = match &def.template {
        Some(path) => (
            std::fs::read_to_string(path)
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
    Ok(out)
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
