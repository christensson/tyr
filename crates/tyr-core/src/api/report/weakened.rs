//! What a change of the model makes weaker, in words, for the tool owner to read in
//! `tyr report` (ADR 0041).

use std::collections::BTreeMap;

use crate::api::Workspace;
use crate::diagnostic::Severity;
use crate::graph::World;
use crate::known_gaps::{FILE, KnownGaps, Missing};
use crate::model::{
    EventSourceType, Exception, FieldKind, ItemType, LinkRule, Model, ScopeRule, split_qualified,
};

/// A link rule of the old model, how it is named, and the same rule in the new one, when it
/// is still there.
type Pair<'a> = (String, &'a LinkRule, Option<&'a LinkRule>);

/// Each link rule of `old` with the same rule in `new`; of several of one name each is named
/// by its number, as the changed lines name it: `verifies#2`.
fn pairs<'a>(old: &'a Model, new: &'a Model) -> Vec<Pair<'a>> {
    let same_key =
        |a: &LinkRule, b: &LinkRule| a.name == b.name && a.from == b.from && a.to == b.to;
    let named = |m: &'a Model, name: &str| -> Vec<&'a LinkRule> {
        m.links.iter().filter(|x| x.name == name).collect()
    };
    // How many rules of `m` have the name and types of `x`.
    let alike = |m: &Model, x: &LinkRule| m.links.iter().filter(|y| same_key(x, y)).count();
    let find = |(at, o): (usize, &'a LinkRule)| {
        // The rule of the same name and types (the second such for the second), else, of the
        // rules of its name left over in both, the one in the same place: its types changed.
        let nth = old.links[..at].iter().filter(|x| same_key(x, o)).count();
        let (was, is) = (named(old, &o.name), named(new, &o.name));
        let same = (is.iter().copied()).filter(|n| same_key(n, o)).nth(nth);
        let over = |list: &[&'a LinkRule], other: &Model| -> Vec<&'a LinkRule> {
            (list.iter().enumerate())
                .filter(|(i, x)| {
                    list[..*i].iter().filter(|y| same_key(x, y)).count() >= alike(other, x)
                })
                .map(|(_, x)| *x)
                .collect()
        };
        let same = same.or_else(|| {
            let k = (over(&was, new).iter()).position(|x| std::ptr::eq(*x, o))?;
            over(&is, old).get(k).copied()
        });
        let place = |list: &[&LinkRule], x: &LinkRule| {
            (list.iter().position(|y| std::ptr::eq(*y, x))).map_or(1, |i| i + 1)
        };
        let name = match was.len().max(is.len()) {
            0 | 1 => o.name.clone(),
            _ => {
                let at = same.map_or_else(|| place(&was, o), |n| place(&is, n));
                format!("{}#{at}", o.name)
            }
        };
        (name, o, same)
    };
    old.links.iter().enumerate().map(find).collect()
}

/// The exceptions of `list` whose query `other` does not have.
fn not_in<'a>(list: &'a [Exception], other: &[Exception]) -> Vec<&'a Exception> {
    (list.iter())
        .filter(|x| !other.iter().any(|y| y.items == x.items))
        .collect()
}

/// What changed from one list of known gaps to the other, in lines, and the gaps accepted
/// since with their reasons (ADR 0065), named as `at`, the project at the head, does. A gap
/// whose reason alone changed is no new one.
pub(super) fn known_gaps_changed(
    [old, new]: [&KnownGaps; 2],
    at: &Workspace,
) -> (Vec<String>, Vec<String>) {
    // By what is missing, in the order of the lists: each item with its reason.
    type Listed<'a> = Vec<(&'a Missing, BTreeMap<(Option<&'a str>, &'a str), &'a str>)>;
    fn listed(list: &KnownGaps) -> Listed<'_> {
        let mut out: Listed = Vec::new();
        for e in &list.entries {
            let k = (out.iter().position(|(m, _)| m.same(&e.missing))).unwrap_or_else(|| {
                out.push((&e.missing, BTreeMap::new()));
                out.len() - 1
            });
            let items = (e.items.iter()).map(|l| (l.project.as_deref(), l.id.as_str()));
            out[k].1.extend(items.map(|i| (i, e.reason.as_str())));
        }
        out
    }
    let (was, is) = (listed(old), listed(new));
    let none = BTreeMap::new();
    let find = |list: &'_ Listed, m: &Missing| list.iter().position(|(x, _)| x.same(m));
    let w = at.snapshot().world();
    let name = |(project, id): (Option<&str>, &str)| {
        let item = (project.map_or(Some(0), |p| w.index_of(p)))
            .and_then(|k| Some((k, *w.member(k)?.graph.by_id.get(id)?)))
            .map(|(project, item)| crate::graph::ItemRef { project, item });
        match (item, project) {
            (Some(r), _) => at.name_across(r),
            (None, Some(p)) => format!("{p}:{}", crate::scan::short_id(id)),
            (None, None) => crate::scan::short_id(id).to_string(),
        }
    };
    let names = |items: &[(Option<&str>, &str)]| {
        const SHOWN: usize = 50;
        let shown: Vec<String> = items.iter().take(SHOWN).map(|&i| name(i)).collect();
        match items.len().saturating_sub(SHOWN) {
            0 => shown.join(", "),
            n => format!("{} and {n} more", shown.join(", ")),
        }
    };
    let (mut lines, mut accepted) = (Vec::new(), Vec::new());
    for (missing, now) in &is {
        let what = format!("known gaps of '{}'", missing.words());
        let before = find(&was, missing).map_or(&none, |k| &was[k].1);
        let mut more: Vec<(&str, Vec<_>)> = Vec::new();
        let mut reworded: Vec<(&str, Vec<_>)> = Vec::new();
        for (item, reason) in now {
            let to = match before.get(item) {
                None => &mut more,
                Some(r) if r != reason => &mut reworded,
                Some(_) => continue,
            };
            match to.iter_mut().find(|(r, _)| r == reason) {
                Some((_, items)) => items.push(*item),
                None => to.push((reason, vec![*item])),
            }
        }
        let fewer = before.keys().filter(|i| !now.contains_key(*i)).count();
        let added: usize = more.iter().map(|(_, items)| items.len()).sum();
        if added + fewer > 0 {
            let (a, b) = (before.len(), now.len());
            lines.push(format!(
                "{what}: {a} → {b} ({added} added, {fewer} taken off)"
            ));
        }
        for (reason, items) in &more {
            let n = items.len();
            accepted.push(format!("{what}: {n} more: {}: {reason}", names(items)));
        }
        for (reason, items) in &reworded {
            lines.push(format!("{what}: reason of {} now: {reason}", names(items)));
        }
    }
    for (missing, before) in &was {
        if find(&is, missing).is_none() {
            let (what, n) = (missing.words(), before.len());
            lines.push(format!("known gaps of '{what}': {n} → 0 ({n} taken off)"));
        }
    }
    if new.problems.is_empty() != old.problems.is_empty() {
        lines.push(match new.problems.is_empty() {
            true => format!("{FILE} can be read again"),
            false => format!("{FILE} has a mistake in it, and accepts nothing"),
        });
    }
    (lines, accepted)
}

/// `text` in a code span: a backtick inside would end it.
fn code(text: &str) -> String {
    format!("`{}`", crate::model::query_line(text).replace('`', "'"))
}

/// The exceptions of link rules that `new` changed both ways, some added and some dropped
/// (a changed query is one of each), in words: neither weaker nor stricter by itself, so
/// that the items of `w`, the project with the model `new`, are counted.
pub(super) fn exceptions_changed(old: &Model, new: &Model, w: &World) -> Vec<String> {
    let mut out = Vec::new();
    for (name, o, n) in pairs(old, new) {
        let Some(n) = n else { continue };
        for (what, incoming) in [("require_incoming", true), ("require_outgoing", false)] {
            let (a, b) = (o.exceptions(incoming), n.exceptions(incoming));
            let added = not_in(b, a);
            if added.is_empty() || not_in(a, b).is_empty() {
                continue;
            }
            let items = |n: usize| format!("{n} more item{}", if n == 1 { "" } else { "s" });
            let counts = match crate::exceptions::moved(w, n, incoming, a) {
                Ok((more, fewer)) => format!("excuses {} and {fewer} fewer", items(more)),
                Err(why) => format!("its exceptions changed (items not counted: {why})"),
            };
            let now: Vec<String> = (added.iter())
                .map(|x| format!("{}: {}", code(&x.items), x.reason))
                .collect();
            out.push(format!(
                "links[{name}].{what}: {counts}, now where {}",
                now.join("; and where ")
            ));
        }
    }
    // What a run is not meant to judge, likewise: how many depends on the runs.
    for o in &old.events {
        let Some(n) = new.event_type(&o.name) else {
            continue;
        };
        let added = scopes_not_in(&n.out_of_scope, &o.out_of_scope);
        if added.is_empty() || scopes_not_in(&o.out_of_scope, &n.out_of_scope).is_empty() {
            continue;
        }
        let now: Vec<String> = added.into_iter().map(scope_words).collect();
        out.push(format!(
            "events[{}].out_of_scope: its rules changed (which results that leaves out depends \
             on the run), now {}",
            o.name,
            now.join("; and ")
        ));
    }
    out
}

/// The `out_of_scope` rules of `list` that `other` does not have, whatever their reasons.
fn scopes_not_in<'a>(list: &'a [ScopeRule], other: &[ScopeRule]) -> Vec<&'a ScopeRule> {
    (list.iter())
        .filter(|r| !(other.iter()).any(|x| x.items == r.items && x.sources == r.sources))
        .collect()
}

/// An `out_of_scope` rule in words, with its reason.
fn scope_words(r: &ScopeRule) -> String {
    let runs = match &r.sources {
        Some(s) => format!("runs where {}", code(s)),
        None => "every run".to_string(),
    };
    format!("{} in {runs}: {}", code(&r.items), r.reason)
}

/// What `new` no longer asks of a run's events that `old` did: an event type that judges
/// removed, or its outcome, a value more that passes or one that no longer fails, a link no
/// longer followed, a result no longer expected.
fn events_weakened(old: &Model, new: &Model, out: &mut Vec<String>) {
    for o in &old.events {
        let Some(was) = &o.outcome else { continue };
        let name = &o.name;
        let Some(n) = new.event_type(name) else {
            out.push(format!("event type '{name}' was removed, with its outcome"));
            continue;
        };
        let Some(is) = &n.outcome else {
            out.push(format!(
                "events[{name}].outcome was removed: its events are only listed"
            ));
            continue;
        };
        for (list, other, says) in [
            (&is.pass, &was.pass, "pass also takes"),
            (&was.fail, &is.fail, "fail no longer takes"),
            (&was.through, &is.through, "through no longer follows"),
        ] {
            let these: Vec<&str> = (list.iter())
                .filter(|v| !other.contains(v))
                .map(String::as_str)
                .collect();
            if !these.is_empty() {
                out.push(format!(
                    "events[{name}].outcome.{says} {}",
                    these.join(", ")
                ));
            }
        }
        // With some dropped too, it is no weakening by itself ([`exceptions_changed`]).
        if !scopes_not_in(&o.out_of_scope, &n.out_of_scope).is_empty() {
            continue;
        }
        for r in scopes_not_in(&n.out_of_scope, &o.out_of_scope) {
            out.push(format!(
                "events[{name}] no longer expects a result of {}",
                scope_words(r)
            ));
        }
    }
}

/// The runs that `new` no longer expects a result in and `old` did (`expect_each`, ADR 0055):
/// an event source gone, a field that no longer makes runs different, a value fewer, or an
/// event type that judges and no longer takes the source.
fn runs_weakened(old: &Model, new: &Model, out: &mut Vec<String>) {
    for o in (old.event_sources.iter()).filter(|s| !s.expect_each.is_empty()) {
        let name = &o.name;
        let Some(n) = new.event_source(name) else {
            out.push(format!(
                "event source '{name}' was removed: a result is no longer expected in each {}",
                o.expect_each.join(", ")
            ));
            continue;
        };
        let (kept, gone): (Vec<&String>, Vec<&String>) =
            (o.expect_each.iter()).partition(|f| n.expect_each.contains(f));
        if !gone.is_empty() {
            let gone: Vec<&str> = gone.into_iter().map(String::as_str).collect();
            out.push(format!(
                "event_sources[{name}].expect_each no longer names {}: a result from one of them is enough",
                gone.join(", ")
            ));
        }
        for f in kept {
            let values = |s: &EventSourceType| {
                (s.field(f).and_then(|d| d.fixed_values())).unwrap_or_default()
            };
            let now = values(n);
            let fewer: Vec<String> = (values(o).into_iter())
                .filter(|v| !now.contains(v))
                .map(|v| v.as_str().map_or(v.to_string(), str::to_string))
                .collect();
            if !fewer.is_empty() {
                out.push(format!(
                    "event_sources[{name}]: no result is expected any more in runs with {f} {}",
                    fewer.join(", ")
                ));
            }
        }
        for e in (old.events.iter()).filter(|e| e.outcome.is_some() && e.from_source(name)) {
            if (new.event_type(&e.name))
                .is_some_and(|x| x.outcome.is_some() && !x.from_source(name))
            {
                out.push(format!(
                    "events[{}].sources no longer takes {name}, in each of whose runs a result was expected",
                    e.name
                ));
            }
        }
    }
}

/// What makes more items count as decided, or counts them no more (`done:`, ADR 0063): a value
/// more that means done, in a type of this model or a taken one, a type that names none any
/// more, and an item type that `new` no longer has, no longer counts or counts by another type.
fn done_weakened(old: &Model, new: &Model, out: &mut Vec<String>) {
    let more = |a: &[String], b: &[String]| -> Vec<String> {
        b.iter().filter(|v| !a.contains(v)).cloned().collect()
    };
    let say = |place: &str, v: &str| format!("{place}.done: {} counts as done now", code(v));
    let field = |t: &str, f: &str| new.item_type(t).and_then(|t| t.field(f));
    // The types by which some item type is counted before and has its field after: what changed
    // in one is said once, not of each item type.
    let kept: Vec<&str> = (old.counted_fields())
        .filter(|(t, f)| field(&t.name, &f.name).is_some_and(|g| g.enum_type == f.enum_type))
        .filter_map(|(_, f)| f.enum_type.as_deref())
        .collect();
    for o in (old.done_types.iter()).filter(|t| kept.contains(&t.path.as_str())) {
        let Some(n) = new.done_types.iter().find(|n| n.path == o.path) else {
            continue;
        };
        if n.done.is_empty() {
            out.push(format!(
                "{}.done: gone: its items are no longer counted",
                n.shown
            ));
        }
        out.extend(more(&o.done, &n.done).iter().map(|v| say(&n.shown, v)));
    }
    for (t, f) in old.counted_fields() {
        let place = format!("items[{}].{}", t.name, f.name);
        let counted = (new.counted_fields()).any(|(x, g)| x.name == t.name && g.name == f.name);
        match field(&t.name, &f.name) {
            // Said of the type above.
            Some(g) if g.enum_type == f.enum_type && (counted || g.done.is_empty()) => {}
            Some(g) if counted => {
                out.extend(more(&f.done, &g.done).iter().map(|v| say(&place, v)));
            }
            _ => out.push(format!("{place}: no longer counted")),
        }
    }
}

/// `items` quoted, for a message.
fn quoted(items: &[&str]) -> String {
    let all: Vec<String> = items.iter().map(|i| format!("\"{i}\"")).collect();
    all.join(", ")
}

/// What `check --strict` no longer asks of the text of an item type: words, as
/// [`crate::check::strict`] reads them, so that one entry in another's place that asks as much
/// is none.
fn wording_weakened(o: &ItemType, n: &ItemType, out: &mut Vec<String>) {
    let at = &o.name;
    let gone = |a: &'_ [String], b: &[String]| -> Vec<String> {
        a.iter().filter(|w| !b.contains(w)).cloned().collect()
    };
    let refs = |all: &[String]| quoted(&all.iter().map(String::as_str).collect::<Vec<_>>());
    // One of them is enough: a word more lets more texts through, and none asks for nothing.
    if !o.required_words.is_empty() {
        let more = gone(&n.required_words, &o.required_words);
        if n.required_words.is_empty() {
            out.push(format!(
                "items[{at}].required_words was removed: no text needs one of {} any more",
                refs(&o.required_words)
            ));
        } else if !more.is_empty() {
            out.push(format!(
                "items[{at}].required_words is also met by {}",
                refs(&more)
            ));
        }
        let fewer = gone(&o.required_words, &n.required_words);
        if o.one_requirement && !n.one_requirement {
            out.push(format!(
                "items[{at}].one_requirement was turned off: several requirements in one item are not told any more"
            ));
        } else if o.one_requirement && !n.required_words.is_empty() && !fewer.is_empty() {
            out.push(format!(
                "items[{at}].required_words no longer has {}: one_requirement does not count a sentence with it any more",
                refs(&fewer)
            ));
        }
    }
    let phrase = |p: &str| -> Vec<String> {
        (p.split(|c: char| !c.is_alphanumeric()))
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    // A phrase is still refused where one of its words, or of its parts, is.
    let kept: Vec<Vec<String>> = (n.forbidden_words.iter().map(|p| phrase(p)))
        .filter(|p| !p.is_empty())
        .collect();
    let let_through: Vec<&str> = (o.forbidden_words.iter())
        .filter(|p| {
            let p = phrase(p);
            let refused = |k: &Vec<String>| p.windows(k.len()).any(|part| part == &k[..]);
            !p.is_empty() && !kept.iter().any(refused)
        })
        .map(String::as_str)
        .collect();
    if !let_through.is_empty() {
        out.push(format!(
            "items[{at}].forbidden_words no longer has {}",
            quoted(&let_through)
        ));
    }
    // A paragraph that starts with the longer start has the shorter too.
    let not_asked: Vec<&str> = (o.required_paragraphs.iter())
        .filter(|p| !(n.required_paragraphs.iter()).any(|q| crate::check::starts_with(q, p)))
        .map(String::as_str)
        .collect();
    if !not_asked.is_empty() {
        out.push(format!(
            "items[{at}].required_paragraphs no longer has {}",
            quoted(&not_asked)
        ));
    }
    // What such a paragraph holds is no requirement of its own (`one_requirement`).
    let not_counted: Vec<&str> = (n.required_paragraphs.iter())
        .filter(|_| o.one_requirement && n.one_requirement && !n.required_words.is_empty())
        .filter(|q| !(o.required_paragraphs.iter()).any(|p| crate::check::starts_with(q, p)))
        .map(String::as_str)
        .collect();
    if !not_counted.is_empty() {
        out.push(format!(
            "items[{at}].required_paragraphs also has {}: one_requirement does not count a sentence there any more",
            quoted(&not_counted)
        ));
    }
}

/// Where items of a type may stand now that they might not: a file type or path more, or any.
fn places_opened(o: &ItemType, n: &ItemType, out: &mut Vec<String>) {
    let at = &o.name;
    for (what, a, b) in [("files", &o.files, &n.files), ("paths", &o.paths, &n.paths)] {
        if a.is_empty() {
            continue;
        }
        if b.is_empty() {
            out.push(format!(
                "items[{at}].{what} was removed: its items may be in any {}",
                if what == "files" { "file type" } else { "path" }
            ));
            continue;
        }
        let more: Vec<&str> = (b.iter().filter(|p| !a.contains(p)))
            .filter(|p| {
                what == "files" || {
                    // One that the new globs take: only that shows that more is allowed.
                    let more = |e: &String| n.allows_path(e) && !o.allows_path(e);
                    example_paths(p).iter().any(more)
                }
            })
            .map(String::as_str)
            .collect();
        if !more.is_empty() {
            out.push(format!(
                "items[{at}].{what} also allows {}",
                more.join(", ")
            ));
        }
    }
}

/// Paths the glob `p` may match, with names no model has: where `p` allows one that the old
/// globs do not, it allows more. Several names, as a class may take some and not others.
fn example_paths(p: &str) -> Vec<String> {
    ["zqxj", "ZQ", "7", "-_", "\u{e9}"]
        .iter()
        .flat_map(|name| paths_with(p, name))
        .collect()
}

/// [`example_paths`] with `name` for each `*`.
fn paths_with(p: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open = vec![p.to_string()];
    while let Some(p) = open.pop() {
        // Each of `{a,b}`, the innermost first; characters of a class (`[a-c]`, `[!a]`).
        let within = |a: char, b: char| {
            let at = if a == '{' { p.rfind(a) } else { p.find(a) }?;
            let mut from = at + 1;
            if a == '[' {
                // A `]` that stands first in a class is one of it, also after a `!`.
                let rest = &p[from..];
                let not = rest.starts_with(['!', '^']) as usize;
                from += not + rest[not..].chars().next().map_or(0, char::len_utf8);
            }
            Some((at, from + p[from..].find(b)?))
        };
        if let Some((at, end)) = within('{', '}') {
            let parts = p[at + 1..end].split(',');
            open.extend(parts.map(|part| format!("{}{part}{}", &p[..at], &p[end + 1..])));
        } else if let Some((at, end)) = within('[', ']') {
            let one = |c| format!("{}{c}{}", &p[..at], &p[end + 1..]);
            open.extend(of_class(&p[at + 1..end]).into_iter().map(one));
        } else {
            let first = name.chars().next().map_or(String::new(), String::from);
            // `**/x` and `x/**` match with no directory too.
            for p in [
                p.replace("**/", "").replace("**", name),
                p.replace("**", &format!("{name}/{name}/{name}")),
            ] {
                out.push(p.replace('*', name).replace('?', &first));
            }
        }
    }
    out
}

/// Characters of the class `[class]`: the ends and the middle of each range; of a negated one,
/// some that it does not name.
fn of_class(class: &str) -> Vec<char> {
    let (not, class) = match class.strip_prefix(['!', '^']) {
        Some(rest) => (true, rest),
        None => (false, class),
    };
    let all: Vec<char> = class.chars().collect();
    let (mut ranges, mut n) = (Vec::new(), 0);
    while n < all.len() {
        let (to, taken) = match all.get(n + 1..n + 3) {
            Some(&['-', to]) => (to, 3),
            _ => (all[n], 1),
        };
        ranges.push((all[n], to));
        n += taken;
    }
    if not {
        let some = ['z', 'a', 'm', 'Z', 'A', '7', '0', '-', '_', '\u{e9}'];
        let named = |c: &char| ranges.iter().any(|(a, b)| a <= c && c <= b);
        return some.into_iter().filter(|c| !named(c)).collect();
    }
    let mut out: Vec<char> = (ranges.iter())
        .flat_map(|&(a, b)| {
            let middle = char::from_u32((a as u32 + b as u32) / 2);
            [Some(a), middle, Some(b)].into_iter().flatten()
        })
        .collect();
    out.dedup();
    out
}

/// The links that `check` warned of outside the selections (`link-outside-selection`) and that
/// a rule of `new` marks as meant so, whether the rule was changed or written beside another.
fn leaves_selection(old: &Model, new: &Model, out: &mut Vec<String>) {
    // Whether two rules of one name allow a common link into another project.
    let meet = |a: &LinkRule, b: &LinkRule| {
        let from = |t: &String| b.allows_from(t);
        let to = |t: &String| {
            b.allows_to(t)
                || split_qualified(t)
                    .is_some_and(|(p, ty)| ty == "*" && b.external_projects().contains(&p))
        };
        (a.from.is_empty() || b.from.is_empty() || a.from.iter().any(from))
            && (a.to.iter().filter(|t| split_qualified(t).is_some())).any(to)
    };
    for (k, n) in new
        .links
        .iter()
        .enumerate()
        .filter(|(_, n)| n.outside_selection)
    {
        let was = |marked: bool| {
            (old.links.iter()).filter(move |o| o.name == n.name && o.outside_selection == marked)
        };
        // Marked before for every type it names now.
        let before = was(true).any(|o| {
            (o.from.is_empty() || !n.from.is_empty() && n.from.iter().all(|t| o.allows_from(t)))
                && (n.to.iter().filter(|t| split_qualified(t).is_some())).all(|t| o.allows_to(t))
        });
        if before || !was(false).any(|o| meet(n, o)) {
            continue;
        }
        let name = match new.links.iter().filter(|x| x.name == n.name).count() {
            1 => n.name.clone(),
            _ => {
                let nth = new.links[..k].iter().filter(|x| x.name == n.name).count();
                format!("{}#{}", n.name, nth + 1)
            }
        };
        out.push(format!(
            "links[{name}].outside_selection was turned on: a link to an item that no selection includes is not told any more"
        ));
    }
}

/// The rules of `new` weaker than in `old`, in words: a required link no longer required
/// or only warned about, a reviewed link type no longer reviewed, a required field no
/// longer required or gone, a link type with a rule removed, a run's events that need to
/// show less, items that count as decided for less, a text, field or place less restricted.
pub(super) fn weakened(old: &Model, new: &Model) -> Vec<String> {
    let mut out = Vec::new();
    for o in (old.externals.iter()).filter(|o| o.version.is_some()) {
        if (new.externals.iter()).any(|n| n.id == o.id && n.version.is_none()) {
            out.push(format!(
                "externals[{}].version was removed: a copy of another version is not told any more",
                o.id
            ));
        }
    }
    for (name, o, n) in pairs(old, new) {
        let Some(n) = n else {
            if o.require_incoming.is_some() || o.require_outgoing.is_some() || o.review {
                out.push(match new.links.iter().any(|x| x.name == o.name) {
                    true => format!("links[{name}] was removed"),
                    false => format!("link type '{}' was removed, with its rules", o.name),
                });
            }
            continue;
        };
        for (what, a, b) in [
            ("require_incoming", o.require_incoming, n.require_incoming),
            ("require_outgoing", o.require_outgoing, n.require_outgoing),
        ] {
            match (a, b) {
                (Some(_), None) => {
                    out.push(format!("links[{name}].{what} was turned off"));
                }
                (Some(Severity::Error), Some(Severity::Warning)) => {
                    out.push(format!("links[{name}].{what} became warn"));
                }
                _ => {}
            }
        }
        if o.review && !n.review {
            out.push(format!("links[{name}].review was turned off"));
        }
        // More link names meet a rule.
        for (what, on, a, b) in [
            (
                "require_incoming",
                n.require_incoming.is_some(),
                &o.incoming_any_of,
                &n.incoming_any_of,
            ),
            (
                "require_outgoing",
                n.require_outgoing.is_some(),
                &o.outgoing_any_of,
                &n.outgoing_any_of,
            ),
        ] {
            let more: Vec<&str> = (b.iter())
                .filter(|l| !a.contains(l))
                .map(String::as_str)
                .collect();
            if on && !more.is_empty() {
                out.push(format!(
                    "links[{name}].{what} is also met by {}",
                    more.join(", ")
                ));
            }
        }
        // More items excepted: the rule asks for less, and `tyr events` too, also where
        // the link is not required (`severity: off`). With some dropped too, it is no
        // weakening by itself ([`exceptions_changed`]).
        for (what, incoming) in [("require_incoming", true), ("require_outgoing", false)] {
            let (a, b) = (o.exceptions(incoming), n.exceptions(incoming));
            if !not_in(a, b).is_empty() {
                continue;
            }
            for x in not_in(b, a) {
                out.push(format!(
                    "links[{name}].{what} no longer asks for the link where {}: {}",
                    code(&x.items),
                    x.reason
                ));
            }
        }
        // A rule over fewer types: the types dropped no longer need the link.
        let ruled = o.require_incoming.is_some() || o.require_outgoing.is_some() || o.review;
        for (end, a, b) in [("from", &o.from, &n.from), ("to", &o.to, &n.to)] {
            let dropped: Vec<&str> = (a.iter())
                .filter(|t| !b.contains(t))
                .map(String::as_str)
                .collect();
            if ruled && !dropped.is_empty() && !b.is_empty() {
                out.push(format!(
                    "links[{name}].{end} no longer names {}",
                    dropped.join(", ")
                ));
            }
        }
    }
    leaves_selection(old, new, &mut out);
    if old.broken_links.is_some() && new.broken_links.is_none() {
        out.push(
            "broken_links was turned off: a link that leads nowhere is not told any more"
                .to_string(),
        );
    }
    for t in (old.items.iter()).filter(|t| t.test_function) {
        if (new.item_type(&t.name)).is_some_and(|n| !n.test_function) {
            out.push(format!(
                "items[{}].test_function was turned off: an item whose test is gone is not told any more",
                t.name
            ));
        }
    }
    for o in &old.event_sources {
        let Some(n) = new.event_source(&o.name) else {
            continue;
        };
        if let (Some(field), None) = (&o.commit, &n.commit) {
            out.push(format!(
                "event_sources[{}].fields[{field}].role: commit was removed: a run of another commit is not told any more",
                o.name
            ));
        }
    }
    for t in &old.items {
        if let Some(n) = new.item_type(&t.name) {
            wording_weakened(t, n, &mut out);
            places_opened(t, n, &mut out);
        }
        if new.item_type(&t.name).is_none() && t.fields.iter().any(|f| f.required) {
            out.push(format!(
                "item type '{}' was removed, with its required fields",
                t.name
            ));
            continue;
        }
        for f in &t.fields {
            let Some(n) = new.item_type(&t.name).and_then(|n| n.field(&f.name)) else {
                continue;
            };
            let was = match &f.kind {
                FieldKind::Enum(_) => Some("one of its values"),
                FieldKind::Pattern(_) => Some("a text of its pattern"),
                _ => None,
            };
            let free = matches!(
                n.kind,
                FieldKind::String | FieldKind::Text | FieldKind::Markdown
            );
            if let Some(was) = was.filter(|_| free) {
                out.push(format!(
                    "items[{}].fields[{}] takes any text, no longer only {was}",
                    t.name, f.name
                ));
            }
            if f.unique && !n.unique {
                out.push(format!(
                    "items[{}].fields[{}] is no longer unique",
                    t.name, f.name
                ));
            }
            if f.suspect && !n.suspect {
                out.push(format!(
                    "items[{}].fields[{}].suspect was turned off: a change to it no longer makes links suspect",
                    t.name, f.name
                ));
            }
        }
        for f in t.fields.iter().filter(|f| f.required) {
            match new.item_type(&t.name).and_then(|n| n.field(&f.name)) {
                None if new.item_type(&t.name).is_some() => {
                    out.push(format!(
                        "items[{}].fields[{}], required, was removed",
                        t.name, f.name
                    ));
                }
                Some(n) if !n.required => {
                    out.push(format!(
                        "items[{}].fields[{}] is no longer required",
                        t.name, f.name
                    ));
                }
                _ => {}
            }
        }
    }
    events_weakened(old, new, &mut out);
    runs_weakened(old, new, &mut out);
    done_weakened(old, new, &mut out);
    // Files no longer read: their items are no longer checked.
    for f in &old.files {
        match new.files.iter().find(|n| n.name == f.name) {
            None => out.push(format!(
                "file type '{}' was removed: its files are no longer read",
                f.name
            )),
            Some(n) => {
                let dropped: Vec<&str> = (f.extensions.iter())
                    .filter(|e| !n.extensions.contains(e))
                    .map(String::as_str)
                    .collect();
                if !dropped.is_empty() {
                    out.push(format!(
                        "files[{}] no longer reads {}",
                        f.name,
                        dropped.join(", ")
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::model::Model;
    use std::path::Path;

    fn model(text: &str) -> Model {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml")).unwrap()
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c09" type="unittest">
    /// A model that no longer names the version of a project it still uses is weaker; naming
    /// one, naming another, and not using the project any more are not.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_version_no_longer_named_weakens() {
        let names = |entry: &str| {
            model(&format!(
                "id: t/a\nexternals:\n  - {{id: t/up{entry}}}\nitems:\n  - name: test\n"
            ))
        };
        let (one, two, none) = (names(", version: v1"), names(", version: v2"), names(""));
        assert_eq!(
            super::weakened(&one, &none),
            ["externals[t/up].version was removed: a copy of another version is not told any more"]
        );
        assert!(super::weakened(&none, &one).is_empty());
        assert!(super::weakened(&one, &two).is_empty());
        let gone = model("id: t/a\nitems:\n  - name: test\n");
        assert!(super::weakened(&one, &gone).is_empty());
    }

    /// <tyr-item id="3b9e6f1d-58c2-4a07-9d41-c7e02f6a8b35" type="unittest">
    /// An item type whose items need no longer stand at a test function is named as weaker;
    /// one that asks for it now, or that is gone, is not.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn test_functions_no_longer_asked_for() {
        let asks = |more: &str| {
            model(&format!(
                "items:\n  - {{name: test{more}}}\n  - name: other\n"
            ))
        };
        let (on, off) = (asks(", test_function: true"), asks(""));
        assert_eq!(
            super::weakened(&on, &off),
            [
                "items[test].test_function was turned off: an item whose test is gone is not told any more"
            ]
        );
        assert!(super::weakened(&off, &on).is_empty());
        assert!(super::weakened(&on, &model("items:\n  - name: other\n")).is_empty());
    }

    /// <tyr-item id="e4c0b7a5-93d1-4f6e-a2c8-5f1d7b9e3a60" type="unittest">
    /// A wording rule that asks for less is named as weaker: a required word more, or none left,
    /// `one_requirement` off or counting fewer words, a forbidden word or a required paragraph
    /// taken out. The way back is not, nor a change that asks for as much: another order or
    /// case, a word in place of a phrase that has it, a longer start in place of a shorter.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_weaker_wording_rule_is_named() {
        const NONE: [String; 0] = [];
        let m = |rules: &str| model(&format!("items:\n  - {{name: req{rules}}}\n"));
        let weaker = |a: &str, b: &str| super::weakened(&m(a), &m(b));
        let one = |a: &str, b: &str, says: &str| {
            assert_eq!(weaker(a, b), [format!("items[req].{says}")]);
            assert_eq!(weaker(b, a), NONE, "{b} to {a}");
        };
        let words = |w: &str| format!(", required_words: [{w}]");
        one(
            &words("shall"),
            &words("shall, may"),
            "required_words is also met by \"may\"",
        );
        one(
            &words("shall"),
            "",
            "required_words was removed: no text needs one of \"shall\" any more",
        );
        let single = |w: &str| format!("{}, one_requirement: true", words(w));
        one(
            &single("shall"),
            &words("shall"),
            "one_requirement was turned off: several requirements in one item are not told any more",
        );
        // Of two words: fewer texts pass, and fewer sentences are counted.
        assert_eq!(
            weaker(&single("shall, must"), &single("shall")),
            [
                "items[req].required_words no longer has \"must\": one_requirement does not count a sentence with it any more"
            ]
        );
        let not = |w: &str| format!(", forbidden_words: [{w}]");
        one(
            &not("easily, as appropriate"),
            &not("easily"),
            "forbidden_words no longer has \"as appropriate\"",
        );
        let starts = |w: &str| format!(", required_paragraphs: [{w}]");
        one(
            &starts("'Why:', 'How:'"),
            &starts("'How:'"),
            "required_paragraphs no longer has \"Why:\"",
        );
        // A paragraph asked for is not counted as a requirement: one more, fewer sentences.
        let counted = |p: &str| format!("{}{}", single("shall"), starts(p));
        assert_eq!(
            weaker(&counted("'Why:'"), &counted("'Why:', 'Note:'")),
            [
                "items[req].required_paragraphs also has \"Note:\": one_requirement does not count a sentence there any more"
            ]
        );
        for (a, b) in [
            (counted("'Why:'"), counted("'Why:', 'Why: since'")),
            (starts("'Why:'"), starts("'Why:', 'Note:'")),
            (words("shall, must"), words("must, Shall")),
            (not("easily, as appropriate"), not("Appropriate, EASILY")),
            (starts("'Why:'"), starts("'**Why:** since'")),
            (String::new(), single("shall")),
        ] {
            assert_eq!(weaker(&a, &b), NONE, "{a} to {b}");
        }
        // All at once, and an item type that is gone.
        let all = [single("shall"), not("easily"), starts("'Why:'")].concat();
        assert_eq!(weaker(&all, "").len(), 4);
        assert!(super::weakened(&m(&all), &model("items:\n  - name: other\n")).is_empty());
    }

    /// <tyr-item id="1a7c9f42-6e0b-4d85-b3f9-c24e8d5a7b16" type="unittest">
    /// A type whose items may stand in more places is named as weaker, not one whose new globs
    /// match only what the old did; as an enum or pattern that any text is taken for now, and an
    /// event source with no field of `role: commit` any more. A commit in another field, one
    /// pattern for another and a stricter field are not.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_place_a_value_and_a_commit_less_restricted() {
        let m = |rules: &str| model(&format!("items:\n  - {{name: req{rules}}}\n"));
        let weaker = |a: &str, b: &str| super::weakened(&m(a), &m(b));
        const NONE: [String; 0] = [];
        let paths = |p: &str| format!(", paths: [{p}]");
        for (a, b, says) in [
            ("a/**", "a/**, b/**", "also allows b/**"),
            ("a/**", "b/**", "also allows b/**"),
            ("a/*.md", "'a/*'", "also allows a/*"),
            ("'a/x[12].md'", "'a/x?.md'", "also allows a/x?.md"),
            ("'x[a-c]'", "'x[a-z]'", "also allows x[a-z]"),
            ("'{a,b}/*'", "'{a,c}/*'", "also allows {a,c}/*"),
            ("'a/[a-z]*.md'", "a/*.md", "also allows a/*.md"),
            ("'[az].md'", "'[a-z].md'", "also allows [a-z].md"),
            ("'[!a-z].md'", "'[!a-c].md'", "also allows [!a-c].md"),
        ] {
            let says = format!("items[req].paths {says}");
            assert_eq!(weaker(&paths(a), &paths(b)), [says], "{a} to {b}");
        }
        for (a, b) in [
            ("a/**", "a/b/**"),
            // `*` matches a `/` too.
            ("a/*.md", "'a/**/*.md'"),
            ("a/**", "'a/{b,c}/*.md', a/d.md"),
            ("'**/*.md'", "'*.md', 'a/**/x-[ab].md'"),
            ("'{a,b}/*'", "a/*"),
            ("a/**, b/**", "b/**, a/**"),
            ("'[!z]*/*.md'", "'[!z]*/a*.md'"),
            ("a/*.md", "'a/[a-z]*.md', 'a/[!é-].md', 'a/[]-].md'"),
            ("'[a-z].md'", "'[az].md'"),
            ("a/**", "'a/{}[]é].md'"),
        ] {
            assert_eq!(weaker(&paths(a), &paths(b)), NONE, "{a} to {b}");
        }
        assert_eq!(
            weaker(&paths("a/**"), ""),
            ["items[req].paths was removed: its items may be in any path"]
        );
        assert_eq!(weaker("", &paths("a/**")), NONE);
        let files = |f: &str| {
            model(&format!(
                "files:\n  - {{name: md, syntax: markdown, extensions: [.md]}}\n  - {{name: cpp, syntax: cpp, extensions: [.cpp]}}\nitems:\n  - {{name: req{f}}}\n"
            ))
        };
        let (md, both) = (files(", files: [md]"), files(", files: [cpp, md]"));
        assert_eq!(
            super::weakened(&md, &both),
            ["items[req].files also allows cpp"]
        );
        assert_eq!(
            super::weakened(&md, &files("")),
            ["items[req].files was removed: its items may be in any file type"]
        );
        assert_eq!(super::weakened(&both, &md), NONE);

        let field = |k: &str| format!(", fields: [{{name: asil, type: {k}}}]");
        let (list, digits) = (
            field("{type: enum, values: [a, b]}"),
            field("{type: pattern, regex: '[0-9]+'}"),
        );
        let any = "items[req].fields[asil] takes any text, no longer only";
        assert_eq!(
            weaker(&list, &field("string")),
            [format!("{any} one of its values")]
        );
        assert_eq!(
            weaker(&digits, &field("string")),
            [format!("{any} a text of its pattern")]
        );
        assert_eq!(weaker(&field("string"), &list), NONE);
        assert_eq!(weaker(&list, &digits), NONE);

        let runs = |fields: &str| {
            model(&format!(
                "items:\n  - name: req\nevent_sources:\n  - {{name: ci, fields: [{fields}]}}\n"
            ))
        };
        let commit = |name: &str| format!("{{name: {name}, type: string, role: commit}}");
        let (on, off) = (runs(&commit("sha")), runs("{name: sha, type: string}"));
        assert_eq!(
            super::weakened(&on, &off),
            [
                "event_sources[ci].fields[sha].role: commit was removed: a run of another commit is not told any more"
            ]
        );
        assert_eq!(super::weakened(&off, &on), NONE);
        assert_eq!(super::weakened(&on, &runs(&commit("rev"))), NONE);
    }

    /// <tyr-item id="d2f6c1a8-7b04-4e39-8c5d-3a9e0b7f4d15" type="unittest">
    /// A model that no longer asks for links that lead nowhere is named as weaker; one that asks
    /// for them now is not.
    /// <tyr-link type="verifies" target="13140b9d-c4c2-4f8b-ab10-c4906235a050"></tyr-link>
    /// </tyr-item>
    #[test]
    fn broken_links_no_longer_asked_for() {
        let asks = |more: &str| model(&format!("{more}items:\n  - name: test\n"));
        let (on, off) = (asks("broken_links: warn\n"), asks(""));
        let says = "broken_links was turned off: a link that leads nowhere is not told any more";
        assert_eq!(super::weakened(&on, &off), [says]);
        assert!(super::weakened(&off, &on).is_empty());
        // The model of a new project asks for them.
        let new = crate::model::starter_model(std::path::Path::new("/nowhere/x"), None);
        assert!(super::weakened(&model(&new), &off).contains(&says.to_string()));
    }

    /// <tyr-item id="a73da0fe-0096-4654-821e-8bd3f36a7d86" type="unittest">
    /// A value more that means done, a `done` that is gone, and an item type removed, no longer counted
    /// or counted by another type are named as weaker, once each; a value less, a `done`
    /// added and a new type are not, nor a type that counts no item. A change of one type hides
    /// no change of an item type that has another.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_counts_as_decided_for_less() {
        let m = |types: &str, field: &str| {
            model(&format!(
                "field_types:\n{types}items:\n  - name: req\n    fields: [{field}]\n"
            ))
        };
        let status =
            |done: &str| format!("  - {{name: status, type: enum, values: [a, b, c]{done}}}\n");
        let field = "{name: state, type: status}";
        let of = |done: &str| m(&status(done), field);
        let one = of(", done: [c]");
        let weaker = |new: &Model| super::weakened(&one, new);
        assert_eq!(
            weaker(&of(", done: [c, b]")),
            ["field_types[status].done: `b` counts as done now"]
        );
        assert_eq!(
            weaker(&of("")),
            ["field_types[status].done: gone: its items are no longer counted"]
        );
        assert!(super::weakened(&of(", done: [b, c]"), &one).is_empty());
        assert!(super::weakened(&of(""), &one).is_empty());
        let gone = ["items[req].state: no longer counted"];
        assert_eq!(
            weaker(&m(
                &status(", done: [c]"),
                "{name: state, type: status, multiple: true}"
            )),
            gone
        );
        assert_eq!(
            weaker(&m(&status(", done: [c]"), "{name: other, type: string}")),
            gone
        );
        let two = format!(
            "{}  - {{name: loose, type: enum, values: [a, b, c], done: [a, c]}}\n",
            status(", done: [c]")
        );
        assert_eq!(
            weaker(&m(&two, "{name: state, type: loose}")),
            ["items[req].state.done: `a` counts as done now"]
        );
        // Another type changed the same way in the same change hides none of them.
        let three = |status: &str, of: &str| {
            model(&format!(
                "field_types:\n  - {{name: status, type: enum, values: [a, b, c]{status}}}\n  - {{name: other, type: enum, values: [b, c], done: [c]}}\n  - {{name: loose, type: enum, values: [b, c], done: [c, b]}}\n  - {{name: plain, type: enum, values: [b, c]}}\nitems:\n  - {{name: req, fields: [{{name: state, type: status}}]}}\n{of}"
            ))
        };
        let need = |t: &str| format!("  - {{name: need, fields: [{{name: state, type: {t}}}]}}\n");
        let was = three(", done: [c]", &need("other"));
        assert_eq!(
            super::weakened(&was, &three(", done: [c, b]", &need("loose"))),
            [
                "field_types[status].done: `b` counts as done now",
                "items[need].state.done: `b` counts as done now"
            ]
        );
        assert_eq!(
            super::weakened(&was, &three("", &need("plain"))),
            [
                "field_types[status].done: gone: its items are no longer counted",
                "items[need].state: no longer counted"
            ]
        );
        // Removed, or renamed and counted by a wider type.
        let renamed = need("loose").replace("need", "need2");
        assert_eq!(
            super::weakened(&was, &three(", done: [c]", &renamed)),
            ["items[need].state: no longer counted"]
        );
        // A type that counts no item, before or after.
        let unused = |done: &str| m(&status(done), "{name: other, type: string}");
        assert!(super::weakened(&unused(", done: [c]"), &unused("")).is_empty());
        assert!(super::weakened(&unused(", done: [c]"), &unused(", done: [a, c]")).is_empty());
        // Written on the field.
        let inline = |done: &str| {
            m(
                "  - {name: other, type: string}\n",
                &format!("{{name: state, type: {{type: enum, values: [a, b], done: [{done}]}}}}"),
            )
        };
        assert_eq!(
            super::weakened(&inline("a"), &inline("a, b")),
            ["items[req].fields[state].type.done: `b` counts as done now"]
        );
    }

    /// <tyr-item id="c8ae8e7f-e92a-4ea8-936c-685d4e7ad94c" type="unittest">
    /// Weakened names what makes a model weaker: a rule met by more link names, a field
    /// no longer unique, a field whose change no longer makes links suspect, and a file
    /// type or extension no longer read; a stricter model names nothing.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn weakened_names_what_makes_a_model_weaker() {
        let old = model(concat!(
            "files:\n",
            "  - {name: cpp, syntax: cpp, extensions: [.cpp, .h]}\n",
            "  - {name: vhdl, extensions: [.vhd], comments: {line: [\"--\"]}}\n",
            "items:\n",
            "  - name: sys\n",
            "    fields:\n",
            "      - {name: code, type: string, unique: true}\n",
            "  - name: sw\n",
            "    fields:\n",
            "      - {name: asil, type: string}\n",
            "links:\n",
            "  - {name: refines, from: sw, to: sys, review: true, require_incoming: true}\n",
            "  - {name: derives, from: sw, to: sys}\n",
        ));
        let new = model(concat!(
            "files:\n",
            "  - {name: cpp, syntax: cpp, extensions: [.cpp]}\n",
            "items:\n",
            "  - name: sys\n",
            "    fields:\n",
            "      - {name: code, type: string}\n",
            "  - name: sw\n",
            "    fields:\n",
            "      - {name: asil, type: string, suspect: false}\n",
            "links:\n",
            "  - {name: refines, from: sw, to: sys, review: true,",
            " require_incoming: {any_of: [refines, derives]}}\n",
            "  - {name: derives, from: sw, to: sys}\n",
        ));
        let w = super::weakened(&old, &new);
        let has = |s: &str| w.iter().any(|l| l.contains(s));
        assert!(
            has("links[refines].require_incoming is also met by derives"),
            "{w:?}"
        );
        assert!(has("items[sys].fields[code] is no longer unique"), "{w:?}");
        assert!(
            has("items[sw].fields[asil].suspect was turned off"),
            "{w:?}"
        );
        assert!(has("file type 'vhdl' was removed"), "{w:?}");
        assert!(has("files[cpp] no longer reads .h"), "{w:?}");
        assert_eq!(w.len(), 5, "{w:?}");
        assert!(super::weakened(&new, &old).is_empty());
    }

    /// <tyr-item id="686de92e-ba99-4b15-af18-d42b2dc13d51" type="unittest">
    /// `outside_selection` turned on at a link rule is a weaker rule, also by a new rule beside
    /// one that allowed such links without it; turned off, kept, on a new link type, or for a
    /// project or item type that the old rule did not allow, it is none.
    /// <tyr-link type="verifies" target="3add3c17-a60a-458a-97cf-1b7c86f2fbef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_let_out_of_the_selection_weakens() {
        let model = |links: &str| {
            let d = tempfile::tempdir().unwrap();
            let path = d.path().join("tyr-model.yaml");
            let text = format!(
                "id: p/own\nexternals: [{{id: p/a, path: ../a}}, {{id: p/b, path: ../b}}]\nitems: [{{name: order}}, {{name: need}}]\nlinks:\n{links}"
            );
            std::fs::write(&path, text).unwrap();
            crate::model::Model::load(&path).unwrap()
        };
        let said = |old: &str, new: &str| super::weakened(&model(old), &model(new));
        let on = |name: &str| {
            format!(
                "links[{name}].outside_selection was turned on: a link to an item that no selection includes is not told any more"
            )
        };
        let plain = "  - {name: replaces, from: order, to: 'p/a:req'}\n";
        let marked = "  - {name: replaces, from: order, to: 'p/a:req', outside_selection: true}\n";
        let none: [String; 0] = [];
        assert_eq!(said(plain, marked), [on("replaces")]);
        assert_eq!(said(marked, plain), none);
        assert_eq!(said(marked, marked), none);
        assert_eq!(said(plain, &format!("{plain}{marked}")), [on("replaces#2")]);
        let other = "  - {name: leaves, from: order, to: 'p/a:req', outside_selection: true}\n";
        assert_eq!(said(plain, &format!("{plain}{other}")), none);
        let need = "  - {name: replaces, from: need, to: 'p/a:req', outside_selection: true}\n";
        assert_eq!(said(plain, &format!("{plain}{need}")), none);
        let b = "  - {name: replaces, from: order, to: 'p/b:*', outside_selection: true}\n";
        assert_eq!(said(plain, &format!("{plain}{b}")), none);
        let wide = "  - {name: replaces, to: 'p/a:*', outside_selection: true}\n";
        assert_eq!(said(marked, wide), none);
        assert_eq!(
            said(
                &format!("{marked}  - {{name: replaces, from: need, to: 'p/a:req'}}\n"),
                wide
            ),
            [on("replaces")]
        );
    }

    /// <tyr-item id="7d6e578a-a42f-44bb-b5d4-316ebd688bc0" type="unittest">
    /// An exception added and a requirement turned off are weakenings; an exception
    /// removed is none, nor by itself one whose query changed.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_exception_weakens() {
        let model = |require: &str| {
            model(&format!(
                "items:\n  - name: req\n    fields: [{{name: by, type: string}}]\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, require_incoming: {require}}}\n"
            ))
        };
        let with = |query: &str, severity: &str| {
            model(&format!(
                "{{except: [{{items: '{query}', reason: Why.}}], severity: {severity}}}"
            ))
        };
        let says = |w: &[String], s: &str| w.iter().any(|l| l.contains(s));
        let (none, one) = (model("true"), with("by == \"a\"", "error"));
        let w = super::weakened(&none, &one);
        assert!(
            w.len() == 1 && says(&w, "no longer asks for the link where `by == \"a\"`"),
            "{w:?}"
        );
        assert!(super::weakened(&one, &none).is_empty());
        assert!(super::weakened(&one, &with("by == \"b\"", "error")).is_empty());
        // Two rules of one name and types: each is compared with its own.
        let two = |second: &str| {
            let first = "items:\n  - name: req\n    fields: [{name: by, type: string}]\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req, require_incoming: true}\n";
            self::model(&format!(
                "{first}  - {{name: verifies, from: test, to: req, require_incoming: {second}}}\n"
            ))
        };
        let except = "{except: [{items: 'by == \"a\"', reason: Why.}]}";
        let w = super::weakened(&two("true"), &two(except));
        assert!(
            w.len() == 1 && says(&w, "links[verifies#2].require_incoming no longer asks"),
            "{w:?}"
        );
        // One whose types changed too is the one left over, not a rule removed.
        let other = |second: &str| {
            self::model(&format!(
                "items:\n  - name: req\n  - name: need\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, require_incoming: true}}\n{second}"
            ))
        };
        let second = |to: &str, require: &str| {
            other(&format!(
                "  - {{name: verifies, from: test, to: {to}, require_incoming: {require}}}\n"
            ))
        };
        let w = super::weakened(&second("need", "true"), &second("[need, req]", "warn"));
        assert_eq!(w, ["links[verifies#2].require_incoming became warn"]);
        let w = super::weakened(&second("need", "true"), &other(""));
        assert_eq!(w, ["links[verifies#2] was removed"]);
        let w = super::weakened(&with("by == \"a\"", "warn"), &with("by == \"a\"", "off"));
        assert!(w.len() == 1 && says(&w, "require_incoming"), "{w:?}");
    }
    /// <tyr-item id="a8e19338-3c0f-4089-bcc8-253aa775128a" type="unittest">
    /// A changed query of an exception is named with how many more and fewer items it
    /// excuses, obsolete ones left out, also on a requirement of outgoing links; a query
    /// that fails on an item, before or after, counts nothing and says so. An exception
    /// only added, only dropped or only given another reason is not named.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn exceptions_changed_both_ways_are_counted() {
        use crate::api::Workspace;
        let text = |except: &str| {
            format!(
                "items:\n  - name: req\n    fields: [{{name: by, type: string}}]\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, require_incoming: {{except: [{except}]}}}}\n  - {{name: parent, from: req, to: req, require_outgoing: {{except: [{except}]}}}}\n"
            )
        };
        let x = |query: &str| format!("{{items: '{query}', reason: Why.}}");
        let d = tempfile::tempdir().unwrap();
        let item = |k: usize, attrs: &str| {
            format!(
                "<tyr-item id=\"0000000{k}-0000-4000-8000-000000000000\" type=\"req\" {attrs}>\nText {k}.\n</tyr-item>\n\n"
            )
        };
        let items = [
            item(1, "by=\"a\""),
            item(2, "by=\"b\""),
            item(3, "by=\"b\""),
            item(4, "by=\"b\" obsolete=\"true\""),
        ];
        std::fs::write(d.path().join("r.md"), items.concat()).unwrap();
        let changed = |old: &str, new: &str| {
            std::fs::write(d.path().join("tyr-model.yaml"), text(new)).unwrap();
            let ws = Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
            let snapshot = ws.snapshot();
            super::exceptions_changed(
                &model(&text(old)),
                &snapshot.project.model,
                &snapshot.world(),
            )
        };
        let (a, b, fails) = (x("by == \"a\""), x("by == \"b\""), x("int(by) > 3"));
        assert_eq!(
            changed(&a, &b),
            [
                "links[verifies].require_incoming: excuses 2 more items and 1 fewer, now where `by == \"b\"`: Why.",
                "links[parent].require_outgoing: excuses 2 more items and 1 fewer, now where `by == \"b\"`: Why.",
            ]
        );
        for (old, new) in [(&a, &fails), (&fails, &b)] {
            let w = changed(old, new);
            assert!(w.len() == 2 && w[0].contains("items not counted"), "{w:?}");
        }
        let both = format!("{a}, {b}");
        // Of a project not available, nothing is counted.
        let away = |query: &str| {
            format!(
                "id: t/a\nexternals:\n  - {{id: t/up, path: missing}}\nitems:\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: 't/up:req', require_incoming: {{except: [{}]}}}}\n",
                x(query)
            )
        };
        let up = tempfile::tempdir().unwrap();
        std::fs::write(up.path().join("tyr-model.yaml"), away("n < 3")).unwrap();
        let ws = Workspace::open(up.path(), crate::api::Access::ReadOnly).unwrap();
        let snapshot = ws.snapshot();
        let w = super::exceptions_changed(
            &model(&away("n < 5")),
            &snapshot.project.model,
            &snapshot.world(),
        );
        assert!(
            w.len() == 1
                && w[0].contains("items not counted: a project of theirs is not available"),
            "{w:?}"
        );
        let reworded = a.replace("Why", "Because");
        for (old, new) in [(&a, &both), (&both, &a), (&a, &reworded)] {
            assert!(changed(old, new).is_empty(), "{old} -> {new}");
        }
    }

    /// <tyr-item id="4393a0f2-32c0-4d7f-9391-6ede9e6cc874" type="unittest">
    /// Weaker rules for a run's events are named: a value more that passes, one that no
    /// longer fails, a link no longer followed, a new rule of what is out of scope, an
    /// outcome or its event type gone; the stricter way round, a reworded reason and an
    /// event type without an outcome name nothing.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn weakened_names_weaker_event_rules() {
        let types = "items:\n  - name: req\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req}\nevent_sources:\n  - name: run\n    default_event: note\n    fields: [{name: rig, type: string}]\nevents:\n  - {name: note, sources: [run], targets: [test]}\n";
        let run = |rest: &str| {
            model(&format!(
                "{types}  - name: testrun\n    sources: [run]\n    targets: [test]\n    fields: [{{name: status, type: string, required: true}}]\n{rest}"
            ))
        };
        let old = run(
            "    outcome: {field: status, pass: [passed], fail: [failed, error], through: [verifies]}\n    out_of_scope:\n      - {items: 'type == \"test\"', sources: 'rig == \"b\"', reason: Why.}\n",
        );
        let new = run(
            "    outcome: {field: status, pass: [passed, skipped], fail: [failed]}\n    out_of_scope:\n      - {items: 'type == \"test\"', sources: 'rig == \"b\"', reason: Because.}\n      - {items: 'type == \"test\"', reason: Everything.}\n      - {items: 'type == \"test\"', sources: 'rig == \"a\"', reason: No valve.}\n",
        );
        assert_eq!(
            super::weakened(&old, &new),
            [
                "events[testrun].outcome.pass also takes skipped",
                "events[testrun].outcome.fail no longer takes error",
                "events[testrun].outcome.through no longer follows verifies",
                "events[testrun] no longer expects a result of `type == \"test\"` in every run: Everything.",
                "events[testrun] no longer expects a result of `type == \"test\"` in runs where `rig == \"a\"`: No valve.",
            ]
        );
        assert!(super::weakened(&new, &old).is_empty());
        // One narrowed is dropped and added: named apart, not as weaker.
        let scope = |items: &str| {
            run(&format!(
                "    outcome: {{field: status, pass: [passed]}}\n    out_of_scope:\n      - {{items: '{items}', reason: Why.}}\n"
            ))
        };
        let (wide, narrow) = (scope("type == \"test\""), scope("type == \"test\" && true"));
        assert!(super::weakened(&wide, &narrow).is_empty());
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        let ws = crate::api::Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
        assert_eq!(
            super::exceptions_changed(&wide, &narrow, &ws.snapshot().world()),
            [
                "events[testrun].out_of_scope: its rules changed (which results that leaves out depends on the run), now `type == \"test\" && true` in every run: Why."
            ]
        );
        let listed = super::weakened(&old, &run(""));
        assert_eq!(
            listed,
            ["events[testrun].outcome was removed: its events are only listed"]
        );
        let gone = super::weakened(&old, &model(types));
        assert_eq!(gone, ["event type 'testrun' was removed, with its outcome"]);
    }

    /// <tyr-item id="d4395853-756d-4906-9b7c-b073332998ab" type="unittest">
    /// Fewer runs in which a result is expected are a weaker rule: an event source with
    /// `expect_each` gone, the key or a field of it dropped, a value fewer of such a field, an
    /// event type that no longer takes the source. More of them, another order and a source
    /// without the key name nothing.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn weakened_names_runs_no_longer_expected() {
        let run = |each: &str, machines: &str, sources: &str| {
            model(&format!(
                concat!(
                    "field_types:\n  - {{name: machine, type: enum, values: [{}]}}\n",
                    "items:\n  - name: test\nevent_sources:\n  - name: other\n",
                    "  - name: run\n    expect_each: [{}]\n",
                    "    fields: [{{name: machine, type: machine}}, {{name: winter, type: bool}}]\n",
                    "events:\n  - name: testrun\n    sources: [{}]\n    targets: [test]\n",
                    "    fields: [{{name: status, type: string}}]\n    outcome: {{field: status, pass: [passed]}}\n",
                ),
                machines, each, sources
            ))
        };
        let old = run("machine, winter", "a, b", "run");
        let same = run("winter, machine", "b, a, c", "run, other");
        assert!(super::weakened(&old, &same).is_empty());
        assert!(super::weakened(&run("", "a, b", "run"), &old).is_empty());
        assert!(super::weakened(&run("", "a, b", "run"), &run("", "a", "other")).is_empty());
        for (new, want) in [
            (
                run("machine", "a, b", "run"),
                "event_sources[run].expect_each no longer names winter: a result from one of them is enough",
            ),
            (
                run("", "a, b", "run"),
                "event_sources[run].expect_each no longer names machine, winter: a result from one of them is enough",
            ),
            (
                run("machine, winter", "a", "run"),
                "event_sources[run]: no result is expected any more in runs with machine b",
            ),
            (
                run("machine, winter", "a, b", "other"),
                "events[testrun].sources no longer takes run, in each of whose runs a result was expected",
            ),
        ] {
            assert_eq!(super::weakened(&old, &new), [want]);
        }
        let gone = model(
            "items:\n  - name: test\nevent_sources:\n  - name: other\nevents:\n  - {name: testrun, targets: [test], fields: [{name: status, type: string}], outcome: {field: status, pass: [passed]}}\n",
        );
        assert_eq!(
            super::weakened(&old, &gone),
            [
                "event source 'run' was removed: a result is no longer expected in each machine, winter"
            ]
        );
    }
}
