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
    matched(query, text).map(|(score, _)| score)
}

/// [`score`], and whether every word was found as typed, none as scattered letters.
pub fn matched(query: &str, text: &str) -> Option<(i64, bool)> {
    let hay: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let (mut total, mut typed) = (0, true);
    for word in query.split_whitespace() {
        let w: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
        let (score, whole) = word_score(&w, &hay)?;
        total += score;
        typed &= whole;
    }
    Some((total, typed))
}

/// Of the `rows` that match, only those that hold what is typed as it is typed, when there
/// is one: beside it, letters scattered over a row are no match anybody meant.
pub fn leave_scattered<T>(rows: &mut Vec<T>, typed: impl Fn(&T) -> bool) {
    if rows.iter().any(&typed) {
        rows.retain(typed);
    }
}

/// Whether every word of `query` occurs in `text` as typed, upper and lower case alike.
pub fn as_typed(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    (query.split_whitespace()).all(|w| text.contains(&w.to_lowercase()))
}

/// Whether what is typed is one of `names` whole, upper and lower case alike: what it names
/// comes before all that only holds it. Nothing typed names nothing.
pub fn is_one_of(query: &str, names: &[&str]) -> bool {
    let typed = query.trim().to_lowercase();
    !typed.is_empty() && names.iter().any(|n| n.to_lowercase() == typed)
}

/// The least score of a word found as it is typed (a substring).
const SUBSTRING: i64 = 1000;
/// The bonus of a word that is a whole whitespace-separated word of the text.
const WHOLE: i64 = 500;

/// The score of one word, and whether it was found as typed.
fn word_score(w: &[char], hay: &[char]) -> Option<(i64, bool)> {
    if w.is_empty() {
        return Some((0, true));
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
        return Some((s, true));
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
    (j == w.len()).then_some((s, false))
}

fn find(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

#[cfg(test)]
mod tests {
    use super::{is_one_of, leave_scattered, matched, score};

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

    /// <tyr-item id="c7ab974a-8297-458e-a259-ca8bd90c4360" type="unittest">
    /// One word typed offers of 150 rows only those that hold it, when there is one, though
    /// others have its letters in order; with none that holds it, those with its letters.
    /// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
    /// </tyr-item>
    #[test]
    fn scattered_letters_give_way() {
        let rows: Vec<String> = (0..150)
            .map(|i| match i % 50 {
                7 => format!("R-{i} Probe accuracy"),
                _ => format!("R-{i} Apply the cold curve at cycle end"),
            })
            .collect();
        let left = |query: &str| {
            let mut found: Vec<(&str, bool)> = (rows.iter())
                .filter_map(|r| matched(query, r).map(|(_, typed)| (r.as_str(), typed)))
                .collect();
            let all = found.len();
            leave_scattered(&mut found, |r| r.1);
            (all, found.len())
        };
        assert_eq!(left("ac"), (150, 3));
        assert_eq!(left("ale"), (147, 147));
        assert_eq!(left("probe ac"), (3, 3));
    }

    /// <tyr-item id="74a4a085-7437-4305-8189-e4916b2894fd" type="unittest">
    /// What is typed names something only whole: blanks around it and upper and lower case
    /// do not count, part of the name or more than it does, and nothing typed names nothing.
    /// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_name_is_typed_whole() {
        assert!(is_one_of(" n-1 ", &["M-7", "N-1"]));
        assert!(is_one_of("Ärende", &["ÄRENDE"]));
        assert!(!is_one_of("N-1", &["N-10", "N-1 is late"]));
        assert!(!is_one_of("N-1 is", &["N-1"]));
        assert!(!is_one_of(" ", &["", "N-1"]));
    }
}
