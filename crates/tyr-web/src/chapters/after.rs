//! After the move: the chapter shown where it is now, and the bar that says what was done.

use super::*;

/// What `edit_doc`'s answer `v` says of the move made.
pub(super) fn moved_of(project: &str, v: &Value) -> Option<Moved> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let m = &v["moved"];
    let file = s(v["files"].as_array()?.last()?);
    let place = s(&v["place"]["text"]);
    let mut words = format!("Moved {} {place}, {file}:{}", s(&m["heading"]), v["line"]);
    words.push_str(&format!(
        ". It was {}, {}:{}",
        s(&m["was"]["text"]),
        s(&v["file"]),
        m["was_line"]
    ));
    if let Some(f) = v["files_removed"][0].as_str() {
        words.push_str(&format!(". {f} held nothing else and is removed"));
    }
    Some(Moved {
        project: project.to_string(),
        file,
        words: words + ".",
        links: (v["links"].as_array().into_iter().flatten())
            .map(|l| LostLink {
                file: s(&l["file"]),
                line: l["line"].as_u64().unwrap_or(1) as usize,
                link: s(&l["link"]),
                now: l["now"].as_str().map(str::to_string),
                now_line: l["now_line"].as_u64().map(|n| n as usize),
            })
            .collect(),
    })
}

/// The chapter moved is shown where it is now, with the keyboard on its ⋯.
pub(super) fn land(project: &str, v: &Value) {
    let file = (v["files"].as_array().and_then(|f| f.last())).and_then(Value::as_str);
    let (Some(file), Some(line)) = (file, v["line"].as_u64()) else {
        return;
    };
    let text = v["moved"]["heading"].as_str().unwrap_or_default();
    let land = Some((file.to_string(), line as usize, text.to_string()));
    LAND.set(land.clone());
    to_document(project, file);
    request_animation_frame(settle);
    // Never drawn there (changed again meanwhile): the keyboard is left alone.
    let over = move || {
        if LAND.with(|l| *l.borrow() == land) {
            LAND.set(None);
        }
    };
    set_timeout(over, std::time::Duration::from_secs(5));
}

/// The chapter just moved takes the keyboard once the document is drawn with it there.
pub fn settle() {
    let Some((file, line, text)) = LAND.with(|l| l.borrow().clone()) else {
        return;
    };
    let there = |h: &new_item::DrawnHead| h.line == line && h.text == text;
    if crate::itemize::document_drawn().1 != file
        || !crate::itemize::heads_drawn().iter().any(there)
    {
        return;
    }
    let Some(head) = crate::itemize::heading_drawn(line) else {
        return;
    };
    // The document is drawn once more when the project's new state comes, which takes the
    // keyboard from it: kept for that, unless the user went on.
    let has = web_sys::window().and_then(|w| w.document()?.active_element());
    let has = has.filter(|e| e.tag_name() != "BODY");
    // The title of a new document has no menu.
    let e = find(&more(line)).or_else(|| {
        let _ = head.set_attribute("tabindex", "-1");
        head.clone().dyn_into().ok()
    });
    match (has, e) {
        (Some(has), Some(e)) if e.is_same_node(Some(&has)) => return,
        (Some(_), _) => return LAND.set(None),
        (None, Some(e)) => {
            let _ = e.focus();
        }
        (None, None) => {}
    }
    // After the focus, which scrolls too, and the document's own scroll to its item.
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    request_animation_frame(move || head.scroll_into_view_with_scroll_into_view_options(&o));
}

/// The bar under Document's bar after a move: what moved, where it was, and the links it
/// broke.
pub fn bar() -> AnyView {
    let moved = RwSignal::from(st().moved);
    let words = move || {
        let project = store().route.with(|r| r.project.clone());
        moved.with(|m| match m {
            Some(m) if m.project == project => {
                let links: Vec<String> = m.links.iter().map(|l| l.line(true)).collect();
                format!(
                    "<span>{}</span><button type=\"button\" class=\"sm ghost\" data-close>Close</button>{}",
                    escape(&m.words),
                    link_list(&links, true)
                )
            }
            _ => String::new(),
        })
    };
    view! {
        <div class="choose-bar moved-bar" role="status" inner_html=words
            on:click=move |ev| {
                if crate::itemize::target_with(&ev, "data-close").is_some() {
                    return moved.set(None);
                }
                let k = crate::itemize::target_with(&ev, "data-link").and_then(|k| k.parse().ok());
                let at = |k: usize| moved.with_untracked(|m| m.as_ref()?.links.get(k).cloned());
                if let Some(l) = k.and_then(at) {
                    crate::views::open_at(l.file, l.line);
                }
            }></div>
    }
    .into_any()
}
