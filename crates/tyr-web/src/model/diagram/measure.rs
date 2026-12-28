//! Test-only: the shapes the diagram's tests draw, and a measurer that reads the SVG it
//! writes back as geometry (boxes, label rectangles, lines sampled along their curves) and
//! counts what makes a diagram hard to read.

use std::path::Path;

use tyr_core::model::Model;
use tyr_core::model::trace::{RuleView, Schema};

/// A schema of `types` (the model's order) and up links `(name, from, to)`.
pub fn schema(types: &[&str], links: &[(&str, &str, &str)]) -> Schema {
    let sides: Vec<(Vec<String>, Vec<String>)> = (links.iter())
        .map(|l| (vec![l.1.to_string()], vec![l.2.to_string()]))
        .collect();
    let rules: Vec<RuleView> = (links.iter().zip(&sides))
        .map(|(l, (from, to))| RuleView {
            name: l.0,
            from,
            to,
            up: true,
            incoming: None,
            incoming_any_of: &[],
            outgoing: None,
            outgoing_any_of: &[],
            review: false,
        })
        .collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    Schema::new(&types, &rules)
}

/// The model of a project in this repository (`.` for tyr's own).
pub fn model(dir: &str) -> Model {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(dir);
    Model::load(&root.join("tyr-model.yaml")).unwrap()
}

/// Seven types of this project, one of another, a cycle of two and one of three through
/// the type every other links to, a self link of two names, one type untraced, three link
/// names and no coverage rule: the shape of a real model, with invented names.
pub const CYCLES_TYPES: [&str; 7] = ["goal", "spec", "design", "part", "risk", "control", "memo"];
pub const CYCLES: [(&str, &str, &str); 14] = [
    ("refines", "spec", "goal"),
    ("refines", "design", "goal"),
    ("refines", "design", "spec"),
    ("refines", "design", "design"),
    ("relates", "design", "design"),
    ("refines", "part", "design"),
    ("refines", "part", "goal"),
    ("refines", "control", "goal"),
    ("relates", "risk", "goal"),
    ("relates", "goal", "risk"),
    ("relates", "risk", "control"),
    ("covers", "part", "control"),
    ("covers", "goal", "lib/norms:clause"),
    ("covers", "spec", "lib/norms:clause"),
];

/// 30 types and 58 up links drawn by a fixed seed: a dense case, also for the speed test.
pub fn stress() -> Schema {
    let names: Vec<String> = (0..30).map(|i| format!("t{i:02}")).collect();
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut links: Vec<(String, String, String)> = Vec::new();
    while links.len() < 58 {
        // A link up to one of the six types listed before it: chains, as models have.
        let lo = 1 + next(29) as usize;
        let hi = lo - 1 - next(lo.min(6) as u64) as usize;
        let name = ["traces", "refines", "checks"][next(3) as usize].to_string();
        let l = (name, names[lo].clone(), names[hi].clone());
        if !links.iter().any(|x| x.1 == l.1 && x.2 == l.2) {
            links.push(l);
        }
    }
    let links: Vec<(&str, &str, &str)> = (links.iter())
        .map(|l| (l.0.as_str(), l.1.as_str(), l.2.as_str()))
        .collect();
    let types: Vec<&str> = names.iter().map(String::as_str).collect();
    schema(&types, &links)
}

/// Eleven types whose lines pass close to labels where event types join them.
pub fn beside_labels() -> Schema {
    schema(
        &[
            "long_type_name0",
            "ab1",
            "long_type_name2",
            "ab3",
            "ab4",
            "type5",
            "type6",
            "ab7",
            "ab8",
            "long_type_name9",
            "long_type_name10",
        ],
        &[
            ("refines", "ab7", "long_type_name0"),
            ("refines", "ab7", "ab4"),
            ("checks", "ab4", "ab3"),
            ("traces", "ab1", "long_type_name0"),
            ("refines", "ab4", "ab8"),
            ("traces", "ab8", "ab8"),
            ("checks", "ab8", "ab3"),
            ("refines", "long_type_name9", "long_type_name9"),
            ("checks", "long_type_name9", "long_type_name0"),
            ("traces", "ab4", "long_type_name2"),
        ],
    )
}

/// What the measurer counts in a drawing.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Measured {
    /// Pairs of lines that cross somewhere away from their ends.
    pub crossing_pairs: usize,
    /// Points where lines cross, away from their ends.
    pub crossings: usize,
    /// Lines with a point inside a box (not at their ends).
    pub through_boxes: usize,
    /// (line, label) pairs where the line passes through a label not on it.
    pub through_labels: usize,
    /// Label rectangles over a box or over another label.
    pub label_overlaps: usize,
}

type Pt = (f32, f32);

fn attr(tag: &str, name: &str) -> Option<String> {
    let k = format!(" {name}=\"");
    let i = tag.find(&k)? + k.len();
    Some(tag[i..i + tag[i..].find('"')?].to_string())
}

fn num(tag: &str, name: &str) -> f32 {
    attr(tag, name).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

/// A path's `d` (M, L and C commands) sampled into a polyline.
fn sample(d: &str) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    let mut cmd = ' ';
    let mut nums: Vec<f32> = Vec::new();
    let flush = |cmd: char, nums: &mut Vec<f32>, out: &mut Vec<Pt>| {
        match cmd {
            'M' | 'L' => {
                for p in nums.chunks(2).filter(|c| c.len() == 2) {
                    out.push((p[0], p[1]));
                }
            }
            'C' => {
                for c in nums.chunks(6).filter(|c| c.len() == 6) {
                    let p0 = *out.last().unwrap_or(&(c[4], c[5]));
                    for k in 1..=24 {
                        let t = k as f32 / 24.0;
                        let u = 1.0 - t;
                        let b = |a: f32, b: f32, c: f32, d: f32| {
                            u * u * u * a
                                + 3.0 * u * u * t * b
                                + 3.0 * u * t * t * c
                                + t * t * t * d
                        };
                        out.push((b(p0.0, c[0], c[2], c[4]), b(p0.1, c[1], c[3], c[5])));
                    }
                }
            }
            _ => {}
        }
        nums.clear();
    };
    let mut tok = String::new();
    for ch in d.chars().chain([' ']) {
        if ch.is_ascii_alphabetic() || ch == ' ' || ch == ',' {
            if let Ok(v) = tok.parse() {
                nums.push(v);
            }
            tok.clear();
            if ch.is_ascii_alphabetic() {
                flush(cmd, &mut nums, &mut out);
                cmd = ch;
            }
        } else {
            tok.push(ch);
        }
    }
    flush(cmd, &mut nums, &mut out);
    out
}

fn cross(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let r = (b.0 - a.0, b.1 - a.1);
    let s = (d.0 - c.0, d.1 - c.1);
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-6 {
        return None;
    }
    let t = ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / den;
    let u = ((c.0 - a.0) * r.1 - (c.1 - a.1) * r.0) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((a.0 + t * r.0, a.1 + t * r.1))
}

/// Rectangles (x, y, w, h).
type Rect = (f32, f32, f32, f32);

fn inside(p: Pt, r: Rect, by: f32) -> bool {
    p.0 > r.0 + by && p.0 < r.0 + r.2 - by && p.1 > r.1 + by && p.1 < r.1 + r.3 - by
}

fn meet(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Measures the diagram `svg`: its boxes are the rectangles with `rx="6"` and `rx="22"`, its labels those
/// with `rx="3"`, its lines the paths of class `e` (self loops left out).
pub fn measure(svg: &str) -> Measured {
    let tags: Vec<&str> = svg.split('<').collect();
    let rects = |rx: &str| -> Vec<Rect> {
        (tags.iter())
            .filter(|t| t.starts_with("rect ") && attr(t, "rx").as_deref() == Some(rx))
            .map(|t| (num(t, "x"), num(t, "y"), num(t, "width"), num(t, "height")))
            .collect()
    };
    let boxes = [rects("6"), rects("22")].concat();
    let labels = rects("3");
    let lines: Vec<Vec<Pt>> = (tags.iter())
        .filter(|t| t.starts_with("path class=\"e "))
        .map(|t| sample(&attr(t, "d").unwrap_or_default()))
        // A self loop starts and ends at one box: not a line between boxes.
        .filter(|p| {
            let on = |q: Pt, b: Rect| inside(q, b, -1.5);
            p.len() > 1
                && !boxes
                    .iter()
                    .any(|&b| on(p[0], b) && on(*p.last().unwrap(), b))
        })
        .collect();
    let ends: Vec<Pt> = lines
        .iter()
        .flat_map(|l| [l[0], *l.last().unwrap()])
        .collect();
    let near_end = |p: Pt| ends.iter().any(|e| (e.0 - p.0).hypot(e.1 - p.1) < 6.0);
    let mut m = Measured::default();
    let mut points: Vec<Pt> = Vec::new();
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            let mut here = false;
            for a in lines[i].windows(2) {
                for b in lines[j].windows(2) {
                    if let Some(p) = cross(a[0], a[1], b[0], b[1]) {
                        if near_end(p) {
                            continue;
                        }
                        here = true;
                        if !points.iter().any(|q| (q.0 - p.0).hypot(q.1 - p.1) < 3.0) {
                            points.push(p);
                        }
                    }
                }
            }
            if here {
                m.crossing_pairs += 1;
            }
        }
        if lines[i]
            .iter()
            .any(|&p| boxes.iter().any(|&b| inside(p, b, 2.0)))
        {
            m.through_boxes += 1;
        }
        for &r in &labels {
            let c = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
            let own = lines[i].windows(2).any(|s| dist(c, s[0], s[1]) < 4.0);
            if !own && lines[i].iter().any(|&p| inside(p, r, 1.0)) {
                m.through_labels += 1;
            }
        }
    }
    m.crossings = points.len();
    for (k, &a) in labels.iter().enumerate() {
        let over_box = boxes.iter().any(|&b| meet(a, b));
        let over_label = labels[k + 1..].iter().any(|&b| meet(a, b));
        if over_box || over_label {
            m.label_overlaps += 1;
        }
    }
    m
}

/// The distance from `p` to the segment `a`–`b`.
fn dist(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}
