//! The links whose review stands, each with the day and the commit that recorded it, in the item
//! pane and in a Review with nothing to do: read when opened, since that reads the history.

use tyr_core::api::review::when;

use super::*;

/// A box to open, `label` on it, of the links of `item` and those to it, or of the project's.
pub fn reviewed_links(item: Option<String>, label: &'static str) -> AnyView {
    let s = store();
    let open = RwSignal::new(false);
    let answer = RwSignal::new(None::<Result<Value, String>>);
    let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    let of_item = item.is_some();
    let args = json!({"item": item});
    let asks = crate::latest::Latest::of_view();
    // Again with what it shows while it is open: a review, a commit.
    crate::effects::effect(move || {
        let _ = (project.get(), s.rev.get(), s.vcs_rev.get());
        let asked = open.get().then(|| args.clone());
        if asked.is_none() {
            answer.set(None);
        }
        asks.read(0, "reviewed", asked, move |r| {
            answer.set(Some(r.map_err(|e| e.message)));
        });
    });
    let list = move || {
        if !open.get() {
            return None;
        }
        Some(answer.with(|a| match a {
            None => crate::shell::loading_block(when::READING),
            Some(Err(e)) => view! { <p class="error-text">{crate::shell::said(e)}</p> }.into_any(),
            Some(Ok(v)) => drawn(of_item, v),
        }))
    };
    view! {
        <details class="reviewed-links" on:toggle=move |ev| {
            let d = ev.target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok());
            open.set(d.is_some_and(|d| d.has_attribute("open")));
        }>
            <summary>{label}</summary>
            {part(list)}
        </details>
    }
    .into_any()
}

/// The answer `v` of `ops/reviewed`, asked about an item or about the project.
fn drawn(of_item: bool, v: &Value) -> AnyView {
    let rows = (v["links"].as_array().into_iter().flatten())
        .map(|l| row(of_item, l))
        .collect_view();
    let any = !rows.is_empty();
    let more = v["more"].as_str().map(crate::shell::said);
    view! {
        <p class="muted">{format!("{}.", text(v, "heading"))}{any.then_some(" ")}{any.then_some(when::NOT_WHO)}</p>
        <ul class="links">{rows}</ul>
        <p class="muted">{more}</p>
    }
    .into_any()
}

/// A link: of an item's own its target, of one to it the item it is written in, else both.
fn row(of_item: bool, l: &Value) -> AnyView {
    let (from, to) = (&l["item"], &l["target"]);
    let chip = |i: &Value| groups::target_chip(i, full_name(i));
    let first = (!of_item).then(|| chip(from));
    let (arrow, other) = match l["to_it"] == true {
        true => ("←", from),
        false => ("→", to),
    };
    view! {
        <li class="link inert">
            {first}
            <span class="ltype">{format!("{} {arrow}", text(l, "type"))}</span>
            {chip(other)}
            <span class="ltitle">{text(other, "title")}</span>
            <span class="muted when">{text(l, "when")}</span>
        </li>
    }
    .into_any()
}

fn text(v: &Value, name: &str) -> String {
    v[name].as_str().unwrap_or_default().to_string()
}

/// An item's name, with its project for one of another.
fn full_name(i: &Value) -> String {
    match i["project"].as_str() {
        Some(p) => format!("{p}:{}", name_of(i)),
        None => name_of(i),
    }
}

#[cfg(test)]
mod tests {
    /// <tyr-item id="752d0aef-2726-445e-a5ca-ff4adac963a8" type="unittest">
    /// The reviewed links are asked for in one place, and only once their box is opened.
    /// <tyr-link type="verifies" target="f512d460-0fd0-446e-a338-31acd8d7ab81"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reviewed_links_wait_to_be_asked() {
        let code = include_str!("when.rs");
        let code = code.split("#[cfg(test)]").next().unwrap();
        let (asked, read) = (code.find("open.get().then("), code.find("asks.read("));
        assert!(asked.unwrap() < read.unwrap());
        assert_eq!(code.matches("\"reviewed\"").count(), 1);
    }
}
