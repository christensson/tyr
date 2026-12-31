//! Items that tyr takes for text of a string, in a language whose strings it reads only roughly:
//! a regular expression, the text of a page, a quote escaped as one server alone has it can open
//! a string where the language has none, and a comment in it is then lost. Every item that stands
//! behind the mark of such a comment is told.

use super::{Code, Diagnostic, LineIndex, Severity};
use crate::formats::Views;
use crate::formats::comment::{BlockComment, CommentSpec, comment_ranges};
use crate::parse;

const OPEN: &str = "<tyr-item";
const CLOSE: &str = "</tyr-item";

/// The languages whose strings tyr reads only roughly.
const ROUGH: [&str; 8] = [
    "shell", "kotlin", "js", "ts", "csharp", "swift", "lua", "sql",
];

/// An opening tag, and where the string opens that hides it, if one does.
struct Tag {
    at: usize,
    hidden: Option<usize>,
    /// It closes itself.
    closed: bool,
}

/// The items whose opening tag stands behind a comment's mark that lies in a string. Not one
/// between backticks, nor half an item, nor one whose id or type a script puts in (`$ID`); nor
/// any below a string that never closes, which is told as that.
pub(super) fn not_read(
    rel: &str,
    text: &str,
    views: &Views,
    format: &dyn crate::formats::Format,
    index: &LineIndex,
) -> Vec<Diagnostic> {
    let Some(spec) = format.comments().filter(|_| ROUGH.contains(&format.name())) else {
        return Vec::new();
    };
    let scan = views.scan.as_bytes();
    let end = views.unclosed.map_or(text.len(), |u| u.at);
    let tags: Vec<usize> = memchr::memmem::find_iter(text.as_bytes(), OPEN)
        .take_while(|at| *at < end)
        .filter(|at| matches!(text.as_bytes().get(at + OPEN.len()), Some(c) if b" \t\r\n/>".contains(c)))
        .collect();
    if tags.iter().all(|at| scan[*at] == b'<') {
        return Vec::new();
    }
    let mut tags = behind_marks(spec, text, scan, &tags).into_iter().peekable();
    let mut out = Vec::new();
    let mut close = Some(0);
    while let Some(Tag { at, hidden, closed }) = tags.next() {
        let Some(string) = hidden else { continue };
        if !closed {
            if close.is_some_and(|c| c < at) {
                close =
                    memchr::memmem::find(&text.as_bytes()[at..], CLOSE.as_bytes()).map(|p| at + p);
            }
            // One that opens within it is no item.
            if close.is_none_or(|c| tags.peek().is_some_and(|next| next.at < c)) {
                continue;
            }
        }
        let (line, col) = index.pos(text, at);
        let opener = index.line(string);
        out.push(Diagnostic {
            item: None,
            file: rel.to_string(),
            line,
            col,
            severity: Severity::Warning,
            code: Code::ItemNotRead,
            message: format!(
                "this <tyr-item> is not read: tyr takes its comment for text of the string that \
                 opens on line {opener}. If it is a comment, a quote above it is read wrongly: \
                 move the item above that line, or write the quote in another way. If it is \
                 text, write a placeholder for its id, such as `$ID`"
            ),
        });
    }
    out
}

/// Of the opening tags at `tags` those that are read (`<` in `scan`), and those that are not
/// though they stand behind a comment's mark: on their line, or that of a block comment still
/// open. The mark lies in a string; the tag may stand below its end, which a quote in the
/// comment can be.
fn behind_marks(spec: &CommentSpec, text: &str, scan: &[u8], tags: &[usize]) -> Vec<Tag> {
    let b = text.as_bytes();
    let (comments, mut strings) = comment_ranges(spec, text);
    strings.retain(|s| {
        let literal = &text[s.clone()];
        // Swift's `#"…"#` may hold quotes, on its line.
        let one = spec.name == "swift" && !literal.contains('\n');
        let raw = one && text[..s.start].ends_with('#') && {
            let rest = &text[s.start + 1..];
            let end = rest.find(['\n', '#']).unwrap_or(rest.len());
            rest[end..].starts_with('#') && rest[..end].ends_with('"')
        };
        // `x = /'/; /* don't`: a comment, which a path (`src/*`) opens none.
        let comment = spec.block.iter().any(|b| {
            literal.rfind(&b.open).is_some_and(|at| {
                let before = literal[..at].ends_with([' ', '\t', ';', '{', '(', ',', ')', '}']);
                before && !literal[at..].contains(&b.close)
            })
        });
        !(raw || !comment && plain(literal, &text[s.end..]))
    });
    let (mut comments, mut strings) = (comments.iter().peekable(), strings.iter().peekable());
    let star = spec.block.iter().any(|b| b.star_continuation);
    // The string that holds the mark of this line, and that of each kind of block comment with
    // how many are open.
    let mut line: Option<usize> = None;
    let mut blocks = vec![(0usize, 0usize); spec.block.len()];
    let mut ends: Vec<Ends> = spec.block.iter().map(|_| Ends::default()).collect();
    // Whether nothing stands on the line yet, whether a backtick is open behind the mark, and the
    // next backtick or line end.
    let (mut blank, mut tick, mut stop) = (true, false, 0);
    let mut token = 0;
    let mut out = Vec::new();
    let mut tags = tags.iter().peekable();
    for (i, c) in b.iter().enumerate() {
        #[cfg(test)]
        crate::growth::step();
        while comments.next_if(|r| r.end <= i).is_some() {}
        while strings.next_if(|r| r.end <= i).is_some() {}
        if tags.next_if(|at| **at == i).is_some() {
            let inside = strings.peek().filter(|r| r.start <= i).map(|r| r.start);
            // Below its string a block comment is one if it ends: the `/*` of a path does not.
            let mut kinds = blocks.iter().zip(&spec.block).zip(&mut ends);
            let open = kinds.find_map(|(((open, string), block), ends)| {
                let is = *open > 0 && (inside == Some(*string) || ends.follows(b, i, block));
                is.then_some(*string)
            });
            if stop <= i {
                stop = memchr::memchr2(b'`', b'\n', &b[i..]).map_or(b.len(), |p| i + p);
                #[cfg(test)]
                crate::growth::step_by(stop - i);
            }
            let quoted = tick && b.get(stop) == Some(&b'`');
            let hidden = line.or(open).filter(|_| !quoted);
            let read = scan[i] == b'<';
            let hidden = hidden.filter(|_| !read && comments.peek().is_none_or(|r| i < r.start));
            // One named in a text, `<tyr-item>`, is none.
            if (read || hidden.is_some())
                && let Some(closed) = written(spec, text, i)
            {
                out.push(Tag {
                    at: i,
                    hidden,
                    closed,
                });
            }
        }
        if tags.peek().is_none() {
            break;
        }
        if *c == b'\n' {
            (line, blank, tick) = (None, true, false);
            continue;
        }
        let inside = strings.peek().filter(|r| r.start <= i).map(|r| r.start);
        tick ^= *c == b'`';
        let marks = |m: &str| b[i..].starts_with(m.as_bytes());
        if i >= token {
            for (block, (open, string)) in spec.block.iter().zip(&mut blocks) {
                if *open > 0 && marks(&block.close) {
                    *open -= 1;
                    token = i + block.close.len();
                } else if let Some(s) = inside.filter(|_| marks(&block.open)) {
                    if *open == 0 {
                        (*string, tick) = (s, false);
                    }
                    *open = if block.nested { *open + 1 } else { 1 };
                    token = i + block.open.len();
                }
            }
        }
        if line.is_none() && inside.is_some() {
            let starts = (spec.line.iter()).any(|l| {
                marks(&l.marker) && (!l.word_start || i == 0 || b[i - 1].is_ascii_whitespace())
            });
            if starts || star && blank && *c == b'*' {
                (line, tick) = (inside, false);
            }
        }
        blank = blank && c.is_ascii_whitespace();
    }
    out
}

/// Where the marks of a kind of block comment stand next, kept from one tag to the next.
#[derive(Default)]
struct Ends {
    open: usize,
    close: usize,
}

impl Ends {
    /// Whether the comment open at `i` ends below it, before another one opens.
    fn follows(&mut self, b: &[u8], i: usize, block: &BlockComment) -> bool {
        for (at, mark) in [
            (&mut self.open, &block.open),
            (&mut self.close, &block.close),
        ] {
            if *at <= i {
                *at = memchr::memmem::find(&b[i..], mark.as_bytes()).map_or(b.len(), |p| i + p);
                #[cfg(test)]
                crate::growth::step_by(*at - i);
            }
        }
        self.close < self.open
    }
}

/// Whether the string literal `s` is surely one: it stands on one line, between two quotes with
/// none of them in it, and its end cuts off no item: it is no quote of the tag, nor one in
/// the item's text (`after`: what follows it).
fn plain(s: &str, after: &str) -> bool {
    let body = s.trim_start_matches(['$', '@', 'e', 'E']);
    let Some(quote) = body.chars().next().filter(|c| "\"'`".contains(*c)) else {
        return false;
    };
    let body = &body[1..];
    if body.contains('\n') || !body.ends_with(quote) {
        return false;
    }
    let mut escaped = false;
    let first = body.find(|c| {
        let ends = c == quote && !escaped;
        escaped = c == '\\' && !escaped;
        ends
    });
    // `"""…"""` too.
    let whole = first.is_none_or(|at| at + 1 == body.len()) || body.starts_with([quote; 2]);
    // `Don't`, `the users' files`, `'--x'`: what follows a string is an operator, or nothing.
    let next = after.trim_start_matches([' ', '\t']).chars().next();
    let cut = next.is_some_and(|c| !"\r\n\"'`,;:.+)]}>|&?=\\/*#".contains(c));
    whole
        && body.rfind(OPEN).is_none_or(|at| {
            let rest = &body[at..];
            rest.contains('>') && (rest.contains(CLOSE) || !cut)
        })
}

/// Whether the tag at `at` closes itself, if it is written as an item's: well formed, with an
/// attribute, its id and type, where it has them, no placeholders (`$ID`, `{id}`, `…`). The marks
/// of the comment lines that it goes on over are left out.
fn written(spec: &CommentSpec, text: &str, at: usize) -> Option<bool> {
    let rest = &text[at + OPEN.len()..];
    // Up to the next tag, its own closing one as a rule.
    let mut names = memchr::memmem::find_iter(rest.as_bytes(), "tyr-item");
    let end = names.find(|at| rest[..*at].ends_with(['<', '/']));
    let mut lines = rest[..end.unwrap_or(rest.len())].lines();
    let mut attrs = lines.next()?.to_string();
    for l in lines {
        let l = l.trim_start();
        let mark = spec.line.iter().find(|m| l.starts_with(&m.marker));
        attrs.push(' ');
        attrs += match mark {
            Some(m) => (l.trim_start_matches(m.marker.as_str())).trim_start_matches(['/', '!']),
            None => l.trim_start_matches('*'),
        };
    }
    #[cfg(test)]
    crate::growth::step_by(attrs.len());
    let (attrs, closed, _) = parse::parse_attrs(&attrs, 0, false).ok()?;
    let filled = |c: char| c.is_whitespace() || "$%{}<>…\\".contains(c);
    let real = |a: &parse::AttrSpan| {
        let value = a.value.trim();
        value.is_empty() || !value.contains(filled) && value.contains(char::is_alphanumeric)
    };
    let mut named = attrs.iter().filter(|a| a.name == "id" || a.name == "type");
    (!attrs.is_empty() && named.all(real)).then_some(closed)
}

#[cfg(test)]
mod tests;
