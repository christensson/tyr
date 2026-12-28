//! The trace diagram's layout, pure geometry from the schema (no DOM): the layered drawing
//! of the Sugiyama framework. The ranks come from `tyr_core::model::trace::layers` (cycles
//! broken where few links turn); boxes sit on even ranks, and the odd ranks between
//! hold a line's label or the points where lines pass. A line that skips layers gets a
//! point on every rank it passes, so the order keeps it clear of boxes and other lines:
//! barycentre sweeps with transposition, the best order kept. Each rank's x is then solved
//! exactly (isotonic regression) towards its neighbours, long lines weighted to run
//! straight. Paths go through their points with vertical tangents, so a line between two
//! ranks never leaves the gap between them.

use tyr_core::diagnostic::Severity;
use tyr_core::model::trace::Schema;

use super::{BOX_H, GAP_X, GAP_Y, MARGIN, box_width, caption, label_width};

/// Room between a box and a passing line or a label.
const GAP_LINE: f32 = 12.0;
/// Half a label's height, with a little room.
const LABEL_HALF: f32 = 10.0;

/// A type's box.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Index into the schema's types, then into the event types.
    pub ty: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// No rule names it on both sides: drawn dimmed in a last row.
    pub untraced: bool,
}

/// A point of a line, from its lower end up.
pub type Pt = (f32, f32);

/// An event type's box: its two lines of text and the types (of the schema) it is about.
#[derive(Debug, Clone, PartialEq)]
pub struct EventBox {
    pub label: String,
    pub caption: String,
    pub targets: Vec<usize>,
}

/// The links between one pair of types, both directions: one line. Or, without `edges`, an
/// event type (`bottom`) and a type it is about.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The types at its upper and lower ends.
    pub top: usize,
    pub bottom: usize,
    /// Indices into the schema's edges.
    pub edges: Vec<usize>,
    /// Its link names, each once.
    pub label: String,
    pub review: bool,
    /// `e req`, `e warn` or `e plain`: the strictest coverage rule of its links; `e judge`
    /// for an event type's.
    pub class: &'static str,
    /// An arrow at the upper end (a link to the upper type), at the lower end.
    pub arrow_top: bool,
    pub arrow_bottom: bool,
    /// Its points from the lower box's top up to the upper box's bottom, or to its junction.
    pub points: Vec<Pt>,
    /// The junction it joins, which carries its label.
    pub junction: Option<usize>,
    /// The centre of its label, when it has its own.
    pub label_at: Option<Pt>,
}

impl Line {
    fn between(top: usize, bottom: usize) -> Line {
        Line {
            top,
            bottom,
            edges: Vec::new(),
            label: String::new(),
            review: false,
            class: "e plain",
            arrow_top: false,
            arrow_bottom: false,
            points: Vec::new(),
            junction: None,
            label_at: None,
        }
    }
}

/// Where lines into one box with the same label and look join, under that box: the label
/// sits there, and one trunk goes on into the box.
#[derive(Debug, Clone, PartialEq)]
pub struct Junction {
    pub top: usize,
    /// Its lines (indices into `Layout::lines`).
    pub lines: Vec<usize>,
    pub at: Pt,
    /// The trunk, from the junction up to the box.
    pub points: Vec<Pt>,
}

/// A link of a type to itself: a loop at the box's right.
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub ty: usize,
    pub edge: usize,
}

/// The drawing: boxes row by row, lines, junctions, loops and its size.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub rows: Vec<Vec<Node>>,
    pub lines: Vec<Line>,
    pub junctions: Vec<Junction>,
    pub loops: Vec<Loop>,
    pub width: f32,
    pub height: f32,
}

impl Layout {
    pub fn node(&self, ty: usize) -> Option<&Node> {
        self.rows.iter().flatten().find(|n| n.ty == ty)
    }
}

/// A node of the proper graph: every arc joins neighbouring ranks.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Box(usize),
    /// A line passing a rank.
    Pass,
    /// A line's label.
    Label,
    /// Where lines join, with their label.
    Junction,
}

struct Graph {
    kind: Vec<Kind>,
    rank: Vec<usize>,
    /// Width left and right of the node's x.
    left: Vec<f32>,
    right: Vec<f32>,
    /// Neighbours in the rank above and below, with weights.
    up: Vec<Vec<(usize, f32)>>,
    down: Vec<Vec<(usize, f32)>>,
}

impl Graph {
    fn add(&mut self, kind: Kind, rank: usize, left: f32, right: f32) -> usize {
        self.kind.push(kind);
        self.rank.push(rank);
        self.left.push(left);
        self.right.push(right);
        self.up.push(Vec::new());
        self.down.push(Vec::new());
        self.kind.len() - 1
    }

    /// An arc from `a` to `b` one rank below.
    fn join(&mut self, a: usize, b: usize) {
        let boxed = |k: Kind| matches!(k, Kind::Box(_));
        // dot's weights: long lines straight before anything else.
        let w = match (boxed(self.kind[a]), boxed(self.kind[b])) {
            (false, false) => 8.0,
            (true, true) => 1.0,
            _ => 2.0,
        };
        self.down[a].push((b, w));
        self.up[b].push((a, w));
    }

    fn is_box(&self, n: usize) -> bool {
        matches!(self.kind[n], Kind::Box(_))
    }
}

/// The class of a pair's links: the strictest coverage rule among them.
pub(super) fn class_of(s: &Schema, edges: &[usize]) -> &'static str {
    let sev = (edges.iter())
        .flat_map(|&i| s.edges[i].links.iter().filter_map(|l| l.severity()))
        .min();
    match sev {
        Some(Severity::Error) => "e req",
        Some(Severity::Warning) => "e warn",
        None => "e plain",
    }
}

/// The room a box keeps at its right for its self loop and the loop's label.
fn loop_room(s: &Schema, t: usize) -> f32 {
    (s.edges.iter())
        .find(|e| e.from == s.types[t] && e.to == s.types[t])
        .map_or(0.0, |e| {
            let label: Vec<&str> = e.links.iter().map(|l| l.name.as_str()).collect();
            let review = e.links.iter().any(|l| l.review);
            30.0 + label_width(&label.join(", "), review)
        })
}

#[cfg(test)]
thread_local! {
    /// The pairs of arcs compared on this thread: the work of a layout, for its test.
    pub(super) static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether a label or a junction of the rank of `c[m]` stands where the line `c` runs from the
/// point before it to the one after, a box's whole width counted.
fn beside_label(g: &Graph, x: &[f32], c: &[usize], m: usize) -> bool {
    let ends = [c[m - 1], c[m], c[m + 1]];
    let lo = ends
        .iter()
        .map(|&v| x[v] - g.left[v])
        .fold(f32::MAX, f32::min);
    let hi = ends
        .iter()
        .map(|&v| x[v] + g.right[v])
        .fold(f32::MIN, f32::max);
    (0..g.kind.len()).any(|v| {
        g.rank[v] == g.rank[c[m]]
            && matches!(g.kind[v], Kind::Label | Kind::Junction)
            && x[v] + g.right[v] >= lo
            && x[v] - g.left[v] <= hi
    })
}

/// Crossings between the arcs of `u` and of `v` on one side, `u` left of `v`.
fn cross(nu: &[(usize, f32)], nv: &[(usize, f32)], pos: &[usize]) -> usize {
    #[cfg(test)]
    COMPARED.set(COMPARED.get() + nu.len() * nv.len());
    let mut n = 0;
    for &(a, _) in nu {
        for &(b, _) in nv {
            if pos[a] > pos[b] {
                n += 1;
            }
        }
    }
    n
}

/// All crossings of the arcs between neighbouring ranks.
fn crossings(g: &Graph, rows: &[Vec<usize>], pos: &[usize]) -> usize {
    let mut total = 0;
    for row in rows {
        for (i, &u) in row.iter().enumerate() {
            for &v in &row[i + 1..] {
                total += cross(&g.down[u], &g.down[v], pos);
            }
        }
    }
    total
}

fn positions(rows: &[Vec<usize>], pos: &mut [usize]) {
    for row in rows {
        for (i, &n) in row.iter().enumerate() {
            pos[n] = i;
        }
    }
}

/// Sort rank `r` by the barycentre of each node's neighbours above (`down`) or below; a
/// node without any keeps its place.
fn sort_rank(g: &Graph, rows: &mut [Vec<usize>], pos: &mut [usize], r: usize, down: bool) {
    let row = rows[r].clone();
    let key = |n: usize| {
        let near = if down { &g.up[n] } else { &g.down[n] };
        (!near.is_empty())
            .then(|| near.iter().map(|&(m, _)| pos[m] as f32).sum::<f32>() / near.len() as f32)
    };
    let mut free: Vec<(f32, usize, usize)> = (row.iter().enumerate())
        .filter_map(|(i, &n)| key(n).map(|k| (k, i, n)))
        .collect();
    crate::sort::by(&mut free, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut it = free.into_iter();
    let out: Vec<usize> = (row.iter())
        .map(|&n| {
            if key(n).is_some() {
                it.next().map_or(n, |k| k.2)
            } else {
                n
            }
        })
        .collect();
    rows[r] = out;
    for (i, &n) in rows[r].iter().enumerate() {
        pos[n] = i;
    }
}

/// Swap neighbours in each rank while that removes crossings; only the arcs of the two
/// nodes swapped are counted.
fn transpose(g: &Graph, rows: &mut [Vec<usize>], pos: &mut [usize]) {
    for _ in 0..rows.iter().map(Vec::len).max().unwrap_or(0) + 1 {
        let mut better = false;
        for row in rows.iter_mut() {
            for i in 0..row.len().saturating_sub(1) {
                let (u, v) = (row[i], row[i + 1]);
                let now = cross(&g.up[u], &g.up[v], pos) + cross(&g.down[u], &g.down[v], pos);
                let then = cross(&g.up[v], &g.up[u], pos) + cross(&g.down[v], &g.down[u], pos);
                if then < now {
                    row.swap(i, i + 1);
                    pos[u] = i + 1;
                    pos[v] = i;
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
}

/// The order of each rank that crosses the fewest arcs found: barycentre sweeps down and
/// up with transposition, at most 24, stopping after 4 without gain.
fn order(g: &Graph, mut rows: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    let mut pos = vec![0; g.kind.len()];
    positions(&rows, &mut pos);
    // Seat the lines' points under where they come from.
    for r in 1..rows.len() {
        sort_rank(g, &mut rows, &mut pos, r, true);
    }
    transpose(g, &mut rows, &mut pos);
    let mut best = (crossings(g, &rows, &pos), rows.clone());
    let mut idle = 0;
    for sweep in 0..24 {
        if best.0 == 0 || idle >= 4 {
            break;
        }
        if sweep % 2 == 0 {
            for r in (0..rows.len().saturating_sub(1)).rev() {
                sort_rank(g, &mut rows, &mut pos, r, false);
            }
        } else {
            for r in 1..rows.len() {
                sort_rank(g, &mut rows, &mut pos, r, true);
            }
        }
        transpose(g, &mut rows, &mut pos);
        let n = crossings(g, &rows, &pos);
        if n < best.0 {
            best = (n, rows.clone());
            idle = 0;
        } else {
            idle += 1;
        }
    }
    best.1
}

/// The x of the nodes `row` (in order), each as near the weighted mean of its neighbours'
/// (`up`, `down` or both) as the room between them allows: isotonic regression by pooling
/// adjacent violators, exact for one rank.
fn place_row(g: &Graph, row: &[usize], x: &mut [f32], up: bool, down: bool) {
    let gap = |a: usize, b: usize| {
        if g.is_box(a) && g.is_box(b) {
            GAP_X
        } else {
            GAP_LINE
        }
    };
    // Offsets: x[i] = y[i] + d[i], y not decreasing.
    let mut d = Vec::with_capacity(row.len());
    let mut at = 0.0;
    for (i, &n) in row.iter().enumerate() {
        if i > 0 {
            let p = row[i - 1];
            at += g.right[p] + gap(p, n) + g.left[n];
        }
        d.push(at);
    }
    // Blocks of (sum of weighted targets, sum of weights, count).
    let mut blocks: Vec<(f32, f32, usize)> = Vec::new();
    for (i, &n) in row.iter().enumerate() {
        let near = (if up { &g.up[n][..] } else { &[] }).iter().chain(if down {
            &g.down[n][..]
        } else {
            &[]
        });
        let (mut sum, mut w) = (0.0, 0.0);
        for &(m, k) in near {
            sum += k * x[m];
            w += k;
        }
        let (t, w) = if w > 0.0 { (sum / w, w) } else { (x[n], 0.01) };
        blocks.push(((t - d[i]) * w, w, 1));
        while blocks.len() > 1 {
            let (b, a) = (blocks[blocks.len() - 1], blocks[blocks.len() - 2]);
            if a.0 / a.1 <= b.0 / b.1 {
                break;
            }
            blocks.pop();
            let last = blocks.len() - 1;
            blocks[last] = (a.0 + b.0, a.1 + b.1, a.2 + b.2);
        }
    }
    let mut i = 0;
    for (s, w, c) in blocks {
        for _ in 0..c {
            x[row[i]] = s / w + d[i];
            i += 1;
        }
    }
}

/// The lines of schema `s`: one per pair of types in layers (self links apart).
fn lines(s: &Schema, rank: &[Option<usize>]) -> (Vec<Line>, Vec<Loop>) {
    let at = |t: &str| s.types.iter().position(|x| x == t);
    let mut lines: Vec<Line> = Vec::new();
    let mut loops = Vec::new();
    for (i, e) in s.edges.iter().enumerate() {
        let (Some(a), Some(b)) = (at(&e.from), at(&e.to)) else {
            continue;
        };
        let (Some(ra), Some(rb)) = (rank[a], rank[b]) else {
            continue;
        };
        if a == b {
            loops.push(Loop { ty: a, edge: i });
            continue;
        }
        // Ranks differ: tyr-core puts every pair in two layers.
        let (top, bottom) = if rb < ra { (b, a) } else { (a, b) };
        let k = match lines
            .iter()
            .position(|l| l.top == top && l.bottom == bottom)
        {
            Some(k) => k,
            None => {
                lines.push(Line::between(top, bottom));
                lines.len() - 1
            }
        };
        let l = &mut lines[k];
        l.edges.push(i);
        if b == top {
            l.arrow_top = true;
        } else {
            l.arrow_bottom = true;
        }
    }
    for l in &mut lines {
        let mut names: Vec<&str> = Vec::new();
        for &i in &l.edges {
            for k in &s.edges[i].links {
                if !names.contains(&k.name.as_str()) {
                    names.push(&k.name);
                }
                l.review |= k.review;
            }
        }
        l.label = names.join(", ");
        l.class = class_of(s, &l.edges);
    }
    (lines, loops)
}

/// The boxes, lines and junctions of schema `s`; the types no rule traces in a last row.
/// `count` gives a type's number of items. The event types `events` stand in a row below them
/// all, each with a line without a label up to every type it is about; event type `k` is the
/// box `s.types.len() + k`. The untraced types are then a row like the others, so that those
/// lines pass between its boxes.
pub fn layout(s: &Schema, count: &dyn Fn(&str) -> Option<u64>, events: &[EventBox]) -> Layout {
    let types = s.types.len();
    let n = types + events.len();
    let width_of = |t: usize| match t.checked_sub(types) {
        Some(k) => box_width(&events[k].label, &events[k].caption),
        None => {
            let name = &s.types[t];
            box_width(name, &caption(name, count(name)))
        }
    };
    let mut layers = s.layers.layers.clone();
    if !events.is_empty() {
        if !s.layers.untraced.is_empty() {
            layers.push(s.layers.untraced.clone());
        }
        layers.push((types..n).collect());
    }
    let mut layer = vec![None; n];
    for (l, row) in layers.iter().enumerate() {
        for &t in row {
            layer[t] = Some(l);
        }
    }
    let (mut lines, loops) = lines(s, &layer);
    for (k, e) in events.iter().enumerate() {
        lines.extend(e.targets.iter().map(|&t| Line {
            class: "e judge",
            ..Line::between(t, types + k)
        }));
    }
    let ranks = (2 * layers.len()).saturating_sub(1);
    let mut g = Graph {
        kind: Vec::new(),
        rank: Vec::new(),
        left: Vec::new(),
        right: Vec::new(),
        up: Vec::new(),
        down: Vec::new(),
    };
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    let mut box_at = vec![usize::MAX; n];
    for (l, row) in layers.iter().enumerate() {
        for &t in row {
            let w = width_of(t);
            let room = if t < types { loop_room(s, t) } else { 0.0 };
            let id = g.add(Kind::Box(t), 2 * l, w / 2.0, w / 2.0 + room);
            box_at[t] = id;
            rows[2 * l].push(id);
        }
    }
    // Lines into one box with the same label and look join under it.
    let mut junctions: Vec<Junction> = Vec::new();
    for i in 0..lines.len() {
        if lines[i].junction.is_some() || !lines[i].arrow_top || lines[i].arrow_bottom {
            continue;
        }
        let same: Vec<usize> = (i..lines.len())
            .filter(|&j| {
                let (a, b) = (&lines[i], &lines[j]);
                b.junction.is_none()
                    && b.top == a.top
                    && b.label == a.label
                    && b.class == a.class
                    && b.review == a.review
                    && b.arrow_top
                    && !b.arrow_bottom
            })
            .collect();
        if same.len() > 1 {
            let k = junctions.len();
            for &j in &same {
                lines[j].junction = Some(k);
            }
            junctions.push(Junction {
                top: lines[i].top,
                lines: same,
                at: (0.0, 0.0),
                points: Vec::new(),
            });
        }
    }
    let mut junction_at = Vec::new();
    for j in &junctions {
        let r = 2 * layer[j.top].unwrap_or(0) + 1;
        let l = &lines[j.lines[0]];
        let w = label_width(&l.label, l.review) / 2.0;
        let id = g.add(Kind::Junction, r, w, w);
        rows[r].push(id);
        g.join(box_at[j.top], id);
        junction_at.push(id);
    }
    // Each line's chain of nodes from its upper end down.
    let mut chains: Vec<Vec<usize>> = Vec::new();
    for l in &lines {
        let (t, b) = (
            2 * layer[l.top].unwrap_or(0),
            2 * layer[l.bottom].unwrap_or(0),
        );
        let mut chain = Vec::new();
        let first = if let Some(k) = l.junction {
            chain.push(junction_at[k]);
            t + 2
        } else {
            chain.push(box_at[l.top]);
            t + 1
        };
        // The label on the odd rank nearest the middle, the upper one of two.
        let mid = (t + b) / 2;
        let label_rank = if mid.is_multiple_of(2) { mid - 1 } else { mid };
        for (r, row) in rows.iter_mut().enumerate().take(b).skip(first) {
            let id = if l.junction.is_none() && r == label_rank && !l.label.is_empty() {
                let w = label_width(&l.label, l.review) / 2.0;
                g.add(Kind::Label, r, w, w)
            } else {
                g.add(Kind::Pass, r, 0.0, 0.0)
            };
            row.push(id);
            chain.push(id);
        }
        chain.push(box_at[l.bottom]);
        for k in 1..chain.len() {
            g.join(chain[k - 1], chain[k]);
        }
        chains.push(chain);
    }
    let rows = order(&g, rows);

    // x: each rank packed and centred, then placed towards its neighbours, one side at a
    // time, then both.
    let mut x = vec![0.0f32; g.kind.len()];
    for row in &rows {
        let mut at = 0.0;
        for (i, &v) in row.iter().enumerate() {
            if i > 0 {
                at += GAP_X;
            }
            at += g.left[v];
            x[v] = at;
            at += g.right[v];
        }
        for &v in row {
            x[v] -= at / 2.0;
        }
    }
    for pass in 0..16 {
        let (up, down) = match pass {
            0..8 if pass % 2 == 0 => (true, false),
            0..8 => (false, true),
            _ => (true, true),
        };
        if down && !up {
            for r in (0..rows.len()).rev() {
                place_row(&g, &rows[r], &mut x, false, true);
            }
        } else {
            for row in &rows {
                place_row(&g, row, &mut x, up, down);
            }
        }
    }
    let left = (0..g.kind.len())
        .map(|v| x[v] - g.left[v])
        .fold(f32::MAX, f32::min);
    let shift = if left == f32::MAX { 0.0 } else { MARGIN - left };
    for v in x.iter_mut() {
        *v += shift;
    }
    let mut inner_right = (0..g.kind.len())
        .map(|v| x[v] + g.right[v])
        .fold(MARGIN, f32::max);

    let y_of = |r: usize| {
        let base = MARGIN + (r / 2) as f32 * (BOX_H + GAP_Y);
        if r.is_multiple_of(2) {
            base
        } else {
            base + BOX_H + GAP_Y / 2.0
        }
    };
    let mut out_rows: Vec<Vec<Node>> = Vec::new();
    for r in (0..rows.len()).step_by(2) {
        out_rows.push(
            (rows[r].iter())
                .filter_map(|&v| match g.kind[v] {
                    Kind::Box(t) => Some(Node {
                        ty: t,
                        x: x[v] - g.left[v],
                        y: y_of(r),
                        w: 2.0 * g.left[v],
                        untraced: s.layers.untraced.contains(&t),
                    }),
                    _ => None,
                })
                .collect(),
        );
    }
    // The untraced types in a last row, centred; with events they have their rank.
    let traced_rows = out_rows.len();
    if events.is_empty() && !s.layers.untraced.is_empty() {
        let ws: Vec<f32> = s.layers.untraced.iter().map(|&t| width_of(t)).collect();
        let span = ws.iter().sum::<f32>() + GAP_X * ws.len().saturating_sub(1) as f32;
        let inner = (inner_right - MARGIN).max(span);
        inner_right = MARGIN + inner;
        let mut at = MARGIN + (inner - span) / 2.0;
        let y = MARGIN + traced_rows as f32 * (BOX_H + GAP_Y);
        out_rows.push(
            (s.layers.untraced.iter().zip(ws))
                .map(|(&ty, w)| {
                    let node = Node {
                        ty,
                        x: at,
                        y,
                        w,
                        untraced: true,
                    };
                    at += w + GAP_X;
                    node
                })
                .collect(),
        );
    }

    // Ports: the ends on each side of a box, spread over its width in the order of the
    // next point of their line.
    let pt = |v: usize| (x[v], y_of(g.rank[v]));
    // (box node, top side, x of the next point, line or junction key) → port x.
    let mut ends: Vec<(usize, bool, f32, usize)> = Vec::new();
    for (i, c) in chains.iter().enumerate() {
        let k = c.len();
        ends.push((c[k - 1], true, x[c[k - 2]], i));
        if lines[i].junction.is_none() {
            ends.push((c[0], false, x[c[1]], i));
        }
    }
    for (k, &j) in junction_at.iter().enumerate() {
        ends.push((box_at[junctions[k].top], false, x[j], lines.len() + k));
    }
    let port = |b: usize, top: bool, key: usize| -> f32 {
        let mut here: Vec<(f32, usize)> = (ends.iter())
            .filter(|e| e.0 == b && e.1 == top)
            .map(|e| (e.2, e.3))
            .collect();
        crate::sort::by(&mut here, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let k = here.iter().position(|h| h.1 == key).unwrap_or(0);
        x[b] - g.left[b] + 2.0 * g.left[b] * (k + 1) as f32 / (here.len() + 1) as f32
    };
    for (i, c) in chains.iter().enumerate() {
        let k = c.len();
        let bottom = c[k - 1];
        let mut p: Vec<Pt> = vec![(port(bottom, true, i), y_of(g.rank[bottom]))];
        // Up through the ranks passed: straight past a box layer, a bend between two
        // passes dropped.
        for m in (1..k - 1).rev() {
            let v = c[m];
            let (vx, vy) = pt(v);
            match g.kind[v] {
                Kind::Pass if g.rank[v].is_multiple_of(2) => {
                    p.push((vx, vy + BOX_H));
                    p.push((vx, vy));
                }
                // An event type's line beside a label it would else slant into: straight
                // down past it, where the ranks keep room for the line.
                Kind::Pass if lines[i].label.is_empty() && beside_label(&g, &x, c, m) => {
                    p.push((vx, vy + LABEL_HALF));
                    p.push((vx, vy - LABEL_HALF));
                }
                // Between two passes, the point is dropped where the curve from one to
                // the other goes through it anyway (it crosses the middle half way).
                Kind::Pass
                    if g.kind[c[m - 1]] == Kind::Pass
                        && g.kind[c[m + 1]] == Kind::Pass
                        && (vx - (x[c[m - 1]] + x[c[m + 1]]) / 2.0).abs() < 2.0 => {}
                // Above the event types only their lines run, in the order of their ends:
                // one curve, without a bend half way.
                Kind::Pass if lines[i].label.is_empty() && g.rank[v] + 2 == ranks => {}
                _ => p.push((vx, vy)),
            }
            if g.kind[v] == Kind::Label {
                lines[i].label_at = Some((vx, vy));
            }
        }
        match g.kind[c[0]] {
            Kind::Junction => p.push(pt(c[0])),
            _ => p.push((port(c[0], false, i), y_of(g.rank[c[0]]) + BOX_H)),
        }
        lines[i].points = p;
    }
    for (k, &j) in junction_at.iter().enumerate() {
        let b = box_at[junctions[k].top];
        junctions[k].at = pt(j);
        junctions[k].points = vec![
            pt(j),
            (port(b, false, lines.len() + k), y_of(g.rank[b]) + BOX_H),
        ];
    }
    let rows_n = out_rows.len();
    Layout {
        rows: out_rows,
        lines,
        junctions,
        loops,
        width: inner_right + MARGIN,
        height: rows_n as f32 * (BOX_H + GAP_Y) - GAP_Y + 2.0 * MARGIN,
    }
}
