//! Which declaration or statement a line of C or C++ belongs to, and where that starts: an item
//! goes above the whole of it. Tokens are read, not lines: what ends a statement is a `;`, a
//! block or a label, wherever its lines break. No parser: where a macro or an `#if` hides the
//! answer, the line itself is taken with a word of it, or the place refused.

use super::item::{line_at, template_end};
use super::*;

/// What a line of code stands in, lines counted from 0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Declared {
    /// The first line of all of it: an item goes above that.
    pub first: usize,
    /// The line its name is on: `test_x(int a,` of `static void` / `test_x(int a,`.
    pub line: usize,
    /// Its code up to the end of that line, its attributes and template heads left out; with a
    /// `;` behind it where it has no body.
    pub code: String,
    /// The line of a macro right above that may be a part of it: `EXPORT(x)`.
    pub maybe: Option<usize>,
}

/// Why the first line cannot be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Unclear {
    /// It starts on this line, inside an `#if` that has ended since.
    InIf(usize),
    /// A `{` of its own, outside a function: what it is the body of is not known.
    Body,
}

/// The lines of a C or C++ file by the statement each belongs to.
pub(super) struct Declarations {
    lines: Vec<Line>,
    stmts: Vec<Stmt>,
    /// The branches of `#if`, each with the one it stands in; 0 is the file.
    branches: Vec<usize>,
}

const NONE: usize = usize::MAX;

#[derive(Clone, Copy)]
struct Line {
    stmt: usize,
    branch: usize,
    /// Of a preprocessor line: where that starts, before a `\`.
    directive: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum End {
    /// `;`
    Semi,
    /// The `,` of a list, the `:` of a label.
    Mark,
    Other,
}

struct Stmt {
    first: usize,
    /// Its first token that is no attribute and no template's head.
    body: usize,
    name: usize,
    /// Where the arguments behind its name end.
    args: usize,
    branch: usize,
    end: End,
    maybe: Option<usize>,
    unclear: bool,
    /// The one before it in its block.
    prev: usize,
    /// May be the head of a function whose parameters are declared below it: `f(a) int a;`.
    old_head: bool,
    /// The `while` that ends a `do`.
    did: bool,
}

/// A token of a statement, what stands in brackets being one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    Word(usize, usize),
    Parens,
    Brackets,
    Braces,
    Text,
    Op(u8),
    /// `->`
    Arrow,
}

/// The statement being read. Of a long one only its first tokens are kept, and its last.
#[derive(Clone)]
struct Cur {
    stmt: usize,
    toks: Vec<Tok>,
    last: Tok,
    /// Where the last token ends.
    end: usize,
    assigned: bool,
    /// It has a name: whether in capitals, which a later one may take the place of.
    named: Option<bool>,
}

#[derive(Clone)]
enum Frame {
    /// Brackets that hold no statement.
    Group(Tok),
    Block(Block),
}

#[derive(Clone)]
struct Block {
    /// Its elements end with a `,`: the values of an `enum`, the rows of a table.
    list: bool,
    /// It holds declarations, not a function's statements.
    declares: bool,
    owner: usize,
    /// Its owner goes on behind the `}`.
    goes_on: bool,
    cur: Option<Cur>,
    prev: usize,
    after_block: bool,
}

/// Brackets and statements at one point of the file.
type State = Vec<Frame>;

struct If {
    branch: usize,
    before: State,
    /// How each branch before this one left it.
    left: Vec<State>,
    /// `#if 0`
    off: bool,
}

const CONTROL: [&str; 7] = ["if", "while", "for", "switch", "catch", "else", "do"];
/// Words with arguments that belong to the declaration they stand in.
const ATTRIBUTES: [&str; 12] = [
    "alignas",
    "_Alignas",
    "decltype",
    "typeof",
    "explicit",
    "noexcept",
    "requires",
    "throw",
    "asm",
    "sizeof",
    "operator",
    "static_assert",
];
/// Compilers' own words of that kind, which an item's code is named without.
const COMPILERS: [&str; 8] = [
    "__attribute__",
    "__attribute",
    "__declspec",
    "__extension__",
    "__asm__",
    "__asm",
    "__typeof__",
    "__alignof__",
];
/// What may follow the arguments of a function's head.
const TRAILING: [&str; 10] = [
    "const", "noexcept", "override", "final", "volatile", "try", "requires", "throw", "mutable",
    "asm",
];
const TYPES: [&str; 14] = [
    "void", "int", "char", "short", "long", "float", "double", "bool", "signed", "unsigned",
    "auto", "return", "const", "_Bool",
];
const ACCESS: [&str; 6] = [
    "public",
    "private",
    "protected",
    "signals",
    "Q_SIGNALS",
    "slots",
];

fn attribute(w: &str) -> bool {
    ATTRIBUTES.contains(&w) || COMPILERS.contains(&w)
}

/// Whether `w` starts an attribute, which an item's code is named without.
fn before_code(w: &str) -> bool {
    matches!(w, "alignas" | "_Alignas" | "requires") || COMPILERS.contains(&w)
}

/// Words that may stand alone on the line above the rest of their declaration or statement.
const SPECIFIERS: [&str; 34] = [
    "static",
    "inline",
    "extern",
    "register",
    "mutable",
    "constexpr",
    "consteval",
    "constinit",
    "thread_local",
    "virtual",
    "friend",
    "typedef",
    "typename",
    "template",
    "export",
    "using",
    "namespace",
    "struct",
    "class",
    "union",
    "enum",
    "new",
    "delete",
    "goto",
    "case",
    "throw",
    "volatile",
    "co_return",
    "co_yield",
    "co_await",
    "public",
    "private",
    "protected",
    "restrict",
];

/// Whether `w` starts a declaration or a statement, whatever a lone word above it is.
fn begins(w: &str) -> bool {
    CONTROL.contains(&w)
        || TYPES.contains(&w)
        || matches!(
            w,
            "static" | "extern" | "inline" | "typedef" | "struct" | "enum" | "class"
        )
}

/// The piece behind the attributes that start at the piece `n`: `__attribute__((x))`,
/// `[[x]]`; `n` where there are none, or one of them goes on for long.
fn after_attributes(text: &str, pieces: &[Piece], n: usize) -> usize {
    let mark = |n: usize| match pieces.get(n) {
        Some(Piece::Mark(at)) => text.as_bytes()[*at],
        _ => 0,
    };
    let mut to = n;
    loop {
        let mut next = to;
        match pieces.get(to) {
            Some(Piece::Word(r))
                if before_code(&text[r.clone()]) && &text[r.clone()] != "requires" =>
            {
                next += 1
            }
            Some(Piece::Mark(_)) if mark(to) == b'[' && mark(to + 1) == b'[' => {}
            _ => return to,
        }
        let mut depth = 0;
        while matches!(mark(next), b'(' | b'[') || depth > 0 {
            match mark(next) {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                _ => {}
            }
            next += 1;
            if next - n > 200 || next >= pieces.len() {
                return n;
            }
        }
        to = next;
    }
}

/// Whether `w` looks like a macro's name: [`capitals`], or with a part that is:
/// `PyObject_HEAD`.
fn macro_like(w: &str) -> bool {
    capitals(w) || w.split('_').skip(1).any(capitals)
}

/// Whether `w` is written as macros are.
fn capitals(w: &str) -> bool {
    w.len() > 1
        && w.contains(|c: char| c.is_ascii_uppercase())
        && !w.contains(|c: char| c.is_lowercase())
}

fn word_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c >= 0x80
}

struct Reader<'a> {
    text: &'a str,
    starts: &'a [usize],
    /// Where each `{` that holds a `;` stands, in order.
    blocks: Vec<usize>,
    /// Where each `;` stands that ends nothing ([`in_parentheses`]), in order.
    semis: Vec<usize>,
    out: Declarations,
    state: State,
    ifs: Vec<If>,
    branch: usize,
}

impl Declarations {
    /// Read the C or C++ file `text` with the lines `starts`.
    pub(super) fn of(
        text: &str,
        starts: &[usize],
        comments: &[Range<usize>],
        strings: &[Range<usize>],
    ) -> Declarations {
        let line = Line {
            stmt: NONE,
            branch: 0,
            directive: NONE,
        };
        let mut r = Reader {
            text,
            starts,
            blocks: Vec::new(),
            semis: Vec::new(),
            out: Declarations {
                lines: vec![line; starts.len()],
                stmts: Vec::new(),
                branches: vec![0],
            },
            state: vec![Frame::Block(Block {
                list: false,
                declares: true,
                owner: NONE,
                goes_on: false,
                cur: None,
                prev: NONE,
                after_block: false,
            })],
            ifs: Vec::new(),
            branch: 0,
        };
        let pieces = pieces(text, starts, comments, strings);
        r.blocks = with_statements(text, &pieces);
        r.semis = in_parentheses(text, &pieces);
        r.read(&pieces, comments, strings);
        r.out
    }

    /// Whether line `k` is the one that names its code ([`Declared::line`]).
    pub(super) fn names(&self, starts: &[usize], k: usize) -> bool {
        let stmt = self.lines.get(k).and_then(|l| self.stmts.get(l.stmt));
        stmt.is_none_or(|s| starts.partition_point(|&s2| s2 <= s.name).saturating_sub(1) == k)
    }

    /// What the code on line `k` belongs to; `None` where it holds none.
    pub(super) fn at(
        &self,
        text: &str,
        starts: &[usize],
        comments: &[Range<usize>],
        k: usize,
    ) -> Option<Result<Declared, Unclear>> {
        let l = self.lines.get(k)?;
        let Some(s) = self.stmts.get(l.stmt) else {
            if l.directive == NONE {
                return None;
            }
            let first = l.directive;
            return Some(Ok(Declared {
                first,
                line: first,
                code: line_at(text, starts[first]).trim().to_string(),
                maybe: None,
            }));
        };
        let on = |at: usize| starts.partition_point(|&s| s <= at).saturating_sub(1);
        if s.unclear {
            return Some(Err(Unclear::Body));
        }
        // The branch it starts in holds the line too.
        let mut b = l.branch;
        while b > s.branch {
            b = self.branches[b];
        }
        if b != s.branch {
            return Some(Err(Unclear::InIf(on(s.first))));
        }
        let line = on(s.name);
        // Over the lines of its arguments, which name a macro's call: `TEST(a,` / `b)`.
        // Of a table in a macro's arguments the first are enough.
        let end = on(if s.args == NONE { s.name } else { s.args - 1 }).clamp(line, line + 50);
        let until = starts[end] + line_at(text, starts[end]).len();
        let mut code = plain(text, comments, s.body.min(s.name)..until);
        if s.end == End::Semi && !code.ends_with(';') {
            code.push(';');
        }
        Some(Ok(Declared {
            first: on(s.first),
            line,
            code,
            maybe: s.maybe.map(on),
        }))
    }
}

/// `range` of `text` on one line, without comments and preprocessor lines.
fn plain(text: &str, comments: &[Range<usize>], range: Range<usize>) -> String {
    #[cfg(test)]
    crate::growth::step_by(range.len());
    let mut code = String::new();
    let mut at = range.start;
    let first = comments.partition_point(|c| c.end <= at);
    for c in &comments[first..] {
        if c.start >= range.end {
            break;
        }
        code.push_str(&text[at..c.start.max(at)]);
        code.push(' ');
        at = c.end.min(range.end);
    }
    code.push_str(&text[at..range.end]);
    let lines = code.lines().filter(|l| !l.trim_start().starts_with('#'));
    let words: Vec<&str> = lines.flat_map(str::split_whitespace).collect();
    match code.contains('\n') {
        true => words.join(" "),
        // As it reads, on one line.
        false => code.trim().to_string(),
    }
}

/// A piece of the file that is no comment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Word(Range<usize>),
    Text(Range<usize>),
    /// One character.
    Mark(usize),
    /// A preprocessor line with those it goes on over, and its word: `ifdef`.
    Directive(Range<usize>, String),
}

impl Piece {
    fn start(&self) -> usize {
        match self {
            Piece::Word(r) | Piece::Text(r) | Piece::Directive(r, _) => r.start,
            Piece::Mark(at) => *at,
        }
    }
}

fn pieces(
    text: &str,
    starts: &[usize],
    comments: &[Range<usize>],
    strings: &[Range<usize>],
) -> Vec<Piece> {
    let b = text.as_bytes();
    let (mut c, mut s) = (0, 0);
    let mut out = Vec::new();
    // Whether nothing but blanks and comments stands before `i` on its line.
    let mut fresh = true;
    let mut i = starts.first().copied().unwrap_or(0);
    while i < b.len() {
        #[cfg(test)]
        crate::growth::step();
        while c < comments.len() && comments[c].end <= i {
            c += 1;
        }
        while s < strings.len() && strings[s].end <= i {
            s += 1;
        }
        if let Some(r) = comments.get(c).filter(|r| r.start <= i) {
            i = r.end;
            continue;
        }
        let x = b[i];
        if x == b'\n' {
            fresh = true;
            i += 1;
            continue;
        }
        if x.is_ascii_whitespace() || x == b'\\' {
            i += 1;
            continue;
        }
        if x == b'#' && fresh {
            // To the end of its line, or of the last one a `\` or a comment takes it on to.
            let mut end = i;
            loop {
                end += line_at(text, end).len();
                let inner = comments.partition_point(|r| r.end <= end);
                if let Some(r) = comments.get(inner).filter(|r| r.start < end) {
                    end = r.end;
                    continue;
                }
                if !text[i..end].ends_with('\\') {
                    break;
                }
                match text[end..].find('\n') {
                    Some(p) if end + p + 1 < b.len() => end += p + 1,
                    _ => break,
                }
            }
            let word = text[i + 1..end].trim_start();
            let n = word.bytes().take_while(|c| word_char(*c)).count();
            let mut word = word[..n].to_string();
            let of = text[i + 1..end].trim_start()[n..].split_whitespace().next();
            if word == "if" && of == Some("0") {
                word = "if0".into();
            }
            out.push(Piece::Directive(i..end, word));
            i = end;
            continue;
        }
        fresh = false;
        if let Some(r) = strings.get(s).filter(|r| r.start <= i) {
            // `1'000`: no text starts there.
            if x == b'\'' && i > 0 && b[i - 1].is_ascii_digit() {
                s += 1;
                i += 1;
                continue;
            }
            out.push(Piece::Text(i..r.end));
            i = r.end;
            continue;
        }
        if word_char(x) {
            let n = b[i..].iter().take_while(|c| word_char(**c)).count();
            // `L"…"`, `R"(…)"`: the string starts in the word.
            let n = match strings.get(s) {
                Some(r) if r.start < i + n => r.start - i,
                _ => n,
            };
            out.push(Piece::Word(i..i + n));
            i += n;
            continue;
        }
        out.push(Piece::Mark(i));
        i += 1;
    }
    out
}

/// Where the `;` stand right in parentheses that end, in order: `for (;;)`, `if (T a; a)`.
fn in_parentheses(text: &str, pieces: &[Piece]) -> Vec<usize> {
    // Each open bracket, with how many `;` came before it.
    let mut open: Vec<(u8, usize)> = Vec::new();
    let mut held = Vec::new();
    let mut out = Vec::new();
    for p in pieces {
        let Piece::Mark(at) = p else { continue };
        match text.as_bytes()[*at] {
            c @ (b'(' | b'{') => open.push((c, held.len())),
            b';' if matches!(open.last(), Some((b'(', _))) => held.push(*at),
            b')' => {
                if let Some((b'(', from)) = open.last().copied() {
                    out.extend(held.drain(from..));
                    open.pop();
                }
            }
            b'}' => {
                // What is open within these braces never ends.
                if let Some(n) = open.iter().rposition(|o| o.0 == b'{') {
                    held.truncate(open[n].1);
                    open.truncate(n);
                }
            }
            _ => {}
        }
    }
    out.sort_unstable();
    out
}

/// How long the operator is whose characters start `t`.
fn operator_len(t: &str) -> usize {
    const LONG: [&str; 25] = [
        "<=>", "<<=", ">>=", "->*", "()", "[]", "->", "<<", ">>", "<=", ">=", "==", "!=", "&&",
        "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=",
    ];
    let long = LONG.iter().find(|o| t.starts_with(*o));
    let one = t.starts_with(|c: char| "+-*/%^&|~!=<>,".contains(c));
    long.map_or(usize::from(one), |o| o.len())
}

/// Where the `{` stand that hold a `;`, in order.
fn with_statements(text: &str, pieces: &[Piece]) -> Vec<usize> {
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut out = Vec::new();
    for p in pieces {
        let Piece::Mark(at) = p else { continue };
        match text.as_bytes()[*at] {
            b'{' => open.push((*at, false)),
            b';' => {
                if let Some(o) = open.last_mut() {
                    o.1 = true;
                }
            }
            b'}' => {
                let Some((at, true)) = open.pop() else {
                    continue;
                };
                out.push(at);
                if let Some(o) = open.last_mut() {
                    o.1 = true;
                }
            }
            _ => {}
        }
    }
    out.sort_unstable();
    out
}

impl<'a> Reader<'a> {
    fn block(&mut self) -> &mut Block {
        let blocks = self.state.iter_mut().rev().filter_map(|f| match f {
            Frame::Block(b) => Some(b),
            Frame::Group(_) => None,
        });
        blocks.into_iter().next().expect("the file's own block")
    }

    /// The statement being read, of the innermost block.
    fn cur(&self) -> Option<&Cur> {
        let blocks = self.state.iter().rev().filter_map(|f| match f {
            Frame::Block(b) => Some(b),
            Frame::Group(_) => None,
        });
        blocks.into_iter().next()?.cur.as_ref()
    }

    /// Whether brackets are open in the statement being read.
    fn in_group(&self) -> bool {
        matches!(self.state.last(), Some(Frame::Group(_)))
    }

    fn word(&self, t: Tok) -> &'a str {
        match t {
            Tok::Word(a, b) => &self.text[a..b],
            _ => "",
        }
    }

    /// The statement that `at` is a part of, begun there when none is being read.
    fn begin(&mut self, at: usize, word: &str) -> usize {
        if let Some(c) = &self.block().cur {
            return c.stmt;
        }
        let prev = self.block().prev;
        let mut stmt = Stmt {
            first: at,
            body: NONE,
            name: at,
            args: NONE,
            branch: self.branch,
            end: End::Other,
            maybe: None,
            unclear: false,
            prev,
            old_head: false,
            did: false,
        };
        // `else` goes on with its `if`, the `while` of a `do` with that.
        if let Some(p) = self.out.stmts.get(prev) {
            let did = || {
                let first = self.text[p.first..].strip_prefix("do");
                !p.did
                    && first.is_some_and(|t| {
                        !t.starts_with(|c: char| u8::try_from(c).map_or(true, word_char))
                    })
            };
            stmt.did = word == "while" && did();
            if matches!(word, "else" | "catch") || stmt.did {
                (stmt.first, stmt.name, stmt.body) = (p.first, p.name, p.body);
                (stmt.args, stmt.branch, stmt.maybe) = (p.args, p.branch, p.maybe);
            }
        }
        let i = self.out.stmts.len();
        self.out.stmts.push(stmt);
        let b = self.block();
        b.after_block = false;
        b.cur = Some(Cur {
            stmt: i,
            toks: Vec::new(),
            last: Tok::Op(b';'),
            end: at,
            assigned: false,
            named: None,
        });
        i
    }

    /// The statement being read ends.
    fn finish(&mut self, end: End) {
        let after_block = end == End::Other;
        let b = self.block();
        if let Some(c) = b.cur.take() {
            b.prev = c.stmt;
            b.after_block = after_block;
            self.out.stmts[c.stmt].end = end;
        }
    }

    fn push(&mut self, t: Tok, end: usize) {
        if let Some(c) = &mut self.block().cur {
            if c.toks.len() < 64 {
                c.toks.push(t);
            }
            (c.last, c.end) = (t, end);
        }
    }

    /// Whether a line break before the piece at `at` ends the statement being read, though no
    /// `;` does: it is a macro, or its call, which may be a statement of its own or a part of
    /// what follows. With whether that is so for sure.
    fn breaks(&mut self, at: usize, pieces: &[Piece], n: usize) -> Option<bool> {
        let text = self.text;
        if self.in_group() {
            return None;
        }
        let end = self.cur()?.end;
        let between = text.get(end..at)?;
        if !between.contains('\n') {
            return None;
        }
        let owner = self.block().owner;
        let declares = self.block().declares;
        let list = self.block().list;
        let c = self.block().cur.clone()?;
        let mark = |n: usize| match pieces.get(n) {
            Some(Piece::Mark(at)) => text.as_bytes()[*at],
            _ => 0,
        };
        let apart = {
            let mut lines = between.split('\n').skip(1).collect::<Vec<_>>();
            lines.pop();
            lines.iter().any(|l| l.trim().is_empty())
        };
        let one = matches!(c.toks[..], [Tok::Word(..)]);
        let first = match c.toks[..] {
            [t @ Tok::Word(..), ..] => self.word(t),
            _ => "",
        };
        // `~Lamp();`
        let destroys = mark(n) == b'~';
        let from = n + usize::from(destroys);
        // Attributes in front of what follows are a part of that; behind a head, of the head.
        let n = after_attributes(text, pieces, from);
        let Some(Piece::Word(w)) = pieces.get(n) else {
            // `(void)0;` and `*p = 1;` below a macro's call.
            let call = match c.toks[..] {
                [t @ Tok::Word(..), Tok::Parens] => capitals(self.word(t)),
                _ => false,
            };
            let starts = matches!(mark(n), b'*' | b'(' | b'&') && n == from && !destroys;
            let breaks = starts && !list && call && (apart || (mark(n) == b'*' && !declares));
            return breaks.then_some(apart);
        };
        let w = &text[w.clone()];
        let access = ACCESS.contains(&w)
            && (mark(n + 1) == b':' && mark(n + 2) != b':'
                || matches!(pieces.get(n + 1), Some(Piece::Word(s)) if text[s.clone()].ends_with("lots") || &text[s.clone()] == "Q_SLOTS"));
        if access {
            return Some(true);
        }
        let sure = |sure: bool| Some(sure || destroys);
        let attributes = n > from;
        let called = mark(n + 1) == b'(' && !capitals(w) && !CONTROL.contains(&w);
        if one && (macro_like(first) || (!SPECIFIERS.contains(&first) && begins(w))) {
            // `HRESULT` / `Open(…)`: its type. But a class has a constructor.
            let class = self.out.stmts.get(owner).is_some_and(|s| {
                let head = &text[s.first..at];
                let head = &head[..head.find('{').unwrap_or(head.len())];
                head.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .any(|x| x == w)
            });
            if attribute(first)
                || CONTROL.contains(&first)
                || (called && !class && declares && !apart)
            {
                return None;
            }
            return sure(apart || (capitals(w) && mark(n + 1) == b'('));
        }
        // `const {` ends a function's head, `const int n` starts one.
        let types = matches!(w, "const" | "volatile")
            && matches!(pieces.get(n + 1), Some(Piece::Word(r)) if !TRAILING.contains(&&text[r.clone()]));
        // `new (at)` / `T(x)`
        if first == "new"
            || CONTROL.contains(&first)
            || attribute(first)
            || (TRAILING.contains(&w) && !types)
        {
            return None;
        }
        match c.toks[..] {
            [Tok::Word(..), Tok::Parens, ref rest @ ..]
                if rest.chunks(2).all(
                    |p| matches!(p, [t @ Tok::Word(..), Tok::Parens] if capitals(self.word(*t))),
                ) =>
            {
                sure(apart || (capitals(w) && mark(n + 1) == b'('))
            }
            // `static DEFINE_LOCK(a)`, `struct s v = INIT(a)`, but not `static EXPORT(int)` /
            // `f(void)`, nor `int f(int a) PRINTF(1, 2)`, whose parameters may follow.
            [ref before @ .., t @ Tok::Word(..), Tok::Parens] if capitals(self.word(t)) => {
                let head = before.contains(&Tok::Parens) && !c.assigned;
                let more = c.assigned && (capitals(w) || matches!(w, "and" | "or"));
                if list || head || more || (called && !apart && !c.assigned && !attributes) {
                    return None;
                }
                sure(apart || matches!(w, "static" | "extern" | "typedef"))
            }
            _ => None,
        }
    }

    fn read(&mut self, pieces: &[Piece], comments: &[Range<usize>], strings: &[Range<usize>]) {
        let (text, starts) = (self.text, self.starts);
        let mut k = 0;
        let mut seen = NONE;
        let mut n = 0;
        while n < pieces.len() {
            let p = &pieces[n];
            let at = p.start();
            while k + 1 < starts.len() && starts[k + 1] <= at {
                k += 1;
            }
            let fresh = seen != k;
            seen = k;
            if let Piece::Directive(r, word) = p {
                self.directive(r, word, k);
                while k + 1 < starts.len() && starts[k + 1] < r.end {
                    k += 1;
                }
                seen = k;
                n += 1;
                continue;
            }
            let mut next = n + 1;
            let mut stmt = NONE;
            match p {
                Piece::Word(r) => {
                    let w = &text[r.clone()];
                    stmt = self.begin_or_break(at, w, pieces, n);
                    if !self.in_group() {
                        let head = (w == "template")
                            .then(|| template_end(text, comments, strings, at))
                            .flatten();
                        if let Some(end) = head {
                            while next < pieces.len() && pieces[next].start() < end {
                                next += 1;
                            }
                            self.push(Tok::Op(b'>'), end);
                        } else {
                            self.word_in(stmt, r.clone(), w);
                        }
                        if w == "operator" {
                            // `operator()`, `operator==`
                            if let Some(Piece::Mark(p)) = pieces.get(next) {
                                let end = p + operator_len(&text[*p..]);
                                while pieces.get(next).is_some_and(|p| p.start() < end) {
                                    next += 1;
                                }
                            }
                        }
                    }
                }
                Piece::Text(r) => {
                    stmt = self.begin(at, "");
                    if !self.in_group() {
                        self.body(stmt, at);
                        self.push(Tok::Text, r.end);
                    }
                }
                Piece::Mark(_) => stmt = self.mark(at, pieces, n, &mut next),
                Piece::Directive(..) => {}
            }
            if fresh {
                self.out.lines[k].stmt = stmt;
                self.out.lines[k].branch = self.branch;
            }
            // The lines of what was taken together: a template's head.
            for p in &pieces[n + 1..next.max(n + 1)] {
                while k + 1 < starts.len() && starts[k + 1] <= p.start() {
                    k += 1;
                }
                if seen != k {
                    seen = k;
                    self.out.lines[k].stmt = stmt;
                    self.out.lines[k].branch = self.branch;
                }
            }
            n = next.max(n + 1);
        }
    }

    /// [`Reader::begin`], after the end of a macro's call right above ([`Reader::breaks`]).
    fn begin_or_break(&mut self, at: usize, w: &str, pieces: &[Piece], n: usize) -> usize {
        let Some(sure) = self.breaks(at, pieces, n) else {
            return self.begin(at, w);
        };
        let from = self.cur().map(|c| c.stmt);
        self.finish(End::Mark);
        let stmt = self.begin(at, w);
        if let Some(from) = from {
            self.out.stmts[from].old_head = true;
            if !sure {
                self.out.stmts[stmt].maybe = Some(self.out.stmts[from].first);
            }
        }
        stmt
    }

    fn body(&mut self, stmt: usize, at: usize) {
        let s = &mut self.out.stmts[stmt];
        if s.body == NONE {
            s.body = at;
            if s.first == s.name {
                s.name = at;
            }
        }
    }

    fn word_in(&mut self, stmt: usize, r: Range<usize>, w: &str) {
        if !before_code(w) {
            self.body(stmt, r.start);
        }
        self.push(Tok::Word(r.start, r.end), r.end);
    }

    /// A character that is no word; answers the statement it is a part of.
    fn mark(&mut self, at: usize, pieces: &[Piece], n: usize, next: &mut usize) -> usize {
        let b = self.text.as_bytes();
        let then = match pieces.get(n + 1) {
            Some(Piece::Mark(p)) if *p == at + 1 => b[*p],
            _ => 0,
        };
        let end = at + 1;
        match b[at] {
            c @ (b'(' | b'[') => {
                let stmt = self.begin_or_break(at, "", pieces, n);
                if !self.in_group() {
                    if c == b'(' {
                        self.named(stmt);
                    }
                    let last = self.cur().map_or("", |c| self.word(c.last));
                    let attribute = (c == b'[' && then == b'[') || before_code(last);
                    if !attribute {
                        self.body(stmt, at);
                    }
                }
                let t = if c == b'(' {
                    Tok::Parens
                } else {
                    Tok::Brackets
                };
                self.state.push(Frame::Group(t));
                stmt
            }
            c @ (b')' | b']') => {
                let t = if c == b')' {
                    Tok::Parens
                } else {
                    Tok::Brackets
                };
                let open = (self.state.iter().rev())
                    .take_while(|f| matches!(f, Frame::Group(g) if *g != Tok::Braces))
                    .position(|f| matches!(f, Frame::Group(g) if *g == t));
                if let Some(d) = open {
                    self.state.truncate(self.state.len() - d - 1);
                    if !self.in_group() {
                        self.push(t, end);
                        let named = self.cur().filter(|c| c.named.is_some()).map(|c| c.stmt);
                        if let Some(s) = named.map(|n| &mut self.out.stmts[n])
                            && s.args == NONE
                        {
                            s.args = end;
                        }
                    }
                }
                self.begin(at, "")
            }
            b'{' => self.open(at),
            b'}' => self.close(at),
            b';' => {
                if self.in_group() {
                    let held = self.semis.binary_search(&at).is_ok();
                    let in_for = held
                        || self.cur().is_some_and(|c| {
                            let mut words = c.toks.iter().map(|t| self.word(*t));
                            words.any(|w| w == "for" || capitals(w))
                        });
                    let stmt = self.begin(at, "");
                    if in_for {
                        return stmt;
                    }
                    // A bracket that a macro or an `#if` left open ends with its statement.
                    while self.in_group() {
                        self.state.pop();
                    }
                }
                let Some(c) = self.cur() else {
                    return self.block().prev;
                };
                let stmt = c.stmt;
                let old = c.toks.windows(3).any(|w| {
                    matches!(w, [Tok::Word(..), Tok::Parens, Tok::Word(..)])
                        && !attribute(self.word(w[0]))
                        && !TRAILING.contains(&self.word(w[2]))
                        && !attribute(self.word(w[2]))
                });
                self.out.stmts[stmt].old_head |= old;
                self.finish(End::Semi);
                stmt
            }
            b',' => {
                let group = self.in_group();
                if !group && self.block().list {
                    let Some(c) = &self.block().cur else {
                        return self.block().prev;
                    };
                    let stmt = c.stmt;
                    self.finish(End::Mark);
                    return stmt;
                }
                // A file of rows alone, for a table that includes it.
                let prev = self.block().prev;
                if !group && self.cur().is_none() && self.block().after_block {
                    self.out.stmts[prev].unclear = false;
                    return prev;
                }
                let stmt = self.begin(at, "");
                if !group {
                    self.push(Tok::Op(b','), end);
                }
                stmt
            }
            b':' if then == b':' => {
                *next = n + 2;
                let stmt = self.begin(at, "");
                if !self.in_group() {
                    self.body(stmt, at);
                    self.push(Tok::Op(b'.'), end + 1);
                }
                stmt
            }
            b':' => {
                let stmt = self.begin(at, "");
                if self.in_group() {
                    return stmt;
                }
                let toks = self.block().cur.as_ref().map(|c| c.toks.clone());
                let toks = toks.unwrap_or_default();
                let label = match toks[..] {
                    // Not `enum : char {`.
                    [a @ Tok::Word(..)] => !matches!(self.word(a), "enum" | "struct" | "class"),
                    [a @ Tok::Word(..), ..] => {
                        let a = self.word(a);
                        a == "case" || (ACCESS.contains(&a) && toks.len() == 2)
                    }
                    _ => false,
                };
                if label && !self.block().list {
                    self.finish(End::Mark);
                } else {
                    self.push(Tok::Op(b':'), end);
                }
                stmt
            }
            c => {
                let stmt = match c {
                    b'~' | b'*' | b'&' => self.begin_or_break(at, "", pieces, n),
                    _ => self.begin(at, ""),
                };
                if self.in_group() {
                    return stmt;
                }
                self.body(stmt, at);
                if c == b'-' && then == b'>' {
                    *next = n + 2;
                    self.push(Tok::Arrow, end + 1);
                    return stmt;
                }
                if matches!(c, b'=' | b'!' | b'<' | b'>') && then == b'=' {
                    *next = n + 2;
                    self.push(Tok::Op(b'?'), end + 1);
                    return stmt;
                }
                if c == b'='
                    && let Some(cur) = &mut self.block().cur
                {
                    cur.assigned = true;
                }
                self.push(Tok::Op(c), end);
                stmt
            }
        }
    }

    /// A `(` of the statement `stmt`: the word before it may be its name.
    fn named(&mut self, stmt: usize) {
        let Some(c) = self.block().cur.clone() else {
            return;
        };
        let Tok::Word(at, _) = c.last else { return };
        let w = self.word(c.last);
        let none = c.assigned
            || (attribute(w) && w != "operator")
            || [&TYPES[..], &CONTROL, &TRAILING]
                .iter()
                .any(|l| l.contains(&w))
            || c.toks
                .first()
                .is_some_and(|t| CONTROL.contains(&self.word(*t)));
        let later = c.toks.contains(&Tok::Op(b':')) || c.toks.contains(&Tok::Braces);
        let replaces = match c.named {
            None => true,
            Some(macros) => macros && !capitals(w) && !later,
        };
        // The name in the first branch of an `#if` stays.
        let other_branch = c.named.is_none() && self.out.stmts[stmt].args != NONE;
        if none || !replaces || other_branch {
            return;
        }
        self.out.stmts[stmt].name = at;
        self.out.stmts[stmt].args = NONE;
        if let Some(c) = &mut self.block().cur {
            c.named = Some(capitals(w));
        }
    }

    /// Whether the `{` after the tokens of `c` is a part of an expression or of a type, behind
    /// which the statement goes on; and what it holds, when statements: `(goes on, declares)`.
    fn body_of(&self, c: &Cur) -> (bool, bool) {
        let words: Vec<&str> = c.toks.iter().map(|t| self.word(*t)).collect();
        let first = words.iter().find(|w| !w.is_empty()).copied().unwrap_or("");
        let last = self.word(c.last);
        let call = c.toks.contains(&Tok::Parens);
        if c.assigned || matches!(first, "return" | "co_return" | "co_yield" | "throw") {
            return (true, false);
        }
        if words.contains(&"namespace")
            || (first == "export" && c.toks.len() < 3)
            || (first == "extern" && c.last == Tok::Text)
        {
            return (false, true);
        }
        // `requires { t.on(); }`
        if last == "requires" {
            return (true, false);
        }
        let ends_head = c.last == Tok::Parens || TRAILING.contains(&last);
        let kind = |w: &&str| matches!(*w, "class" | "struct" | "union" | "enum");
        if words.iter().any(kind) && !(call && ends_head) {
            return (true, true);
        }
        // `requires requires (T t) {…}`, not the head `f() requires (…) {`.
        let requires = match c.toks[..] {
            [.., before, t @ Tok::Word(..), Tok::Parens] => {
                self.word(t) == "requires"
                    && (self.word(before) == "requires" || matches!(before, Tok::Op(b'&' | b'|')))
            }
            _ => false,
        };
        if c.last == Tok::Parens {
            return (requires, false);
        }
        // `new int[2]{…}`, not `if (x) [[likely]] {`.
        if matches!(c.last, Tok::Op(b',') | Tok::Brackets | Tok::Text) {
            return (!call, false);
        }
        // `Lamp() : on{1}`
        let from = c.toks.iter().position(|t| *t == Tok::Parens);
        if from.is_some_and(|p| c.toks[p..].contains(&Tok::Op(b':'))) {
            return (!matches!(c.last, Tok::Parens | Tok::Braces), false);
        }
        let block = call
            || c.toks.len() == 1
            || TRAILING.contains(&last)
            || matches!(last, "else" | "do")
            || CONTROL.contains(&first);
        (!block, false)
    }

    fn open(&mut self, at: usize) -> usize {
        let holds = self.blocks.binary_search(&at).is_ok();
        let lone = self.block().cur.is_none();
        let stmt = self.begin(at, "");
        self.body(stmt, at);
        let list = self.block().list;
        let block = |list, declares, goes_on| {
            Frame::Block(Block {
                list,
                declares,
                owner: stmt,
                goes_on,
                cur: None,
                prev: NONE,
                after_block: false,
            })
        };
        if self.in_group() || list {
            // A lambda or a macro's block holds statements; the rest is one expression.
            self.state.push(match holds {
                true => block(false, false, true),
                false => Frame::Group(Tok::Braces),
            });
            return stmt;
        }
        if lone {
            if self.block().declares {
                self.old_function(stmt);
            }
            self.state.push(block(false, false, false));
            return stmt;
        }
        let c = self.block().cur.clone().expect("begun");
        let (goes_on, declares) = self.body_of(&c);
        let has = |w: &str| c.toks.iter().any(|t| self.word(*t) == w);
        let list = goes_on && !holds && (c.assigned || (declares && has("enum")));
        self.state
            .push(match goes_on && !declares && !holds && !list {
                true => Frame::Group(Tok::Braces),
                false => block(list, declares, goes_on),
            });
        stmt
    }

    /// The `{` of `stmt`, outside a function, has no head of its own: the function's whose
    /// parameters are declared one by one between its arguments and its body, else unclear.
    fn old_function(&mut self, stmt: usize) {
        let mut on = vec![stmt];
        let mut p = self.out.stmts[stmt].prev;
        let end = self.out.stmts[stmt].first;
        while let Some(s) = self.out.stmts.get(p).filter(|_| on.len() < 32) {
            let head = s.old_head;
            if self.text[s.first..end].lines().any(|l| l.trim().is_empty()) {
                break;
            }
            if !head && s.end != End::Semi {
                break;
            }
            on.push(p);
            if head {
                let (first, body, branch) = (s.first, s.body, s.branch);
                let (name, args) = (s.name, s.args);
                for i in on {
                    let s = &mut self.out.stmts[i];
                    (s.first, s.body, s.branch) = (first, body, branch);
                    (s.name, s.args) = (name, args);
                    (s.end, s.maybe) = (End::Other, None);
                }
                return;
            }
            p = s.prev;
        }
        self.out.stmts[stmt].unclear = true;
    }

    fn close(&mut self, at: usize) -> usize {
        // Brackets left open inside end with it.
        let braces = |f: &Frame| !matches!(f, Frame::Group(Tok::Parens | Tok::Brackets));
        let Some(d) = self.state.iter().rposition(braces) else {
            return NONE;
        };
        self.state.truncate(d + 1);
        if let Some(Frame::Group(_)) = self.state.last() {
            self.state.pop();
            if !self.in_group() {
                self.push(Tok::Braces, at + 1);
            }
            return self.begin(at, "");
        }
        if d == 0 {
            // More ends than starts, which an `#if` may hide.
            self.finish(End::Other);
            return NONE;
        }
        self.finish(End::Other);
        let Some(Frame::Block(b)) = self.state.pop() else {
            return NONE;
        };
        if b.goes_on {
            if !self.in_group() {
                self.push(Tok::Braces, at + 1);
            }
        } else {
            self.finish(End::Other);
        }
        b.owner
    }

    fn directive(&mut self, r: &Range<usize>, word: &str, k: usize) {
        // In the middle of a statement it is a part of that.
        let open = self.in_group()
            || self.cur().is_some_and(|c| {
                let macros = c.toks.iter().all(|t| match t {
                    Tok::Word(..) => capitals(self.word(*t)),
                    t => *t == Tok::Parens,
                });
                !macros
            });
        // Not one of the branch that ends here.
        let ends = word == "endif" || word.starts_with("el");
        let within = match self.ifs.last() {
            Some(i) if ends => i.branch,
            _ => self.branch,
        };
        let stmt = match self.cur() {
            Some(c) if open && self.out.stmts[c.stmt].branch <= within => c.stmt,
            _ => NONE,
        };
        let mut j = k;
        while j < self.starts.len() && self.starts[j] < r.end {
            self.out.lines[j] = Line {
                stmt,
                branch: self.branch,
                directive: k,
            };
            j += 1;
        }
        match word {
            "if" | "if0" | "ifdef" | "ifndef" => {
                self.ifs.push(If {
                    branch: self.branch,
                    before: self.state.clone(),
                    left: Vec::new(),
                    off: word == "if0",
                });
                self.enter(self.branch);
            }
            "else" | "elif" | "elifdef" | "elifndef" => {
                let now = self.state.clone();
                let Some(i) = self.ifs.last_mut() else { return };
                if !std::mem::take(&mut i.off) {
                    i.left.push(now);
                }
                self.state = i.before.clone();
                let within = i.branch;
                self.enter(within);
            }
            "endif" => {
                let Some(mut i) = self.ifs.pop() else { return };
                self.branch = i.branch;
                if i.off {
                    self.state = i.before;
                    return;
                }
                i.left.push(self.state.clone());
                // What most is open after: a branch may hold no more than an `#error`.
                let open = |s: &State| {
                    let cur = s.iter().rev().find_map(|f| match f {
                        Frame::Block(b) => Some(b.cur.is_some()),
                        Frame::Group(_) => None,
                    });
                    (s.len(), cur)
                };
                if let Some(s) = i.left.into_iter().max_by_key(open) {
                    self.state = s;
                }
            }
            _ => {}
        }
    }

    fn enter(&mut self, within: usize) {
        self.out.branches.push(within);
        self.branch = self.out.branches.len() - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::item::line_starts;

    fn declared(name: &str, text: &str) -> Vec<Option<Result<Declared, Unclear>>> {
        let formats = crate::formats::Registry::builtin();
        let format = formats.get(name).unwrap();
        let (c, s) = crate::formats::comment::comment_ranges(format.comments().unwrap(), text);
        let starts = line_starts(text);
        let all = Declarations::of(text, &starts, &c, &s);
        (0..starts.len())
            .map(|k| all.at(text, &starts, &c, k))
            .collect()
    }

    /// Each line of `table` starts with the line an item goes above that is asked for there:
    /// `.` for none, `?` where that is not clear, `~` behind the number where a macro above
    /// may be a part of it.
    fn holds(format: &str, table: &str) {
        let rows: Vec<(&str, &str)> = (table.lines())
            .map(|l| l.split_once('|').unwrap_or((l, "")))
            .map(|(n, code)| (n.trim(), code))
            .collect();
        for nl in ["\n", "\r\n"] {
            let code: String = rows.iter().map(|(_, c)| format!("{c}{nl}")).collect();
            let got: Vec<String> = declared(format, &code)
                .into_iter()
                .map(|d| match d {
                    None => ".".into(),
                    Some(Err(_)) => "?".into(),
                    Some(Ok(d)) => {
                        let mark = if d.maybe.is_some() { "~" } else { "" };
                        format!("{}{mark}", d.first + 1)
                    }
                })
                .collect();
            let shown: String = (got.iter().zip(&rows))
                .map(|(g, (n, c))| {
                    let off = if g == n { " " } else { "!" };
                    format!("{off}{g:>3} {n:>3}|{c}\n")
                })
                .collect();
            let want: Vec<&str> = rows.iter().map(|r| r.0).collect();
            assert_eq!(got, want, "{format} {nl:?}\n{shown}");
        }
    }

    /// <tyr-item id="299da6d6-6fef-4a1e-95d8-ecb9d0631aae" type="unittest">
    /// Every line of a C file belongs to the whole of its declaration or statement: a return
    /// type on a line of its own, parameters, attributes, a body's braces in either style,
    /// tables, labels, `else`, parameters declared below the head, macros of several lines.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_of_c() {
        let table = r#"
1|#include <x.h>
.|
3|static void
3|test_gnu_style(int a,
.|               /* why */
3|               int b)
3|{
8|  int x = call(a,
8|               b);
10|  if (x
10|      && a)
10|    call(1,
10|         2);
10|  else
10|    call(2, 3);
16|  for (int i = 0;
16|       i < 3;
16|       i++) {
19|    run(i);
16|  }
21|  switch (x) {
22|  case 1:
23|    run(1);
24|    break;
25|  default: {
26|    run(2);
25|  }
21|  }
29|  do {
30|    run(3);
29|  } while (x);
32|  while (x)
32|    run(4);
34|again:
35|  x ? run(5)
35|    : run(6);
3|}
38|__attribute__((noinline))
.|
38|int plain(void) {
41|  (void)x;
42|  *p = 1;
43|  { run(1); }
44|  return (struct lamp){
44|      .on = 1,
44|  };
38|}
.|
49|typedef struct {
50|  int a,
50|      b;
52|  union { int c; };
49|} lamp_t;
.|
55|enum mode {
56|  OFF = 0,
57|  ON = (1
57|        + 2),
59|  BLINK
55|};
.|
62|static const struct row rows[] = {
63|  { "a", 1 },
64|  { "b",
64|    2 },
66|  [3] = { "c", 3 },
62|};
68|struct lamp *
68|find(struct lamp *all, enum mode m)
68|{
71|  return all;
68|}
.|
74|#define TWICE(x) \
74|  do {           \
74|    x;           \
74|  } while (0)
78|int after;
.|
80|int old(a, b)
80|    int a;
80|    char *b;
80|{
84|  return a;
80|}
.|
.|// Parentheses in "a string (" and in a comment (
88|const char *s = "(" /* ( */ ;
89|char c = '(';
90|void last(void);
"#;
        holds("c", table.trim_start());
    }

    /// <tyr-item id="cff86f49-ad34-4743-81d9-7ee98991f0ae" type="unittest">
    /// Every line of a C++ file belongs to the whole of its declaration or statement:
    /// templates, attributes, constructors with their initializers, operators, classes,
    /// lambdas, `try` and `catch`, `extern "C"` and test macros.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_of_cpp() {
        let table = r#"
1|extern "C" {
2|int one(void);
3|int two(int a,
3|        int b) {
5|  return a;
3|}
1|}  // extern "C"
8|extern "C"
8|int three(void)
8|{
8|}
12|namespace lamp {
13|template <typename T,
13|          typename = std::enable_if_t<(sizeof(T) > 4)>>
13|[[nodiscard]]
13|inline auto pick(T t) -> T {
17|  return t;
13|}
19|class Lamp final
19|    : public Base,
19|      private Other {
22|public:
23|  Lamp()
23|      : on_{false},
23|        name_("x")
23|  {
23|  }
28|  explicit Lamp(int a) : on_{a > 1} {}
29|  Lamp &operator=(const Lamp &) = delete;
30|  bool operator==(const Lamp &o) const {
31|    return on_ == o.on_;
30|  }
33|  bool operator()(int a)
33|      const noexcept override
33|  {
36|    return a;
33|  }
38|private:
39|  bool on_ = false;
40|  std::map<int,
40|           int> all_;
19|};
12|}
.|
45|TEST(Lamp, IsOn) {
46|  EXPECT_EQ(1,
46|            2);
48|  auto f = [&](int a) {
49|    return a;
48|  };
51|  EXPECT_THROW({
52|    f(1);
51|  }, Error);
54|  f(Lamp{1,
54|         2});
56|  try {
57|    f(2);
56|  } catch (const Error &e) {
59|    f(3);
56|  }
61|  std::thread t([&] {
62|    f(4);
61|  });
45|}
65|TEST_F(LampTest,
65|       IsOff)
65|{
68|  Lamp a{1}, b{2};
65|}
70|TEST_CASE("a lamp", "[lamp]") {
71|  SECTION("on") {
72|    f(1'000);
71|  }
70|}
75|int main() { return 0; }
76|auto s = R"(
.|void not_code(
76|)";
79|void behind();
80|template <int N, bool = N < limit<int>::digits>
80|struct Shift {
82|  int a;
80|};
84|void set(T t)
84|  requires (sizeof(T) > 4)
84|{
87|  a = t;
84|}
89|template <typename T>
89|  requires requires(T t) { t.on(); }
89|void on(T t) {
92|  t.on();
89|}
94|template <typename T>
94|bool same(T a, T b)
94|  requires requires { { a == b } -> std::same_as<bool>; }
94|{ return a == b; }
98|enum : char {
99|  A,
100|  B
98|};
102|void dim(int a) {
103|  if (a) [[unlikely]] {
104|    f(a);
103|  }
106|  f(a);
102|}
"#;
        holds("cpp", table.trim_start());
    }

    /// <tyr-item id="2e056274-341a-44a9-93bf-9a51eb59d5da" type="unittest">
    /// Where an `#if` or a macro without a `;` hides where a declaration starts, tyr says so:
    /// a line whose start is inside an `#if` that has ended, and a body of its own outside a
    /// function are unclear; a macro right above, which may be a part of the code or not, is
    /// left where it stands and named. An `#if` around a part of a declaration is passed.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_hides_the_start() {
        let table = r#"
1|#ifndef A_H
2|#define A_H
3|#ifdef __cplusplus
4|extern "C" {
5|#endif
6|static int
6|#ifdef WIDE
6|foo(long a)
6|#else
6|foo(int a)
6|#endif
6|{
13|#ifdef DEBUG
14|  log(a);
15|#endif
16|  call(a,
16|#ifdef WIDE
16|       1,
16|#endif
16|       2);
21|  return a;
6|}
23|#ifdef FAST
24|static inline
25|#endif
?|int bar(void)
?|{
28|  return 1;
?|}
30|#ifdef WIDE
31|int baz(long a) {
32|#else
33|int baz(int a) {
34|#endif
35|  return 2;
?|}
37|#if 0
38|not (code
39|#endif
40|int qux(void);
41|#ifdef __cplusplus
?|}
43|#endif
44|#endif
"#;
        holds("c", table.trim_start());
        let table = r#"
1|MODULE_LICENSE("MIT")
2~|int one(void) { return 1; }
3|EXPORT(int)
4~|two(void)
4~|{
4~|}
7|MODULE_NAME("x")
.|
9|int three(void);
10|API
11~|int four(void);
12|HRESULT
12|Open(int a);
14|SUITE_BEGIN(lamps)
15|TEST_CASE_A(on)
15|{
15|}
18|TEST_CASE_A(off) {
18|}
20|register_it(two)
21~|int five(void) {
21~|}
.|
24|class Lamp : public Object {
25|  Q_OBJECT
26|  Q_PROPERTY(bool on READ on)
27|public:
28|  Lamp();
29|  Q_ENUM(Mode)
30|  ~Lamp();
24|};
32|class Dim {
33|  Q_OBJECT
34~|  Dim();
32|};
36|DECLARE_ALLOC(Lamp)
37~|const Lamp *last(void);
.|
?|{
?|}
41|#error x
42|int six(void);
.|
44|{ "a", 1 },
45|{ "b",
45|  2 },
"#;
        holds("cpp", table.trim_start());
    }

    /// <tyr-item id="11a800ec-13b0-4a41-9b24-fa2b1b02494c" type="unittest">
    /// A macro without a `;` is no part of what stands below it, whatever that starts with
    /// (an attribute, a cast, `if`) and however the macro is written; one directly above it is
    /// named, a blank line between tells them apart. A `;` in parentheses that end, as in
    /// `if (T a; a)`, ends nothing, `do` without braces goes on to its `while`, and an
    /// operator's name ends with its characters.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn macros_above_and_brackets() {
        let table = r#"
1|EXPORT_IT(pot)
.|
3|__attribute__((noinline)) int lid(void)
3|{
3|}
6|EXPORT_IT(pot)
7~|[[nodiscard]] int spout(void);
8|EXPORT_IT(pot)
.|
10|(void)0;
11|static DEFINE_LOCK(a)
12|static void locked(void)
12|{
14|  GUARD
15~|  if (a) {
16|    go();
15~|  }
18|  LOCKED
19~|  go(1);
20|  Pot_BEGIN
.|
22|  go(2);
23|  UNUSED(a)
24~|  *p = 1;
12|}
26|struct lamp v = INIT(a)
27~|int after(void);
28|int wide(int a) FORMAT(1, 2)
28|  __attribute__((cold));
30|typedef struct {
31|  Pot_HEAD
32~|  int level;
30|} pot_t;
34|lower_macro
35~|void below(void);
36|static EXPORT(int)
36|named(void);
38|void loops(void) {
39|  if (std::lock_guard l(mu);
39|      ready) {
41|    go();
39|  }
43|  each (int a = 0;
43|        a < 3) {
45|    go();
43|  }
47|  do
47|    go();
47|  while (x);
50|  while (y)
50|    go();
52|  if (x)
52|    return 1;
52|  else
52|    return 0;
38|}
57|static const op ops[] = {
58|  &A::operator==,
59|  &A::operator!=,
60|  &A::operator<
57|};
"#;
        holds("cpp", table.trim_start());
    }

    /// <tyr-item id="3ff35b2c-ea3b-4d7b-99d8-a263e8f9aeb8" type="unittest">
    /// What names a declaration is read from all of its lines, so that a test whose return
    /// type stands on a line of its own is found by its name.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_declarations_name() {
        for (text, line, code) in [
            (
                "static void\ntest_a(int a,\n  int b)\n{}\n",
                1,
                "static void test_a(int a, int b)",
            ),
            (
                "static void /* x */\n#ifdef A\ntest_a(\n#endif\nint b);\n",
                2,
                "static void test_a( int b);",
            ),
            (
                "template <class T>\nvoid test_b(T t) {}\n",
                1,
                "void test_b(T t) {}",
            ),
            (
                "EXPORT(int) test_c(void)\n{}\n",
                0,
                "EXPORT(int) test_c(void)",
            ),
            ("TEST(A,\n  B) {}\n", 0, "TEST(A, B) {}"),
            (
                "static void\n#if A\ntest_a(int a)\n#else\ntest_b(void)\n#endif\n{\n}\n",
                2,
                "static void test_a(int a)",
            ),
            (
                "__attribute__((x))\nstatic int\nd(void) {}\n",
                2,
                "static int d(void) {}",
            ),
            ("Lamp::Lamp()\n  : on(1)\n{}\n", 0, "Lamp::Lamp()"),
            ("int a[] = {\n  f(1),\n};\n", 0, "int a[] = {;"),
        ] {
            let d = declared("cpp", text)[0].clone().unwrap().unwrap();
            assert_eq!((d.line, d.code.as_str()), (line, code), "{text}");
        }
    }

    /// <tyr-item id="0ee6dfb4-9a2a-44f3-b39a-5f98ef4a9449" type="unittest">
    /// The declarations of a file 16 times as long are read in less than 64 times the counted
    /// steps (quadratic: 256 times), also where its brackets never end.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn declarations_grow_with_the_file() {
        for part in [
            "int f(int a) {\n  g(a);\n}\n",
            "f((\n",
            "#if A\nint a(\n#else\n{\n",
            "DATA(1,\n",
        ] {
            let steps = |n: usize| {
                let text = part.repeat(n);
                crate::growth::steps(|| declared("c", &text)).1
            };
            let (few, many) = (steps(50), steps(800));
            assert!(many < 64 * few, "{part:?}: {few}, {many}");
        }
    }
}
