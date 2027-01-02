//! By how much the browser app grew since `main`: the sizes of the app at each commit
//! `verify --web --full` ran on, in git's common folder, which every worktree of the clone
//! shares: the merge build's in `tyr-web-size-merge.tsv`, the release build's (`--all`) in
//! `tyr-web-size.tsv`, since the one is larger than the other of the same commit. Nothing to commit and nothing to merge.
//! A branch that is verified before it becomes `main` leaves `main`'s size there. It only
//! tells; the budgets are what refuses.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::changed::{git, needs};
use crate::WebProfile;

/// The file of sizes of a build, a line for each measured commit: its id, the bytes, the
/// bytes gzipped.
fn name(build: WebProfile) -> &'static str {
    match build {
        WebProfile::Release => "tyr-web-size.tsv",
        WebProfile::Merge => "tyr-web-size-merge.tsv",
        // Never measured against a budget.
        WebProfile::Quick | WebProfile::Dev => "tyr-web-size-other.tsv",
    }
}
/// Growth of this many bytes gzipped is more than most branches have.
const MUCH: i64 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub raw: u64,
    pub gzip: u64,
}

/// What the step says of the size `now` of the app built in `root` as `build`: how much more than at
/// the newest commit of `main` this work is based on whose size is known, and what is left
/// of the `budget` gzipped. Keeps `now` for the commit checked out, if the app was built from
/// exactly that.
pub fn since_main(root: &Path, build: WebProfile, now: Size, budget: u64) -> String {
    let free = budget.saturating_sub(now.gzip) as f64 / 1000.0;
    let grown = known(root, build).and_then(|known| before(root, &known));
    // Written down after the older ones are read; a failure hides none of them.
    let kept = keep(root, build, now);
    let mut said = match grown {
        Err(why) => format!("growth not known: {why}; {free:.0} kB gzip free"),
        Ok((commit, then, unmeasured)) => {
            let more = |now: u64, then: u64| now as i64 - then as i64;
            let gzip = more(now.gzip, then.gzip);
            let mut said = format!(
                "{:+.1} kB gzip, {:+.1} kB raw since {}; {free:.0} kB gzip free",
                gzip as f64 / 1000.0,
                more(now.raw, then.raw) as f64 / 1000.0,
                &commit[..commit.len().min(8)],
            );
            if unmeasured > 0 {
                // Of whom the growth is, nobody can say.
                said += &format!("; main's last {unmeasured} before this work not measured");
            } else if gzip >= MUCH {
                said += "; more than most branches: say in the commit message what for";
            }
            said
        }
    };
    if let Err(why) = kept {
        said += &format!("; this size not kept: {why}");
    }
    said
}

fn file(root: &Path, build: WebProfile) -> Result<PathBuf, String> {
    let dir = git(root, &["rev-parse", "--git-common-dir"])?;
    Ok(root
        .join(dir.trim_end_matches(['\n', '\r']))
        .join(name(build)))
}

/// The sizes kept, by commit; a commit measured twice has its last.
fn known(root: &Path, build: WebProfile) -> Result<HashMap<String, Size>, String> {
    let path = file(root, build)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let line = |l: &str| {
        let mut f = l.split('\t');
        let commit = f.next()?.to_string();
        let raw = f.next()?.parse().ok()?;
        let gzip = f.next()?.parse().ok()?;
        Some((commit, Size { raw, gzip }))
    };
    Ok(text.lines().filter_map(line).collect())
}

/// The newest commit with a known size of those on `main` before this work: on `main`
/// itself, before the commit checked out. And how many commits of `main` lie between.
fn before(root: &Path, known: &HashMap<String, Size>) -> Result<(String, Size, usize), String> {
    let head = git(root, &["rev-parse", "HEAD"])?;
    let base = git(root, &["merge-base", "main", "HEAD"])
        .map_err(|_| "no branch `main` to compare with".to_string())?;
    let list = git(root, &["rev-list", "--topo-order", base.trim()])?;
    let older = list.lines().filter(|c| *c != head.trim());
    let mut older = older.enumerate();
    let found = older.find_map(|(n, c)| Some((c.to_string(), *known.get(c)?, n)));
    found.ok_or_else(|| {
        let base = &base[..base.len().min(8)];
        format!("no size of main at {base} or before is recorded here")
    })
}

/// Writes the size down for the commit checked out, unless a file the app may be built from
/// is not as committed.
fn keep(root: &Path, build: WebProfile, now: Size) -> Result<(), String> {
    let status = git(root, &["status", "--porcelain", "--no-renames", "-z"])?;
    let mut files = status.split('\0').filter_map(|f| f.get(3..));
    if files.any(|f| needs(f).web) {
        return Ok(());
    }
    let head = git(root, &["rev-parse", "HEAD"])?;
    let path = file(root, build)?;
    let line = format!("{}\t{}\t{}\n", head.trim(), now.raw, now.gzip);
    // In one write at the end: verifies of several worktrees at once keep all lines.
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="6a6489bb-ea5e-47c1-bf92-f1519961a172" type="unittest">
    /// The growth of the browser app is told against the newest commit of `main` below the
    /// work whose size is known, not against what `main` got meanwhile, and from 20 kB on it
    /// asks for the reason, unless commits of `main` between were never measured. Nothing known is said. A size is written down for the commit
    /// built, from any worktree into one file, and not while a file of the app is changed.
    /// The sizes of the merge build and of the release build are never compared.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn growth_is_told_since_main() {
        let dir = std::env::temp_dir().join(format!("xtask-growth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (main, work) = (dir.join("main"), dir.join("work"));
        std::fs::create_dir_all(&main).unwrap();
        let g = |at: &Path, args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
            all.extend(["-c", "commit.gpgSign=false"]);
            all.extend(args);
            git(at, &all).unwrap()
        };
        let commit = |at: &Path, name: &str| {
            g(at, &["commit", "-q", "--allow-empty", "-m", name]);
            g(at, &["rev-parse", "HEAD"]).trim()[..8].to_string()
        };
        let merge = WebProfile::Merge;
        let told = |at: &Path, raw, gzip| since_main(at, merge, Size { raw, gzip }, 2_400_000);
        let lines = || {
            let kept = std::fs::read_to_string(main.join(".git").join(name(merge))).unwrap();
            kept.lines().count()
        };

        g(&main, &["init", "-q", "-b", "main"]);
        let one = commit(&main, "one");
        assert_eq!(
            told(&main, 5_000_000, 2_100_000),
            format!(
                "growth not known: no size of main at {one} or before is recorded here; \
                 300 kB gzip free"
            )
        );
        // On main itself: against the commit before.
        let two = commit(&main, "two");
        assert_eq!(
            told(&main, 5_010_000, 2_104_000),
            format!("+4.0 kB gzip, +10.0 kB raw since {one}; 296 kB gzip free")
        );
        let release = Size {
            raw: 4_950_000,
            gzip: 2_070_000,
        };
        assert!(
            since_main(&main, WebProfile::Release, release, 2_400_000)
                .starts_with("growth not known: no size of main")
        );
        commit(&main, "never measured");
        let work_dir = work.to_str().unwrap();
        g(&main, &["worktree", "add", "-q", "-b", "work", work_dir]);
        commit(&main, "main goes on");
        told(&main, 5_900_000, 2_390_000);
        commit(&work, "the work");
        assert_eq!(lines(), 3);
        assert_eq!(
            told(&work, 5_000_000, 2_103_500),
            format!(
                "-0.5 kB gzip, -10.0 kB raw since {two}; 296 kB gzip free; main's last 1 before \
                 this work not measured"
            )
        );
        // As if the commit the work is based on had been measured after all.
        let base = g(&work, &["rev-parse", "HEAD~1"]);
        let kept = main.join(".git").join(name(merge));
        let text = std::fs::read_to_string(&kept).unwrap();
        std::fs::write(&kept, format!("{text}{}\t5010000\t2104000\n", base.trim())).unwrap();
        assert_eq!(lines(), 5);
        // A document changed is in no build; a file of the app is.
        std::fs::write(work.join("notes.md"), "").unwrap();
        told(&work, 5_000_000, 2_103_500);
        assert_eq!(lines(), 6);
        std::fs::write(work.join("app.rs"), "").unwrap();
        assert_eq!(
            told(&work, 5_060_000, 2_124_000),
            format!(
                "+20.0 kB gzip, +50.0 kB raw since {}; 276 kB gzip free; more than most \
                 branches: say in the commit message what for",
                &base[..8]
            )
        );
        assert_eq!(lines(), 6);
        g(&main, &["branch", "-q", "-m", "main", "trunk"]);
        assert!(told(&work, 1, 1).contains("no branch `main` to compare with"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
