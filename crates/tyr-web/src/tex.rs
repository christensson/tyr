//! Formulas (LaTeX math) as MathML Core, for a stated part of LaTeX: all of a formula is
//! understood, or `Err` says what is not and the caller shows the source. Never a guess, nor a
//! formula drawn in part: a requirement may stand on one sign of it (ADR 0020, "Formulas").

use crate::md::escape;

type R<T> = Result<T, String>;

/// How deep groups may be nested.
const DEPTH: usize = 40;
/// The longest formula, in bytes.
const LONGEST: usize = 4000;
/// A formula of more signs than this may be broken over lines.
const ONE_PIECE: usize = 12;
/// A piece of more signs than this may be wider than a phone, and scrolls on its own.
const WIDE: usize = 24;

/// The formula `src` as HTML: `<math>`, or several, one per place where a line may break;
/// `block`: on lines of its own. Else why it isn't drawn, in words.
pub fn mathml(src: &str, block: bool) -> R<String> {
    if src.len() > LONGEST {
        return Err("it is too long for tyr to draw".into());
    }
    if !block {
        money(src)?;
    }
    let mut p = Parser {
        t: tokens(src)?,
        i: 0,
        depth: 0,
        block,
        upright: false,
    };
    words(&p.t)?;
    let atoms = p.atoms(&[])?;
    let signs: usize = atoms.iter().map(|a| a.signs).sum();
    if signs == 0 {
        return Err("it shows nothing".into());
    }
    let mut out = String::new();
    for (k, piece) in pieces(&atoms, signs).into_iter().enumerate() {
        let signs: usize = piece.iter().map(|a| a.signs).sum();
        let style = match block {
            true => " displaystyle=\"true\"",
            false => "",
        };
        let math = format!("<math{style}>{}</math>", joined(piece, k > 0));
        if k > 0 {
            out.push_str("<wbr>");
        }
        match signs > WIDE || math.contains("<mtable") {
            true => out.push_str(&format!("<span class=\"math-wide\">{math}</span>")),
            false => out.push_str(&math),
        }
    }
    Ok(out)
}

/// Refuses what is rather two prices, `$5-10$`, whose dollars a drawing would hide.
fn money(src: &str) -> R<()> {
    let number = |s: &str| {
        let s = s.trim();
        s.starts_with(|c: char| c.is_ascii_digit())
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
    };
    match src.split_once('-') {
        Some((a, b)) if number(a) && number(b) => {
            Err("a number, a hyphen and a number may be a price".into())
        }
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Command(String),
    Char(char),
    Number(String),
    Open,
    Close,
    Sup,
    Sub,
    Amp,
    Row,
    /// What stands in the braces of a command of [`TEXT`].
    Text(String),
}
use Token::*;

/// A token, and what stands before it.
#[derive(Clone, Debug)]
struct At {
    token: Token,
    space: bool,
    line: bool,
}

fn unknown(what: &str) -> String {
    format!("tyr doesn't draw {what}")
}

fn tokens(s: &str) -> R<Vec<At>> {
    let c: Vec<char> = s.chars().collect();
    let mut out: Vec<At> = Vec::new();
    let (mut i, mut space, mut line) = (0, false, false);
    while let Some(&ch) = c.get(i) {
        i += 1;
        if ch.is_whitespace() {
            (space, line) = (true, line || ch == '\n');
            continue;
        }
        let token = match ch {
            '\\' => {
                let Some(&n) = c.get(i) else {
                    return Err("it ends in a backslash".into());
                };
                if n.is_ascii_alphabetic() {
                    let from = i;
                    while c.get(i).is_some_and(char::is_ascii_alphabetic) {
                        i += 1;
                    }
                    let name: String = c[from..i].iter().collect();
                    if TEXT.contains(&name.as_str()) {
                        let (t, end) = braces(&c, i, &name)?;
                        i = end;
                        out.push(At {
                            token: Command(name),
                            space,
                            line,
                        });
                        Text(t)
                    } else {
                        Command(name)
                    }
                } else {
                    i += 1;
                    match n {
                        '\\' => Row,
                        n if n.is_whitespace() => Command(" ".into()),
                        n => Command(n.to_string()),
                    }
                }
            }
            '{' => Open,
            '}' => Close,
            '^' => Sup,
            '_' => Sub,
            '&' => Amp,
            '0'..='9' => {
                let from = i - 1;
                let digit = |k: usize| c.get(k).is_some_and(char::is_ascii_digit);
                while digit(i) || c.get(i) == Some(&'.') && digit(i + 1) {
                    i += 1;
                }
                Number(c[from..i].iter().collect())
            }
            _ => Char(ch),
        };
        out.push(At { token, space, line });
        (space, line) = (false, false);
    }
    Ok(out)
}

/// The text in the braces at `i`, after the command `name`, and where it ends. `\%` and the
/// like are the character; any other markup in it is refused.
fn braces(c: &[char], mut i: usize, name: &str) -> R<(String, usize)> {
    while c.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    if c.get(i) != Some(&'{') {
        return Err(format!("\\{name} has no {{…}}"));
    }
    let mut out = String::new();
    loop {
        i += 1;
        match c.get(i) {
            None => return Err(format!("the {{ of \\{name} is not closed")),
            Some('}') => return Ok((out, i + 1)),
            Some('\\') if c.get(i + 1).is_some_and(|n| "%$#&_ ".contains(*n)) => {
                i += 1;
                out.push(c[i]);
            }
            Some(x) if "\\{$%#&~`".contains(*x) => {
                return Err(unknown(&format!("a {x} in \\{name}")));
            }
            Some(x) if x.is_whitespace() => out.push(' '),
            Some(x) => out.push(*x),
        }
    }
}

/// Refuses words that are no letters of a formula: two side by side, or one after a number or
/// a letter, as in `$5 now, later 10$` and `$5 a day, 10$`; and two numbers side by side, whose
/// space LaTeX drops: `2 1/2` would be 21/2.
fn words(t: &[At]) -> R<()> {
    let number = |k: usize| {
        matches!(
            t.get(k),
            Some(At {
                token: Number(_),
                ..
            })
        )
    };
    if (1..t.len()).any(|k| number(k - 1) && number(k)) {
        return Err("LaTeX drops the space between two numbers: write \\,".into());
    }
    let letter =
        |k: usize| matches!(t.get(k), Some(At { token: Char(c), .. }) if c.is_alphabetic());
    let (mut k, mut after) = (0, false);
    while k < t.len() {
        let mut end = k + 1;
        while letter(k) && letter(end) && !t[end].space {
            end += 1;
        }
        if end - k > 1 {
            if after {
                return Err("words side by side are text: \\text{…} makes them so".into());
            }
            after = true;
        } else {
            after = match &t[k].token {
                Number(_) => t.get(k + 1).is_some_and(|n| n.space),
                Char(c) if c.is_alphabetic() => t.get(k + 1).is_some_and(|n| n.space),
                Char(',' | ';' | '*') if number(0) => true,
                Char(',' | '.' | ';' | ':' | '!' | '?') => after,
                _ => false,
            };
        }
        k = end;
    }
    Ok(())
}

/// What an atom is, for the space around it and for where a line may break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A letter, a number, a group, a fraction.
    Value,
    /// `=`, `<`, `→`.
    Relation,
    /// `+` and `−`, a sign where no value stands before.
    Sign,
    /// `·`, `×`, `/`.
    Binary,
    /// `¬`, `∀`: before a value.
    Prefix,
    Open,
    Close,
    /// `|`, which opens and closes.
    Bar,
    Comma,
    /// `sin`, `max`: a thin space beside it, unless a bracket follows.
    Function,
    /// `∑`, `∫`.
    Large,
    Space,
}

#[derive(Clone, Debug)]
struct Atom {
    html: String,
    kind: Kind,
    signs: usize,
    /// It starts a line of the source.
    line: bool,
}

fn atom(html: String, kind: Kind) -> Atom {
    Atom {
        html,
        kind,
        signs: 1,
        line: false,
    }
}

fn mi(s: &str) -> String {
    format!("<mi>{}</mi>", escape(s))
}

/// A name in upright letters; one of several is upright by itself.
fn upright(s: &str) -> String {
    match s.chars().count() {
        1 => format!("<mi mathvariant=\"normal\">{}</mi>", escape(s)),
        _ => mi(s),
    }
}

fn mo(s: &str) -> String {
    format!("<mo>{}</mo>", escape(s))
}

/// An operator without space beside it.
fn tight(s: &str) -> String {
    format!("<mo lspace=\"0\" rspace=\"0\">{}</mo>", escape(s))
}

/// A bracket that keeps its size.
fn bracket(s: &str, form: &str) -> String {
    format!("<mo stretchy=\"false\" form=\"{form}\">{}</mo>", escape(s))
}

const THIN: &str = "<mspace width=\"0.167em\"></mspace>";

/// The atoms as one row. `goes_on`: the row goes on after a break or in a table's next cell,
/// where its first operator has a value before it.
fn joined(atoms: &[Atom], goes_on: bool) -> String {
    use Kind::*;
    let mut out = String::new();
    let mut before = match goes_on {
        true => Some(Value),
        false => None,
    };
    let mut bar = false;
    for (k, a) in atoms.iter().enumerate() {
        let value = |k| matches!(k, Value | Close | Function | Large);
        let thin = match (before, a.kind) {
            (Some(Function), Value | Function | Large | Prefix) => true,
            (Some(b), Function) => value(b) && !(k == 0 && goes_on),
            _ => false,
        };
        if thin {
            out.push_str(THIN);
        }
        let sign = a.kind == Sign && !before.is_some_and(|b| matches!(b, Value | Close | Bar));
        let operator = matches!(a.kind, Relation | Sign | Binary);
        match a.html.strip_prefix("<mo>") {
            Some(rest) if sign => out.push_str(&format!("<mo form=\"prefix\">{rest}")),
            // First in a piece Firefox gives some no space.
            Some(rest) if operator && k == 0 && goes_on => {
                let em = match a.kind {
                    Relation => "0.278em",
                    _ => "0.222em",
                };
                out.push_str(&format!(
                    "<mo form=\"infix\" lspace=\"{em}\" rspace=\"{em}\">{rest}"
                ));
            }
            // First in its row it would be drawn as a sign before a value.
            Some(rest) if operator => out.push_str(&format!("<mo form=\"infix\">{rest}")),
            _ => out.push_str(&a.html),
        }
        bar ^= a.kind == Bar;
        match a.kind {
            Space => {}
            // Of two bars the first opens.
            Bar if bar => before = Some(Open),
            k => before = Some(k),
        }
    }
    out
}

/// The parts of a formula between which a line may break: before a relation, a `+` or a `−`
/// between two values, outside brackets. A short one stays whole.
fn pieces(atoms: &[Atom], signs: usize) -> Vec<&[Atom]> {
    use Kind::*;
    if signs <= ONE_PIECE {
        return vec![atoms];
    }
    let (mut out, mut from, mut depth, mut bar) = (Vec::new(), 0, 0i32, false);
    let mut before = None;
    for (k, a) in atoms.iter().enumerate() {
        match a.kind {
            Open => depth += 1,
            Close => depth -= 1,
            Bar => bar = !bar,
            Relation | Sign
                if depth <= 0
                    && !bar
                    && before.is_some_and(|b| matches!(b, Value | Close | Bar)) =>
            {
                out.push(&atoms[from..k]);
                from = k;
            }
            _ => {}
        }
        if a.kind != Space {
            before = Some(a.kind);
        }
    }
    out.push(&atoms[from..]);
    out
}

struct Parser {
    t: Vec<At>,
    i: usize,
    depth: usize,
    block: bool,
    /// In `\mathrm{…}`.
    upright: bool,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.t.get(self.i).map(|a| &a.token)
    }

    /// Whether the token at `i` stands right after the one before it.
    fn glued(&self, i: usize) -> Option<&Token> {
        self.t.get(i).filter(|a| !a.space).map(|a| &a.token)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.peek().cloned();
        self.i += 1;
        t
    }

    /// Atoms up to one of `end` (left there), or to the end of the formula.
    fn atoms(&mut self, end: &[Token]) -> R<Vec<Atom>> {
        let mut out: Vec<Atom> = Vec::new();
        while let Some(t) = self.peek() {
            if end.contains(t) {
                return Ok(out);
            }
            let line = self.t[self.i].line;
            let mut a = self.scripts()?;
            a.line = line;
            use Kind::*;
            if line
                && out
                    .iter()
                    .rfind(|a| a.kind != Space)
                    .is_some_and(|b| matches!(b.kind, Value | Close))
                && matches!(a.kind, Value | Open | Function | Large | Prefix)
            {
                return Err(
                    "a line of it goes on without a sign: \\\\ in {aligned} starts a new one"
                        .into(),
                );
            }
            out.push(a);
        }
        match end.is_empty() {
            true => Ok(out),
            false => Err("a bracket or \\begin in it is not closed".into()),
        }
    }

    /// An atom with what is written above and below it.
    fn scripts(&mut self) -> R<Atom> {
        let limits = match self.peek() {
            Some(Command(c)) if LIMITS.contains(&c.as_str()) => {
                self.block || matches!(c.as_str(), "sum" | "prod")
            }
            _ => false,
        };
        let mut base = self.atom()?;
        let (mut sub, mut sup, mut primes) = (None, None, 0);
        loop {
            match self.peek() {
                Some(Sub) if sub.is_none() => {
                    self.i += 1;
                    sub = Some(self.script("_")?);
                }
                Some(Sup) if sup.is_none() => {
                    self.i += 1;
                    sup = Some(self.script("^")?);
                }
                Some(t @ (Sub | Sup)) => {
                    let t = if *t == Sub { "_" } else { "^" };
                    return Err(format!("two {t} at one place"));
                }
                Some(Char('\'')) if sup.is_none() && sub.is_none() => {
                    self.i += 1;
                    primes += 1;
                }
                _ => break,
            }
        }
        if sub.is_none() && sup.is_none() && primes == 0 {
            return Ok(base);
        }
        if base.kind == Kind::Space {
            return Err("a ^, _ or ' with nothing before it".into());
        }
        if primes > 0 {
            // The sign is raised by itself.
            let marks = tight(&"′".repeat(primes));
            base.html = format!("<mrow>{}{marks}</mrow>", base.html);
            base.signs += primes;
            if sub.is_none() && sup.is_none() {
                return Ok(base);
            }
        }
        let (b, u, both) = match limits {
            true => ("munder", "mover", "munderover"),
            false => ("msub", "msup", "msubsup"),
        };
        base.signs += [&sub, &sup]
            .iter()
            .filter_map(|s| s.as_ref())
            .map(|s| s.1)
            .sum::<usize>();
        let of = |s: Option<(String, usize)>| s.map(|s| s.0);
        base.html = match (of(sub), of(sup)) {
            (Some(s), Some(t)) => format!("<{both}>{}{s}{t}</{both}>", base.html),
            (Some(s), None) => format!("<{b}>{}{s}</{b}>", base.html),
            (_, t) => format!("<{u}>{}{}</{u}>", base.html, t.unwrap_or_default()),
        };
        Ok(base)
    }

    /// A script: a group or one sign. LaTeX takes one character without braces, so that what
    /// most people mean by `10^-3`, `v^10` and `t_max` is not what it draws: refused.
    fn script(&mut self, mark: &str) -> R<(String, usize)> {
        let braced = |s: &str| {
            Err(format!(
                "{mark}{s} takes one character: write {mark}{{{s}}}"
            ))
        };
        let next = self.glued(self.i + 1);
        match self.peek() {
            Some(Char(c @ ('-' | '+'))) => match next {
                Some(Number(n)) => braced(&format!("{c}{n}")),
                Some(Char(n)) if n.is_alphanumeric() => braced(&format!("{c}{n}")),
                Some(Command(n)) => braced(&format!("{c}\\{n}")),
                _ => self.argument(),
            },
            Some(Number(n)) if n.len() > 1 => braced(n),
            Some(Char(c)) if c.is_alphabetic() => {
                let mut word = c.to_string();
                let mut k = self.i + 1;
                loop {
                    match self.glued(k) {
                        Some(Char(c)) if c.is_alphabetic() => word.push(*c),
                        Some(Number(n)) => word.push_str(n),
                        _ => break,
                    }
                    k += 1;
                }
                match word.chars().count() {
                    1 => self.argument(),
                    _ => braced(&word),
                }
            }
            _ => self.argument(),
        }
    }

    /// What a command or a script takes: a group or one sign, never empty.
    fn argument(&mut self) -> R<(String, usize)> {
        match self.peek() {
            Some(Open) => {
                let g = self.atom()?;
                match g.signs {
                    0 => Err("something in it is empty".into()),
                    n => Ok((g.html, n)),
                }
            }
            None | Some(Close | Sup | Sub | Amp | Row) => Err("something in it is missing".into()),
            // LaTeX takes the first digit alone.
            Some(Number(n)) if n.len() > 1 => Err(format!("write {{{n}}} for the number {n}")),
            _ => {
                let a = self.atom()?;
                match a.kind {
                    Kind::Space => Err("something in it is missing".into()),
                    _ => Ok((a.html, a.signs)),
                }
            }
        }
    }

    /// The bracket after `\left` or `\right`; `.` is none.
    fn delimiter(&mut self, form: &str) -> R<String> {
        let c = match self.next() {
            Some(Char('.')) => return Ok(String::new()),
            Some(Char(c)) if "()[]|/".contains(c) => c.to_string(),
            Some(Command(c)) => match BRACKETS.iter().find(|b| b.0 == c) {
                Some(b) => b.2.to_string(),
                None => return Err(unknown(&format!("\\{c} as a bracket"))),
            },
            _ => return Err("a bracket is missing after \\left or \\right".into()),
        };
        Ok(format!(
            "<mo stretchy=\"true\" symmetric=\"true\" form=\"{form}\" lspace=\"0\" rspace=\"0\">{c}</mo>"
        ))
    }

    /// One sign, group or command. Every nesting goes through here, where its depth is held.
    fn atom(&mut self) -> R<Atom> {
        if self.depth == DEPTH {
            return Err("it is nested too deeply".into());
        }
        self.depth += 1;
        let a = self.one();
        self.depth -= 1;
        a
    }

    fn one(&mut self) -> R<Atom> {
        use Kind::*;
        let Some(t) = self.next() else {
            return Err("something in it is missing".into());
        };
        Ok(match t {
            Token::Open => self.group()?,
            Number(n) => atom(format!("<mn>{n}</mn>"), Value),
            Char(c) => match c {
                '-' | '−' => atom(mo("−"), Sign),
                '+' => atom(mo("+"), Sign),
                '*' => atom(mo("∗"), Binary),
                '/' => atom(mo("/"), Binary),
                '=' | '<' | '>' | ':' => atom(mo(&c.to_string()), Relation),
                '(' | '[' => atom(bracket(&c.to_string(), "prefix"), Kind::Open),
                ')' | ']' => atom(bracket(&c.to_string(), "postfix"), Kind::Close),
                '|' => atom(bar("|"), Bar),
                // Between two digits as it is written: `1,000`, but `f(1, 200)`.
                ',' if matches!(self.glued(self.i), Some(Number(_))) => atom(tight(","), Comma),
                ',' | ';' => atom(mo(&c.to_string()), Comma),
                '.' | '!' | '?' => atom(tight(&c.to_string()), Value),
                c if self.upright && c.is_ascii_alphabetic() => {
                    let mut word = c.to_string();
                    while let Some(Char(c)) = self.peek()
                        && c.is_ascii_alphabetic()
                    {
                        if self.t[self.i].space {
                            return Err("LaTeX drops a space in \\mathrm: write \\,".into());
                        }
                        word.push(*c);
                        self.i += 1;
                    }
                    atom(upright(&word), Value)
                }
                c if c.is_ascii_alphabetic() || ('À'..='ÿ').contains(&c) && c.is_alphabetic() => {
                    atom(mi(&c.to_string()), Value)
                }
                c => match SYMBOLS.iter().find(|s| s.2.chars().eq([c])) {
                    Some((_, k, s)) if !c.is_ascii() => symbol(*k, s),
                    _ => return Err(unknown(&format!("'{c}'"))),
                },
            },
            Command(c) => self.command(&c)?,
            Token::Close => return Err("a } has no {".into()),
            Amp => return Err("a & stands outside a table".into()),
            Row => {
                return Err("a \\\\ stands outside a table: \\begin{aligned} makes lines".into());
            }
            Sup | Sub => return Err("a ^ or _ with nothing before it".into()),
            Text(_) => return Err("text without its command".into()),
        })
    }

    /// The group after its `{`.
    fn group(&mut self) -> R<Atom> {
        // An operator alone in one is no operator: `1{,}000`.
        if let (Some(Char(c)), Some(Token::Close)) = (
            self.peek().cloned(),
            self.t.get(self.i + 1).map(|a| &a.token),
        ) && ",.:;=<>+-*/!".contains(c)
        {
            self.i += 2;
            let c = if c == '-' { '−' } else { c };
            return Ok(atom(tight(&c.to_string()), Kind::Value));
        }
        let atoms = self.atoms(&[Token::Close])?;
        self.i += 1;
        Ok(Atom {
            signs: atoms.iter().map(|a| a.signs).sum(),
            html: match atoms.as_slice() {
                [one] if one.kind == Kind::Value => one.html.clone(),
                _ => format!("<mrow>{}</mrow>", joined(&atoms, false)),
            },
            kind: Kind::Value,
            line: false,
        })
    }

    fn command(&mut self, c: &str) -> R<Atom> {
        use Kind::*;
        if let Some((_, kind, s)) = SYMBOLS.iter().chain(BRACKETS).find(|s| s.0 == c) {
            return Ok(symbol(*kind, s));
        }
        if FUNCTIONS.contains(&c) {
            return Ok(atom(mi(c), Function));
        }
        if TEXT.contains(&c) {
            let Some(Text(t)) = self.next() else {
                return Err(format!("\\{c} has no {{…}}"));
            };
            if t.trim().is_empty() {
                return Err(format!("\\{c} is empty"));
            }
            let plain = |t: &str| t.chars().all(|c| c.is_ascii_alphanumeric());
            let html = match c {
                "text" | "textrm" | "mbox" => {
                    // In a row of its own Firefox makes it small in a script.
                    let t = escape(&t).replace(' ', "\u{a0}");
                    format!("<mrow><mtext>{t}</mtext></mrow>")
                }
                _ if !plain(t.trim()) => {
                    return Err(unknown(&format!("more than letters and digits in \\{c}")));
                }
                "operatorname" => return Ok(atom(mi(t.trim()), Function)),
                _ => format!(
                    "<mrow><mtext class=\"math-bold\">{}</mtext></mrow>",
                    escape(t.trim())
                ),
            };
            return Ok(Atom {
                signs: t.trim().chars().count(),
                ..atom(html, Value)
            });
        }
        if let Some((_, mark, long)) = ACCENTS.iter().find(|a| a.0 == c) {
            let (html, signs) = self.argument()?;
            let line = matches!(c, "bar" | "overline") && signs > 1;
            if line || *long {
                // Drawn, not a sign: one that is stretched shows its joints.
                return Ok(Atom {
                    signs: signs + 1,
                    ..atom(format!("<mrow class=\"math-line\">{html}</mrow>"), Value)
                });
            }
            let small = match c {
                "vec" => " class=\"math-vec\"",
                _ => "",
            };
            let mark = format!("<mo stretchy=\"false\"{small}>{mark}</mo>");
            return Ok(Atom {
                signs: signs + 1,
                ..atom(
                    format!("<mover accent=\"true\">{html}{mark}</mover>"),
                    Value,
                )
            });
        }
        let of = |html: String, signs: usize| Atom {
            signs,
            ..atom(html, Value)
        };
        Ok(match c {
            "mathrm" => {
                if self.peek() != Some(&Token::Open) {
                    return Err("\\mathrm has no {…}".into());
                }
                let was = std::mem::replace(&mut self.upright, true);
                let g = self.argument();
                self.upright = was;
                let (html, signs) = g?;
                of(html, signs)
            }
            "frac" | "dfrac" | "tfrac" => {
                let ((a, n), (b, m)) = (self.argument()?, self.argument()?);
                of(format!("<mfrac>{a}{b}</mfrac>"), n + m)
            }
            "sqrt" if self.peek() == Some(&Char('[')) => {
                self.i += 1;
                let index = self.atoms(&[Char(']')])?;
                self.i += 1;
                let k: usize = index.iter().map(|a| a.signs).sum();
                if k == 0 {
                    return Err("something in it is empty".into());
                }
                let index = joined(&index, false);
                let (a, n) = self.argument()?;
                of(format!("<mroot>{a}<mrow>{index}</mrow></mroot>"), n + k + 1)
            }
            "sqrt" => {
                let (a, n) = self.argument()?;
                of(format!("<msqrt>{a}</msqrt>"), n + 1)
            }
            "left" => {
                let left = self.delimiter("prefix")?;
                let right = Command("right".into());
                let inner = self.atoms(std::slice::from_ref(&right))?;
                self.i += 1;
                let right = self.delimiter("postfix")?;
                let signs = inner.iter().map(|a| a.signs).sum::<usize>();
                let inner = joined(&inner, false);
                of(format!("<mrow>{left}{inner}{right}</mrow>"), signs + 2)
            }
            "begin" => self.table()?,
            "," | ":" | ";" | " " | "quad" | "qquad" => {
                let width = match c {
                    "," => "0.167",
                    ":" => "0.222",
                    ";" => "0.278",
                    " " => "0.333",
                    "quad" => "1",
                    _ => "2",
                };
                Atom {
                    signs: 0,
                    ..atom(format!("<mspace width=\"{width}em\"></mspace>"), Space)
                }
            }
            c => return Err(unknown(&format!("\\{c}"))),
        })
    }

    /// The name in the braces after `\begin` or `\end`.
    fn name(&mut self) -> R<String> {
        let mut s = String::new();
        if self.next() == Some(Token::Open) {
            loop {
                match self.next() {
                    Some(Char(c)) => s.push(c),
                    Some(Token::Close) => return Ok(s),
                    _ => break,
                }
            }
        }
        Err("\\begin or \\end without a name".into())
    }

    fn table(&mut self) -> R<Atom> {
        let name = self.name()?;
        let (left, right, class) = match name.as_str() {
            "matrix" => ("", "", ""),
            "pmatrix" => ("(", ")", ""),
            "bmatrix" => ("[", "]", ""),
            "vmatrix" => ("|", "|", ""),
            "cases" => ("{", "", " class=\"cases\""),
            "aligned" | "align" | "align*" | "split" => ("", "", " class=\"aligned\""),
            _ => return Err(unknown(&format!("\\begin{{{name}}}"))),
        };
        if self.peek() == Some(&Char('[')) {
            return Err(unknown(&format!("options of \\begin{{{name}}}")));
        }
        let lines = class.contains("aligned");
        let ends = [Amp, Row, Command("end".into())];
        let (mut out, mut row, mut cells, mut signs) = (String::new(), String::new(), 0, 0);
        loop {
            let cell = self.atoms(&ends)?;
            signs += cell.iter().map(|a| a.signs).sum::<usize>();
            row.push_str(&format!(
                "<mtd>{}</mtd>",
                joined(&cell, lines && cells % 2 == 1)
            ));
            let nothing = cells == 0 && cell.is_empty();
            cells += 1;
            let end = self.next();
            if end == Some(Amp) {
                continue;
            }
            // The last line may end in `\\`.
            if end == Some(Row) || !nothing {
                out.push_str(&format!("<mtr>{row}</mtr>"));
            }
            (row, cells) = (String::new(), 0);
            if end != Some(Row) {
                break;
            }
            if let Some(Char(c @ ('[' | '*'))) = self.peek() {
                return Err(unknown(&format!("\\\\{c}")));
            }
        }
        let end = self.name()?;
        if end != name {
            return Err(format!("\\end{{{end}}} closes \\begin{{{name}}}"));
        }
        if signs == 0 {
            return Err("something in it is empty".into());
        }
        let side = |s: &str, form: &str| match s {
            "" => String::new(),
            s => format!(
                "<mo stretchy=\"true\" symmetric=\"true\" form=\"{form}\" lspace=\"0\" rspace=\"0\">{s}</mo>"
            ),
        };
        let (left, right) = (side(left, "prefix"), side(right, "postfix"));
        Ok(Atom {
            signs,
            ..atom(
                format!("<mrow>{left}<mtable{class}>{out}</mtable>{right}</mrow>"),
                Kind::Value,
            )
        })
    }
}

fn bar(s: &str) -> String {
    format!("<mo stretchy=\"false\" lspace=\"0\" rspace=\"0\">{s}</mo>")
}

/// A sign of [`SYMBOLS`] or [`BRACKETS`] by its letter there.
fn symbol(kind: char, s: &str) -> Atom {
    use Kind::*;
    match kind {
        'i' => atom(mi(s), Value),
        'u' => atom(upright(s), Value),
        '(' => atom(bracket(s, "prefix"), Open),
        ')' => atom(bracket(s, "postfix"), Close),
        '|' => atom(bar(s), Bar),
        'r' => atom(mo(s), Relation),
        's' => atom(mo(s), Sign),
        'p' => atom(mo(s), Prefix),
        'l' => atom(mo(s), Large),
        _ => atom(mo(s), Binary),
    }
}

/// The commands whose braces hold text, not a formula.
const TEXT: &[&str] = &["text", "textrm", "mbox", "operatorname", "mathbf", "textbf"];
/// What has its scripts above and below it, on a line of its own.
const LIMITS: &[&str] = &["sum", "prod", "max", "min", "lim"];
const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "log", "ln",
    "exp", "max", "min", "lim", "det", "arg", "gcd",
];
/// Command, the mark above, and whether it is a line over all of it.
const ACCENTS: &[(&str, &str, bool)] = &[
    ("hat", "ˆ", false),
    ("bar", "¯", false),
    ("overline", "", true),
    ("dot", "˙", false),
    ("ddot", "¨", false),
    ("vec", "→", false),
    ("tilde", "˜", false),
];
/// Command, `(` opens, `)` closes, `|` either, and the bracket.
#[rustfmt::skip]
const BRACKETS: &[(&str, char, &str)] = &[
    ("{", '(', "{"), ("}", ')', "}"), ("lfloor", '(', "⌊"), ("rfloor", ')', "⌋"), ("lceil", '(', "⌈"),
    ("rceil", ')', "⌉"), ("langle", '(', "⟨"), ("rangle", ')', "⟩"), ("|", '|', "‖"), ("vert", '|', "|"),
    ("Vert", '|', "‖"),
];
/// Command, kind (`i` an italic letter, `u` an upright one, `r` a relation, `s` a sign, `b` an
/// operator between values, `p` one before a value, `l` a large one), character.
#[rustfmt::skip]
const SYMBOLS: &[(&str, char, &str)] = &[
    ("alpha", 'i', "α"), ("beta", 'i', "β"), ("gamma", 'i', "γ"), ("delta", 'i', "δ"), ("epsilon", 'i', "ϵ"),
    ("varepsilon", 'i', "ε"), ("zeta", 'i', "ζ"), ("eta", 'i', "η"), ("theta", 'i', "θ"), ("vartheta", 'i', "ϑ"),
    ("iota", 'i', "ι"), ("kappa", 'i', "κ"), ("lambda", 'i', "λ"), ("mu", 'i', "μ"), ("nu", 'i', "ν"),
    ("xi", 'i', "ξ"), ("pi", 'i', "π"), ("rho", 'i', "ρ"), ("sigma", 'i', "σ"), ("tau", 'i', "τ"),
    ("upsilon", 'i', "υ"), ("phi", 'i', "ϕ"), ("varphi", 'i', "φ"), ("chi", 'i', "χ"), ("psi", 'i', "ψ"),
    ("omega", 'i', "ω"),
    ("Gamma", 'u', "Γ"), ("Delta", 'u', "Δ"), ("Theta", 'u', "Θ"), ("Lambda", 'u', "Λ"), ("Xi", 'u', "Ξ"),
    ("Pi", 'u', "Π"), ("Sigma", 'u', "Σ"), ("Phi", 'u', "Φ"), ("Psi", 'u', "Ψ"), ("Omega", 'u', "Ω"),
    ("infty", 'u', "∞"), ("partial", 'i', "∂"), ("nabla", 'u', "∇"), ("ell", 'i', "ℓ"), ("degree", 'u', "°"),
    ("emptyset", 'u', "∅"), ("ldots", 'u', "…"), ("dots", 'u', "…"), ("cdots", 'u', "⋯"),
    ("%", 'u', "%"), ("$", 'u', "$"), ("#", 'u', "#"), ("&", 'u', "&"), ("_", 'u', "_"),
    ("le", 'r', "≤"), ("leq", 'r', "≤"), ("ge", 'r', "≥"), ("geq", 'r', "≥"), ("ne", 'r', "≠"), ("neq", 'r', "≠"),
    ("lt", 'r', "<"), ("gt", 'r', ">"), ("approx", 'r', "≈"), ("equiv", 'r', "≡"), ("sim", 'r', "∼"),
    ("simeq", 'r', "≃"), ("propto", 'r', "∝"), ("ll", 'r', "≪"), ("gg", 'r', "≫"), ("in", 'r', "∈"),
    ("notin", 'r', "∉"), ("subset", 'r', "⊂"), ("subseteq", 'r', "⊆"), ("to", 'r', "→"), ("rightarrow", 'r', "→"),
    ("leftarrow", 'r', "←"), ("Rightarrow", 'r', "⇒"), ("Leftarrow", 'r', "⇐"), ("Leftrightarrow", 'r', "⇔"),
    ("implies", 'r', "⟹"), ("iff", 'r', "⟺"), ("mapsto", 'r', "↦"),
    ("pm", 's', "±"), ("mp", 's', "∓"),
    ("times", 'b', "×"), ("cdot", 'b', "⋅"), ("div", 'b', "÷"), ("ast", 'b', "∗"), ("circ", 'b', "∘"),
    ("cup", 'b', "∪"), ("cap", 'b', "∩"), ("setminus", 'b', "∖"), ("land", 'b', "∧"), ("wedge", 'b', "∧"),
    ("lor", 'b', "∨"), ("vee", 'b', "∨"), ("mid", 'b', "∣"),
    ("neg", 'p', "¬"), ("lnot", 'p', "¬"), ("forall", 'p', "∀"), ("exists", 'p', "∃"),
    ("sum", 'l', "∑"), ("prod", 'l', "∏"), ("int", 'l', "∫"),
    // As typed on a keyboard that has them; no command's name.
    ("·", 'b', "·"), ("µ", 'u', "µ"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(src: &str) -> String {
        let html = mathml(src, false).unwrap_or_else(|e| panic!("{src}: {e}"));
        let html = html
            .strip_prefix("<math>")
            .and_then(|h| h.strip_suffix("</math>"));
        html.unwrap_or_else(|| panic!("{src}")).to_string()
    }

    /// The signs of a drawing, in order, without its elements.
    fn signs(html: &str) -> String {
        let (mut out, mut tag) = (String::new(), false);
        for c in html.chars() {
            match c {
                '<' => tag = true,
                '>' if tag => tag = false,
                c if !tag => out.push(c),
                _ => {}
            }
        }
        (out.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"))
        .replace('\u{a0}', " ")
    }

    /// <tyr-item id="c8eabc32-83dd-4042-8e6e-57633e168f7d" type="unittest">
    /// A formula is drawn with each of its signs where it belongs: scripts, fractions, roots,
    /// units with their powers, percent signs, a sign before a value and one between two.
    /// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
    /// </tyr-item>
    #[test]
    fn formulas_are_drawn_whole() {
        for (src, want) in [
            ("v^2", "<msup><mi>v</mi><mn>2</mn></msup>"),
            (
                "10^{-3}",
                "<msup><mn>10</mn><mrow><mo form=\"prefix\">−</mo><mn>3</mn></mrow></msup>",
            ),
            (
                "t_{ab}",
                "<msub><mi>t</mi><mrow><mi>a</mi><mi>b</mi></mrow></msub>",
            ),
            ("x_i^2", "<msubsup><mi>x</mi><mi>i</mi><mn>2</mn></msubsup>"),
            ("x^2_i", "<msubsup><mi>x</mi><mi>i</mi><mn>2</mn></msubsup>"),
            (
                "f'^2",
                "<msup><mrow><mi>f</mi><mo lspace=\"0\" rspace=\"0\">′</mo></mrow><mn>2</mn></msup>",
            ),
            (
                "a - -b",
                "<mi>a</mi><mo form=\"infix\">−</mo><mo form=\"prefix\">−</mo><mi>b</mi>",
            ),
            (
                r"\frac{a}{2b}",
                "<mfrac><mi>a</mi><mrow><mn>2</mn><mi>b</mi></mrow></mfrac>",
            ),
            (r"\sqrt 2", "<msqrt><mn>2</mn></msqrt>"),
            (
                r"\sqrt[3]{x}",
                "<mroot><mi>x</mi><mrow><mn>3</mn></mrow></mroot>",
            ),
            (r"5\%", "<mn>5</mn><mi mathvariant=\"normal\">%</mi>"),
            (
                r"\mathrm{m/s^2}",
                "<mrow><mi mathvariant=\"normal\">m</mi><mo form=\"infix\">/</mo><msup><mi mathvariant=\"normal\">s</mi><mn>2</mn></msup></mrow>",
            ),
            (
                r"\text{a <b> \% c}",
                "<mrow><mtext>a\u{a0}&lt;b&gt;\u{a0}%\u{a0}c</mtext></mrow>",
            ),
            (
                r"\overline{AB}",
                "<mrow class=\"math-line\"><mrow><mi>A</mi><mi>B</mi></mrow></mrow>",
            ),
            (r"\sin x", &format!("<mi>sin</mi>{THIN}<mi>x</mi>")),
            (
                r"\begin{matrix} a & -b \\ c & d \\ \end{matrix}",
                "<span class=\"math-wide\"><math><mrow><mtable><mtr><mtd><mi>a</mi></mtd><mtd><mo form=\"prefix\">−</mo><mi>b</mi></mtd></mtr><mtr><mtd><mi>c</mi></mtd><mtd><mi>d</mi></mtd></mtr></mtable></mrow></math></span>",
            ),
        ] {
            let html = mathml(src, false).unwrap();
            match src.contains("\\begin") {
                true => assert_eq!(html, want, "{src}"),
                false => assert_eq!(drawn(src), want, "{src}"),
            }
        }
        // A second pair of columns starts anew.
        let html = mathml(r"\begin{aligned} a &= 1 & -b &= 2 \end{aligned}", true).unwrap();
        assert!(
            html.contains("<mtd><mo form=\"prefix\">−</mo><mi>b</mi></mtd>"),
            "{html}"
        );
        // Every sign, none more: also over the pieces of a long one.
        for (src, want) in [
            (r"d = v^2 / (2a)", "d=v2/(2a)"),
            (r"t_{react} \le 150", "treact≤150"),
            (
                r"d_{stop} = v_0 \cdot t_{react} + \frac{v_0^2}{2 \cdot \mu \cdot g} - 5\,\%",
                "dstop=v0⋅treact+v022⋅μ⋅g−5%",
            ),
            (
                r"\left[ \frac{-b \pm \sqrt{b^2 - 4ac}}{2a} \right]_0^{10} \ne |-x|",
                "[−b±b2−4ac2a]010≠|−x|",
            ),
            (
                r"f(x) = \begin{cases} -x & \text{if } x < 0 \\ 1{,}000.5 & \text{else} \end{cases}",
                "f(x)={−xif x<01,000.5else",
            ),
            (r"20\,°\mathrm{C} ≤ 45\degree × π", "20°C≤45°×π"),
            (r"\$5 \& \#1 \_", "$5&#1_"),
        ] {
            for block in [false, true] {
                assert_eq!(signs(&mathml(src, block).unwrap()), want, "{src}");
            }
        }
        // Every command there is, alone.
        for (name, kind, s) in SYMBOLS.iter().chain(BRACKETS) {
            let html = mathml(&format!("a \\{name} b"), true).unwrap();
            assert_eq!(signs(&html), format!("a{s}b"), "\\{name}, {kind}");
        }
        for name in FUNCTIONS {
            assert_eq!(
                signs(&mathml(&format!("\\{name} x"), true).unwrap()),
                format!("{name}x")
            );
        }
        for (name, mark, _) in ACCENTS {
            assert_eq!(signs(&drawn(&format!("\\{name}{{x}}"))), format!("x{mark}"));
        }
    }

    /// <tyr-item id="5bdadb15-f09c-4608-8e6f-e2137d52e94a" type="unittest">
    /// A formula with anything that is not known, is missing or may be meant otherwise is refused
    /// as a whole, with the reason: an unknown command, a bare percent sign, an exponent or index
    /// of several signs without braces, an empty or missing part, an open bracket, words, a
    /// price, a line that goes on without a sign, one nested too deeply.
    /// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_not_known_is_refused() {
        for (src, says) in [
            (r"\SI{5}{ms}", r"\SI"),
            (r"\begin{array}{c} a \end{array}", "\\begin{array}"),
            (r"x \lVert y", r"\lVert"),
            ("5 % x", "'%'"),
            ("a # b", "'#'"),
            ("a ~ b", "'~'"),
            ("a \" b", "'\"'"),
            ("人", "'人'"),
            ("10^-3", "write ^{-3}"),
            ("v^10", "write ^{10}"),
            ("t_max", "write _{max}"),
            (r"e^-\lambda", r"write ^{-\lambda}"),
            (r"\frac12", "write {12}"),
            (r"\sqrt12", "write {12}"),
            (r"\frac{a}", "missing"),
            (r"\frac{a}{}", "empty"),
            (r"\sqrt{}", "empty"),
            (r"\sqrt[]{x}", "empty"),
            ("x^{}", "empty"),
            ("x_", "missing"),
            ("^2", "nothing before"),
            ("'", "draw '"),
            ("x^2^3", "two ^"),
            ("x_a_b", "two _"),
            ("{a", "not closed"),
            ("a}", "no {"),
            (r"\left( a", "not closed"),
            (r"\left a \right)", "bracket"),
            (r"a \right)", r"\right"),
            (r"\begin{cases} a & b", "not closed"),
            (r"\begin{cases} a \end{matrix}", "closes"),
            (r"\begin{cases} a \\[2pt] b \end{cases}", r"\\["),
            ("a & b", "&"),
            (r"a \\ b", r"\\"),
            ("a\\", "backslash"),
            (r"\text a", "{…}"),
            (r"\text{a", "not closed"),
            (r"\text{}", "empty"),
            (r"\text{a $b$}", "$"),
            (r"\text{a \emph{b}}", r"\"),
            (r"\text{5 % x}", "%"),
            (r"\mathbf{a^2}", "letters"),
            (r"\mathrm{a b}", r"\,"),
            ("speed limit", "words"),
            ("5 now", "words"),
            ("5-10", "price"),
            ("5 a day, 10", "words"),
            ("5, or 10", "words"),
            ("5** or **10", "words"),
            ("2 1/2", "two numbers"),
            ("5 10^{3}", "two numbers"),
            (r"\begin{aligned}[t] a \end{aligned}", "options"),
            (r"\begin{aligned} a \\* b \end{aligned}", r"\\*"),
            ("5\nx", "without a sign"),
            ("{}", "nothing"),
            (r"\,", "nothing"),
            ("", "nothing"),
            ("a\u{202e}b", "'"),
        ] {
            let why = mathml(src, false).expect_err(src);
            assert!(why.contains(says), "{src}: {why}");
        }
        assert!(mathml(&"{".repeat(3000), true).is_err());
        assert!(mathml(&(r"\sqrt{".repeat(300) + "x" + &"}".repeat(300)), true).is_err());
        assert!(mathml(&(r"\begin{matrix}".repeat(200)), true).is_err());
        assert!(
            mathml(&"+x".repeat(3000), true)
                .unwrap_err()
                .contains("too long")
        );
        // What was drawn is not what was asked for: nothing of the text is markup.
        let html = mathml("<b onclick=1>'\"", false);
        assert!(html.is_err());
        assert!(!mathml("a<b>c", false).unwrap().contains("<b>"));
    }

    /// <tyr-item id="5bfb0c05-4b66-4223-99ee-36c1490161ec" type="unittest">
    /// A long formula may break before a relation, a plus or a minus between two values, not
    /// inside brackets nor after another sign; a short one stays whole.
    /// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_formulas_break_before_a_sign() {
        let pieces = |src: &str| -> Vec<String> {
            let html = mathml(src, true).unwrap();
            html.split("<wbr>").map(signs).collect()
        };
        assert_eq!(pieces("a = b + c"), ["a=b+c"]);
        assert_eq!(
            pieces("abcdef = (g + h) - |i - j| + k"),
            ["abcdef", "=(g+h)", "−|i−j|", "+k"]
        );
        assert_eq!(pieces("abcdefgh = -b - -c"), ["abcdefgh", "=−b", "−−c"]);
        assert!(
            mathml(&"abcdefghij".repeat(3), true)
                .unwrap()
                .starts_with("<span class=\"math-wide\">")
        );
    }

    /// <tyr-item id="3ef3fd03-d04a-4dd5-ad50-42fa62720e27" type="unittest">
    /// Each character that a drawn formula may hold is in the font tyr brings, a letter also as
    /// the slanted one a browser draws for it, and the font's file and licence are there.
    /// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_font_has_every_sign() {
        let css = include_str!("../static/fonts/fonts.css");
        let of = &css[css.find("'STIX Two Math'").unwrap()..];
        let of = &of[of.find("unicode-range: ").unwrap() + 15..];
        let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
        let ranges: Vec<(u32, u32)> = (of[..of.find(';').unwrap()].split(", "))
            .map(|r| {
                let r = r.strip_prefix("U+").unwrap();
                let (a, b) = r.split_once('-').unwrap_or((r, r));
                (hex(a), hex(b))
            })
            .collect();
        let has = |c: u32| ranges.iter().any(|r| (r.0..=r.1).contains(&c));
        let greek = "αβγδεζηθικλμνξοπρςστυφχψω∂ϵϑϰϕϱϖ";
        for (_, kind, s) in SYMBOLS.iter().chain(BRACKETS) {
            for c in s.chars() {
                assert!(has(c as u32), "{c}");
                if *kind == 'i' && c != 'ℓ' {
                    let k = greek
                        .chars()
                        .position(|g| g == c)
                        .unwrap_or_else(|| panic!("{c}"));
                    assert!(has(0x1d6fc + k as u32), "slanted {c}");
                }
            }
        }
        let others = ACCENTS.iter().flat_map(|a| a.1.chars());
        for c in others
            .chain("−∗′()[]|/=<>+:,;.!?√ ".chars())
            .chain('0'..='9')
        {
            assert!(has(c as u32), "{c}");
        }
        for k in 0..26 {
            assert!(has('a' as u32 + k) && has('A' as u32 + k));
            assert!(has(0x1d434 + k) && (k == 7 || has(0x1d44e + k)), "{k}");
        }
        assert!(has(0x210e) && (0xc0..=0xff).all(has));
        let licence = include_str!("../static/fonts/LICENSE-STIX-Two-Math.txt");
        assert!(licence.contains("SIL OPEN FONT LICENSE Version 1.1"));
        assert!(
            include_str!("../../../.github/workflows/build.yml")
                .contains("LICENSE-STIX-Two-Math.txt")
        );
    }
}
