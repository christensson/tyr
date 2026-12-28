//! Pointers: an assistant points the user at places in a project (`tyr point`, the tool
//! `tyr_point`; ADR 0023). A request names one or more places, of the kinds in [`KINDS`],
//! with a message saying what was done and a note per place. The running UI offers it: the
//! user goes there, keeps it for later or dismisses it, and nothing moves on its own. The
//! assistant may ask later what became of it ([`Status`]); nothing waits for an answer.
//!
//! [`Place`] is the one list of kinds. The MCP schema, the help, the server's checks and
//! the labels every front end shows come from it; a kind added here is a compile error in
//! each front end until it shows it.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::activity::ago;
use crate::{Result, err};

/// The most places one request names.
pub const MAX_PLACES: usize = 20;
/// The longest message, in characters (Markdown).
pub const MAX_MESSAGE: usize = 2000;
/// The longest note on a place, in characters.
/// The longest sender's name and change base kept.
pub const MAX_NAME: usize = 80;
pub const MAX_NOTE: usize = 300;
/// How many requests a running UI keeps.
pub const KEPT: usize = 50;

/// A place to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Place {
    /// An item, in Browse or, with `perspective: doc`, in its document.
    Item {
        item: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        perspective: Option<String>,
    },
    /// A file as a document, at a line when given.
    Document {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<usize>,
    },
    /// A perspective.
    Perspective { perspective: String },
    /// A link as written on `item`, in Review (its change, to mark it reviewed).
    Link {
        #[serde(alias = "from")]
        item: String,
        /// Empty as asked: the one link there is, which the server fills in.
        #[serde(default)]
        link_type: String,
        #[serde(alias = "to")]
        target: String,
    },
    /// What changed in an item: its diff since `base` (default: the last commit), in
    /// Impact.
    Change {
        item: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
    },
    /// The check's findings for an item or a file, in Check.
    Problems {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    /// A kind this build does not know (sent by a newer one): shown as such.
    #[serde(other)]
    Unknown,
}

impl Place {
    /// What names the place's item or document to `tyr pin`: an item's reference, a
    /// document's path; none for a perspective.
    pub fn pin_ref(&self) -> Option<String> {
        match self {
            Place::Item { item, .. } | Place::Link { item, .. } | Place::Change { item, .. } => {
                Some(item.clone())
            }
            Place::Problems { item: Some(i), .. } => Some(i.clone()),
            Place::Document { file, .. }
            | Place::Problems {
                file: Some(file), ..
            } => Some(file.clone()),
            _ => None,
        }
    }
}

/// A kind of place: its name, what it shows, and its fields (name, JSON type, required),
/// for the schema and the help.
pub struct Kind {
    pub name: &'static str,
    pub about: &'static str,
    pub fields: &'static [(&'static str, &'static str, bool)],
}

impl Kind {
    /// Its fields, the optional ones in brackets: "file, [line]".
    fn fields_in_words(&self) -> String {
        let fields: Vec<String> = (self.fields.iter())
            .map(|(n, _, req)| {
                if *req {
                    n.to_string()
                } else {
                    format!("[{n}]")
                }
            })
            .collect();
        fields.join(", ")
    }
}

/// Every kind of place, in the order the help lists them.
pub const KINDS: &[Kind] = &[
    Kind {
        name: "item",
        about: "an item, in Browse (or its document with perspective doc)",
        fields: &[("item", "string", true), ("perspective", "string", false)],
    },
    Kind {
        name: "document",
        about: "a file as a document, at a line when given",
        fields: &[("file", "string", true), ("line", "integer", false)],
    },
    Kind {
        name: "perspective",
        about: "a perspective: browse, doc, search, check, review, impact, log or model",
        fields: &[("perspective", "string", true)],
    },
    Kind {
        name: "link",
        about: "a link as written on an item, in Review: its change, to mark it reviewed",
        fields: &[
            ("item", "string", true),
            ("link_type", "string", false),
            ("target", "string", true),
        ],
    },
    Kind {
        name: "change",
        about: "what changed in an item since a commit (default: the last), in Impact",
        fields: &[("item", "string", true), ("base", "string", false)],
    },
    Kind {
        name: "problems",
        about: "the check's findings for an item or a file, in Check",
        fields: &[("item", "string", false), ("file", "string", false)],
    },
];

/// The perspectives a place may name.
pub const PERSPECTIVES: [&str; 8] = [
    "browse", "doc", "search", "check", "review", "impact", "log", "model",
];

impl Place {
    /// The kind's name, as `kind` writes it.
    pub fn kind(&self) -> &'static str {
        match self {
            Place::Item { .. } => "item",
            Place::Document { .. } => "document",
            Place::Perspective { .. } => "perspective",
            Place::Link { .. } => "link",
            Place::Change { .. } => "change",
            Place::Problems { .. } => "problems",
            Place::Unknown => "unknown",
        }
    }

    /// What every front end calls the place: "SW-7 refines → SYS-2", "changes in SW-12",
    /// "requirements/x.md:40", "problems in SW-3".
    pub fn label(&self) -> String {
        match self {
            Place::Item { item, perspective } => match perspective.as_deref() {
                Some("doc") => format!("{item} in its document"),
                _ => item.clone(),
            },
            Place::Document { file, line } => match line {
                Some(l) => format!("{file}:{l}"),
                None => file.clone(),
            },
            Place::Perspective { perspective } => format!("the {perspective} perspective"),
            Place::Link {
                item,
                link_type,
                target,
            } => format!("{item} {link_type} → {target}"),
            Place::Change { item, base } => match base {
                Some(b) => format!("changes in {item} since {b}"),
                None => format!("changes in {item}"),
            },
            Place::Problems { item, file } => {
                format!(
                    "problems in {}",
                    item.as_deref().or(file.as_deref()).unwrap_or("the project")
                )
            }
            Place::Unknown => "a place this version of tyr cannot show".into(),
        }
    }

    /// The items the place names, whose changes mark it "changed since".
    pub fn items(&self) -> Vec<&str> {
        match self {
            Place::Item { item, .. } | Place::Change { item, .. } => vec![item],
            Place::Link { item, target, .. } => vec![item, target],
            Place::Problems { item, .. } => item.iter().map(String::as_str).collect(),
            Place::Document { .. } | Place::Perspective { .. } | Place::Unknown => Vec::new(),
        }
    }
}

/// A place in a request, with a note saying what to look for there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    #[serde(flatten)]
    pub place: Place,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What became of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    /// Not answered yet.
    Open,
    /// Put off by the user: kept behind the ⚑ count.
    Later,
    Dismissed,
    /// The user went through it.
    Done,
    /// Taken back by who asked.
    Withdrawn,
    /// Every place settled without the user (reviewed elsewhere, removed).
    Stale,
}

impl Answer {
    pub fn name(self) -> &'static str {
        match self {
            Answer::Open => "open",
            Answer::Later => "later",
            Answer::Dismissed => "dismissed",
            Answer::Done => "done",
            Answer::Withdrawn => "withdrawn",
            Answer::Stale => "stale",
        }
    }

    /// Still waiting for the user: shown in the ⚑ count.
    pub fn waiting(self) -> bool {
        matches!(self, Answer::Open | Answer::Later)
    }
}

/// What a place is like now, compared with when the request was made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The user went there.
    #[serde(default)]
    pub seen: bool,
    /// What happened to it since: "changed since", "already reviewed", "no longer there".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// Nothing is left to look at there (reviewed elsewhere, removed).
    #[serde(default)]
    pub settled: bool,
}

/// A request to point the user at places, as the windows get it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointRequest {
    /// Its id, for answering it and asking about it.
    pub request: String,
    pub project: String,
    /// Who asks: "the agent (MCP)", "the command line".
    pub from: String,
    /// When it was asked, in seconds since 1970 (UTC).
    pub asked: u64,
    /// What was done and why to look: Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The places, in the order to visit them.
    pub targets: Vec<Target>,
    /// One per target.
    #[serde(default)]
    pub marks: Vec<Mark>,
    pub answer: Answer,
}

impl PointRequest {
    /// The first place not seen yet (and not settled), else none.
    pub fn next(&self) -> Option<usize> {
        (0..self.targets.len()).find(|&k| self.marks.get(k).is_none_or(|m| !m.seen && !m.settled))
    }

    /// "SW-12" for one place, "3 places" for several.
    pub fn what(&self) -> String {
        match self.targets.as_slice() {
            [t] => t.place.label(),
            ts => format!("{} places", ts.len()),
        }
    }

    /// The message's first line, without Markdown's marks, for one-line views.
    pub fn headline(&self) -> Option<String> {
        let m = self.message.as_deref()?;
        let line = m.lines().find(|l| !l.trim().is_empty())?;
        let t: String = line
            .trim()
            .trim_start_matches(['#', '-', '*', '>', ' '])
            .replace("**", "")
            .replace('`', "");
        Some(t)
    }
}

/// What `tyr point --status` answers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub request: String,
    pub answer: Answer,
    pub asked: u64,
    /// When the user answered (or it was withdrawn, or went stale).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<u64>,
    /// How many windows have shown it; 0: no UI was open, the user cannot have seen it.
    pub windows_shown: usize,
    pub places: Vec<PlaceStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaceStatus {
    pub label: String,
    #[serde(flatten)]
    pub mark: Mark,
}

/// How long ago `then` was at `now`, in a sentence for the assistant: "just now", "2 h
/// ago", in the words of [`ago`], which the UIs show.
fn ago_said(then: u64, now: u64) -> String {
    match ago(then, now).as_str() {
        "now" => "just now".into(),
        a => format!("{a} ago"),
    }
}

impl Status {
    /// One status from those of several UIs holding the same request (ADR 0023): the
    /// strongest answer wins (done, dismissed, later, open); withdrawn if any UI says so,
    /// stale only if every one does; a place is seen if any UI saw it, settled if every
    /// one settled it; the windows are summed. `None` for none.
    pub fn merge(all: Vec<Status>) -> Option<Status> {
        let rank = |a: Answer| match a {
            Answer::Withdrawn => 6,
            Answer::Done => 5,
            Answer::Dismissed => 4,
            Answer::Later => 3,
            Answer::Open => 2,
            Answer::Stale => 1,
        };
        let windows = all.iter().map(|s| s.windows_shown).sum();
        let asked = all.iter().map(|s| s.asked).min()?;
        let best = all.iter().max_by_key(|s| rank(s.answer))?;
        let mut out = best.clone();
        out.windows_shown = windows;
        out.asked = asked;
        for (k, p) in out.places.iter_mut().enumerate() {
            let marks = all.iter().filter_map(|s| s.places.get(k)).map(|p| &p.mark);
            p.mark.seen = marks.clone().any(|m| m.seen);
            p.mark.settled = marks.clone().all(|m| m.settled);
            p.mark.since = marks.filter_map(|m| m.since.clone()).next();
        }
        Some(out)
    }

    /// The status in words, saying what the assistant should do.
    pub fn text(&self, now: u64) -> String {
        let seen = self.places.iter().filter(|p| p.mark.seen).count();
        let n = self.places.len();
        // Said for one place too: whether the user went there.
        let places = format!(
            ", {seen} of {n} place{} seen",
            if n == 1 { "" } else { "s" }
        );
        let asked = ago_said(self.asked, now);
        let mut s = match self.answer {
            Answer::Open if self.windows_shown == 0 => format!(
                "Not seen: no UI was open when it was asked ({asked}). Do not wait for it: carry on, and tell the user in your reply."
            ),
            Answer::Open => format!(
                "Not answered yet (asked {asked}, shown in {} window{}{places}). Do not wait or ask again: carry on, and mention it in your reply to the user.",
                self.windows_shown,
                if self.windows_shown == 1 { "" } else { "s" }
            ),
            Answer::Later => format!("The user put it off for later{places}."),
            Answer::Dismissed => format!("The user dismissed it{places}."),
            Answer::Done => format!("The user went through it{places}."),
            Answer::Withdrawn => "Withdrawn.".into(),
            Answer::Stale => {
                "Stale: before the user looked, every place was settled (reviewed or removed)."
                    .into()
            }
        };
        if let (Some(t), Answer::Dismissed | Answer::Done) = (self.answered, self.answer) {
            s.push_str(&format!(" Answered {}.", ago_said(t, now)));
        }
        for p in &self.places {
            if let Some(since) = &p.mark.since {
                s.push_str(&format!("\n- {}: {since}", p.label));
            }
        }
        s
    }
}

/// The arguments of `tyr point` and `tyr_point`.
const ARGS: [&str; 9] = [
    "item",
    "file",
    "line",
    "perspective",
    "targets",
    "message",
    "project",
    "status",
    "withdraw",
];

/// Refuse an argument `tyr_point` does not take, and a name a place of its kind does not
/// have.
pub fn only_known(args: &Value) -> Result<()> {
    super::ops::only_known(args, &ARGS)?;
    // The command line passes the list as JSON text; one that is none is refused later.
    let listed = match &args["targets"] {
        Value::String(t) => serde_json::from_str(t).unwrap_or_default(),
        v => v.clone(),
    };
    for (k, place) in listed.as_array().into_iter().flatten().enumerate() {
        let Some(kind) = (KINDS.iter()).find(|x| Some(x.name) == place["kind"].as_str()) else {
            continue;
        };
        let known: Vec<&str> = (kind.fields.iter().map(|f| f.0))
            .chain(["kind", "note"])
            .collect();
        // Its two ends as `link` names them.
        let mut place = place.clone();
        if let (Some(m), "link") = (place.as_object_mut(), kind.name) {
            m.remove("from");
            m.remove("to");
        }
        super::ops::only_known(&place, &known).map_err(|e| {
            let name = kind.name;
            err!(InvalidInput, "place {} ({name}): {}", k + 1, e.message)
        })?;
    }
    Ok(())
}

/// The places and the message `args` ask for, as `tyr point` and `tyr_point` take them:
/// `item`, `file`, `line` and `perspective` make one place (in that order before
/// `targets`), `targets` gives any number of any kind. Notes and the message are cut to
/// their length; a request naming nothing, too many places or an unknown kind is refused.
pub fn targets_of(args: &Value) -> Result<(Vec<Target>, Option<String>)> {
    let s = |k: &str| args[k].as_str().map(str::to_string);
    let has = |k: &str| !args[k].is_null();
    // What the command line refuses as conflicting, refused here too (MCP, HTTP).
    for (a, b) in [("item", "file"), ("perspective", "file")] {
        if has(a) && has(b) {
            return Err(err!(
                InvalidInput,
                "give `{a}` or `file`, not both: list both places in `targets` to show both"
            ));
        }
    }
    if has("line") && !has("file") {
        return Err(err!(
            InvalidInput,
            "`line` is a line of `file`: give the file too"
        ));
    }
    if args["line"].as_u64() == Some(0) {
        return Err(err!(InvalidInput, "lines are counted from 1"));
    }
    let mut out = Vec::new();
    let persp = s("perspective");
    if let Some(item) = s("item") {
        out.push(Target {
            place: Place::Item {
                item,
                perspective: persp.clone().filter(|p| p != "browse"),
            },
            note: None,
        });
    } else if let Some(file) = s("file") {
        out.push(Target {
            place: Place::Document {
                file,
                line: args["line"].as_u64().map(|l| l as usize),
            },
            note: None,
        });
    } else if let Some(perspective) = persp.clone() {
        out.push(Target {
            place: Place::Perspective { perspective },
            note: None,
        });
    }
    let listed = match &args["targets"] {
        Value::Null => Vec::new(),
        // The command line passes the list as JSON text.
        Value::String(t) => serde_json::from_str::<Vec<Value>>(t)
            .map_err(|e| err!(InvalidInput, "--targets is not a JSON list of places: {e}"))?,
        Value::Array(a) => a.clone(),
        _ => return Err(err!(InvalidInput, "targets must be a list of places")),
    };
    for (k, v) in listed.into_iter().enumerate() {
        let kind = v["kind"].as_str().unwrap_or("").to_string();
        if !KINDS.iter().any(|x| x.name == kind.as_str()) {
            return Err(err!(
                InvalidInput,
                "place {}: unknown kind '{kind}': one of {}",
                k + 1,
                KINDS.iter().map(|x| x.name).collect::<Vec<_>>().join(", ")
            ));
        }
        let mut t: Target = serde_json::from_value(v)
            .map_err(|e| err!(InvalidInput, "place {} ({kind}): {e}", k + 1))?;
        t.note = t.note.map(|n| cut(&n, MAX_NOTE));
        match &mut t.place {
            Place::Document { line: Some(0), .. } => {
                return Err(err!(
                    InvalidInput,
                    "place {}: lines are counted from 1",
                    k + 1
                ));
            }
            Place::Change { base: Some(b), .. } => *b = cut(b, MAX_NAME),
            _ => {}
        }
        out.push(t);
    }
    if out.is_empty() {
        return Err(err!(
            InvalidInput,
            "give a place to show: an item, a file, a perspective, or a list of places in targets"
        ));
    }
    if out.len() > MAX_PLACES {
        return Err(err!(
            InvalidInput,
            "{} places: at most {MAX_PLACES} in one request",
            out.len()
        ));
    }
    for t in &out {
        check_place(&t.place)?;
    }
    let message = s("message")
        .filter(|m| !m.trim().is_empty())
        .map(|m| cut(&m, MAX_MESSAGE));
    Ok((out, message))
}

/// What can be refused without the project: a perspective or a problem place naming
/// nothing.
fn check_place(p: &Place) -> Result<()> {
    let persp = match p {
        Place::Item {
            perspective: Some(x),
            ..
        } if x != "browse" && x != "doc" => {
            return Err(err!(
                InvalidInput,
                "an item is shown in browse or doc, not '{x}'"
            ));
        }
        Place::Perspective { perspective } => Some(perspective),
        Place::Problems {
            item: None,
            file: None,
        } => {
            return Err(err!(
                InvalidInput,
                "a problems place names an item or a file"
            ));
        }
        _ => None,
    };
    if let Some(x) = persp
        && !PERSPECTIVES.contains(&x.as_str())
    {
        return Err(err!(
            InvalidInput,
            "unknown perspective '{x}': one of {}",
            PERSPECTIVES.join(", ")
        ));
    }
    Ok(())
}

/// `s` cut to `n` characters, ending in "…" when cut.
fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut t: String = s.chars().take(n - 1).collect();
    t.push('…');
    t
}

/// The JSON Schema of `targets`: one flat object with the fields of every kind of
/// [`KINDS`], the kinds' own fields in words. No `oneOf` of six objects: that takes three
/// times the bytes, and not every client passes one on. [`targets_of`] checks each place.
pub fn targets_schema() -> Value {
    let mut props = serde_json::Map::new();
    let names: Vec<&str> = KINDS.iter().map(|k| k.name).collect();
    props.insert(
        "kind".into(),
        json!({"type": "string", "enum": names, "description": kinds_in_words()}),
    );
    for (name, ty, _) in KINDS.iter().flat_map(|k| k.fields) {
        props.entry(*name).or_insert_with(|| json!({"type": ty}));
    }
    props["perspective"]["description"] =
        json!("For an item: browse (default) or doc; for a perspective: any.");
    props["base"]["description"] = json!("The version to compare with (default: the last commit).");
    props.insert(
        "note".into(),
        json!({"type": "string", "description": "What to look for (≤ 300 characters)."}),
    );
    json!({
        "type": "array",
        "maxItems": MAX_PLACES,
        "description": "The places, in order. `link`: a link to review, as written on `item`; `change`: an item's diff; `problems`: the check's findings for an item or file.",
        "items": {"type": "object", "properties": props, "required": ["kind"]},
    })
}

/// The fields each kind takes, optional ones in brackets: "document: file, [line]; …".
fn kinds_in_words() -> String {
    let kinds: Vec<String> = (KINDS.iter())
        .map(|k| format!("{}: {}", k.name, k.fields_in_words()))
        .collect();
    kinds.join("; ")
}

/// The kinds for the help: "  item         an item, in Browse …".
pub fn kinds_help() -> String {
    KINDS
        .iter()
        .map(|k| format!("  {:<12} {}: {}\n", k.name, k.fields_in_words(), k.about))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="91ee3aa9-c5f2-4ecf-b4cf-edc34339a54a" type="unittest">
    /// Every kind of place goes to JSON and back as `kind` and its fields, with its note;
    /// a kind a newer tyr sends is read as unknown, not refused, while a request naming
    /// one is refused with the kinds listed, as are arguments that contradict each other.
    /// The shorthand makes one place before the listed ones; the message and notes are cut
    /// to their length. The schema names every kind and its fields, and a place without a
    /// field its kind needs is refused with a message naming it.
    /// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_and_arguments() {
        let all = [
            Place::Item {
                item: "SW-1".into(),
                perspective: Some("doc".into()),
            },
            Place::Document {
                file: "a.md".into(),
                line: Some(4),
            },
            Place::Perspective {
                perspective: "check".into(),
            },
            Place::Link {
                item: "SW-1".into(),
                link_type: "refines".into(),
                target: "SYS-2".into(),
            },
            Place::Change {
                item: "SW-1".into(),
                base: None,
            },
            Place::Problems {
                item: None,
                file: Some("a.md".into()),
            },
        ];
        assert_eq!(all.len(), KINDS.len());
        for (p, k) in all.iter().zip(KINDS) {
            assert_eq!(p.kind(), k.name);
            let t = Target {
                place: p.clone(),
                note: Some("look".into()),
            };
            let v = serde_json::to_value(&t).unwrap();
            assert_eq!(v["kind"], k.name);
            assert_eq!(serde_json::from_value::<Target>(v).unwrap(), t);
        }
        assert_eq!(all[3].label(), "SW-1 refines → SYS-2");
        assert_eq!(all[4].label(), "changes in SW-1");
        assert_eq!(all[1].label(), "a.md:4");
        // A newer kind reaches an older window as unknown.
        let t: Target =
            serde_json::from_value(json!({"kind": "baseline", "name": "v2", "note": "n"})).unwrap();
        assert_eq!(t.place, Place::Unknown);
        // What contradicts itself is refused, not dropped.
        for bad in [
            json!({"item": "SW-1", "file": "a.md"}),
            json!({"perspective": "check", "file": "a.md"}),
            json!({"item": "SW-1", "line": 3}),
            json!({"file": "a.md", "line": 0}),
            json!({"targets": [{"kind": "document", "file": "a.md", "line": 0}]}),
        ] {
            assert!(targets_of(&bad).is_err(), "{bad}");
        }
        let e = targets_of(&json!({"targets": [{"kind": "baseline"}]})).unwrap_err();
        assert!(e.message.contains("one of item, document"), "{}", e.message);

        let long = "x".repeat(MAX_MESSAGE + 5);
        let (ts, m) = targets_of(&json!({
            "item": "SW-1",
            "message": long,
            "targets": [{"kind": "change", "item": "SW-2", "note": "n".repeat(400)}],
        }))
        .unwrap();
        assert_eq!(ts[0].place.label(), "SW-1");
        assert_eq!(ts[1].place.label(), "changes in SW-2");
        assert_eq!(ts[1].note.as_ref().unwrap().chars().count(), MAX_NOTE);
        assert!(m.unwrap().ends_with('…'));
        // The command line gives the list as text.
        let (ts, _) =
            targets_of(&json!({"targets": "[{\"kind\":\"document\",\"file\":\"a.md\"}]"})).unwrap();
        assert_eq!(ts.len(), 1);
        for bad in [
            json!({}),
            json!({"perspective": "nowhere"}),
            json!({"targets": [{"kind": "problems"}]}),
            json!({"item": "SW-1", "perspective": "log"}),
            json!({"targets": vec![json!({"kind": "perspective", "perspective": "check"}); 21]}),
        ] {
            assert!(targets_of(&bad).is_err(), "{bad}");
        }
        // The schema only requires `kind`: a place without a field its kind needs is refused
        // here, by number, kind and field.
        for k in KINDS {
            for (field, ..) in k.fields.iter().filter(|(_, _, req)| *req) {
                let mut place = json!({"kind": k.name});
                for (other, ty, _) in k.fields.iter().filter(|(n, ..)| n != field) {
                    place[*other] = if *ty == "integer" {
                        json!(1)
                    } else {
                        json!("x")
                    };
                }
                let e = targets_of(&json!({"targets": [place]})).unwrap_err();
                assert!(
                    e.message.contains(&format!("place 1 ({})", k.name))
                        && e.message.contains(&format!("`{field}`")),
                    "{}",
                    e.message
                );
            }
        }
        // The schema names every kind and every field, and says which kind takes which.
        let schema = &targets_schema()["items"]["properties"];
        let about = schema["kind"]["description"].as_str().unwrap();
        for k in KINDS {
            assert!(
                schema["kind"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(k.name))
            );
            assert!(about.contains(&format!("{}: ", k.name)), "{about}");
            for (field, ty, _) in k.fields {
                assert_eq!(schema[*field]["type"], *ty, "{field}");
            }
        }
    }

    /// <tyr-item id="5f512dae-c45a-41ed-b5e6-8f913658b8f9" type="unittest">
    /// The status tells an open request no UI showed from one not answered yet, says not
    /// to wait, counts the places seen (one too) and names what changed since, its ages in
    /// the UIs' words ("just now", "30 s ago"); the next place is the first neither seen
    /// nor settled.
    /// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
    /// </tyr-item>
    #[test]
    fn status_in_words() {
        let mark = |seen, since: Option<&str>| Mark {
            seen,
            since: since.map(str::to_string),
            settled: false,
        };
        let mut st = Status {
            request: "r".into(),
            answer: Answer::Open,
            asked: 1000,
            answered: None,
            windows_shown: 0,
            places: vec![
                PlaceStatus {
                    label: "SW-1".into(),
                    mark: mark(true, None),
                },
                PlaceStatus {
                    label: "changes in SW-2".into(),
                    mark: mark(false, Some("changed since")),
                },
            ],
        };
        assert!(st.text(1000 + 7200).starts_with("Not seen: no UI was open"));
        st.windows_shown = 1;
        let t = st.text(1000 + 7200);
        assert!(
            t.contains("asked 2 h ago, shown in 1 window, 1 of 2 places seen"),
            "{t}"
        );
        assert!(t.contains("Do not wait"), "{t}");
        assert!(t.contains("- changes in SW-2: changed since"), "{t}");
        st.answer = Answer::Done;
        assert!(st.text(0).starts_with("The user went through it, 1 of 2"));
        // One place: whether it was seen is said too.
        st.places.truncate(1);
        assert!(
            st.text(0)
                .starts_with("The user went through it, 1 of 1 place seen.")
        );

        let mut r = PointRequest {
            request: "r".into(),
            project: "_".into(),
            from: "a".into(),
            asked: 0,
            message: Some("\n## **Changed** the `budget`\nmore".into()),
            targets: vec![
                Target {
                    place: Place::Perspective {
                        perspective: "check".into(),
                    },
                    note: None,
                };
                3
            ],
            marks: vec![mark(true, None), mark(false, None), mark(false, None)],
            answer: Answer::Open,
        };
        r.marks[1].settled = true;
        assert_eq!(r.next(), Some(2));
        assert_eq!(r.what(), "3 places");
        assert_eq!(r.headline().as_deref(), Some("Changed the budget"));
        assert_eq!(ago_said(0, 3), "just now");
        assert_eq!(ago_said(0, 30), "30 s ago");
        assert_eq!(ago_said(0, 90_000), "1 d ago");
    }

    /// <tyr-item id="6d1e0f7a-8b2c-4d39-a5e4-0c7b9f3d2a18" type="unittest">
    /// The statuses of one request held by several UIs merge into one.
    ///
    /// The statuses of one request held by several UIs merge into one: the strongest
    /// answer wins, withdrawn wins over all and stale only when every UI says so, a place
    /// is seen if any UI saw it, and the windows that showed it are summed.
    /// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
    /// </tyr-item>
    #[test]
    fn statuses_of_several_uis_merge() {
        let st = |answer, windows_shown, seen| Status {
            request: "r".into(),
            answer,
            asked: 100,
            answered: None,
            windows_shown,
            places: vec![PlaceStatus {
                label: "SW-1".into(),
                mark: Mark {
                    seen,
                    since: None,
                    settled: answer == Answer::Stale,
                },
            }],
        };
        assert!(Status::merge(Vec::new()).is_none());
        let m = Status::merge(vec![
            st(Answer::Open, 1, true),
            st(Answer::Done, 0, false),
            st(Answer::Stale, 2, false),
        ])
        .unwrap();
        assert_eq!((m.answer, m.windows_shown), (Answer::Done, 3));
        assert!(m.places[0].mark.seen);
        assert!(!m.places[0].mark.settled);
        let answer = |all: Vec<Answer>| {
            Status::merge(all.into_iter().map(|a| st(a, 1, false)).collect())
                .unwrap()
                .answer
        };
        assert_eq!(
            answer(vec![Answer::Later, Answer::Dismissed]),
            Answer::Dismissed
        );
        assert_eq!(
            answer(vec![Answer::Done, Answer::Withdrawn]),
            Answer::Withdrawn
        );
        assert_eq!(answer(vec![Answer::Stale, Answer::Open]), Answer::Open);
        assert_eq!(answer(vec![Answer::Stale, Answer::Stale]), Answer::Stale);
    }
}
