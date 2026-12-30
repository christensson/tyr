//! A conflict in the attributes of a tag, or with a field or a link in both of its sides:
//! joined as they stand, the first side's `>` would end the tag above what the other side
//! gives, and a field would stand there twice.

use std::ops::Range;

use super::sides::{Parts, listed};
use crate::parse::{AttrSpan, parse_attrs};
use crate::scan::{canonical_id, short_id};

/// How many names a message gives.
const NAMED: usize = 6;

/// A text with one side alone in each conflict, as tags are searched in it, and where its
/// opening tags begin.
pub(super) struct Alone {
    scan: String,
    tags: Vec<usize>,
}

/// Whether a field of this name takes several values.
pub(super) type Multiple<'a> = &'a dyn Fn(&str) -> bool;

/// The tag a conflict begins in, as one side has it.
struct Cut {
    at: usize,
    name: String,
    attrs: Vec<AttrSpan>,
    self_closing: bool,
    /// Where the tag ends; `None` when it does not parse.
    end: Option<usize>,
}

impl Cut {
    /// The value of `name`, wherever in the tag it stands.
    fn value(&self, name: &str) -> Option<&str> {
        let a = self.attrs.iter().find(|a| a.name == name)?;
        Some(&a.value)
    }
}

impl Alone {
    pub(super) fn new(scan: String) -> Alone {
        let tags = memchr::memmem::find_iter(scan.as_bytes(), b"<tyr-").collect();
        Alone { scan, tags }
    }

    fn name_end(&self, tag: usize) -> usize {
        let rest = &self.scan[tag + 1..];
        let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
        tag + 1 + len.unwrap_or(rest.len())
    }

    /// The opening tag that has not ended at `at`.
    fn cut(&self, at: usize) -> Option<Cut> {
        let before = self.tags.partition_point(|&t| t < at);
        let tag = self.tags[before.checked_sub(1)?];
        let from = self.name_end(tag);
        // What stands above the conflict is the beginning of a tag, and no end of it.
        let open = |e: String| e.contains("not closed") || e.contains("not terminated");
        if from > at || !parse_attrs(&self.scan[..at], from, false).is_err_and(open) {
            return None;
        }
        let read = parse_attrs(&self.scan, from, false).ok();
        let (attrs, self_closing, end) = match read {
            Some((attrs, closing, end)) => (attrs, closing, Some(end)),
            None => (Vec::new(), false, None),
        };
        Some(Cut {
            at: tag,
            name: self.scan[tag + 1..from].to_string(),
            attrs,
            self_closing,
            end,
        })
    }

    /// The fields and links in `r`: what tells each from another, and how it is named.
    fn nodes(&self, r: &Range<usize>) -> Vec<(String, String, bool)> {
        let from = self.tags.partition_point(|&t| t < r.start);
        (self.tags[from..].iter())
            .take_while(|&&t| t < r.end)
            .filter_map(|&t| {
                let end = self.name_end(t);
                let kind = &self.scan[t + 1..end];
                if !matches!(kind, "tyr-field" | "tyr-link") {
                    return None;
                }
                let (attrs, _, _) = parse_attrs(&self.scan, end, false).ok()?;
                let of = |name: &str| {
                    (attrs.iter().find(|a| a.name == name)).map(|a| a.value.trim().to_string())
                };
                Some(match kind {
                    "tyr-field" => {
                        let name = of("name")?;
                        (format!("field {name}"), name, true)
                    }
                    _ => {
                        let (link, target) = (of("type")?, of("target")?);
                        let project = of("project").unwrap_or_default();
                        let id = canonical_id(&target);
                        let shown = format!("the '{link}' link to {}", short_id(&id));
                        (format!("link {link} {project} {id}"), shown, false)
                    }
                })
            })
            .collect()
    }
}

/// ` (`owner` is on both sides: keep one value)`, and of fields that take several the values
/// of both; nothing without `names`.
fn on_both(names: &[String], multiple: Multiple) -> String {
    let (several, one): (Vec<&String>, Vec<&String>) =
        (names.iter().take(NAMED)).partition(|n| multiple(n));
    let said: Vec<String> = [
        (one, ["keep one value", "keep one value of each"]),
        (
            several,
            ["keep the values of both in it, each once, with commas between"; 2],
        ),
    ]
    .into_iter()
    .filter(|(names, _)| !names.is_empty())
    .map(|(names, keep)| {
        let (is, keep) = match names.len() {
            1 => ("is", keep[0]),
            _ => ("are", keep[1]),
        };
        let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        format!("{} {is} on both sides: {keep}", listed(&names))
    })
    .collect();
    match said.is_empty() {
        true => String::new(),
        false => format!(" ({})", said.join("; ")),
    }
}

/// The attributes that `a` and `b` both have, with other values.
pub(super) fn differing(a: &[(&str, &str)], b: &[(&str, &str)]) -> Vec<String> {
    (a.iter())
        .filter(|(n, v)| b.iter().any(|(m, w)| m == n && w != v))
        .map(|(n, _)| n.to_string())
        .collect()
}

/// The attributes in `r` of `one`'s text, from the tag that begins at `tag`.
fn values(one: &Alone, tag: usize) -> Vec<AttrSpan> {
    (parse_attrs(&one.scan, one.name_end(tag), false)).map_or(Vec::new(), |(a, ..)| a)
}

/// What the whole tags at `a` and `b` both give with other values, said at the end.
pub(super) fn both_tags(alone: &[Alone; 2], a: usize, b: usize, multiple: Multiple) -> String {
    let (x, y) = (values(&alone[0], a), values(&alone[1], b));
    fn pairs(v: &[AttrSpan]) -> Vec<(&str, &str)> {
        (v.iter().filter(|a| a.name != "id"))
            .map(|a| (a.name.as_str(), a.value.as_str()))
            .collect()
    }
    on_both(&differing(&pairs(&x), &pairs(&y)), multiple)
}

/// What to do about the conflict `all`, with the sides `p`, when it begins in a tag.
pub(super) fn in_tag(
    alone: &[Alone; 2],
    all: &Range<usize>,
    p: &Parts,
    delete: &str,
    multiple: Multiple,
    line: &dyn Fn(usize) -> usize,
    // The closing tag below the conflict, when one is next.
    below: Option<usize>,
) -> Option<String> {
    let (a, b) = (alone[0].cut(all.start)?, alone[1].cut(all.start)?);
    let at = line(a.at);
    // Attributes that tell one tag from another.
    let own: &[&str] = match a.name.as_str() {
        "tyr-item" => &["id"],
        "tyr-link" => &["target", "project", "type"],
        "tyr-field" => &["name"],
        "tyr-ref" => &["target", "project"],
        _ => &[],
    };
    let other = own.iter().find(|n| match (a.value(n), b.value(n)) {
        (Some(x), Some(y)) if **n == "id" => canonical_id(x) != canonical_id(y),
        (Some(x), Some(y)) => x != y,
        _ => false,
    });
    if let Some(name) = other {
        let (x, y) = (a.value(name)?, b.value(name)?);
        if a.name != "tyr-item" {
            return Some(format!(
                "both sides are in the `<{}>` tag at line {at}, with another `{name}` each: \
                 write two whole tags, or keep one side, and {delete}",
                a.name
            ));
        }
        let down = match below {
            Some(t) => format!(", and those below it to line {}", line(t)),
            None => String::new(),
        };
        return Some(format!(
            "its sides are two items, {} and {}, whose tags begin together at line {at}: write \
             each of them whole, one after the other, each to a closing `</tyr-item>` of its \
             own; the lines above the conflict from the heading or the code fence that \
             belongs to the tag{down}, belong to both; then {delete}",
            short_id(&canonical_id(x)),
            short_id(&canonical_id(y)),
        ));
    }
    let of = match (a.name.as_str(), a.value("id").or(b.value("id"))) {
        ("tyr-item", Some(id)) => format!("the tag of {} (line {at})", short_id(&canonical_id(id))),
        ("tyr-item", None) => format!("the tag of the item at line {at}"),
        (name, _) => format!("the `<{name}>` tag at line {at}"),
    };
    let within = |c: &Cut, r: &Range<usize>| -> Vec<(String, String)> {
        (c.attrs.iter().filter(|a| r.contains(&a.span.start)))
            .map(|a| (a.name.clone(), a.value.clone()))
            .collect()
    };
    let (x, y) = (within(&a, &p.first), within(&b, &p.second));
    fn pairs(v: &[(String, String)]) -> Vec<(&str, &str)> {
        v.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect()
    }
    let names = on_both(&differing(&pairs(&x), &pairs(&y)), multiple);
    let ends = |c: &Cut, r: &Range<usize>| c.end.filter(|e| r.contains(&(e - 1)));
    let (first, second) = (ends(&a, &p.first), ends(&b, &p.second));
    // Where the tag ends below the conflict for both, its `>` is not in question.
    let sign = match (first.is_some() || second.is_some(), a.self_closing) {
        (false, _) => "",
        (true, true) if b.self_closing => ", with one `/>` after the last",
        (true, _) => ", with one `>` after the last",
    };
    let more = |one: &Alone, end: Option<usize>, r: &Range<usize>| {
        end.is_some_and(|e| !one.scan[e..r.end].trim().is_empty())
    };
    let after = match more(&alone[0], first, &p.first) || more(&alone[1], second, &p.second) {
        true => "; below the tag keep what each side changed there, and what both have once",
        false => "",
    };
    Some(format!(
        "both sides are inside {of}: keep the attributes of both, each once{names}{sign}{after}; \
         then {delete}"
    ))
}

/// The fields and links that both sides hold, by name, to be kept only once: each stands once
/// in an item. Nothing without any.
pub(super) fn once(alone: &[Alone; 2], p: &Parts, multiple: Multiple) -> String {
    let (a, b) = (alone[0].nodes(&p.first), alone[1].nodes(&p.second));
    let mut names: Vec<String> = Vec::new();
    for (what, name, field) in &a {
        if !b.iter().any(|(w, ..)| w == what) {
            continue;
        }
        let said = match (field, multiple(name)) {
            (true, true) => format!("the field `{name}`, with the values of both in it,"),
            (true, false) => format!("the field `{name}`"),
            (false, _) => name.clone(),
        };
        if !names.contains(&said) {
            names.push(said);
        }
    }
    if names.is_empty() {
        return String::new();
    }
    let more = names.len().saturating_sub(NAMED);
    names.truncate(NAMED);
    if more > 0 {
        names.push(format!("{more} more"));
    }
    format!(", with {} only once", listed(&names))
}
