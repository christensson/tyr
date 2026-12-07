//! Word diffs for the three-way compare (ADR 0021, M5): what each side changed from the
//! text both started from, so a user merging their draft with an agent's change sees
//! both changes, not two texts.

/// A piece of the compared text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Same(String),
    Added(String),
    Removed(String),
}

/// Words and the whitespace between them, in order.
fn tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut space = None;
    for (k, c) in s.char_indices() {
        let w = c.is_whitespace();
        if space.is_some_and(|sp| sp != w) {
            out.push(&s[start..k]);
            start = k;
        }
        space = Some(w);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// `new` compared with `old` by words. Texts too long to compare word by word are given
/// as removed and added whole.
pub fn diff(old: &str, new: &str) -> Vec<Piece> {
    let (a, b) = (tokens(old), tokens(new));
    if a.len().saturating_mul(b.len()) > 4_000_000 {
        return vec![Piece::Removed(old.into()), Piece::Added(new.into())];
    }
    // Longest common subsequence, from the end.
    let (n, m) = (a.len(), b.len());
    let mut l = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[at(i, j)] = if a[i] == b[j] {
                l[at(i + 1, j + 1)] + 1
            } else {
                l[at(i + 1, j)].max(l[at(i, j + 1)])
            };
        }
    }
    let mut out: Vec<Piece> = Vec::new();
    let push = |out: &mut Vec<Piece>, p: Piece| match (out.last_mut(), &p) {
        (Some(Piece::Same(x)), Piece::Same(y))
        | (Some(Piece::Added(x)), Piece::Added(y))
        | (Some(Piece::Removed(x)), Piece::Removed(y)) => x.push_str(y),
        _ => out.push(p),
    };
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            push(&mut out, Piece::Same(a[i].into()));
            i += 1;
            j += 1;
        } else if i < n && (j == m || l[at(i + 1, j)] >= l[at(i, j + 1)]) {
            push(&mut out, Piece::Removed(a[i].into()));
            i += 1;
        } else {
            push(&mut out, Piece::Added(b[j].into()));
            j += 1;
        }
    }
    out
}

/// A diff as HTML: removed words struck through, added ones marked.
pub fn html(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Same(t) => crate::md::escape(t),
            Piece::Added(t) => format!("<ins>{}</ins>", crate::md::escape(t)),
            Piece::Removed(t) => format!("<del>{}</del>", crate::md::escape(t)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="694ff22c-251a-4860-a9ee-93ca740157c8" type="unittest">
    /// The compare shows what a side changed from the text both started from, word by
    /// word: kept words, removed ones and added ones, with whitespace kept, escaped as
    /// HTML.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn compared_by_words() {
        let d = diff(
            "The brake shall act within 10 ms.",
            "The brake shall act within 5 ms <now>.",
        );
        assert_eq!(
            d,
            [
                Piece::Same("The brake shall act within ".into()),
                Piece::Removed("10".into()),
                Piece::Added("5".into()),
                Piece::Same(" ".into()),
                Piece::Removed("ms.".into()),
                Piece::Added("ms <now>.".into()),
            ]
        );
        assert_eq!(
            html(&d),
            "The brake shall act within <del>10</del><ins>5</ins> <del>ms.</del><ins>ms &lt;now&gt;.</ins>"
        );
        assert_eq!(diff("", "a b"), [Piece::Added("a b".into())]);
        assert_eq!(diff("same", "same"), [Piece::Same("same".into())]);
    }
}
