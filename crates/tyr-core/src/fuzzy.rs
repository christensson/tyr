//! Small fuzzy matcher for finding an item: the terminal UI's Go to and pickers, and
//! `api::find` for the web UI's.
//!
//! Every whitespace-separated word of the query must occur in the text as a subsequence
//! (case-insensitive); one holding a digit, such as a key, must occur as it is typed, so
//! that the key of an item that is not there finds no other. Matches score higher when
//! characters are consecutive, start a word, or the word occurs as a substring.

/// Score of `text` for `query`, or `None` when it does not match. An empty query matches
/// everything with score 0.
pub fn score(query: &str, text: &str) -> Option<i64> {
    let hay: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let mut total = 0;
    for word in query.split_whitespace() {
        let w: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
        total += word_score(&w, &hay)?;
    }
    Some(total)
}

/// Whether every word of `query` occurs in `text` as typed, upper and lower case alike.
pub fn as_typed(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    (query.split_whitespace()).all(|w| text.contains(&w.to_lowercase()))
}

/// The least score of a word found as it is typed (a substring).
const SUBSTRING: i64 = 1000;
/// The bonus of a word that is a whole whitespace-separated word of the text.
const WHOLE: i64 = 500;

fn word_score(w: &[char], hay: &[char]) -> Option<i64> {
    if w.is_empty() {
        return Some(0);
    }
    let boundary = |i: usize| i == 0 || !hay[i - 1].is_alphanumeric();
    // Substring match: best case, above any subsequence match (whose score is at most
    // 14 a character, far below the floor).
    if let Some(pos) = find(hay, w) {
        let mut s = SUBSTRING + 3 * w.len() as i64;
        if boundary(pos) {
            s += 15;
        }
        // A whole word of the text (a key typed in full) beats one it starts: `SW-CLI-1`
        // ranks SW-CLI-1 above SW-CLI-16.
        let space = |i: usize| hay.get(i).is_none_or(|c| c.is_whitespace());
        if (0..=hay.len() - w.len())
            .any(|i| hay[i..i + w.len()] == *w && (i == 0 || space(i - 1)) && space(i + w.len()))
        {
            s += WHOLE;
        }
        // Earlier is slightly better (titles come first in the haystack).
        s -= (pos as i64 / 50).min(10);
        return Some(s);
    }
    if w.iter().any(char::is_ascii_digit) {
        return None;
    }
    // Subsequence match.
    let mut j = 0;
    let mut s = 0i64;
    let mut prev: Option<usize> = None;
    for (i, &c) in hay.iter().enumerate() {
        if j < w.len() && c == w[j] {
            s += 1;
            if boundary(i) {
                s += 8;
            }
            match prev {
                Some(p) if p + 1 == i => s += 5,
                Some(p) => s -= ((i - p - 1) as i64).min(5),
                None => {}
            }
            prev = Some(i);
            j += 1;
        }
    }
    (j == w.len()).then_some(s)
}

fn find(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

#[cfg(test)]
mod tests {
    use super::score;

    /// <tyr-item id="1715786b-1ce2-405b-8a80-29094684fd27" type="unittest">
    /// Fuzzy matching accepts subsequences and ranks closer matches first: a word found as
    /// typed above any scattered match, a whole word above the start of a longer one. A
    /// word with a digit, such as a key, matches only as typed.
    /// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
    /// </tyr-item>
    #[test]
    fn matching_and_ranking() {
        assert!(score("brk lat", "Brake latency").is_some());
        assert!(score("xyz", "Brake latency").is_none());
        assert_eq!(score("", "anything"), Some(0));
        let exact = score("latency", "Pedal latency").unwrap();
        let sub = score("ltncy", "Pedal latency").unwrap();
        assert!(exact > sub);
        let start = score("bra", "Brake").unwrap();
        let mid = score("rak", "Brake").unwrap();
        assert!(start > mid);
        assert!(score("ÅÄ", "åäö").is_some());
        // A word with a digit is never scattered: a key finds no item of another key.
        assert!(score("SW-CLI-16", "SW-CLI-1 Lists 6 items").is_none());
        assert!(score("N-7", "N-6 Need b34b79f2").is_none());
        assert!(score("n-7", "N-77 Need").is_some());
        // A key typed in full ranks its item first: a substring always beats a
        // subsequence, and a whole word beats the start of a longer one.
        let rank = |q: &str, a: &str, b: &str| score(q, a).unwrap() > score(q, b).unwrap();
        assert!(rank("SW-CLI-1", "SW-CLI-1 Lists", "SW-CLI-16 Lists"));
        assert!(score("SW-REPORT-1", "SW-REPORT-2 Report 1").is_none());
        assert!(rank(
            "SW-REPORT-1",
            "SW-REPORT-1 Report",
            "SW-REPORT-10 Report"
        ));
    }
}
