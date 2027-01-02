//! The items chosen in Search changed together (ADR 0052): `space` with two or more of
//! them, the questions for a field, a link or a place, and what would change ([`Look`]),
//! shown before anything is written.

use std::collections::HashMap;
use std::rc::Rc;

use super::place::{NEW_OPT, OTHER_OPT, PLACE_OPT, same_place};
use super::*;
use tyr_core::api::link::{LinkArgs, LinkManyResult};
use tyr_core::api::moving::{self, MoveArgs};
use tyr_core::api::set::{SetArgs, SetManyResult};
use tyr_core::model::FieldDef;

/// The answer of a [`Look`]: write it.
pub(super) const WRITE: &str = "\u{1}write";

/// The answer that removes a field that takes several values.
const REMOVE: &str = "\u{1}remove";

/// How a line of a [`Look`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// What happens.
    Main,
    /// A change, stepped in.
    Row,
    /// What stays as it is.
    Faint,
    /// What to think of before writing.
    Warn,
}

/// What a change of several items would do, the last question before it is written.
#[derive(Debug, Clone)]
pub struct Look {
    pub title: String,
    pub lines: Vec<(Tone, String)>,
    /// What Enter does (`set 30 items`); none when nothing would change.
    pub go: Option<String>,
    /// The items' hashes as looked at: one changed meanwhile refuses the write.
    expected: Vec<String>,
    /// Where the item to delete was named, and the tag that holds it, as shown.
    named: Vec<String>,
    /// Another key of this page, as its frame says it: `e: text`.
    pub keys: Option<&'static str>,
    /// The hash of the item they get a link to, which counts as reviewed as it was shown.
    target: Option<String>,
    pub scroll: u16,
    /// The last line it can scroll to, written by the drawing.
    pub max: Rc<std::cell::Cell<u16>>,
}

impl Look {
    /// The hashes of the items as they were looked at, and where they were named.
    pub(super) fn of(self, expected: Vec<String>, named: Vec<String>) -> Look {
        Look {
            expected,
            named,
            ..self
        }
    }

    pub(super) fn named(&self) -> &[String] {
        &self.named
    }

    pub(super) fn expected(&self) -> &[String] {
        &self.expected
    }

    /// With the hash of the item that links are to lead to, as it was shown.
    pub(super) fn with_target(self, target: Option<String>) -> Look {
        Look { target, ..self }
    }

    pub(super) fn new(title: String, lines: Vec<(Tone, String)>, go: Option<String>) -> Look {
        Look {
            title,
            lines,
            go,
            expected: Vec::new(),
            named: Vec::new(),
            keys: None,
            target: None,
            scroll: 0,
            max: Rc::default(),
        }
    }

    /// With another key that the page takes.
    pub(super) fn with_keys(self, keys: &'static str) -> Look {
        Look {
            keys: Some(keys),
            ..self
        }
    }

    pub(super) fn answer(&self) -> Option<String> {
        self.go.as_ref().map(|_| WRITE.to_string())
    }

    pub(super) fn key(&mut self, key: KeyEvent) {
        let by: i32 = match key.code {
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') => 1,
            KeyCode::PageUp => -10,
            KeyCode::PageDown => 10,
            KeyCode::Home | KeyCode::Char('g') => -100_000,
            KeyCode::End | KeyCode::Char('G') => 100_000,
            _ => return,
        };
        let max = i32::from(self.max.get());
        self.scroll = (i32::from(self.scroll) + by).clamp(0, max) as u16;
    }
}

/// A field as the chosen items have it.
struct FieldHere<'a> {
    def: &'a FieldDef,
    /// The items whose type has it.
    items: Vec<usize>,
    /// Why it is not offered for several items.
    refused: Option<String>,
}

/// `1 item`, `2 items`.
pub(super) fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// The first of `names`, and how many of `count` are not named.
pub(super) fn some(names: &[String], count: usize) -> String {
    const SHOWN: usize = 3;
    let shown = names.len().min(SHOWN);
    match count - shown {
        0 => names[..shown].join(", "),
        n => format!("{} and {n} more", names[..shown].join(", ")),
    }
}

/// The first line of a value, cut for a list of several.
fn shortened(v: &str) -> String {
    const WIDE: usize = 30;
    let line = crate::render::first_line_of(v);
    match line.chars().count() > WIDE {
        true => format!("{}…", line.chars().take(WIDE - 1).collect::<String>()),
        false => line,
    }
}

/// `2 have it already.`, or nothing for none; `it`: what they have.
fn already(n: usize, it: &str) -> Option<(Tone, String)> {
    match n {
        0 => None,
        1 => Some((Tone::Faint, format!("1 has {it} already."))),
        n => Some((Tone::Faint, format!("{n} have {it} already."))),
    }
}

/// Choose the place `was` among the rows of `p`; nothing when it is not there any more.
pub(super) fn choose_place(p: &mut Picker, was: Option<&place::Spot>) {
    let Some(was) = was else {
        return;
    };
    let row = (p.places.iter().find(|r| same_place(was, &r.spot)))
        .and_then(|r| p.filtered.iter().position(|&i| i == r.option));
    p.unchosen = row.is_none();
    p.selected = row.unwrap_or(p.selected);
}

impl App {
    /// The items chosen in Search, in the order of the matches, when there are several and
    /// Search has the keys.
    pub(in crate::tui) fn chosen_together(&self) -> Option<Vec<usize>> {
        if self.perspective != Perspective::Search
            || (self.pane == Pane::Tree && self.tree.visible)
            || self.search.chosen.len() < 2
        {
            return None;
        }
        Some(self.search.reading().iter().map(|r| r.item).collect())
    }

    /// The actions for the `n` items chosen, and last those of the item in focus alone.
    pub(super) fn open_many_actions(&mut self, n: usize) {
        let blocked =
            (self.ws.access() == tyr_core::api::Access::ReadOnly).then(|| self.read_only());
        let item = |key: char, label: &str| MenuItem {
            on: None,
            key,
            label: label.to_string(),
            blocked: blocked.clone(),
        };
        let mut items = vec![
            item('s', "set a field"),
            item('a', "add a link"),
            item('p', "point links at another item"),
            item('x', "remove a link"),
            item('m', "move"),
        ];
        if let Some(f) = self.focus {
            items.push(MenuItem {
                on: None,
                key: 'i',
                label: format!("only {}, the focused item…", self.ws.summary_ref(f).name()),
                blocked: None,
            });
        }
        self.mode = Mode::Actions(ActionsMenu {
            // Found by a field nobody sees in the matches' columns: said before a change.
            title: format!(
                "{n} chosen items{}",
                tyr_core::query::in_fields_only(self.search.in_fields(true))
            ),
            items,
            selected: 0,
            many: true,
            no: None,
        });
    }

    /// Start `kind` for the items chosen in Search.
    pub(super) fn start_many(&mut self, kind: WizardKind) {
        let Some(chosen) = self.chosen_together() else {
            return;
        };
        let items = &self.ws.project().items;
        if let Some(it) = chosen
            .iter()
            .map(|&i| &items[i])
            .find(|it| it.id.is_empty())
        {
            self.status = format!(
                "the item at {}:{} has no id: `tyr check --fix` gives it one, or let its row go (m)",
                it.file, it.line
            );
            return;
        }
        let ids = self.ids(&chosen);
        let mut w = Wizard::new(kind, String::new());
        w.many = Rc::new(ids);
        self.advance(w);
    }

    /// The items of `w` still there.
    pub(super) fn many(&self, w: &Wizard) -> Vec<usize> {
        let by_id = &self.ws.graph().by_id;
        (w.many.iter())
            .filter_map(|id| by_id.get(id).copied())
            .collect()
    }

    /// The next question of a change of several items; None: write it.
    pub(super) fn many_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        if w.answers.last().is_some_and(|a| a == WRITE) {
            return Ok(None);
        }
        let items = self.many(w);
        if items.is_empty() {
            anyhow::bail!("the chosen items are gone");
        }
        match w.kind {
            WizardKind::SetMany => self.set_many_prompt(w, &items),
            WizardKind::LinkMany => self.link_many_prompt(w, &items),
            WizardKind::Point | WizardKind::PointMany | WizardKind::UnlinkMany => {
                self.links_prompt(w, &items)
            }
            _ => self.move_prompt(w, &items),
        }
        .map(Some)
    }

    /// Open the question before the one `w` asks again, with what was answered.
    pub(super) fn step_back(&self, w: &mut Wizard) {
        let Some(answer) = w.answers.pop() else {
            return;
        };
        if !self.reopen(w, &answer) {
            // Not asked any more, the project being another now.
            w.answers.push(answer);
            return;
        }
        w.error = None;
        // Those are for the questions after the one gone back from.
        w.later.clear();
        w.place = self.wizard_place(w).map(Box::new);
    }

    /// The question `w` is at, opened with `answer` in it.
    /// False when it is not asked any more.
    pub(super) fn reopen(&self, w: &mut Wizard, answer: &str) -> bool {
        let Ok(Some(prompt)) = self.next_prompt(w) else {
            return false;
        };
        self.ask(w, prompt);
        match &mut w.prompt {
            // The numbers of the text can't be the keys any more: the key offered stays.
            Prompt::Input(_) if answer == super::itemize::FROM_TEXT => {}
            Prompt::Input(i) => i.value = answer.to_string(),
            Prompt::Pick(p) if answer == PLACE_OPT => choose_place(p, w.spot.as_ref()),
            Prompt::Pick(p) => p.choose(answer),
            Prompt::Look(_) => {}
        }
        w.place = None;
        true
    }

    /// After `e` the last question is open again: what would change, looked at anew when
    /// the write was refused, else the question whose answer `e` refuses. False when nothing
    /// was answered.
    pub(super) fn ask_many_again(&self, w: &mut Wizard, e: &anyhow::Error) -> bool {
        if !w.has_before() {
            return false;
        }
        let answer = w.answers.pop().unwrap_or_default();
        w.error = Some(format!("{e:#}"));
        if answer != WRITE {
            // The link asked about is gone: which one is open again.
            if self.next_prompt(w).is_err() {
                return self.ask_earlier(w);
            }
            return true;
        }
        // One deleted meanwhile, which the refusal named: the others go on.
        let left = self.many(w);
        if left.len() < w.many.len() {
            w.many = Rc::new(self.ids(&left));
        }
        match self.next_prompt(w) {
            Ok(Some(p)) => self.ask(w, p),
            Ok(None) => {}
            // The items as they are now do not take it.
            Err(e) => {
                w.error = Some(format!("{e:#}"));
                return self.ask_earlier(w);
            }
        }
        true
    }

    /// Open the last question that can still be asked, with what was answered and why it is
    /// asked again; false when there is none.
    fn ask_earlier(&self, w: &mut Wizard) -> bool {
        let why = w.error.take();
        while w.has_before() {
            let answer = w.answers.pop().unwrap_or_default();
            if self.reopen(w, &answer) {
                w.error = why;
                return true;
            }
        }
        false
    }

    /// The fields of the types of `items`, in the model's order.
    fn fields_here(&self, items: &[usize]) -> Vec<FieldHere<'_>> {
        let model = &self.ws.project().model;
        let mut types: Vec<(&str, Vec<usize>)> = Vec::new();
        for &i in items {
            let ty = self.ws.item(i).item_type.as_str();
            match types.iter_mut().find(|(t, _)| *t == ty) {
                Some((_, of)) => of.push(i),
                None => types.push((ty, vec![i])),
            }
        }
        let mut out: Vec<FieldHere> = Vec::new();
        for (ty, of) in &types {
            for def in model.item_type(ty).iter().flat_map(|d| &d.fields) {
                let shown = self.name_shown(def);
                let refused = if let Err(e) = tyr_core::derive::refuse_write(def) {
                    Some(e.message)
                } else if def.unique || def.name == "key" {
                    Some(format!(
                        "{shown} is each item's own: set it for one item at a time"
                    ))
                } else if def.kind.is_long() {
                    Some(format!(
                        "{shown} holds several lines: set it for one item at a time"
                    ))
                } else {
                    None
                };
                let Some(have) = out.iter_mut().find(|f| f.def.name == def.name) else {
                    out.push(FieldHere {
                        def,
                        items: of.clone(),
                        refused,
                    });
                    continue;
                };
                have.items.extend(of);
                let same = have.def.multiple == def.multiple
                    && have.def.kind.describe() == def.kind.describe();
                let differ = (!same).then(|| {
                    format!("the types of the chosen items define {shown} differently: choose items of one type")
                });
                have.refused = have.refused.take().or(refused).or(differ);
            }
        }
        out
    }

    /// The values field `f` has in its items, as written, each with how many have it, most
    /// first; None: not set.
    fn values_now(&self, f: &FieldHere) -> Vec<(Option<String>, usize)> {
        let mut out: Vec<(Option<String>, usize)> = Vec::new();
        let mut at: HashMap<Option<&str>, usize> = HashMap::new();
        for &i in &f.items {
            let raw = (self.ws.item(i).raw_fields.iter())
                .find(|r| r.name == f.def.name)
                .map(|r| r.value.trim());
            let k = *at.entry(raw).or_insert_with(|| {
                out.push((raw.map(str::to_string), 0));
                out.len() - 1
            });
            out[k].1 += 1;
        }
        out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        out
    }

    fn set_many_prompt(&self, w: &Wizard, items: &[usize]) -> Result<Prompt> {
        let all = items.len();
        let fields = self.fields_here(items);
        let Some(name) = w.answers.first() else {
            let (offered, not): (Vec<_>, Vec<_>) =
                fields.into_iter().partition(|f| f.refused.is_none());
            if offered.is_empty() {
                anyhow::bail!("the chosen items have no field that several can be given at once");
            }
            let names: Vec<String> = offered.iter().map(|f| self.name_shown(f.def)).collect();
            let wide = (names.iter().map(|n| n.chars().count()).max())
                .unwrap_or(0)
                .clamp(14, 24);
            let options = (offered.iter().zip(&names))
                .map(|(f, shown)| {
                    let now = self.now_text(f);
                    let label = match f.items.len() {
                        n if n == all => format!("{shown:<wide$} {now}"),
                        n => format!("{shown:<wide$} {n} of {all} items have it: {now}"),
                    };
                    Opt::new(label, f.def.name.clone()).written(shown, &f.def.name)
                })
                .collect();
            let mut p = Picker::new(format!("Set a field of {all} items"), options);
            p.typed.left_out = (not.into_iter())
                .filter_map(|f| {
                    let names = [&f.def.name, &self.name_shown(f.def)].map(|n| n.to_lowercase());
                    Some((names, f.refused?))
                })
                .collect();
            return Ok(Prompt::Pick(p));
        };
        let f = (fields.iter().find(|f| f.def.name == *name))
            .ok_or_else(|| anyhow::anyhow!("no field {name}"))?;
        let n = f.items.len();
        let shown = self.name_shown(f.def);
        let title = format!("{shown} of {}", counted(n, "item"));
        let now = self.values_now(f);
        // Removed only where no type asks for it.
        let model = &self.ws.project().model;
        let required = f.items.iter().any(|&i| {
            let def = model.item_type(&self.ws.item(i).item_type);
            def.and_then(|d| d.field(name)).is_some_and(|d| d.required)
        });
        let removable = !required && now.iter().any(|(v, _)| v.is_some());
        let mut answers = w.answers[1..].iter();
        let mut how = "=";
        if f.def.multiple {
            match answers.next() {
                None => {
                    let mut o = vec![
                        Opt::new("set to…", "="),
                        Opt::new("add…", "+="),
                        Opt::new("take away…", "-="),
                    ];
                    if removable {
                        o.push(Opt::new("remove the field", REMOVE));
                    }
                    return Ok(Prompt::Pick(Picker::new(title, o)));
                }
                Some(h) => how = h,
            }
        }
        if how == REMOVE {
            return self.look_at_set(w, f, all);
        }
        if answers.next().is_some_and(|v| how == "=" || !v.is_empty()) {
            return self.look_at_set(w, f, all);
        }
        if w.answers.len() > 2 {
            anyhow::bail!("give at least one value");
        }
        // How many have each value: of several values, each counted.
        let with = |v: &str| -> usize {
            (now.iter().filter_map(|(raw, n)| Some((raw.as_deref()?, n))))
                .filter(|(raw, _)| match f.def.multiple {
                    true => f
                        .def
                        .values(raw)
                        .is_ok_and(|all| all.iter().any(|x| x == v)),
                    false => *raw == v,
                })
                .map(|(_, n)| n)
                .sum()
        };
        let opt = |v: &str| {
            let mark = match with(v) {
                0 => String::new(),
                k if k == n => "  (all now)".into(),
                k => format!("  ({k} now)"),
            };
            self.value_opt(f.def, v, &mark)
        };
        let title = match how {
            "+=" => format!("Add to {title}"),
            "-=" => format!("Take away from {title}"),
            _ => format!("Set {title}"),
        };
        let pick = |values: &[String]| {
            let mut options: Vec<Opt> = values.iter().map(|v| opt(v)).collect();
            if f.def.multiple {
                let title = format!("{title}  (space ticks)");
                return Prompt::Pick(Picker::checklist(title, options, &[]));
            }
            if removable {
                options.push(Opt::new("(remove the field)", ""));
            }
            // A value nobody gave is never written.
            Prompt::Pick(Picker {
                unchosen: true,
                ..Picker::new(title.clone(), options)
            })
        };
        Ok(match &f.def.kind {
            FieldKind::Enum(values) => pick(values),
            FieldKind::Bool => pick(&["true".to_string(), "false".to_string()]),
            kind => {
                let mut hint = kind.describe();
                if f.def.multiple {
                    hint.push_str(", several separated by commas");
                }
                if removable && how == "=" {
                    hint.push_str("; empty removes the field");
                }
                let same = match now.as_slice() {
                    [(Some(v), _)] if how == "=" => v.clone(),
                    _ => String::new(),
                };
                Prompt::Input(Input {
                    title,
                    hint,
                    value: same,
                })
            }
        })
    }

    /// What the items have of field `f` now, in a few words.
    fn now_text(&self, f: &FieldHere) -> String {
        const SHOWN: usize = 3;
        let now = self.values_now(f);
        let word = |v: &Option<String>| match v {
            Some(v) => shortened(&self.values_shown(f.def, v)),
            None => "not set".to_string(),
        };
        if let [(v, _)] = now.as_slice() {
            return word(v);
        }
        let shown: Vec<String> = (now.iter().take(SHOWN))
            .map(|(v, n)| format!("{} ({n})", word(v)))
            .collect();
        match now.len().saturating_sub(SHOWN) {
            0 => shown.join(", "),
            more => format!("{}, {}", shown.join(", "), counted(more, "more value")),
        }
    }

    /// The arguments of the `set` the answers of `w` describe, for the items that have the
    /// field.
    fn set_many_args(&self, w: &Wizard, items: &[usize], check: bool) -> SetArgs {
        let a = &w.answers;
        let (how, value) = match a.get(1).map(String::as_str) {
            Some(REMOVE) => ("=", ""),
            Some(how @ ("=" | "+=" | "-=")) if a.len() > 2 && a[2] != WRITE => (how, a[2].as_str()),
            Some(v) => ("=", v),
            None => ("=", ""),
        };
        SetArgs {
            items: self.ids(items),
            fields: vec![format!("{}{how}{value}", a[0])],
            check,
            ..Default::default()
        }
    }

    fn ids(&self, items: &[usize]) -> Vec<String> {
        items.iter().map(|&i| self.ws.item(i).id.clone()).collect()
    }

    pub(super) fn hashes(&self, items: &[usize]) -> Vec<String> {
        items.iter().map(|&i| self.ws.item(i).hash()).collect()
    }

    /// What setting field `f` would change.
    fn look_at_set(&self, w: &Wizard, f: &FieldHere, all: usize) -> Result<Prompt> {
        let args = self.set_many_args(w, &f.items, true);
        let r = set::look(&self.ws, &args)?;
        let shown = self.name_shown(f.def);
        let mut lines = vec![match r.items {
            0 => (Tone::Main, "Nothing to change.".to_string()),
            1 => (
                Tone::Main,
                format!("1 item changes in {}.", counted(r.files, "file")),
            ),
            n => {
                let files = counted(r.files, "file");
                (Tone::Main, format!("{n} items change in {files}."))
            }
        }];
        let word = |v: &Option<String>| match v {
            Some(v) => crate::render::first_line_of(&self.values_shown(f.def, v)),
            None => "no value".to_string(),
        };
        for c in &r.changed {
            let new = c
                .new
                .as_ref()
                .map_or("removed".to_string(), |_| word(&c.new));
            let old = word(&c.old);
            let names = some(&c.items, c.count);
            lines.push((Tone::Row, format!("{old} → {new}  {}: {names}", c.count)));
        }
        if r.more > 0 {
            lines.push((Tone::Row, format!("and {}", counted(r.more, "more change"))));
        }
        let arg = args.fields[0].as_str();
        lines.extend(
            match (r.unchanged, arg.starts_with(&format!("{}-=", f.def.name))) {
                (1, true) => Some((Tone::Faint, "1 does not have it.".into())),
                (n, true) if n > 1 => Some((Tone::Faint, format!("{n} do not have it."))),
                (n, _) if arg == format!("{}=", f.def.name) => already(n, "none"),
                (n, _) => already(n, "it"),
            },
        );
        let left = all - f.items.len();
        if left > 0 {
            let have = if left == 1 { "is" } else { "are" };
            lines.push((
                Tone::Faint,
                format!(
                    "{} {have} left out: no field {shown} ({}).",
                    counted(left, "item"),
                    self.types_without(&self.many(w), f)
                ),
            ));
        }
        match r.suspect {
            0 => {}
            1 => lines.push((Tone::Warn, "1 reviewed link turns suspect.".into())),
            n => lines.push((Tone::Warn, format!("{n} reviewed links turn suspect."))),
        }
        // The field makes the items' key.
        if let Some(n) = r.names.as_ref().filter(|n| n.shown > 0) {
            let (refs, files) = (
                counted(n.shown, "reference"),
                counted(n.files.len(), "file"),
            );
            lines.push((
                Tone::Main,
                format!("The keys change: {refs} in {files} rewritten too."),
            ));
        }
        let go = (r.items > 0).then(|| format!("set {}", counted(r.items, "item")));
        let title = format!("Set {shown} of {}", counted(f.items.len(), "item"));
        Ok(Prompt::Look(Look {
            expected: self.hashes(&f.items),
            ..Look::new(title, lines, go)
        }))
    }

    /// The types among `items` without field `f`, each with how many.
    fn types_without(&self, items: &[usize], f: &FieldHere) -> String {
        let mut types: Vec<(&str, usize)> = Vec::new();
        for &i in items {
            let ty = self.ws.item(i).item_type.as_str();
            let def = self.ws.project().model.item_type(ty);
            if def.is_some_and(|d| d.field(&f.def.name).is_some()) {
                continue;
            }
            match types.iter_mut().find(|(t, _)| *t == ty) {
                Some((_, n)) => *n += 1,
                None => types.push((ty, 1)),
            }
        }
        let types: Vec<String> = types.iter().map(|(t, n)| format!("{n} {t}")).collect();
        types.join(", ")
    }

    /// The types of `items`, each once.
    fn types_of(&self, items: &[usize]) -> Vec<&str> {
        let mut types: Vec<&str> = Vec::new();
        for &i in items {
            let ty = self.ws.item(i).item_type.as_str();
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
        types
    }

    /// The link types every item of the types `from` may have to an item of type `to`.
    fn links_together(&self, from: &[&str], to: &str) -> Vec<&str> {
        let model = &self.ws.project().model;
        let mut every = model.links_between(from[0], to);
        for f in &from[1..] {
            let may = model.links_between(f, to);
            every.retain(|l| may.contains(l));
        }
        every
    }

    fn link_many_prompt(&self, w: &Wizard, items: &[usize]) -> Result<Prompt> {
        let model = &self.ws.project().model;
        let all = &self.ws.project().items;
        let from = self.types_of(items);
        let between = |to: &str| self.links_together(&from, to);
        let n = items.len();
        let Some(to) = w.answers.first() else {
            let mut may: HashMap<&str, bool> = HashMap::new();
            let chosen: HashSet<usize> = items.iter().copied().collect();
            let targets: Vec<usize> = (0..all.len())
                .filter(|t| !chosen.contains(t))
                .filter(|&t| {
                    let ty = all[t].item_type.as_str();
                    *may.entry(ty).or_insert_with(|| !between(ty).is_empty())
                })
                .collect();
            let snap = self.ws.snapshot();
            let world = snap.world();
            let external = self.external_items(|r| !between(&world.type_name(r, 0)).is_empty());
            if let ([ty], true) = (from.as_slice(), targets.is_empty() && external.is_empty()) {
                anyhow::bail!("the model allows no links from {ty}");
            }
            let from = from.join(", ");
            if targets.is_empty() && external.is_empty() {
                anyhow::bail!(
                    "no item can take a link from every chosen item ({from}): choose items of one type"
                );
            }
            let why = |i: usize| match chosen.contains(&i) {
                true => format!("{} is one of the chosen items", self.name_of(i)),
                false => self.no_link(i, &from),
            };
            let title = format!("Link {n} items to");
            let mut p = self.item_picker(&title, Some(&targets), &external, &why);
            p.typed.by_name = true;
            return Ok(Prompt::Pick(p));
        };
        let target = self.ws.resolve_any(to)?;
        let to_type = self.ws.snapshot().world().type_name(target, 0);
        let mut types = between(&to_type);
        if types.len() > 1 && w.answers.len() == 1 {
            let default = model.default_link(from[0], &to_type).ok();
            types.sort_by_key(|n| Some(n.to_string()) != default);
            let options = types.iter().map(|n| Opt::new(*n, *n)).collect();
            return Ok(Prompt::Pick(Picker::new("Link type", options)));
        }
        let r = link::look(&self.ws, &self.link_many_args(w, items)?)?;
        let name = self.ws.summary_ref(target).name();
        let mut lines = vec![match r.links {
            0 => (Tone::Main, "Nothing to add.".to_string()),
            1 => (
                Tone::Main,
                format!("1 item gets a link in {}.", counted(r.files, "file")),
            ),
            n => {
                let files = counted(r.files, "file");
                (Tone::Main, format!("{n} items get a link in {files}."))
            }
        }];
        for c in &r.changed {
            let names = some(&c.from, c.count);
            lines.push((
                Tone::Row,
                format!("{} → {}  {}: {names}", c.link_type, c.to, c.count),
            ));
        }
        lines.extend(already(r.unchanged, "it"));
        if r.unreviewed > 0 {
            lines.push((Tone::Faint, "Each new link needs a review.".into()));
        }
        let go = (r.links > 0).then(|| format!("add {}", counted(r.links, "link")));
        Ok(Prompt::Look(Look {
            expected: self.hashes(items),
            target: Some(self.ws.item_ref(target).hash()),
            ..Look::new(format!("Link {} to {name}", counted(n, "item")), lines, go)
        }))
    }

    fn link_many_args(&self, w: &Wizard, items: &[usize]) -> Result<LinkArgs> {
        let to = (w.answers.first()).ok_or_else(|| anyhow::anyhow!("no item is chosen"))?;
        let to_type = (self.ws.snapshot().world()).type_name(self.ws.resolve_any(to)?, 0);
        // Asked for, or the only one every item may use.
        let link_type = match w.answers.get(1).filter(|a| *a != WRITE) {
            Some(asked) => asked.clone(),
            None => (self.links_together(&self.types_of(items), &to_type).first())
                .map(|l| l.to_string())
                .ok_or_else(|| anyhow::anyhow!("no link type goes there from every item"))?,
        };
        Ok(LinkArgs {
            from: self.ids(items),
            query: None,
            link_type: Some(link_type.to_string()),
            to: vec![to.clone()],
            // Nobody reads each pair, nor the one that is left of several.
            unreviewed: true,
            ..Default::default()
        })
    }

    /// The next question of a move of `items`, one or several: a place, another file, a new
    /// one; for several, what would move.
    pub(super) fn move_prompt(&self, w: &Wizard, items: &[usize]) -> Result<Prompt> {
        // The last answer says what is next: another document may be asked for again.
        Ok(match w.answers.last().map(String::as_str) {
            Some(PLACE_OPT) => return self.look_at_move(w, items),
            Some(OTHER_OPT) => {
                // The document chosen before this answer, if one was.
                let shown = w.answers.iter().rev().nth(1).map(String::as_str);
                let shown = shown.unwrap_or(&self.ws.item(items[0]).file);
                Prompt::Pick(self.other_file_picker(items, shown))
            }
            Some(NEW_OPT) => Prompt::Input(Input {
                title: format!("Move {} to a new file", self.moving(items)),
                hint: "its path in the project, such as reqs/lamp.md".into(),
                value: String::new(),
            }),
            Some(file) => {
                self.still_listed(&w.answers)?;
                Prompt::Pick(self.move_picker(items, file)?)
            }
            None => {
                // The document of the first of them, if they all may be there.
                let it = self.ws.item(items[0]);
                let model = &self.ws.project().model;
                let own = items.iter().map(|&i| self.ws.item(i));
                match items.len() == 1 || moving::allowed_in(model, own, &it.path).is_ok() {
                    true => Prompt::Pick(self.move_picker(items, &it.file)?),
                    false => {
                        let p = self.other_file_picker(items, "");
                        if p.counts().1 == 0 {
                            anyhow::bail!(
                                "no document may hold all the chosen items ({}): choose items of one type",
                                self.types_of(items).join(", ")
                            );
                        }
                        Prompt::Pick(p)
                    }
                }
            }
        })
    }

    /// What is moved, for a title: `SW-PED-1`, `5 items`.
    pub(super) fn moving(&self, items: &[usize]) -> String {
        match items {
            [one] => self.name_of(*one),
            many => counted(many.len(), "item"),
        }
    }

    /// `move` of `items` to the place chosen.
    fn move_many_args(&self, w: &Wizard, items: &[usize]) -> Result<MoveArgs> {
        let spot = (w.spot.as_ref()).ok_or_else(|| anyhow::anyhow!("no place is chosen"))?;
        let file = self.goes_to(spot)?;
        let at = spot.args(&self.ws)?;
        Ok(MoveArgs {
            items: self.ids(items),
            query: None,
            before: at.before,
            after: at.after,
            under: at.under,
            first: at.first,
            line: at.line,
            // Found again just now.
            expected_line: None,
            to: Some(file.to_string_lossy().into_owned()),
            expected: Vec::new(),
        })
    }

    fn look_at_move(&self, w: &Wizard, items: &[usize]) -> Result<Prompt> {
        let args = self.move_many_args(w, items)?;
        let file = w.spot.as_ref().map(|s| s.file.clone()).unwrap_or_default();
        let r = moving::look(&self.ws, &args)?;
        let place = w.place.as_ref().map_or("there", |p| &p.text);
        let n = counted(r.items, "item");
        let title = format!("Move {n}");
        if r.unchanged {
            let said = format!("They stand {place} already, in this order.");
            return Ok(Prompt::Look(Look::new(
                title,
                vec![(Tone::Main, said)],
                None,
            )));
        }
        let mut lines = vec![(
            Tone::Main,
            format!("{n} go {place}, in the order of the matches."),
        )];
        let within = r.files == [file.clone()];
        lines.push((
            Tone::Row,
            match within {
                true => format!("in {file}"),
                false => format!("from {} to {file}", some(&r.files, r.files.len())),
            },
        ));
        if !r.files_removed.is_empty() {
            let files = some(&r.files_removed, r.files_removed.len());
            let holds = match r.files_removed.len() {
                1 => "holds nothing else and is removed",
                _ => "hold nothing else and are removed",
            };
            lines.push((Tone::Warn, format!("{files} {holds}.")));
        }
        let names: Vec<String> = items.iter().map(|&i| self.name_of(i)).collect();
        lines.push((Tone::Row, some(&names, names.len())));
        Ok(Prompt::Look(Look {
            expected: self.hashes(items),
            ..Look::new(title, lines, Some(format!("move {n}")))
        }))
    }

    /// Refuse when item `to`, which links are to lead to, is not the one that was shown.
    fn as_shown(&self, to: &str, hash: Option<String>) -> Result<()> {
        let to = self.ws.resolve_any(to)?;
        if hash.is_some_and(|h| h != self.ws.item_ref(to).hash()) {
            let name = self.ws.summary_ref(to).name();
            anyhow::bail!("nothing was changed: {name} changed since it was shown");
        }
        Ok(())
    }

    /// Write what was looked at last, and say so.
    pub(super) fn make_many(&mut self, w: &Wizard, expected: Vec<String>) -> Result<String> {
        let Prompt::Look(look) = &w.prompt else {
            anyhow::bail!("the questions are not all answered");
        };
        let target = look.target.clone();
        let items = self.many(w);
        match w.many.len() - items.len() {
            0 => {}
            1 => anyhow::bail!("nothing was changed: 1 of the items was deleted meanwhile"),
            n => anyhow::bail!("nothing was changed: {n} of the items were deleted meanwhile"),
        }
        match w.kind {
            WizardKind::SetMany => {
                let fields = self.fields_here(&items);
                let f = (fields.iter().find(|f| f.def.name == w.answers[0]))
                    .ok_or_else(|| anyhow::anyhow!("no field {}", w.answers[0]))?;
                let shown = self.name_shown(f.def);
                let args = SetArgs {
                    expected,
                    ..self.set_many_args(w, &f.items, false)
                };
                let r = set::run_many(&mut self.ws, &args)?;
                self.reload_written()?;
                Ok(set_many_said(&shown, &r))
            }
            WizardKind::LinkMany => {
                let args = LinkArgs {
                    expected,
                    ..self.link_many_args(w, &items)?
                };
                self.as_shown(&args.to[0], target)?;
                let r = link::run_link(&mut self.ws, &args)?;
                self.reload_written()?;
                Ok(match r {
                    link::LinkOutput::Many(r) => link_many_said(&r),
                    // The others were deleted meanwhile.
                    link::LinkOutput::One(r) => {
                        with_findings("added 1 link in 1 file".into(), &r.findings)
                    }
                })
            }
            WizardKind::Point | WizardKind::PointMany | WizardKind::UnlinkMany => {
                if let Some(to) = w.answers.get(1).filter(|a| *a != WRITE) {
                    self.as_shown(to, target)?;
                }
                self.make_links(w, &items, expected)
            }
            _ => {
                let args = MoveArgs {
                    expected,
                    ..self.move_many_args(w, &items)?
                };
                let r = moving::run(&mut self.ws, &args)?;
                self.reload_written()?;
                let place = w.place.as_ref().map_or("there", |p| &p.text);
                let n = counted(r.moved.len() + r.more, "item");
                let file = w.spot.as_ref().map(|s| s.file.clone()).unwrap_or_default();
                let mut said = match r.unchanged {
                    true => format!("{n} stand {place} already; nothing written"),
                    false if place.contains(&file) => format!("moved {n} {place}"),
                    false => format!("moved {n} {place} · {file}"),
                };
                if !r.files_removed.is_empty() {
                    said.push_str(&format!(
                        " · removed, now empty: {}",
                        r.files_removed.join(", ")
                    ));
                }
                if !r.files_empty.is_empty() {
                    said.push_str(&format!(" · empty now: {}", r.files_empty.join(", ")));
                }
                Ok(with_findings(said, &r.findings))
            }
        }
    }
}

/// What the check now says besides, a line per code.
pub(super) fn counts(findings: &[tyr_core::api::chosen::CodeCount]) -> Vec<String> {
    (findings.iter())
        .map(|c| match c.count {
            1 => format!("{}[{}]: {}", c.severity, c.code, c.said()),
            n => format!("{}[{}]: {n} now", c.severity, c.code),
        })
        .collect()
}

fn set_many_said(field: &str, r: &SetManyResult) -> String {
    let mut said = format!(
        "set {field} of {} in {}",
        counted(r.items, "item"),
        counted(r.files, "file")
    );
    if r.suspect > 0 {
        said.push_str(&format!(
            " · {} turned suspect",
            counted(r.suspect, "reviewed link")
        ));
    }
    if let Some(n) = &r.names {
        said.push_str(&super::wizard::key_named(n));
    }
    with_still(with_findings(said, &counts(&r.findings)), r.still.as_ref())
}

fn link_many_said(r: &LinkManyResult) -> String {
    let said = format!(
        "added {} in {}",
        counted(r.links, "link"),
        counted(r.files, "file")
    );
    with_findings(said, &counts(&r.findings))
}
