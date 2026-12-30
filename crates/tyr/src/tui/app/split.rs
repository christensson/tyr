//! The focused item split in two (`space` `S`, ADR 0064): what goes to the new one, its title
//! and fields, which part each link is about, and both items before they are written. The
//! answers, the texts and the words are the core's [`Form`], which the web UI holds too.

use super::many::{Look, Tone};
use super::*;
use std::rc::Rc;
use tyr_core::api::split::form::{self, Form};
use tyr_core::api::split::pieces::Answer;
use tyr_core::model::FieldDef;

/// A split being answered.
#[derive(Debug, Clone)]
pub struct Splitting {
    pub form: Form,
    /// The fields asked for: the key, and what the type requires and the item does not give.
    pub asked: Vec<FieldDef>,
    pub step: Step,
    /// The piece or link selected in a list.
    pub at: usize,
    /// With one item per piece, the box selected of a link: 0 the item, then the new ones.
    pub part: usize,
    /// The question of [`Step::Title`] and [`Step::Field`], and the page of [`Step::Look`].
    pub prompt: Option<Prompt>,
    /// Why the last answer or the write was refused.
    pub error: Option<String>,
    /// Escape was pressed once with something answered.
    pub leaving: bool,
    /// Your editor's files, of what the item keeps and of the new text.
    kept: [Option<PathBuf>; 2],
    /// Those of the texts of one item per piece, by piece; of none, once the text is another.
    ones: Vec<(Option<usize>, PathBuf)>,
    /// How far what is below or beside the list is scrolled, and can be.
    pub scroll: u16,
    pub max: Rc<std::cell::Cell<u16>>,
}

/// What is asked now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Text,
    Title,
    /// With one item per piece, of the new item of that piece.
    TitleOf(usize),
    Field(usize),
    Links,
    Look,
}

/// One of the two texts, to be written in your editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitText {
    pub name: String,
    pub start: String,
    pub kept: Option<PathBuf>,
    /// The new one's, not what the item keeps.
    pub new: bool,
    /// That of this piece, where each gets an item.
    pub one: Option<usize>,
}

impl Splitting {
    fn steps(&self) -> Vec<Step> {
        let mut all = vec![Step::Text];
        match self.form.each {
            true => all.extend(self.form.ones().into_iter().map(Step::TitleOf)),
            false => all.push(Step::Title),
        }
        all.extend((0..self.asked.len()).map(Step::Field));
        if !self.links().is_empty() {
            all.push(Step::Links);
        }
        all.push(Step::Look);
        all
    }

    /// `(2/5)`.
    pub fn count(&self) -> String {
        let all = self.steps();
        let at = all.iter().position(|s| *s == self.step).unwrap_or(0);
        format!("({}/{})", at + 1, all.len())
    }

    /// What the new item is called by now.
    pub fn new_name(&self) -> String {
        let key = self.asked.iter().find(|f| f.unique);
        let key = key.and_then(|f| self.form.fields.get(&f.name));
        key.filter(|k| !k.is_empty())
            .cloned()
            .unwrap_or_else(|| "the new one".into())
    }

    /// The links asked about, by their place in the form.
    pub fn links(&self) -> Vec<usize> {
        let all = 0..self.form.links.len();
        all.filter(|k| self.form.asks(*k)).collect()
    }

    /// The rows of the list, each by its place in the form.
    fn rows(&self) -> Vec<usize> {
        match self.step {
            Step::Links => self.links(),
            _ => (0..self.form.given.len()).collect(),
        }
    }

    /// Select the row `by` rows on, at most the last one.
    fn go(&mut self, by: isize) {
        let rows = self.rows();
        let now = rows.iter().position(|k| *k >= self.at).unwrap_or(0);
        let last = rows.len().saturating_sub(1);
        self.at = rows
            .get(now.saturating_add_signed(by).min(last))
            .copied()
            .unwrap_or(0);
    }

    /// What is typed or chosen in the question that is open.
    fn typed(&self) -> Option<String> {
        match &self.prompt {
            Some(Prompt::Input(i)) => Some(i.value.trim().to_string()),
            Some(Prompt::Pick(p)) => p.answer(),
            _ => None,
        }
    }

    /// Tick the box selected of the link, or take the tick away.
    fn tick(&mut self, part: usize) {
        let ones = self.form.ones();
        if part > ones.len() {
            return;
        }
        self.part = part;
        let one = part.checked_sub(1).map(|n| ones[n]);
        let is = self.form.is_about(self.at, one);
        self.form.about(self.at, one, !is);
    }

    /// A key on the boxes of a link; whether it was one.
    fn box_key(&mut self, code: KeyCode) -> bool {
        let last = self.form.ones().len();
        match code {
            KeyCode::Left | KeyCode::Char('h') => self.part = self.part.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => self.part = (self.part + 1).min(last),
            KeyCode::Char(' ') => self.tick(self.part),
            KeyCode::Char('s') => self.tick(0),
            KeyCode::Char('a') => self.form.about_all(self.at),
            KeyCode::Char(c @ '0'..='9') => self.tick(c as usize - '0' as usize),
            KeyCode::Char('n' | 'b') => {
                self.error =
                    Some("tick each part it is about: ← → and space, or its number".into());
            }
            _ => return false,
        }
        true
    }

    /// The piece selected, where it gets an item.
    fn one(&self) -> Option<usize> {
        let here = self.step == Step::Text && self.form.ones().contains(&self.at);
        here.then_some(self.at)
    }

    /// Give the row selected the answer, or with none the one after its own.
    fn give(&mut self, answer: Option<Answer>) {
        let next = |now: Option<Answer>| match now {
            None => Answer::Stays,
            Some(Answer::Stays) => Answer::New,
            Some(Answer::New) => Answer::Both,
            Some(Answer::Both) => Answer::Stays,
        };
        let now = match self.step {
            Step::Links => self.form.said(self.at),
            _ => self.form.answers().get(self.at).copied(),
        };
        let answer = answer.unwrap_or_else(|| next(now));
        match self.step {
            Step::Links => {
                if let Some(row) = self.form.links.get_mut(self.at) {
                    *row = Some(answer);
                }
            }
            _ => self.form.give(self.at, answer),
        }
    }

    /// Your editor on one of the texts.
    fn text(&self, new: bool) -> Box<SplitText> {
        if let Some(one) = self.one().filter(|_| new) {
            let of = self.ones.iter().find(|(k, _)| *k == Some(one));
            return Box::new(SplitText {
                name: format!("{} new {}", self.form.name(), one + 1),
                start: format!("{}\n", self.form.takes_of(one).trim_end()),
                kept: of.map(|(_, f)| f.clone()),
                new,
                one: Some(one),
            });
        }
        let (name, text) = match new {
            true => (format!("{} new", self.form.name()), self.form.takes()),
            false => (self.form.name(), self.form.keeps()),
        };
        Box::new(SplitText {
            name,
            start: format!("{}\n", text.trim_end()),
            kept: self.kept[usize::from(new)].clone(),
            new,
            one: None,
        })
    }
}

impl App {
    /// Why the item `f` cannot be split, for its menu.
    pub(super) fn split_blocked(&self, f: ItemRef) -> Option<String> {
        let it = self.ws.item_ref(f);
        if it.obsolete {
            return Some("it is obsolete".into());
        }
        tyr_core::api::split::pieces::pieces(&it.data)
            .is_empty()
            .then(|| "it has no text".into())
    }

    /// `space` `S`: the form of the focused item.
    pub(super) fn start_split(&mut self) {
        let Some(f) = self.focus.filter(|f| f.is_local()) else {
            return;
        };
        let shown = match form::shown(&self.ws, &self.ws.item_ref(f).id) {
            Ok(shown) => shown,
            Err(e) => {
                self.status = format!("error: {}", e.message);
                return;
            }
        };
        let mut s = Splitting {
            asked: self.like_asked(&shown.like),
            form: Form::new(shown),
            step: Step::Text,
            at: 0,
            part: 0,
            prompt: None,
            error: None,
            leaving: false,
            kept: [None, None],
            ones: Vec::new(),
            scroll: 0,
            max: Rc::default(),
        };
        self.split_at(&mut s, Step::Text);
        self.mode = Mode::Split(Box::new(s));
    }

    /// Ask what `step` is about.
    fn split_at(&self, s: &mut Splitting, step: Step) {
        if s.step != step {
            (s.at, s.scroll) = (0, 0);
        }
        s.step = step;
        s.prompt = match step {
            Step::Text | Step::Links => None,
            Step::Title => Some(Prompt::Input(Input {
                title: format!(
                    "Split {} {}: title of the new one",
                    s.form.name(),
                    s.count()
                ),
                hint: "what it requires, in a few words".into(),
                value: s.form.title.clone(),
            })),
            Step::TitleOf(k) => {
                let text = &s.form.shown.text;
                let piece = s
                    .form
                    .pieces()
                    .get(k)
                    .map(|p| form::short(&text[p.range.clone()], 40));
                let n = s.form.ones().iter().position(|o| *o == k).unwrap_or(0) + 1;
                Some(Prompt::Input(Input {
                    title: format!(
                        "Split {} {}: title of new item {n}, “{}”",
                        s.form.name(),
                        s.count(),
                        piece.unwrap_or_default()
                    ),
                    hint: "what it requires, in a few words".into(),
                    value: s.form.title_of(k).to_string(),
                }))
            }
            Step::Field(k) => s.asked.get(k).map(|f| self.split_field(s, f)),
            Step::Look => Some(Prompt::Look(self.split_look(s))),
        };
        if step == Step::Links
            && let rows = s.links()
            && let Some(first) = (rows.iter().find(|k| s.form.said(**k).is_none())).or(rows.first())
        {
            s.at = *first;
        }
    }

    fn split_field(&self, s: &Splitting, f: &FieldDef) -> Prompt {
        let item = &s.form.shown.like.item;
        let at = KeyAt {
            beside: self.ws.resolve(&item.id).ok(),
            ..Default::default()
        };
        let mut p = self.field_prompt(&item.item_type, f, &at);
        let title = format!(
            "Split {} {}: {} of the new one",
            s.form.name(),
            s.count(),
            self.name_shown(f)
        );
        // The others of several take the next free ones.
        let title = match s.form.each && f.unique {
            true => title.replace("of the new one", "of the first new one"),
            false => title,
        };
        let given = s.form.fields.get(&f.name);
        match &mut p {
            Prompt::Input(i) => {
                i.title = title;
                if let Some(v) = given {
                    i.value.clone_from(v);
                }
            }
            Prompt::Pick(p) => {
                p.title = title;
                if let Some(v) = given {
                    p.choose(v);
                }
            }
            Prompt::Look(_) => {}
        }
        p
    }

    /// The fields that still need a value.
    fn split_missing(&self, s: &Splitting) -> Vec<String> {
        (s.asked.iter())
            .filter(|f| f.required && s.form.fields.get(&f.name).is_none_or(String::is_empty))
            .map(|f| self.name_shown(f))
            .collect()
    }

    /// The last page: both items, and how the links are dealt out.
    fn split_look(&self, s: &Splitting) -> Look {
        let (f, l) = (&s.form, s.form.takes_like());
        let (old, new) = (f.name(), s.new_name());
        let text = |lines: &mut Vec<_>, t: &str| {
            lines.extend(t.trim().lines().map(|t| (Tone::Row, t.to_string())));
        };
        let mut lines = vec![(Tone::Main, format!("{old} keeps"))];
        text(&mut lines, &f.keeps());
        if !f.each {
            lines.push((
                Tone::Main,
                format!("{new} {}, after {old}, {}", f.title, l.item.file),
            ));
            text(&mut lines, &f.takes());
        }
        for (n, k) in f.ones().into_iter().enumerate() {
            let title = f.title_of(k);
            let line = match n {
                0 if new == "the new one" => format!("1 {title}, after {old}, {}", l.item.file),
                0 => format!("1 {new} {title}, after {old}, {}", l.item.file),
                _ => format!("{} {title}, after {n}, with the next free key", n + 1),
            };
            lines.push((Tone::Main, line));
            text(&mut lines, &f.takes_of(k));
        }
        // Also one asked for before the item had a value to take.
        let def = self.ws.project().model.item_type(&l.item.item_type);
        let given = (def.iter().flat_map(|d| &d.fields).filter(|a| !a.unique))
            .filter_map(|a| Some((a, f.fields.get(&a.name).filter(|v| !v.is_empty())?)))
            .map(|(a, v)| format!("{} {}", self.name_shown(a), self.values_shown(a, v)));
        let given: Vec<String> = given.collect();
        if !given.is_empty() {
            lines.push((Tone::Row, given.join(", ")));
        }
        let taken = l.taken_words(&|n| f.fields.contains_key(n));
        if !taken.is_empty() {
            lines.push((Tone::Row, format!("as {old}: {taken}")));
        }
        if !l.left_out.is_empty() {
            lines.push((Tone::Row, format!("not taken: {}", l.left_out.join(", "))));
        }
        lines.extend((f.notes().into_iter().chain(f.lacks())).map(|n| (Tone::Warn, n)));
        lines.push((Tone::Main, f.deals(&new)));
        lines.push((Tone::Main, f.comes()));
        lines.extend(f.elsewhere().map(|e| (Tone::Faint, e)));
        let waits = f.waits(&self.split_missing(s));
        let go = waits.is_none().then(|| "split".to_string());
        lines.extend(waits.map(|w| (Tone::Warn, format!("{w}."))));
        let keys = if f.each { "E: text" } else { "e E: texts" };
        Look::new(format!("Split {old} {}", s.count()), lines, go).with_keys(keys)
    }

    pub(super) fn split_key(&mut self, mut s: Box<Splitting>, key: KeyEvent) -> Action {
        self.status.clear();
        let leaving = std::mem::take(&mut s.leaving);
        let steps = s.steps();
        let here = steps.iter().position(|x| *x == s.step).unwrap_or(0);
        if key.code == KeyCode::Esc {
            if !leaving && self.split_typed(&s) {
                s.leaving = true;
                self.mode = Mode::Split(s);
                return Action::None;
            }
            self.status = match self.split_left(&s) {
                Some(kept) => format!("cancelled: nothing written; {kept}"),
                None => "cancelled: nothing written".into(),
            };
            return Action::None;
        }
        if leaving {
            self.mode = Mode::Split(s);
            return Action::None;
        }
        // What changed on disk is read first.
        if !s.form.changed.is_empty() {
            if key.code == KeyCode::Enter {
                s.form.go_on();
                s.error = None;
                self.split_at(&mut s, Step::Text);
            }
            self.mode = Mode::Split(s);
            return Action::None;
        }
        let list = matches!(s.step, Step::Text | Step::Links);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => return self.split_on(s, steps.get(here + 1).copied()),
            // With what is typed or chosen kept for when it is asked again.
            KeyCode::BackTab if here > 0 => {
                s.error = None;
                self.split_at(&mut s, steps[here - 1]);
            }
            KeyCode::Backspace
                if here > 0
                    && match &s.prompt {
                        Some(Prompt::Input(i)) => i.value.is_empty(),
                        Some(Prompt::Pick(p)) => p.input.is_empty(),
                        _ => true,
                    } =>
            {
                s.error = None;
                self.split_at(&mut s, steps[here - 1]);
            }
            KeyCode::Char(c @ ('e' | 'E'))
                if !ctrl && matches!(s.step, Step::Text | Step::Look) =>
            {
                if c == 'e' && s.form.each && s.one().is_none() {
                    s.error = Some(
                        "select the piece whose new item you want to write, in the first question"
                            .into(),
                    );
                    self.mode = Mode::Split(s);
                    return Action::None;
                }
                let text = s.text(c == 'e');
                self.mode = Mode::Split(s);
                return Action::SplitText(text);
            }
            _ if list => {
                s.error = None;
                let boxes = s.step == Step::Links && s.form.each;
                match key.code {
                    code if boxes && s.box_key(code) => {}
                    KeyCode::Char('o') if s.step == Step::Text => {
                        let each = !s.form.each;
                        s.form.set_each(each);
                    }
                    KeyCode::Up | KeyCode::Char('k') => s.go(-1),
                    KeyCode::Down | KeyCode::Char('j') => s.go(1),
                    KeyCode::Home | KeyCode::Char('g') => s.go(isize::MIN),
                    KeyCode::End | KeyCode::Char('G') => s.go(isize::MAX),
                    KeyCode::PageUp => s.scroll = s.scroll.saturating_sub(5),
                    KeyCode::PageDown => s.scroll = (s.scroll + 5).min(s.max.get()),
                    KeyCode::Char('s') => s.give(Some(Answer::Stays)),
                    KeyCode::Char('n') => s.give(Some(Answer::New)),
                    KeyCode::Char('b') => s.give(Some(Answer::Both)),
                    KeyCode::Char(' ') => s.give(None),
                    _ => {}
                }
                if !matches!(key.code, KeyCode::PageUp | KeyCode::PageDown) && s.step == Step::Links
                {
                    s.scroll = 0;
                }
            }
            _ => {
                let was = s.typed();
                match &mut s.prompt {
                    Some(Prompt::Pick(p)) => picker_key(p, key),
                    Some(Prompt::Input(i)) => input_key(&mut i.value, key),
                    Some(Prompt::Look(l)) => l.key(key),
                    None => {}
                }
                // Not what is only offered: a key free now may be taken by then.
                if let (Step::Field(k), now @ Some(_)) = (s.step, s.typed())
                    && now != was
                    && let Some(f) = s.asked.get(k)
                {
                    (s.form.fields).insert(f.name.clone(), now.unwrap_or_default());
                }
            }
        }
        // What is typed is kept as it is typed, whatever comes.
        if let (Step::Title, Some(Prompt::Input(i))) = (s.step, &s.prompt) {
            s.form.title.clone_from(&i.value);
        }
        if let (Step::TitleOf(k), Some(Prompt::Input(i))) = (s.step, &s.prompt)
            && s.form.title_of(k) != i.value
        {
            s.form.set_title_of(k, i.value.clone());
        }
        self.mode = Mode::Split(s);
        Action::None
    }

    /// Enter: what is asked is answered, and `next` comes; on the last page all is written.
    fn split_on(&mut self, mut s: Box<Splitting>, next: Option<Step>) -> Action {
        s.error = None;
        match s.step {
            Step::Text => s.error = s.form.waits_for_text(),
            Step::Title if s.form.title.trim().is_empty() => {
                s.error = Some("Give Title first".into());
            }
            Step::TitleOf(k) if s.form.title_of(k).trim().is_empty() => {
                s.error = Some("Give a title first".into());
            }
            Step::Title | Step::TitleOf(_) => {}
            Step::Field(k) => {
                let answer = s.typed();
                let ty = s.form.shown.like.item.item_type.clone();
                match (answer, s.asked.get(k)) {
                    (Some(a), Some(f)) => match self.check_answer(&ty, f, &a) {
                        Ok(()) => {
                            s.form.fields.insert(f.name.clone(), a);
                        }
                        Err(e) => s.error = Some(format!("{e:#}")),
                    },
                    _ => s.error = Some("choose one first: ↑ ↓ or type".into()),
                }
            }
            Step::Links => s.error = s.form.waits_for_links(),
            Step::Look => {
                s.error = s.form.waits(&self.split_missing(&s));
                if s.error.is_none() {
                    return self.split_write(s);
                }
            }
        }
        if let (None, Some(next)) = (&s.error, next) {
            self.split_at(&mut s, next);
        }
        self.mode = Mode::Split(s);
        Action::None
    }

    fn split_write(&mut self, mut s: Box<Splitting>) -> Action {
        // The operation compares the item and every link answered for with what was shown.
        let seen = Seen::Hash(vec![s.form.shown.like.hash.clone()]);
        let done = self.locked(&seen, |app, _| {
            let args = serde_json::from_value(s.form.args())?;
            let r = tyr_core::api::split::run(&mut app.ws, &args)?;
            app.reload_written()?;
            app.focus_id(&r.new.id, true);
            Ok(r.done())
        });
        match done {
            Ok(done) => {
                for f in s.kept.iter().flatten().chain(s.ones.iter().map(|(_, f)| f)) {
                    let _ = std::fs::remove_file(f);
                }
                let mut said = done.said.clone();
                for n in &done.notes {
                    said.push_str(&format!(" · {n}"));
                }
                if done.to_review > 0 {
                    let links = if done.to_review == 1 { "link" } else { "links" };
                    said.push_str(&format!(" · 5 Review: {} {links}", done.to_review));
                }
                if done.undo.is_some() {
                    said.push_str(" · space U: undo the split");
                }
                self.status = self.after_write(with_findings(said, &done.findings));
            }
            Err(e) => {
                s.error = Some(format!("{e:#}"));
                self.split_follow(&mut s);
                // What would be written is always shown again first.
                self.split_at(&mut s, Step::Look);
                self.mode = Mode::Split(s);
                self.status = self.after_write(String::new());
            }
        }
        Action::None
    }

    /// Take back the last split of the focused item, or the one that made it.
    pub(in crate::tui) fn undo_split(&mut self) {
        let Some(f) = self.focus else { return };
        let of = tyr_core::api::split::undo::of(&self.ws, &self.ws.item_ref(f).id);
        let Some(split) = of else {
            self.status = "no split to undo here: none was made since tyr was started".into();
            return;
        };
        if let Some(why) = split.why {
            self.status = format!("can't be undone any more: {why}");
            return;
        }
        let seen = Seen::NotAsked("written only where each file is as the split left it");
        let done = self.locked(&seen, |app, _| {
            let r = tyr_core::api::split::undo::run(&mut app.ws, &split.args)?;
            app.reload_written()?;
            app.focus_id(&r.item, true);
            Ok(r.said)
        });
        let said = done.unwrap_or_else(|e| format!("{e:#}"));
        self.status = self.after_write(said);
    }

    /// The project was read again: the form follows it, and says what changed under an answer.
    fn split_follow(&self, s: &mut Splitting) {
        match form::shown(&self.ws, &s.form.shown.like.item.id) {
            Ok(now) => {
                if now.text != s.form.shown.text {
                    s.ones.iter_mut().for_each(|(of, _)| *of = None);
                }
                s.form.follow(now);
                let asked = self.like_asked(&s.form.shown.like);
                let was = std::mem::replace(&mut s.asked, asked);
                // The question that is open, wherever it stands among them now.
                if let Step::Field(k) = s.step {
                    let same = |f: &FieldDef| was.get(k).is_some_and(|w| w.name == f.name);
                    s.step = Step::Field(s.asked.iter().position(same).unwrap_or(usize::MAX));
                }
                s.go(0);
                // Asked for anew only where the question changed: what is typed stays.
                let asked = match s.step {
                    Step::Field(k) => k >= s.asked.len(),
                    // Of a piece that is another by now.
                    Step::TitleOf(k) => {
                        let same = matches!(&s.prompt, Some(Prompt::Input(i)) if i.value == s.form.title_of(k));
                        !same || !s.form.ones().contains(&k)
                    }
                    _ => false,
                };
                if asked || s.step == Step::Look {
                    self.split_at(s, Step::Look);
                }
                if s.step == Step::Links && s.links().is_empty() {
                    self.split_at(s, Step::Look);
                }
            }
            Err(e) => s.error = Some(e.message),
        }
    }

    /// [`App::split_follow`] of the form that is open, after a change on disk was read.
    pub(in crate::tui) fn split_changed(&mut self) {
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Split(mut s) => {
                self.split_follow(&mut s);
                self.mode = Mode::Split(s);
            }
            other => self.mode = other,
        }
    }

    /// Whether something would be thrown away.
    fn split_typed(&self, s: &Splitting) -> bool {
        s.form.answered()
    }

    /// The form closes: a text written in your editor is not thrown away, and named.
    fn split_left(&self, s: &Splitting) -> Option<String> {
        let own = [s.form.kept.is_some(), s.form.text.is_some()];
        let mut files = Vec::new();
        for (f, own) in s.kept.iter().zip(own) {
            match f {
                Some(f) if own => files.push(f.display().to_string()),
                Some(f) => drop(std::fs::remove_file(f)),
                None => {}
            }
        }
        for (of, f) in &s.ones {
            let own = of.is_none_or(|k| s.form.own.get(&k).is_some_and(|o| o.text.is_some()));
            match own {
                true => files.push(f.display().to_string()),
                false => drop(std::fs::remove_file(f)),
            }
        }
        (!files.is_empty()).then(|| format!("your text is kept in {}", files.join(" and ")))
    }

    /// What came of a text in your editor.
    pub fn split_text(&mut self, e: &SplitText, t: crate::tui::Typed) -> String {
        let Mode::Split(mut s) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return format!("your text is kept in {}", t.path.display());
        };
        let own = t.text != e.start.trim();
        let said = match &t.failed {
            Some(why) if own => {
                format!("error: {why}; your text is kept in {}", t.path.display())
            }
            Some(why) => {
                if e.kept.is_none() {
                    let _ = std::fs::remove_file(&t.path);
                }
                format!("error: {why}")
            }
            None => {
                let edited = match e.one {
                    Some(k) => {
                        s.form.edit_of(k, t.text);
                        s.ones.retain(|(of, f)| *of != Some(k) && *f != t.path);
                        s.form.own.get(&k).is_some_and(|o| o.text.is_some())
                    }
                    None => {
                        s.form.edit(e.new, t.text);
                        let text = if e.new { &s.form.text } else { &s.form.kept };
                        text.is_some()
                    }
                };
                // Only a text that is somebody's own is opened again: the dealt one is
                // another after the next answer, or a change on disk.
                if !edited {
                    let _ = std::fs::remove_file(&t.path);
                }
                let file = edited.then_some(t.path);
                match e.one {
                    Some(k) => s.ones.extend(file.map(|f| (Some(k), f))),
                    None => s.kept[usize::from(e.new)] = file,
                }
                String::new()
            }
        };
        let step = s.step;
        self.split_at(&mut s, step);
        self.mode = Mode::Split(s);
        said
    }
}
