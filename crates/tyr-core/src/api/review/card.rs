//! What Review shows of the link chosen, beside its list, in both UIs: the parts of the
//! target in their order, which of the other links to it are named, and the code below a
//! test. Each UI only draws them.

use super::{UNCHANGED, others};

/// How many of the other links to the target are named; the rest are counted.
pub const OTHERS_SHOWN: usize = 10;

/// How many lines of the code below a test are shown; the rest are counted.
pub const CODE_SHOWN: usize = 20;

/// The heading over the target where what changed cannot be shown: nothing says what is
/// unchanged.
pub const AS_NOW: &str = "As it is now";

/// The target of the link chosen, as it is now.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    /// Its key, else its short id.
    pub name: &'a str,
    /// What the comparison with the reviewed version shows; `None` where there is none
    /// (`no_diff_reason`).
    pub changed: Option<Changed<'a>>,
    /// Whether it has a text.
    pub text: bool,
    /// Its fields with a value, without its key, in their own order.
    pub fields: &'a [Field<'a>],
    /// The type of each other link to it, in the order `show` lists them.
    pub others: &'a [&'a str],
}

/// What the comparison shows, whole.
#[derive(Debug, Clone, Copy)]
pub struct Changed<'a> {
    pub text: bool,
    pub fields: &'a [&'a str],
}

/// A field of the target, as it is now.
#[derive(Debug, Clone, Copy)]
pub struct Field<'a> {
    pub name: &'a str,
    /// Read as a text is, not on one line ([`crate::diff::is_long`]).
    pub long: bool,
    /// Part of a review ([`super::counts`]).
    pub counts: bool,
}

/// A part of what Review shows of the target. Fields and links are places in the
/// [`Target`]'s lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// What changed since the review: the text, long fields, short ones, links, as every
    /// diff has them.
    Changed,
    /// The target as it is now, less what `Changed` shows whole already.
    Now {
        heading: &'static str,
        text: bool,
        fields: Vec<usize>,
    },
    /// The other links to it.
    Others {
        heading: String,
        links: Vec<usize>,
        /// `and 4 more`, when not all are named.
        more: Option<String>,
    },
}

/// The parts of `target` for a link of type `judged`, in order; one with nothing in it is
/// left out. Every field and the text stand in exactly one of them.
pub fn parts(target: &Target, judged: &str) -> Vec<Part> {
    let mut out = Vec::new();
    if target.changed.is_some() {
        out.push(Part::Changed);
    }
    let shown = |name: &str| target.changed.is_some_and(|c| c.fields.contains(&name));
    let mut fields: Vec<usize> = (0..target.fields.len())
        .filter(|&i| !shown(target.fields[i].name))
        .collect();
    // What a review counts first, and of that what is read as a text.
    fields.sort_by_key(|&i| (!target.fields[i].counts, !target.fields[i].long));
    let text = target.text && !target.changed.is_some_and(|c| c.text);
    if text || !fields.is_empty() {
        out.push(Part::Now {
            heading: match target.changed {
                Some(_) => UNCHANGED,
                None => AS_NOW,
            },
            text,
            fields,
        });
    }
    let n = target.others.len();
    if n > 0 {
        let mut links: Vec<usize> = (0..n).collect();
        links.sort_by_key(|&i| target.others[i] != judged);
        links.truncate(OTHERS_SHOWN);
        out.push(Part::Others {
            heading: others(target.name, n),
            more: (n > links.len()).then(|| format!("and {} more", n - links.len())),
            links,
        });
    }
    out
}

/// What there is to do when the answer is no: the link stays as it is and CI goes on seeing
/// it; nothing records the no itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Title,
    Text,
    Target,
    Unlink,
    Leave,
}

/// The answers, in the order both UIs offer them.
pub const ANSWERS: [Answer; 5] = [
    Answer::Title,
    Answer::Text,
    Answer::Target,
    Answer::Unlink,
    Answer::Leave,
];

impl Answer {
    /// Its letter: the one the actions menu has for the same, else one it does not use.
    pub fn key(self) -> char {
        match self {
            Answer::Title => 'T',
            Answer::Text => 'e',
            Answer::Target => 'C',
            Answer::Unlink => 'x',
            Answer::Leave => 'g',
        }
    }

    /// What it does with the link from `item` to `target` (their names), a `suspect` one or
    /// one never reviewed.
    pub fn words(self, item: &str, target: &str, suspect: bool) -> String {
        match self {
            Answer::Title => format!("change the title of {item}"),
            Answer::Text => format!("change the text of {item}"),
            Answer::Target => format!("change {target}"),
            Answer::Unlink => "remove the link, which ends this trace".to_string(),
            Answer::Leave if suspect => "leave it suspect and go on".to_string(),
            Answer::Leave => "leave it unreviewed and go on".to_string(),
        }
    }
}

/// The state of a link as Review writes it at the end of its row: `reviewed`, `suspect` or
/// `unreviewed`; nothing for a link that is not reviewed.
pub fn state(link: Option<crate::review::LinkReview>) -> &'static str {
    link.map_or("", |l| l.word().unwrap_or("reviewed"))
}

/// The code below a test's comment: its lines, and how many more it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// The 1-based line of its file it starts on.
    pub line: usize,
    /// At most [`CODE_SHOWN`] lines, without the indentation all of them have.
    pub lines: Vec<String>,
    pub more: usize,
}

/// The code at the start of `below`, the text of a source file from `line` on: the
/// attributes, then the function or block they stand on, up to its closing bracket, or
/// where it has none, to the next code at its depth. `None` when a blank line comes first:
/// the comment stands on no code.
pub fn code(below: &str, line: usize) -> Option<Code> {
    let all: Vec<&str> = below.lines().collect();
    let first = all.first().filter(|l| !l.trim().is_empty())?;
    let depth = |l: &str| l.len() - l.trim_start().len();
    let own = depth(first);
    // A comment among the statements of a body: those up to the next blank line are meant.
    let statement = first.trim_end().ends_with(';');
    // Whether a body in brackets, or one by indentation alone, was begun; whether a string
    // over several lines is open, whose text may stand at any depth.
    let (mut brackets, mut indented, mut string) = (false, false, false);
    let mut end = 0;
    for (i, l) in all.iter().enumerate() {
        let t = l.trim();
        let inside = string;
        string ^= (t.matches("\"\"\"").count() + t.matches("'''").count()) % 2 == 1;
        if inside || t.is_empty() {
            continue;
        }
        if depth(l) > own {
            indented = true;
            end = i + 1;
            continue;
        }
        let closes = t.starts_with(['}', ')', ']']) || t == "end";
        if depth(l) < own {
            // Text at the margin, or a directive, inside brackets not closed yet.
            if brackets && !closes {
                continue;
            }
            break;
        }
        if brackets && !closes {
            continue;
        }
        // The next code: after a body, a blank line, or a line that is whole.
        let before = i.checked_sub(1).map(|p| all[p].trim());
        let whole = before
            .is_some_and(|b| b.is_empty() || b.ends_with('}') || (b.ends_with(';') && !statement));
        if !closes && !t.starts_with('{') && (indented || whole) {
            break;
        }
        end = i + 1;
        let opens = t.ends_with('{');
        if closes && !opens && !t.ends_with([',', '(', ':']) {
            break;
        }
        brackets |= opens;
    }
    let own_cut = |l: &str| match l.get(own.min(depth(l))..) {
        Some(rest) => rest.trim_end().replace('\t', "    "),
        None => l.to_string(),
    };
    let shown = end.min(CODE_SHOWN);
    Some(Code {
        line,
        lines: all[..shown].iter().map(|l| own_cut(l)).collect(),
        more: end - shown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="dd20559e-8e02-4c65-8a71-260ffa530445" type="unittest">
    /// Review shows a target in three parts: what changed; as it is now every field and text
    /// the first part does not show, those a review counts first and of them the long ones;
    /// and the other links, those of the type judged first, ten named and the rest counted.
    /// Not compared with an older version, the target is whole in one part whose heading
    /// claims nothing of what changed. A part with nothing in it is left out.
    /// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn parts_in_order() {
        let field = |name, long, counts| Field { name, long, counts };
        let fields = [
            field("status", false, false),
            field("priority", false, true),
            field("acceptance", true, true),
            field("rationale", true, true),
        ];
        let others = ["concerns", "verifies", "verifies"];
        let target = Target {
            name: "K-7",
            changed: Some(Changed {
                text: true,
                fields: &["acceptance"],
            }),
            text: true,
            fields: &fields,
            others: &others,
        };
        let links = |more: Option<&str>, n: usize, links: Vec<usize>| Part::Others {
            heading: format!("Other links to K-7 ({n})"),
            links,
            more: more.map(str::to_string),
        };
        let now = |heading, text, fields| Part::Now {
            heading,
            text,
            fields,
        };
        assert_eq!(
            parts(&target, "verifies"),
            [
                Part::Changed,
                now(UNCHANGED, false, vec![3, 1, 0]),
                links(None, 3, vec![1, 2, 0]),
            ]
        );
        // The text did not change: it is among what did not.
        let changed = Some(Changed {
            text: false,
            fields: &["acceptance", "priority"],
        });
        let same_text = Target { changed, ..target };
        assert_eq!(
            parts(&same_text, "verifies")[1],
            now(UNCHANGED, true, vec![3, 0])
        );
        // Not compared.
        let whole = Target {
            changed: None,
            ..target
        };
        assert_eq!(
            parts(&whole, "concerns"),
            [
                now(AS_NOW, true, vec![2, 3, 1, 0]),
                links(None, 3, vec![0, 1, 2]),
            ]
        );
        // Fourteen, one of the type judged last.
        let mut many = vec!["concerns"; 13];
        many.push("verifies");
        let many = Target {
            others: &many,
            ..target
        };
        let mut first = vec![13];
        first.extend(0..9);
        assert_eq!(
            parts(&many, "verifies")[2],
            links(Some("and 4 more"), 14, first)
        );
        // Nothing but the change.
        let alone = Target {
            fields: &[],
            others: &[],
            ..target
        };
        assert_eq!(parts(&alone, "verifies"), [Part::Changed]);
    }

    /// <tyr-item id="25e2b0be-c98c-4b93-be77-f717525829fb" type="unittest">
    /// The code below a test's comment is its attributes and its function to the end, without
    /// the indentation it stands at, in C++, Rust and Python: with the bracket on a line of
    /// its own, a blank line, a directive or a string at the margin inside it, and nothing of
    /// the next function. After 20 lines the rest is counted; below a blank line there is none.
    /// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_to_its_end() {
        let shown = |text: &str| code(text, 7).map(|c| (c.lines.join("\n"), c.more));
        let whole = |text: &str, next: &str| {
            let got = shown(&format!("{text}{next}"));
            assert_eq!(got, Some((text.trim_end().to_string(), 0)));
        };
        let next = "\nTEST(Other, Test) {\n  no();\n}\n";
        whole("TEST(A, B) {\n  a();\n\n  b();\n}\n", next);
        whole("TEST(A, B)\n{\n  a();\n#ifdef X\n  b();\n#endif\n}\n", next);
        whole("TEST(A, B) { a(); }\n", next);
        whole("TEST(A, B) { a(); }\n", &next[1..]);
        whole(
            "#[test]\n#[ignore]\nfn a(\n    x: u8,\n) {\n    b();\n}\n",
            next,
        );
        let next = "\n@slow\ndef other():\n    no()\n";
        whole("@slow\ndef test_a():\n    a()\n\n    b()\n", next);
        whole("def a():\n    x = \"\"\"\none\n\"\"\"\n    b(x)\n", next);
        // Inside a class or a module: up to its end, moved to the margin.
        assert_eq!(
            shown("\tfn a() {\n\t\tb();\n\t}\n}\n"),
            Some(("fn a() {\n    b();\n}".to_string(), 0))
        );
        assert_eq!(
            shown("    def a(self):\n        b()\n\nclass B:\n    pass\n"),
            Some(("def a(self):\n    b()".to_string(), 0))
        );
        let long = format!("fn a() {{\n{}}}\n", "    b();\n".repeat(30));
        let got = code(&long, 7).unwrap();
        assert_eq!((got.line, got.lines.len(), got.more), (7, 20, 12));
        whole("a();\nb();\n", "\nc();\n");
        assert_eq!(shown("\nfn a() {}\n"), None);
        assert_eq!(shown(""), None);
    }
}
