//! Moving a chapter (`edit_doc` with `move`, ADR 0053): the arguments as a plan, what the plan
//! does in words and as data ([`ChapterMove`]), and the write.

mod links;
mod now_under;

use super::Workspace;
use super::document::{EditDocArgs, EditDocResult, items_of, rel_file, text_place};
use super::set::ValueChange;
use crate::edit::places::{Outline, Place, Stays};
use crate::edit::{ChapterPlan, SectionTo, Side};
use crate::scan::{Item, Project};
use crate::{Result, bail};

pub(super) use links::{Change, Step, Texts, lost_links};
pub use links::{LostLink, still_lost};
pub use now_under::NowUnder;
pub(super) use now_under::now_under;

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
    /// Items and headings below the new place that then stand right under it, by name: it goes
    /// next to an item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<String>,
    /// Derived fields that read something of the document and change with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ValueChange>,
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
                n => format!(" and {n} more"),
            };
            let stand = match (done, self.takes.len()) {
                (true, 1) => "stands under it now",
                (true, _) => "stand under it now",
                (false, _) => "would then stand under it",
            };
            out.push(format!("{first}{more} {stand}"));
        }
        for f in &self.fields {
            let value = |v: &Option<String>| match v {
                Some(v) if !v.is_empty() => v.clone(),
                _ => "nothing".to_string(),
            };
            let verb = if done { "went" } else { "goes" };
            let (old, new) = (value(&f.old), value(&f.new));
            let of = count(f.count, "item");
            out.push(format!("{} {verb} from {old} to {new} for {of}", f.name));
        }
        out
    }
}

/// Refuse a file that is a link out of the project, or in a folder that is: as `doc` does.
pub(super) fn inside(ws: &Workspace, rel: &str) -> Result<()> {
    if crate::store::exists(&ws.project().model.root.join(rel)) {
        super::document::read(ws.project(), rel)?;
    }
    Ok(())
}

/// The arguments of a move, and its plan.
fn plan(ws: &Workspace, args: &EditDocArgs, heading: &str) -> Result<ChapterPlan> {
    if args.replace.is_some() || args.with.is_some() || args.add.is_some() {
        bail!(
            InvalidInput,
            "`move` moves a chapter; give `replace` or `add` in an edit of their own"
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
    // It takes text out of the one and puts it into the other.
    inside(ws, &ws.project().model.rel_path(&from))?;
    inside(ws, &to_rel)?;
    for path in [&from, &to] {
        crate::edit::writable(&ws.project().model, path)?;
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
    let plan = crate::edit::plan_chapter(&ws.project().model, &from, heading, own, &to, &place)?;
    if let Some(e) = args.expected.as_deref().filter(|e| !e.is_empty())
        && e != plan.hash
    {
        bail!(
            Conflict,
            "the chapter '{}' changed since it was read; look at it again",
            plan.heading
        );
    }
    Ok(plan)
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

/// How many items a changed field names.
const NAMED: usize = 20;

/// The derived fields of items that change with `files`, grouped by their values: those that
/// read something of the document (`doc.area`, `file`). A line's number is no news.
fn changed_fields(files: &Files) -> Vec<ValueChange> {
    let (was, now) = (&files.was, &files.now);
    let by_id: std::collections::HashMap<&str, &Item> =
        now.items.iter().map(|it| (it.id.as_str(), it)).collect();
    let mut out: Vec<ValueChange> = Vec::new();
    for it in &was.items {
        let Some(new) = by_id.get(it.id.as_str()) else {
            continue;
        };
        let Some(def) = was.model.item_type(&it.item_type) else {
            continue;
        };
        let read = |f: &&crate::model::FieldDef| {
            (f.derive.as_ref()).is_some_and(|d| !d.deps.iter().any(|n| n == "line"))
        };
        for f in def.fields.iter().filter(read) {
            let value = |it: &Item| it.fields.get(&f.name).map(super::report::value_text);
            let (old, new) = (value(it), value(new));
            if old == new {
                continue;
            }
            let same = |c: &ValueChange| c.name == f.name && c.old == old && c.new == new;
            let at = match out.iter().position(same) {
                Some(at) => at,
                None => {
                    out.push(ValueChange {
                        name: f.name.clone(),
                        old,
                        new,
                        count: 0,
                        items: Vec::new(),
                    });
                    out.len() - 1
                }
            };
            out[at].count += 1;
            if out[at].items.len() < NAMED {
                out[at].items.push(crate::refs::name(was, it));
            }
        }
    }
    out
}

/// The change `plan` is, for the links it loses; none when it changes nothing.
fn step(ws: &Workspace, plan: &ChapterPlan) -> Option<Step> {
    if plan.unchanged() {
        return None;
    }
    let model = &ws.project().model;
    let mut texts = vec![Texts {
        file: model.rel_path(&plan.from),
        was: Some(plan.was_from.clone()),
        now: plan.now_from.clone(),
    }];
    if plan.from != plan.to {
        texts.push(Texts {
            file: model.rel_path(&plan.to),
            was: plan.was_to.clone(),
            now: Some(plan.now_to.clone()),
        });
    }
    Some(Step {
        texts,
        change: Change::Moved {
            was: plan.was_line,
            count: plan.lines,
            now: plan.line,
        },
    })
}

/// What `plan` does, told from the document as it is.
fn told(ws: &Workspace, plan: &ChapterPlan, files: &Files) -> Result<ChapterMove> {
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
        fields: changed_fields(files),
    })
}

/// What an edit of a document's chapters would do, nothing written: the front ends show it
/// before the user agrees (ADR 0053).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ChapterLook {
    /// The document, and the heading's line in it.
    pub file: String,
    pub line: usize,
    /// Give it back as `expected`: the write is refused when the chapter changed meanwhile.
    /// Of a heading's new name, when anything in the file did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// The document it goes to, and whether that is made for it.
    pub to: String,
    #[serde(default)]
    pub new_file: bool,
    /// Where it stands then, and what else the move does; none for a new name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<ChapterMove>,
    /// The links it would lose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LostLink>,
    /// What would stand under another heading; of a move, `moved` says it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub now_under: Vec<NowUnder>,
    /// Its document holds nothing else, and goes.
    #[serde(default)]
    pub removes_file: bool,
    /// It stands there already.
    #[serde(default)]
    pub unchanged: bool,
}

impl ChapterLook {
    /// What it would do, a line each, for a preview; the links are a list of their own
    /// ([`LostLink::line`]).
    pub fn lines(&self) -> Vec<String> {
        if self.unchanged {
            return vec!["It stands there already.".to_string()];
        }
        let mut out: Vec<String> = self.moved.iter().flat_map(|m| m.lines(false)).collect();
        out.extend(self.now_under.iter().map(|u| u.line(false)));
        if self.new_file {
            out.push(format!(
                "{} is made, with this heading as its title",
                self.to
            ));
        }
        if self.removes_file {
            out.push(format!("{} holds nothing else and is removed", self.file));
        }
        out
    }
}

/// What `edit_doc` with these arguments would do, without a write: a chapter's `move`, or
/// another edit, such as a heading's new name, with the links it loses. Refused as the write
/// is.
pub fn look(ws: &Workspace, args: &EditDocArgs) -> Result<ChapterLook> {
    if !args.edits.is_empty() {
        bail!(InvalidInput, "a look takes one edit");
    }
    let model = &ws.project().model;
    let Some(heading) = &args.move_section else {
        // Another edit, such as a heading's new name: as the write makes it, but for the write.
        let (path, rel, edit) = super::document::prose_edit(ws, args)?;
        let was = crate::store::read_string(&path).ok();
        let edited = crate::edit::prose_edited(model, &path, &edit, false)?;
        let step = edited.as_ref().map(|(now, _)| Step {
            texts: vec![Texts {
                file: rel.clone(),
                was: was.clone(),
                now: Some(now.clone()),
            }],
            change: Change::Edited,
        });
        return Ok(ChapterLook {
            to: rel.clone(),
            file: rel,
            line: edited.as_ref().map_or(1, |(_, line)| *line),
            expected: was.as_deref().map(crate::scan::text_hash),
            links: lost_links(ws, step.as_slice(), false),
            now_under: now_under(ws, step.as_slice(), None),
            new_file: was.is_none(),
            unchanged: edited.is_none(),
            ..ChapterLook::default()
        });
    };
    let plan = plan(ws, args, heading)?;
    let both = Files::of(ws, &plan);
    both.check(ws, &plan)?;
    let to = model.rel_path(&plan.to);
    let there = crate::edit::places::outline_in(model, &plan.to, &plan.now_to)?;
    Ok(ChapterLook {
        file: model.rel_path(&plan.from),
        line: plan.was_line,
        expected: Some(plan.hash.clone()),
        new_file: plan.was_to.is_none() && plan.from != plan.to,
        place: Some(there.text_at(plan.line, &items_of(&both.now, &to))),
        moved: Some(told(ws, &plan, &both)?),
        links: lost_links(ws, step(ws, &plan).as_slice(), false),
        now_under: Vec::new(),
        removes_file: plan.now_from.is_none(),
        unchanged: plan.unchanged(),
        to,
    })
}

/// `edit_doc` with `move`: the chapter of `heading` to another place, its items as they are.
pub(super) fn run(
    ws: &mut Workspace,
    args: &EditDocArgs,
    heading: &str,
) -> Result<(EditDocResult, Option<Step>)> {
    let plan = plan(ws, args, heading)?;
    let both = Files::of(ws, &plan);
    both.check(ws, &plan)?;
    let moved = told(ws, &plan, &both)?;
    let step = step(ws, &plan);
    let model = &ws.project().model;
    let (rel, to_rel) = (model.rel_path(&plan.from), model.rel_path(&plan.to));
    let in_from: Vec<String> = (ws.project().items.iter())
        .filter(|it| it.path == plan.from)
        .map(|it| it.id.clone())
        .collect();
    let ids: Vec<&str> = in_from.iter().map(String::as_str).collect();
    let checked = ws.findings(&ids, false, false)?;
    ws.together(|ws| {
        plan.write(&ws.project().model)?;
        crate::edit::written();
        ws.refresh_written()
    })?;
    let place = text_place(ws, &to_rel, plan.line);
    let findings = super::new_findings(&checked, ws.findings(&ids, false, false)?);
    let removed = plan.now_from.is_none().then(|| rel.clone());
    let mut files = vec![rel.clone()];
    if to_rel != rel {
        files.push(to_rel);
    }
    let out = EditDocResult {
        file: rel,
        changed: !plan.unchanged(),
        edits: None,
        files,
        files_removed: removed.into_iter().collect(),
        findings,
        line: Some(plan.line),
        place,
        moved: Some(moved),
        moves: Vec::new(),
        links: Vec::new(),
        now_under: Vec::new(),
        hint: None,
    };
    Ok((out, step))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::document::run_edit_doc;

    const MODEL: &str = "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: area, derive: '{doc.area}'}\ndocuments:\n  fields:\n    - {name: area, type: string}\n";

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        for (f, t) in files {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        let ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn edit(ws: &mut Workspace, args: serde_json::Value) -> EditDocResult {
        run_edit_doc(ws, &serde_json::from_value(args).unwrap()).unwrap()
    }

    fn said(r: &EditDocResult) -> Vec<String> {
        r.links.iter().map(|l| l.line(true)).collect()
    }

    const KETTLE: &str = "# Kettle\n\nSee [heat](#heating) and [tests](#tests-1).\n\n## Heating\n\n### Tests\n\nAs [safe](#safety), ![p](img/p.png), [n](notes.md).\n\n## Safety\n\n### Tests\n\nT.\n\n<tyr-ref to=\"x\">[r](#heating)</tyr-ref>\n";

    /// <tyr-item id="c61d0a2e-94b7-4e0a-8a35-7f2b1c9d6e40" type="unittest">
    /// Links to headings that a chapter's move, a renamed, removed or added heading breaks are
    /// named with the file and line they have then: from the same document and from others,
    /// those the chapter takes to another folder, and a numbered anchor (`#tests-1`) that
    /// another heading has now. A link that led nowhere before, one in code, tyr's own
    /// references and links that still lead to the same heading are not; nothing is
    /// rewritten.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_a_change_loses() {
        let other = "# Other\n\n[a](kettle.md#heating), [b](kettle.md), [c](kettle.md#nowhere)\n\n`[d](kettle.md#heating)`\n\n[e]: ./kettle.md#tests\n";
        let files = [
            ("kettle.md", KETTLE),
            ("other.md", other),
            ("notes.md", "# N\n"),
            ("img/p.png", ""),
        ];
        // To a file of another folder.
        let (d, mut ws) = project(&files);
        let there =
            serde_json::json!({"file": "kettle.md", "move": "Heating", "to": "sub/heat.md"});
        let r = edit(&mut ws, there);
        assert_eq!(
            said(&r),
            [
                "kettle.md:3: the link #heating leads nowhere now",
                "kettle.md:3: the link #tests-1 leads nowhere now",
                "other.md:3: the link kettle.md#heating leads nowhere now",
                "other.md:7: the link ./kettle.md#tests leads to another heading now, Tests on line 7",
                "sub/heat.md:5: the link #safety leads nowhere now",
                "sub/heat.md:5: the link img/p.png leads nowhere now",
                "sub/heat.md:5: the link notes.md leads nowhere now",
            ]
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("other.md")).unwrap(),
            other
        );
        // In the document: only the numbered ones change places.
        let (_d, mut ws) = project(&files);
        let after = serde_json::json!({"file": "kettle.md", "move": "Heating", "after": "Safety"});
        assert_eq!(
            said(&edit(&mut ws, after)),
            [
                "kettle.md:3: the link #tests-1 leads to another heading now, Tests on line 15",
                "other.md:7: the link ./kettle.md#tests leads to another heading now, Tests on line 7",
            ]
        );
        // Renamed, and one added above.
        let (_d, mut ws) = project(&files);
        let renamed = serde_json::json!(
            {"file": "kettle.md", "replace": "## Heating", "with": "## Warming"});
        assert_eq!(
            said(&edit(&mut ws, renamed)),
            [
                "kettle.md:3: the link #heating leads nowhere now",
                "other.md:3: the link kettle.md#heating leads nowhere now",
            ]
        );
        let added =
            serde_json::json!({"file": "kettle.md", "add": "### Tests", "before": "Warming"});
        assert_eq!(said(&edit(&mut ws, added)).len(), 2);
        // In a batch: what is lost at its end.
        let (_d, mut ws) = project(&files);
        let both = serde_json::json!({"edits": [
            {"file": "kettle.md", "replace": "## Heating", "with": "## Warming"},
            {"file": "kettle.md", "replace": "(#heating) and", "with": "(#warming) and"},
        ]});
        assert_eq!(
            said(&edit(&mut ws, both)),
            ["other.md:3: the link kettle.md#heating leads nowhere now"]
        );
        let batch = |edits: serde_json::Value| {
            let (_d, mut ws) = project(&files);
            edit(
                &mut ws,
                serde_json::json!({ "file": "kettle.md", "edits": edits }),
            )
        };
        // There and back loses none; each move is told.
        let r = batch(serde_json::json!([
            {"move": "Heating", "after": "Safety"}, {"move": "Heating", "before": "Safety"}
        ]));
        assert_eq!((said(&r), r.moves.len()), (vec![], 2));
        // Another heading that takes the name of one renamed before.
        let r = batch(serde_json::json!([
            {"replace": "## Safety", "with": "## Old"}, {"add": "## Safety"}
        ]));
        assert_eq!(
            said(&r),
            ["kettle.md:9: the link #safety leads to another heading now, Safety on line 19"]
        );
        // The link's own chapter goes to another file after its target was renamed.
        let r = batch(serde_json::json!([
            {"replace": "## Safety", "with": "## Old"}, {"move": "Heating", "to": "heat.md"}
        ]));
        assert!(said(&r).contains(&"heat.md:5: the link #safety leads nowhere now".to_string()));
    }

    /// <tyr-item id="0b764bd4-230a-41c8-a935-a8f48ce2f5e2" type="unittest">
    /// Of the links a move broke, those that are written anew, taken out or lead to a heading
    /// again are mended; the others are still named, at the line they have now. A file that is
    /// none of the project's Markdown files is not read.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_mended_after_a_move() {
        let other = "# Other\n\n[a](kettle.md#heating)\n\n[e]: ./kettle.md#tests\n";
        let (d, mut ws) = project(&[("kettle.md", KETTLE), ("other.md", other)]);
        let after = serde_json::json!({"file": "kettle.md", "move": "Heating", "to": "heat.md"});
        let lost: Vec<LostLink> = (edit(&mut ws, after).links.into_iter())
            .filter(|l| l.file == "other.md")
            .collect();
        assert_eq!(lost.len(), 2, "{lost:?}");
        assert_eq!(still_lost(&ws, &lost), lost);
        let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
        // One written anew, a line above the other.
        write(
            "other.md",
            &format!(
                "\n{}",
                other.replace("kettle.md#heating", "heat.md#heating")
            ),
        );
        let left = still_lost(&ws, &lost);
        let said: Vec<String> = left.iter().map(|l| l.line(true)).collect();
        assert_eq!(
            said,
            [
                "other.md:6: the link ./kettle.md#tests leads to another heading now, Tests on line 7"
            ]
        );
        // The heading back again, and a link taken out.
        write("other.md", other);
        write("kettle.md", "# Kettle\n\n## Heating\n\n## Power\n");
        let left = still_lost(&ws, &lost);
        assert_eq!((left.len(), left[0].now.as_ref()), (1, None), "{left:?}");
        write("other.md", "# Other\n");
        assert!(still_lost(&ws, &lost).is_empty());
        let out = LostLink {
            file: "../other.md".into(),
            ..lost[0].clone()
        };
        assert!(still_lost(&ws, &[out]).is_empty());
    }

    /// <tyr-item id="e6a1d7b3-42f9-4c0e-8b58-0f9c3d6a2e18" type="unittest">
    /// A link that a rename breaks is said once: with `broken_links: warn` not among the findings
    /// too, and not at all where an edit of the same call mends it; one that led nowhere before and
    /// moved down a line is none of the write's. Without the key the answer says how the check
    /// names such links, but not of a document without items, which the check does not look at.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_lost_link_is_said_once() {
        let item = "<tyr-item id=\"11111111-0000-4000-8000-000000000000\" type=\"req\">\nT [h](#heat).\n</tyr-item>\n";
        let text = format!("# K\n\n[a](#heat) [b](gone.md)\n\n## Heat\n\n{item}");
        let rename =
            serde_json::json!({"file": "k.md", "replace": "## Heat", "with": "x\n\n## Warmth"});
        let top = serde_json::json!({"file": "k.md", "replace": "# K\n", "with": "# K\n\nNew.\n"});
        let asked = |files: &[(&str, &str)]| {
            let (d, _) = project(files);
            let model = format!("broken_links: warn\n{MODEL}");
            std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
            let ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
            (d, ws)
        };
        let broken = |r: &EditDocResult| -> Vec<String> {
            let all = r.findings.iter().filter(|f| f.contains("broken-link"));
            all.cloned().collect()
        };
        let lost = [
            "k.md:3: the link #heat leads nowhere now",
            "k.md:10: the link #heat leads nowhere now",
        ];
        let (_d, mut ws) = asked(&[("k.md", &text)]);
        let r = edit(&mut ws, rename.clone());
        assert_eq!(
            (said(&r), broken(&r), &r.hint),
            (lost.map(String::from).to_vec(), vec![], &None)
        );
        let (_d, mut ws) = asked(&[("k.md", &text)]);
        let r = edit(&mut ws, top);
        assert_eq!((said(&r), broken(&r)), (vec![], vec![]));
        // Mended in the same call, but for one that the edit wrote.
        let (_d, mut ws) = asked(&[("k.md", &text.replace("[h](#heat)", "h"))]);
        let mend = serde_json::json!({"file": "k.md", "replace": "(#heat)", "with": "(#warmth) [c](no.md)"});
        let r = edit(&mut ws, serde_json::json!({"edits": [rename, mend]}));
        let found = broken(&r);
        assert_eq!((said(&r).len(), found.len()), (0, 1), "{found:?}");
        assert!(found[0].starts_with("warning[broken-link]: the link no.md leads nowhere: "));
        // Without the key.
        let (_d, mut ws) = project(&[("k.md", &text)]);
        let r = edit(&mut ws, rename.clone());
        let hint = r.hint.as_deref().unwrap_or_default();
        assert!(
            hint.starts_with("with `broken_links: warn` in the model, `tyr check` names"),
            "{hint}"
        );
        assert!(
            hint.contains("in a Markdown file that holds items"),
            "{hint}"
        );
        let (_d, mut ws) = project(&[("k.md", &text.replace(item, ""))]);
        let r = edit(&mut ws, rename);
        assert_eq!((said(&r).len(), &r.hint), (1, &None));
    }

    /// <tyr-item id="5f41c8de-0b7a-4a53-9c16-e2d97a3b6480" type="unittest">
    /// An anchor that a text writes itself keeps the links to it when its heading is renamed or
    /// another heading is added above it; taken out, or its explicit id changed, the links to it
    /// are named.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_to_anchors_of_the_text() {
        let text = "# K\n\n[a](#old) [b](#own) [c](#heating)\n\n## <a id=\"old\"></a>Heating\n\n## Power {#own}\n";
        for (old, new, want) in [
            (
                "a>Heating",
                "a>Warming",
                &["k.md:3: the link #heating leads nowhere now"][..],
            ),
            ("# K\n", "# K\n\n## <a id=\"z\"></a>New\n", &[]),
            (
                "<a id=\"old\"></a>",
                "",
                &["k.md:3: the link #old leads nowhere now"],
            ),
            (
                "{#own}",
                "{#mine}",
                &["k.md:3: the link #own leads nowhere now"],
            ),
        ] {
            let (_d, mut ws) = project(&[("k.md", text)]);
            let e = serde_json::json!({"file": "k.md", "replace": old, "with": new});
            assert_eq!(said(&edit(&mut ws, e)), want, "{old} -> {new}");
        }
    }

    /// <tyr-item id="2c8a5f07-e1b3-4d69-9f40-b7d6e3a81c52" type="unittest" runs_on="linux, macos">
    /// An edit of a document in a folder that is a link out of the project is refused, as `doc`
    /// refuses to read it: the look, the move and other prose alike, nothing written.
    /// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_folder_linked_out_of_the_project() {
        let out = tempfile::tempdir().unwrap();
        let text = "# E\n\n## Sec\n\nS.\n";
        std::fs::write(out.path().join("e.md"), text).unwrap();
        let (d, mut ws) = project(&[("a.md", "# A\n")]);
        std::os::unix::fs::symlink(out.path(), d.path().join("ld")).unwrap();
        for v in [
            serde_json::json!({"file": "ld/e.md", "move": "Sec", "to": "a.md"}),
            serde_json::json!({"file": "a.md", "move": "A", "to": "ld/e.md"}),
            serde_json::json!({"file": "ld/e.md", "replace": "S.", "with": "T."}),
        ] {
            let a: EditDocArgs = serde_json::from_value(v).unwrap();
            assert_eq!(
                look(&ws, &a).unwrap_err().kind,
                crate::ErrorKind::NotAllowed
            );
            let e = run_edit_doc(&mut ws, &a).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::NotAllowed, "{e}");
        }
        assert_eq!(
            std::fs::read_to_string(out.path().join("e.md")).unwrap(),
            text
        );
    }

    /// <tyr-item id="3b7e9d14-0c58-4f6d-9e21-a5c8f4d2b703" type="unittest">
    /// The answer to a chapter's move says what goes along, which derived fields change with
    /// the document, from what to what and for how many items, what stays behind, the levels
    /// and where the chapter was.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_move_changes() {
        let item = |id: &str, key: &str, level: &str| {
            format!(
                "<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\">\n\n{level} Title\n\n</tyr-item>\n\n"
            )
        };
        let a = "11111111-1111-4111-8111-111111111111";
        let b = "22222222-2222-4222-8222-222222222222";
        let text = format!(
            "# A\n\n<tyr-doc area=\"heat\"/>\n\n## One\n\n### Two\n\n{}{}",
            item(a, "K-1", "####"),
            item(b, "K-2", "##")
        );
        let (_d, mut ws) = project(&[
            ("a.md", &text),
            ("b.md", "# B\n\n<tyr-doc area=\"cold\"/>\n"),
        ]);
        let args = serde_json::json!({"file": "a.md", "move": "Two", "to": "b.md", "under": "B"});
        let r = run_edit_doc(&mut ws, &serde_json::from_value(args).unwrap());
        let r = r.unwrap();
        let m = r.moved.unwrap();
        assert_eq!(
            m.lines(true),
            [
                "1 item went along",
                "its heading went from level 3 to 2",
                "1 item stayed: K-2's title is at level 2, above the chapter's",
                "area went from heat to cold for 1 item",
            ]
        );
        assert_eq!((m.was.text.as_str(), m.was_line), ("under One", 7));
        assert_eq!(
            (m.fields[0].count, m.fields[0].items.as_slice()),
            (1, &["K-1".to_string()][..])
        );
    }

    /// <tyr-item id="e4f8b2a6-7d13-4c95-a0b6-92e1c5d7f384" type="unittest">
    /// A look says what the write then does, in the words of before it, and writes nothing: a
    /// move to a new file, with the document it leaves empty, and a heading's new name with the
    /// links it loses. The hash it gives lets the write through, and refuses it once the
    /// chapter changed; a change beside the chapter does not, but does for a new name, which
    /// else could go to an equal heading.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_look_before_the_move() {
        let text = "## Heating\r\n\r\n### Tests\r\n\r\nT.\r\n";
        let (d, mut ws) = project(&[("a.md", text), ("b.md", "# B\n\n[x](a.md#tests)\n")]);
        let args = |v: serde_json::Value| -> EditDocArgs { serde_json::from_value(v).unwrap() };
        let there = args(serde_json::json!({"file": "a.md", "move": "Heating", "to": "c.md"}));
        let l = look(&ws, &there).unwrap();
        assert_eq!(
            l.lines(),
            [
                "1 chapter goes along: Tests",
                "its headings go from level 2 to 1",
                "c.md is made, with this heading as its title",
                "a.md holds nothing else and is removed",
            ]
        );
        assert_eq!(l.place.as_ref().unwrap().text, "at the start");
        assert_eq!(
            l.links[0].line(false),
            "b.md:3: the link a.md#tests would lead nowhere"
        );
        let read = |f: &str| std::fs::read_to_string(d.path().join(f));
        assert_eq!(read("a.md").unwrap(), text);
        assert!(read("c.md").is_err());
        // The same through JSON, as the browser reads it.
        let v = serde_json::to_value(&l).unwrap();
        assert_eq!(serde_json::from_value::<ChapterLook>(v).unwrap(), l);

        let name = serde_json::json!(
            {"file": "a.md", "replace": "### Tests", "with": "### Trials", "line": 3});
        let r = look(&ws, &args(name)).unwrap();
        assert_eq!((r.line, r.links.len(), r.moved), (3, 1, None));
        // What the write refuses, a look refuses.
        for with in ["### N\n\n<tyr-item type=\"req\"/>", "### N"] {
            let twice = serde_json::json!({"file": "a.md", "replace": "T", "with": with});
            assert!(look(&ws, &args(twice)).is_err());
        }
        // The first of two equal headings, when a paragraph above it went meanwhile: the
        // second one, which its line now finds, is not renamed.
        let put = |ws: &mut Workspace, text: &str| {
            std::fs::write(d.path().join("a.md"), text).unwrap();
            ws.refresh().unwrap();
        };
        put(&mut ws, "# A\n\nGone.\n\n### T\n\n### T\n");
        let mut one = args(serde_json::json!(
            {"file": "a.md", "replace": "### T", "with": "### U", "line": 5}));
        one.expected = look(&ws, &one).unwrap().expected;
        put(&mut ws, "# A\n\n### T\n\n### T\n");
        let e = run_edit_doc(&mut ws, &one).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Conflict);
        (one.line, one.expected) = (Some(3), None);
        one.expected = look(&ws, &one).unwrap().expected;
        run_edit_doc(&mut ws, &one).unwrap();
        assert_eq!(read("a.md").unwrap(), "# A\n\n### U\n\n### T\n");
        put(&mut ws, text);

        let write = |ws: &mut Workspace, expected: &Option<String>| {
            let mut a = there.clone();
            a.expected = expected.clone();
            run_edit_doc(ws, &a)
        };
        std::fs::write(d.path().join("a.md"), text.replace("T.", "U.")).unwrap();
        ws.refresh().unwrap();
        let e = write(&mut ws, &l.expected).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Conflict);
        std::fs::write(d.path().join("a.md"), format!("# A\r\n\r\n{text}")).unwrap();
        ws.refresh().unwrap();
        let r = write(&mut ws, &l.expected).unwrap();
        assert_eq!(
            r.moved.unwrap().lines(true)[1],
            "its headings went from level 2 to 1"
        );
        assert_eq!(read("c.md").unwrap(), "# Heating\n\n## Tests\n\nT.\n");
    }
}
