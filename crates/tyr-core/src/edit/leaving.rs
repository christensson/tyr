//! What an item takes with it when it leaves a source file: its own comment lines, never
//! code (ADR 0019). A rule says which lines go; whether they may is checked without it.

use super::item::{comment_line, line_at};
use super::*;

/// What goes with `raw`, a closed item of the source file `doc`, when it is `how` its comment
/// ("moved out of"): the lines from its opening to its closing tag, with the empty comment line
/// that kept it apart from what else its comment says; the whole comment when that says nothing
/// else, and the blank lines that would leave a gap. Refused, with the line that is why, where
/// these hold anything but the item and marks, and where the file's code would not be the same
/// without them, byte for byte.
pub(super) fn out_of_source(
    model: &Model,
    doc: &Doc,
    raw: &RawItem,
    how: &str,
) -> Result<Range<usize>> {
    let leaving = Leaving::new(model, doc, raw, how)?;
    let span = leaving.lines()?;
    let mut rest = doc.text.clone();
    rest.replace_range(span.clone(), "");
    if let Some(line) = code_differs(&*doc.format, &doc.text, &rest) {
        return Err(leaving.refuse(&format!(
            "without it the code on line {line} would read otherwise"
        )));
    }
    Ok(span)
}

/// Whether [`out_of_source`] refuses the item for how it stands in its comment, without
/// reading the file again as it would be: for a look at many items.
pub(super) fn may_leave(model: &Model, doc: &Doc, raw: &RawItem, how: &str) -> Result<()> {
    #[cfg(test)]
    crate::growth::step();
    Leaving::new(model, doc, raw, how)?.lines().map(drop)
}

/// The first line (1-based, of `before`) where the code of a source file is not the same in
/// `after`: what stands outside comments, blank lines aside, those of a string kept.
pub(super) fn code_differs(
    format: &dyn crate::formats::Format,
    before: &str,
    after: &str,
) -> Option<usize> {
    let spec = format.comments()?;
    let (was, now) = (code_of(spec, before), code_of(spec, after));
    let mut now = now.iter().map(|(_, l)| l);
    let mut last = 1;
    for (n, l) in &was {
        if now.next() != Some(l) {
            return Some(*n);
        }
        last = *n;
    }
    now.next().map(|_| last)
}

/// How many lines of `text` hold code.
pub(super) fn code_lines(format: &dyn crate::formats::Format, text: &str) -> usize {
    format.comments().map_or(0, |spec| {
        let code = code_of(spec, text);
        code.iter().filter(|(_, l)| !l.trim().is_empty()).count()
    })
}

/// Whether the line below `code`, a line of code without its comment, belongs to it: `code` ends
/// in `\`, as each line of a macro does but its last.
pub(super) fn goes_on(language: &str, code: &str) -> bool {
    match language {
        // Blanks after it are allowed, with a warning, and `\\` goes on too.
        "c" | "cpp" => code.trim_end().ends_with('\\'),
        // A path, such as `C:\out\`.
        "yaml" => false,
        // `\\` is a backslash, and in TeX a new line.
        _ => {
            let code = code.trim_end_matches(['\r', '\n']);
            (code.len() - code.trim_end_matches('\\').len()) % 2 == 1
        }
    }
}

/// The lines of `text` that hold code, by number (1-based), without their comments. A comment
/// of several lines ends no line of code: what stands before and after it is one. But for the
/// languages where a line's end can end a statement: a break there is kept, as `\n`. A line
/// without code is one too where the line above goes on ([`goes_on`]): it ends the macro.
fn code_of(spec: &crate::formats::comment::CommentSpec, text: &str) -> Vec<(usize, String)> {
    // A byte order mark is the file's, wherever its first line goes.
    let text = text.trim_start_matches('\u{feff}');
    let (comments, strings) = crate::formats::comment::comment_ranges(spec, text);
    let mut out = Vec::new();
    let mut s = 0;
    // The line of code read so far: its number, where it starts, and what it holds.
    let (mut n, mut start, mut code) = (1, 0, String::new());
    let mut line = 1;
    // The line above goes on, and the last line kept only ends what does.
    let (mut open, mut ended) = (false, false);
    let mut end_line = |n: usize, start: usize, code: &mut String| {
        while s < strings.len() && strings[s].end <= start {
            s += 1;
        }
        let in_string = strings.get(s).is_some_and(|r| r.start < start);
        if code.ends_with('\r') {
            code.pop();
        }
        // No code follows the break: the line ends there anyway.
        while let Some(at) = code.rfind('\n').filter(|at| code[*at..].trim().is_empty()) {
            code.remove(at);
        }
        let holds = in_string || !code.trim().is_empty();
        if holds || open {
            ended = !holds;
            open = holds && goes_on(&spec.name, code);
            out.push((
                n,
                if holds {
                    std::mem::take(code)
                } else {
                    String::new()
                },
            ));
        }
        code.clear();
        ended
    };
    let breaks = matches!(spec.name.as_ref(), "js" | "ts" | "go" | "kotlin" | "swift");
    let mut from = 0;
    let ends = std::iter::once(text.len()..text.len());
    for c in comments.iter().cloned().chain(ends) {
        let mut at = from;
        for part in text[from..c.start].split_inclusive('\n') {
            if code.trim().is_empty() {
                n = line;
            }
            code.push_str(part.strip_suffix('\n').unwrap_or(part));
            at += part.len();
            if part.ends_with('\n') {
                let _ = end_line(n, start, &mut code);
                line += 1;
                start = at;
            }
        }
        let more = text[c.clone()].matches('\n').count();
        if breaks && more > 0 && !code.trim().is_empty() {
            code.push('\n');
        }
        line += more;
        from = c.end;
    }
    // At the end of the file nothing is kept from it.
    if end_line(n, start, &mut code) {
        out.pop();
    }
    out
}

impl Doc {
    /// The first thing in `range` that stands in no comment.
    pub(super) fn code_in(&self, range: Range<usize>) -> Option<usize> {
        let comments = &self.comments().0;
        let first = comments.partition_point(|c| c.end <= range.start);
        let mut from = range.start;
        let gap = |r: Range<usize>| {
            let t = self.text.get(r.clone())?;
            let blank = t.len() - t.trim_start().len();
            (blank < t.len()).then_some(r.start + blank)
        };
        for c in comments[first..].iter().take_while(|c| c.start < range.end) {
            if let Some(at) = gap(from..c.start.max(from)) {
                return Some(at);
            }
            from = c.end;
        }
        gap(from..range.end.max(from))
    }
}

/// An item about to leave a source file.
struct Leaving<'a> {
    model: &'a Model,
    doc: &'a Doc,
    raw: &'a RawItem,
    close: Range<usize>,
    how: &'a str,
}

/// A block comment: all of it, and what stands between its marks.
type Block = (Range<usize>, Range<usize>);

impl<'a> Leaving<'a> {
    fn new(model: &'a Model, doc: &'a Doc, raw: &'a RawItem, how: &'a str) -> Result<Self> {
        let close = raw.close.clone();
        let close = close.ok_or_else(|| err!(InvalidInput, "the item is not terminated"))?;
        Ok(Leaving {
            model,
            doc,
            raw,
            close,
            how,
        })
    }

    fn refuse(&self, why: &str) -> crate::Error {
        let name = name_in(self.model, self.doc, self.raw);
        let (first, last) = (
            self.line_no(self.raw.open.start),
            self.line_no(self.close.start),
        );
        let lines = match first == last {
            true => first.to_string(),
            false => format!("{first}-{last}"),
        };
        err!(
            NotAllowed,
            "{}",
            crate::hint!(
                "{name} cannot be {} its comment: {why}; edit {}:{lines} (`tyr edit {}`)",
                self.how,
                self.model.rel_path(&self.doc.path),
                crate::api::name_word(&name)
            )
        )
    }

    fn line_no(&self, at: usize) -> usize {
        self.doc.text[..at].matches('\n').count() + 1
    }

    /// Where the file's text starts, after a byte order mark.
    fn top(&self) -> usize {
        self.doc.text.len() - self.doc.text.trim_start_matches('\u{feff}').len()
    }

    /// The start of the line holding `at`.
    fn start_of(&self, at: usize) -> usize {
        let start = self.doc.text[..at].rfind('\n').map_or(0, |p| p + 1);
        start.max(self.top())
    }

    /// The start of the line below the one holding `at`.
    fn below(&self, at: usize) -> usize {
        (self.doc.line_end(at) + 1).min(self.doc.text.len())
    }

    fn blank(&self, r: Range<usize>) -> bool {
        self.doc.text[r].trim().is_empty()
    }

    fn code_in(&self, range: Range<usize>) -> Option<usize> {
        self.doc.code_in(range)
    }

    /// The comment holding `at`: a block comment, or `None` in a line comment.
    fn comment_at(&self, at: usize) -> Option<(Range<usize>, Option<Block>)> {
        let text = &self.doc.text;
        let comments = &self.doc.comments().0;
        let c = comments.get(comments.partition_point(|c| c.end <= at))?;
        let c = Some(c.clone()).filter(|c| c.start <= at)?;
        let marks = |s: &CommentStyle| match s {
            CommentStyle::Block { open, close, .. } => {
                let inner = c.start + open.len()..c.end.saturating_sub(close.len());
                let of = text[c.clone()].starts_with(open.as_str())
                    && text[..c.end].ends_with(close.as_str())
                    && inner.start <= inner.end;
                of.then_some((open.len(), inner))
            }
            CommentStyle::Line { .. } => None,
        };
        // The longest opener: `/**` rather than `/*`.
        let block = (self.doc.styles.iter().filter_map(marks)).max_by_key(|(len, _)| *len);
        let block = block.map(|(_, inner)| (c.clone(), inner));
        Some((c, block))
    }

    /// Whether `t` is a line comment's marker, alone or drawn longer (`////`, `##`).
    fn line_mark(&self, t: &str) -> bool {
        self.doc.styles.iter().any(|s| match s {
            CommentStyle::Line { marker } => t.strip_prefix(marker.as_str()).is_some_and(|rest| {
                rest.is_empty()
                    || (!marker.contains(char::is_alphanumeric)
                        && rest.chars().all(|c| marker.contains(c)))
            }),
            CommentStyle::Block { .. } => false,
        })
    }

    /// Whether nothing stands in `r`, inside a block comment, but the marks its lines are
    /// drawn with.
    fn only_marks(&self, r: Range<usize>) -> bool {
        let star = |t: &str| {
            let star = |s: &CommentStyle| matches!(s, CommentStyle::Block { star: true, .. });
            self.doc.styles.iter().any(star) && t.chars().all(|c| c == '*')
        };
        (self.doc.text[r].split('\n').map(str::trim))
            .all(|t| t.is_empty() || star(t) || self.line_mark(t))
    }

    /// Where the line at `at` stands, in a YAML file.
    fn yaml_line(&self, at: usize) -> YamlLine {
        match self.doc.format.name() {
            "yaml" => yaml_line(&self.doc.text, &self.doc.comments().0, at),
            _ => YamlLine::Other,
        }
    }

    /// The lines that go, each checked to be the item's or a mark.
    fn lines(&self) -> Result<Range<usize>> {
        let (doc, text) = (self.doc, &self.doc.text);
        let (open, close) = (&self.raw.open, &self.close);
        let own = self.start_of(open.start)..self.below(close.end);
        let on = |at: usize| self.line_no(at);
        if let Some(at) = self.code_in(open.start..close.end) {
            let why = format!("code stands between its tags, on line {}", on(at));
            return Err(self.refuse(&why));
        }
        let code_beside =
            |at: usize| self.refuse(&format!("code stands on line {} beside it", on(at)));
        let beside = self.code_in(own.start..open.start);
        if let Some(at) = beside.or_else(|| self.code_in(close.end..own.end)) {
            return Err(code_beside(at));
        }
        for r in doc.parsed.raw.iter().filter(|r| r.open != *open) {
            let all = r.open.start..r.close.as_ref().map_or(r.open.end, |c| c.end);
            if all.start < own.end && own.start < all.end {
                let at = all.start.max(own.start);
                let why = format!("it shares line {} with another item", on(at));
                return Err(self.refuse(&why));
            }
        }
        let text_beside = |at: usize| {
            let why = format!("other text stands on line {} beside its tags", on(at));
            self.refuse(&why)
        };
        let (Some((first, first_block)), Some((last, last_block))) =
            (self.comment_at(open.start), self.comment_at(close.start))
        else {
            bail!(Internal, "a tag of a source file stands in no comment");
        };
        // On its first line: nothing but what opens the comment or draws its lines.
        let marks_before = match &first_block {
            None => self.line_mark(text[first.start..open.start].trim()),
            Some((_, inner)) => self.only_marks(inner.start.max(own.start)..open.start),
        };
        if !marks_before || !self.blank(own.start..first.start.max(own.start)) {
            return Err(text_beside(open.start));
        }
        let marks_after = match &last_block {
            None => self.blank(close.end..last.end),
            Some((_, inner)) => self.only_marks(close.end..inner.end.min(own.end).max(close.end)),
        };
        if !marks_after || !self.blank(last.end.min(own.end)..own.end) {
            return Err(text_beside(close.start));
        }
        let span = match (&first_block, &last_block) {
            (None, None) => self.of_the_comment(own.clone(), None),
            _ => {
                // What a block comment says before the item, and after it.
                let alone_above = first_block.as_ref().is_none_or(|(c, inner)| {
                    self.only_marks(inner.start..open.start)
                        && self.blank(self.start_of(c.start)..c.start)
                });
                let alone_below = last_block.as_ref().is_none_or(|(c, inner)| {
                    self.only_marks(close.end..inner.end) && self.blank(c.end..self.below(c.end))
                });
                let opens = first_block.is_some() && first.start >= own.start;
                let closes = last_block.is_some() && last.end <= own.end;
                if alone_above && alone_below {
                    let top = first_block.as_ref().map_or(own.start, |(c, _)| c.start);
                    let end = last_block.as_ref().map_or(close.end, |(c, _)| c.end);
                    self.no_gap(self.start_of(top)..self.below(end))
                } else if opens || closes || first != last {
                    // The mark that opens or closes the comment stands on the item's lines, and
                    // what else it holds stays: neither can be cut through.
                    let around = |c: &Range<usize>| {
                        let above = self.code_in(self.start_of(c.start)..c.start);
                        above.or_else(|| self.code_in(c.end..self.below(c.end)))
                    };
                    if let Some(at) = around(&first).or_else(|| around(&last)) {
                        return Err(code_beside(at));
                    }
                    let side = if alone_above { "after" } else { "before" };
                    let why = format!("other text stands in its comment {side} it");
                    return Err(self.refuse(&why));
                } else {
                    self.of_the_comment(own.clone(), first_block.as_ref())
                }
            }
        };
        if let Some(at) = self.code_in(span.clone()) {
            return Err(code_beside(at));
        }
        // A line that goes on below (a macro of C, a command of a shell) would take the next
        // line of code for its own.
        let above = (span.start > self.top()).then(|| self.start_of(span.start - 1));
        if let Some(ls) = above
            && line_at(text, ls).trim_end().ends_with('\\')
        {
            return Err(self.refuse(&format!(
                "line {} above it ends in \\, which would join it to the line below",
                on(ls)
            )));
        }
        if matches!(
            self.yaml_line(own.start),
            YamlLine::Text | YamlLine::Quoted(_)
        ) {
            return Err(self.refuse("it stands in a text of the YAML file"));
        }
        Ok(span)
    }

    /// `own`, the item's lines, with the empty line of its comment that kept it apart: `block`,
    /// or the line comments directly above each other. All of these when they say nothing else.
    fn of_the_comment(&self, own: Range<usize>, block: Option<&Block>) -> Range<usize> {
        let (doc, text) = (self.doc, &self.doc.text);
        let comments = &doc.comments().0;
        // The line above the one that starts at `at`, and what it holds.
        let above = |at: usize| {
            let ls = (at > self.top()).then(|| self.start_of(at - 1))?;
            Some((ls, text[ls..at].trim()))
        };
        let within = |ls: usize| match block {
            Some((r, inner)) => {
                r.start < ls && ls < inner.end && !text[ls..inner.end].trim().is_empty()
            }
            None => comment_line(text, comments, ls),
        };
        let says_nothing = |t: &str| match block {
            Some(_) => matches!(t.trim(), "" | "*"),
            None => (doc.styles.iter())
                .any(|s| matches!(s, CommentStyle::Line { marker } if marker == t.trim())),
        };
        let (mut top, mut end) = (own.start, own.end);
        while let Some((ls, _)) = above(top).filter(|(ls, t)| within(*ls) && says_nothing(t)) {
            top = ls;
        }
        while end < text.len() && within(end) && says_nothing(&text[end..self.below(end)]) {
            end = self.below(end);
        }
        let more_above = match block {
            Some((_, inner)) => !self.only_marks(inner.start..top.max(inner.start)),
            None => above(top).is_some_and(|(ls, _)| within(ls)),
        };
        let more_below = end < text.len() && within(end);
        let mut span = own;
        match (more_above, more_below) {
            // Line comments that say nothing else.
            (false, false) if block.is_none() => return self.no_gap(top..end),
            // The last of them: what keeps it apart is above it.
            (true, false) if top < span.start => span.start = self.start_of(span.start - 1),
            (true, true) if top < span.start && end > span.end => {
                span.start = self.start_of(span.start - 1)
            }
            // Put right above an item: the empty line came with it.
            (true, true)
                if top < span.start
                    && [
                        above(top).map(|a| a.1),
                        Some(text[end..self.below(end)].trim()),
                    ]
                    .iter()
                    .flatten()
                    .all(|t| t.contains("tyr-item")) =>
            {
                span.start = self.start_of(span.start - 1)
            }
            (false, true) if end > span.end => span.end = self.below(span.end),
            _ => {}
        }
        span
    }

    /// `span`, a whole comment, with as many of the blank lines below it as stand above it, so
    /// that the larger gap stays; at the file's top with all below it, at its end with all
    /// above it. A blank line stays between two others: it may keep an item above from the
    /// code below.
    fn no_gap(&self, span: Range<usize>) -> Range<usize> {
        let text = &self.doc.text;
        let (mut top, mut end) = (span.start, span.end);
        let mut above = 0usize;
        while top > self.top() && self.blank(self.start_of(top - 1)..top) {
            top = self.start_of(top - 1);
            above += 1;
        }
        // The blank lines above are a value's: with one more below, it would read otherwise.
        if self.yaml_line(top) == YamlLine::Kept {
            while end < text.len() && self.blank(end..self.below(end)) {
                end = self.below(end);
            }
            return span.start..end;
        }
        if end == text.len() {
            return top..end;
        }
        let all = span.start == self.top();
        while (all || above > 0) && end < text.len() && self.blank(end..self.below(end)) {
            end = self.below(end);
            above = above.saturating_sub(1);
        }
        span.start..end
    }
}

/// Where a line of a YAML file stands.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum YamlLine {
    /// In a text a `#` belongs to: a block scalar (`run: |`).
    Text,
    /// In quotes open since a line above.
    Quoted(char),
    /// Right below a block scalar that keeps the blank lines after it (`|+`).
    Kept,
    Other,
}

/// Where the line of the YAML file `text` stands that starts at `at`.
pub(super) fn yaml_line(text: &str, comments: &[Range<usize>], at: usize) -> YamlLine {
    // The column of the node the open scalar belongs to, of its text once that began, and
    // whether it keeps blank lines.
    let mut scalar: Option<(isize, Option<usize>, bool)> = None;
    let mut quote: Option<char> = None;
    let mut ls = 0;
    for line in text.split_inclusive('\n') {
        let here = ls;
        ls += line.len();
        let line = line.trim_start_matches('\u{feff}').trim_end();
        if line.is_empty() {
            continue;
        }
        if let Some(q) = quote {
            if here >= at {
                return YamlLine::Quoted(q);
            }
            if closed_at(line, q).is_some() {
                quote = None;
            }
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some((node, column, keeps)) = scalar
            && column.map_or(indent as isize > node, |c| indent >= c)
        {
            if here >= at {
                return YamlLine::Text;
            }
            scalar = Some((node, Some(column.unwrap_or(indent)), keeps));
            continue;
        }
        if here >= at {
            return match scalar {
                Some((.., true)) => YamlLine::Kept,
                _ => YamlLine::Other,
            };
        }
        // Without the comment at its end.
        let next = comments.get(comments.partition_point(|c| c.end <= here));
        let code = match next.filter(|c| c.start < here + line.len()) {
            Some(c) => &line[..c.start.saturating_sub(here).min(line.len())],
            None => line,
        };
        quote = left_open(code);
        scalar = yaml_text_below(code).map(|(node, column)| {
            let mark = code.split_whitespace().last().unwrap_or_default();
            (node, column, mark.contains('+'))
        });
    }
    YamlLine::Other
}

/// Where the quotes `q` end in `text`, which starts inside them.
pub(super) fn closed_at(text: &str, q: char) -> Option<usize> {
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' if q == '"' => drop(chars.next()),
            '\'' if q == c && chars.peek().is_some_and(|(_, n)| *n == q) => drop(chars.next()),
            _ if c == q => return Some(i),
            _ => {}
        }
    }
    None
}

/// The quotes that the line `code` of a YAML file opens for a value and does not close; those
/// within a plain value (`don't`) are text.
fn left_open(code: &str) -> Option<char> {
    let mut at = 0;
    while let Some(p) = code[at..].find(['"', '\'']) {
        let (before, rest) = code.split_at(at + p);
        let q = rest.chars().next()?;
        let value = match before.trim_end() {
            "" => true,
            b if b.ends_with(['[', '{', ',']) => true,
            b if b.len() == before.len() => false,
            b => {
                let last = b.split_whitespace().last().unwrap_or_default();
                b.ends_with([':', '-', '?']) || last.starts_with(['!', '&'])
            }
        };
        at += p + 1;
        if value {
            match closed_at(&code[at..], q) {
                Some(end) => at += end + 1,
                None => return Some(q),
            }
        }
    }
    None
}

/// Whether the line `code` of a YAML file opens a block scalar: the column of the node it
/// belongs to (-1: the document), and that of its text where the line says it.
pub(super) fn yaml_text_below(code: &str) -> Option<(isize, Option<usize>)> {
    let code = code.trim_end();
    let at = code.rfind(char::is_whitespace).map_or(0, |p| p + 1);
    let (before, mark) = code.split_at(at);
    let digits = mark.strip_prefix(['|', '>'])?;
    if !digits.chars().all(|c| matches!(c, '+' | '-' | '1'..='9')) {
        return None;
    }
    let mut column = before.len() - before.trim_start().len();
    let mut rest = before.trim();
    let mut node = column as isize - 1;
    if let Some(r) = rest.strip_prefix("---") {
        (node, rest) = (-1, r.trim_start());
    }
    // `- - run: |`: the text belongs to the key, without one to the last dash.
    while let Some(r) = rest.strip_prefix(['-', '?']) {
        if !(r.is_empty() || r.starts_with(' ')) {
            break;
        }
        node = column as isize;
        column += rest.len() - r.trim_start().len();
        rest = r.trim_start();
    }
    let named = |t: &str| t.starts_with(['!', '&']);
    match rest.split_whitespace().last() {
        _ if rest.split_whitespace().all(named) => {}
        Some(last) if last.ends_with(':') || named(last) => node = column as isize,
        _ => return None,
    }
    let digit = digits.chars().find_map(|c| c.to_digit(10));
    Some((node, digit.map(|d| (node.max(0) + d as isize) as usize)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::places::{At, outline};

    const A: &str = "11111111-0000-4000-8000-00000000000a";
    const B: &str = "22222222-0000-4000-8000-00000000000b";

    /// A model that declares languages of its own, next to the built-in ones.
    fn model(dir: &Path) -> Model {
        let yaml = concat!(
            "files:\n",
            "  - {name: vhdl, extensions: [.vhd], comments: {line: ['--'], strings: ['\"']}}\n",
            "  - {name: tex, extensions: [.tex], comments: {line: ['%']}}\n",
            "  - {name: vb, extensions: [.vb], comments: {line: [\"'\", REM], strings: ['\"']}}\n",
            "  - {name: xmlish, extensions: [.hx], comments: {block: [['<!--', '-->']]}}\n",
            "items:\n  - name: test\n",
        );
        Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// `text` without the item [`A`], or why not.
    fn without(m: &Model, file: &str, text: &str) -> Result<String> {
        let doc = Doc::from_text(m, &m.root.join(file), text.to_string()).unwrap();
        let raw = doc.item(A).unwrap();
        let looked = may_leave(m, &doc, raw, "moved out of").map_err(|e| e.to_string());
        let span = out_of_source(m, &doc, raw, "moved out of");
        let said = span.as_ref().map(drop).map_err(|e| e.to_string());
        assert_eq!(looked, said, "a look says what the move does");
        let mut rest = text.to_string();
        rest.replace_range(span?, "");
        Ok(rest)
    }

    /// `<A` and `<B` as opening tags, `>>` as the closing one.
    fn tags(t: &str) -> String {
        t.replace("<A", &format!("<tyr-item id=\"{A}\" type=\"test\">"))
            .replace("<B", &format!("<tyr-item id=\"{B}\" type=\"test\">"))
            .replace(">>", "</tyr-item>")
    }

    /// <tyr-item id="67cd00af-98bc-4253-ba7c-32efd2cf01d1" type="unittest">
    /// What goes with an item that leaves a source file, line by line, with LF and with CRLF:
    /// its own lines, the empty comment line that kept it apart, the marks of a comment that
    /// says nothing else, and of the blank lines those that would leave a gap; the code, the
    /// other words of the comment and the other items stay.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_the_items_own_lines_go() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        // Lines marked `-` go, the others stay.
        let cases = [
            (
                "a.rs",
                " /// Says what.\n-///\n-/// <A\n-/// Checks it.\n-/// >>\n #[test]\n fn t() {}\n",
            ),
            (
                "two.rs",
                "-/// <A\n-/// One.\n-/// >>\n-///\n /// <B\n /// Two.\n /// >>\n #[test]\n fn t() {}\n",
            ),
            (
                "last.rs",
                " /// <B\n /// Two.\n /// >>\n-///\n-/// <A\n-/// >>\n fn t() {}\n",
            ),
            (
                "module.rs",
                " //! Module text.\n-//!\n-//! <A\n-//! >>\n \n use x;\n",
            ),
            ("long.rs", "-//// <A\n-//// >>\n fn a() {}\n"),
            ("blank.rs", "-// <A\n-\n-// >>\n fn a() {}\n"),
            (
                "doxygen.c",
                " /**\n  * \\brief Checks.\n- *\n- * <A\n- * Checks it.\n- * >>\n  */\n void test_x(void) {}\n",
            ),
            (
                "A.java",
                "-/**\n- * <A\n- * Checks it.\n- * >>\n- */\n @Test\n void a() {}\n",
            ),
            (
                "stars.c",
                "-/*****\n- ** <A\n- ** >>\n- *****/\n void a(void) {}\n",
            ),
            ("one.c", "-/* <A T.>> */\n fn t() {}\n"),
            ("apart.c", "-/* <A */\n-/* T.>> */\n fn t() {}\n"),
            ("code.c", " int x; /*\n-  * <A\n-  * >>\n  */\n int y;\n"),
            ("gone.rs", " fn a() {}\n \n-// <A\n-// >>\n-\n fn b() {}\n"),
            (
                "more.rs",
                " fn a() {}\n \n-// <A\n-// >>\n-\n \n fn b() {}\n",
            ),
            ("top.rs", "-// <A\n-// >>\n-\n-\n fn b() {}\n"),
            ("end.rs", " fn a() {}\n-\n-\n-// <A\n-// >>\n"),
            ("alone.py", "-# <A\n-# >>\n"),
            (
                "loose.py",
                " x = 1\n \n \n-# <A\n-# >>\n-\n-\n def a(): pass\n",
            ),
            (
                "above.py",
                " @a\n-# <A\n-# >>\n @b\n def test_a():\n     pass\n",
            ),
            (
                "text.py",
                " x = '''\n\n # <no\n '''\n-# <A\n-# >>\n def a(): pass\n",
            ),
            ("a.sql", "---- <A\n--- >>\n SELECT 1;\n"),
            ("a.lua", " --[[\n What.\n-\n-<A\n->>\n ]]\n x = 1\n"),
            ("marks.lua", "---[[\n--- <A\n--- >>\n---]]\n x = 1\n"),
            ("a.sh", " #!/bin/sh\n \n-# <A\n-# >>\n cat <<E\n # no\n E\n"),
            (
                "a.yaml",
                " on: push\n jobs:\n   - run: |\n       # text\n       make\n-  # <A\n-  # >>\n   - name: x | y\n",
            ),
            (
                "kept.yaml",
                " a: |+\n   text\n \n-# <A\n-# >>\n-\n-\n b: don't\n",
            ),
            ("end.yaml", " a: |+\n   text\n \n-# <A\n-# >>\n"),
            (
                "quotes.yaml",
                " a: \"x # y\n   z\"\n b: don't\n c: [ 'it''s' ]\n-# <A\n-# >>\n d: 1\n",
            ),
            (
                "key.yaml",
                " a:\n   - run: |\n       make\n-    # <A\n-    # >>\n     name: x\n",
            ),
            ("a.toml", "-# <A\n-# >>\n a = '''\n # b'''\n"),
            ("a.vhd", "---- <A\n--- >>\n signal x;\n"),
            ("a.tex", "-% <A\n-% >>\n \\section{A}\n"),
            ("a.vb", "-' <A\n-' >>\n Sub A()\n"),
            ("rem.vb", "-REM <A\n-REM >>\n Sub A()\n"),
            ("a.hx", "-<!-- <A\n- >> -->\n <p>\n"),
        ];
        for (file, lines) in cases {
            let of = |marks: &[char]| -> String {
                let lines = lines.split_inclusive('\n');
                let kept = lines.filter(|l| l.starts_with(marks) || l.trim().is_empty());
                kept.map(|l| l.strip_prefix(marks).unwrap_or(l)).collect()
            };
            for nl in ["\n", "\r\n"] {
                let before = tags(&of(&['-', ' '])).replace('\n', nl);
                let after = tags(&of(&[' '])).replace('\n', nl);
                assert_eq!(without(&m, file, &before).unwrap(), after, "{file} {nl:?}");
                // A byte order mark is the file's.
                let bom = |t: &str| format!("\u{feff}{t}");
                let marked = without(&m, file, &bom(&before)).unwrap();
                assert_eq!(marked, bom(&after), "{file} {nl:?}");
            }
        }
    }

    /// <tyr-item id="487f2eaf-d246-46df-9121-2b0fa6d0af68" type="unittest">
    /// An item stays in a source file when what goes with it could be more than its own, and
    /// the refusal names the line and the command that opens it: code between its tags or
    /// beside them, other text or another item on its lines or behind the mark that opens or
    /// closes its comment, a line above that ends in a backslash, a text of a YAML file. With
    /// LF and with CRLF, in a look as in the move.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_not_the_items_keeps_it() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let beside = "other text stands on line 1 beside its tags";
        let after = "other text stands in its comment after it";
        let before = "other text stands in its comment before it";
        let yaml = "it stands in a text of the YAML file";
        let cases = [
            (
                "a.rs",
                "/// <A\n/// Text.\nfn t() {}\n/// >>\nfn u() {}\n",
                "code stands between its tags, on line 3",
                "1-4",
            ),
            (
                "b.c",
                "/* <A */ let x = 1; /* >> */\n",
                "code stands between its tags, on line 1",
                "1",
            ),
            (
                "c.c",
                "/* <A */\nint x;\n/* >> */\n",
                "code stands between its tags, on line 2",
                "1-3",
            ),
            (
                "d.rs",
                "\nfn t() {} // <A T>>\n",
                "code stands on line 2 beside it",
                "2",
            ),
            (
                "e.c",
                "/* <A\n >> */ int x;\n",
                "code stands on line 2 beside it",
                "1-2",
            ),
            (
                "f.c",
                "/* <A\n >>\n*/ int x;\n",
                "code stands on line 3 beside it",
                "1-2",
            ),
            ("g.rs", "/// Note: <A\n/// >>\nfn t() {}\n", beside, "1-2"),
            ("h.rs", "/// - [ ] <A\n/// >>\nfn t() {}\n", beside, "1-2"),
            ("i.rs", "/// <A >> See x.\nfn t() {}\n", beside, "1"),
            ("j.c", "/* a */ /* <A >> */\n", beside, "1"),
            ("k.c", "// <A >> \\\nint x;\n", beside, "1"),
            (
                "l.c",
                "/* <A >> <B >> */\n",
                "it shares line 1 with another item",
                "1",
            ),
            (
                "m.c",
                "#define FOO 1 \\\n// <A\n// >>\nint x;\n",
                "line 1 above it ends in \\, which would join it to the line below",
                "2-3",
            ),
            (
                "n.sh",
                "make \\\n# <A\n# >>\n\nb\n",
                "line 1 above it ends in \\, which would join it to the line below",
                "2-3",
            ),
            (
                "o.c",
                "/** <A\n * >>\n * More.\n */\nint x;\n",
                after,
                "1-2",
            ),
            ("p.c", "/** More.\n * <A\n * >> */\nint x;\n", before, "2-3"),
            ("q.c", "/* More.\n<A */\n/*\n>> */\nint x;\n", before, "2-4"),
            (
                "r.yml",
                "a:\n  run: |\n    # <A\n    # >>\n    make\n",
                yaml,
                "3-4",
            ),
            (
                "s.yml",
                "- - run: !!str >-2 # why\n      x\n\n      # <A\n      # >>\n",
                yaml,
                "4-5",
            ),
            ("t.yml", "- |\n # <A\n # >>\n", yaml, "2-3"),
            ("u.yml", "--- |\n# <A\n# >>\n", yaml, "2-3"),
            (
                "v.yml",
                "a: \"x \\\" y\n  # <A\n  # >>\n  z\"\n",
                yaml,
                "2-3",
            ),
            (
                "w.yml",
                "- !!str 'it''s\n  # <A\n  # >>\n  z'\n",
                yaml,
                "2-3",
            ),
        ];
        for (file, text, why, lines) in cases {
            for nl in ["\n", "\r\n"] {
                let text = tags(text).replace('\n', nl);
                let e = without(&m, file, &text).unwrap_err();
                let want = format!(
                    "11111111 cannot be moved out of its comment: {why}; edit {file}:{lines} (`tyr edit 11111111`)"
                );
                assert_eq!(e.to_string(), want, "{nl:?}");
                assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
            }
        }
    }

    /// <tyr-item id="88bdc1df-5c13-44c6-96ab-cfde3e2e16de" type="unittest">
    /// The check of the code sees what a rule would miss: a line gone, one more, one that
    /// reads otherwise, a comment that now holds code and one that no longer does, a blank
    /// line in a string; comments, blank lines outside strings and line ends are no code, and
    /// a comment that takes several lines now leaves the code around it one line, but in
    /// JavaScript, where that can end a statement.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_code_is_compared() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let ft = |file: &str| m.file_type_for(&m.root.join(file)).unwrap().format.clone();
        let c = "int a;\n/* x\n */\nint b; // y\n";
        for (file, before, after, line) in [
            ("a.c", c, "int a;\r\n\r\nint b; // z", None),
            ("a.c", c, "int a;\n", Some(4)),
            ("a.c", c, "int a;\n/* x\nint b; // y\n", Some(4)),
            ("a.c", c, "int a;\n */\nint b; // y\n", Some(4)),
            ("a.c", c, "int a;\nint b; // y\nint c;\n", Some(4)),
            ("a.c", c, "int a;\nint  b;\n", Some(4)),
            ("a.c", "a; /* x */ b;\n", "a; /* x\n * y\n */ b;\n", None),
            ("a.c", "  /* x */ b;\n", "  /* x\n */ b;\n", None),
            ("a.c", "a; /* x */ b;\n", "a; // x\n b;\n", Some(1)),
            (
                "a.js",
                "return /* x */ 1;\n",
                "return /* x\n */ 1;\n",
                Some(1),
            ),
            ("a.js", "a; /* x */ \nb;\n", "a; /* x\n */ \nb;\n", None),
            ("a.py", "x = '''\n\n'''\n", "x = '''\n'''\n", Some(2)),
            ("a.py", "x = '''\n# a\n'''\n", "x = '''\n'''\n", Some(2)),
            ("a.md", "a", "b", None),
        ] {
            assert_eq!(code_differs(&*ft(file), before, after), line, "{after:?}");
        }
    }

    /// The source files of the project at `root`, each with its text and its items' ids.
    fn sources(root: &Path) -> (Model, Vec<(PathBuf, String, Vec<String>)>) {
        let p = crate::scan::Project::load(root).unwrap();
        let mut files: std::collections::BTreeMap<PathBuf, Vec<String>> = Default::default();
        for it in &p.items {
            if !p.model.file_type_for(&it.path).unwrap().is_markdown() {
                files
                    .entry(it.path.clone())
                    .or_default()
                    .push(it.id.clone());
            }
        }
        let read = |(path, ids): (PathBuf, Vec<String>)| {
            let text = std::fs::read_to_string(&path).unwrap();
            (path, text, ids)
        };
        (p.model, files.into_iter().map(read).collect())
    }

    /// This repository and its examples.
    fn projects() -> Vec<PathBuf> {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let examples = std::fs::read_dir(top.join("examples")).unwrap().flatten();
        std::iter::once(top)
            .chain(examples.map(|e| e.path()))
            .collect()
    }

    /// <tyr-item id="89597ce9-4d01-4a39-8351-9a2a863eab43" type="unittest">
    /// Every item in the source files of this repository and of the examples can be moved out
    /// of its file or deleted from it, and what goes are comment lines and blank lines only:
    /// without all of a file's items, or one in ten of them alone, its code is the same.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_item_here_can_leave() {
        let mut n = 0;
        for root in projects() {
            let (m, files) = sources(&root);
            for (path, text, ids) in files {
                let doc = Doc::from_text(&m, &path, text).unwrap();
                let mut gone = vec![false; doc.text.len()];
                for id in ids {
                    let raw = doc.item(&id).unwrap();
                    let leaving = Leaving::new(&m, &doc, raw, "deleted from").unwrap();
                    let span = leaving.lines().unwrap();
                    for l in doc.text[span.clone()].lines().map(str::trim) {
                        let comment = ["//", "#", "*", "/*"].iter().any(|c| l.starts_with(c));
                        assert!(l.is_empty() || comment, "{}: {l}", path.display());
                    }
                    gone[span.clone()].fill(true);
                    n += 1;
                    if n % 10 == 0 {
                        assert_eq!(out_of_source(&m, &doc, raw, "deleted from").unwrap(), span);
                    }
                }
                // Whole lines go, so no character is cut.
                let left: Vec<u8> = (doc.text.bytes().zip(&gone))
                    .filter_map(|(b, gone)| (!gone).then_some(b))
                    .collect();
                let left = String::from_utf8(left).unwrap();
                let differs = code_differs(&*doc.format, &doc.text, &left);
                assert_eq!(differs, None, "{}", path.display());
            }
        }
        assert!(n > 1500, "{n}");
    }

    /// <tyr-item id="c4dc8a39-1c0e-4f54-9d8e-5d0cf2f0a7b1" type="unittest">
    /// No edit of an item in the source files of this repository and of the examples is taken
    /// for one of the code: each gets a field and a link, in memory, and none is refused.
    /// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_item_here_can_be_edited() {
        let mut n = 0;
        for root in projects() {
            let (m, files) = sources(&root);
            let mut items = Vec::new();
            for (path, _, ids) in files {
                items.extend(ids.into_iter().map(|id| {
                    let value = Some("x".to_string());
                    let field = Change::Field {
                        name: "x-new".into(),
                        value,
                        node: false,
                    };
                    let link = Change::Link(NewLink {
                        link_type: "x-link".into(),
                        target: B.into(),
                        project: None,
                        reviewed: None,
                        text: None,
                        unknown: Vec::new(),
                    });
                    let changes = vec![field, link];
                    (path.clone(), ItemChanges { id, changes })
                }));
            }
            n += items.len();
            let refused = plan_files(&m, items).refused;
            let why: Vec<String> = refused.iter().map(|(_, e)| e.to_string()).collect();
            assert!(why.is_empty(), "{why:?}");
        }
        assert!(n > 1500, "{n}");
    }

    /// <tyr-item id="0d9f3f0e-52a7-4c0b-a7bb-8f1b5b0f6c2d" type="unittest">
    /// An ordinary edit is made wherever an item stands, with LF, CRLF and a byte order mark:
    /// after code on its line, between code in one block comment that then takes more lines,
    /// above and around code that no edited tag holds, in a file that is no valid code, in a
    /// language the model declares. A field, a link and its removal leave the code as it was.
    /// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ordinary_edits_are_made() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        for (file, text) in [
            ("a.c", "int a; // <A\n// x >>\nint b;\n"),
            ("b.c", "int a; /* <A x >> */ int b;\n"),
            ("c.c", "  /* <A x >> */ int b;\n"),
            ("d.rs", "/// <A\n/// x\nfn a() {}\n/// >>\nfn b() {}\n"),
            ("e.rs", "fn a( {{ \"b\" '\n/// <A\n/// x >>\n) \"open\n"),
            ("f.py", "x = '''\n# no\n\n'''  \n# <A\n# x\n# >>\ny = \"\n"),
            ("g.yml", "a: it's\n# <A\n# x >>\nb: 1 # c\n"),
            ("h.vhd", "x <= 1; -- <A\n-- x\n-- >>\ny <= \"--\";\n"),
            ("i.tex", "50% <A\n% x\n% >>\nText.\n"),
            ("k.c", "int a; // <A\n// x\nint b; // >>\n"),
            ("l.c", "/** <A */\n/** x */\nint a;\n/** >> */\n"),
            ("m.rs", "/* <A x >> */\nfn a() {}\n"),
            ("n.rs", "/* <A\n   x\n   >> */ fn a() {}\n"),
            ("j.hx", "a <!-- <A x >> --> b\n"),
        ] {
            for (bom, nl) in [("", "\n"), ("", "\r\n"), ("\u{feff}", "\n")] {
                let text = format!("{bom}{}", tags(text).replace('\n', nl));
                let path = m.root.join(file);
                std::fs::write(&path, &text).unwrap();
                let format = m.file_type_for(&path).unwrap().format.clone();
                let mut last = text.clone();
                let mut wrote = |what: &str, done: Result<bool>| {
                    assert!(done.unwrap_or_else(|e| panic!("{file} {what}: {e}")));
                    let now = std::fs::read_to_string(&path).unwrap();
                    assert_ne!(now, last, "{file} {what}");
                    assert_eq!(code_differs(&*format, &text, &now), None, "{now}");
                    last = now;
                };
                wrote("field", set_field(&m, &path, A, "status", Some("x"), false));
                let link = add_link(&m, &path, A, "verifies", B);
                wrote("link", link.map(|()| true));
                let text = replace_text(&m, &path, A, "x", "y", false, false);
                wrote("text", text);
                let gone = remove_link(&m, &path, A, Some("verifies"), B);
                wrote("unlink", gone.map(|l| l.len() == 1));
            }
        }
    }

    /// <tyr-item id="080adfa4-f7f7-42a3-b7ac-7bfb2739e9ee" type="unittest">
    /// Of this repository's Rust files each place offered above a test function without an
    /// item stands above a function: not a line in one's body, nor one of a string.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_here_are_functions() {
        let (m, files) = sources(&projects()[0]);
        for (path, text, _) in files {
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            for c in outline(&m, &path).unwrap().chapters {
                let Some(code) = c.code.filter(|_| c.parts.is_empty()) else {
                    continue;
                };
                let line = text.lines().nth(code.line - 1).unwrap();
                assert!(
                    line.contains("fn "),
                    "{}:{}: {line}",
                    path.display(),
                    code.line
                );
            }
        }
    }

    /// <tyr-item id="b4143ea0-a2c3-4abb-89dc-82ec44f0bf38" type="unittest">
    /// Items of this repository's source files and of the examples', one in forty, moved to
    /// another file and back leave every byte of theirs as it was.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_here_go_there_and_back() {
        let mut n = 0;
        for root in projects() {
            let (of, files) = sources(&root);
            let d = tempfile::tempdir().unwrap();
            // The types alone, and the style that a file's only item takes with it.
            let types = of.items.iter().map(|t| format!("  - name: {}\n", t.name));
            let types: std::collections::BTreeSet<String> = types.collect();
            let yaml = format!(
                "files:\n  - {{name: rust, comment: ///}}\nitems:\n{}",
                String::from_iter(types)
            );
            let m = Model::from_str(&yaml, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
            for (path, text, ids) in files {
                let ext = path.extension().unwrap().to_str().unwrap();
                let here = d.path().join(format!("a.{ext}"));
                let there = d.path().join(format!("b.{ext}"));
                for id in ids {
                    n += 1;
                    if n % 40 != 1 {
                        continue;
                    }
                    std::fs::write(&here, &text).unwrap();
                    let was = outline(&m, &here).unwrap();
                    let own = [id.clone()];
                    let places = was.without(&own).places_down();
                    let (at, _) = places
                        .iter()
                        .find(|(at, _)| was.stand_at(&own, at))
                        .unwrap();
                    move_item(&m, &here, &id, &there, &MoveTo::End).unwrap();
                    let back = match at {
                        At::After(a) => MoveTo::After(a.clone()),
                        At::Line(l) => {
                            // The same line of code, now that the lines above it are fewer.
                            let gone = std::fs::read_to_string(&here).unwrap();
                            let gone = text.lines().count() - gone.lines().count();
                            MoveTo::Line(l - gone)
                        }
                        _ => MoveTo::End,
                    };
                    move_item(&m, &there, &id, &here, &back).unwrap();
                    let now = std::fs::read_to_string(&here).unwrap();
                    assert!(now == text, "{id} of {}", path.display());
                    // The file it left stays, with nothing in it.
                    assert_eq!(std::fs::read_to_string(&there).unwrap(), "");
                }
            }
        }
        assert!(n > 1500, "{n}");
    }
}
