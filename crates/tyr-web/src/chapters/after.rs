//! After the write: the chapter shown where it is now, and the bar that says what was done.

use super::*;

/// What `edit_doc`'s answer `v` says of what `asked` for was made.
pub(super) fn moved_of(project: &str, v: &Value, asked: &Asking) -> Option<Moved> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let m = &v["moved"];
    let file = file_of(v)?.to_string();
    let place = format!("{}, {file}:{}", s(&v["place"]["text"]), v["line"]);
    let mut words = match asked.kind {
        Kind::New => format!("New chapter {} {place}", asked.text.trim()),
        Kind::Text => format!("Wrote the text {place}"),
        Kind::Rename => {
            let was = asked.chapter()?.heading.text;
            let new = asked.text.trim();
            format!("Renamed the heading {was} to {new}, {file}:{}", asked.line)
        }
        Kind::Move => format!(
            "Moved {} {place}. It was {}, {}:{}",
            s(&m["heading"]),
            s(&m["was"]["text"]),
            s(&v["file"]),
            m["was_line"]
        ),
    };
    if let Some(f) = v["files_removed"][0].as_str() {
        words.push_str(&format!(". {f} held nothing else and is removed"));
    }
    Some(Moved {
        project: project.to_string(),
        file,
        line: v["line"].as_u64().unwrap_or(asked.line as u64) as usize,
        new: (asked.kind == Kind::New).then(|| {
            let line = v["line"].as_u64().unwrap_or(1) as usize;
            (line, asked.text.trim().to_string())
        }),
        words: words + ".",
        links: links_of(v),
    })
}

/// The links an answer lists.
fn links_of(v: &Value) -> Vec<LostLink> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    (v["links"].as_array().into_iter().flatten())
        .map(|l| LostLink {
            file: s(&l["file"]),
            line: l["line"].as_u64().unwrap_or(1) as usize,
            link: s(&l["link"]),
            now: l["now"].as_str().map(str::to_string),
            now_line: l["now_line"].as_u64().map(|n| n as usize),
        })
        .collect()
}

/// This window wrote something else: what was said of the chapter is over, but not the links it
/// broke.
pub fn written() {
    say(another_write);
}

pub(super) fn another_write(m: &mut Moved) {
    m.words.clear();
}

/// `was` as `change` makes it, gone without words and links; `None`: it stays as it is.
pub(super) fn changed(was: &Moved, change: impl FnOnce(&mut Moved)) -> Option<Option<Moved>> {
    let mut now = was.clone();
    change(&mut now);
    let left = !now.words.is_empty() || !now.links.is_empty();
    (now != *was).then(|| left.then_some(now))
}

/// The bar after `next`, another chapter's change: the links before it are still to change.
pub(super) fn with_links(mut next: Moved, before: Option<Moved>) -> Moved {
    let same = |m: &Moved| m.project == next.project;
    for l in before.filter(same).map_or_else(Vec::new, |m| m.links) {
        let known = |n: &LostLink| (&n.file, &n.link) == (&l.file, &l.link);
        if !next.links.iter().any(known) {
            next.links.push(l);
        }
    }
    next
}

/// A chapter's change was written: the bar says it.
pub(super) fn tell(next: Option<Moved>) {
    let Some(next) = next else { return };
    let moved = st().moved;
    moved.set(Some(with_links(next, moved.get_untracked())));
    ask_links();
}

/// A form opens: the words go. It takes the keyboard itself.
pub(super) fn form_opens() {
    let moved = st().moved;
    let now = moved.get_untracked();
    if let Some(now) = now.and_then(|m| changed(&m, another_write)) {
        moved.set(now);
    }
}

/// What the bar says is [`changed`].
fn say(change: impl FnOnce(&mut Moved)) {
    let s = st();
    let was = s.moved.get_untracked();
    let Some(now) = was.and_then(|was| changed(&was, change)) else {
        return;
    };
    // Drawn again, it would let the keyboard go.
    let had = crate::keyboard::is_in(".moved-bar");
    s.moved.set(now);
    if had {
        crate::keyboard::after(&[".moved-bar button"]);
    }
}

/// The links the bar lists, after each change of the project: those mended go.
fn ask_links() {
    thread_local! {
        static LINKS: Latest = Latest::default();
    }
    let ours = |m: &Moved| !m.links.is_empty() && m.project == store().project();
    let args = (st().moved.get_untracked().filter(ours)).map(|m| json!({"links": m.links}));
    LINKS
        .with(Clone::clone)
        .read(0, "still_lost", args.clone(), move |r| {
            // Not known: they stay, and are asked for at the next change.
            let Ok(v) = r else { return };
            say(|m| {
                if args.is_some_and(|a| a["links"] == json!(m.links)) {
                    m.links = links_of(&v);
                }
            });
        });
}

/// The file the chapter is in now: the last of those written, or the one.
fn file_of(v: &Value) -> Option<&str> {
    let files = v["files"].as_array().and_then(|f| f.last());
    files.unwrap_or(&v["file"]).as_str()
}

/// The chapter is shown where it is now, with the keyboard on its ⋯.
pub(super) fn land(project: &str, v: &Value, asked: &Asking) {
    let line = v["line"].as_u64().unwrap_or(asked.line as u64);
    let Some(file) = file_of(v) else { return };
    let text = v["moved"]["heading"].as_str();
    let text = text.unwrap_or(asked.text.trim());
    let land = Some((
        file.to_string(),
        line as usize,
        text.to_string(),
        asked.kind,
    ));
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

/// The chapter just moved or made takes the keyboard once the document is drawn with it there.
pub fn settle() {
    let Some((file, mut line, text, kind)) = LAND.with(|l| l.borrow().clone()) else {
        return;
    };
    if crate::itemize::document_drawn().1 != file {
        return;
    }
    let heads = crate::itemize::heads_drawn();
    let there = |h: &new_item::DrawnHead| h.line == line && h.text == text;
    // The heading a text is under; above the first one, the document's own ⋯.
    let mut put = None;
    if kind == Kind::Text {
        put = Some(line);
        line = (heads.iter().rev().find(|h| h.line <= line)).map_or(0, |h| h.line);
    } else if !heads.iter().any(there) {
        return;
    }
    let head = crate::itemize::heading_drawn(line);
    if head.is_none() && line > 0 {
        return;
    }
    // The document is drawn once more when the project's new state comes, which takes the
    // keyboard from it: kept for that, unless the user went on.
    let has = web_sys::window().and_then(|w| w.document()?.active_element());
    let has = has.filter(|e| e.tag_name() != "BODY");
    let e = find(&more(line));
    match (has, e) {
        (Some(has), Some(e)) if e.is_same_node(Some(&has)) => return,
        (Some(_), _) => return LAND.set(None),
        (None, Some(e)) => {
            crate::keyboard::give(&e);
        }
        (None, None) => {}
    }
    if let Some(at) = put {
        request_animation_frame(move || crate::views::open_at(file, at));
        return;
    }
    let Some(head) = head else { return };
    // After the focus, which scrolls too, and the document's own scroll to its item. In the
    // middle: the bar above, with the links it lists, may cover more than a heading's margin.
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Center);
    request_animation_frame(move || head.scroll_into_view_with_scroll_into_view_options(&o));
}

const WRITE: &str = "<button type=\"button\" class=\"sm\" data-write title=\"Text under the new heading (tyr doc FILE --add)\">Write text…</button>";

/// The bar under Document's bar after a write: what moved and where it was, or is new, and
/// the links it broke.
pub fn bar() -> AnyView {
    let moved = RwSignal::from(st().moved);
    let words = move || {
        let project = store().route.with(|r| r.project.clone());
        moved.with(|m| match m {
            Some(m) if m.project == project => {
                let links: Vec<String> = m.links.iter().map(|l| l.line(true)).collect();
                format!(
                    "<span>{}</span>{}<button type=\"button\" class=\"sm ghost\" data-close>Close</button>{}",
                    escape(&m.words),
                    m.new.as_ref().filter(|_| !m.words.is_empty()).map_or("", |_| WRITE),
                    link_list(&links, true)
                )
            }
            _ => String::new(),
        })
    };
    crate::effects::effect(move || {
        store().rev.track();
        ask_links();
    });
    view! {
        <div class="choose-bar moved-bar" role="status" inner_html=words
            on:click=move |ev| {
                if crate::itemize::target_with(&ev, "data-close").is_some() {
                    let line = moved.with_untracked(|m| m.as_ref().map_or(0, |m| m.line));
                    moved.set(None);
                    // The heading it is, or the one the text is under; else the document's.
                    let heads = crate::itemize::heads_drawn();
                    let head = heads.iter().rev().find(|h| h.line <= line);
                    return crate::keyboard::after(&[&more(head.map_or(0, |h| h.line))]);
                }
                if crate::itemize::target_with(&ev, "data-write").is_some() {
                    let Some((line, text)) = moved.with_untracked(|m| m.as_ref()?.new.clone()) else { return };
                    // Where it is now: lines above it may have come or gone.
                    let heads = crate::itemize::heads_drawn().into_iter();
                    let it = heads.filter(|h| h.text == text).min_by_key(|h| h.line.abs_diff(line));
                    return match it {
                        Some(h) => open(Kind::Text, h.line, false),
                        None => store().toast(format!("The chapter {text} is not there now"), true),
                    };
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
