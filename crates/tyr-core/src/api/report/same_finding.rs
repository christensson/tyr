//! Which finding of one version is the same as one of another, for `tyr report --base`: by its
//! code, its item (by id) or file, what it stands at, and its message without places. An item is
//! told by its id, since its key may have changed, or be another item's now. What the finding
//! stands at, such as a link or a field, is always part of it: few messages say all of it, and a
//! new fault beside a repaired one would read as unchanged. In doubt two findings are two.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::api::Workspace;
use crate::diagnostic::{Code, Diagnostic};
use crate::graph::{ItemRef, World, unique_name};
use crate::refs::{Target, target};
use crate::scan::{Link, RawFieldValue, Ref, RefQuery};

/// A finding's identity across two versions: its code, its item or file, and what is said of what
/// it stands at.
pub(super) type Key = (String, String, String);

/// An item's project, file, line and column.
type Spot<'a> = (usize, &'a str, usize, usize);

/// What a finding may stand at, by its line and column.
#[derive(Clone, Copy)]
enum At<'a> {
    Link(&'a Link),
    Field(&'a RawFieldValue),
    Ref(&'a Ref),
    Query(&'a RefQuery),
    /// A list or table, by its place in the project's.
    List(usize),
}

/// What stands where in this project, made when a finding asks.
struct Places<'a> {
    at: HashMap<(&'a str, usize, usize), At<'a>>,
    /// The items of each file, in the order they start.
    items: HashMap<&'a str, Vec<usize>>,
    /// The documents by their path.
    docs: HashMap<&'a str, usize>,
    /// The references and queries of each list.
    of_list: HashMap<usize, Vec<At<'a>>>,
}

/// A version whose findings are compared, with what its names mean.
pub(super) struct Version<'a> {
    ws: &'a Workspace,
    world: World<'a>,
    /// The id behind each name that means another item, or none, in the other version, while its
    /// item is called otherwise there.
    means: HashMap<String, String>,
    /// How long these names are, the longest first.
    lengths: BTreeSet<std::cmp::Reverse<usize>>,
    /// The ids that several items of one project have in either version, as `PROJECT:ID`: an item
    /// with one is told by its name too.
    shared: Rc<HashSet<String>>,
    /// The end of the path of each file that a message may name, as [`without_places`] finds it.
    files: HashSet<&'a str>,
    places: OnceCell<Places<'a>>,
    /// The items of the other projects by project, file, line and column.
    external: OnceCell<HashMap<Spot<'a>, usize>>,
    /// Of the items that share an id, which of those in its file each is.
    nth: OnceCell<HashMap<ItemRef, usize>>,
    /// The lines of the list of known gaps.
    gaps: OnceCell<Vec<&'a str>>,
}

/// The ids that several items of one project have, as `PROJECT:ID` (`:ID` of this project).
fn shared_ids(ws: &Workspace) -> Vec<String> {
    let world = ws.snapshot().world();
    (world.members.iter().zip(&world.ids))
        .filter_map(|(m, pid)| Some((m.as_ref()?, pid.unwrap_or_default())))
        .flat_map(|(m, pid)| {
            let id = move |&i: &usize| format!("{pid}:{}", m.project.items[i].id);
            m.graph.copies.iter().map(id)
        })
        .collect()
}

/// The name that messages give each item of this project, by id; none for items that share an
/// id, of which it does not tell which is which.
fn names(ws: &Workspace) -> HashMap<&str, String> {
    let (project, graph) = (ws.project(), ws.graph());
    (project.items.iter().enumerate())
        .filter(|(i, it)| !it.id.is_empty() && !graph.shares_id(*i))
        .map(|(_, it)| (it.id.as_str(), unique_name(project, graph, it)))
        .collect()
}

/// The two versions `a` and `b`, to compare their findings.
pub(super) fn versions<'a>(a: &'a Workspace, b: &'a Workspace) -> [Version<'a>; 2] {
    let (in_a, in_b) = (names(a), names(b));
    fn by_name<'n>(names: &'n HashMap<&str, String>) -> HashMap<&'n str, &'n str> {
        (names.iter()).map(|(id, n)| (n.as_str(), *id)).collect()
    }
    let shared = Rc::new(shared_ids(a).into_iter().chain(shared_ids(b)).collect());
    let version =
        |ws: &'a Workspace, here: &HashMap<&str, String>, there: &HashMap<&str, String>| {
            let other = by_name(there);
            let means: HashMap<String, String> = (here.iter())
                .filter(|(id, name)| {
                    there.get(*id).is_some_and(|n| n != *name)
                        || other.get(name.as_str()).is_some_and(|of| of != *id)
                })
                .map(|(id, name)| (name.clone(), id.to_string()))
                .collect();
            let lengths = (means.keys()).map(|n| std::cmp::Reverse(n.len())).collect();
            let world = ws.snapshot().world();
            let model = &ws.project().model;
            let model_file = (model.model_path.file_name()).and_then(|n| n.to_str());
            let files = (world.members.iter().flatten())
                .flat_map(|m| {
                    let p: &'a crate::scan::Project = m.project;
                    (p.known_files.iter().map(String::as_str)).chain(p.documents())
                })
                .filter_map(path_end)
                .chain(model_file)
                .collect();
            Version {
                ws,
                world,
                means,
                lengths,
                shared: Rc::clone(&shared),
                files,
                places: OnceCell::new(),
                external: OnceCell::new(),
                nth: OnceCell::new(),
                gaps: OnceCell::new(),
            }
        };
    [version(a, &in_a, &in_b), version(b, &in_b, &in_a)]
}

/// What of a path stands before the `:LINE` of a place in a message: [`without_places`] stops at a space.
fn path_end(path: &str) -> Option<&str> {
    path.rsplit(|c: char| c.is_whitespace() || "'`()[]".contains(c))
        .next()
        .filter(|end| !end.is_empty())
}

impl<'a> Version<'a> {
    /// The [`Key`] of a finding of this version.
    pub(super) fn key(&self, d: &Diagnostic) -> Key {
        (
            d.code.as_str().to_string(),
            self.subject(d),
            self.message(d),
        )
    }

    fn places(&self) -> &Places<'a> {
        self.places.get_or_init(|| {
            let p: &'a crate::scan::Project = self.ws.project();
            let mut out = Places {
                at: HashMap::new(),
                items: HashMap::new(),
                docs: (p.docs.iter().enumerate())
                    .map(|(n, d)| (d.key.as_str(), n))
                    .collect(),
                of_list: HashMap::new(),
            };
            for (i, it) in p.items.iter().enumerate() {
                let file = it.file.as_str();
                out.items.entry(file).or_default().push(i);
                let links = it
                    .links
                    .iter()
                    .map(|l| ((file, l.line, l.col), At::Link(l)));
                let fields = (it.raw_fields.iter().filter(|f| f.node))
                    .map(|f| ((file, f.line, f.col), At::Field(f)));
                out.at.extend(links.chain(fields));
            }
            for of in out.items.values_mut() {
                of.sort_by_key(|&i| (p.items[i].line, p.items[i].col));
            }
            for (n, l) in p.lists.iter().enumerate() {
                out.at.insert((&l.file, l.line, l.col), At::List(n));
            }
            for r in &p.refs {
                out.at.insert((&r.file, r.line, r.col), At::Ref(r));
                if let Some(l) = r.list {
                    out.of_list.entry(l).or_default().push(At::Ref(r));
                }
            }
            for q in &p.queries {
                out.at.insert((&q.file, q.line, q.col), At::Query(q));
                out.of_list.entry(q.list).or_default().push(At::Query(q));
            }
            out
        })
    }

    /// The item of this project in which `d` stands.
    fn holder(&self, d: &Diagnostic) -> Option<usize> {
        let of = self.places().items.get(d.file.as_str())?;
        let items = &self.ws.project().items;
        let n = of.partition_point(|&i| {
            #[cfg(test)]
            crate::growth::step();
            (items[i].line, items[i].col) <= (d.line, d.col)
        });
        let i = of[n.checked_sub(1)?];
        (d.line <= items[i].end_line).then_some(i)
    }

    /// The item of another project that `d` is about: its file is given as `[PROJECT] FILE`.
    fn elsewhere(&self, d: &Diagnostic) -> Option<ItemRef> {
        let (pid, file) = d.file.strip_prefix('[')?.split_once("] ")?;
        let project = self.world.index_of(pid)?;
        let external = self.external.get_or_init(|| {
            let mut out = HashMap::new();
            for (k, m) in self.world.members.iter().enumerate().skip(1) {
                let Some(m) = m else { continue };
                let p: &'a crate::scan::Project = m.project;
                for (i, it) in p.items.iter().enumerate() {
                    out.insert((k, it.file.as_str(), it.line, it.col), i);
                }
            }
            out
        });
        let item = *external.get(&(project, file, d.line, d.col))?;
        Some(ItemRef { project, item })
    }

    /// The finding's item, by where it stands, else by its name; else its file.
    fn subject(&self, d: &Diagnostic) -> String {
        // It is of all its items: which of them closes it depends on the order of the files.
        if d.code == Code::LinkCycle {
            return String::new();
        }

        if let Some(i) = self.holder(d) {
            return self.identity(ItemRef::local(i));
        }
        if let Some(r) = self.elsewhere(d) {
            return self.identity(r);
        }
        match &d.item {
            Some(name) => self.item(name),
            None => format!("file {}", d.file),
        }
    }

    /// The item `r` as `PROJECT:ID`. One that shares its id is told by its name too, its file and
    /// which of them there it is; one without an id by all that is written of it.
    fn identity(&self, r: ItemRef) -> String {
        let (Some(m), it) = (self.world.member(r.project), self.world.item(r)) else {
            return String::new();
        };
        let pid = match r.is_local() {
            true => "",
            false => self.world.ids[r.project].unwrap_or_default(),
        };
        let of = format!("{pid}:{}", it.id);
        if it.id.is_empty() {
            let name = unique_name(m.project, m.graph, it);
            let links = it.links.iter().map(|l| self.named(At::Link(l)));
            let fields = it
                .raw_fields
                .iter()
                .map(|f| format!("{}={}", f.name, f.value));
            let written: Vec<String> = links.chain(fields).collect();
            return format!(
                "{of} {} {} {name} {} {}",
                it.file,
                it.item_type,
                it.data,
                written.join(" ")
            );
        }
        match self.shared.contains(&of) {
            true => {
                let nth = self.nth.get_or_init(|| self.nth()).get(&r);
                format!(
                    "{of} {} {} {nth:?}",
                    unique_name(m.project, m.graph, it),
                    it.file
                )
            }
            false => of,
        }
    }

    fn nth(&self) -> HashMap<ItemRef, usize> {
        let (mut out, mut with_id) = (HashMap::new(), HashMap::new());
        for (project, m) in self.world.members.iter().enumerate() {
            let pid = match project {
                0 => "",
                k => self.world.ids[k].unwrap_or_default(),
            };
            let items = m.iter().flat_map(|m| &m.project.items).enumerate();
            for (item, it) in items.filter(|(_, it)| !it.id.is_empty()) {
                let of = format!("{pid}:{}", it.id);
                if self.shared.contains(&of) {
                    let n: &mut usize = with_id.entry((of, &it.file)).or_default();
                    out.insert(ItemRef { project, item }, *n);
                    *n += 1;
                }
            }
        }
        out
    }

    /// The item that `name` or `PROJECT:NAME` is in this version ([`Self::identity`]); `name` where
    /// it finds none.
    fn item(&self, name: &str) -> String {
        let found = |project: usize, n: &str| {
            let m = self.world.member(project)?;
            let item = m.graph.first_with_id(&m.project.items, n)?;
            Some(self.identity(ItemRef { project, item }))
        };
        // `PROJECT:NAME`, an item of another project.
        let external = || {
            let (pid, n) = name.split_once(':')?;
            found(self.world.index_of(pid)?, n)
        };
        (found(0, name).or_else(external)).unwrap_or_else(|| name.to_string())
    }

    /// What is said of what the finding stands at, without places and what may be said otherwise of
    /// the same fault in another version.
    fn message(&self, d: &Diagnostic) -> String {
        let at = (self.places().at)
            .get(&(d.file.as_str(), d.line, d.col))
            .copied();
        let words = match (d.code, at) {
            // The link is missing in both, whatever is said of links that do not count, of
            // projects not available and of what to do; that of another project's item starts
            // with its key.
            (Code::MissingIncomingLink | Code::MissingOutgoingLink, _) => {
                let m = d.message.as_str();
                let m = match m.starts_with("needs ") {
                    true => m,
                    false => m.find("' needs ").map_or(m, |at| &m[at + 2..]),
                };
                let ends = ["; ", " (`tyr link "].iter().filter_map(|e| m.find(e));
                self.without_places(&m[..ends.min().unwrap_or(m.len())])
            }
            // As the text writes the link.
            (Code::BrokenLink, _) => crate::check::without_the_advice(&d.message).to_string(),
            // The code and what it stands at say all: the message also names the item it leads to
            // and says what to do, which depends on more than this link.
            (
                Code::SuspectLink
                | Code::UnreviewedLink
                | Code::OldFingerprint
                | Code::LinkToObsolete
                | Code::LinkOutsideSelection
                | Code::LinkInsideSelection,
                Some(At::Link(_)),
            )
            | (Code::RefToObsolete, Some(At::Ref(_))) => String::new(),
            // The text that is wrong: what it is to be changes with the key of the item.
            (Code::StaleLinkText, Some(At::Link(l))) => format!("{:?}", l.text),
            (Code::StaleRef, Some(At::Ref(r))) => format!("{} {:?}", r.target, r.content),
            (Code::LinkCycle, _) => match d.message.split_once(" cycle: ") {
                Some((links, names)) => {
                    let mut ids: Vec<String> = names.split(" → ").map(|n| self.item(n)).collect();
                    // It ends where it starts, which depends on the order of the files.
                    ids.pop();
                    let first = (0..ids.len()).min_by_key(|&n| &ids[n]).unwrap_or_default();
                    ids.rotate_left(first);
                    return format!("{links} {}", ids.join(" → "));
                }
                None => d.message.clone(),
            },
            // How many items, and of how many: which ones.
            (Code::SharedIds, _) => self.shared_with(d),
            // Who else has the value, wherever that one stands, and not the next free one.
            (Code::DuplicateUniqueValue, _) => {
                let m = d.message.as_str();
                let ends = ["; the next free is ", "; give one of them another value"];
                let end = ends.iter().filter_map(|e| m.find(e)).min();
                let m = &m[..end.unwrap_or(m.len())];
                let by = m.find(" is also used by ").and_then(|n| {
                    let who = n + " is also used by ".len();
                    Some(who + m[who..].find(" at ")?)
                });
                self.without_places(&m[..by.unwrap_or(m.len())])
            }
            // Not every reason quotes the value.
            (Code::InvalidFieldValue, _) => {
                format!("{} {:?}", self.words(d), self.value(d, at))
            }
            // How many places there are: which ones.
            (Code::ItemsNotRead, _) => format!("{} {}", self.words(d), self.not_read(d)),
            _ => self.words(d),
        };
        format!("{words}\n{}", self.stands_at(d, at))
    }

    /// The words of the message, with ids for names as [`Self::by_id`] puts them in. An id is put in
    /// after the places are out.
    fn words(&self, d: &Diagnostic) -> String {
        self.by_id(&self.without_places(crate::check::without_the_copy(&d.message)))
    }

    /// What `d` stands at, whatever its message says of it; nothing for its item as a whole.
    fn stands_at(&self, d: &Diagnostic, at: Option<At>) -> String {
        let project = self.ws.project();
        let near = || {
            let near = project.near.get(&(d.file.clone(), d.line, d.col));
            near.cloned().unwrap_or_default()
        };
        if let Some(at) = at {
            let says_nothing = match at {
                At::Ref(r) => r.target.is_empty(),
                At::Query(q) => !q.valid,
                _ => false,
            };
            return match says_nothing {
                true => format!("{} {}", self.named(at), near()),
                false => self.named(at),
            };
        }
        let of_an_entry =
            d.code == Code::StaleKnownGap && d.message.starts_with(crate::known_gaps::OF_THE_ENTRY);
        if d.code == Code::InvalidKnownGaps || of_an_entry {
            return self.entry(d.line);
        }
        let whole = self.holder(d).is_some_and(|i| {
            let it = &project.items[i];
            (it.line, it.col) == (d.line, d.col)
        });
        match whole {
            true => String::new(),
            false => (project.near.get(&(d.file.clone(), d.line, d.col)))
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn named(&self, at: At) -> String {
        // This project, written out or not.
        let pid = |p: &Option<String>| {
            let own = self.ws.project().model.id.as_deref();
            (p.as_deref().filter(|p| own != Some(*p)).unwrap_or_default()).to_string()
        };
        match at {
            At::Link(l) => format!("link {} {}:{}", l.link_type, pid(&l.project), l.target),
            At::Field(f) => format!("field {}", f.name),
            At::Ref(r) => match target(&self.world, r) {
                Target::Found { item, .. } => format!("ref {}", self.identity(item)),
                _ => format!("ref {}:{}", pid(&r.project), r.target),
            },
            At::Query(q) => format!("query {}:{}", pid(&q.spec.project), q.spec.q),
            At::List(n) => {
                let of = self.places().of_list.get(&n).into_iter().flatten();
                let of: Vec<String> = of.map(|at| self.named(*at)).collect();
                let list = &self.ws.project().lists[n];
                format!(
                    "list {:?} {:?} {}",
                    list.columns,
                    list.layout,
                    of.join(", ")
                )
            }
        }
    }

    /// The value of the field that `d` names first, as it is written.
    fn value(&self, d: &Diagnostic, at: Option<At<'a>>) -> Option<&'a str> {
        if let Some(At::Field(f)) = at {
            return Some(&f.value);
        }
        let name = d.message.strip_prefix("field '")?.split('\'').next()?;
        let project: &'a crate::scan::Project = self.ws.project();
        let fields = match self.holder(d) {
            Some(i) => &project.items[i].raw_fields,
            None => &project.docs[*self.places().docs.get(d.file.as_str())?].raw_fields,
        };
        (fields.iter().find(|f| f.name == name)).map(|f| f.value.as_str())
    }

    /// The entry of the list of known gaps that line `line` is of, without its reason.
    fn entry(&self, line: usize) -> String {
        let text: &'a str =
            (self.ws.project().model.known_gaps.text.as_deref()).unwrap_or_default();
        let lines = self.gaps.get_or_init(|| text.lines().collect());
        let starts = |l: &&str| {
            let first = l.trim_start().strip_prefix("- ").map(str::trim_start);
            first.is_some_and(|f| {
                ["missing:", "reason:", "items:"]
                    .iter()
                    .any(|k| f.starts_with(k))
            })
        };
        let at = line.min(lines.len());
        let from = lines[..at].iter().rposition(&starts).unwrap_or(0);
        let to = (lines[at..].iter().position(starts)).map_or(lines.len(), |n| at + n);
        let of = lines[from..to].iter().map(|l| l.trim());
        let of: Vec<&str> = of
            .filter(|l| !l.trim_start_matches("- ").starts_with("reason:"))
            .collect();
        of.join("\n")
    }

    /// What stands at the places of another project that could not be read.
    fn not_read(&self, d: &Diagnostic) -> String {
        let k = (self.world.ids.iter()).position(|id| {
            id.is_some_and(|id| d.message.contains(&format!("`tyr --project {id} check`")))
        });
        let Some((project, m)) = k.and_then(|k| Some((k, self.world.member(k)?))) else {
            return String::new();
        };
        let (places, p) = (crate::not_read::places(m.project), m.project);
        let mut out: Vec<String> = (p.near.iter())
            .filter(|((file, line, _), _)| places.contains(&(file.as_str(), *line)))
            .map(|((file, ..), text)| format!("{file} {text}"))
            .chain((p.items.iter().enumerate()).filter_map(|(item, it)| {
                let at = (it.file.as_str(), it.line);
                (places.contains(&at)).then(|| self.identity(ItemRef { project, item }))
            }))
            .chain(places.iter().map(|(file, _)| file.to_string()))
            .collect();
        out.sort_unstable();
        out.join(", ")
    }

    /// The two projects of a `shared-ids` and the ids that both have.
    fn shared_with(&self, d: &Diagnostic) -> String {
        let named = |end: &str| {
            (self.world.ids.iter().enumerate()).find_map(|(k, id)| {
                // This project may have none.
                let id = (*id).or((k == 0).then_some("this project"))?;
                (d.message.contains(&format!(" of {id}{end}")))
                    .then_some((id, self.world.member(k)?))
            })
        };
        let have = named(" has the id of ").or_else(|| named(" have ids of "));
        let (Some((this, a)), Some((other, b))) = (have, named(": was one copied from the other"))
        else {
            return d.message.clone();
        };
        let both = a
            .graph
            .by_id
            .keys()
            .filter(|id| b.graph.by_id.contains_key(*id));
        let mut ids: Vec<&str> = both.map(|id| id.as_str()).collect();
        ids.sort_unstable();
        format!("{this} {other} {}", ids.join(" "))
    }

    /// `message` with its places taken out ([`without_places`]): only behind a file of a project, since a
    /// key may read as one, such as `R:1`.
    fn without_places(&self, message: &str) -> String {
        without_places(message, |end| self.files.contains(end))
    }

    /// `message` with the id of each item in place of its name, where that differs between the
    /// versions, in the commands; in the words around them a name may be a value quoted.
    fn by_id(&self, message: &str) -> String {
        if self.means.is_empty() {
            return message.to_string();
        }
        let mut out = String::with_capacity(message.len());
        let mut command = false;
        let mut last = None;
        let mut rest = message;
        while let Some(c) = rest.chars().next() {
            if c == '`' {
                command = !command;
            }
            let named = (command && !last.is_some_and(part_of_a_name))
                .then(|| self.name_at(rest))
                .flatten();
            let n = match named {
                Some((n, id)) => {
                    // A command quotes a name that the shell would take apart.
                    let quote =
                        last.filter(|q| matches!(q, '\'' | '"') && rest[n..].starts_with(*q));
                    if quote.is_some() {
                        out.pop();
                    }
                    out.push_str(id);
                    n + quote.map_or(0, char::len_utf8)
                }
                None => {
                    out.push(c);
                    c.len_utf8()
                }
            };
            last = rest[..n].chars().next_back();
            rest = &rest[n..];
        }
        out
    }

    /// The longest name that `text` starts with and that ends there: its length, and its id.
    fn name_at(&self, text: &str) -> Option<(usize, &str)> {
        (self.lengths.iter()).find_map(|&std::cmp::Reverse(n)| {
            let id = self.means.get(text.get(..n)?)?;
            let mut after = text[n..].chars();
            // A `.` or `:` may end a sentence or stand inside a longer name.
            let ends = match after.next() {
                Some('.' | ':') => !after.next().is_some_and(part_of_a_name),
                Some(c) => !part_of_a_name(c),
                None => true,
            };
            ends.then_some((n, id.as_str()))
        })
    }
}

/// Whether a name next to `c` is part of a longer one (`R-1` in `R-12`, `SUB-R-1`, `lib:R-1`).
fn part_of_a_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '/' | '#')
}

/// `message` without the line of each place, `FILE:LINE[:COL]` for a file that `is_file` knows by
/// the [`path_end`] of its path, and without `line N` and a link's line anchor (`#L4`, `#L4-L9`).
fn without_places(message: &str, is_file: impl Fn(&str) -> bool) -> String {
    type Patterns = (regex::Regex, regex::Regex, regex::Regex);
    static PLACE: std::sync::OnceLock<Patterns> = std::sync::OnceLock::new();
    let (file_line, line, anchor) = PLACE.get_or_init(|| {
        (
            regex::Regex::new(r"([^\s'`()\[\]]+?):\d+(:\d+)?\b").expect("a valid pattern"),
            regex::Regex::new(r"\blines? \d+(-\d+)?").expect("a valid pattern"),
            regex::Regex::new(r"#L\d+(-L?\d+)?\b").expect("a valid pattern"),
        )
    });
    let m = file_line.replace_all(message, |c: &regex::Captures| match is_file(&c[1]) {
        true => format!("{}:LINE", &c[1]),
        false => c[0].to_string(),
    });
    let m = anchor.replace_all(&m, "#LN");
    line.replace_all(&m, "line N").into_owned()
}

#[cfg(test)]
mod tests;
