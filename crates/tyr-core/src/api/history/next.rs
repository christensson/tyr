//! `next`: where a log stopped, as the text given back to go on from there.

use crate::{Result, bail, vcs};

/// Where a log stopped, as `next` gives it: opaque outside this module, and each
/// position opaque outside the version control's backend.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Next {
    /// What the log is of ([`super::LogArgs`]'s subject).
    pub(super) of: [u8; 8],
    pub(super) own: vcs::Position,
    /// The commit `since` became: a date such as `1 week ago` would become another later.
    pub(super) after: Option<String>,
    pub(super) ext: Vec<ExternalNext>,
    /// An item's log: the files the item was in as far as it was read, which it is followed
    /// in from there though the item moved since.
    pub(super) paths: Vec<String>,
    /// And how many of the commits found together there were listed ([`super::Place`]).
    pub(super) given: usize,
    /// And the key the item has there, when it shared its id.
    pub(super) key: Option<String>,
}

/// Where the log of an external project stopped, and its commits listed already though
/// read after that (in a repository shared with this project they may come out of order).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct ExternalNext {
    pub(super) p: String,
    pub(super) at: vcs::Position,
    pub(super) after: Option<String>,
    pub(super) listed: Vec<String>,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let vals: Vec<u32> = s
        .bytes()
        .map(|c| B64.iter().position(|&x| x == c).map(|v| v as u32))
        .collect::<Option<_>>()?;
    let mut out = Vec::new();
    for chunk in vals.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, v)| n | (v << (18 - 6 * i)));
        for i in 0..chunk.len() - 1 {
            out.push((n >> (16 - 8 * i) & 255) as u8);
        }
    }
    Some(out)
}

/// The version of the bytes of a `next`; the first was JSON.
const NEXT_VERSION: u8 = 2;

/// Writes a [`Next`] as bytes, which are shown on the command line: a number in groups of
/// seven bits, a text after its length, a commit's id packed.
#[derive(Default)]
struct NextWriter(Vec<u8>);

impl NextWriter {
    fn number(&mut self, mut n: usize) {
        while n > 127 {
            self.0.push(n as u8 | 128);
            n >>= 7;
        }
        self.0.push(n as u8);
    }

    fn text(&mut self, s: &str) {
        self.number(s.len());
        self.0.extend(s.as_bytes());
    }

    /// `s` in half the bytes when it is hexadecimal, as git's ids are (`1` and its bytes'
    /// count before it), else as text (after a `0`).
    fn id(&mut self, s: &str) {
        let nibble = |b: u8| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            _ => None,
        };
        let packed: Option<Vec<u8>> = (s.as_bytes().chunks(2))
            .map(|c| match c {
                [a, b] => Some(nibble(*a)? << 4 | nibble(*b)?),
                _ => None,
            })
            .collect();
        match packed {
            Some(p) => {
                self.number(p.len() << 1 | 1);
                self.0.extend(p);
            }
            None => {
                self.number(s.len() << 1);
                self.0.extend(s.as_bytes());
            }
        }
    }

    fn position(&mut self, p: &vcs::Position) {
        self.id(&p.start);
        self.number(p.read);
    }

    /// A list, after its length.
    fn list<T>(&mut self, all: &[T], mut each: impl FnMut(&mut Self, &T)) {
        self.number(all.len());
        for x in all {
            each(self, x);
        }
    }
}

/// Reads what [`NextWriter`] wrote; `None` for anything else.
struct NextReader<'a>(&'a [u8]);

impl NextReader<'_> {
    fn bytes(&mut self, n: usize) -> Option<&[u8]> {
        let (found, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(found)
    }

    fn number(&mut self) -> Option<usize> {
        let mut n = 0usize;
        for shift in (0..usize::BITS).step_by(7) {
            let b = self.bytes(1)?[0];
            n |= (b as usize & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }

    fn text(&mut self) -> Option<String> {
        let n = self.number()?;
        String::from_utf8(self.bytes(n)?.to_vec()).ok()
    }

    fn id(&mut self) -> Option<String> {
        let n = self.number()?;
        let bytes = self.bytes(n >> 1)?;
        match n & 1 {
            1 => Some(bytes.iter().map(|b| format!("{b:02x}")).collect()),
            _ => String::from_utf8(bytes.to_vec()).ok(),
        }
    }

    fn position(&mut self) -> Option<vcs::Position> {
        Some(vcs::Position {
            start: self.id()?,
            // More than git can skip was never written.
            read: self.number().filter(|n| i32::try_from(*n).is_ok())?,
        })
    }

    fn list<T>(&mut self, mut each: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.number()?;
        // Not `with_capacity(n)`: `n` is whatever was given.
        (0..n).map(|_| each(self)).collect()
    }
}

impl Next {
    pub(super) fn encode(&self) -> String {
        let mut w = NextWriter::default();
        w.0.push(NEXT_VERSION);
        w.0.extend(self.of);
        w.position(&self.own);
        // The rest only when there is any: a project's log mostly has none.
        let after = |w: &mut NextWriter, after: &Option<String>| {
            w.list(after.as_slice(), |w, a| w.id(a));
        };
        if self.after.is_some() || !self.ext.is_empty() || !self.paths.is_empty() {
            after(&mut w, &self.after);
            w.list(&self.paths, |w, p| w.text(p));
            w.number(self.given);
            w.list(&self.ext, |w, e| {
                w.text(&e.p);
                w.position(&e.at);
                after(w, &e.after);
                w.list(&e.listed, |w, c| w.id(c));
            });
            if let Some(key) = self.key.as_ref().filter(|k| !k.is_empty()) {
                w.text(key);
            }
        }
        b64_encode(&w.0)
    }

    fn read(bytes: &[u8]) -> Option<Next> {
        let mut r = NextReader(bytes);
        if r.bytes(1)? != [NEXT_VERSION] {
            return None;
        }
        let mut next = Next {
            of: r.bytes(8)?.try_into().ok()?,
            own: r.position()?,
            ..Next::default()
        };
        if !r.0.is_empty() {
            next.after = r.list(NextReader::id)?.pop();
            next.paths = r.list(NextReader::text)?;
            next.given = r.number()?;
            next.ext = r.list(|r| {
                Some(ExternalNext {
                    p: r.text()?,
                    at: r.position()?,
                    after: r.list(NextReader::id)?.pop(),
                    listed: r.list(NextReader::id)?,
                })
            })?;
            if !r.0.is_empty() {
                next.key = Some(r.text().filter(|k| !k.is_empty())?);
            }
        }
        r.0.is_empty().then_some(next)
    }

    /// The position `next` gives for the log `of`.
    pub(super) fn decode(next: &str, of: [u8; 8]) -> Result<Next> {
        let Some(n) = b64_decode(next.trim()).and_then(|b| Next::read(&b)) else {
            bail!(
                InvalidInput,
                "'{next}' is not a `next` that tyr log gave; run `tyr log` again without `--next`"
            );
        };
        if n.of != of {
            bail!(
                InvalidInput,
                "this `next` is for another log (another item, paths, `since` or diff options); give the same arguments as for the answer it came from, or run `tyr log` again without `--next`"
            );
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="9e3b6f28-41d7-4c05-a8e2-7f1c5d0b3a96" type="unittest">
    /// A `next` comes back as it was given, whatever the bytes (base64url without
    /// padding), and is refused when malformed, cut short, of the format before, or for
    /// another log. A project's takes 43 characters, an item's its files' names more.
    /// <tyr-link type="verifies" target="7812c71b-bf8a-4ef0-aa2d-f39ada53e196"></tyr-link>
    /// </tyr-item>
    #[test]
    fn next_round_trips_and_is_checked() {
        for n in 0..=64u8 {
            let bytes: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37) ^ n).collect();
            let s = b64_encode(&bytes);
            assert!(!s.contains(['=', '+', '/']), "{s}");
            assert_eq!(b64_decode(&s), Some(bytes));
        }
        assert_eq!(b64_decode("A"), None);
        assert_eq!(b64_decode("ab=c"), None);
        let id = |c: &str| c.repeat(40);
        let at = |start: String, read| vcs::Position { start, read };
        let (of, other) = (*b"abcdefgh", *b"abcdefgi");
        let project = Next {
            of,
            own: at(id("f"), 1000),
            ..Next::default()
        };
        let item = Next {
            paths: vec!["reqs/a.md".into(), "reqs/ö.md".into()],
            given: 2,
            after: Some(id("9")),
            ..project.clone()
        };
        let external = Next {
            // Another backend's position is any text.
            own: at("r-17".into(), i32::MAX as usize),
            ext: vec![ExternalNext {
                p: "lib".into(),
                at: at("e".repeat(64), 3),
                after: None,
                listed: vec![id("d"), id("0")],
            }],
            ..project.clone()
        };
        let empty = Next::default();
        for next in [&project, &item, &external, &empty] {
            assert_eq!(&Next::decode(&next.encode(), next.of).unwrap(), next);
            let bytes = b64_decode(&next.encode()).unwrap();
            for cut in 0..bytes.len() {
                // At the end of the part that always comes, it is a whole one.
                let cut = Next::read(&bytes[..cut]);
                assert!(cut.is_none_or(|n| n.own == next.own && n.paths.is_empty()));
            }
            assert!(Next::read(&[&bytes[..], &[0]].concat()).is_none());
        }
        assert_eq!(project.encode().len(), 43);
        assert!(item.encode().len() < 110, "{}", item.encode());
        let e = Next::decode(&project.encode(), other).unwrap_err();
        assert!(e.message.contains("another log"), "{}", e.message);
        let v1 = b64_encode(br#"{"v":1,"of":"abc","own":{"start":"f","read":7}}"#);
        let too_far = Next {
            own: at(id("f"), i32::MAX as usize + 1),
            ..project.clone()
        };
        for bad in [
            "nonsense!",
            "",
            &v1,
            &b64_encode(&[2, 1]),
            &too_far.encode(),
        ] {
            let e = Next::decode(bad, of).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::InvalidInput);
            assert!(e.message.contains("without `--next`"), "{}", e.message);
        }
    }
}
