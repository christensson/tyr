//! Moving a chapter (`edit_doc` with `move`, ADR 0053): the arguments as a plan, what the plan
//! does in words and as data ([`ChapterMove`]), and the write.

use std::path::Path;

use super::Workspace;
use super::document::{EditDocArgs, EditDocResult, rel_file, text_place};
use crate::edit::places::{Outline, Place, Stays};
use crate::edit::{ChapterPlan, SectionTo, Side};
use crate::scan::{Item, Project};
use crate::{Result, bail};

/// What moving a chapter does: what goes along, from where, at which level.
#[derive(
    Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChapterMove {
    /// Its heading.
    pub heading: String,
    /// How many items go along.
    pub items: usize,
    /// The headings of its subchapters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chapters: Vec<String>,
    /// The level of its heading there, and before; its other headings change as much.
    pub level: usize,
    pub was_level: usize,
    /// The place it had, and its line there.
    pub was: Place,
    pub was_line: usize,
    /// The items below it that stay behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stays: Option<Stays>,
    /// Items below the new place that then stand under it: it goes next to an item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<String>,
}

/// `1 item`, `2 items`.
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl ChapterMove {
    /// What it does, a line each, before the move or, `done`, after it: lines that say nothing
    /// are left out.
    pub fn lines(&self, done: bool) -> Vec<String> {
        let mut out = Vec::new();
        let with = [(self.items, "item"), (self.chapters.len(), "chapter")];
        let with: Vec<String> = (with.iter())
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| count(*n, what))
            .collect();
        if !with.is_empty() {
            let one = with.len() == 1 && self.items + self.chapters.len() == 1;
            let verb = match (done, one) {
                (true, _) => "went",
                (false, true) => "goes",
                (false, false) => "go",
            };
            let named = match self.chapters.as_slice() {
                [] => String::new(),
                all if all.len() <= 5 => format!(": {}", all.join(", ")),
                all => format!(": {} and {} more", all[..5].join(", "), all.len() - 5),
            };
            out.push(format!("{} {verb} along{named}", with.join(" and ")));
        }
        if self.level != self.was_level {
            let what = match (self.chapters.is_empty(), done) {
                (true, true) => "its heading went",
                (true, false) => "its heading goes",
                (false, true) => "its headings went",
                (false, false) => "its headings go",
            };
            out.push(format!(
                "{what} from level {} to {}",
                self.was_level, self.level
            ));
        }
        if let Some(s) = &self.stays {
            let verb = match (done, s.items) {
                (true, _) => "stayed",
                (false, 1) => "stays",
                (false, _) => "stay",
            };
            let why = match s.level == self.was_level {
                true => "at the chapter's own level".to_string(),
                false => format!("at level {}, above the chapter's", s.level),
            };
            let n = count(s.items, "item");
            out.push(format!("{n} {verb}: {}'s title is {why}", s.item));
        }
        if let Some(first) = self.takes.first() {
            let more = match self.takes.len() - 1 {
                0 => String::new(),
                n => format!(" and {}", count(n, "more item")),
            };
            let stand = match (done, self.takes.len()) {
                (true, 1) => "stands under it now",
                (true, _) => "stand under it now",
                (false, _) => "would then stand under it",
            };
            out.push(format!("{first}{more} {stand}"));
        }
        out
    }
}

/// The arguments of a move, and its plan.
fn plan(ws: &Workspace, args: &EditDocArgs, heading: &str) -> Result<ChapterPlan> {
    if args.replace.is_some() || args.with.is_some() || args.add.is_some() {
        bail!(
            InvalidInput,
            "`move` moves a chapter; give `replace` or `add` in an edit of their own"
        );
    }
    if args.expected.is_some() {
        bail!(
            InvalidInput,
            "`expected` goes with `replace`: the hash of the prose it replaces"
        );
    }
    let Some(file) = &args.file else {
        bail!(InvalidInput, "give the file that holds the chapter to move");
    };
    super::place::check_args(
        args.under.as_deref(),
        false,
        &[
            ("before", args.before.is_some()),
            ("after", args.after.is_some()),
        ],
    )?;
    let (from, rel) = rel_file(ws, file)?;
    let (to, to_rel) = match &args.to {
        Some(t) => rel_file(ws, t)?,
        None => (from.clone(), rel),
    };
    if let Some(t) = &args.to
        && !crate::store::exists(&to)
    {
        crate::edit::new_file_inside(&ws.project().model, &to, Path::new(t))?;
    }
    let beside = |r: &str, side| SectionTo::Heading {
        text: r.to_string(),
        side,
        line: None,
    };
    let mut place = match (&args.before, &args.after, &args.under) {
        (Some(_), Some(_), _) => bail!(InvalidInput, "give `before` or `after`, not both"),
        (_, _, Some(r)) => beside(r, Side::Under),
        (None, None, None) if args.to.is_none() => bail!(
            InvalidInput,
            "say where: `before` or `after` an item or heading, `under` a heading, or `to` a file"
        ),
        (None, None, None) => SectionTo::End,
        (Some(r), None, None) | (None, Some(r), None) => {
            let after = args.after.is_some();
            match ws.resolve_own(r, "move a chapter next to") {
                Ok(i) if ws.item(i).path == to => SectionTo::Item {
                    id: ws.item(i).id.clone(),
                    after,
                },
                Ok(i) => bail!(
                    InvalidInput,
                    "item {} is in {}, not in {to_rel}",
                    ws.item(i).short_id(),
                    ws.item(i).file
                ),
                Err(_) => beside(r, if after { Side::After } else { Side::Before }),
            }
        }
    };
    // `line` tells the chapter to move from others that read the same, else the heading it
    // goes next to.
    let mut own = args.line;
    let several = |o: Outline| {
        let want = heading.trim();
        (o.headings().filter(|h| h.text == want || h.whole == want)).count() > 1
    };
    if let SectionTo::Heading { line, .. } = &mut place
        && !crate::edit::places::outline(&ws.project().model, &from).is_ok_and(several)
    {
        *line = own.take();
    }
    crate::edit::plan_chapter(&ws.project().model, &from, heading, own, &to, &place)
}

/// The two files of `plan` as projects of their own: as they are, and after the move.
struct Files {
    was: Project,
    now: Project,
}

impl Files {
    fn of(ws: &Workspace, plan: &ChapterPlan) -> Files {
        let model = &ws.project().model;
        let (from, to) = (model.rel_path(&plan.from), model.rel_path(&plan.to));
        let read = |from_text: Option<&str>, to_text: Option<&str>| {
            let from = from_text.filter(|_| from != to).map(|t| (from.as_str(), t));
            let to = to_text.map(|t| (to.as_str(), t));
            Project::of_texts(model.clone(), from.into_iter().chain(to))
        };
        Files {
            was: read(Some(&plan.was_from), plan.was_to.as_deref()),
            now: read(plan.now_from.as_deref(), Some(&plan.now_to)),
        }
    }

    /// Refuse the move where an item would not read as it does, or its type may not be in the
    /// file it goes to.
    fn check(&self, ws: &Workspace, plan: &ChapterPlan) -> Result<()> {
        let model = &ws.project().model;
        // Every item of the files keeps its fingerprint and its links.
        let shape = |p: &Project| -> Vec<(String, String, usize)> {
            let each = p.items.iter().map(|it| {
                let print = crate::review::fingerprint(model, it);
                (it.id.clone(), print, it.links.len())
            });
            let mut each: Vec<_> = each.collect();
            each.sort();
            each
        };
        if shape(&self.was) != shape(&self.now) {
            bail!(
                NotAllowed,
                "moving the chapter '{}' would change the items in it; move it by editing the files",
                plan.heading
            );
        }
        if plan.from != plan.to {
            let to = model.rel_path(&plan.to);
            let there = |it: &&Item| {
                let is = |w: &Item| w.file == to && w.id == it.id;
                self.was.items.iter().any(is)
            };
            let come = (self.now.items.iter()).filter(|it| it.file == to && !there(it));
            super::moving::allowed_in(model, come, &plan.to)?;
        }
        Ok(())
    }
}

/// What `plan` does, told from the document as it is.
fn told(ws: &Workspace, plan: &ChapterPlan) -> Result<ChapterMove> {
    let model = &ws.project().model;
    let from = model.rel_path(&plan.from);
    let outline = crate::edit::places::outline(model, &plan.from)?;
    let chapter = outline.chapter(plan.was_line);
    let (items, chapters, stays) = chapter
        .map(|c| (c.items.len(), c.chapters, c.stays))
        .unwrap_or_default();
    Ok(ChapterMove {
        heading: plan.heading.clone(),
        items,
        chapters,
        level: plan.level,
        was_level: plan.was_level,
        was: text_place(ws, &from, plan.was_line).unwrap_or_default(),
        was_line: plan.was_line,
        stays,
        takes: plan.takes.clone(),
    })
}

/// `edit_doc` with `move`: the chapter of `heading` to another place, its items as they are.
pub(super) fn run(ws: &mut Workspace, args: &EditDocArgs, heading: &str) -> Result<EditDocResult> {
    let plan = plan(ws, args, heading)?;
    Files::of(ws, &plan).check(ws, &plan)?;
    let moved = told(ws, &plan)?;
    let model = &ws.project().model;
    let (rel, to_rel) = (model.rel_path(&plan.from), model.rel_path(&plan.to));
    let in_from: Vec<String> = (ws.project().items.iter())
        .filter(|it| it.path == plan.from)
        .map(|it| it.id.clone())
        .collect();
    let ids: Vec<&str> = in_from.iter().map(String::as_str).collect();
    let checked = ws.findings(&ids, false, false)?;
    plan.write(&ws.project().model)?;
    ws.refresh_written()?;
    let place = text_place(ws, &to_rel, plan.line);
    let findings = super::new_findings(&checked, ws.findings(&ids, false, false)?);
    let removed = plan.now_from.is_none().then(|| rel.clone());
    let mut files = vec![rel.clone()];
    if to_rel != rel {
        files.push(to_rel);
    }
    Ok(EditDocResult {
        file: rel,
        changed: !plan.unchanged(),
        edits: None,
        files,
        files_removed: removed.into_iter().collect(),
        findings,
        line: Some(plan.line),
        place,
        moved: Some(moved),
    })
}
