//! The images that a project's Markdown names, for the web UI (ADR 0020): which file one is,
//! its size before it is read, and its bytes. The only files of a project that the server
//! hands out as they are, so everything that is refused is refused here: what lies outside
//! the project, links followed; what is no PNG, JPEG, GIF, WebP or SVG by its name and by its
//! content; what is larger than [`LARGEST`].

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::wire::Picture;
use crate::error::Result;
use crate::store::File;
use crate::{bail, err};

/// The largest image that is shown, in bytes.
pub const LARGEST: u64 = 20 << 20;

/// How much of an SVG is looked at for its first tag, which gives its size.
const SVG_HEAD: usize = 64 << 10;

/// The kinds of images that are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Svg,
}

impl Kind {
    /// The kind the name of a file says.
    fn of_name(name: &str) -> Option<Kind> {
        let (_, ending) = name.rsplit_once('.')?;
        Some(match ending.to_ascii_lowercase().as_str() {
            "png" => Kind::Png,
            "jpg" | "jpeg" => Kind::Jpeg,
            "gif" => Kind::Gif,
            "webp" => Kind::Webp,
            "svg" => Kind::Svg,
            _ => return None,
        })
    }

    /// The kind the first bytes of a file say.
    fn of_content(head: &[u8]) -> Option<Kind> {
        if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Kind::Png)
        } else if head.starts_with(b"\xff\xd8\xff") {
            Some(Kind::Jpeg)
        } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
            Some(Kind::Gif)
        } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
            Some(Kind::Webp)
        } else {
            svg_tag(head).map(|_| Kind::Svg)
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Kind::Png => "image/png",
            Kind::Jpeg => "image/jpeg",
            Kind::Gif => "image/gif",
            Kind::Webp => "image/webp",
            Kind::Svg => "image/svg+xml",
        }
    }
}

/// The image that the address `url`, written in the file `from` (project-relative), names in
/// the project at `root`. The error is what stands in the image's place.
pub fn look(root: &Path, from: &str, url: &str) -> Result<Picture> {
    let Some((file, _)) = crate::markdown::link_target(from, url) else {
        bail!(
            NotAllowed,
            "image not shown: {url} is not a file of the project"
        );
    };
    let (mut f, kind, version) = open(root, &file, url)?;
    let size = match size(&mut f, kind) {
        // It ends before it says its size.
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => None,
        size => size.map_err(|e| err!(InvalidInput, "image not shown: {url}: {e}"))?,
    };
    let Some((width, height)) = size.filter(|(w, h)| *w >= 1.0 && *h >= 1.0) else {
        bail!(InvalidInput, "image not shown: {url} can't be read");
    };
    Ok(Picture {
        file,
        width,
        height,
        version,
    })
}

/// The bytes of the image `file` (project-relative) of the project at `root`.
pub fn read(root: &Path, file: &str) -> Result<(Kind, Vec<u8>)> {
    let (f, kind, _) = open(root, file, file)?;
    let mut bytes = Vec::new();
    // It may grow while it is read.
    f.take(LARGEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| err!(InvalidInput, "image not shown: {file}: {e}"))?;
    if bytes.len() as u64 > LARGEST {
        return Err(too_large(file));
    }
    // What is handed out is judged, not only what was looked at before.
    if Kind::of_content(&bytes[..bytes.len().min(SVG_HEAD)]) != Some(kind) {
        return Err(no_image(file));
    }
    Ok((kind, bytes))
}

fn too_large(named: &str) -> crate::Error {
    err!(
        NotAllowed,
        "image not shown: {named} is larger than {} MB",
        LARGEST >> 20
    )
}

fn no_image(named: &str) -> crate::Error {
    err!(
        NotAllowed,
        "image not shown: {named} is not a PNG, JPEG, GIF, WebP or SVG file by its name and content"
    )
}

/// The image `file` (project-relative), opened, when it may be shown; `named`: as the text
/// names it, for the messages. With its version: another one has another address, so that the
/// browser asks for it.
fn open(root: &Path, file: &str, named: &str) -> Result<(File, Kind, String)> {
    let outside = || {
        err!(
            NotAllowed,
            "image not shown: {named} is not a file of the project"
        )
    };
    if !plain(file, cfg!(windows)) {
        return Err(outside());
    }
    let kind = Kind::of_name(file).ok_or_else(|| no_image(named))?;
    let found = |_| err!(NotFound, "image not found: {named}");
    let path: PathBuf = file.split('/').fold(root.into(), |p: PathBuf, n| p.join(n));
    let path = crate::store::canonical(&path).map_err(found)?;
    if !crate::store::canonical(root).is_ok_and(|root| path.starts_with(root)) {
        return Err(outside());
    }
    // Before it is opened: opening a pipe waits for its writer.
    if !crate::store::is_file(&path) {
        return Err(no_image(named));
    }
    let unreadable = |e: std::io::Error| err!(InvalidInput, "image not shown: {named}: {e}");
    let (mut f, changed, len) = crate::store::open(&path).map_err(unreadable)?;
    if len > LARGEST {
        return Err(too_large(named));
    }
    let mut head = Vec::new();
    (&mut f)
        .take(SVG_HEAD as u64)
        .read_to_end(&mut head)
        .and_then(|_| f.rewind())
        .map_err(unreadable)?;
    match Kind::of_content(&head) == Some(kind) {
        true => {
            let changed = changed.duration_since(std::time::UNIX_EPOCH);
            let changed = changed.map_or(0, |d| d.as_millis());
            Ok((f, kind, format!("{changed:x}-{len:x}")))
        }
        false => Err(no_image(named)),
    }
}

/// Whether `file` is a path of names alone, `/` between them: none that leads up or to a root.
/// On Windows also none with a `:` (a drive, another stream of a file) and none that the
/// system reads as a device or as another name (`NUL.png`, a dot or a space at the end).
fn plain(file: &str, windows: bool) -> bool {
    file.split('/').all(|name| {
        let odd = |c: char| c == '\\' || c.is_control() || (windows && "<>:\"|?*".contains(c));
        if name.is_empty() || name == "." || name == ".." || name.contains(odd) {
            return false;
        }
        if !windows {
            return true;
        }
        let stem = name.split('.').next().unwrap_or_default();
        let stem = stem.trim_end().to_ascii_uppercase();
        let numbered = ["COM", "LPT"].iter().any(|d| {
            stem.strip_prefix(d).is_some_and(|n| {
                n.chars().count() == 1 && n.contains(|c| "0123456789¹²³".contains(c))
            })
        });
        let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str());
        !(numbered || device || name.ends_with(['.', ' ']))
    })
}

/// An image's width and height as a browser shows it, in CSS pixels, from its first bytes
/// (a JPEG's from further on); `None` when they don't say.
fn size(f: &mut (impl Read + Seek), kind: Kind) -> std::io::Result<Option<(f64, f64)>> {
    if kind == Kind::Jpeg {
        return jpeg_size(f);
    }
    let mut b = Vec::new();
    f.take(SVG_HEAD as u64).read_to_end(&mut b)?;
    let le = |at: usize, n: usize| -> Option<u32> {
        let bytes = b.get(at..at + n)?;
        Some(bytes.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b)))
    };
    let be = |at: usize| Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let whole = |w: Option<u32>, h: Option<u32>| Some((f64::from(w?), f64::from(h?)));
    Ok(match kind {
        Kind::Png if b.get(12..16) == Some(b"IHDR") => whole(be(16), be(20)),
        Kind::Gif => whole(le(6, 2), le(8, 2)),
        Kind::Webp => match b.get(12..16) {
            Some(b"VP8X") => whole(le(24, 3).map(|w| w + 1), le(27, 3).map(|h| h + 1)),
            Some(b"VP8 ") => whole(le(26, 2).map(|w| w & 0x3fff), le(28, 2).map(|h| h & 0x3fff)),
            Some(b"VP8L") => {
                let bits = le(21, 4);
                whole(
                    bits.map(|b| (b & 0x3fff) + 1),
                    bits.map(|b| (b >> 14 & 0x3fff) + 1),
                )
            }
            _ => None,
        },
        Kind::Svg => svg_tag(&b).map(svg_size),
        Kind::Png | Kind::Jpeg => None,
    })
}

/// The size in a JPEG's frame header, turned as its Exif orientation says: a browser shows it
/// so.
fn jpeg_size(f: &mut (impl Read + Seek)) -> std::io::Result<Option<(f64, f64)>> {
    let mut f = std::io::BufReader::new(f);
    f.seek(SeekFrom::Start(2))?;
    // As its first Exif data says: more of them are no more true, only more to read.
    let mut turned = None;
    loop {
        crate::stop::here();
        let mut m = [0u8; 2];
        f.read_exact(&mut m)?;
        // A marker may have filling `ff`s before it.
        while m == [0xff, 0xff] {
            f.read_exact(&mut m[1..])?;
        }
        // The picture's own data, its end, or no marker: there was no frame header.
        if m[0] != 0xff || matches!(m[1], 0xda | 0xd9) {
            return Ok(None);
        }
        // Markers without a length.
        if matches!(m[1], 0x01 | 0xd0..=0xd8) {
            continue;
        }
        let mut len = [0u8; 2];
        f.read_exact(&mut len)?;
        let len = u64::from(u16::from_be_bytes(len));
        if len < 2 {
            return Ok(None);
        }
        let mut body = Vec::new();
        match m[1] {
            0xe1 => {
                (&mut f).take(len - 2).read_to_end(&mut body)?;
                if turned.is_none() && body.starts_with(EXIF) {
                    turned = Some(exif_turned(&body).unwrap_or(false));
                }
            }
            // SOF0 to SOF15, but for DHT, JPG and DAC, which stand among them.
            0xc0..=0xcf if !matches!(m[1], 0xc4 | 0xc8 | 0xcc) => {
                (&mut f).take(5).read_to_end(&mut body)?;
                let [_, h1, h0, w1, w0] = body[..] else {
                    return Ok(None);
                };
                let w = f64::from(u16::from_be_bytes([w1, w0]));
                let h = f64::from(u16::from_be_bytes([h1, h0]));
                return Ok(Some(match turned {
                    Some(true) => (h, w),
                    _ => (w, h),
                }));
            }
            _ => f.seek_relative(len as i64 - 2)?,
        }
    }
}

/// What the Exif data of a JPEG starts with.
const EXIF: &[u8] = b"Exif\0\0";

/// Whether the Exif data of a JPEG says that the picture is shown on its side (orientation 5
/// to 8).
fn exif_turned(app1: &[u8]) -> Option<bool> {
    let tiff = app1.strip_prefix(EXIF)?;
    let little = tiff.starts_with(b"II");
    let n = |at: usize, len: usize| -> Option<usize> {
        let b = tiff.get(at..at.checked_add(len)?)?;
        let add = |v: usize, b: &u8| v << 8 | usize::from(*b);
        Some(match little {
            true => b.iter().rev().fold(0, add),
            false => b.iter().fold(0, add),
        })
    };
    let first = n(4, 4)?;
    let entries = n(first, 2)?;
    // The file says how many entries there are: they end with its data all the same.
    (0..entries)
        .map_while(|k| {
            #[cfg(test)]
            crate::growth::step();
            let at = first.checked_add(2 + 12 * k)?;
            Some((at, n(at, 2)?))
        })
        .find(|(_, tag)| *tag == 0x0112)
        .and_then(|(at, _)| n(at + 8, 2))
        .map(|o| (5..=8).contains(&o))
}

/// The inside of the first tag of an SVG file, after its name: `None` when the file starts
/// with anything else than an XML declaration, comments, a document type and that tag.
fn svg_tag(head: &[u8]) -> Option<&str> {
    // The end may cut a character in two.
    let text = match std::str::from_utf8(head) {
        Ok(t) => t,
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&head[..e.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    let mut t = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let after = if let Some(r) = t.strip_prefix("<?") {
            r.split_once("?>")?.1
        } else if let Some(r) = t.strip_prefix("<!--") {
            r.split_once("-->")?.1
        } else if t.starts_with("<!DOCTYPE") {
            // Its own declarations stand in brackets.
            let end = t.find('>')?;
            match t.find('[').filter(|b| *b < end) {
                Some(b) => t[b..].split_once(']')?.1.split_once('>')?.1,
                None => &t[end + 1..],
            }
        } else {
            break;
        };
        t = after.trim_start();
    }
    let tag = t.strip_prefix("<svg:svg").or(t.strip_prefix("<svg"))?;
    if !tag.starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/') {
        return None;
    }
    let mut quote = None;
    let end = tag.find(|c| match quote {
        Some(q) => {
            if c == q {
                quote = None;
            }
            false
        }
        None => {
            if c == '"' || c == '\'' {
                quote = Some(c);
            }
            c == '>'
        }
    })?;
    Some(&tag[..end])
}

/// The size an SVG's first tag gives: `width` and `height`, what is missing of them by the
/// proportions of `viewBox`; without any, a browser's 300 by 150.
fn svg_size(tag: &str) -> (f64, f64) {
    let attribute = |name: &str| {
        let mut rest = tag;
        while let Some((before, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| "\"'".contains(*c))?;
            let (value, next) = after[1..].split_once(quote)?;
            if before.trim() == name {
                return Some(value);
            }
            rest = next;
        }
        None
    };
    let length = |name: &str| {
        let v = attribute(name)?.trim();
        let digits = v.find(|c: char| c.is_ascii_alphabetic() && c != 'e' || c == '%');
        let (n, unit) = v.split_at(digits.unwrap_or(v.len()));
        let px = match unit.trim() {
            "" | "px" => 1.0,
            "pt" => 96.0 / 72.0,
            "pc" => 16.0,
            "in" => 96.0,
            "cm" => 96.0 / 2.54,
            "mm" => 96.0 / 25.4,
            _ => return None,
        };
        let n = n.trim().parse::<f64>().ok()? * px;
        (n.is_finite() && n > 0.0).then_some(n)
    };
    let view = attribute("viewBox").and_then(|v| {
        let n: Vec<f64> = v
            .split([' ', ',', '\t', '\n', '\r'])
            .filter_map(|n| n.parse().ok())
            .collect();
        match n[..] {
            [_, _, w, h] if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => Some((w, h)),
            _ => None,
        }
    });
    let (w, h) = match (length("width"), length("height"), view) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((x, y))) => (w, w * y / x),
        (None, Some(h), Some((x, y))) => (h * x / y, h),
        (None, None, Some(view)) => view,
        (w, h, None) => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
    };
    // Numbers far apart end in none that can be sent.
    if !(w.is_finite() && h.is_finite() && (h / w).is_finite()) {
        return (300.0, 150.0);
    }
    // A drawing in a box of 0 to 1 is no picture of one pixel.
    match w >= 1.0 && h >= 1.0 {
        true => (w, h),
        false => (300.0, (300.0 * h / w).max(1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project directory with the files given, its real path, and the folder around it.
    fn project(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("project");
        std::fs::create_dir_all(root.join("docs/img")).unwrap();
        for (name, bytes) in files {
            std::fs::write(root.join(name), bytes).unwrap();
        }
        (d, root)
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 2, 0, 0, 0]);
        b
    }

    fn why<T>(r: Result<T>) -> String {
        r.err().expect("it is refused").message
    }

    const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'/>";

    /// <tyr-item id="5934f552-a5f3-499f-96f6-af003b96a523" type="unittest">
    /// An image is found from the file that names it, its address decoded, and never outside
    /// the project: not by `..` in any spelling, nor from a root, nor when the file it is named
    /// in is outside.
    /// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn images_only_from_the_project() {
        let (d, root) = project(&[
            ("docs/a.png", &png(30, 20)),
            ("docs/img/b c.png", &png(5, 6)),
            ("top.svg", SVG.as_bytes()),
        ]);
        std::fs::write(d.path().join("out.png"), png(1, 1)).unwrap();
        let from = "docs/text.md";
        let a = look(&root, from, "a.png").unwrap();
        assert_eq!(
            (a.file.as_str(), a.width, a.height),
            ("docs/a.png", 30., 20.)
        );
        for (url, file) in [
            ("img/b%20c.png", "docs/img/b c.png"),
            ("./img/../a.png?raw=true#x", "docs/a.png"),
            ("..%2Ftop.svg", "top.svg"),
            ("../docs/a.png", "docs/a.png"),
        ] {
            assert_eq!(look(&root, from, url).unwrap().file, file, "{url}");
        }
        let top = look(&root, "top.md", "a.png");
        assert_eq!(why(top), "image not found: a.png");
        let absolute = d.path().join("out.png").display().to_string();
        for url in [
            "../../out.png",
            "..%2f..%2fout.png",
            "%2e%2e/%2e%2e/out.png",
            "..\\..\\out.png",
            "img/../../../out.png",
            "/out.png",
            "file:///out.png",
            "https://example.org/a.png",
            &absolute,
        ] {
            let said = why(look(&root, from, url));
            assert!(
                said.ends_with("is not a file of the project"),
                "{url}: {said}"
            );
        }
        let said = why(look(&root, "../text.md", "out.png"));
        assert!(said.ends_with("is not a file of the project"), "{said}");
        for file in [
            "../out.png",
            "docs/../../out.png",
            "/out.png",
            "",
            "docs//a.png",
            &absolute,
        ] {
            let said = why(read(&root, file).map(|_| ()));
            assert!(
                said.ends_with("is not a file of the project"),
                "{file}: {said}"
            );
        }
        assert_eq!(read(&root, "docs/a.png").unwrap(), (Kind::Png, png(30, 20)));
    }

    /// <tyr-item id="03665327-be71-4766-8f0c-aeff89f49946" type="unittest">
    /// A path is of names alone. On Windows a drive, another stream, a device under any ending
    /// and a name that the system reads as another one are none.
    /// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn paths_of_names_alone() {
        for ok in [
            "a.png",
            "docs/über uns/a.b.png",
            "docs/console.png",
            "com10.png",
        ] {
            assert!(plain(ok, true) && plain(ok, false), "{ok}");
        }
        for bad in [
            "",
            "/a.png",
            "a//b.png",
            "a/",
            "../a.png",
            "a/./b.png",
            "a\\b.png",
            "a\0.png",
        ] {
            assert!(!plain(bad, true) && !plain(bad, false), "{bad:?}");
        }
        for windows in [
            "C:/a.png",
            "C:a.png",
            "a.txt:b.png",
            "docs/NUL.png",
            "con/a.png",
            "Com1.png",
            "lpt¹.a.png",
            "aux .png",
            "docs./a.png",
            "docs /a.png",
            "a?.png",
        ] {
            assert!(!plain(windows, true), "{windows}");
            assert!(plain(windows, false), "{windows}");
        }
    }

    /// <tyr-item id="de8e1fa0-ea95-42ba-8f99-7034ae5dba0a" type="unittest" runs_on="linux, macos">
    /// A link is followed: to a file of the project it is shown, out of it not, nor a file in a
    /// folder that is such a link; a pipe is refused without waiting for its writer.
    /// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn links_out_of_the_project_are_refused() {
        use std::os::unix::fs::symlink;
        let (d, root) = project(&[("docs/a.png", &png(3, 2))]);
        std::fs::create_dir(d.path().join("other")).unwrap();
        std::fs::write(d.path().join("other/o.png"), png(1, 1)).unwrap();
        symlink("a.png", root.join("docs/in.png")).unwrap();
        symlink("../../other/o.png", root.join("docs/out.png")).unwrap();
        symlink(d.path().join("other"), root.join("docs/dir")).unwrap();
        assert!(look(&root, "docs/t.md", "in.png").is_ok());
        assert!(read(&root, "docs/in.png").is_ok());
        for out in ["out.png", "dir/o.png"] {
            let said = why(look(&root, "docs/t.md", out));
            assert_eq!(
                said,
                format!("image not shown: {out} is not a file of the project")
            );
            assert!(read(&root, &format!("docs/{out}")).is_err());
        }
        // The project itself may be behind a link.
        let link = d.path().join("link");
        symlink(&root, &link).unwrap();
        assert!(look(&link, "docs/t.md", "a.png").is_ok());
        let pipe = root.join("docs/pipe.png");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        if made.is_ok_and(|s| s.success()) {
            assert!(look(&root, "docs/t.md", "pipe.png").is_err());
        }
    }

    /// <tyr-item id="e69de9f7-5732-4362-9862-7c4ac3ea08cd" type="unittest">
    /// Only an image that its name and its content call the same kind is shown, and none over
    /// 20 MB; the message says which it is, by the address as written.
    /// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn images_by_name_and_content() {
        let page = b"<!DOCTYPE html><html><svg></svg></html>".as_slice();
        let (_d, root) = project(&[
            ("page.png", page),
            ("page.svg", page),
            ("svg.png", SVG.as_bytes()),
            ("png.svg", &png(1, 1)),
            ("png.txt", &png(1, 1)),
            ("tyr-model.yaml", b"name: x"),
            ("empty.png", b""),
            ("cut.png", b"\x89PNG\r\n\x1a\n"),
            ("cut.jpg", b"\xff\xd8\xff\xe0\0\x04JF"),
            ("UP.PNG", &png(4, 4)),
        ]);
        std::fs::create_dir(root.join("dir.png")).unwrap();
        for bad in [
            "page.png",
            "page.svg",
            "svg.png",
            "png.svg",
            "png.txt",
            "tyr-model.yaml",
            "empty.png",
            "dir.png",
        ] {
            let said = why(look(&root, "t.md", bad));
            assert!(
                said.contains(&format!("{bad} is not a PNG, JPEG")),
                "{said}"
            );
            assert!(read(&root, bad).is_err(), "{bad}");
        }
        for cut in ["cut.png", "cut.jpg"] {
            assert_eq!(
                why(look(&root, "t.md", cut)),
                format!("image not shown: {cut} can't be read")
            );
        }
        assert!(look(&root, "t.md", "UP.PNG").is_ok());
        let large = std::fs::File::options()
            .write(true)
            .open(root.join("UP.PNG"))
            .unwrap();
        large.set_len(LARGEST).unwrap();
        assert!(read(&root, "UP.PNG").is_ok());
        large.set_len(LARGEST + 1).unwrap();
        let said = "image not shown: UP.PNG is larger than 20 MB";
        assert_eq!(why(look(&root, "t.md", "UP.PNG")), said);
        assert_eq!(why(read(&root, "UP.PNG").map(|_| ())), said);
    }

    /// <tyr-item id="065365e0-cbce-468d-9892-5219e891fa8f" type="unittest">
    /// The size of each kind is read from its first bytes: a JPEG's behind what stands before
    /// it and turned as its Exif data says, an SVG's from its lengths or its `viewBox`.
    /// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sizes_before_loading() {
        let of = |bytes: &[u8]| {
            let kind = Kind::of_content(bytes).unwrap();
            (kind, size(&mut std::io::Cursor::new(bytes), kind).unwrap())
        };
        assert_eq!(of(&png(640, 48)), (Kind::Png, Some((640., 48.))));
        let gif = b"GIF89a\x40\x01\xf0\0\0\0\0";
        assert_eq!(of(gif), (Kind::Gif, Some((320., 240.))));
        let webp = |chunk: &[u8]| [b"RIFF\0\0\0\0WEBP", chunk].concat();
        for chunk in [
            b"VP8X\x0a\0\0\0\0\0\0\0\x3f\x01\0\xef\0\0".as_slice(),
            b"VP8 \0\0\0\0\0\0\0\x9d\x01\x2a\x40\x01\xf0\0",
            // 319 | 239 << 14.
            b"VP8L\0\0\0\0\x2f\x3f\xc1\x3b\0",
        ] {
            assert_eq!(
                of(&webp(chunk)),
                (Kind::Webp, Some((320., 240.))),
                "{chunk:?}"
            );
        }
        let jpeg = |app: &[u8]| {
            let mut b = b"\xff\xd8".to_vec();
            b.extend(app);
            // A table, a filled marker, then the frame: 240 lines of 320.
            b.extend(b"\xff\xdb\0\x04\0\0\xff\xff\xc4\0\x03\0");
            b.extend(b"\xff\xc2\0\x0b\x08\0\xf0\x01\x40\x01\0\0\0");
            b
        };
        let exif = |orientation: u8, little: bool| {
            let tiff: Vec<u8> = match little {
                true => [
                    b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".as_slice(),
                    &[orientation, 0, 0, 0],
                ]
                .concat(),
                false => [
                    b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".as_slice(),
                    &[0, orientation, 0, 0],
                ]
                .concat(),
            };
            let len = (tiff.len() + 8) as u16;
            [
                b"\xff\xe1",
                len.to_be_bytes().as_slice(),
                b"Exif\0\0",
                &tiff,
            ]
            .concat()
        };
        let upright = (Kind::Jpeg, Some((320., 240.)));
        assert_eq!(of(&jpeg(b"\xff\xe0\0\x04JF")), upright);
        for little in [true, false] {
            assert_eq!(of(&jpeg(&exif(3, little))), upright);
            assert_eq!(
                of(&jpeg(&exif(6, little))),
                (Kind::Jpeg, Some((240., 320.)))
            );
        }
        assert_eq!(of(b"\xff\xd8\xff\xd9").1, None);
        for (tag, w, h) in [
            ("<svg width='30' height=\"20px\">", 30., 20.),
            (
                "<svg width='1in' height='72pt' viewBox='0 0 5 5'>",
                96.,
                96.,
            ),
            ("<svg viewBox='0 0 400 100' width='100%'>", 400., 100.),
            ("<svg viewBox='0,0,400,100' width='200'>", 200., 50.),
            (
                "<svg stroke-width='9' height='50' viewBox='0 0 400 100'>",
                200.,
                50.,
            ),
            ("<svg viewBox='0 0 .5 .5'>", 300., 300.),
            // Infinite either way.
            ("<svg height='30' viewBox='0 0 1e300 1e-300'>", 300., 150.),
            ("<svg viewBox='0 0 1e-300 1e300'>", 300., 150.),
            ("<svg>", 300., 150.),
            (
                "\u{feff}<?xml version='1.0'?>\n<!-- <svg width='1'> -->\n<!DOCTYPE svg [ <!ENTITY a \"b\"> ]>\n<svg\n title='a>b' width='7' height='8'>",
                7.,
                8.,
            ),
            (
                "<!DOCTYPE svg PUBLIC \"x\" \"y\"><svg:svg width='7' height='8'>",
                7.,
                8.,
            ),
        ] {
            assert_eq!(of(tag.as_bytes()), (Kind::Svg, Some((w, h))), "{tag}");
        }
        for no in ["<svgx>", "text <svg>", "<html><svg>", "<svg", "<!-- <svg>"] {
            assert_eq!(Kind::of_content(no.as_bytes()), None, "{no}");
        }
    }

    /// <tyr-item id="6dedef6c-e954-4c76-b780-9242dfd06894" type="unittest">
    /// Of the two images of MD-9 in the Markdown example, the drawing is found with its size and
    /// fetches nothing, and the one missing on purpose says so.
    /// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn images_of_the_markdown_example() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/markdown");
        let file = "requirements/markdown.md";
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let named: Vec<String> = (crate::markdown::links(&text).into_iter())
            .map(|(_, url)| url)
            .filter(|url| Kind::of_name(url).is_some())
            .collect();
        assert_eq!(named, ["diagram.svg", "timing.png"]);
        let p = look(&root, file, &named[0]).unwrap();
        assert_eq!((p.width, p.height), (640., 250.));
        assert_eq!(
            why(look(&root, file, &named[1])),
            "image not found: timing.png"
        );
        let (_, svg) = read(&root, "requirements/diagram.svg").unwrap();
        let svg = String::from_utf8(svg).unwrap();
        assert_eq!(svg.matches("http").count(), 1, "its namespace alone");
        assert!(!svg.contains("href") && !svg.contains("<script"), "{svg}");
    }

    /// <tyr-item id="3200b1a7-a869-496d-9d88-c1f6a9225544" type="unittest">
    /// A JPEG that claims more Exif entries than it has, in many segments, is read no longer
    /// than its data: a small file can't hold up the server.
    /// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_hostile_jpeg_is_read_at_once() {
        let claims = b"\xff\xe1\0\x10Exif\0\0MM\0*\0\0\0\0";
        let mut jpeg = b"\xff\xd8".to_vec();
        jpeg.extend(claims.repeat(1000));
        jpeg.extend(b"\xff\xc2\0\x0b\x08\0\xf0\x01\x40\x01\0\0\0");
        let read = || size(&mut std::io::Cursor::new(&jpeg), Kind::Jpeg).unwrap();
        let (size, steps) = crate::growth::steps(read);
        assert_eq!(size, Some((320., 240.)));
        assert!((1..=2).contains(&steps), "{steps} entries looked at");
    }
}
