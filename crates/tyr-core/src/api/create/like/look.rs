//! What a UI shows before it makes an item like another: what is filled in from it, what not
//! and why, and that nobody links to the new one ([`look`]); and what it says afterwards
//! ([`Like::said`]). The rule of what is taken is [`taken`]'s, which `create` applies again.

use super::*;

/// What `POST /api/v1/projects/{project}/ops/like` takes: a read for the web UI alone as
/// `places` is. It answers with [`LikeLook`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LikeArgs {
    /// The item a new one is to be like: its id or key.
    pub item: String,
}

/// A field value a new item like another has too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookField {
    pub name: String,
    /// As a form holds it: the values of a multiple field in the model's order, `a,b`.
    pub value: String,
    /// The name and the value as views show them.
    pub shown: (String, String),
}

/// A link a new item like another has too, always to be reviewed where its type is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookLink {
    pub link_type: String,
    pub to: ItemSummary,
    /// The same as `create` takes it: its id, `PROJECT:ID` in another project.
    pub target: String,
    pub review: bool,
}

/// What a new item like `item` takes of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LikeLook {
    pub item: ItemSummary,
    /// Of the item as it was read: goes back as `create`'s `expected`.
    pub hash: String,
    /// Its text without a heading that is its title, to start a new one from.
    pub text: String,
    pub fields: Vec<LookField>,
    pub links: Vec<LookLink>,
    /// What is not taken, with the reason: `Status (a status is never taken)`.
    pub left_out: Vec<String>,
    /// How many active items link to it: none will link to the new one.
    pub linked: usize,
    /// Projects that are not available, whose items may link to it too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
}

/// `4 items link` or `1 item links`.
fn items_link(n: usize) -> String {
    match n {
        1 => "1 item links".to_string(),
        n => format!("{n} items link"),
    }
}

impl LikeLook {
    /// `refines → SYS-2`, for each of its links.
    pub fn link_words(&self) -> impl Iterator<Item = (String, bool)> {
        (self.links.iter()).map(|l| (format!("{} → {}", l.link_type, l.to.full_name()), l.review))
    }

    /// What a new item takes of it, in words, the fields that `given` names left out; empty for
    /// nothing but its type.
    pub fn taken_words(&self, given: &dyn Fn(&str) -> bool) -> String {
        let mut both = vec![self.taken_fields(given), self.taken_links()];
        both.retain(|w| !w.is_empty());
        both.join(", ")
    }

    /// Of [`LikeLook::taken_words`] the fields.
    pub fn taken_fields(&self, given: &dyn Fn(&str) -> bool) -> String {
        let fields = (self.fields.iter().filter(|f| !given(&f.name)))
            .map(|f| format!("{} {}", f.shown.0, f.shown.1));
        fields.collect::<Vec<_>>().join(", ")
    }

    /// Of [`LikeLook::taken_words`] the links.
    pub fn taken_links(&self) -> String {
        let links = self.link_words().map(|(w, review)| match review {
            true => format!("{w} (to review)"),
            false => w,
        });
        links.collect::<Vec<_>>().join(", ")
    }

    /// That what links to the original, such as its tests, does not link to `new`; `None` where
    /// nothing links to it.
    pub fn not_linked(&self, new: &str) -> Option<String> {
        let old = self.item.name();
        let mut out = Vec::new();
        if self.linked > 0 {
            out.push(format!(
                "{} to {old}, none will link to {new}.",
                items_link(self.linked)
            ));
        }
        if !self.unavailable.is_empty() {
            let projects = crate::users::in_unavailable(&self.unavailable);
            out.push(format!("Links to {old} may also be {projects}."));
        }
        (!out.is_empty()).then(|| out.join(" "))
    }
}

/// What a new item like `item` takes of it; the project stays as it is.
pub fn look(ws: &Workspace, item: &str) -> Result<LikeLook> {
    let i = ws.resolve_own(item, "make an item like")?;
    let (it, model) = (ws.item(i), &ws.project().model);
    let (w, taken) = (ws.snapshot().world(), taken(ws, i));
    let def = model.item_type(&it.item_type);
    let field = |(name, value): (String, String)| {
        let fd = def.and_then(|d| d.field(&name));
        let value = match fd.filter(|f| f.multiple) {
            Some(f) => f.values(&value).unwrap_or_default().join(","),
            None => value,
        };
        let shown = fd.and_then(|f| Some(f.shown_value(&model.display, &f.parse(&value).ok()?)));
        LookField {
            shown: (
                model.field_name(&it.item_type, &name).into_owned(),
                shown.unwrap_or_else(|| value.clone()),
            ),
            name,
            value,
        }
    };
    let left_out = |l: LeftOut| {
        // A link's name says where it leads.
        let name = match l.name.contains(" → ") {
            true => l.name.into(),
            false => model.field_name(&it.item_type, &l.name),
        };
        format!("{name} ({})", l.why.words())
    };
    Ok(LikeLook {
        item: ws.summary(i),
        hash: it.hash(),
        text: match api::heading_and_rest(&it.data) {
            Some((_, rest, _)) => rest,
            None => it.data.trim().to_string(),
        },
        links: (taken.links.into_iter())
            .map(|l| LookLink {
                target: match &l.link.project {
                    Some(p) => format!("{p}:{}", l.link.target),
                    None => l.link.target.clone(),
                },
                link_type: l.link_type,
                to: l.to,
                review: l.review,
            })
            .collect(),
        fields: taken.fields.into_iter().map(field).collect(),
        left_out: taken.left_out.into_iter().map(left_out).collect(),
        linked: linking(&w, ItemRef::local(i)).len(),
        unavailable: (Users::new(&w).unknown.iter())
            .map(|p| p.to_string())
            .collect(),
    })
}

/// What a UI says of the item `new` made like `old`: which `links` wait for a review, that
/// nothing `links_to` it yet where something does to the original, and what it is `excused`
/// from without anybody having decided that for it.
pub fn made(
    new: &str,
    old: &str,
    to_review: &[String],
    links_to: bool,
    excused: &[String],
) -> String {
    let mut then = Vec::new();
    if !to_review.is_empty() {
        then.push(format!("{} to review", to_review.join(", ")));
    }
    if links_to {
        then.push("nothing links to it yet".to_string());
    }
    for x in excused {
        then.push(format!("it needs no {x}: is that so for {new} too?"));
    }
    let then = match then.is_empty() {
        true => String::new(),
        false => format!(". {}", then.join("; ")),
    };
    format!("{new} is new, like {old}{then}")
}

impl Like {
    /// [`made`], of the item `new`.
    pub fn said(&self, new: &str) -> String {
        let review: Vec<String> = (self.links.iter().filter(|l| l.review))
            .map(|l| format!("{} → {}", l.link_type, l.to.full_name()))
            .collect();
        let linked = !self.linked_from.is_empty();
        made(new, &self.item.name(), &review, linked, &self.excused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "name: t\nversion: 1\nitems:\n  - name: req\n    files: [markdown]\n    fields:\n      - {name: key, type: string, required: true, unique: true}\n      - {name: level, type: {type: enum, values: [low, high]}, required: true}\n      - {name: modes, type: {type: enum, values: [cold, hot, wet]}, multiple: true}\n      - {name: status, type: {type: enum, values: [draft, done], done: [done]}}\nlinks:\n  - {name: refines, from: req, to: req, direction: up, review: true}\n";

    fn project() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        let item = |id: u8, key: &str, more: &str, link: &str| {
            format!(
                "```xml tyr\n<tyr-item id=\"3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c90{id}\" type=\"req\" key=\"{key}\" level=\"high\"{more}>\n```\n\n## Title {key}\n\nText of {key}.\n\n```xml tyr\n{link}</tyr-item>\n```\n\n"
            )
        };
        let up = |id: u8| {
            format!(
                "<tyr-link type=\"refines\" target=\"3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c90{id}\"/>\n"
            )
        };
        let text = [
            item(1, "R-1", "", ""),
            item(2, "R-2", " modes=\"wet, cold\" status=\"done\"", &up(1)),
            item(3, "R-3", "", &up(2)),
        ];
        std::fs::write(d.path().join("r.md"), text.concat()).unwrap();
        let ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
        (d, ws)
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c831" type="unittest">
    /// What a UI shows of an item before one like it is made: the values and links `create`
    /// takes too, as a form holds them, what it does not take with the reason, its text without
    /// the title, and that what links to it will not link to the new one. A link says that it is
    /// to be reviewed, before and after.
    /// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_look_says_what_create_takes() {
        let (_d, mut ws) = project();
        let l = look(&ws, "R-2").unwrap();
        let fields: Vec<(&str, &str)> = (l.fields.iter())
            .map(|f| (f.name.as_str(), f.value.as_str()))
            .collect();
        assert_eq!(fields, [("level", "high"), ("modes", "cold,wet")]);
        assert_eq!(l.fields[0].shown, ("Level".into(), "high".into()));
        assert_eq!(
            l.link_words().collect::<Vec<_>>(),
            [("refines → R-1".to_string(), true)]
        );
        assert_eq!(l.links[0].target, l.links[0].to.id);
        assert_eq!(l.text.trim(), "Text of R-2.");
        assert_eq!(
            l.left_out,
            ["Key (unique)", "Status (a status is never taken)"]
        );
        assert_eq!(
            l.not_linked("R-4").unwrap(),
            "1 item links to R-2, none will link to R-4."
        );
        assert_eq!(look(&ws, "R-3").unwrap().not_linked("R-4"), None);

        let args = CreateArgs {
            like: Some("R-2".into()),
            title: Some("New".into()),
            expected: Some(l.hash.clone()),
            ..Default::default()
        };
        let CreateOutput::One(r) = run_any(&mut ws, &args).unwrap() else {
            panic!("one item");
        };
        let like = r.like.unwrap();
        let of_look: Vec<&str> = l.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(like.fields.keys().collect::<Vec<_>>(), of_look);
        assert_eq!(
            like.said("R-4"),
            "R-4 is new, like R-2. refines → R-1 to review; nothing links to it yet"
        );
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c832" type="unittest">
    /// `create` with `like` and the hash of that item as it was shown writes nothing when the
    /// item changed on disk since.
    /// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_original_changed_meanwhile_is_refused() {
        let (d, ws) = project();
        let args = CreateArgs {
            like: Some("R-2".into()),
            title: Some("New".into()),
            expected: Some(look(&ws, "R-2").unwrap().hash),
            ..Default::default()
        };
        let file = d.path().join("r.md");
        let text = std::fs::read_to_string(&file).unwrap();
        let changed = text.replace("Text of R-2.", "Another text.");
        std::fs::write(&file, &changed).unwrap();
        // Beside the code on a line, as a source file's place has it, which no tool offers.
        let beside = CreateArgs {
            expected: Some("fn a() {".into()),
            line: Some(1),
            expected_like: args.expected.clone(),
            ..args.clone()
        };
        for args in [args, beside] {
            let e = run(&ws, &args).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
            assert!(e.message.contains("R-2 changed since"), "{e}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), changed);
        }
        let schema = serde_json::to_string(&schemars::schema_for!(CreateArgs)).unwrap();
        assert!(!schema.contains("expected_like"));
    }
}
