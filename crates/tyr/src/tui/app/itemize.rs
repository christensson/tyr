//! Items made of a document's text (ADR 0039): choose mode (`V`) in Document, the
//! wizard that makes the items, and turning an item back into text (`space b`).

use super::place::NonItem;
use super::wizard::Stop;
use super::*;
use tyr_core::api::create::prose::{self as itemize, Becomes, FromText, Look, Split};
use tyr_core::api::document::Part;
use tyr_core::markdown::Block;

/// How the answer starts that makes the items, as the last question lists them; what follows
/// says which, so that no others are made.
pub(super) const MAKE: &str = "make:";

/// The answer that takes the keys from the text, which nobody can type.
pub(super) const FROM_TEXT: &str = "\0text";

/// Blocks of the open document's prose chosen to make items of (`V`), within one part of
/// text: a range never passes an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub file: String,
    /// The text part (an index into the document's parts).
    pub part: usize,
    /// The block chosen first and the one the range reaches, by index among the part's
    /// blocks ([`DocView::blocks`]).
    pub anchor: usize,
    pub head: usize,
}

impl Choice {
    /// The chosen blocks, by index among the part's blocks.
    pub fn range(&self) -> std::ops::RangeInclusive<usize> {
        self.anchor.min(self.head)..=self.anchor.max(self.head)
    }
}

/// The chosen text: its part and blocks.
struct Chosen {
    file: String,
    /// The part's first line in the file, its text and that text's hash.
    line: usize,
    text: String,
    hash: String,
    /// The part's index, and the chosen blocks (lines within the part's text).
    part: usize,
    blocks: Vec<Block>,
}

/// One item to make.
struct Planned {
    prose: String,
    line: usize,
    of: itemize::Proposal,
}

/// What the wizard's answers make.
struct Made {
    item_type: String,
    file: String,
    items: Vec<Planned>,
    /// One title for one item without a heading; empty: its first line.
    title: String,
    /// Fields for all items, and per item (by item).
    fields: Vec<String>,
    per_item: Vec<Vec<String>>,
    links: Vec<String>,
    /// Whether the last answer said make (else cancel).
    make: bool,
}

/// What [`App::link_prompt`] knows of the new item: its type, and the document's items, the
/// nearest to its place first; of an item that goes after another, that one's name and
/// upstream links. `may_wait`: the link may be left for later.
pub(super) struct Links<'a> {
    pub item_type: &'a str,
    pub near: &'a [usize],
    pub after: Option<(&'a str, &'a [(String, String)])>,
    pub may_wait: bool,
}

/// The item types `types`, `first` before the others.
pub(super) fn first_type(mut types: Vec<String>, first: Option<String>) -> Vec<String> {
    if let Some(k) = first.and_then(|f| types.iter().position(|t| *t == f)) {
        types[..=k].rotate_right(1);
    }
    types
}

/// The next question, or what the answers make.
enum Walk {
    Ask(Prompt),
    Done(Made),
}

impl App {
    /// The choice, if it is in the open document and still fits it.
    pub fn choice(&self) -> Option<&Choice> {
        let c = self.choice.as_ref()?;
        let d = self.doc.as_ref()?;
        let n = d.blocks(c.part).len();
        (d.doc.file == c.file && c.anchor < n && c.head < n).then_some(c)
    }

    /// The heading chosen, when the choice is one heading alone: a place, not an item.
    pub(in crate::tui) fn chosen_heading(&self) -> Option<NonItem> {
        let c = self.choice().filter(|c| c.anchor == c.head)?;
        let d = self.doc.as_ref()?;
        let Some(Part::Text { line, text }) = d.doc.parts.get(c.part) else {
            return None;
        };
        let at = d.blocks(c.part)[c.head].lines.start;
        (tyr_core::markdown::headings(text).into_iter())
            .find(|(k, _, _)| *k == at)
            .map(|(k, _, text)| NonItem::Heading {
                text,
                line: line + k,
            })
    }

    /// Choose the heading at `line` of the open document alone, as `V` does.
    pub(in crate::tui) fn choose_heading(&mut self, line: usize) {
        let Some(d) = &self.doc else { return };
        let at = d.doc.parts.iter().enumerate().find_map(|(part, p)| {
            let Part::Text { line: first, .. } = p else {
                return None;
            };
            let starts = |b: &Block| first + b.lines.start == line;
            let block = d.blocks(part).iter().position(starts)?;
            Some((part, block))
        });
        self.choice = at.map(|(part, block)| Choice {
            file: d.doc.file.clone(),
            part,
            anchor: block,
            head: block,
        });
    }

    /// Why the open document's text cannot be made items of here, if it cannot.
    fn choose_blocked(&self) -> Option<String> {
        let Some(d) = &self.doc else {
            return Some("no document is open".into());
        };
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            return Some(self.read_only());
        }
        if d.project != 0 {
            let id = self.project_id(d.project).unwrap_or_default();
            return Some(format!("the document {}", self.change_elsewhere(&id)));
        }
        if !d.doc.markdown {
            return Some("only a Markdown document's text is made items of".into());
        }
        if d.items_only {
            return Some("the text is hidden: z i shows it".into());
        }
        None
    }

    /// The prose blocks as last laid out.
    fn laid_blocks(&self) -> Vec<document::LaidBlock> {
        let w = self.doc.as_ref().map_or(80, |d| d.size.get().0 as usize);
        self.doc_laid(w).map(|l| l.blocks).unwrap_or_default()
    }

    /// `V` in Document: choose the block of prose just after the focused item when it is
    /// in view, else the first one in view.
    pub(super) fn start_choosing(&mut self) {
        if let Some(why) = self.choose_blocked() {
            self.status = why;
            return;
        }
        let Some(d) = &self.doc else { return };
        let (w, h) = d.size.get();
        let top = d.scroll;
        let bottom = top + h.max(1) as usize;
        let Some(laid) = self.doc_laid(w as usize) else {
            return;
        };
        if laid.blocks.is_empty() {
            self.status = "no text outside items to choose".into();
            return;
        }
        let after = (self.focus)
            .and_then(|f| laid.items.iter().find(|(r, _, _)| *r == f))
            .filter(|&&(_, s, e)| e >= top && s < bottom)
            .map(|&(_, _, e)| e);
        let at = match after {
            Some(e) => laid.blocks.iter().find(|b| b.rows.0 > e),
            None => None,
        }
        .or_else(|| laid.blocks.iter().find(|b| b.rows.1 >= top))
        .or(laid.blocks.last())
        .copied();
        if let Some(b) = at {
            self.choose_at(b, false);
        }
    }

    /// Choose block `b` alone, or with `extend` the range up to it (within its part).
    fn choose_at(&mut self, b: document::LaidBlock, extend: bool) {
        let file = self
            .doc
            .as_ref()
            .map(|d| d.doc.file.clone())
            .unwrap_or_default();
        let same = self.choice().is_some_and(|c| c.part == b.part);
        match &mut self.choice {
            Some(c) if extend && same => c.head = b.block,
            _ => {
                self.choice = Some(Choice {
                    file,
                    part: b.part,
                    anchor: b.block,
                    head: b.block,
                })
            }
        }
        self.pane = Pane::Doc;
        self.scroll_rows_into_view(b.rows);
        self.say_choice();
    }

    /// While text is chosen the footer says what and the keys: no status over it.
    fn say_choice(&mut self) {
        self.status.clear();
    }

    /// Scroll the document so that rows `rows` are in view.
    fn scroll_rows_into_view(&mut self, rows: (usize, usize)) {
        let Some(d) = &mut self.doc else { return };
        let h = d.size.get().1.max(1) as usize;
        if rows.0 < d.scroll {
            d.scroll = rows.0;
        } else if rows.1 >= d.scroll + h {
            d.scroll = (rows.1 + 1).saturating_sub(h).min(rows.0);
        }
        self.scroll_doc(0);
    }

    /// Keys while text is chosen: true when the key was one of them.
    pub(super) fn choose_key(&mut self, key: KeyEvent) -> bool {
        let Some(c) = self.choice().cloned() else {
            self.choice = None;
            return false;
        };
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let blocks = self.laid_blocks();
        let at = |part: usize, block: usize| {
            (blocks.iter()).position(|b| b.part == part && b.block == block)
        };
        let head = at(c.part, c.head).unwrap_or(0);
        match key.code {
            KeyCode::Esc => {
                self.choice = None;
                self.status = "let go".into();
            }
            KeyCode::Char('c') | KeyCode::Enter => self.start_from_text(),
            KeyCode::Up | KeyCode::Down if shift => {
                self.extend_choice(&blocks, head, key.code == KeyCode::Down)
            }
            KeyCode::Char('K') | KeyCode::Char('J') => {
                self.extend_choice(&blocks, head, key.code == KeyCode::Char('J'))
            }
            KeyCode::Up | KeyCode::Char('k') => match head.checked_sub(1) {
                Some(k) => self.choose_at(blocks[k], false),
                None => self.status = "the first text".into(),
            },
            KeyCode::Down | KeyCode::Char('j') => match blocks.get(head + 1) {
                Some(&b) => self.choose_at(b, false),
                None => self.status = "the last text".into(),
            },
            KeyCode::Char('g') | KeyCode::Home => {
                if let Some(&b) = blocks.first() {
                    self.choose_at(b, false);
                }
            }
            KeyCode::Char('G') | KeyCode::End => {
                if let Some(&b) = blocks.last() {
                    self.choose_at(b, false);
                }
            }
            KeyCode::Char('V') => self.say_choice(),
            _ => return false,
        }
        true
    }

    /// Shift+↑ ↓: the range up to the block before or after its moving end, never past an
    /// item.
    fn extend_choice(&mut self, blocks: &[document::LaidBlock], head: usize, down: bool) {
        let Some(c) = self.choice().cloned() else {
            return;
        };
        let to = match down {
            true => blocks.get(head + 1),
            false => head.checked_sub(1).and_then(|k| blocks.get(k)),
        };
        match to {
            Some(&b) if b.part == c.part => self.choose_at(b, true),
            _ => {
                self.say_choice();
                self.status = format!("{} · the choice stops at an item", self.status);
            }
        }
    }

    /// A click on a block of prose: choose it, or with Shift the range up to it. False when
    /// the row holds no block, or text cannot be chosen here.
    pub(super) fn click_block(&mut self, row: usize, shift: bool) -> bool {
        if self.choose_blocked().is_some() {
            return false;
        }
        let blocks = self.hits.borrow().doc_blocks.clone();
        match blocks.iter().find(|b| (b.rows.0..=b.rows.1).contains(&row)) {
            Some(&b) => {
                self.choose_at(b, shift);
                true
            }
            None => false,
        }
    }

    /// The chosen text, read from the open document.
    fn chosen(&self) -> Result<Chosen> {
        let c = (self.choice()).ok_or_else(|| anyhow::anyhow!("no text is chosen: V chooses"))?;
        let d = self.doc.as_ref().expect("a choice is in the open document");
        let Some(Part::Text { line, text }) = d.doc.parts.get(c.part) else {
            anyhow::bail!("the chosen text is gone: choose it again with V");
        };
        Ok(Chosen {
            file: c.file.clone(),
            line: *line,
            text: text.clone(),
            hash: tyr_core::scan::text_hash(text),
            part: c.part,
            blocks: d.blocks(c.part)[c.range()].to_vec(),
        })
    }

    /// The hash of the text the chosen blocks are in, as the open document shows it.
    pub(super) fn chosen_hash(&self) -> Option<String> {
        self.chosen().ok().map(|c| c.hash)
    }

    /// `c` or Enter while text is chosen: the wizard that makes its items.
    fn start_from_text(&mut self) {
        if let Some(why) = self.choose_blocked() {
            self.status = why;
            return;
        }
        if self.chosen_heading().is_some() {
            self.status =
                "a heading alone is no item: n makes a new item under it, shift+↓ chooses its text too"
                    .into();
            return;
        }
        let w = Wizard::new(WizardKind::FromText, String::new());
        self.advance(w);
    }

    /// The item types the chosen text may become, the likeliest first: the type of the
    /// nearest item above it, else the type most items of the document have, else the
    /// model's order.
    fn types_for_text(&self, ch: &Chosen) -> Vec<String> {
        let p = self.ws.project();
        let types = itemize::types_for(&p.model, &ch.file);
        let above = self
            .item_above(ch.part, |_| true)
            .map(|i| p.items[i].item_type.clone());
        let mut counts: Vec<(String, usize)> = Vec::new();
        for it in p.items.iter().filter(|it| it.file == ch.file) {
            match counts.iter_mut().find(|(t, _)| *t == it.item_type) {
                Some((_, n)) => *n += 1,
                None => counts.push((it.item_type.clone(), 1)),
            }
        }
        let most = counts
            .iter()
            .max_by_key(|(_, n)| *n)
            .map(|(t, _)| t.clone());
        first_type(types, above.or(most))
    }

    /// The nearest item of the open document above part `part` that `like` accepts, by
    /// its index in the project.
    fn item_above(
        &self,
        part: usize,
        like: impl Fn(&tyr_core::scan::Item) -> bool,
    ) -> Option<usize> {
        let d = self.doc.as_ref()?;
        let items = &self.ws.project().items;
        d.doc.parts[..part.min(d.doc.parts.len())]
            .iter()
            .rev()
            .find_map(|p| match p {
                Part::Item { index } if like(&items[*index]) => Some(*index),
                _ => None,
            })
    }

    /// The items of the open document by index, the nearest to part `part` first: those
    /// above it, upwards, then those below.
    fn items_near(&self, part: usize) -> Vec<usize> {
        let Some(d) = &self.doc else {
            return Vec::new();
        };
        let (above, below) = d.doc.parts.split_at(part.min(d.doc.parts.len()));
        let index = |p: &Part| match p {
            Part::Item { index } => Some(*index),
            _ => None,
        };
        (above.iter().rev().filter_map(index))
            .chain(below.iter().filter_map(index))
            .collect()
    }

    /// The question for a link of `rule` of a new item, with nothing chosen, so that no link
    /// is written that nobody meant: first the target of the item it goes after, or of the
    /// nearest one of its type, saying so; else the nearest item it may link to. None when no
    /// item can be its target.
    pub(super) fn link_prompt(
        &self,
        rule: &tyr_core::model::LinkRule,
        of: &Links,
    ) -> Option<Picker> {
        let p = self.ws.project();
        let mut order: Vec<ItemRef> = (0..p.items.len())
            .filter(|&t| rule.allows_to(&p.items[t].item_type))
            .filter(|&t| self.tree.show_obsolete || !p.items[t].obsolete)
            .map(ItemRef::local)
            .collect();
        order.extend(self.external_items(|r| {
            let snap = self.ws.snapshot();
            rule.allows_to(&snap.world().type_name(r, 0))
        }));
        if order.is_empty() {
            return None;
        }
        let offered = |id: &str| self.by_id(id).filter(|t| order.contains(t));
        let beside = match of.after {
            Some((name, links)) => (links.iter())
                .filter(|(l, _)| *l == rule.name)
                .find_map(|(_, to)| Some((offered(to)?, name.to_string()))),
            None => (of.near.iter())
                .find(|&&k| p.items[k].item_type == of.item_type)
                .and_then(|&k| {
                    let l = (p.items[k].links.iter()).find(|l| l.link_type == rule.name)?;
                    Some((offered(&l.target)?, self.name_of(k)))
                }),
        };
        let first = beside.as_ref().map(|(t, _)| *t).or_else(|| {
            let may = |&&k: &&usize| rule.allows_to(&p.items[k].item_type);
            of.near.iter().find(may).map(|&k| ItemRef::local(k))
        });
        if let Some(k) = first.and_then(|t| order.iter().position(|x| *x == t)) {
            order[..=k].rotate_right(1);
        }
        let mut opts: Vec<Opt> = order.into_iter().map(|t| self.item_opt(t)).collect();
        if let Some((_, name)) = &beside {
            opts[0].aside = format!("as {name}");
        }
        if of.may_wait {
            let none = match rule.require_outgoing {
                Some(_) => "no link yet: tyr check reports it",
                None => "no link",
            };
            opts.push(Opt::new(none, ""));
        }
        let mut picker = Picker::new(format!("{} (each item links to)", rule.name), opts);
        picker.typed.by_name = true;
        picker.typed.left_out = (0..p.items.len())
            .filter_map(|t| {
                let (it, r) = (&p.items[t], ItemRef::local(t));
                if !rule.allows_to(&it.item_type) {
                    let why = self.no_link(t, of.item_type);
                    return Some(self.left_out(r, why));
                }
                (it.obsolete && !self.tree.show_obsolete).then(|| self.left_out(r, self.hidden(r)))
            })
            .collect();
        picker.unchosen = true;
        Some(picker)
    }

    /// The wizard's next question, or what its answers make (`WizardKind::FromText`).
    fn walk_from_text(&self, a: &[String]) -> Result<Walk> {
        let ch = self.chosen()?;
        let p = self.ws.project();
        let model = &p.model;
        let mut i = 0;
        // 1. The type, when more than one may be in the file.
        let types = self.types_for_text(&ch);
        if types.is_empty() {
            anyhow::bail!(
                "no item type may be in {} (the model's files and paths)",
                ch.file
            );
        }
        let item_type = if types.len() > 1 {
            if a.len() == i {
                let opts = types
                    .iter()
                    .map(|t| Opt::new(t.clone(), t.clone()))
                    .collect();
                return Ok(Walk::Ask(Prompt::Pick(Picker::new(
                    "Make items of type",
                    opts,
                ))));
            }
            i += 1;
            a[i - 1].clone()
        } else {
            types[0].clone()
        };
        let def = (model.item_type(&item_type))
            .ok_or_else(|| anyhow::anyhow!("unknown type {item_type}"))?;
        let look = Look::new(
            &ch.text,
            &ch.blocks,
            &def.required_words,
            &itemize::is_key_of(def),
        );
        // 2. How to split, when there is a choice.
        let offered = look.splits();
        let split = if offered.len() > 1 {
            if a.len() == i {
                let first = look.first(&offered);
                let mut opts: Vec<Opt> = (offered.iter())
                    .map(|(s, n)| {
                        let items = format!("{n} item{}", crate::render::plural(*n));
                        let beside = itemize::beside_items(&look.rows(*s));
                        let sep = if beside.is_empty() { "" } else { ", " };
                        let label = format!("{}  ({items}{sep}{beside})", s.label());
                        Opt::new(label, format!("{s:?}"))
                    })
                    .collect();
                if let Some(k) = offered.iter().position(|(s, _)| *s == first) {
                    let o = opts.remove(k);
                    opts.insert(0, o);
                }
                return Ok(Walk::Ask(Prompt::Pick(Picker::new("Make", opts))));
            }
            i += 1;
            (Split::ALL.into_iter())
                .find(|s| format!("{s:?}") == a[i - 1])
                .unwrap_or(Split::One)
        } else {
            offered.first().map_or(Split::One, |(s, _)| *s)
        };
        let lines: Vec<&str> = ch.text.lines().collect();
        let rows = look.rows(split);
        let items: Vec<Planned> = itemize::items(&rows)
            .map(|pr| Planned {
                prose: lines[pr.lines.clone()].join("\n"),
                line: ch.line + pr.lines.start,
                of: pr.clone(),
            })
            .collect();
        if items.is_empty() {
            return Err(
                Stop("the chosen text makes no item: choose more with shift+↑↓".into()).into(),
            );
        }
        let n = items.len();
        // 3. A title, for one item whose text starts without a heading.
        let mut title = String::new();
        if n == 1 && !items[0].of.headed {
            if a.len() == i {
                let first: String = items[0].of.title.chars().take(60).collect();
                return Ok(Walk::Ask(Prompt::Input(Input {
                    title: "Title".into(),
                    hint: format!("empty: the first line is the title (\"{first}…\")"),
                    value: String::new(),
                })));
            }
            title = a[i].clone();
            i += 1;
        }
        // 4. The key and the required fields: a choice once for all, with nothing chosen; a
        // unique key once, `#` counting up; any other value per item.
        let mut fields = Vec::new();
        let mut per_item: Vec<Vec<String>> = vec![Vec::new(); n];
        // The key of each item, as the last question lists it and as it is written.
        let mut keys: Vec<String> = vec![String::new(); n];
        let key_field = def.key_field().map(|f| f.name.as_str());
        for f in def.asked_fields() {
            let name = self.name_shown(f);
            let is_key = key_field == Some(f.name.as_str());
            match &f.kind {
                FieldKind::Enum(_) | FieldKind::Bool => {
                    if a.len() == i {
                        let values: Vec<String> = match &f.kind {
                            FieldKind::Enum(v) => v.clone(),
                            _ => vec!["true".into(), "false".into()],
                        };
                        let opts = values.iter().map(|v| self.value_opt(f, v, "")).collect();
                        let title = format!("{name} ({item_type}, all {n})");
                        let mut pk = match f.multiple {
                            true => Picker::checklist(
                                format!("{title}  (space ticks, enter sets)"),
                                opts,
                                &[],
                            ),
                            false => Picker::new(title, opts),
                        };
                        pk.unchosen = !f.multiple;
                        return Ok(Walk::Ask(Prompt::Pick(pk)));
                    }
                    fields.push(format!("{}={}", f.name, a[i]));
                    if a.len() == i + 1 {
                        create::check_field(&self.ws, &item_type, &fields[fields.len() - 1])?;
                    }
                    i += 1;
                }
                _ if f.unique => {
                    let own = match is_key {
                        true => {
                            let taken = itemize::taken_keys(p, &f.name);
                            itemize::from_text(&rows, ch.line, &taken)
                        }
                        false => FromText::None,
                    };
                    // Of several: the numbers of the text first, else counting up.
                    if let (FromText::Keys(own), true) = (&own, n > 1) {
                        if a.len() == i {
                            let opts = vec![
                                Opt::new(itemize::from_text_words(own), FROM_TEXT),
                                Opt::new("counting up", "count"),
                            ];
                            return Ok(Walk::Ask(Prompt::Pick(Picker::new(
                                format!("{name} ({item_type}, all {n})"),
                                opts,
                            ))));
                        }
                        i += 1;
                        if a[i - 1] == FROM_TEXT {
                            keys.clone_from(own);
                            continue;
                        }
                    } else if a.get(i).is_some_and(|x| x == FROM_TEXT) {
                        let FromText::No(why) = own else {
                            anyhow::bail!("the text has no numbers any more");
                        };
                        anyhow::bail!("{why}");
                    }
                    if a.len() == i {
                        let at = KeyAt {
                            file: Some(ch.file.clone()),
                            line: Some(items[0].line),
                            ..Default::default()
                        };
                        let suggested = create::suggest_key(&self.ws, &item_type, &f.name, &at)
                            .unwrap_or_default();
                        let value = match n {
                            1 => match &own {
                                FromText::Keys(own) => own[0].clone(),
                                _ => suggested,
                            },
                            _ => match create::key::number_prefix(&suggested) {
                                Some(pre) => format!("{pre}#"),
                                None => suggested,
                            },
                        };
                        return Ok(Walk::Ask(Prompt::Input(Input {
                            title: match n {
                                1 => format!("{name} ({item_type})"),
                                _ => format!("{name} ({item_type}, all {n}: # counts up)"),
                            },
                            hint: match own {
                                FromText::No(why) => format!("{} · {why}", Self::key_hint(f)),
                                _ => Self::key_hint(f),
                            },
                            value,
                        })));
                    }
                    // Left empty where the model allows it: no key.
                    if a[i].is_empty() && !f.required {
                        i += 1;
                        continue;
                    }
                    match is_key {
                        true => {
                            keys = match a[i].strip_suffix('#') {
                                Some(pre) => {
                                    let next = create::next_free(p, &f.name, pre);
                                    itemize::counted_up(&next, n)
                                }
                                None => vec![a[i].clone(); n],
                            }
                        }
                        false => fields.push(format!("{}={}", f.name, a[i])),
                    }
                    // Answered just now: a taken key is refused at this question.
                    if a.len() == i + 1 {
                        if n > 1 && !a[i].is_empty() && !a[i].ends_with('#') {
                            anyhow::bail!(
                                "each of the {n} items needs its own {}: end it with #, which counts up",
                                f.name
                            );
                        }
                        self.check_answer(&item_type, f, &a[i])?;
                    }
                    i += 1;
                }
                kind => {
                    for (k, it) in items.iter().enumerate() {
                        if a.len() == i {
                            let short: String = it.of.title.chars().take(50).collect();
                            return Ok(Walk::Ask(Prompt::Input(Input {
                                title: match n {
                                    1 => format!("{name} ({item_type})"),
                                    _ => format!("{name}, item {} of {n}: {short}", k + 1),
                                },
                                hint: kind.describe(),
                                value: String::new(),
                            })));
                        }
                        if a[i].is_empty() {
                            anyhow::bail!("field '{}' is required: give it a value", f.name);
                        } else {
                            let given = format!("{}={}", f.name, a[i]);
                            if a.len() == i + 1 {
                                create::check_field(&self.ws, &item_type, &given)?;
                            }
                            per_item[k].push(given);
                        }
                        i += 1;
                    }
                }
            }
        }
        // 5. Each link the type must have, with nothing chosen: what the nearest item of the
        // type links to first, else the nearest item it may link to.
        let mut links = Vec::new();
        let near = self.items_near(ch.part);
        let asked = Links {
            item_type: &item_type,
            near: &near,
            after: None,
            may_wait: false,
        };
        for rule in (model.links.iter())
            .filter(|l| l.require_outgoing.is_some() && l.allows_from(&item_type))
        {
            if a.len() == i {
                let Some(p) = self.link_prompt(rule, &asked) else {
                    return Err(Stop(format!(
                        "a {item_type} needs a {} link, and no item can be its target",
                        rule.name
                    ))
                    .into());
                };
                return Ok(Walk::Ask(Prompt::Pick(p)));
            }
            links.push(format!("{}={}", rule.name, a[i]));
            i += 1;
        }
        // 6. Confirm, the items listed as they will be.
        // What is listed, so that nothing else is made of the same answers later.
        let listed: String = (items.iter().zip(&keys))
            .map(|(it, k)| format!("{k}\n{}\n{}\n", it.line, it.prose))
            .collect();
        let make = format!("{MAKE}{}", tyr_core::scan::text_hash(&listed));
        if a.len() == i {
            let mut opts = vec![Opt::new(
                format!("make {n} item{} in {}", crate::render::plural(n), ch.file),
                make.clone(),
            )];
            let mut k = 0;
            for r in &rows {
                let line = ch.line + r.line;
                let short = |t: &str| -> String { t.chars().take(60).collect() };
                let label = match &r.becomes {
                    Becomes::Item(it) => {
                        let key = &keys[k];
                        k += 1;
                        let shown = if n == 1 && !title.is_empty() {
                            &title
                        } else {
                            &it.title
                        };
                        let said: String = (itemize::differs(key, it.number.as_ref()).iter())
                            .chain(&it.mark)
                            .map(|m| format!("{m}  "))
                            .collect();
                        format!("  {key}  {said}{}  (line {line})", short(shown))
                    }
                    // Why comes before the text: a narrow terminal cuts the row's end.
                    _ => {
                        let said = r.said().unwrap_or_default();
                        format!("      {said}: {}  (line {line})", short(&r.text))
                    }
                };
                opts.push(Opt::new(label, make.clone()));
            }
            opts.push(Opt::new("cancel", "cancel"));
            let beside = itemize::beside_items(&rows);
            let sep = if beside.is_empty() { "" } else { " " };
            return Ok(Walk::Ask(Prompt::Pick(Picker::new(
                format!("Make {n} item{}?{sep}{beside}", crate::render::plural(n)),
                opts,
            ))));
        }
        if a[i].starts_with(MAKE) && a[i] != make {
            anyhow::bail!("what is listed changed since it was read: look at the items again");
        }
        if let Some(name) = key_field {
            for (all, key) in per_item.iter_mut().zip(&keys) {
                if !key.is_empty() {
                    all.push(format!("{name}={key}"));
                }
            }
        }
        Ok(Walk::Done(Made {
            item_type,
            file: ch.file,
            items,
            title,
            fields,
            per_item,
            links,
            make: a[i] == make,
        }))
    }

    /// The wizard's next question (`WizardKind::FromText`).
    pub(super) fn text_items_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        Ok(match self.walk_from_text(&w.answers)? {
            Walk::Ask(p) => Some(p),
            Walk::Done(_) => None,
        })
    }

    /// Make the items the wizard's answers say, in one write: `tyr create` with `prose`.
    pub(super) fn make_from_text(&mut self, w: &Wizard, read: Vec<String>) -> Result<String> {
        let Walk::Done(m) = self.walk_from_text(&w.answers)? else {
            anyhow::bail!("the wizard is not done");
        };
        if !m.make {
            return Ok("cancelled: nothing written".into());
        }
        let one = |k: usize, it: &Planned| CreateArgs {
            prose: Some(it.prose.clone()),
            line: Some(it.line),
            fields: m.fields.iter().chain(&m.per_item[k]).cloned().collect(),
            link: m.links.clone(),
            links_read: w.links_read(&m.links),
            unreviewed: m.items.len() > 1,
            title: (!m.title.is_empty()).then(|| m.title.clone()),
            ..Default::default()
        };
        let mut args = CreateArgs {
            item_type: m.item_type.clone(),
            file: Some(super::place::in_root(&self.ws, &m.file)),
            expected: read.into_iter().next(),
            ..Default::default()
        };
        if m.items.len() == 1 {
            let mut a = one(0, &m.items[0]);
            a.item_type = args.item_type;
            a.file = args.file;
            a.expected = args.expected;
            args = a;
        } else {
            args.items = m
                .items
                .iter()
                .enumerate()
                .map(|(k, it)| one(k, it))
                .collect();
        }
        // The items after the new ones move up: the focus is set again by id.
        let before = self.focus.take();
        let (made, beside) = match create::run_any(&mut self.ws, &args) {
            Ok(create::CreateOutput::One(r)) => (vec![*r], Vec::new()),
            Ok(create::CreateOutput::Many(r)) => (r.created, r.findings),
            Err(e) => {
                self.focus = before;
                return Err(e.into());
            }
        };
        self.choice = None;
        // Written: an error from here on is said beside it, never asked about.
        let read = self.reload_written();
        let names: Vec<String> = (made.iter())
            .map(|r| {
                r.key
                    .clone()
                    .unwrap_or_else(|| tyr_core::scan::short_id(&r.id).to_string())
            })
            .collect();
        let mut findings: Vec<String> = Vec::new();
        for f in (made.iter().flat_map(|r| &r.findings)).chain(&beside) {
            if !findings.contains(f) {
                findings.push(f.clone());
            }
        }
        if let Some(first) = made.first() {
            self.focus_id(&first.id, true);
        }
        for r in &made {
            if let Ok(i) = self.ws.resolve(&r.id) {
                self.made.insert(r.id.clone(), self.ws.item(i).hash());
            }
        }
        // One item's: several wait for a review without a word of it.
        let waits = (made.first()).map_or(String::new(), |r| {
            super::wizard::to_review(r, &mut findings)
        });
        let done = format!("made {} of the text of {}{waits}", names.join(", "), m.file);
        Ok(match read {
            Ok(_) => with_findings(done, &findings),
            Err(e) => format!("{done} · error: {e:#}"),
        })
    }

    /// Why the focused item cannot be turned back into text, if it cannot.
    pub(super) fn turn_back_blocked(&self, f: ItemRef) -> Option<String> {
        if let Some(why) = self.write_blocked() {
            return Some(why);
        }
        let it = self.ws.item_ref(f);
        let markdown =
            (self.ws.project().model.file_type_for(&it.path)).is_some_and(|t| t.is_markdown());
        if !markdown {
            return Some("it is in a source file: its text has no place as prose".into());
        }
        self.linked_from(f)
    }

    /// `space b`: the focused item's tags, fields and links go, its text stays as prose
    /// (`tyr delete ITEM --keep-text`): at once where only its key goes or it is as it was made
    /// here, else when what goes was read ([`delete::look_keeping`]).
    ///
    /// [`delete::look_keeping`]: tyr_core::api::delete::look_keeping
    pub(super) fn turn_back(&mut self) {
        let Some(f) = self.focus else { return };
        if let Some(why) = self.turn_back_blocked(f) {
            self.status = why;
            return;
        }
        let it = self.ws.item_ref(f);
        let (id, hash) = (it.id.clone(), it.hash());
        match self.goes_with_it(&id) {
            Ok(says) if says.is_empty() => {}
            Ok(_) => return self.start(WizardKind::TurnBack),
            Err(e) => {
                self.status = format!("error: {e:#}");
                return;
            }
        }
        let done = self.locked(&Seen::Hash(vec![hash]), |app, read| {
            app.turned_back(&id, read)
        });
        let msg = done.unwrap_or_else(|e| format!("error: {e:#}"));
        self.status = self.after_write(msg);
    }

    /// What goes when the item with this id is turned back into text; an error where it can't be.
    fn goes_with_it(&self, id: &str) -> Result<Vec<String>> {
        let made = self.made.get(id).map(String::as_str);
        let look = tyr_core::api::delete::look_keeping(&self.ws, id, made)?;
        Ok(look.says.into_iter().map(|s| s.text).collect())
    }

    /// The question of [`WizardKind::TurnBack`], on No.
    pub(super) fn turn_back_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let f = (self.origin(w)).ok_or_else(|| anyhow::anyhow!("item not found"))?;
        if let Some(why) = self.turn_back_blocked(ItemRef::local(f)) {
            anyhow::bail!("{why}");
        }
        if !w.answers.is_empty() {
            return Ok(None);
        }
        let says = self.goes_with_it(&w.origin)?;
        let mut p = Picker::new(
            tyr_core::api::delete::TURN_BACK,
            vec![Opt::new("no", "no"), Opt::new("yes", "yes")],
        );
        // Whole at every width: which fields go is what the answer is about.
        let mut line = String::new();
        for word in says.iter().flat_map(|s| s.split(' ')) {
            if !line.is_empty() && line.chars().count() + word.chars().count() > 56 {
                p.headers.push((0, std::mem::take(&mut line)));
            }
            line.push_str(if line.is_empty() { "" } else { " " });
            line.push_str(word);
        }
        p.headers.push((0, line));
        Ok(Some(Prompt::Pick(p)))
    }

    /// Turn the item with this id back into text, as it was `read` (its hash).
    pub(super) fn turned_back(&mut self, id: &str, read: Vec<String>) -> Result<String> {
        let args = tyr_core::api::delete::DeleteArgs {
            shown: None,
            items: vec![id.to_string()],
            expected: read,
            force: false,
            keep_text: true,
        };
        // The item goes: nothing is focused until another is chosen.
        let before = self.focus.take();
        // Nor does the outline show one: its rows are of the items before.
        if let Some(d) = &mut self.doc {
            d.shown = before;
        }
        let r = match tyr_core::api::delete::run(&mut self.ws, &args) {
            Ok(r) => r,
            Err(e) => {
                self.focus = before;
                return Err(e.into());
            }
        };
        self.reload_written()?;
        let note = (r.note.as_ref()).map_or(String::new(), |n| format!(" · {n}"));
        let Some(k) = r.kept.first() else {
            // An item without text goes whole.
            let name = r.deleted.first().map(|d| d.name()).unwrap_or_default();
            return Ok(with_findings(
                format!("deleted {name}: it had no text{note}"),
                &r.findings,
            ));
        };
        // The document stays open where the text is.
        if self.open_doc(0, &k.file)
            && let Some(d) = &mut self.doc
        {
            d.kept = true;
            d.shown = self.focus;
        }
        let heading = match &k.heading {
            Some(h) => format!(" · its heading stays: {h}"),
            None => String::new(),
        };
        Ok(with_findings(
            format!(
                "turned {} back into text: {}:{}{heading}{note}",
                k.item,
                k.file,
                lines(k.line, k.end_line)
            ),
            &r.findings,
        ))
    }
}

/// Lines `a` to `b` as a place: `12-14`, or `12` alone.
fn lines(a: usize, b: usize) -> String {
    if a == b {
        a.to_string()
    } else {
        format!("{a}-{b}")
    }
}
