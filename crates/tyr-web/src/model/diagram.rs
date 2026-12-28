//! The model's trace schema as a diagram: one box per item type in layers, the most
//! upstream at the top (`tyr_core::model::trace`), and one line per pair of types with its
//! link names, laid out in `layout`. Drawn as SVG text (set with `inner_html`): no view per
//! element, so it costs little of the wasm. Every name is escaped; colours come from
//! classes, never `style=`. A line under the pointer, or the lines of a focused box, are lit
//! by `light`. The model's event types stand below, each with dotted lines to the types it is
//! about: the rule, never a result. The Matrix is its text alternative.

use tyr_core::diagnostic::Severity;
use tyr_core::model::describe::events::{EventWords, judged_by};
use tyr_core::model::split_qualified;
use tyr_core::model::trace::Schema;
use wasm_bindgen::JsCast;

use crate::md::escape;

mod layout;
#[cfg(test)]
mod measure;

pub use layout::layout;
use layout::{EventBox, Line, Pt};

/// Width of a character of the 12 px mono (IBM Plex Mono: 0.6 em, rounded up).
const CHAR: f32 = 7.3;
const PAD: f32 = 24.0;
const BOX_H: f32 = 44.0;
const GAP_X: f32 = 28.0;
const GAP_Y: f32 = 72.0;
/// Margin around the drawing, room for self loops and labels at the edges.
const MARGIN: f32 = 40.0;

/// What a box says under its name: the number of items, or the other project's id.
fn caption(name: &str, count: Option<u64>) -> String {
    match (split_qualified(name), count) {
        (Some((p, _)), _) => p.to_string(),
        (None, Some(0)) | (None, None) => "no items yet".into(),
        (None, Some(1)) => "1 item".into(),
        (None, Some(n)) => format!("{n} items"),
    }
}

/// A type's name as its box shows it: another project's without the project.
fn shown(name: &str) -> &str {
    split_qualified(name).map_or(name, |(_, t)| t)
}

/// A box's width: its longer line in the mono, plus padding.
pub fn box_width(name: &str, caption: &str) -> f32 {
    let n = shown(name).chars().count().max(caption.chars().count());
    n as f32 * CHAR + PAD
}

/// `n` with one decimal at most, for the SVG's numbers.
fn f(n: f32) -> String {
    let r = (n * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r:.1}")
    }
}

/// The width of a line's label: its text in the 11 px mono, the reviewed dot.
fn label_width(label: &str, review: bool) -> f32 {
    label.chars().count() as f32 * 6.6 + if review { 22.0 } else { 12.0 }
}

/// The links of edge `i` in words: "sw refines sys (required, reviewed)".
fn words(s: &Schema, i: usize) -> Vec<String> {
    let e = &s.edges[i];
    (e.links.iter())
        .map(|l| {
            let mut marks: Vec<&str> = Vec::new();
            match l.severity() {
                Some(Severity::Error) => marks.push("required"),
                Some(Severity::Warning) => marks.push("wanted"),
                None => {}
            }
            if l.review {
                marks.push("reviewed");
            }
            let marks = if marks.is_empty() {
                String::new()
            } else {
                format!(" ({})", marks.join(", "))
            };
            format!("{} {} {}{marks}", e.from, l.name, e.to)
        })
        .collect()
}

/// A path through `points` with vertical tangents at each: straight where two share an x,
/// else an S-curve that stays between them.
fn path(points: &[Pt]) -> String {
    let mut d = String::new();
    for (k, &(x, y)) in points.iter().enumerate() {
        if k == 0 {
            d.push_str(&format!("M{} {}", f(x), f(y)));
            continue;
        }
        let (x0, y0) = points[k - 1];
        if (x - x0).abs() < 0.05 {
            d.push_str(&format!("L{} {}", f(x), f(y)));
        } else {
            let m = f((y0 + y) / 2.0);
            d.push_str(&format!("C{} {m} {} {m} {} {}", f(x0), f(x), f(x), f(y)));
        }
    }
    d
}

/// A label at `(x, y)`, its centre.
fn label(o: &mut String, text: &str, review: bool, (x, y): Pt) {
    let w = label_width(text, review);
    o.push_str(&format!(
        "<g class=\"lbl\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"16\" rx=\"3\"/>",
        f(x - w / 2.0),
        f(y - 8.0),
        f(w)
    ));
    let mut tx = x - w / 2.0 + 6.0;
    if review {
        o.push_str(&format!(
            "<circle class=\"rev\" cx=\"{}\" cy=\"{}\" r=\"3.5\"/>",
            f(tx + 3.5),
            f(y)
        ));
        tx += 10.0;
    }
    o.push_str(&format!(
        "<text x=\"{}\" y=\"{}\">{}</text></g>",
        f(tx),
        f(y + 4.0),
        escape(text)
    ));
}

/// A line's group: its sentences as a tooltip, a wide transparent path that takes the
/// pointer, the line with its arrows, and its label.
#[allow(clippy::too_many_arguments)]
fn line_group(
    o: &mut String,
    attrs: &str,
    tip: &str,
    d: &str,
    class: &str,
    arrows: (bool, bool),
    text: Option<(&str, bool, Pt)>,
) {
    let kind = class.trim_start_matches("e ");
    let marker = |at: &str| format!(" {at}=\"url(#mt-a-{kind})\"");
    o.push_str(&format!(
        "<g class=\"ed\"{attrs}><title>{}</title><path class=\"hit\" d=\"{d}\"/><path class=\"{class}\" d=\"{d}\"{}{}/>",
        escape(tip),
        if arrows.0 { marker("marker-start") } else { String::new() },
        if arrows.1 { marker("marker-end") } else { String::new() },
    ));
    if let Some((t, review, at)) = text {
        label(o, t, review, at);
    }
    o.push_str("</g>");
}

/// What a box's screen reader name says of its lines: "refines sys, sw; verifies from
/// test".
fn box_lines(s: &Schema, t: &str) -> String {
    let mut parts: Vec<(String, Vec<&str>)> = Vec::new();
    for e in &s.edges {
        for l in &e.links {
            let (key, other) = if e.from == t {
                (l.name.clone(), e.to.as_str())
            } else if e.to == t {
                (format!("{} from", l.name), e.from.as_str())
            } else {
                continue;
            };
            match parts.iter_mut().find(|p| p.0 == key) {
                Some(p) => p.1.push(other),
                None => parts.push((key, vec![other])),
            }
        }
    }
    (parts.iter())
        .map(|(k, o)| format!("{k} {}", o.join(", ")))
        .collect::<Vec<_>>()
        .join("; ")
}

/// What an event type's box says under its label: `through verifies` (another project's link
/// without the project, which the tooltip names), else what its events do.
fn event_caption(e: &EventWords) -> String {
    let links: Vec<&str> = e.counts_for.iter().map(|c| shown(&c.0)).collect();
    match links.is_empty() {
        true => e.verb().to_string(),
        false => format!("through {}", links.join(", ")),
    }
}

/// A box's rectangle and its two lines of text.
fn box_inner(n: &layout::Node, rx: &str, name: &str, cap: &str) -> String {
    let mid = f(n.x + n.w / 2.0);
    format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{rx}\"/><text class=\"name\" x=\"{mid}\" y=\"{}\">{}</text><text class=\"cap\" x=\"{mid}\" y=\"{}\">{}</text>",
        f(n.x),
        f(n.y),
        f(n.w),
        f(BOX_H),
        f(n.y + 19.0),
        escape(name),
        f(n.y + 35.0),
        escape(cap)
    )
}

/// The box of an event type, a link to its card: rounded, without a count. `data-way` names
/// the lines its results follow, lit with it.
fn event_box(
    o: &mut String,
    s: &Schema,
    lay: &layout::Layout,
    n: &layout::Node,
    e: &EventWords,
    cap: &str,
) {
    let follows = |i: usize| {
        let edge = &s.edges[i];
        e.targets.contains(&edge.from)
            && (edge.links.iter()).any(|l| e.counts_for.iter().any(|c| c.0 == l.name))
    };
    let way: Vec<String> = (lay.lines.iter().enumerate())
        .filter(|(_, l)| l.edges.iter().any(|&i| follows(i)))
        .map(|(i, _)| i.to_string())
        .collect();
    let said = escape(&format!("{}: {}", e.label, e.sentence()));
    o.push_str(&format!(
        "<a class=\"n ev\" data-t=\"{}\" data-way=\"{}\" href=\"#event-type-{}\" aria-label=\"{said}; its card\"><title>{said}</title>{}</a>",
        n.ty,
        way.join(","),
        escape(&e.name),
        box_inner(n, "22", &e.label, cap)
    ));
}

/// The diagram of schema `s` as an SVG element, with a title and a description listing
/// every edge in words; `count` gives a type's number of items, `events` what the model says
/// of its event types.
pub fn svg(s: &Schema, count: &dyn Fn(&str) -> Option<u64>, events: &[EventWords]) -> String {
    // A type only events name (another project's) has its box too.
    let mut s = s.clone();
    for t in events.iter().flat_map(|e| &e.targets) {
        if !s.types.contains(t) {
            s.layers.untraced.push(s.types.len());
            s.types.push(t.clone());
        }
    }
    let s = &s;
    let boxes: Vec<EventBox> = (events.iter())
        .map(|e| EventBox {
            label: e.label.clone(),
            caption: event_caption(e),
            targets: (0..s.types.len())
                .filter(|&t| e.targets.contains(&s.types[t]))
                .collect(),
        })
        .collect();
    let lay = layout(s, count, &boxes);
    let mut desc: Vec<String> = Vec::new();
    for (i, e) in s.edges.iter().enumerate() {
        let at = |t: &str| s.types.iter().position(|x| x == t);
        let (Some(a), Some(b)) = (at(&e.from), at(&e.to)) else {
            continue;
        };
        if lay.node(a).is_some() && lay.node(b).is_some() {
            desc.extend(words(s, i));
        }
    }
    desc.extend((events.iter()).map(|e| format!("{}: {}", e.label, e.sentence())));
    let tip = |l: &Line| {
        if let Some(e) = l.bottom.checked_sub(s.types.len()) {
            let t = &s.types[l.top];
            let by = judged_by(&events[e..=e], t).unwrap_or_default();
            return format!("{t}: {by}");
        }
        (l.edges.iter())
            .flat_map(|&i| words(s, i))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let types = s.types.len();
    let and = match events.len() {
        0 => String::new(),
        1 => " and 1 event type".to_string(),
        n => format!(" and {n} event types"),
    };
    let mut o = String::with_capacity(4096);
    o.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"mt-svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" role=\"group\" aria-labelledby=\"mt-dt\" aria-describedby=\"mt-dd\">",
        w = f(lay.width),
        h = f(lay.height)
    ));
    o.push_str(&format!(
        "<title id=\"mt-dt\">Trace diagram of {types} item types{and}</title><desc id=\"mt-dd\">{}</desc>",
        escape(&if desc.is_empty() {
            "No links between item types.".to_string()
        } else {
            desc.join(". ") + "."
        })
    ));
    o.push_str("<defs>");
    for k in ["req", "warn", "plain"] {
        // In user units: the arrow keeps its size on a lit, wider line.
        o.push_str(&format!(
            "<marker id=\"mt-a-{k}\" class=\"m {k}\" viewBox=\"0 0 8 8\" refX=\"7\" refY=\"4\" markerUnits=\"userSpaceOnUse\" markerWidth=\"10\" markerHeight=\"10\" orient=\"auto-start-reverse\"><path d=\"M0 0L8 4L0 8z\"/></marker>"
        ));
    }
    o.push_str("</defs>");
    // Lines under the boxes; each points at its links' targets. A path runs from the lower
    // box up: an arrow at its end for a link to the upper type, at its start for one down.
    // An event type's lines go first, under every label.
    let (judge, links): (Vec<_>, Vec<_>) =
        (lay.lines.iter().enumerate()).partition(|(_, l)| l.bottom >= s.types.len());
    for (i, l) in judge.into_iter().chain(links) {
        // Its number, by which an event type's box names the lines its results follow.
        let at = match events.is_empty() {
            true => String::new(),
            false => format!(" data-l=\"{i}\""),
        };
        let join = l
            .junction
            .map_or(String::new(), |j| format!(" data-j=\"{j}\""));
        line_group(
            &mut o,
            &format!(" data-a=\"{}\" data-b=\"{}\"{join}{at}", l.bottom, l.top),
            &tip(l),
            &path(&l.points),
            l.class,
            (l.arrow_bottom, l.arrow_top && l.junction.is_none()),
            l.label_at.map(|at| (l.label.as_str(), l.review, at)),
        );
    }
    for (k, j) in lay.junctions.iter().enumerate() {
        let first = &lay.lines[j.lines[0]];
        let tips: Vec<String> = j.lines.iter().map(|&i| tip(&lay.lines[i])).collect();
        let mut g = String::new();
        line_group(
            &mut g,
            &format!(" data-b=\"{}\" data-j=\"{k}\"", j.top),
            &tips.join("; "),
            &path(&j.points),
            first.class,
            (false, true),
            Some((first.label.as_str(), first.review, j.at)),
        );
        o.push_str(&g.replacen("class=\"ed\"", "class=\"ed trunk\"", 1));
    }
    for lp in &lay.loops {
        let e = &s.edges[lp.edge];
        let Some(n) = lay.node(lp.ty) else {
            continue;
        };
        let text: Vec<&str> = e.links.iter().map(|l| l.name.as_str()).collect();
        let text = text.join(", ");
        let review = e.links.iter().any(|l| l.review);
        // A loop on the box's right.
        let (x, y) = (n.x + n.w, n.y);
        let d = format!(
            "M{} {}C{} {} {} {} {} {}",
            f(x),
            f(y + 12.0),
            f(x + 36.0),
            f(y - 6.0),
            f(x + 36.0),
            f(y + BOX_H + 6.0),
            f(x),
            f(y + BOX_H - 12.0)
        );
        let at = (x + 30.0 + label_width(&text, review) / 2.0, y + BOX_H / 2.0);
        line_group(
            &mut o,
            &format!(" data-a=\"{0}\" data-b=\"{0}\"", lp.ty),
            &words(s, lp.edge).join("; "),
            &d,
            layout::class_of(s, &[lp.edge]),
            (false, true),
            Some((&text, review, at)),
        );
    }
    for n in lay.rows.iter().flatten() {
        if let Some(k) = n.ty.checked_sub(s.types.len()) {
            event_box(&mut o, s, &lay, n, &events[k], &boxes[k].caption);
            continue;
        }
        let name = &s.types[n.ty];
        let ext = split_qualified(name).is_some();
        let class = match (ext, n.untraced) {
            (true, _) => "n ext",
            (false, true) => "n dim",
            _ => "n",
        };
        let cap = caption(name, count(name));
        let inner = box_inner(n, "6", shown(name), &cap);
        let lines = box_lines(s, name);
        let lines = if lines.is_empty() {
            String::new()
        } else {
            format!("{lines}; ")
        };
        if ext {
            o.push_str(&format!(
                "<g class=\"{class}\" data-t=\"{}\"><title>{}</title>{inner}</g>",
                n.ty,
                escape(&format!("{name}: an item type of another project"))
            ));
        } else {
            o.push_str(&format!(
                "<a class=\"{class}\" data-t=\"{}\" href=\"#type-{}\" aria-label=\"{}\">{inner}</a>",
                n.ty,
                escape(name),
                escape(&format!("{name}, {cap}: {lines}its card"))
            ));
        }
    }
    o.push_str("</svg>");
    o
}

/// The elements of `root` that `selector` finds.
fn all(root: &web_sys::Element, selector: &str) -> Vec<web_sys::Element> {
    let Ok(list) = root.query_selector_all(selector) else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| list.get(i)?.dyn_into::<web_sys::Element>().ok())
        .collect()
}

/// Lights `el` in the diagram `svg` (a line: it, its boxes and its junction's trunk; a
/// box: it, its lines and the boxes at their other ends, an event type's also those its
/// results follow) and fades the rest; `None` clears.
fn lit(svg: &web_sys::Element, el: Option<&web_sys::Element>) {
    for on in all(svg, ".on") {
        let _ = on.class_list().remove_1("on");
    }
    let Some(el) = el else {
        let _ = svg.class_list().remove_1("lit");
        return;
    };
    let attr = |e: &web_sys::Element, a: &str| e.get_attribute(a);
    let mut lines = if el.class_list().contains("n") {
        let t = attr(el, "data-t").unwrap_or_default();
        let _ = el.class_list().add_1("on");
        let mut lines = all(svg, &format!(".ed[data-a=\"{t}\"], .ed[data-b=\"{t}\"]"));
        // An event type: also the links its results follow, to where they count.
        for l in attr(el, "data-way").iter().flat_map(|w| w.split(',')) {
            lines.extend(all(svg, &format!(".ed[data-l=\"{l}\"]")));
        }
        lines
    } else {
        vec![el.clone()]
    };
    if el.class_list().contains("trunk") {
        let j = attr(el, "data-j").unwrap_or_default();
        lines.extend(all(svg, &format!(".ed[data-j=\"{j}\"]:not(.trunk)")));
    }
    let mut trunks = Vec::new();
    for l in &lines {
        let _ = l.class_list().add_1("on");
        for a in ["data-a", "data-b"] {
            if let Some(t) = attr(l, a) {
                trunks.extend(all(svg, &format!(".n[data-t=\"{t}\"]")));
            }
        }
        if let Some(j) = attr(l, "data-j") {
            trunks.extend(all(svg, &format!(".trunk[data-j=\"{j}\"]")));
        }
    }
    for e in trunks {
        let _ = e.class_list().add_1("on");
    }
    let _ = svg.class_list().add_1("lit");
}

/// A pointer, focus or tap event in the diagram's frame: the line or box under the mouse
/// or focused is lit, the rest fades; a tap on a line lights it until the next tap (a tap
/// on a box follows its link); leaving clears.
pub fn light(ev: web_sys::Event) {
    let Some(target) = (ev.target()).and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return;
    };
    let Some(svg) = (target.closest(".mt-diagram").ok().flatten())
        .and_then(|d| d.query_selector("svg").ok().flatten())
    else {
        return;
    };
    let touch =
        (ev.dyn_ref::<web_sys::PointerEvent>()).is_some_and(|p| p.pointer_type() == "touch");
    let hit = target.closest(".ed, .n").ok().flatten();
    let pinned = svg.has_attribute("data-pin");
    let unpin = || {
        let _ = svg.remove_attribute("data-pin");
        for e in all(&svg, ".pin") {
            let _ = e.class_list().remove_1("pin");
        }
    };
    match ev.type_().as_str() {
        "pointerover" if !touch => {
            unpin();
            lit(&svg, hit.as_ref());
        }
        "pointerleave" | "focusout" if !touch && !pinned => lit(&svg, None),
        "focusin" => {
            unpin();
            lit(&svg, hit.as_ref());
        }
        "pointerdown" if touch => match hit {
            Some(e) if e.class_list().contains("ed") => {
                // A second tap on the line pinned unpins it; on another, that one is lit.
                let again = e.class_list().contains("pin");
                unpin();
                if again {
                    lit(&svg, None);
                } else {
                    let _ = svg.set_attribute("data-pin", "");
                    let _ = e.class_list().add_1("pin");
                    lit(&svg, Some(&e));
                }
            }
            Some(_) => {}
            None => {
                unpin();
                lit(&svg, None);
            }
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::model::trace::RuleView;

    fn schema(types: &[&str], rules: &[(&str, &str, &str, Option<Severity>, bool)]) -> Schema {
        let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
        let sides: Vec<(Vec<String>, Vec<String>)> = rules
            .iter()
            .map(|r| (vec![r.1.to_string()], vec![r.2.to_string()]))
            .collect();
        let views: Vec<RuleView> = rules
            .iter()
            .zip(&sides)
            .map(|(r, (from, to))| RuleView {
                name: r.0,
                from,
                to,
                up: true,
                incoming: r.3,
                incoming_any_of: &[],
                outgoing: None,
                outgoing_any_of: &[],
                review: r.4,
            })
            .collect();
        Schema::new(&types, &views)
    }

    /// <tyr-item id="a7d37f92-f5d8-4b25-a6ab-480499ef0f1f" type="unittest">
    /// The diagram puts the most upstream types at the top, layer under layer, the untraced
    /// ones in a last row; a box is as wide as its name or caption, with room at its right
    /// for a loop; no label is left of the drawing; the order takes out the crossings of a
    /// crafted case, and a line that skips a layer passes it between the boxes.
    /// <tyr-link type="verifies" target="7ef9c381-2dec-4e25-8917-f25a2838e3d2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diagram_layers_and_order() {
        let s = schema(
            &["sys", "sw", "test", "note"],
            &[
                ("refines", "sw", "sys", Some(Severity::Error), true),
                ("verifies", "test", "sw", None, false),
            ],
        );
        let count = |_: &str| Some(2);
        let l = layout(&s, &count, &[]);
        let ys: Vec<(String, f32, bool)> = (l.rows.iter().flatten())
            .map(|n| (s.types[n.ty].clone(), n.y, n.untraced))
            .collect();
        assert_eq!(ys[0].0, "sys");
        assert!(ys[0].1 < ys[1].1 && ys[1].1 < ys[2].1 && ys[2].1 < ys[3].1);
        assert_eq!((ys[3].0.as_str(), ys[3].2), ("note", true));
        assert_eq!(box_width("sw", "2 items"), 7.0 * CHAR + PAD);
        assert_eq!(box_width("a_long_name", "2 items"), 11.0 * CHAR + PAD);

        // A box with a loop keeps room at its right for it and its label: the next box in
        // its row starts after both.
        let s = schema(
            &["up", "a", "b"],
            &[
                ("refines", "a", "a", None, false),
                ("x", "a", "up", None, false),
                ("x", "b", "up", None, false),
            ],
        );
        let l = layout(&s, &count, &[]);
        let (a, b) = (&l.rows[1][0], &l.rows[1][1]);
        assert!(
            b.x >= a.x + a.w + 30.0 + label_width("refines", false),
            "{l:?}"
        );
        // No label left of the drawing: the view box starts where the leftmost does.
        let out = svg(&s, &count, &[]);
        assert!(out.contains("viewBox=\"0 0 "));
        for x in out.split("<rect x=\"").skip(1) {
            assert!(x[..x.find('"').unwrap()].parse::<f32>().unwrap() >= 0.0);
        }

        // Two layers: a0 a1 a2 over b0 b1 b2, joined a0-b2, a1-b1, a2-b0: three crossings in
        // the model's order, none in the diagram.
        let s = schema(
            &["a0", "a1", "a2", "b0", "b1", "b2", "top"],
            &[
                ("x", "b2", "a0", None, false),
                ("x", "b1", "a1", None, false),
                ("x", "b0", "a2", None, false),
                ("y", "a0", "top", None, false),
                ("y", "a1", "top", None, false),
                ("y", "a2", "top", None, false),
            ],
        );
        assert_eq!(measure::measure(&svg(&s, &count, &[])).crossings, 0);

        // A line from the top to the bottom layer passes the middle one between its boxes,
        // straight past them.
        let s = schema(
            &["top", "m0", "m1", "low"],
            &[
                ("x", "m0", "top", None, false),
                ("x", "m1", "top", None, false),
                ("x", "low", "m0", None, false),
                ("x", "low", "m1", None, false),
                ("far", "low", "top", None, false),
            ],
        );
        let l = layout(&s, &count, &[]);
        let far = l.lines.iter().find(|x| x.label == "far").unwrap();
        let mid = &l.rows[1];
        let band: Vec<&Pt> = (far.points.iter())
            .filter(|p| p.1 >= mid[0].y && p.1 <= mid[0].y + BOX_H)
            .collect();
        assert_eq!(band.len(), 2, "{far:?}");
        assert_eq!(band[0].0, band[1].0);
        assert!(mid.iter().all(|n| band[0].0 < n.x || band[0].0 > n.x + n.w));
    }

    /// What a model says of an event type: with an outcome when it follows `through` links.
    fn event(label: &str, targets: &[&str], through: &[&str], to: &[&str]) -> EventWords {
        let v = |x: &[&str]| x.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        EventWords {
            name: label.to_lowercase(),
            label: label.into(),
            targets: v(targets),
            sources: Vec::new(),
            outcome: (!through.is_empty()).then(|| tyr_core::model::Outcome {
                field: "status".into(),
                pass: v(&["ok"]),
                fail: Vec::new(),
                through: v(through),
            }),
            out_of_scope: Vec::new(),
            taken: None,
            counts_for: through.iter().map(|l| (l.to_string(), v(to))).collect(),
        }
    }

    /// <tyr-item id="08c316a8-8c1a-44ed-ba1c-fcd117b11225" type="unittest">
    /// The model's event types stand in a row of their own under every other box, rounded,
    /// without a number, with the links their results follow or what they do, each a link to
    /// its card with its rule as tooltip and name; its lines are dotted, without label or
    /// arrow, one per type it is about, the other project's type in a dashed box; it names the
    /// lines its results follow and no others; its label is escaped, and nothing says that
    /// anything passed. Without events the drawing is what it was.
    /// <tyr-link type="verifies" target="357ce465-e96d-44fd-a180-384d08801101"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diagram_shows_events() {
        let s = schema(
            &["sys", "sw", "test", "memo"],
            &[
                ("refines", "sw", "sys", Some(Severity::Error), true),
                ("verifies", "test", "sw", None, false),
                ("notes", "test", "sys", None, false),
            ],
        );
        let count = |_: &str| Some(3);
        let events = [
            event(
                "Test <results>",
                &["test", "a/b:rig"],
                &["verifies"],
                &["sw"],
            ),
            event("Sizes", &["memo"], &[], &[]),
        ];
        let out = svg(&s, &count, &events);
        let boxes: Vec<&str> = out.split("<a class=\"n ev\"").skip(1).collect();
        let boxes: Vec<&str> = boxes
            .iter()
            .map(|b| &b[..b.find("</a>").unwrap()])
            .collect();
        assert_eq!(boxes.len(), 2, "{out}");
        let boxes = match boxes[0].contains("Sizes") {
            true => [boxes[1], boxes[0]],
            false => [boxes[0], boxes[1]],
        };
        let said = "Test &lt;results&gt;: judges test, a/b:rig; counts for sw, through verifies";
        for want in [
            "href=\"#event-type-test &lt;results&gt;\"".to_string(),
            format!("aria-label=\"{said}; its card\"><title>{said}</title>"),
            "rx=\"22\"".to_string(),
            ">Test &lt;results&gt;</text>".to_string(),
            ">through verifies</text>".to_string(),
        ] {
            assert!(boxes[0].contains(&want), "{want}\n{}", boxes[0]);
        }
        assert!(boxes[1].contains(">annotates</text>") && !boxes[1].contains("judges"));
        assert!(!out.contains("<results>") && !out.contains("pass"), "{out}");
        assert!(boxes.iter().all(|b| !b.contains("item")), "{boxes:?}");
        // The way of the results: the line test to sw, not test to sys.
        let line = |a: &str, b: &str| {
            let at = out.find(&format!("data-a=\"{a}\" data-b=\"{b}\"")).unwrap();
            let rest = &out[at..];
            let i = rest.find("data-l=\"").unwrap() + 8;
            rest[i..i + rest[i..].find('"').unwrap()].to_string()
        };
        let way = format!("data-way=\"{}\"", line("2", "1"));
        assert!(boxes[0].contains(&way), "{way} {}", boxes[0]);
        assert!(boxes[1].contains("data-way=\"\""));
        // Three dotted lines, no label and no arrow of their own.
        let judged: Vec<&str> = (out.split("<g class=\"ed\""))
            .filter(|g| g.contains("class=\"e judge\""))
            .map(|g| &g[..g.find("</g>").unwrap()])
            .collect();
        assert_eq!(judged.len(), 3);
        // Drawn first, so under every label.
        let last = out.rfind("class=\"e judge\"").unwrap();
        assert!(last < out.find("class=\"lbl\"").unwrap());
        for g in &judged {
            assert!(!g.contains("<text") && !g.contains("marker"), "{g}");
        }
        assert!(out.contains("<title>test: judged by Test &lt;results&gt;</title>"));
        assert!(out.contains("<title>memo: annotated by Sizes</title>"));
        assert!(out.contains("<g class=\"n ext\""), "{out}");
        assert!(out.contains("Trace diagram of 5 item types and 2 event types</title>"));
        let y = |b: &str| -> f32 {
            let i = b.find(" y=\"").unwrap() + 4;
            b[i..i + b[i..].find('"').unwrap()].parse().unwrap()
        };
        let types: Vec<&str> = out
            .split("data-t=\"")
            .skip(1)
            .filter(|b| b.contains("rx=\"6\""))
            .collect();
        assert!(types.iter().all(|b| y(b) < y(boxes[0])), "{out}");
        assert_eq!(y(boxes[0]), y(boxes[1]));
        let plain = svg(&s, &count, &[]);
        for none in ["data-l", "data-way", "judge", "event"] {
            assert!(!plain.contains(none), "{none}\n{plain}");
        }
        // Dotted, and no colour of a verdict.
        let css = include_str!("../../static/tyr.css");
        let rule = css
            .lines()
            .find(|l| l.starts_with(".mt-diagram .e.judge {"))
            .unwrap();
        assert!(rule.contains("stroke: var(--muted)") && rule.contains("stroke-dasharray"));
    }

    /// <tyr-item id="3ecbf60e-8edd-4505-b833-41d8e83cdaab" type="unittest">
    /// Over a model like brake, one like tractor, tyr's own, one that judges another
    /// project's items, a model with cycles, also with event types about types of several
    /// rows, and a dense one, the diagram's lines cross no more than measured, pass no box and no other
    /// line's label, no label meets a box or another label, and only a link turned to break
    /// a cycle and one to a downstream type point down; it draws the same bytes twice, the model with cycles crosses as
    /// often with its types listed the other way round, and the dense one is laid out with
    /// fewer than 30,000 comparisons of two arcs.
    /// <tyr-link type="verifies" target="7ef9c381-2dec-4e25-8917-f25a2838e3d2"></tyr-link>
    /// <tyr-link type="verifies" target="357ce465-e96d-44fd-a180-384d08801101"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diagram_routes_clear() {
        use measure::*;
        let count = |_: &str| Some(12);
        let of = |dir: &str| {
            let m = model(dir);
            (m.trace(), EventWords::of(&m))
        };
        let cycles = measure::schema(&CYCLES_TYPES, &CYCLES);
        // Events about types of several rows, one no link traces and another project's.
        let about = |label: &str, targets: &[&str]| event(label, targets, &["covers"], &[]);
        let some = [
            about("Results", &["part", "control", "memo"]),
            about("Reviews", &["goal", "spec", "lib/norms:clause"]),
            about("Findings", &["design", "far/lib:test"]),
        ];
        // An event type's line that would slant into the label beside it.
        let beside = beside_labels();
        for (name, (s, events), most) in [
            ("brake", of("examples/brake"), 0),
            ("tractor", of("examples/tractor"), 8),
            ("tyr", of("."), 0),
            ("wiper", of("examples/wiper-vehicle"), 0),
            ("platform", of("examples/wiper-platform"), 0),
            ("cycles", (cycles.clone(), Vec::new()), 2),
            ("cycles with events", (cycles, some.to_vec()), 3),
            (
                "beside labels",
                (
                    beside,
                    vec![about(
                        "Results",
                        &["long_type_name2", "ab3", "type5", "a/b:rig"],
                    )],
                ),
                20,
            ),
            ("dense", (stress(), Vec::new()), 20),
        ] {
            let out = svg(&s, &count, &events);
            let m = measure(&out);
            assert!(m.crossing_pairs <= most, "{name}: {m:?}");
            assert_eq!(
                (m.through_boxes, m.through_labels, m.label_overlaps),
                (0, 0, 0),
                "{name}: {m:?}"
            );
            for l in &layout(&s, &count, &[]).lines {
                assert!(
                    !l.arrow_bottom
                        || s.layers.turned.contains(&(l.top, l.bottom))
                        || l.edges
                            .iter()
                            .any(|&i| s.edges[i].links.iter().any(|k| !k.up)),
                    "{name}: {l:?}"
                );
            }
            assert_eq!(out, svg(&s, &count, &events), "{name}");
        }
        let mut back = CYCLES_TYPES;
        back.reverse();
        let one = measure(&svg(&measure::schema(&CYCLES_TYPES, &CYCLES), &count, &[]));
        let other = measure(&svg(&measure::schema(&back, &CYCLES), &count, &[]));
        assert_eq!(one.crossings, other.crossings);

        let s = stress();
        super::layout::COMPARED.set(0);
        layout(&s, &count, &[]);
        let compared = super::layout::COMPARED.get();
        assert!((1..30_000).contains(&compared), "{compared}");
    }

    /// <tyr-item id="70a8edc1-3cfa-4f05-9f37-33f3f6d67196" type="unittest">
    /// The diagram's SVG escapes every name, has no `style=`, links each box to its card
    /// and names its lines there, draws a self link as a loop, groups each line with its
    /// sentences and a wide path for the pointer, joins lines into one type under it, its
    /// description names every edge with its marks, and its colours, focus ring and lit
    /// lines come from the theme by class.
    /// <tyr-link type="verifies" target="7ef9c381-2dec-4e25-8917-f25a2838e3d2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diagram_svg() {
        let s = schema(
            &["sys<a>", "sw", "tyr/c:cus\"x"],
            &[
                ("refines", "sw", "sys<a>", Some(Severity::Error), true),
                ("relates", "sw", "sw", None, false),
                (
                    "satisfies",
                    "sys<a>",
                    "tyr/c:cus\"x",
                    Some(Severity::Warning),
                    false,
                ),
            ],
        );
        let out = svg(&s, &|t| (t == "sw").then_some(1), &[]);
        assert!(
            out.contains("sys&lt;a&gt;") && !out.contains("sys<a>"),
            "{out}"
        );
        assert!(out.contains("cus&quot;x") && !out.contains("cus\"x"));
        assert!(!out.contains("style="));
        assert!(out.contains("href=\"#type-sw\""));
        assert!(out.contains("1 item") && out.contains("no items yet"));
        assert!(out.contains("<desc id=\"mt-dd\">sw refines sys&lt;a&gt; (required, reviewed). sw relates sw. sys&lt;a&gt; satisfies tyr/c:cus&quot;x (wanted).</desc>"), "{out}");
        assert!(
            out.contains("class=\"e req\"")
                && out.contains("class=\"e warn\"")
                && out.contains("class=\"e plain\"")
        );
        // The external type is not a link; its project is its caption.
        assert!(!out.contains("#type-tyr/c"));
        assert!(out.contains(">tyr/c</text>"));
        assert!(out.contains("<circle class=\"rev\""));
        // Each line is a group with its sentences, a wide path that takes the pointer and
        // the types at its ends; a box names its lines for a screen reader.
        assert!(out.contains("<g class=\"ed\" data-a=\"1\" data-b=\"0\"><title>sw refines sys&lt;a&gt; (required, reviewed)</title><path class=\"hit\""), "{out}");
        assert!(out.contains("<a class=\"n\" data-t=\"1\" href=\"#type-sw\" aria-label=\"sw, 1 item: refines sys&lt;a&gt;; relates sw; its card\">"), "{out}");
        assert!(out.contains("<g class=\"n ext\" data-t=\"2\">"));
        assert!(out.contains("markerUnits=\"userSpaceOnUse\""));
        // Lines into one type with the same names and look join: their trunk is a group of
        // its own, the lines name it.
        let s = schema(
            &["up", "a", "b"],
            &[("x", "a", "up", None, false), ("x", "b", "up", None, false)],
        );
        let out = svg(&s, &|_| Some(1), &[]);
        assert_eq!(out.matches("data-j=\"0\"").count(), 3, "{out}");
        assert!(
            out.contains(
                "<g class=\"ed trunk\" data-b=\"0\" data-j=\"0\"><title>a x up; b x up</title>"
            ),
            "{out}"
        );
        assert_eq!(out.matches(">x</text>").count(), 1);
        // Its colours come from the theme by class, a line under the pointer or lit is
        // wider and the rest fade.
        let css = include_str!("../../static/tyr.css");
        for rule in [
            ".mt-diagram .e.req { stroke: var(--accent); }",
            ".mt-diagram .e.warn { stroke: var(--warn); stroke-dasharray: 6 4; }",
            ".mt-diagram a.n:focus-visible rect { stroke: var(--accent); stroke-width: 3; }",
            ".mt-diagram .hit { fill: none; stroke: transparent; stroke-width: 14; pointer-events: stroke; }",
            ".mt-diagram .ed.on .e { stroke-width: 3; }",
            "@media (hover: hover) {\n  .mt-diagram .ed:hover .e { stroke-width: 3; }",
            "  .mt-svg:has(.ed:hover):not(.lit) .ed:not(:hover) { opacity: .3; }",
            ".mt-svg.lit :is(.ed, .n):not(.on) { opacity: .3; }",
        ] {
            assert!(css.contains(rule), "{rule}");
        }
    }
}
