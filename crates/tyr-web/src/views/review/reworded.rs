//! Whether the texts of the chosen link changed under the reader by somebody else's hand: then
//! the first `R` says so and marks nothing (ADR 0006). No clock: an answer is compared with the
//! one before it, and what this window wrote itself is told by the revisions of its writes.

/// Which of the two texts changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Which {
    Target,
    Item,
}

/// What was read of a link as it is shown: who it is, its target and item by their ids (the
/// target's empty for another project's, which this window can't write), their hashes, and the
/// project's revision they were read at.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub link: String,
    pub target: String,
    pub item: String,
    pub hash: String,
    pub item_read: String,
    pub revision: u64,
}

/// The link shown, as it was read last, and the changes seen since it was chosen that no `R`
/// was told of: which text, after which revision and up to which.
#[derive(Debug, Default)]
pub struct Watch {
    last: Option<Read>,
    changes: Vec<(Which, u64, u64)>,
}

impl Watch {
    /// The chosen link was read as `now`, while the items on the screen are those of revision
    /// `shown`. Whether it counts: one of a later revision may be of a text not shown yet, and
    /// is asked for again once the items are of that one too.
    pub fn read(&mut self, now: Read, shown: u64) -> bool {
        if now.revision > shown {
            return false;
        }
        match &self.last {
            Some(was) if was.link == now.link => {
                let (from, to) = (was.revision, now.revision);
                if was.hash != now.hash {
                    self.changes.push((Which::Target, from, to));
                }
                if was.item_read != now.item_read {
                    self.changes.push((Which::Item, from, to));
                }
            }
            _ => self.changes.clear(),
        }
        self.last = Some(now);
        true
    }

    /// The text that changed by another's hand since `link` was chosen or this last answered,
    /// the target's before the item's: told once. `own` are this window's writes, by revision
    /// and the item written; one whose answer comes after the text it wrote still counts.
    pub fn reworded(&mut self, link: &str, own: &[(u64, String)]) -> Option<Which> {
        let last = self.last.as_ref().filter(|l| l.link == link)?;
        let others = |&(which, from, to): &(Which, u64, u64)| {
            let id = match which {
                Which::Target => &last.target,
                Which::Item => &last.item,
            };
            let mine = (own.iter()).filter(|(r, i)| i == id && (from + 1..=to).contains(r));
            // None between the two: read from another server, or a project it uses changed.
            to <= from || mine.count() as u64 != to - from
        };
        let told = [Which::Target, Which::Item]
            .into_iter()
            .find(|w| (self.changes.iter()).any(|c| c.0 == *w && others(c)));
        self.changes.clear();
        told
    }

    /// The server refused the link for a change, which was said: what is read next is what the
    /// user looks at again.
    pub fn refused(&mut self) {
        *self = Watch::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(link: &str, hash: &str, item_read: &str, revision: u64) -> Read {
        Read {
            link: link.into(),
            target: "s-1".into(),
            item: "n-1".into(),
            hash: hash.into(),
            item_read: item_read.into(),
            revision,
        }
    }

    /// A watch of a link whose items are on the screen as they were read.
    #[derive(Default)]
    struct Shown(Watch);

    impl Shown {
        fn read(&mut self, now: Read) {
            let at = now.revision;
            assert!(self.0.read(now, at));
        }

        fn reworded(&mut self, link: &str, own: &[(u64, String)]) -> Option<Which> {
            self.0.reworded(link, own)
        }
    }

    /// <tyr-item id="32f3b994-31fb-4562-bfc0-7d8f9c9b9b0d" type="unittest">
    /// What was read of the chosen link at a later revision than the items on the screen does not
    /// count, for a link just chosen or another text of the one shown, until they are there.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_text_not_shown_yet_does_not_count() {
        let mut w = Watch::default();
        assert!(!w.read(read("a", "h1", "t2", 8), 7));
        assert_eq!(w.last, None);
        assert!(w.read(read("a", "h1", "t2", 8), 8));
        assert_eq!(w.reworded("a", &[]), None);
        assert!(!w.read(read("a", "h1", "t3", 9), 8));
        assert_eq!(w.reworded("a", &[]), None);
        assert!(w.read(read("a", "h1", "t3", 9), 9));
        assert_eq!(w.reworded("a", &[]), Some(Which::Item));
    }

    /// <tyr-item id="60b6094b-5fac-4b97-839e-523455344811" type="unittest">
    /// Of the link shown, a change of its target or its own item by another is told to the
    /// first `R` after it and not to the next, each change anew, the target's first. Not told:
    /// this window's own write, also when it is answered after the text it wrote was read, a
    /// change of something else, another link chosen, and what the server refused already. An
    /// own write hides no change that another made beside it.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_by_another_is_told_once() {
        use Which::{Item, Target};
        let own = |w: &[(u64, &str)]| -> Vec<(u64, String)> {
            w.iter().map(|(r, i)| (*r, i.to_string())).collect()
        };
        let none = own(&[]);
        let mut w = Shown::default();
        assert_eq!(w.reworded("a", &none), None);
        w.read(read("a", "h1", "t1", 5));
        assert_eq!(w.reworded("a", &none), None);
        // Something else changed.
        w.read(read("a", "h1", "t1", 6));
        assert_eq!(w.reworded("a", &none), None);
        // The target, then again, then the item, then both.
        w.read(read("a", "h2", "t1", 7));
        assert_eq!(w.reworded("a", &none), Some(Target));
        assert_eq!(w.reworded("a", &none), None);
        w.read(read("a", "h3", "t1", 8));
        assert_eq!(w.reworded("a", &none), Some(Target));
        w.read(read("a", "h3", "t2", 9));
        assert_eq!(w.reworded("a", &none), Some(Item));
        w.read(read("a", "h3", "t3", 10));
        w.read(read("a", "h4", "t3", 11));
        assert_eq!(w.reworded("a", &none), Some(Target));
        assert_eq!(w.reworded("a", &none), None);
        // Changed and changed back: it was not the same all the time.
        w.read(read("a", "h5", "t3", 12));
        w.read(read("a", "h4", "t3", 13));
        assert_eq!(w.reworded("a", &none), Some(Target));

        // This window's own, known by the time `R` is pressed.
        w.read(read("a", "h6", "t3", 14));
        assert_eq!(w.reworded("a", &own(&[(14, "s-1")])), None);
        w.read(read("a", "h6", "t4", 16));
        assert_eq!(w.reworded("a", &own(&[(15, "n-1"), (16, "n-1")])), None);
        // Another wrote between, or this window wrote another item.
        w.read(read("a", "h7", "t4", 18));
        assert_eq!(w.reworded("a", &own(&[(18, "s-1")])), Some(Target));
        w.read(read("a", "h8", "t4", 19));
        assert_eq!(w.reworded("a", &own(&[(19, "n-1")])), Some(Target));
        // Of an own write and another's, the other's.
        w.read(read("a", "h9", "t4", 20));
        w.read(read("a", "h9", "t5", 21));
        assert_eq!(w.reworded("a", &own(&[(20, "s-1")])), Some(Item));

        // Another link: what it says now is what is read.
        w.read(read("a", "h10", "t5", 22));
        w.read(read("b", "k1", "u1", 22));
        assert_eq!(w.reworded("b", &none), None);
        w.read(read("a", "h11", "t5", 23));
        assert_eq!(w.reworded("a", &none), None);
        // Refused by the server, whether the new text was read before that or after.
        for before in [true, false] {
            w.read(read("a", "h12", "t5", 24));
            w.reworded("a", &none);
            if before {
                w.read(read("a", "h13", "t5", 25));
            }
            w.0.refused();
            w.read(read("a", "h13", "t5", 25));
            assert_eq!(w.reworded("a", &none), None, "{before}");
        }
        // Read from a server started anew: not known to be this window's.
        w.read(read("a", "h14", "t5", 3));
        assert_eq!(w.reworded("a", &own(&[(3, "s-1")])), Some(Target));
    }
}
