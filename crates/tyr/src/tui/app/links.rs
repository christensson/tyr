//! Links pointed at another item (ADR 0064): one of the focused item (`space` `i`, or `i` as
//! an answer in Review), or those of the items chosen in Search (`space` `p`), whose links are
//! also removed together (`space` `x`). Which links there are, what would change and what was
//! done are the core's words ([`asking`]), the web UI's too.

use std::rc::Rc;

use super::many::{Look, Tone, WRITE, counted};
use super::*;
use tyr_core::api::link::asking::{self, Call, LinkAsk, Linked};
use tyr_core::api::link::{LinkArgs, LinkOutput, UnlinkArgs};

/// What the answer to the question which link holds: its type and where it leads.
fn value(l: &Linked) -> String {
    link_value(&l.link_type, &l.target)
}

fn link_value(link_type: &str, target: &str) -> String {
    format!("{link_type}\t{target}")
}

impl App {
    /// Ask which item the link of the focused item to `target` of type `ty` is to be pointed
    /// at: the one judged in Review, never another in its place.
    pub(super) fn start_point(&mut self, ty: &str, target: &str) {
        self.start(WizardKind::Point);
        let Mode::Wizard(w) = &mut self.mode else {
            return;
        };
        let link = link_value(ty, target);
        if w.answers.first() == Some(&link) {
            return;
        }
        let mut w = (**w).clone();
        w.answers = vec![link];
        self.advance(w);
    }

    /// What `w` asks to change, once its questions are answered.
    fn link_ask(w: &Wizard) -> Result<LinkAsk> {
        let given = |n: usize| w.answers.get(n).filter(|a| *a != WRITE);
        let (ty, old) = (given(0).and_then(|a| a.split_once('\t')))
            .ok_or_else(|| anyhow::anyhow!("no link is chosen"))?;
        let to = given(1).cloned();
        if to.is_none() && w.kind != WizardKind::UnlinkMany {
            anyhow::bail!("no item is chosen");
        }
        Ok(LinkAsk {
            link_type: ty.to_string(),
            old: old.to_string(),
            to,
        })
    }

    /// The next question about links of `items`: which, then where to, then what would change.
    pub(super) fn links_prompt(&self, w: &Wizard, items: &[usize]) -> Result<Prompt> {
        let links = asking::linked(&self.ws, items);
        let whose = match (&w.kind, items) {
            (WizardKind::Point, [i]) => self.name_of(*i),
            _ => counted(items.len(), "item"),
        };
        let Some(link) = w.answers.first() else {
            if links.is_empty() {
                anyhow::bail!(
                    "{whose} {} no links of {} own; a link written in another item is changed there",
                    if items.len() == 1 { "has" } else { "have" },
                    if items.len() == 1 { "its" } else { "their" }
                );
            }
            let options = (links.iter())
                .map(|l| {
                    let label = match w.kind {
                        WizardKind::Point => l.shown(),
                        _ => format!("{}  {}", l.of(items.len()), l.shown()),
                    };
                    Opt::new(label, value(l))
                })
                .collect();
            let title = match w.kind {
                WizardKind::UnlinkMany => format!("Remove which links of {whose}?"),
                WizardKind::Point => format!("Point which link of {whose} at another item?"),
                _ => format!("Point which links of {whose} at another item?"),
            };
            return Ok(Prompt::Pick(Picker {
                unchosen: true,
                ..Picker::new(title, options)
            }));
        };
        let l = (links.iter().find(|l| value(l) == *link)).ok_or_else(|| {
            let has = if items.len() == 1 { "has" } else { "have" };
            anyhow::anyhow!("{whose} {has} that link no more")
        })?;
        if w.kind != WizardKind::UnlinkMany && w.answers.len() < 2 {
            return self.new_target(w, items, l).map(Prompt::Pick);
        }
        let look = asking::look(&self.ws, items, &Self::link_ask(w)?)?;
        let mut lines = vec![(Tone::Main, look.main)];
        for (tone, all) in [
            (Tone::Row, look.rows),
            (Tone::Faint, look.notes),
            (Tone::Warn, look.warns),
        ] {
            lines.extend(all.into_iter().map(|line| (tone, line)));
        }
        let (title, does) = match w.kind {
            WizardKind::UnlinkMany => (format!("Remove links of {whose}"), "remove"),
            WizardKind::Point => (format!("Point a link of {whose}"), "point"),
            _ => (format!("Point links of {whose}"), "point"),
        };
        let go = match w.kind {
            WizardKind::Point => "point it".to_string(),
            _ => format!("{does} {}", counted(look.links, "link")),
        };
        let look = Look::new(title, lines, Some(go)).with_target(look.to_hash);
        Ok(Prompt::Look(look.of(self.hashes(items), Vec::new())))
    }

    /// The items that link `l` of `items` may be pointed at: those the model allows a link of
    /// its type to from every item that has it, but not the one it leads to now.
    fn new_target(&self, w: &Wizard, items: &[usize], l: &Linked) -> Result<Picker> {
        let all = &self.ws.project().items;
        let model = &self.ws.project().model;
        let ty = l.link_type.as_str();
        let allowed =
            |to: &str| (l.types.iter()).all(|from| model.links_between(from, to).contains(&ty));
        let old = self.ws.resolve_named(&l.target).ok();
        let itself = |t: usize| w.kind == WizardKind::Point && items == [t];
        let targets: Vec<usize> = (0..all.len())
            .filter(|&t| old != Some(ItemRef::local(t)) && !itself(t))
            .filter(|&t| allowed(&all[t].item_type))
            .collect();
        let snap = self.ws.snapshot();
        let world = snap.world();
        let listed = tyr_core::users::Listed::new(&world);
        let external = self.external_items(|r| {
            old != Some(r) && listed.sees(r.project) && allowed(&world.type_name(r, 0))
        });
        let from = l.types.join(", ");
        if targets.is_empty() && external.is_empty() {
            anyhow::bail!("there is no other item that a '{ty}' link from {from} may lead to");
        }
        let now = l.to.full_name();
        let why = |i: usize| match (itself(i), old == Some(ItemRef::local(i))) {
            (true, _) => format!("{} is the item itself", self.name_of(i)),
            (_, true) => format!("{now} is where it leads now"),
            _ => {
                let (name, to) = (self.name_of(i), &all[i].item_type);
                format!("{name} is a {to}: no '{ty}' link from {from} may go there")
            }
        };
        let title = match w.kind {
            WizardKind::Point => format!("{} {ty} {now}: point it at", self.name_of(items[0])),
            _ => format!("{} {ty} {now}: point them at", l.of(items.len())),
        };
        let mut p = self.item_picker(&title, Some(&targets), &external, &why);
        p.typed.by_name = true;
        p.unchosen = true;
        Ok(p)
    }

    /// Make the change `w` showed last, of all its `items` as they were then (`expected`).
    pub(super) fn make_links(
        &mut self,
        w: &Wizard,
        items: &[usize],
        expected: Vec<String>,
    ) -> Result<String> {
        let ask = Self::link_ask(w)?;
        let l = (asking::linked(&self.ws, items).into_iter())
            .find(|l| l.link_type == ask.link_type && l.target == ask.old)
            .ok_or_else(|| anyhow::anyhow!("nothing was changed: that link is gone"))?;
        let old = l.to.full_name();
        let to = match &ask.to {
            Some(to) => Some(self.ws.summary_ref(self.ws.resolve_named(to)?).full_name()),
            None => None,
        };
        let done = match asking::call(&self.ws, items, &ask) {
            Call::Point(a) => link::run_link(&mut self.ws, &LinkArgs { expected, ..a })?,
            Call::Remove(a) => link::run_unlink(&mut self.ws, &UnlinkArgs { expected, ..a })?,
        };
        self.reload_written()?;
        Ok(match done {
            LinkOutput::One(r) => {
                let said = r
                    .pointed()
                    .unwrap_or_else(|| format!("removed a link to {old}"));
                with_findings(said, &r.other_findings())
            }
            LinkOutput::Many(r) => {
                let said = r.said(&old, to.as_deref());
                with_findings(said, &super::many::counts(&r.other_findings()))
            }
        })
    }

    /// The items whose links `w` changes: the focused one, or those chosen in Search.
    pub(super) fn of_one(&self, w: &mut Wizard) {
        w.many = Rc::new(vec![w.origin.clone()]);
        // The only link is no question.
        if let Some(i) = self.origin(w)
            && let [l] = asking::linked(&self.ws, &[i]).as_slice()
        {
            w.answers = vec![value(l)];
        }
    }
}
