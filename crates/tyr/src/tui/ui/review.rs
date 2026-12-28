//! The Review perspective drawn: the list of links, the item the selected one is written in,
//! and its target.

use super::*;

/// The width under which the list stands above the panes, not beside them.
const STACKED: u16 = 90;

/// The Review perspective: the links to review on the left, above on a narrow screen; beside
/// them the item a link is written in, over its target.
pub(super) fn draw_review(f: &mut Frame, app: &App, r: &ReviewView, area: Rect) {
    let stacked = area.width < STACKED;
    let right = if !r.list {
        area
    } else if stacked {
        let h = (r.rows.len() as u16 + 2).clamp(3, 5);
        let [above, below] =
            Layout::vertical([Constraint::Length(h), Constraint::Min(6)]).areas(area);
        draw_review_rows(f, app, r, above, Vec::new());
        below
    } else {
        let w = (area.width * 3 / 10).clamp(28.min(area.width), 48);
        let [left, right] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(area);
        draw_review_rows(f, app, r, left, r.elsewhere_lines());
        right
    };
    let Some(l) = r.current() else {
        let dim = Style::new().fg(Color::DarkGray);
        f.render_widget(
            Paragraph::new(review_empty(r))
                .style(dim)
                .wrap(Wrap { trim: false })
                .block(block("", false)),
            right,
        );
        return;
    };
    // The list hidden or low: what waits for review in other projects goes below the panes.
    let others = r.elsewhere_lines();
    let right = if (r.list && !stacked) || others.is_empty() {
        right
    } else {
        let h = (others.iter())
            .map(|l| wrapped_rows(l, right.width as usize))
            .sum::<usize>();
        let h = (h as u16).min(right.height / 4);
        let [panes, foot] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(h)]).areas(right);
        let lines: Vec<Line> = others.into_iter().map(Line::from).collect();
        let dim = Style::new().fg(Color::DarkGray);
        f.render_widget(
            Paragraph::new(lines).style(dim).wrap(Wrap { trim: false }),
            foot,
        );
        panes
    };
    // The item as high as it needs, at most 40 % of the height, or what its target leaves.
    let width = right.width.saturating_sub(2);
    let target = target_lines(app, r, l, width);
    let item = judged_lines(app, r, l, width);
    let need = |rows: usize| (rows as u16).saturating_add(2);
    let most = (right.height * 2 / 5).max(right.height.saturating_sub(need(target.len())));
    let [top, bottom] = Layout::vertical([
        Constraint::Length(need(item.0.len()).clamp(3, most.max(3))),
        Constraint::Min(3),
    ])
    .areas(right);
    draw_review_item(f, app, r, l, top, item);
    draw_review_target(f, app, r, l, bottom, target);
}

/// Lines in a block, scrolled to `scroll`, with how many are out of sight at the bottom edge
/// and the keys that bring them.
fn cut_off(
    f: &mut Frame,
    lines: Vec<Line<'static>>,
    b: Block<'static>,
    area: Rect,
    scroll: u16,
    keys: &str,
) {
    let height = b.inner(area).height as usize;
    let most = lines.len().saturating_sub(height);
    let top = (scroll as usize).min(most);
    let sign = |n: usize| format!("{n} more line{}", if n == 1 { "" } else { "s" });
    let said = match (top, most - top) {
        (0, 0) => None,
        (0, below) => Some(format!(" ▼ {}{keys} ", sign(below))),
        (above, 0) => Some(format!(" ▲ {} ", sign(above))),
        (above, below) => Some(format!(" ▲ {above}  ▼ {}{keys} ", sign(below))),
    };
    f.render_widget(
        Paragraph::new(lines)
            .scroll((top as u16, 0))
            .block(bottom_sign(b, said)),
        area,
    );
}

/// `b` with `said` at the right end of its bottom edge.
fn bottom_sign(b: Block<'static>, said: Option<String>) -> Block<'static> {
    match said {
        Some(s) => {
            b.title_bottom(Line::styled(s, Style::new().fg(Color::DarkGray)).right_aligned())
        }
        None => b,
    }
}

/// How many rows `text` takes wrapped at word boundaries to `width` columns, as a
/// wrapped `Paragraph` lays it out.
fn wrapped_rows(text: &str, width: usize) -> usize {
    if width == 0 {
        return 0;
    }
    let mut rows = 1;
    let mut at = 0;
    for w in text.split(' ') {
        let n = w.chars().count();
        let need = if at == 0 { n } else { at + 1 + n };
        if need <= width {
            at = need;
        } else {
            rows += 1 + (n.saturating_sub(1)) / width;
            at = if n % width == 0 && n > 0 {
                width
            } else {
                n % width
            };
        }
    }
    rows
}

/// Review with no link to show: reading, or nothing to review here, with what waits for
/// review in other projects below.
fn review_empty(r: &ReviewView) -> Vec<Line<'static>> {
    if r.loading {
        return vec![Line::from("reading links to review…")];
    }
    let mut out = vec![Line::from("Nothing to review.")];
    for l in r.elsewhere_lines() {
        out.push(Line::from(""));
        out.push(Line::from(l));
    }
    out
}

/// The links to review, grouped by the target that changed; the unreviewed ones last. Below
/// them `others`, what waits for review in other projects.
fn draw_review_rows(f: &mut Frame, app: &App, r: &ReviewView, area: Rect, others: Vec<String>) {
    let dim = Style::new().fg(Color::DarkGray);
    let n = r.links.len();
    let title = if r.loading && r.links.is_empty() {
        " Review ".to_string()
    } else {
        format!(" {n} link{} to review ", if n == 1 { "" } else { "s" })
    };
    let active = r.pane == RevPane::List && matches!(app.mode, Mode::Browse);
    let b = block(title, active);
    if r.rows.is_empty() {
        // What waits in other projects is said once, beside it (`review_empty`).
        let text = if r.loading {
            "reading links to review…"
        } else {
            "Nothing to review."
        };
        f.render_widget(Paragraph::new(text).style(dim).block(b), area);
        return;
    }
    // Below the rows, what waits for review in other projects, wrapped, as long as the
    // rows keep most of the pane.
    let list = below_rows(f, others, r.rows.len(), b.inner(area));
    let height = (list.height as usize).max(1);
    // The rows in sight stay where they are until the selected one comes to their edge, so
    // that one more is always seen on each side.
    let edge = usize::from(height > 2);
    let last = r.rows.len().saturating_sub(height);
    let first = (r.first.get())
        .max((r.sel + edge + 1).saturating_sub(height))
        .min(r.sel.saturating_sub(edge))
        .min(last);
    r.first.set(first);
    let seen = first..(first + height).min(r.rows.len());
    let links = |rows: &[review::Row]| {
        (rows.iter())
            .filter(|k| matches!(k, review::Row::Link(_)))
            .count()
    };
    let place = (seen.len() < r.rows.len()).then(|| {
        let at = links(&r.rows[..=r.sel]);
        match (links(&r.rows[seen.end..]), links(&r.rows[..first])) {
            (0, above) => format!(" {at} of {n}  ▲ {above} more "),
            (below, _) => format!(" {at} of {n}  ▼ {below} more "),
        }
    });
    f.render_widget(bottom_sign(b, place), area);
    let width = list.width.saturating_sub(2) as usize;
    let rows: Vec<ListItem> = (r.rows[seen].iter())
        .map(|kind| match kind {
            review::Row::Group { label, count } => ListItem::new(row(
                vec![Span::styled(
                    label.clone(),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                )],
                vec![Span::styled(count.to_string(), dim)],
                width,
            )),
            review::Row::Link(i) => ListItem::new(link_row(&r.links[*i], width)),
        })
        .collect();
    let shown = List::new(rows)
        .highlight_style(if active {
            highlight()
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        })
        // Not by its weight alone: which link the panes show.
        .highlight_symbol("▶ ");
    let mut state = ListState::default().with_selected(Some(r.sel - first));
    f.render_stateful_widget(shown, list, &mut state);
    app.hits.borrow_mut().left = Some((list, first));
}

/// A link's row: the item it is written in, an unreviewed one's target (its group does not
/// name it), the title; its type at the right edge where the title leaves room for it.
fn link_row(l: &tyr_core::api::review::ReviewLink, width: usize) -> Line<'static> {
    let dim = Style::new().fg(Color::DarkGray);
    let mut left = vec![Span::styled(review::name(&l.item), Style::new().fg(ACCENT))];
    if l.state != "suspect" {
        left.push(Span::styled(" → ", dim));
        left.push(Span::raw(review::name(&l.target)));
    }
    left.push(Span::raw(format!(" {}", l.item.title)));
    let fits = chars(&left) + 1 + Span::raw(&l.link_type).width() <= width;
    let right = match fits {
        true => vec![Span::styled(
            l.link_type.clone(),
            Style::new().fg(Color::Magenta),
        )],
        false => Vec::new(),
    };
    row(left, right, width)
}

/// Lines drawn, and the web links in them by their row before wrapping.
type Judged = (Vec<Line<'static>>, Vec<(usize, String)>);

/// The item the selected link is written in, the one that claims to refine, satisfy or
/// verify its target: as the item pane shows it, its text below unless that is its title,
/// and the code below its comment in a source file. Wrapped to `width`; the web links go by
/// the wrapped rows.
fn judged_lines(
    app: &App,
    r: &ReviewView,
    l: &tyr_core::api::review::ReviewLink,
    width: u16,
) -> Judged {
    let dim = Style::new().fg(Color::DarkGray);
    let Some(i) = app.focus.filter(|i| app.ws.item_ref(*i).id == l.item.id) else {
        return Default::default();
    };
    let it = app.ws.item_ref(i);
    let (mut lines, links) = item_lines_for(app, i, true);
    // The title stands above already: a text that is the title alone, or starts with it.
    let mut text = text_lines(app, i, width.max(1)).0;
    if (text.first()).is_some_and(|t| t.to_string().trim() == it.title.trim()) {
        text.remove(0);
    }
    if it.data.trim() != it.title.trim() && text.iter().any(|t| t.width() > 0) {
        if text[0].width() > 0 {
            lines.push(Line::raw(""));
        }
        lines.extend(text);
    }
    if let Some(c) = r.beside.as_ref().and_then(|b| b.code.as_ref()) {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!("Below the comment ({}:{}):", it.file, c.line),
            dim,
        ));
        lines.extend((c.lines.iter()).map(|t| Line::raw(format!("  {t}"))));
        if c.more > 0 {
            let s = if c.more == 1 { "" } else { "s" };
            lines.push(Line::styled(
                format!("  … {} more line{s} (2: the whole file)", c.more),
                dim,
            ));
        }
    }
    let mut rows = Vec::new();
    let mut at = Vec::new();
    for (k, line) in lines.into_iter().enumerate() {
        let wrapped = wrap_line(line, width as usize);
        for (_, url) in links.iter().filter(|(n, _)| *n == k) {
            at.extend((rows.len()..rows.len() + wrapped.len()).map(|n| (n, url.clone())));
        }
        rows.extend(wrapped);
    }
    (rows, at)
}

fn draw_review_item(
    f: &mut Frame,
    app: &App,
    r: &ReviewView,
    l: &tyr_core::api::review::ReviewLink,
    area: Rect,
    (rows, links): Judged,
) {
    let title = Line::from(vec![
        Span::raw(format!(" {}  ", review::name(&l.item))),
        Span::styled(
            format!("{} → ", l.link_type),
            Style::new().fg(Color::DarkGray),
        ),
        Span::raw(format!("{} ", review::name(&l.target))),
    ]);
    let b = block(title, r.pane == RevPane::Item);
    let inner = b.inner(area);
    r.item_max
        .set((rows.len() as u16).saturating_sub(inner.height));
    let top = r.item_scroll.min(r.item_max.get());
    let mut hits = app.hits.borrow_mut();
    hits.text = Some(inner);
    for (n, url) in links {
        if (top as usize..(top + inner.height) as usize).contains(&n) {
            let y = inner.y + n as u16 - top;
            hits.links
                .push((Rect::new(inner.x, y, inner.width, 1), url));
        }
    }
    drop(hits);
    let keys = match r.pane {
        RevPane::Item => "",
        _ => " (tab)",
    };
    cut_off(f, rows, b, area, top, keys);
}

/// The selected link's target, in the parts the core gives ([`tyr_core::api::review::card`]),
/// wrapped to `width`. Without a comparison, under a note saying why.
fn target_lines(
    app: &App,
    r: &ReviewView,
    l: &tyr_core::api::review::ReviewLink,
    width: u16,
) -> Vec<Line<'static>> {
    use tyr_core::api::review::card::{self, Part};
    let compared = (r.diff.as_ref()).and_then(|d| d.result.as_ref()?.items.first());
    if r.diff.is_some() && compared.is_none() {
        // Still compared, or in neither version.
        return r
            .diff
            .as_ref()
            .map_or(vec![], |d| diff::lines(d, width).lines);
    }
    let mut out = Vec::new();
    if compared.is_none() {
        out.push(diff::typed_title(&l.target));
        out.push(not_compared(r));
    }
    let Some(t) = app.by_id(&l.target.id) else {
        return wrapped(out, width);
    };
    let it = app.ws.item_ref(t);
    let snap = app.ws.snapshot();
    let world = snap.world();
    let model = &world.member(t.project).unwrap_or(world.own()).project.model;
    // Its key is in the pane's title.
    let key = tyr_core::graph::key_in(model, it);
    let is_key = |k: &str, v: &serde_json::Value| {
        let def = model.item_type(&it.item_type).and_then(|d| d.field(k));
        def.is_some_and(|f| f.unique) && Some(value_text(v)) == key
    };
    // Beside a diff, names and values as it writes them.
    let shown = app.rendered && compared.is_none();
    let named: Vec<_> = (it.fields.iter()).filter(|(k, v)| !is_key(k, v)).collect();
    let fields: Vec<card::Field> = (named.iter())
        .map(|(k, v)| card::Field {
            name: k,
            long: tyr_core::diff::is_long(None, Some(&value_text(v))),
            counts: tyr_core::api::review::counts(model, &it.item_type, k),
            derived: (model.item_type(&it.item_type).and_then(|d| d.field(k)))
                .is_some_and(|f| f.derive.is_some()),
        })
        .collect();
    let changed: Vec<&str> = compared.map_or(vec![], |d| {
        d.fields.iter().map(|f| f.name.as_str()).collect()
    });
    let none = review::Beside::default();
    let beside = r.beside.as_ref().unwrap_or(&none);
    let types: Vec<&str> = beside.types.iter().map(String::as_str).collect();
    let name = review::name(&l.target);
    let target = card::Target {
        name: &name,
        changed: compared.map(|d| card::Changed {
            text: d.text.is_some(),
            fields: &changed,
        }),
        text: !it.data.trim().is_empty(),
        fields: &fields,
        others: &types,
    };
    for part in card::parts(&target, &l.link_type) {
        if !out.is_empty() {
            out.push(Line::raw(""));
        }
        match part {
            // First, so that the rows of its changes are those of the pane (`n` `N`).
            Part::Changed => {
                if let Some(d) = &r.diff {
                    out.extend(diff::lines(d, width).lines);
                }
            }
            Part::Now {
                heading,
                text,
                fields: these,
            } => {
                out.push(diff::heading(heading));
                if text {
                    if r.diff.as_ref().is_some_and(|d| d.ignore_whitespace) {
                        out.push(Line::styled(
                            "  (its whitespace may have changed: z w)",
                            Style::new().fg(Color::Yellow),
                        ));
                    }
                    let room = width.saturating_sub(2).max(1);
                    out.extend(text_lines(app, t, room).0.into_iter().map(indented));
                    if !these.is_empty() {
                        out.push(Line::raw(""));
                    }
                }
                for k in these {
                    let (name, value) = named[k];
                    let f = &fields[k];
                    let field = FieldNow {
                        name,
                        value,
                        long: f.long,
                        counts: f.counts,
                        shown,
                        rendered: app.rendered,
                    };
                    field.lines(model, &it.item_type, width, &mut out);
                }
            }
            Part::Others {
                heading,
                links,
                more,
            } => {
                out.push(diff::heading(&heading));
                let rows: Vec<_> = (links.iter())
                    .filter_map(|k| Some(&beside.others.iter().find(|(n, _)| n == k)?.1))
                    .collect();
                other_lines(&rows, width, &mut out);
                if let Some(more) = more {
                    out.push(Line::raw(format!("  {more}")));
                }
            }
        }
    }
    wrapped(out, width)
}

fn wrapped(lines: Vec<Line<'static>>, width: u16) -> Vec<Line<'static>> {
    (lines.into_iter())
        .flat_map(|line| wrap_line(line, width as usize))
        .collect()
}

fn indented(mut line: Line<'static>) -> Line<'static> {
    line.spans.insert(0, Span::raw("  "));
    line
}

/// Why the target is shown as it is now, and not what changed in it.
fn not_compared(r: &ReviewView) -> Line<'static> {
    let warn = Style::new().fg(Color::Yellow);
    match r.no_diff_reason() {
        _ if r.version_pending => Line::styled(
            "finding the version reviewed…",
            Style::new().fg(Color::DarkGray),
        ),
        _ if r.version_error.is_some() => Line::styled(
            format!(
                "cannot find the version reviewed: {}",
                r.version_error.as_deref().unwrap_or_default()
            ),
            warn,
        ),
        why => Line::styled(
            match &r.diff_error {
                Some(e) => format!("cannot show what changed: {e}"),
                None => why.unwrap_or_default().to_string(),
            },
            warn,
        ),
    }
}

/// A field of the target as it is now.
struct FieldNow<'a> {
    name: &'a str,
    value: &'a serde_json::Value,
    long: bool,
    counts: bool,
    /// Its name and value in the model's plain words.
    shown: bool,
    /// Markdown rendered.
    rendered: bool,
}

impl FieldNow<'_> {
    /// Its value whole, a long one below its name; one that is no part of a review says so.
    fn lines(
        &self,
        model: &tyr_core::model::Model,
        item_type: &str,
        width: u16,
        out: &mut Vec<Line<'static>>,
    ) {
        use tyr_core::model::{FieldKind, WebLink};
        let faint = Style::new().fg(Color::DarkGray);
        let def = (model.item_type(item_type)).and_then(|d| d.field(self.name));
        let name = match self.shown {
            true => model.field_name(item_type, self.name).into_owned(),
            false => self.name.to_string(),
        };
        // A derived value is computed, never set (ADR 0026).
        let sign = match def.is_some_and(|d| d.derive.is_some()) {
            true => " =",
            false => ":",
        };
        let text = match WebLink::from_json(self.value) {
            Some(l) if l.title != l.url => format!("{} ({})", l.title, l.url),
            _ if self.shown => model.value_shown(item_type, self.name, self.value),
            _ => value_text(self.value),
        };
        let mut spans = vec![Span::styled(format!("  {name}{sign} "), faint)];
        if !self.long {
            spans.push(Span::raw(text.clone()));
        }
        if !self.counts {
            let sep = if self.long { "" } else { " " };
            let said = tyr_core::api::review::NOT_COUNTED;
            spans.push(Span::styled(format!("{sep}({said})"), faint));
        }
        out.push(Line::from(spans));
        if !self.long {
            return;
        }
        let markdown = self.rendered && def.is_some_and(|d| matches!(d.kind, FieldKind::Markdown));
        let room = (width as usize).saturating_sub(4).max(1);
        let lines = match markdown {
            true => super::super::markdown::render(&text, room),
            false => text.lines().map(|l| Line::raw(l.to_string())).collect(),
        };
        out.extend(lines.into_iter().map(|l| indented(indented(l))));
    }
}

/// The other links to the target, a row each: `verifies ← ab12cd34  Title`, their states in a
/// column behind the longest title. The end of a row is free for more about the link.
fn other_lines(rows: &[&review::Other], width: u16, out: &mut Vec<Line<'static>>) {
    let faint = Style::new().fg(Color::DarkGray);
    let count = |s: &str| Span::raw(s).width();
    // `{:<n$}` counts characters, not the columns they take.
    let padded = |s: &str, to: usize| format!("{s}{}", " ".repeat(to.saturating_sub(count(s))));
    let types = rows.iter().map(|o| count(&o.link_type)).max().unwrap_or(0);
    let names = rows.iter().map(|o| count(&o.name)).max().unwrap_or(0);
    let state = rows.iter().map(|o| count(o.state)).max().unwrap_or(0);
    let title = rows.iter().map(|o| count(&o.title)).max().unwrap_or(0);
    // Two spaces, the arrow with one on each side, and two before title and state.
    let taken = 2 + types + 3 + names + 2 + 2 + state;
    let title = title.min((width as usize).saturating_sub(taken).max(8));
    for o in rows {
        let shown = match count(&o.title) > title {
            true => cut(&o.title, title),
            false => o.title.clone(),
        };
        let style = match o.state {
            "suspect" => Style::new().fg(Color::Yellow),
            _ => faint,
        };
        out.push(Line::from(vec![
            Span::styled(format!("  {} ← ", padded(&o.link_type, types)), faint),
            Span::styled(
                format!("{}  ", padded(&o.name, names)),
                Style::new().fg(ACCENT),
            ),
            Span::raw(format!("{}  ", padded(&shown, title))),
            Span::styled(o.state, style),
        ]));
    }
}

/// The selected link's target, with what is compared and how in its title.
fn draw_review_target(
    f: &mut Frame,
    app: &App,
    r: &ReviewView,
    l: &tyr_core::api::review::ReviewLink,
    area: Rect,
    lines: Vec<Line<'static>>,
) {
    let active = r.pane == RevPane::Diff;
    let inner = block("", active).inner(area);
    let name = review::name(&l.target);
    let title = match &r.diff {
        Some(d) => {
            let since = (l.reviewed_version.as_ref())
                .map(|c| c.id[..c.id.len().min(8)].to_string())
                .unwrap_or_default();
            let heads = [
                (
                    format!(" {name} since {since}, the reviewed version  "),
                    true,
                ),
                (format!(" {name} since {since}  "), true),
                (format!(" {name} since {since}  "), false),
                (format!(" {name}  "), false),
            ];
            diff_title(d, &heads, inner.width)
        }
        None => Line::from(vec![
            Span::raw(format!(" {name}  ")),
            Span::styled(
                format!("{} (v) ", if app.rendered { "rendered" } else { "plain" }),
                Style::new().fg(Color::DarkGray),
            ),
        ]),
    };
    let max = (lines.len() as u16).saturating_sub(inner.height);
    let scroll = match &r.diff {
        Some(d) => {
            d.seen.set((inner.width, max));
            d.scroll
        }
        None => {
            r.target_max.set(max);
            r.target_scroll
        }
    };
    app.hits.borrow_mut().diff = Some(inner);
    cut_off(f, lines, block(title, active), area, scroll, " (PgDn)");
}
