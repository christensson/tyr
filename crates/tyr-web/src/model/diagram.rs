//! The model's trace schema as a diagram: one box per item type in layers, the most
//! upstream at the top (`tyr_core::model::trace`), and one edge per pair of types with its
//! link names. Drawn as SVG text (set with `inner_html`): no view per element, so it costs
//! little of the wasm. Every name is escaped; colours come from classes, never `style=`.
//! The Matrix is its text alternative.

use tyr_core::diagnostic::Severity;
use tyr_core::model::split_qualified;
use tyr_core::model::trace::Schema;

use crate::md::escape;

/// Width of a character of the 12 px mono (IBM Plex Mono: 0.6 em, rounded up).
const CHAR: f32 = 7.3;
const PAD: f32 = 24.0;
const BOX_H: f32 = 44.0;
const GAP_X: f32 = 28.0;
const GAP_Y: f32 = 72.0;
/// Margin around the drawing, room for self loops and labels at the edges.
const MARGIN: f32 = 40.0;

/// A type's box.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Index into the schema's types.
    pub ty: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// No rule names it on both sides: drawn dimmed in a last row.
    pub untraced: bool,
}

/// The boxes, row by row, and the size of the drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub rows: Vec<Vec<Node>>,
    pub width: f32,
    pub height: f32,
}

impl Layout {
    fn node(&self, ty: usize) -> Option<&Node> {
        self.rows.iter().flatten().find(|n| n.ty == ty)
    }
}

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

/// The pairs of types joined by an edge (self links left out).
fn pairs(s: &Schema) -> Vec<(usize, usize)> {
    let at = |t: &str| s.types.iter().position(|x| x == t);
    (s.edges.iter())
        .filter_map(|e| Some((at(&e.from)?, at(&e.to)?)))
        .filter(|(a, b)| a != b)
        .collect()
}

/// How many edges between adjacent layers cross, with the layers in `order`.
#[cfg(test)]
fn crossings(order: &[Vec<usize>], pairs: &[(usize, usize)]) -> usize {
    let place = |t: usize| {
        order
            .iter()
            .enumerate()
            .find_map(|(l, row)| row.iter().position(|&x| x == t).map(|p| (l, p)))
    };
    let mut segs: Vec<(usize, usize, usize)> = Vec::new();
    for &(a, b) in pairs {
        let (Some((la, pa)), Some((lb, pb))) = (place(a), place(b)) else {
            continue;
        };
        match la.cmp(&lb) {
            std::cmp::Ordering::Less => segs.push((la, pa, pb)),
            std::cmp::Ordering::Greater => segs.push((lb, pb, pa)),
            std::cmp::Ordering::Equal => {}
        }
    }
    let mut n = 0;
    for (i, a) in segs.iter().enumerate() {
        for b in &segs[i + 1..] {
            if a.0 == b.0 && (a.1 < b.1 && a.2 > b.2 || a.1 > b.1 && a.2 < b.2) {
                n += 1;
            }
        }
    }
    n
}

/// Order the types within each layer by the barycentre of their neighbours in the layer
/// above (sweeping down) or below (sweeping up): four sweeps, ties kept in place.
pub fn order(layers: &[Vec<usize>], pairs: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut rows = layers.to_vec();
    for sweep in 0..4 {
        let down = sweep % 2 == 0;
        let idx: Vec<usize> = if down {
            (1..rows.len()).collect()
        } else {
            (0..rows.len().saturating_sub(1)).rev().collect()
        };
        for l in idx {
            let reference = if down { &rows[l - 1] } else { &rows[l + 1] };
            let pos = |t: usize| reference.iter().position(|&x| x == t);
            let mut keyed: Vec<(f32, usize, usize)> = rows[l]
                .iter()
                .enumerate()
                .map(|(i, &t)| {
                    let near: Vec<usize> = (pairs.iter())
                        .filter_map(|&(a, b)| {
                            if a == t {
                                pos(b)
                            } else if b == t {
                                pos(a)
                            } else {
                                None
                            }
                        })
                        .collect();
                    let bary = if near.is_empty() {
                        i as f32
                    } else {
                        near.iter().sum::<usize>() as f32 / near.len() as f32
                    };
                    (bary, i, t)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            rows[l] = keyed.into_iter().map(|k| k.2).collect();
        }
    }
    rows
}

/// The boxes of schema `s` in layers, each layer centred; the types no rule traces in a
/// last row. `count` gives a type's number of items.
pub fn layout(s: &Schema, count: &dyn Fn(&str) -> Option<u64>) -> Layout {
    let mut rows: Vec<Vec<usize>> = order(&s.layers.layers, &pairs(s));
    let traced = rows.len();
    if !s.layers.untraced.is_empty() {
        rows.push(s.layers.untraced.clone());
    }
    let widths: Vec<Vec<f32>> = (rows.iter())
        .map(|r| {
            r.iter()
                .map(|&t| {
                    let name = &s.types[t];
                    box_width(name, &caption(name, count(name)))
                })
                .collect()
        })
        .collect();
    // A box with a link to its own type keeps room at its right for the loop and its label.
    let room = |t: usize| {
        (s.edges.iter())
            .find(|e| e.from == s.types[t] && e.to == s.types[t])
            .map_or(0.0, |e| {
                let label: Vec<&str> = e.links.iter().map(|l| l.name.as_str()).collect();
                let review = e.links.iter().any(|l| l.review);
                30.0 + label_width(&label.join(", "), review)
            })
    };
    let widths: Vec<Vec<f32>> = (rows.iter().zip(widths))
        .map(|(r, w)| r.iter().zip(w).map(|(&t, w)| w + room(t)).collect())
        .collect();
    let span = |w: &Vec<f32>| w.iter().sum::<f32>() + GAP_X * w.len().saturating_sub(1) as f32;
    let inner = widths.iter().map(span).fold(0.0, f32::max);
    let mut out = Vec::new();
    for (l, (r, w)) in rows.iter().zip(&widths).enumerate() {
        let mut x = MARGIN + (inner - span(w)) / 2.0;
        let y = MARGIN + l as f32 * (BOX_H + GAP_Y);
        let row = (r.iter().zip(w))
            .map(|(&ty, &w)| {
                let n = Node {
                    ty,
                    x,
                    y,
                    w: w - room(ty),
                    untraced: l >= traced,
                };
                x += w + GAP_X;
                n
            })
            .collect();
        out.push(row);
    }
    Layout {
        width: inner + 2.0 * MARGIN,
        height: rows.len() as f32 * (BOX_H + GAP_Y) - GAP_Y + 2.0 * MARGIN,
        rows: out,
    }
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

/// The width of an edge's label: its text in the 11 px mono, the reviewed dot.
fn label_width(label: &str, review: bool) -> f32 {
    label.chars().count() as f32 * 6.6 + if review { 22.0 } else { 12.0 }
}

/// An edge drawn: its curve, its class, its label and where the label sits.
struct Drawn {
    /// The box at its upper end.
    upper: usize,
    /// Its label is shown (several edges into one box with one label show it once).
    shown: bool,
    path: String,
    class: &'static str,
    label: String,
    review: bool,
    lx: f32,
    ly: f32,
}

/// The diagram of schema `s` as an SVG element, with a title and a description listing
/// every edge in words; `count` gives a type's number of items.
pub fn svg(s: &Schema, count: &dyn Fn(&str) -> Option<u64>) -> String {
    let lay = layout(s, count);
    // Ports: each box spreads the edges at its top and bottom by the other end's x.
    let at = |t: &str| s.types.iter().position(|x| x == t);
    let mut ends: Vec<(usize, usize, usize)> = Vec::new(); // (edge, lower, upper)
    for (i, e) in s.edges.iter().enumerate() {
        let (Some(a), Some(b)) = (at(&e.from), at(&e.to)) else {
            continue;
        };
        let (Some(na), Some(nb)) = (lay.node(a), lay.node(b)) else {
            continue;
        };
        if na.y >= nb.y {
            ends.push((i, a, b));
        } else {
            ends.push((i, b, a));
        }
    }
    let centre = |t: usize| lay.node(t).map_or(0.0, |n| n.x + n.w / 2.0);
    // The x of edge `i`'s end at node `t`, `top` for its top side.
    let port = |t: usize, i: usize, top: bool| -> f32 {
        let n = lay.node(t).expect("a node");
        let mut here: Vec<(f32, usize)> = (ends.iter())
            .filter(|&&(_, lo, hi)| {
                let level = lay.node(lo).map(|n| n.y) == lay.node(hi).map(|n| n.y);
                !level && if top { lo == t } else { hi == t }
            })
            .map(|&(j, lo, hi)| (centre(if top { hi } else { lo }), j))
            .collect();
        here.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let k = here.iter().position(|h| h.1 == i).unwrap_or(0);
        n.x + n.w * (k + 1) as f32 / (here.len() + 1) as f32
    };
    let mut drawn: Vec<Drawn> = Vec::new();
    let mut bends: Vec<f32> = Vec::new();
    let mut desc: Vec<String> = Vec::new();
    for &(i, lo, hi) in &ends {
        let e = &s.edges[i];
        let words: Vec<String> = (e.links.iter())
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
            .collect();
        desc.extend(words);
        let sev = e.links.iter().filter_map(|l| l.severity()).min();
        let class = match sev {
            Some(Severity::Error) => "e req",
            Some(Severity::Warning) => "e warn",
            None => "e plain",
        };
        let label = (e.links.iter())
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let review = e.links.iter().any(|l| l.review);
        let (n_lo, n_hi) = (lay.node(lo).expect("node"), lay.node(hi).expect("node"));
        let (path, lx, ly) = if lo == hi {
            // A self link: a loop on the box's right.
            let (x, y) = (n_lo.x + n_lo.w, n_lo.y);
            (
                format!(
                    "M{} {}C{} {} {} {} {} {}",
                    f(x),
                    f(y + 12.0),
                    f(x + 36.0),
                    f(y - 6.0),
                    f(x + 36.0),
                    f(y + BOX_H + 6.0),
                    f(x),
                    f(y + BOX_H - 12.0)
                ),
                x + 30.0 + label_width(&label, review) / 2.0,
                y + BOX_H / 2.0,
            )
        } else if (n_lo.y - n_hi.y).abs() < 1.0 {
            // Two types of one layer (a cycle): an arc under them.
            let (x0, x1) = (centre(lo), centre(hi));
            let y = n_lo.y + BOX_H;
            (
                format!(
                    "M{} {}C{} {} {} {} {} {}",
                    f(x0),
                    f(y),
                    f(x0),
                    f(y + 40.0),
                    f(x1),
                    f(y + 40.0),
                    f(x1),
                    f(y)
                ),
                (x0 + x1) / 2.0,
                y + 30.0,
            )
        } else {
            let (x0, y0) = (port(lo, i, true), n_lo.y);
            let (x3, y3) = (port(hi, i, false), n_hi.y + BOX_H);
            let dy = (y0 - y3) / 2.0;
            // An edge that skips a layer bends out to the right of the boxes between, its
            // label clear of them.
            let lw = label_width(&label, review);
            // The boxes in the way: those of the layers between whose x range meets the
            // edge's, widened to the bend until no further box is met.
            let mut between = f32::MIN;
            let mut right = x0.max(x3) + lw;
            for _ in 0..8 {
                let b = (lay.rows.iter().flatten())
                    .filter(|n| n.y < y0 - 1.0 && n.y + BOX_H > y3 + 1.0)
                    .filter(|n| n.x < right && n.x + n.w > x0.min(x3) - lw)
                    .map(|n| n.x + n.w)
                    .fold(f32::MIN, f32::max);
                if b <= between {
                    break;
                }
                between = b;
                right = b + 12.0 + lw;
            }
            let (x1, x2) = if between > f32::MIN {
                let need = between + 12.0 + lw / 2.0;
                let ends = (x0 + x3) / 2.0;
                // Each further bend past the same boxes goes a little wider.
                let k = bends.iter().filter(|&&x| (x - between).abs() < 0.5).count();
                bends.push(between);
                let b = ends + (need - ends).max(0.0) / 0.75 + 12.0 * k as f32;
                (b, b)
            } else {
                (x0, x3)
            };
            let (y1, y2) = (y0 - dy, y3 + dy);
            (
                format!(
                    "M{} {}C{} {} {} {} {} {}",
                    f(x0),
                    f(y0),
                    f(x1),
                    f(y1),
                    f(x2),
                    f(y2),
                    f(x3),
                    f(y3)
                ),
                (x0 + 3.0 * x1 + 3.0 * x2 + x3) / 8.0,
                (y0 + 3.0 * y1 + 3.0 * y2 + y3) / 8.0,
            )
        };
        drawn.push(Drawn {
            upper: hi,
            shown: true,
            path,
            class,
            label,
            review,
            lx,
            ly,
        });
    }
    // Edges into one box with the same label and look (seven types each `complies_with`
    // one regulation) say it once, just under that box, where they meet.
    for i in 0..drawn.len() {
        let same: Vec<usize> = (i + 1..drawn.len())
            .filter(|&j| {
                drawn[j].shown
                    && drawn[j].upper == drawn[i].upper
                    && drawn[j].label == drawn[i].label
                    && drawn[j].class == drawn[i].class
                    && drawn[j].review == drawn[i].review
            })
            .collect();
        if drawn[i].shown && !same.is_empty() {
            for j in same {
                drawn[j].shown = false;
            }
            if let Some(n) = lay.node(drawn[i].upper) {
                drawn[i].lx = n.x + n.w / 2.0;
                drawn[i].ly = n.y + BOX_H + 16.0;
            }
        }
    }
    // Labels that overlap are moved apart, one pass from the top.
    let lw = |d: &Drawn| label_width(&d.label, d.review);
    let mut by_y: Vec<usize> = (0..drawn.len()).filter(|&i| drawn[i].shown).collect();
    by_y.sort_by(|&a, &b| drawn[a].ly.total_cmp(&drawn[b].ly));
    for k in 1..by_y.len() {
        for j in 0..k {
            let (a, b) = (by_y[j], by_y[k]);
            let dx = (drawn[a].lx - drawn[b].lx).abs();
            let dy = drawn[b].ly - drawn[a].ly;
            if dx < (lw(&drawn[a]) + lw(&drawn[b])) / 2.0 && dy.abs() < 18.0 {
                drawn[b].ly = drawn[a].ly + 18.0;
            }
        }
    }

    // Wide enough for labels and bends right of the boxes.
    let labels = || drawn.iter().filter(|d| d.shown);
    let width = labels()
        .map(|d| d.lx + lw(d) / 2.0 + 12.0)
        .fold(lay.width, f32::max);
    let left = labels()
        .map(|d| d.lx - lw(d) / 2.0 - 12.0)
        .fold(0.0, f32::min);
    let height = labels().map(|d| d.ly + 20.0).fold(lay.height, f32::max);
    let types = lay.rows.iter().flatten().count();
    let mut o = String::with_capacity(4096);
    o.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"mt-svg\" width=\"{w}\" height=\"{h}\" viewBox=\"{x} 0 {w} {h}\" role=\"group\" aria-labelledby=\"mt-dt\" aria-describedby=\"mt-dd\">",
        x = f(left),
        w = f(width - left),
        h = f(height)
    ));
    o.push_str(&format!(
        "<title id=\"mt-dt\">Trace diagram of {types} item types</title><desc id=\"mt-dd\">{}</desc>",
        escape(&if desc.is_empty() {
            "No links between item types.".to_string()
        } else {
            desc.join(". ") + "."
        })
    ));
    o.push_str("<defs>");
    for k in ["req", "warn", "plain"] {
        o.push_str(&format!(
            "<marker id=\"mt-a-{k}\" class=\"m {k}\" viewBox=\"0 0 8 8\" refX=\"7\" refY=\"4\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M0 0L8 4L0 8z\"/></marker>"
        ));
    }
    o.push_str("</defs>");
    // Edges under the boxes; each points at its link's target.
    for (d, &(i, lo, _)) in drawn.iter().zip(&ends) {
        let kind = d.class.trim_start_matches("e ");
        // The path runs from the lower box to the upper one: the arrow at its end when the
        // target is the upper box, else at its start.
        let to_upper = at(&s.edges[i].from) == Some(lo);
        let marker = if to_upper {
            "marker-end"
        } else {
            "marker-start"
        };
        o.push_str(&format!(
            "<path class=\"{}\" d=\"{}\" {marker}=\"url(#mt-a-{kind})\"/>",
            d.class, d.path
        ));
    }
    for d in drawn.iter().filter(|d| d.shown) {
        let w = lw(d);
        o.push_str(&format!(
            "<g class=\"lbl\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"16\" rx=\"3\"/>",
            f(d.lx - w / 2.0),
            f(d.ly - 8.0),
            f(w)
        ));
        let mut tx = d.lx - w / 2.0 + 6.0;
        if d.review {
            o.push_str(&format!(
                "<circle class=\"rev\" cx=\"{}\" cy=\"{}\" r=\"3.5\"/>",
                f(tx + 3.5),
                f(d.ly)
            ));
            tx += 10.0;
        }
        o.push_str(&format!(
            "<text x=\"{}\" y=\"{}\">{}</text></g>",
            f(tx),
            f(d.ly + 4.0),
            escape(&d.label)
        ));
    }
    for n in lay.rows.iter().flatten() {
        let name = &s.types[n.ty];
        let ext = split_qualified(name).is_some();
        let class = match (ext, n.untraced) {
            (true, _) => "n ext",
            (false, true) => "n dim",
            _ => "n",
        };
        let cap = caption(name, count(name));
        let inner = format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\"/><text class=\"name\" x=\"{}\" y=\"{}\">{}</text><text class=\"cap\" x=\"{}\" y=\"{}\">{}</text>",
            f(n.x),
            f(n.y),
            f(n.w),
            f(BOX_H),
            f(n.x + n.w / 2.0),
            f(n.y + 19.0),
            escape(shown(name)),
            f(n.x + n.w / 2.0),
            f(n.y + 35.0),
            escape(&cap)
        );
        if ext {
            o.push_str(&format!(
                "<g class=\"{class}\"><title>{}</title>{inner}</g>",
                escape(&format!("{name}: an item type of another project"))
            ));
        } else {
            o.push_str(&format!(
                "<a class=\"{class}\" href=\"#type-{}\" aria-label=\"{}\">{inner}</a>",
                escape(name),
                escape(&format!("{name}, {cap}: its card"))
            ));
        }
    }
    o.push_str("</svg>");
    o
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
    /// for a loop; no label is left of the drawing; ordering by barycentres takes out the
    /// crossings of a crafted case.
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
        let l = layout(&s, &count);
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
        let l = layout(&s, &count);
        let (a, b) = (&l.rows[1][0], &l.rows[1][1]);
        assert!(
            b.x >= a.x + a.w + 30.0 + label_width("refines", false),
            "{l:?}"
        );
        // No label left of the drawing: the view box starts where the leftmost does.
        let out = svg(&s, &count);
        let vb = &out[out.find("viewBox=\"").unwrap() + 9..];
        let left: f32 = vb[..vb.find(' ').unwrap()].parse().unwrap();
        for x in out.split("<rect x=\"").skip(1) {
            assert!(x[..x.find('"').unwrap()].parse::<f32>().unwrap() >= left);
        }

        // Two layers: a0 a1 a2 over b0 b1 b2, joined a0-b2, a1-b1, a2-b0: three crossings in
        // the model's order, none after the sweeps.
        let layers = vec![vec![0, 1, 2], vec![3, 4, 5]];
        let pairs = [(5, 0), (4, 1), (3, 2)];
        assert_eq!(crossings(&layers, &pairs), 3);
        let o = order(&layers, &pairs);
        assert_eq!(crossings(&o, &pairs), 0);
    }

    /// <tyr-item id="70a8edc1-3cfa-4f05-9f37-33f3f6d67196" type="unittest">
    /// The diagram's SVG escapes every name, has no `style=`, links each box to its card,
    /// draws a self link as a loop, its description names every edge with its marks, and
    /// its colours and focus ring come from the theme by class.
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
        let out = svg(&s, &|t| (t == "sw").then_some(1));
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
        // Its colours come from the theme by class.
        let css = include_str!("../../static/tyr.css");
        for rule in [
            ".mt-diagram .e.req { stroke: var(--accent); }",
            ".mt-diagram .e.warn { stroke: var(--warn); stroke-dasharray: 6 4; }",
            ".mt-diagram a.n:focus-visible rect { stroke: var(--accent); stroke-width: 3; }",
        ] {
            assert!(css.contains(rule), "{rule}");
        }
    }
}
